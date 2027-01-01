//! 회계 「받은 내역」(`/ledger/inbox`) 화면. 봇이 넣은 카드·통장 내역을 거래로 확정하기 전에 보이고 고르는 칸이다.

use super::*;

/// 받은 내역의 분류 고르기: 비어 있는 「선택」과 보류·부가세를 뺀 계정, 종류마다. `on` 을 미리 고른다.
pub(super) fn inbox_category_select(accounts: &Value, on: &str) -> R<String> {
    let mut groups = String::new();
    for (t, name) in TYPE_NAMES {
        let opts: String = items(accounts)?
            .iter()
            .filter(|a| sk(a, "type") == t && !sk(a, "code").ends_with(HOLD_SUFFIX) && sk(a, "vat").is_empty())
            .filter(|a| !truthy(get(a, "archived").unwrap_or(&Value::Null)))
            .map(|a| option(sk(a, "code"), sk(a, "name"), sk(a, "code") == on, ""))
            .collect();
        if !opts.is_empty() {
            groups += &format!(r#"<optgroup label="{name}">{opts}</optgroup>"#);
        }
    }
    Ok(format!(r#"<label>분류<select name="account" required>{}{groups}</select></label>"#, option("", "선택", on.is_empty(), "")))
}

/// 확인 필요한 까닭(DB `inbox_pick` 의 wait) `(값, 묶음 이름, 막힌 까닭)`. 이 순서로 보인다. 결제수단 모름(instrument)은 위 「결제수단 연결」이 맡는다.
/// 묶음 이름이 까닭을 다 말하면 글은 비운다(같은 금액은 줄마다 적는다). 큰 금액의 글은 상한을 알 때 화면이 만든다.
/// door 는 바깥 문의 에이전트 앱이 넣은 줄이다(자동 확정에 들지 않는다). 다른 까닭이 없을 때만 이 묶음에 든다.
pub(super) const WAITS: [(&str, &str, &str); 6] = [
    ("same", "장부에 같은 금액", ""),
    ("category", "분류 못 정함", ""),
    ("gateway", "결제 통로 이름뿐", "토스페이처럼 결제 통로 이름만 있어서 가게를 알 수 없어요."),
    ("large", "큰 금액", ""),
    ("locked", "마감한 달", "마감한 달의 내역이에요. 넣으려면 마감 화면에서 그 달 마감을 먼저 취소해요."),
    ("door", "앱이 넣은 내역", ""),
];

pub(super) fn inbox_key(r: &Value) -> String {
    let key = Value::dict([
        ("import_id", get(r, "import_id").cloned().unwrap_or(Value::Null)),
        ("row_no", get(r, "row_no").cloned().unwrap_or(Value::Null)),
    ]);
    e(&json::dumps(&key, false, false))
}

pub(super) fn inbox_entity_select(entities: &Value, on: &str) -> R<String> {
    let ents: String = items(entities)?
        .iter()
        .filter(|x| !truthy(get(x, "archived").unwrap_or(&Value::Null)))
        .map(|x| option(sk(x, "code"), sk(x, "name"), on == sk(x, "code"), ""))
        .collect();
    Ok(format!(r#"<label>개인/사업<select name="entity">{}{ents}</select></label>"#, option("", "선택 안 함", on.is_empty(), "")))
}

/// 받은 줄 하나(`rowfix`): 요약 줄을 누르면 아래에 분류·개인/사업 고르기와 확정·제외가 펼쳐진다.
/// 분류는 자동 판단(plan) 또는 규칙 제안을 미리 고른다. `repeat` 이면(같은 거래처가 여럿) 「다음에도 같은 분류」를 켜 둔다.
pub(super) fn inbox_row(r: &Value, accounts: &Value, entities: &Value, repeat: bool) -> R<String> {
    let plan = get(r, "plan").ok().filter(|v| matches!(v, Value::Dict(_)));
    let suggest = get(r, "suggest").ok().filter(|v| matches!(v, Value::Dict(_)));
    let wait = plan.map(|p| sk(p, "wait")).unwrap_or("");
    let (acc_on, ent_on) = match (plan.map(|p| sk(p, "account")).filter(|a| !a.is_empty()), suggest) {
        (Some(a), _) => (a, plan.map(|p| sk(p, "entity")).unwrap_or("")),
        (None, Some(g)) => (sk(g, "account"), sk(g, "entity")),
        (None, None) => ("", ""),
    };
    let same = match get(r, "same") {
        Ok(Value::List(x)) => x.first().map(str_of),
        _ => None,
    };
    // 에이전트 앱이 넣은 줄(`by` = 그 앱의 이름표)은 끝에 적는다. 어느 묶음에 들어도 보인다
    let by = if sk(r, "by").is_empty() { String::new() } else { format!("앱\u{a0}{}", sk(r, "by")) };
    let sub = [sk(r, "instrument"), hour_min(sk(r, "time")), sk(r, "kind"), sk(r, "category_hint"), sk(r, "memo"), &by]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" | ");
    let cp = sk(r, "counterparty");
    let gateway = truthy(get(r, "gateway").unwrap_or(&Value::Null));
    let rule_on = repeat && !gateway && !cp.trim().is_empty();
    let same_part = match &same {
        Some(id) => format!(
            r#"<p class="lhint">내역에 <a href="/ledger/txn/{id}">같은 금액 거래</a>가 있어요. 같은 거래면 받은 줄은 넣지 않고 그 거래에 이어요.</p>"#
        ),
        None => String::new(),
    };
    let (pri, rest) = match (wait, &same) {
        ("locked", _) => (String::new(), r#"<button type="button" data-act="inb-skip">제외</button>"#.to_owned()),
        (_, Some(_)) => (
            r#"<button type="button" data-act="inb-same" class="pri">같은 거래</button>"#.to_owned(),
            r#"<button type="button" data-act="inb-one">따로 확정</button><button type="button" data-act="inb-skip">제외</button>"#
                .to_owned(),
        ),
        _ => (
            r#"<button type="button" data-act="inb-one" class="pri">확정</button>"#.to_owned(),
            r#"<button type="button" data-act="inb-skip">제외</button>"#.to_owned(),
        ),
    };
    let form = if wait == "locked" {
        format!(r#"<p class="acts">{rest}</p><p class="msg" role="status"></p>"#)
    } else {
        format!(
            r#"{same_part}<div class="lgform">{}{}<label class="lrule"><input type="checkbox" name="save"{}>이 거래처는 다음에도 같은 분류</label><label class="lpat">거래처 키워드<input name="pattern" maxlength="100" value="{}"></label><p class="acts">{pri}{rest}</p><p class="msg" role="status"></p></div>"#,
            inbox_category_select(accounts, acc_on)?,
            inbox_entity_select(entities, ent_on)?,
            if rule_on { " checked" } else { "" },
            e(cp.trim()),
        )
    };
    let attrs = format!(
        r#" data-row="{}" data-side="{}"{}"#,
        inbox_key(r),
        e(sk(r, "side")),
        same.as_ref().map(|id| format!(r#" data-same="{id}""#)).unwrap_or_default()
    );
    Ok(rowfix(&short_day(sk(r, "date")), if cp.is_empty() { "거래처 없음" } else { cp }, &e(&sub), &signed(nk(r, "amount")), &form, &attrs))
}

/// 받은 내역 화면(2026-12-07 다시 짬). 위에서 아래로 읽는다:
/// 1 요약 한 줄(자동 분류, 확인 필요, 결제수단 연결 건수)과 「N건 확정」 단추 하나, 2 결제수단 연결, 3 분류 짝짓기(봇 분류 이름을 장부 분류에),
/// 4 확인 필요(까닭별 묶음, 줄을 누르면 그 아래에서 고침), 5 자동 분류(분류별 묶음, 접어 둠), 6 최근 확정 묶음(마감 전까지 취소).
pub fn ledger_inbox(inbox: &Value, accounts: &Value, entities: &Value, waiting: usize) -> R<String> {
    let rows = items(get(inbox, "rows")?)?;
    let unknown = items(get(inbox, "unknown")?)?;
    let labels = get(inbox, "labels").ok().map(items).transpose()?.unwrap_or(&[]);
    let runs = get(inbox, "runs").ok().map(items).transpose()?.unwrap_or(&[]);
    let auto_max = get(inbox, "auto_max").ok().map(n).unwrap_or(0);
    let names: HashMap<&str, &str> = items(accounts)?.iter().map(|a| (sk(a, "code"), sk(a, "name"))).collect();
    let wait_of = |r: &Value| -> String {
        match get(r, "plan") {
            Ok(p @ Value::Dict(_)) => sk(p, "wait").to_owned(),
            // 판단이 없는 옛 답: 결제수단을 모르면 연결부터, 아니면 사람이 본다
            _ if sk(r, "account").is_empty() => "instrument".to_owned(),
            _ => "category".to_owned(),
        }
    };
    let known: Vec<&Value> = rows.iter().filter(|r| wait_of(r) != "instrument").collect();
    let auto: Vec<&Value> = known.iter().copied().filter(|r| wait_of(r).is_empty()).collect();
    let check: Vec<&Value> = known.iter().copied().filter(|r| !wait_of(r).is_empty()).collect();
    let unknown_n: i128 = unknown.iter().map(|u| nk(u, "count")).sum();
    // 같은 거래처가 확인 필요에 둘 이상이면 「다음에도 같은 분류」를 켜 둔다
    let mut seen: HashMap<(String, &str), usize> = HashMap::new();
    for r in &check {
        *seen.entry((sk(r, "counterparty").trim().to_owned(), sk(r, "side"))).or_default() += 1;
    }
    let repeat = |r: &Value| seen.get(&(sk(r, "counterparty").trim().to_owned(), sk(r, "side"))).is_some_and(|c| *c > 1);
    let mut body = String::new();
    if !rows.is_empty() {
        let auto_total: i128 = auto.iter().map(|r| nk(r, "amount")).sum();
        let act = if auto.is_empty() {
            String::new()
        } else {
            format!(r#"<button type="button" class="pri" data-act="inb-auto" data-expect="{}">{}건 확정</button>"#, auto.len(), auto.len())
        };
        let mut cells = vec![
            ("자동 분류", format!("{}건", auto.len())),
            ("자동 분류 합계", signed(auto_total)),
            ("확인 필요", format!("{}건", check.len())),
        ];
        if unknown_n > 0 {
            cells.push(("결제수단 연결", format!("{unknown_n}건")));
        }
        body += &format!(
            r#"<section class="card lsec linsum"><h2>받은 내역 <span class="c">{}</span></h2>{}<p class="msg" role="status"></p></section>"#,
            rows.len(),
            sumline(&cells, &act)
        );
    }
    if !unknown.is_empty() {
        let money: String = items(accounts)?
            .iter()
            .filter(|a| matches!(sk(a, "type"), "asset" | "liability") && sk(a, "vat").is_empty())
            .filter(|a| !truthy(get(a, "archived").unwrap_or(&Value::Null)))
            .map(|a| option(sk(a, "code"), sk(a, "name"), false, ""))
            .collect();
        let lis: String = unknown
            .iter()
            .map(|u| {
                format!(
                    r#"<li data-label="{}"><span class="lw"><b>{}</b><small>{}건</small></span><label>통장/카드<select name="account" required>{}{money}</select></label><button type="button" data-act="inst" class="pri">연결</button><p class="msg" role="status"></p></li>"#,
                    e(sk(u, "label")),
                    e(sk(u, "label")),
                    nk(u, "count"),
                    option("", "선택", true, "")
                )
            })
            .collect();
        body += &format!(
            r#"<section class="card lsec"><h2>결제수단 연결 <span class="c">{}</span></h2><p class="sub">처음 보는 카드나 통장이에요. 어느 계정인지 한 번 고르면 다음부터 알아서 맞춰요.</p><ul class="linst">{lis}</ul></section>"#,
            unknown.len()
        )
    }
    if !labels.is_empty() {
        let lis: String = labels
            .iter()
            .map(|l| {
                let side = if sk(l, "side") == "in" { "수입" } else { "지출" };
                Ok(format!(
                    r#"<li data-label="{}" data-side="{}"><span class="lw"><b>{}</b><small>{side} {}건</small></span>{}<button type="button" data-act="inb-map" class="pri">연결</button><p class="msg" role="status"></p></li>"#,
                    e(sk(l, "label")),
                    e(sk(l, "side")),
                    e(sk(l, "label")),
                    nk(l, "count"),
                    inbox_category_select(accounts, "")?
                ))
            })
            .collect::<R<Vec<_>>>()?
            .concat();
        body += &format!(
            r#"<section class="card lsec"><h2>분류 짝짓기 <span class="c">{}</span></h2><ul class="linst lmaps">{lis}</ul></section>"#,
            labels.len()
        );
    }
    if !check.is_empty() {
        let mut groups = String::new();
        for (w, name, hint) in WAITS {
            let mut these: Vec<&Value> = check.iter().copied().filter(|r| wait_of(r) == w).collect();
            if these.is_empty() {
                continue;
            }
            these.sort_by(|a, b| sk(a, "counterparty").trim().cmp(sk(b, "counterparty").trim()).then(sk(a, "date").cmp(sk(b, "date"))));
            let total: i128 = these.iter().map(|r| nk(r, "amount")).sum();
            let hint =
                if w == "large" && auto_max > 0 { format!("{}원보다 큰 금액이에요.", won(auto_max)) } else { hint.to_owned() };
            let list: String = these.iter().map(|r| inbox_row(r, accounts, entities, repeat(r))).collect::<R<Vec<_>>>()?.concat();
            let list = if hint.is_empty() { list } else { format!(r#"<p class="lhint">{}</p>{list}"#, e(&hint)) };
            groups += &grp(name, &format!("{}건", these.len()), &signed(total), &list, true, &format!(r#" data-wait="{w}""#));
        }
        // 위 표에 없는 까닭(새 값)은 한 묶음으로 모은다
        let other: Vec<&Value> = check.iter().copied().filter(|r| !WAITS.iter().any(|x| x.0 == wait_of(r))).collect();
        if !other.is_empty() {
            let total: i128 = other.iter().map(|r| nk(r, "amount")).sum();
            let list: String = other.iter().map(|r| inbox_row(r, accounts, entities, repeat(r))).collect::<R<Vec<_>>>()?.concat();
            groups += &grp("그 밖", &format!("{}건", other.len()), &signed(total), &list, true, "");
        }
        body += &format!(r#"<section class="card lsec"><h2>확인 필요 <span class="c">{}</span></h2>{groups}</section>"#, check.len());
    }
    if !auto.is_empty() {
        let mut order: Vec<&str> = Vec::new();
        let mut by: HashMap<&str, Vec<&Value>> = HashMap::new();
        for r in &auto {
            let acc = get(r, "plan").map(|p| sk(p, "account")).unwrap_or("");
            if !by.contains_key(acc) {
                order.push(acc);
            }
            by.entry(acc).or_default().push(r);
        }
        order.sort_by_key(|k| std::cmp::Reverse(by[k].len()));
        let mut groups = String::new();
        for k in order {
            let these = &by[k];
            let total: i128 = these.iter().map(|r| nk(r, "amount")).sum();
            let list: String = these.iter().map(|r| inbox_row(r, accounts, entities, false)).collect::<R<Vec<_>>>()?.concat();
            groups += &grp(names.get(k).copied().unwrap_or(k), &format!("{}건", these.len()), &signed(total), &list, false, "");
        }
        body += &format!(r#"<section class="card lsec"><h2>자동 분류 <span class="c">{}</span></h2>{groups}</section>"#, auto.len());
    }
    if !runs.is_empty() {
        let lis: String = runs
            .iter()
            .map(|u| {
                let locked = truthy(get(u, "locked").unwrap_or(&Value::Null));
                let (note, act) = if locked {
                    (" | 마감한 달이 있어 취소할 수 없어요", "")
                } else {
                    ("", r#"<button type="button" data-act="inb-undo">취소</button>"#)
                };
                Ok(format!(
                    r#"<li data-run="{}"><span class="lw"><b>{}건 확정</b><small>{}{note}</small></span>{}{act}<p class="msg" role="status"></p></li>"#,
                    nk(u, "run"),
                    nk(u, "n"),
                    e(&short_time(get(u, "at")?)?),
                    signed(nk(u, "total")),
                ))
            })
            .collect::<R<Vec<_>>>()?
            .concat();
        body += &format!(
            r#"<section class="card lsec"><h2>최근 확정</h2><p class="sub">취소하면 그 거래는 취소되고 내역은 다시 여기로 돌아와요.</p><ul class="lruns">{lis}</ul></section>"#
        );
    }
    if body.is_empty() {
        body =
            r#"<section class="card"><p class="m">새로 받은 내역이 없어요. 명세서를 정리해 보내면 여기에 나와요.</p></section>"#.to_owned();
    }
    Ok(format!(
        r#"{}<div class="lsheet fields linbox" data-picks="{}">{body}<p class="msg" role="status"></p></div>"#,
        head("/ledger/inbox", waiting),
        picks_json(accounts, entities)?
    ))
}
