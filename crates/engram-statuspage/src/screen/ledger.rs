//! 모듈 장부(`ledger`)의 화면: `/ledger`(입력), `/ledger/review`, `/ledger/inbox`(받은 내역), `/ledger/report`, `/ledger/close`, `/ledger/balances`, `/ledger/accounts`, `/ledger/find`(찾기), `/ledger/txn/<번호>`.
//!
//! 장부는 주인 기기(고칠 수 있는 기기)에서만 보인다. API 는 소유자 토큰으로 읽는다(`Ops::call_owner`, ledger 범위는 owner 만 품는다).
//! 토큰이 없거나 모자라면(401·403) 그 사정을 적은 화면을 낸다.

use super::*;

enum Page<'a> {
    Home,
    Review,
    Inbox,
    Report,
    Close,
    Balances,
    Accounts,
    Find,
    Txn(&'a str),
}

pub(super) fn route(c: &Ctx<'_>, path: &str) -> Option<R<Out>> {
    let page = match path {
        "/ledger" => Page::Home,
        "/ledger/review" => Page::Review,
        "/ledger/inbox" => Page::Inbox,
        "/ledger/report" => Page::Report,
        "/ledger/close" => Page::Close,
        "/ledger/balances" => Page::Balances,
        "/ledger/accounts" => Page::Accounts,
        "/ledger/find" => Page::Find,
        _ => Page::Txn(id_in(path, "/ledger/txn/")?),
    };
    if c.ops.cfg.raw.contains_key("registro") {
        return Some(moved(c, path));
    }
    Some(ledger(c, page))
}

/// 회계를 따로 도는 서버(registro)로 옮긴 뒤(설정 `[registro]`): 같은 화면의 새 주소로 보낸다. 거래 번호와 물음은 그대로다.
fn moved(c: &Ctx<'_>, path: &str) -> R<Out> {
    let Some(page) = registro_page(&c.ops.cfg.raw) else { return shown(503, "회계", pages::ledger_moved_nowhere()) };
    let rest = path.strip_prefix("/ledger").filter(|r| !r.is_empty()).unwrap_or("/");
    let qs: Vec<(&str, &str)> = c.qs.iter().flat_map(|(k, v)| v.iter().map(move |v| (k.as_str(), v.as_str()))).collect();
    let q = if qs.is_empty() { String::new() } else { format!("?{}", urlencode(&qs)) };
    Ok(Out::Moved(format!("{page}{rest}{q}")))
}

/// 설정 `[registro] page`: 회계 화면의 https 주소(경로 없이). 없거나 틀리면 None.
fn registro_page(raw: &toml::Table) -> Option<String> {
    let url = raw.get("registro")?.as_table()?.get("page")?.as_str()?.trim();
    let s = engram_core::url::urlsplit(url).ok()?;
    let netloc = s.netloc.as_deref().filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_graphic()) && !n.contains('@'))?;
    let ok = s.scheme.as_deref() == Some("https")
        && matches!(s.path.as_str(), "" | "/")
        && s.query.is_none()
        && s.fragment.is_none()
        && s.port().is_ok();
    ok.then(|| format!("https://{netloc}"))
}

fn shown(code: u16, title: &str, body: String) -> R<Out> {
    Ok(Out::Page(Drawn { code, title: title.to_owned(), body, refresh: false, edit: false, here: Some("/ledger"), write: false }))
}

/// `YYYY-MM` 꼴이면 그 글.
fn month_of(qs: &Qs) -> Option<&str> {
    first(qs, "month").filter(|m| m.len() == 7 && parse_day(&format!("{m}-01")).is_some())
}

fn ledger(c: &Ctx<'_>, page: Page<'_>) -> R<Out> {
    if !c.mine {
        return shown(403, "회계", pages::ledger_not_mine());
    }
    match ledger_page(c, page) {
        Err(Stop::Api(Status::Code(401 | 403), _)) => shown(403, "회계", pages::ledger_no_token()),
        other => other,
    }
}

