//! 회계 화면 읽기(모듈 `ledger`, 2026-12-28 첫 묶음). 받은 내역(`/ledger/inbox`)과 월 마감(`/ledger/close`).
//! `/ledger` 는 받은 내역으로 보낸다. 쓰기(확정, 제외, 연결, 마감)는 동작 표가 단다(`ledger_write`).
//!
//! 누가 보는가: 옛 화면과 같이 주인 쪽만 본다. 사람 기기와 이 맥 안 문(보기만)은 주인 토큰으로 읽고, 확인하지 못한 기기는
//! 승인받으라는 거절 페이지(`device_read_only`), 봇은 `human_only` 다(봇 토큰을 API 에 넘기지도 않는다. API 도 장부 읽기는
//! ledger 범위 토큰만 받는다). 설정에서 회계 모듈이 꺼져 있으면 없는 주소이고 메뉴 칸도 없다.
//!
//! API: 받은 내역은 `GET /ledger/inbox`, `/ledger/accounts`, `/ledger/entities` 를 함께 부른다. 마감은 `GET /ledger/periods`,
//! `/ledger/integrity` 로 달을 고른 뒤 `GET /ledger/lock-check`, `/ledger/txns?state=posted&limit=1` 을 부르고, 영수증 없는
//! 사업 비용이 있으면 그 달 확정 거래(`limit=1000`)와 `/ledger/entities` 로 어느 거래인지 다시 센다(DB 함수와 같은 조건).

use std::collections::HashMap;

use engram_core::json::Value;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Chip, Doc, ModTab, Tab, Toast, You};
use crate::guard::Caller;
use crate::icons::Icon;
use crate::ledger::{
    self, Bunch, Check, Choice, Close, HOLD_SUFFIX, InRow, Inbox, LedgerView, LinkLine, MONTHS_SHOWN, MapLine, Page, Run, TYPES, get, id,
    items, list, month_label, n, s, short_day, signed, truthy,
};
use crate::words;

pub const MODULE: &str = "ledger";
pub const ROOT: &str = "/ledger";
pub const INBOX: &str = "/ledger/inbox";
pub const CLOSE: &str = "/ledger/close";
/// 마감 화면에서 하나씩 보이는 영수증 없는 거래 수.
const RECEIPT_LINES: usize = 20;

/// 확인 필요한 까닭(DB `inbox_pick` 의 wait) `(값, 묶음 이름, 안내)`. 이 차례로 보인다. 결제수단 모름(instrument)은
/// 위 「결제수단 연결」이 맡는다. 큰 금액의 안내는 상한 금액을 넣어 다시 짓는다([`words::lg_large_hint`]).
const WAITS: [(&str, &str, &str); 5] = [
    ("same", words::LG_WAIT_SAME, words::LG_WAIT_SAME_HINT),
    ("category", words::LG_WAIT_CATEGORY, words::LG_WAIT_CATEGORY_HINT),
    ("gateway", words::LG_WAIT_GATEWAY, words::LG_WAIT_GATEWAY_HINT),
    ("large", words::LG_WAIT_LARGE, words::LG_WAIT_LARGE_HINT),
    ("locked", words::LG_WAIT_LOCKED, words::LG_WAIT_LOCKED_HINT),
];

/// 새 화면에 아직 없는 회계 화면(옛 화면 주소). 차례는 마감을 막는 것을 푸는 곳부터.
const OLD_SCREENS: [(&str, &str); 6] = [
    (words::LG_OLD_REVIEW, "/ledger/review"),
    (words::LG_OLD_BALANCES, "/ledger/balances"),
    (words::LG_OLD_ENTRY, "/ledger"),
    (words::LG_OLD_FIND, "/ledger/find"),
    (words::LG_OLD_REPORT, "/ledger/report"),
    (words::LG_OLD_ACCOUNTS, "/ledger/accounts"),
];

/// 주소로 받는 알림 코드(동작이 끝나거나 거절되면 이 화면들로 돌아온다).
pub const DID_CODES: &[&str] = &[
    "ledger_accepted",
    "ledger_rule",
    "ledger_auto",
    "ledger_same",
    "ledger_skipped",
    "ledger_undone",
    "ledger_instrument",
    "ledger_map",
    "ledger_locked",
    "ledger_unlocked",
];
pub const SAY_CODES: &[&str] = &[
    "ledger_need_category",
    "ledger_need_account",
    "ledger_need_pattern",
    "ledger_need_reason",
    "ledger_auto_changed",
    "ledger_not_waiting",
    "ledger_unknown_instrument",
    "ledger_period_locked",
    "ledger_lock_blocked",
    "ledger_already_locked",
    "ledger_not_locked",
    "ledger_run_changed",
    "ledger_already_matched",
    "ledger_not_posted",
    "ledger_unknown_account",
    "ledger_unknown_entity",
    "ledger_gateway_rule",
    "ledger_invalid",
    "ledger_not_found",
    "ledger_no_token",
    "not_owner",
    "bad_form",
    "api_down",
    "api_timeout",
    "api_refused",
    "api_broken",
];

/// 설정에서 회계 모듈이 켜져 있다(`[modules] enabled`, 칸이 없으면 켜짐).
pub fn on(web: &Web) -> bool {
    web.cfg.modules.iter().any(|m| m.name == MODULE && m.on)
}

/// 회계를 볼 수 있는 쪽(사람 기기, 이 맥 안 문). 옛 화면의 주인 기기와 같다.
pub fn owner_side(code: &str) -> bool {
    matches!(code, "human" | "local")
}

/// 메뉴의 회계 칸. 회계 모듈이 켜져 있고 주인 쪽이 볼 때만 있다(거절 페이지에는 없다).
pub fn menu_tab(web: &Web, you: &You) -> Option<ModTab> {
    (on(web) && owner_side(you.code)).then(|| ModTab {
        name: MODULE,
        title: words::LEDGER,
        icon: Icon::Wallet,
        href: INBOX.to_owned(),
        warn: false,
    })
}

/// 메뉴 칸: 회계 칸이 있으면 바깥 모듈 칸 앞에 둔다(폰에서 접히지 않게).
pub fn menu(web: &Web, you: &You, mods: &[ModTab]) -> Vec<ModTab> {
    menu_tab(web, you).into_iter().chain(mods.iter().cloned()).collect()
}

/// 회계를 열 수 없으면 그 거절 페이지.
fn refused(web: &Web, who: &Caller) -> Option<Doc> {
    if !on(web) {
        return Some(Doc::fail(404, "not_found", None));
    }
    let (status, code, text) = match who {
        Caller::Human { .. } | Caller::Local => return None,
        Caller::Device { .. } => (403, "device_read_only", words::LG_DEVICE),
        Caller::Bot { .. } => (403, "human_only", words::LG_BOT),
    };
    let mut d = Doc::fail(status, code, None);
    if let Some(f) = d.fail_mut() {
        f.text = text.to_owned();
    }
    Some(d)
}

/// API 가 장부 읽기를 거절했거나 닿지 않았다. 토큰 문제면 회계 글로 알린다.
fn api_failed(e: &ApiFail) -> Doc {
    let (status, code) = e.status();
    let mut d = Doc::fail(status, code, None);
    if matches!(e, ApiFail::Refused(401 | 403, _))
        && let Some(f) = d.fail_mut()
    {
        f.text = words::LG_NO_TOKEN.to_owned();
    }
    d
}

pub struct Ask<'a> {
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
    /// 알림에 넣는 수(한 번에 확정한 건수).
    pub n: Option<&'a str>,
    /// 한 번에 확정한 묶음(알림의 취소).
    pub run: Option<&'a str>,
    /// 마감 화면의 달(`YYYY-MM`).
    pub month: Option<&'a str>,
}

fn digits(v: &str) -> bool {
    !v.is_empty() && v.len() <= 18 && v.bytes().all(|b| b.is_ascii_digit())
}