fn ledger_page(c: &Ctx<'_>, page: Page<'_>) -> R<Out> {
    let ops = c.ops;
    let api = |p: &str| ops.call_owner("GET", p, None);
    let now = today();
    let this_month = now.iso()[..7].to_owned();
    let waiting_of = |got: &Value| -> R<usize> { Ok(items(at(got, "waiting")?)?.len()) };
    match page {
        Page::Home => {
            let m = month_of(c.qs).unwrap_or(&this_month).to_owned();
            let (txns, pnl) = (format!("/ledger/txns?month={m}&limit=1000"), format!("/ledger/pnl?from={m}&to={m}"));
            // 지난달 합계. 이번 달은 아직 다 안 지났으니 지난달도 같은 날까지만 센다(날짜로 묻는 pnl/by 의 total)
            let before = pages::month_add(&m, -1);
            let prev = if m == this_month {
                let end = (1..=now.d).rev().find(|d| parse_day(&format!("{before}-{d:02}")).is_some()).unwrap_or(1);
                format!("/ledger/pnl/by?by=project&from={before}-01&to={before}-{end:02}")
            } else {
                format!("/ledger/pnl?from={before}&to={before}")
            };
            let got = fetch_concurrently(jobs![
                "txns" => || api(&txns),
                "pnl" => || api(&pnl),
                "prev" => || api(&prev),
                "accounts" => || api("/ledger/accounts"),
                "entities" => || api("/ledger/entities"),
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
            ])?;
            let body = pages::ledger_home(
                &m,
                now,
                at(&got, "txns")?,
                at(&got, "pnl")?,
                at(&got, "prev")?,
                at(&got, "accounts")?,
                at(&got, "entities")?,
                waiting_of(&got)?,
            )?;
            shown(200, "회계", body)
        }
        Page::Review => {
            let got = fetch_concurrently(jobs![
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
                "groups" => || api("/ledger/review-groups"),
                "rules" => || api("/ledger/rules"),
                "accounts" => || api("/ledger/accounts"),
                "entities" => || api("/ledger/entities"),
            ])?;
            let body = pages::ledger_review(
                at(&got, "waiting")?,
                at(&got, "groups")?,
                at(&got, "rules")?,
                at(&got, "accounts")?,
                at(&got, "entities")?,
            )?;
            shown(200, "회계 검토", body)
        }
        Page::Inbox => {
            let got = fetch_concurrently(jobs![
                "inbox" => || api("/ledger/inbox"),
                "accounts" => || api("/ledger/accounts"),
                "entities" => || api("/ledger/entities"),
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
            ])?;
            let body = pages::ledger_inbox(at(&got, "inbox")?, at(&got, "accounts")?, at(&got, "entities")?, waiting_of(&got)?)?;
            shown(200, "회계 받은 내역", body)
        }
        Page::Txn(id) => {
            let one = format!("/ledger/txn?id={id}");
            let got = fetch_concurrently(jobs![
                "txn" => || api(&one),
                "accounts" => || api("/ledger/accounts"),
                "entities" => || api("/ledger/entities"),
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
            ])?;
            let body = pages::ledger_txn(at(&got, "txn")?, at(&got, "accounts")?, at(&got, "entities")?, waiting_of(&got)?)?;
            shown(200, &format!("거래 {id}"), body)
        }
        Page::Report => {
            let year = first(c.qs, "year")
                .filter(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|y| y.parse::<i32>().ok())
                .filter(|y| (2000..=2099).contains(y))
                .unwrap_or(now.y);
            let entity = first(c.qs, "entity")
                .filter(|e| (1..=32).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
                .unwrap_or("");
            let q = if entity.is_empty() { String::new() } else { format!("&entity={entity}") };
            let pnl = format!("/ledger/pnl?from={year}-01&to={year}-12{q}");
            let by = format!("/ledger/pnl/by?by=project&from={year}-01-01&to={year}-12-31{q}");
            let vat = format!("/ledger/vat?year={year}{q}");
            let got = fetch_concurrently(jobs![
                "pnl" => || api(&pnl),
                "by" => || api(&by),
                "vat" => || api(&vat),
                "entities" => || api("/ledger/entities"),
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
            ])?;
            let body = pages::ledger_report(
                year,
                entity,
                at(&got, "pnl")?,
                at(&got, "by")?,
                at(&got, "vat")?,
                at(&got, "entities")?,
                waiting_of(&got)?,
            )?;
            shown(200, "회계 통계", body)
        }
        Page::Close => {
            let got = fetch_concurrently(jobs![
                "periods" => || api("/ledger/periods"),
                "integrity" => || api("/ledger/integrity"),
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
            ])?;
            // 고른 달이 없으면 지난달까지 가운데 아직 열린 가장 옛 달(다음에 잠글 달), 없으면 이번 달
            let periods = at(&got, "periods")?;
            let m = match month_of(c.qs) {
                Some(m) => m.to_owned(),
                None => items(periods)?
                    .iter()
                    .rev()
                    .filter(|p| get(p, "status").is_ok_and(|s| !is(s, "locked")))
                    .filter_map(|p| if let Ok(Value::Str(m)) = get(p, "month") { Some(m.clone()) } else { None })
                    .find(|m| *m < this_month)
                    .unwrap_or_else(|| this_month.clone()),
            };
            let (check, posted) = (format!("/ledger/lock-check?month={m}"), format!("/ledger/txns?month={m}&state=posted&limit=1"));
            let more = fetch_concurrently(jobs!["check" => || api(&check), "posted" => || api(&posted)])?;
            let posted = !items(at(&more, "posted")?)?.is_empty();
            let body = pages::ledger_close(&m, periods, at(&more, "check")?, at(&got, "integrity")?, posted, waiting_of(&got)?)?;
            shown(200, "회계 마감", body)
        }
        Page::Balances => {
            let got = fetch_concurrently(jobs![
                "rows" => || api("/ledger/balances"),
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
            ])?;
            shown(200, "회계 잔액", pages::ledger_balances(at(&got, "rows")?, now, waiting_of(&got)?)?)
        }
        Page::Find => {
            let f = find_of(c.qs);
            let got = fetch_concurrently(jobs![
                "accounts" => || api("/ledger/accounts?archived=1"),
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
            ])?;
            // 칸 꼴이 틀리면(API 400) 빈 결과 대신 그 사정을 적는다
            let got_find = if f.any() {
                match api(&find_api(&f)) {
                    Ok(v) => Some(v),
                    Err(Stop::Api(Status::Code(400), _)) => None,
                    Err(other) => return Err(other),
                }
            } else {
                None
            };
            let found = match (&got_find, f.any()) {
                (Some(v), _) => pages::Found::Got(v),
                (None, true) => pages::Found::Bad,
                (None, false) => pages::Found::None,
            };
            let body = pages::ledger_find(&f, found, at(&got, "accounts")?, waiting_of(&got)?)?;
            shown(200, "회계 검색", body)
        }
        Page::Accounts => {
            let got = fetch_concurrently(jobs![
                "accounts" => || api("/ledger/accounts?archived=1"),
                "entities" => || api("/ledger/entities"),
                "waiting" => || api("/ledger/txns?waiting=1&limit=1000"),
            ])?;
            shown(200, "회계 계정", pages::ledger_accounts(at(&got, "accounts")?, at(&got, "entities")?, waiting_of(&got)?)?)
        }
    }
}

/// 주소의 찾기 칸. 앞뒤 빈칸을 빼고, 너무 긴 글은 자른다(API 가 꼴을 다시 본다).
fn find_of(qs: &Qs) -> pages::LedgerFind {
    let one = |k: &str, top: usize| first(qs, k).map(|s| s.trim().chars().take(top).collect::<String>()).unwrap_or_default();
    pages::LedgerFind {
        q: one("q", 100),
        from: one("from", 10),
        to: one("to", 10),
        account: one("account", 80),
        min: one("min", 20),
        max: one("max", 20),
        state: one("state", 10),
    }
}

/// 찾기 칸으로 만든 API 주소. 빈 칸은 넣지 않는다.
fn find_api(f: &pages::LedgerFind) -> String {
    let all =
        [("q", &f.q), ("from", &f.from), ("to", &f.to), ("account", &f.account), ("min", &f.min), ("max", &f.max), ("state", &f.state)];
    let pairs: Vec<(&str, &str)> = all.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (*k, v.as_str())).collect();
    format!("/ledger/find?limit=200&{}", urlencode(&pairs))
}

#[cfg(test)]
mod tests {
    use super::registro_page;

    #[test]
    fn page_is_an_https_origin() {
        let of = |v: &str| registro_page(&toml::from_str(&format!("[registro]\npage = \"{v}\"\n")).unwrap());
        assert_eq!(of("https://room.example:8630").as_deref(), Some("https://room.example:8630"));
        assert_eq!(of("https://room.example:8630/").as_deref(), Some("https://room.example:8630"));
        for bad in ["http://room.example:8630", "https://room.example/ledger", "https://room.example/?a=1", "javascript:x", ""] {
            assert_eq!(of(bad), None, "{bad}");
        }
        let named = ["https://me", "room.example"].join("@");
        assert_eq!(of(&named), None);
        assert_eq!(registro_page(&toml::Table::new()), None);
    }
}