fn toast(ask: &Ask<'_>) -> Option<Toast> {
    if let Some(code) = ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::lg_say(code).to_owned(), warn: true, undo: None });
    }
    let code = ask.did.and_then(|c| DID_CODES.iter().find(|x| **x == c))?;
    let count = ask.n.filter(|v| digits(v)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let month = ask.month.filter(|m| ledger::is_month(m)).map(month_label).unwrap_or_default();
    let undo = match *code {
        "ledger_auto" => ask.run.filter(|r| digits(r)).and_then(|r| Act::new(find("ledger_undo"), &[r], false)),
        _ => None,
    };
    Some(Toast { code, text: words::lg_did(code, count, &month), warn: false, undo })
}

fn old_links(web: &Web) -> Vec<(&'static str, String)> {
    let Some(old) = web.cfg.old_url.as_deref() else { return Vec::new() };
    OLD_SCREENS.iter().map(|(t, p)| (*t, crate::views::old::href(old, p))).collect()
}

fn old_href(web: &Web, path: &str) -> Option<String> {
    web.cfg.old_url.as_deref().map(|o| crate::views::old::href(o, path))
}

fn nav(inbox: Option<usize>, here: &str) -> Vec<Chip> {
    vec![
        Chip { code: "inbox", label: words::LG_INBOX.to_owned(), count: inbox, href: INBOX.to_owned(), here: here == INBOX },
        Chip { code: "close", label: words::LG_CLOSE.to_owned(), count: None, href: CLOSE.to_owned(), here: here == CLOSE },
    ]
}

fn page(who: &Caller, path: &'static str, title: &'static str, view: LedgerView, ask: &Ask<'_>) -> Doc {
    let mut d = Doc::page(path, title, Tab::Module(MODULE), You::of(who));
    d.blocks.push(Block::Ledger(Box::new(view)));
    d.toast = toast(ask);
    d
}

// --- 받은 내역 ---

fn live(v: &Value) -> bool {
    !truthy(v, "archived")
}

/// 분류 고르기: 종류별, 이관 보류·부가세·보관 계정은 뺀다.
fn categories(accounts: &[Value]) -> Vec<Choice> {
    TYPES
        .iter()
        .map(|(t, label)| Choice {
            label,
            opts: accounts
                .iter()
                .filter(|a| s(a, "type") == *t && !s(a, "code").ends_with(HOLD_SUFFIX) && s(a, "vat").is_empty() && live(a))
                .map(|a| (s(a, "code").to_owned(), s(a, "name").to_owned()))
                .collect(),
        })
        .filter(|c| !c.opts.is_empty())
        .collect()
}

/// 통장·카드 고르기(결제수단 연결): 자산과 부채 가운데 부가세·보관 계정은 뺀다.
fn money(accounts: &[Value]) -> Vec<Choice> {
    TYPES
        .iter()
        .filter(|(t, _)| matches!(*t, "asset" | "liability"))
        .map(|(t, label)| Choice {
            label,
            opts: accounts
                .iter()
                .filter(|a| s(a, "type") == *t && s(a, "vat").is_empty() && live(a) && !s(a, "code").ends_with(HOLD_SUFFIX))
                .map(|a| (s(a, "code").to_owned(), s(a, "name").to_owned()))
                .collect(),
        })
        .filter(|c| !c.opts.is_empty())
        .collect()
}

/// 자동 판단의 까닭. 판단이 없는 옛 답이면 결제수단을 모를 때 연결부터, 아니면 사람이 본다(옛 화면과 같다).
fn wait_of(r: &Value) -> String {
    match get(r, "plan") {
        Some(p @ Value::Dict(_)) => s(p, "wait").to_owned(),
        _ if s(r, "account").is_empty() => "instrument".to_owned(),
        _ => "category".to_owned(),
    }
}

fn in_row(web: &Web, r: &Value, repeat: bool) -> InRow {
    let plan = get(r, "plan").filter(|v| matches!(v, Value::Dict(_)));
    let suggest = get(r, "suggest").filter(|v| matches!(v, Value::Dict(_)));
    let wait = plan.map_or("", |p| s(p, "wait")).to_owned();
    let (account, entity) = match (plan.map(|p| s(p, "account")).filter(|a| !a.is_empty()), suggest) {
        (Some(a), _) => (a, plan.map_or("", |p| s(p, "entity"))),
        (None, Some(g)) => (s(g, "account"), s(g, "entity")),
        (None, None) => ("", ""),
    };
    let same = match get(r, "same") {
        Some(Value::List(x)) => x.first().map(|v| match v {
            Value::Int(t) => t.clone(),
            _ => String::new(),
        }),
        _ => None,
    }
    .filter(|t| digits(t));
    let meta: Vec<String> = [s(r, "instrument"), ledger::hour_min(s(r, "time")), s(r, "kind"), s(r, "category_hint"), s(r, "memo")]
        .iter()
        .map(|x| x.trim())
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect();
    let cp = s(r, "counterparty").trim();
    let gateway = truthy(r, "gateway");
    let key = format!("{}-{}", id(r, "import_id"), id(r, "row_no"));
    let ok = ledger::row_key(&key).is_some();
    let locked = wait == "locked";
    let accept = (ok && !locked).then(|| Act::new(find("ledger_accept"), &[&key], same.is_none())).flatten();
    let same_act = match (&same, ok && !locked) {
        (Some(t), true) => Act::new(find("ledger_same"), &[&key], true).map(|a| a.with("txn", Some(t.clone()))),
        _ => None,
    };
    let skip = ok.then(|| Act::new(find("ledger_skip"), &[&key], false)).flatten();
    InRow {
        key,
        date: short_day(s(r, "date")),
        title: if cp.is_empty() { words::LG_NO_COUNTERPARTY.to_owned() } else { cp.to_owned() },
        meta,
        amount: n(r, "amount"),
        wait,
        account: account.to_owned(),
        entity: entity.to_owned(),
        save: repeat && !gateway && !cp.is_empty(),
        pattern: cp.to_owned(),
        same: same.map(|t| {
            let href = old_href(web, &format!("/ledger/txn/{t}"));
            (t, href)
        }),
        accept,
        same_act,
        skip,
    }
}

pub fn inbox_view(web: &Web, inbox: &Value, accounts: &Value, entities: &Value) -> Inbox {
    let rows = list(inbox, "rows");
    let accounts = items(accounts);
    let names: HashMap<&str, &str> = accounts.iter().map(|a| (s(a, "code"), s(a, "name"))).collect();
    let known: Vec<(&Value, String)> = rows.iter().map(|r| (r, wait_of(r))).filter(|(_, w)| w != "instrument").collect();
    let auto: Vec<&Value> = known.iter().filter(|(_, w)| w.is_empty()).map(|(r, _)| *r).collect();
    let check: Vec<(&Value, String)> = known.iter().filter(|(_, w)| !w.is_empty()).map(|(r, w)| (*r, w.clone())).collect();
    let unknown = list(inbox, "unknown");
    let unknown_n: i128 = unknown.iter().map(|u| n(u, "count")).sum();
    let auto_max = n(inbox, "auto_max");
    // 같은 거래처가 확인 필요에 둘 이상이면 「다음에도 같은 분류」를 켜 둔다
    let mut seen: HashMap<(String, &str), usize> = HashMap::new();
    for (r, _) in &check {
        *seen.entry((s(r, "counterparty").trim().to_owned(), s(r, "side"))).or_default() += 1;
    }
    let repeat = |r: &Value| seen.get(&(s(r, "counterparty").trim().to_owned(), s(r, "side"))).is_some_and(|c| *c > 1);
    let mut out = Inbox { waiting: usize::try_from(n(inbox, "waiting")).unwrap_or(0).max(rows.len()), ..Inbox::default() };
    if !rows.is_empty() {
        let auto_total: i128 = auto.iter().map(|r| n(r, "amount")).sum();
        out.sum = vec![
            (words::LG_SUM_AUTO, words::lg_count(auto.len())),
            (words::LG_SUM_AUTO_TOTAL, signed(auto_total)),
            (words::LG_SUM_CHECK, words::lg_count(check.len())),
        ];
        if unknown_n > 0 {
            out.sum.push((words::LG_SUM_LINKS, words::lg_count(usize::try_from(unknown_n).unwrap_or(0))));
        }
    }
    out.auto_n = auto.len();
    if !auto.is_empty() {
        out.auto = Act::new(find("ledger_auto"), &[], true).map(|a| a.with("expect", Some(auto.len().to_string())));
    }
    out.links = unknown
        .iter()
        .map(|u| LinkLine {
            label: s(u, "label").to_owned(),
            count: usize::try_from(n(u, "count")).unwrap_or(0),
            act: Act::new(find("ledger_instrument"), &[], true).map(|a| a.with("label", Some(s(u, "label").to_owned()))),
        })
        .filter(|l| !l.label.is_empty())
        .collect();
    out.maps = list(inbox, "labels")
        .iter()
        .map(|l| MapLine {
            label: s(l, "label").to_owned(),
            side: s(l, "side").to_owned(),
            count: usize::try_from(n(l, "count")).unwrap_or(0),
            act: Act::new(find("ledger_map"), &[], true)
                .map(|a| a.with("label", Some(s(l, "label").to_owned())).with("side", Some(s(l, "side").to_owned()))),
        })
        .filter(|m| !m.label.is_empty() && matches!(m.side.as_str(), "in" | "out"))
        .collect();
    let bunch = |code: &str, title: String, hint: Option<String>, open: bool, mut these: Vec<&Value>, sort: bool| {
        if sort {
            these.sort_by(|a, b| s(a, "counterparty").trim().cmp(s(b, "counterparty").trim()).then(s(a, "date").cmp(s(b, "date"))));
        }
        Bunch {
            code: code.to_owned(),
            title,
            total: these.iter().map(|r| n(r, "amount")).sum(),
            hint,
            open,
            rows: these.iter().map(|r| in_row(web, r, sort && repeat(r))).collect(),
        }
    };
    for (w, title, hint) in WAITS {
        let these: Vec<&Value> = check.iter().filter(|(_, x)| x == w).map(|(r, _)| *r).collect();
        if these.is_empty() {
            continue;
        }
        let hint = if w == "large" && auto_max > 0 { words::lg_large_hint(&ledger::won(auto_max)) } else { hint.to_owned() };
        out.check.push(bunch(w, title.to_owned(), Some(hint), true, these, true));
    }
    // 위 표에 없는 까닭(새 값)은 한 묶음으로 모은다
    let other: Vec<&Value> = check.iter().filter(|(_, x)| !WAITS.iter().any(|w| w.0 == x)).map(|(r, _)| *r).collect();
    if !other.is_empty() {
        out.check.push(bunch("other", words::LG_WAIT_OTHER.to_owned(), None, true, other, true));
    }
    // 자동 분류는 분류별로, 많은 묶음부터. 접어 둔다
    let mut order: Vec<&str> = Vec::new();
    let mut by: HashMap<&str, Vec<&Value>> = HashMap::new();
    for r in &auto {
        let acc = get(r, "plan").map_or("", |p| s(p, "account"));
        if !by.contains_key(acc) {
            order.push(acc);
        }
        by.entry(acc).or_default().push(r);
    }
    order.sort_by_key(|k| std::cmp::Reverse(by[k].len()));
    for k in order {
        let title = names.get(k).copied().filter(|x| !x.is_empty()).unwrap_or(k).to_owned();
        out.sorted.push(bunch(k, title, None, false, by.remove(k).unwrap_or_default(), false));
    }
    out.runs = list(inbox, "runs")
        .iter()
        .map(|u| {
            let rid = id(u, "run");
            let locked = truthy(u, "locked");
            Run {
                undo: (!locked && digits(&rid)).then(|| Act::new(find("ledger_undo"), &[&rid], false)).flatten(),
                id: rid,
                n: usize::try_from(n(u, "n")).unwrap_or(0),
                total: n(u, "total"),
                at: short_time(web, s(u, "at")),
                locked,
            }
        })
        .collect();
    out.cats = categories(accounts);
    out.money = money(accounts);
    out.ents = items(entities).iter().filter(|x| live(x)).map(|x| (s(x, "code").to_owned(), s(x, "name").to_owned())).collect();
    out
}

/// `12.27 13:20`(이 화면의 시간대). 읽지 못하면 받은 글 그대로.
fn short_time(web: &Web, at: &str) -> String {
    match at.parse::<jiff::Timestamp>() {
        Ok(t) => {
            let z = t.to_zoned_datetime(web.cfg.tz.clone());
            format!("{}.{:02} {}", z.month(), z.day(), words::hm(z.hour(), z.minute()))
        }
        Err(_) => at.to_owned(),
    }
}

pub async fn inbox(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (got, accounts, entities) = tokio::join!(
        web.api.get(b.clone(), "/ledger/inbox".to_owned()),
        web.api.get(b.clone(), "/ledger/accounts".to_owned()),
        web.api.get(b, "/ledger/entities".to_owned()),
    );
    let (got, accounts, entities) = match (got, accounts, entities) {
        (Ok(g), Ok(a), Ok(e)) => (g, a, e),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return api_failed(&e),
    };
    let i = inbox_view(web, &got, &accounts, &entities);
    let view = LedgerView { nav: nav(Some(i.waiting), INBOX), old: old_links(web), page: Page::Inbox(Box::new(i)) };
    page(who, INBOX, words::LG_INBOX_TITLE, view, ask)
}

// --- 마감 ---

/// 고른 달이 없으면 이번 달 전까지 아직 열린 가장 옛 달(다음에 마감할 달), 없으면 이번 달(옛 화면과 같다).
pub fn pick_month(periods: &Value, asked: Option<&str>, this_month: &str) -> String {
    if let Some(m) = asked.filter(|m| ledger::is_month(m)) {
        return m.to_owned();
    }
    items(periods)
        .iter()
        .rev()
        .filter(|p| s(p, "status") != "locked")
        .map(|p| s(p, "month"))
        .find(|m| ledger::is_month(m) && *m < this_month)
        .unwrap_or(this_month)
        .to_owned()
}

fn state_of(count: usize, ok: &'static str) -> String {
    if count == 0 { ok.to_owned() } else { words::lg_to_fix(count) }
}

/// 영수증 없는 사업 비용 거래(DB `lock_check` 와 같은 조건: 확정, 비용 계정 줄, 사업 주체, 영수증 없음).
pub fn missing_receipts<'a>(txns: &'a Value, entities: &Value) -> Vec<&'a Value> {
    let business: Vec<&str> = items(entities).iter().filter(|e| s(e, "kind") == "business").map(|e| s(e, "code")).collect();
    items(txns)
        .iter()
        .filter(|t| s(t, "state") == "posted" && list(t, "receipts").is_empty())
        .filter(|t| list(t, "lines").iter().any(|l| s(l, "type") == "expense" && business.contains(&s(l, "entity"))))
        .collect()
}

pub struct CloseData<'a> {
    pub month: String,
    pub periods: &'a Value,
    pub check: &'a Value,
    pub integrity: Option<&'a Value>,
    pub posted: bool,
    /// 영수증 없는 거래를 다시 센 것(그 달 확정 거래, 개인/사업). 못 읽었거나 부르지 않았으면 없다.
    pub receipts: Option<Vec<&'a Value>>,
}

pub fn close_view(web: &Web, c: &CloseData<'_>) -> Close {
    let month = c.month.clone();
    let label = month_label(&month);
    let ck = c.check;
    let locked = truthy(ck, "locked");
    let count = |k: &str| usize::try_from(n(ck, k)).unwrap_or(0);
    let mismatch = list(ck, "balance_mismatch");
    let review = old_href(web, "/ledger/review").map(|h| (words::LG_FIX_REVIEW, h));
    let mut checks = vec![
        Check {
            code: "drafts",
            title: words::LG_CK_DRAFTS,
            count: count("drafts"),
            state: state_of(count("drafts"), words::LG_NONE),
            bad: count("drafts") > 0,
            hint: (count("drafts") > 0).then_some(words::LG_FIX_OLD),
            fix: review.clone().filter(|_| count("drafts") > 0),
            lines: Vec::new(),
            more: 0,
        },
        Check {
            code: "needs_review",
            title: words::LG_CK_REVIEW,
            count: count("needs_review"),
            state: state_of(count("needs_review"), words::LG_NONE),
            bad: count("needs_review") > 0,
            hint: (count("needs_review") > 0).then_some(words::LG_FIX_OLD),
            fix: review.filter(|_| count("needs_review") > 0),
            lines: Vec::new(),
            more: 0,
        },
    ];
    let receipts = count("missing_receipts");
    let mut rc = Check {
        code: "missing_receipts",
        title: words::LG_CK_RECEIPTS,
        count: receipts,
        state: state_of(receipts, words::LG_NONE),
        bad: receipts > 0,
        hint: (receipts > 0).then_some(words::LG_FIX_RECEIPTS),
        fix: None,
        lines: Vec::new(),
        more: 0,
    };
    if receipts > 0 {
        match &c.receipts {
            Some(found) => {
                rc.lines = found
                    .iter()
                    .take(RECEIPT_LINES)
                    .map(|t| {
                        let cp = s(t, "counterparty").trim();
                        let total: i128 = list(t, "lines").iter().filter(|l| s(l, "type") == "expense").map(|l| n(l, "amount")).sum();
                        let text = format!(
                            "{} | {} | {}",
                            short_day(s(t, "date")),
                            if cp.is_empty() { words::LG_NO_COUNTERPARTY } else { cp },
                            ledger::won(total)
                        );
                        (text, old_href(web, &format!("/ledger/txn/{}", id(t, "id"))))
                    })
                    .collect();
                rc.more = receipts.saturating_sub(rc.lines.len());
            }
            None => rc.fix = old_href(web, &format!("/ledger/find?from={month}-01")).map(|h| (words::LG_FIX_FIND, h)),
        }
    }
    checks.push(rc);
    checks.push(Check {
        code: "balance_mismatch",
        title: words::LG_CK_BALANCE,
        count: mismatch.len(),
        state: if mismatch.is_empty() { words::LG_MATCH.to_owned() } else { words::lg_mismatch(mismatch.len()) },
        bad: !mismatch.is_empty(),
        hint: (!mismatch.is_empty()).then_some(words::LG_FIX_OLD),
        fix: old_href(web, "/ledger/balances").map(|h| (words::LG_FIX_BALANCES, h)).filter(|_| !mismatch.is_empty()),
        lines: mismatch
            .iter()
            .map(|b| {
                let name = if s(b, "name").is_empty() { s(b, "account") } else { s(b, "name") };
                (words::lg_balance_line(name, s(b, "as_of"), &ledger::won(n(b, "balance")), &ledger::won(n(b, "ledger"))), None)
            })
            .collect(),
        more: 0,
    });
    let blocking: usize = checks.iter().map(|c| c.count).sum();
    let (auto, inbox_new) = (count("auto"), count("inbox_new"));
    let mut sum = vec![(words::LG_SUM_BLOCKING, if blocking == 0 { words::LG_NONE.to_owned() } else { words::lg_count(blocking) })];
    let mut notes = Vec::new();
    if auto > 0 {
        sum.push((words::LG_SUM_AUTO_POSTED, words::lg_count(auto)));
        notes.push(Check {
            code: "auto",
            title: words::LG_NOTE_AUTO,
            count: auto,
            state: words::lg_count(auto),
            bad: false,
            hint: Some(words::LG_NOTE_AUTO_HINT),
            fix: None,
            lines: Vec::new(),
            more: 0,
        });
    }
    if inbox_new > 0 {
        sum.push((words::LG_SUM_INBOX_LEFT, words::lg_count(inbox_new)));
        notes.push(Check {
            code: "inbox_new",
            title: words::LG_NOTE_INBOX,
            count: inbox_new,
            state: words::lg_left(inbox_new),
            bad: true,
            hint: Some(words::LG_NOTE_INBOX_HINT),
            fix: Some((words::LG_FIX_INBOX, INBOX.to_owned())),
            lines: Vec::new(),
            more: 0,
        });
    }
    let ok = truthy(ck, "ok");
    let (act, why) = if locked {
        (Act::new(find("ledger_unlock"), &[&month], false), None)
    } else if !ok {
        (None, Some(words::LG_WHY_BLOCKED))
    } else if !c.posted {
        (None, Some(words::LG_WHY_EMPTY))
    } else {
        (Act::new(find("ledger_lock"), &[&month], true), None)
    };
    let integrity = c.integrity.and_then(|v| match get(v, "ok") {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    });
    let mut chips: Vec<Chip> = items(c.periods)
        .iter()
        .filter(|p| ledger::is_month(s(p, "month")))
        .map(|p| {
            let m = s(p, "month");
            let is_locked = s(p, "status") == "locked";
            let changed = matches!(get(p, "intact"), Some(Value::Bool(false)));
            let (code, state) = match (is_locked, changed) {
                (true, true) => ("changed", words::LG_MONTH_CHANGED),
                (true, false) => ("locked", words::LG_MONTH_LOCKED),
                _ => ("open", words::LG_MONTH_OPEN),
            };
            Chip { code, label: format!("{} | {state}", month_label(m)), count: None, href: format!("{CLOSE}?month={m}"), here: m == month }
        })
        .collect();
    let older = if chips.len() > MONTHS_SHOWN { chips.split_off(MONTHS_SHOWN) } else { Vec::new() };
    Close { month, label, locked, ok, posted: c.posted, sum, checks, notes, act, why, integrity, months: chips, older }
}

pub async fn close(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    if let Some(d) = refused(web, who) {
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (periods, integrity) =
        tokio::join!(web.api.get(b.clone(), "/ledger/periods".to_owned()), web.api.get(b.clone(), "/ledger/integrity".to_owned()));
    let periods = match periods {
        Ok(p) => p,
        Err(e) => return api_failed(&e),
    };
    let this_month = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).strftime("%Y-%m").to_string();
    let month = pick_month(&periods, ask.month, &this_month);
    let (check, posted) = tokio::join!(
        web.api.get(b.clone(), format!("/ledger/lock-check?month={month}")),
        web.api.get(b.clone(), format!("/ledger/txns?month={month}&state=posted&limit=1")),
    );
    let (check, posted) = match (check, posted) {
        (Ok(c), Ok(p)) => (c, !items(&p).is_empty()),
        (Err(e), _) | (_, Err(e)) => return api_failed(&e),
    };
    // 영수증 없는 거래는 수만 오니 어느 거래인지 다시 센다. 못 읽으면 옛 화면 찾기로 잇는다
    let wide = if n(&check, "missing_receipts") > 0 {
        let (t, e) = tokio::join!(
            web.api.get(b.clone(), format!("/ledger/txns?month={month}&state=posted&limit=1000")),
            web.api.get(b, "/ledger/entities".to_owned()),
        );
        t.ok().zip(e.ok())
    } else {
        None
    };
    let receipts = wide.as_ref().map(|(t, e)| missing_receipts(t, e));
    let data = CloseData { month, periods: &periods, check: &check, integrity: integrity.as_ref().ok(), posted, receipts };
    let c = close_view(web, &data);
    // 알림의 달 이름은 고른 달이다(주소에 달이 없어도)
    let shown = c.month.clone();
    let ask = Ask { did: ask.did, say: ask.say, n: ask.n, run: ask.run, month: Some(ask.month.unwrap_or(&shown)) };
    let view = LedgerView { nav: nav(None, CLOSE), old: old_links(web), page: Page::Close(Box::new(c)) };
    page(who, CLOSE, words::LG_CLOSE_TITLE, view, &ask)
}
