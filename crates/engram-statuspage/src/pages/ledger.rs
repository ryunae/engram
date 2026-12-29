//! 장부(`/ledger`, 모듈 ledger) 화면. 가계부처럼 적고(날짜·금액·통장/카드·분류), 저장은 복식(API 가 줄 둘로 바꾼다).
//!
//! 화면 여섯: 입력(`/ledger`), 검토(`/ledger/review`), 보고서(`/ledger/report`), 마감(`/ledger/close`), 잔액(`/ledger/balances`),
//! 계정(`/ledger/accounts`), 찾기(`/ledger/find`)와
//! 거래 하나(`/ledger/txn/<번호>`). 동작은 ledger.js 가 `POST /ledger/act` 로 보낸다(`edits::ledger_act`).
//! 장부는 주인 기기에서만 보이고, 금액은 이 화면 밖(대시보드, 로그)에 내지 않는다.

use std::collections::{HashMap, HashSet};

use super::*;

mod inbox;
#[cfg(test)]
mod tests;

pub use inbox::ledger_inbox;

/// 화면 위 탭(주소, 이름).
const TABS: [(&str, &str); 7] = [
    ("/ledger", "내역"),
    ("/ledger/review", "검토"),
    ("/ledger/inbox", "받은 내역"),
    ("/ledger/report", "통계"),
    ("/ledger/close", "마감"),
    ("/ledger/balances", "잔액"),
    ("/ledger/accounts", "계정"),
];
/// 이관 때 흐름과 분류가 어긋난 줄을 받아 둔 계정. 코드가 이 꼴이면 「이관 보류」로 따로 보인다.
const HOLD_SUFFIX: &str = ".MIGRATE.HOLD";
const TYPE_NAMES: [(&str, &str); 5] =
    [("asset", "자산"), ("liability", "부채"), ("equity", "자본"), ("income", "수입"), ("expense", "지출")];

/// 정수 칸(없거나 다른 꼴이면 0).
fn n(v: &Value) -> i128 {
    match v {
        Value::Int(s) => s.parse().unwrap_or(0),
        Value::Float(f) if f.is_finite() => *f as i128,
        _ => 0,
    }
}

fn nk(v: &Value, k: &str) -> i128 {
    get(v, k).map(n).unwrap_or(0)
}

fn sk<'a>(v: &'a Value, k: &str) -> &'a str {
    match get(v, k) {
        Ok(Value::Str(s)) => s,
        _ => "",
    }
}

/// `12,345` 꼴(음수는 앞에 −).
pub fn won(x: i128) -> String {
    let digits = x.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if x < 0 { format!("-{out}") } else { out }
}

/// 부호를 붙인 금액(들어온 돈 +, 나간 돈 −)과 그 칸 class.
fn signed(x: i128) -> String {
    let cls = if x > 0 {
        "in"
    } else if x < 0 {
        "out"
    } else {
        "zero"
    };
    let text = if x > 0 { format!("+{}", won(x)) } else { won(x) };
    format!(r#"<span class="amt {cls}">{text}</span>"#)
}

fn type_name(t: &str) -> &str {
    TYPE_NAMES.iter().find(|x| x.0 == t).map_or(t, |x| x.1)
}

/// 거래를 가계부 한 줄로 본다: 통장·카드 줄(자산·부채)의 합이 이 거래로 오간 돈이고, 나머지 줄이 분류다.
/// 통장끼리 옮긴 것(합 0)은 「이체」로, 첫 통장 줄의 금액을 보인다.
struct Row {
    amount: i128,
    what: String,
    via: String,
    transfer: bool,
    hold: bool,
}

fn row_of(t: &Value) -> R<Row> {
    let lines = items(get(t, "lines")?).unwrap_or(&[]);
    let (mut money, mut cats) = (Vec::new(), Vec::new());
    // 부가세 줄(부가세대급금·예수금)은 통장·카드로도 분류로도 세지 않는다. 통장 금액이 세액을 품은 돈이다
    for l in lines.iter().filter(|l| sk(l, "vat").is_empty()) {
        if matches!(sk(l, "type"), "asset" | "liability") { money.push(l) } else { cats.push(l) }
    }
    let name = |l: &&Value| {
        let n = sk(l, "account_name");
        if n.is_empty() { sk(l, "account").to_owned() } else { n.to_owned() }
    };
    let sum: i128 = money.iter().map(|l| nk(l, "amount")).sum();
    let hold = lines.iter().any(|l| sk(l, "account").ends_with(HOLD_SUFFIX));
    if cats.is_empty() && money.len() >= 2 {
        let from = money.iter().find(|l| nk(l, "amount") < 0).map(name).unwrap_or_default();
        let to = money.iter().find(|l| nk(l, "amount") > 0).map(name).unwrap_or_default();
        let amount = money.iter().map(|l| nk(l, "amount")).filter(|a| *a > 0).sum();
        return Ok(Row { amount, what: "이체".to_owned(), via: format!("{from}에서 {to}로"), transfer: true, hold });
    }
    let what = cats.iter().map(name).collect::<Vec<_>>().join(", ");
    let via = money.iter().map(name).collect::<Vec<_>>().join(", ");
    // 통장·카드 줄이 없는 거래(이관 보류·조정)는 분류 쪽 합의 반대로 본다
    let amount = if money.is_empty() { -cats.iter().map(|l| nk(l, "amount")).sum::<i128>() } else { sum };
    Ok(Row { amount, what, via, transfer: false, hold })
}

/// 날짜 `YYYY-MM-DD` 를 `11.30` 으로.
/// 받은 내역의 시각은 시:분까지만 보인다(`08:30:00` 은 `08:30`). 다른 모양은 그대로 둔다.
fn hour_min(t: &str) -> &str {
    let b = t.as_bytes();
    if b.len() == 8 && b[2] == b':' && b[5] == b':' { &t[..5] } else { t }
}

fn short_day(d: &str) -> String {
    match (d.get(5..7), d.get(8..10)) {
        (Some(m), Some(dd)) => format!("{}.{}", m.trim_start_matches('0'), dd),
        _ => d.to_owned(),
    }
}

/// 거래 한 줄(목록). 누르면 거래 화면으로 간다.
fn txn_li(t: &Value, extra: &str, attrs: &str) -> R<String> {
    let r = row_of(t)?;
    let id = str_of(get(t, "id")?);
    let (state, review) = (sk(t, "state"), sk(t, "review"));
    let mut tags = String::new();
    if state == "draft" {
        tags += r#"<span class="lbadge">임시</span>"#;
    }
    if state == "void" {
        tags += r#"<span class="lbadge off">취소</span>"#;
    }
    if r.hold {
        tags += r#"<span class="lbadge warn">가져오기 보류</span>"#;
    } else if review == "needs_review" && state != "void" {
        tags += r#"<span class="lbadge warn">검토 필요</span>"#;
    } else if review == "unverified" && state != "void" {
        tags += r#"<span class="lbadge off">확인 못 함</span>"#;
    }
    let head = [sk(t, "counterparty"), sk(t, "memo")].into_iter().find(|s| !s.is_empty()).unwrap_or(&r.what).to_owned();
    let sub = if r.transfer {
        r.via.clone()
    } else {
        [r.what.as_str(), r.via.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" | ")
    };
    let amt = if r.transfer { format!(r#"<span class="amt zero">{}</span>"#, won(r.amount)) } else { signed(r.amount) };
    Ok(format!(
        r#"<li class="ltx{}"{attrs}><a href="/ledger/txn/{id}"><span class="ld">{}</span><span class="lw"><b>{}</b><small>{}{tags}</small></span>{amt}{}</a>{extra}</li>"#,
        if state == "void" { " void" } else { "" },
        e(&short_day(sk(t, "date"))),
        e(&head),
        e(&sub),
        icon("chevron-right")
    ))
}

/// 위 탭과 제목. `waiting` 은 검토할 거래 수(초안 + 검토 필요).
fn head(here: &str, waiting: usize) -> String {
    let links: String = TABS
        .iter()
        .map(|(h, name)| {
            let count = if *h == "/ledger/review" && waiting > 0 { format!(r#" <span class="c">{waiting}</span>"#) } else { String::new() };
            format!(r#"<a href="{h}"{}>{name}{count}</a>"#, if *h == here { r#" class="on" aria-current="page""# } else { "" })
        })
        .collect();
    format!(r#"{}<div class="seg ltabs" role="navigation" aria-label="회계 메뉴">{links}</div>"#, page_head("회계", ""))
}

/// 화면 JS 가 고치기 칸을 만들 때 쓰는 계정·주체 목록. `[[코드, 이름, 종류]…]`, `[[코드, 이름]…]`.
fn picks_json(accounts: &Value, entities: &Value) -> R<String> {
    let acc = items(accounts)?
        .iter()
        .map(|a| Value::List(vec![Value::str(sk(a, "code")), Value::str(sk(a, "name")), Value::str(sk(a, "type"))]))
        .collect();
    let ent = items(entities)?
        .iter()
        .filter(|x| !truthy(get(x, "archived").unwrap_or(&Value::Null)))
        .map(|x| Value::List(vec![Value::str(sk(x, "code")), Value::str(sk(x, "name"))]))
        .collect();
    Ok(e(&json::dumps(&Value::dict([("accounts", Value::List(acc)), ("entities", Value::List(ent))]), false, false)))
}

fn option(value: &str, text: &str, on: bool, attrs: &str) -> String {
    format!(r#"<option value="{}"{}{attrs}>{}</option>"#, e(value), if on { " selected" } else { "" }, e(text))
}

/// 계정 고르기 칸. `types` 의 종류만, 종류마다 묶는다.
fn account_select(name: &str, accounts: &Value, types: &[&str], label: &str) -> R<String> {
    let mut groups = String::new();
    for t in types {
        let opts: String = items(accounts)?
            .iter()
            .filter(|a| sk(a, "type") == *t && !sk(a, "code").ends_with(HOLD_SUFFIX))
            .map(|a| option(sk(a, "code"), sk(a, "name"), false, &format!(r#" data-type="{t}""#)))
            .collect();
        if !opts.is_empty() {
            groups += &format!(r#"<optgroup label="{}">{opts}</optgroup>"#, type_name(t));
        }
    }
    Ok(format!(r#"<label>{label}<select name="{name}" required><option value="">선택</option>{groups}</select></label>"#))
}

fn entity_select(entities: &Value) -> R<String> {
    let opts: String = items(entities)?
        .iter()
        .filter(|x| !truthy(get(x, "archived").unwrap_or(&Value::Null)))
        .enumerate()
        .map(|(i, x)| option(sk(x, "code"), sk(x, "name"), i == 0, ""))
        .collect();
    Ok(format!(r#"<label>개인/사업<select name="entity"><option value="">선택 안 함</option>{opts}</select></label>"#))
}

/// 입력 칸(가계부식). 지출·수입을 고르면 분류 칸이 그 종류만 보인다(ledger.js).
fn entry_form(accounts: &Value, entities: &Value, today: Date) -> R<String> {
    Ok(format!(
        r#"<form class="ladd card" id="ladd" autocomplete="off"><h2>내역 추가</h2>
<div class="seg ldir" role="radiogroup" aria-label="종류"><label><input type="radio" name="dir" value="out" checked>지출</label><label><input type="radio" name="dir" value="in">수입</label><label><input type="radio" name="dir" value="move">이체</label></div>
<label>금액<input name="amount" inputmode="numeric" pattern="[0-9,]*" placeholder="0" required></label>
<div class="lday"><label>날짜<input name="date" value="{today}" inputmode="numeric" pattern="\d{{4}}-\d{{2}}-\d{{2}}" placeholder="YYYY-MM-DD" required></label><button type="button" data-day="0">오늘</button><button type="button" data-day="-1">어제</button></div>
{}{}{}
<label>거래처<input name="counterparty" maxlength="200"></label>
<label>메모<input name="memo" maxlength="500"></label>
<details class="lvat"><summary>부가세</summary><label>세액<input name="vat" inputmode="numeric" pattern="[0-9,]*" placeholder="0"></label><button type="button" data-vat>10% 계산</button></details>
<p class="acts"><button type="submit" class="pri">저장</button><button type="submit" name="draft" value="1">임시 저장</button></p><p class="msg" role="status"></p></form>"#,
        account_select("account", accounts, &["asset", "liability"], "통장/카드")?,
        account_select("category", accounts, &["expense", "income", "asset", "liability", "equity"], "분류")?,
        entity_select(entities)?,
    ))
}

/// `YYYY-MM` 에서 달을 더한다.
pub fn month_add(m: &str, k: i32) -> String {
    let y: i32 = m.get(..4).and_then(|y| y.parse().ok()).unwrap_or(2026);
    let mo: i32 = m.get(5..7).and_then(|x| x.parse().ok()).unwrap_or(1);
    let t = y * 12 + (mo - 1) + k;
    format!("{:04}-{:02}", t.div_euclid(12), t.rem_euclid(12) + 1)
}

fn month_label(m: &str) -> String {
    match (m.get(..4), m.get(5..7)) {
        (Some(y), Some(mo)) => format!("{y}년 {}월", mo.trim_start_matches('0')),
        _ => m.to_owned(),
    }
}

/// 달 바꾸기 줄.
fn month_bar(base: &str, m: &str) -> String {
    let (prev, next) = (month_add(m, -1), month_add(m, 1));
    format!(
        r#"<div class="lmonth"><a class="arr" href="{base}?month={prev}" aria-label="{} 보기">{}</a><b>{}</b><a class="arr" href="{base}?month={next}" aria-label="{} 보기">{}</a></div>"#,
        month_label(&prev),
        icon("chevron-left"),
        month_label(m),
        month_label(&next),
        icon("chevron-right")
    )
}

/// 요약 칸의 지난달 비교 한 줄. `base` 는 "10월" 이나 "10월 이맘때"(이번 달은 지난달의 같은 날까지와 견준다).
/// 좁은 칸에서는 "~보다" 뒤에서만 줄이 바뀌게 두 조각으로 나눈다.
fn versus(now: i128, before: i128, base: &str) -> String {
    let d = now - before;
    let said = match d {
        0 => format!("<span>{base}{} 같음</span>", if base.ends_with('월') { "과" } else { "와" }),
        d if d > 0 => format!("<span>{base}보다</span> <span>{} 많음</span>", won(d)),
        d => format!("<span>{base}보다</span> <span>{} 적음</span>", won(-d)),
    };
    format!(r#"<small class="lvs">{said}</small>"#)
}

/// 숫자 셋(수입·지출·순). `before` 는 견줄 지난달의 (수입, 지출, 부르는 말)이고, 없으면 비교 줄을 적지 않는다.
/// 모양은 공용 숫자 칸(`stats`)이다.
fn totals(income: i128, expense: i128, before: Option<(i128, i128, &str)>) -> String {
    let vs = |now: i128, pick: fn(i128, i128) -> i128| before.map_or(String::new(), |(i, x, base)| versus(now, pick(i, x), base));
    stats(&[
        ("수입", format!(r#"<b class="amt in">{}</b>"#, won(income)), vs(income, |i, _| i)),
        ("지출", format!(r#"<b class="amt out">{}</b>"#, won(expense)), vs(expense, |_, x| x)),
        ("차액", format!(r#"<b class="amt">{}</b>"#, won(income - expense)), vs(income - expense, |i, x| i - x)),
    ])
}

/// 이 달 내역을 날짜별로 묶는다(받은 순서 그대로, 같은 날이 이어지면 한 묶음). 머리는 날짜와 요일, 건수, 그날 오간 돈(이체 뺌)이다.
fn day_groups(txns: &[Value]) -> R<String> {
    let mut out = String::new();
    let mut i = 0;
    while i < txns.len() {
        let day = sk(&txns[i], "date");
        let mut j = i;
        while j < txns.len() && sk(&txns[j], "date") == day {
            j += 1;
        }
        let these = &txns[i..j];
        let mut sum = 0;
        for t in these {
            let r = row_of(t)?;
            if !r.transfer && sk(t, "state") != "void" {
                sum += r.amount;
            }
        }
        let label = match Date::of(day) {
            Ok(d) => format!("{}월 {}일 {}", d.m, d.d, weekday_of(d)),
            Err(_) => day.to_owned(),
        };
        let rows: String = these.iter().map(|t| txn_li(t, "", "")).collect::<R<Vec<_>>>()?.concat();
        out += &format!(r#"{}<ul class="ltxs">{rows}</ul>"#, ghead(&label, &format!("{}건", these.len()), &signed(sum)));
        i = j;
    }
    Ok(if out.is_empty() { out } else { format!(r#"<div class="ldays">{out}</div>"#) })
}

/// 입력 화면: 이 달의 합계, 적기 칸, 이 달 거래. `prev` 는 지난달 합계(`total`)를 든 답이다.
/// 보는 달이 이번 달이면 `prev` 는 지난달의 같은 날까지라, 비교 줄에 "이맘때"를 적는다. 지난달에 수입도 지출도 없으면 견주지 않는다.
#[allow(clippy::too_many_arguments)]
pub fn ledger_home(
    month: &str,
    today: Date,
    txns: &Value,
    pnl: &Value,
    prev: &Value,
    accounts: &Value,
    entities: &Value,
    waiting: usize,
) -> R<String> {
    // 계정이 하나도 없으면 적을 수 없다. 입력 칸 대신 시작 세트 단추 하나를 둔다(첫 이용자 길, 빈 DB 걷기 시험)
    if !items(accounts)?.iter().any(|a| !truthy(get(a, "archived").unwrap_or(&Value::Null))) {
        return Ok(format!(
            r#"{}<div class="lsheet fields lhome"><section class="card lstart"><h2>회계 시작하기</h2><p class="sub">{}</p><p class="acts"><button type="button" class="pri" data-act="starter">시작 세트 만들기</button></p><p class="msg" role="status"></p></section></div>"#,
            head("/ledger", waiting),
            e(&crate::edits::STARTER.iter().map(|x| x.1).collect::<Vec<_>>().join(", "))
        ));
    }
    let total = get(pnl, "total")?;
    let before = get(prev, "total").ok().filter(|t| truthy(t)).map(|t| (nk(t, "income"), nk(t, "expense")));
    let prev_month = month_add(month, -1);
    let base = format!(
        "{}월{}",
        prev_month.get(5..7).unwrap_or("").trim_start_matches('0'),
        if today.iso().starts_with(month) { " 이맘때" } else { "" }
    );
    let before = before.filter(|b| *b != (0, 0)).map(|(i, x)| (i, x, base.as_str()));
    let list = day_groups(items(txns)?)?;
    let list = if list.is_empty() { r#"<p class="m">이번 달 내역이 없어요</p>"#.to_owned() } else { list };
    let waiting_note = if waiting > 0 {
        format!(r#"<p class="lnote"><a href="/ledger/review">검토할 내역 {waiting}건</a>이 있어요.</p>"#)
    } else {
        String::new()
    };
    Ok(format!(
        r#"{}<div class="lsheet fields lhome" data-picks="{}">{waiting_note}<div class="lgrid"><section class="lmain"><div class="lmrow">{}<button type="button" class="pri lgo" data-go="ladd">내역 추가</button></div>{}<div class="lhrow"><h2 class="lh">이번 달 내역</h2><form class="lq" method="get" action="/ledger/find" role="search"><input type="search" name="q" maxlength="100" placeholder="내역 찾기" aria-label="내역 찾기"></form></div>{list}</section><aside class="lside">{}</aside></div></div>"#,
        head("/ledger", waiting),
        picks_json(accounts, entities)?,
        month_bar("/ledger", month),
        if truthy(total) { totals(nk(total, "income"), nk(total, "expense"), before) } else { String::new() },
        entry_form(accounts, entities, today)?,
    ))
}

/// 줄 자료(고치기 칸이 채운다).
fn lines_attr(t: &Value) -> R<String> {
    let lines = items(get(t, "lines")?).unwrap_or(&[]);
    let out: Vec<Value> = lines
        .iter()
        .map(|l| {
            let mut d = IndexMap::new();
            d.insert("account".to_owned(), Value::str(sk(l, "account")));
            d.insert("amount".to_owned(), Value::Int(nk(l, "amount").to_string()));
            if let Ok(Value::Str(en)) = get(l, "entity") {
                d.insert("entity".to_owned(), Value::str(en));
            }
            if let Ok(p @ Value::Int(_)) = get(l, "project_id") {
                d.insert("project_id".to_owned(), p.clone());
            }
            Value::Dict(d)
        })
        .collect();
    Ok(e(&json::dumps(&Value::List(out), false, false)))
}

fn txn_attrs(t: &Value) -> R<String> {
    Ok(format!(r#" data-id="{}" data-ver="{}" data-lines="{}""#, str_of(get(t, "id")?), str_of(get(t, "version")?), lines_attr(t)?))
}

/// 묶음의 분류 고르기: 보류·부가세 계정을 뺀 모든 계정, 종류마다. `on` 을 미리 고른다.
fn group_account_select(accounts: &Value, on: &str) -> R<String> {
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
    Ok(format!(r#"<label>분류<select name="account" required>{groups}</select></label>"#))
}

/// 묶음의 주체 고르기: 그대로(보내지 않음), 없음(빈 글), 주체들. `on` 이 None 이면 그대로.
fn group_entity_select(entities: &Value, on: Option<&str>) -> R<String> {
    let opts: String = items(entities)?
        .iter()
        .filter(|x| !truthy(get(x, "archived").unwrap_or(&Value::Null)))
        .map(|x| option(sk(x, "code"), sk(x, "name"), on == Some(sk(x, "code")), ""))
        .collect();
    Ok(format!(
        r#"<label>개인/사업<select name="entity">{}{}{opts}</select></label>"#,
        option("=", "그대로", on.is_none(), ""),
        option("", "선택 안 함", on == Some(""), "")
    ))
}

/// 거래처 묶음 하나: 머리(거래처, 건수, 합, 지금 분류), 고르기 칸(규칙이 있으면 그 값을 미리), 거래 목록(펼치기).
fn group_li(g: &Value, by_id: &HashMap<String, &Value>, accounts: &Value, entities: &Value, open: bool) -> R<String> {
    let cp = sk(g, "counterparty");
    let n = nk(g, "n");
    let rule = get(g, "rule").ok().filter(|r| matches!(r, Value::Dict(_)));
    let now_what = [sk(g, "account_name"), sk(g, "entity_name")].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" | ");
    let (acc_on, ent_on, pattern) = match rule {
        Some(r) => (
            if sk(r, "account").is_empty() { sk(g, "account") } else { sk(r, "account") },
            if sk(r, "entity").is_empty() { None } else { Some(sk(r, "entity")) },
            sk(r, "pattern"),
        ),
        None => (sk(g, "account"), None, cp),
    };
    let ids = items(get(g, "items")?)?;
    let pairs: Vec<Value> = ids
        .iter()
        .map(|x| {
            Value::dict([
                ("id", get(x, "id").cloned().unwrap_or(Value::Null)),
                ("version", get(x, "version").cloned().unwrap_or(Value::Null)),
            ])
        })
        .collect();
    // 묶음의 거래가 모두 옛 시트에서 가져온 것이면 「확인 못 함」으로 끝낼 수 있다
    let old = !ids.is_empty()
        && ids.iter().all(|x| by_id.get(&str_of(get(x, "id").unwrap_or(&Value::Null))).is_some_and(|t| sk(t, "source") == "migrate"));
    let mut list = String::new();
    for x in ids {
        if let Some(t) = by_id.get(&str_of(get(x, "id")?)) {
            let extra = r#"<div class="lacts"><button type="button" data-act="ok">확인</button><button type="button" data-act="fix">수정</button></div>"#;
            list += &txn_li(t, extra, &txn_attrs(t)?)?;
        }
    }
    let meta = format!("{n}건 | 현재 {}{}", e(&now_what), if rule.is_some() { r#" <span class="lbadge">규칙 제안</span>"# } else { "" });
    let inner = format!(
        r#"<div class="lgrp" data-items="{}" data-side="{}"><div class="lgform">{}{}<label class="lrule"><input type="checkbox" name="save"{}>다음에도 같은 분류 제안</label><label class="lpat">거래처 키워드<input name="pattern" maxlength="100" value="{}"></label><p class="acts"><button type="button" data-act="grp-fix" class="pri">일괄 수정</button><button type="button" data-act="grp-ok">{n}건 모두 확인</button>{}</p><p class="msg" role="status"></p></div><ul class="ltxs">{list}</ul></div>"#,
        e(&json::dumps(&Value::List(pairs), false, false)),
        e(sk(g, "side")),
        group_account_select(accounts, acc_on)?,
        group_entity_select(entities, ent_on)?,
        if rule.is_some() { " checked" } else { "" },
        e(pattern),
        if old { r#"<button type="button" data-act="grp-unv">확인 못 함</button>"# } else { "" },
    );
    Ok(grp(if cp.is_empty() { "거래처 없음" } else { cp }, &meta, &signed(nk(g, "total")), &inner, open, ""))
}

/// 검토 화면(2026-12-07 다시 짬). 위에서 아래로: 요약 한 줄, 임시 저장(확정·버리기), 가져오기 보류, 거래처별 묶음(첫 묶음만 펼침,
/// 한 번에 고치기·규칙), 하나씩 볼 것(결제 통로 등), 쓰는 규칙(접힘). 묶음·요약은 공용 부품 grp·sumline 이다.
pub fn ledger_review(waiting: &Value, groups: &Value, rules: &Value, accounts: &Value, entities: &Value) -> R<String> {
    let rows = items(waiting)?;
    let by_id: HashMap<String, &Value> = rows.iter().filter_map(|t| get(t, "id").ok().map(|i| (str_of(i), t))).collect();
    let mut grouped = HashSet::new();
    let mut glist = String::new();
    let (mut ng, mut ngt) = (0, 0);
    for g in items(groups)? {
        for x in items(get(g, "items")?)? {
            grouped.insert(str_of(get(x, "id")?));
        }
        ng += 1;
        ngt += nk(g, "n");
        glist += &group_li(g, &by_id, accounts, entities, ng == 1)?;
    }
    let (mut held, mut drafts, mut check) = (String::new(), String::new(), String::new());
    let (mut nh, mut nd, mut nc) = (0, 0, 0);
    for t in rows {
        let r = row_of(t)?;
        let attrs = txn_attrs(t)?;
        if sk(t, "state") == "draft" {
            nd += 1;
            let id = str_of(get(t, "id")?);
            let extra = format!(
                r#"<div class="lacts"><label class="lpick"><input type="checkbox" name="pick" value="{id}" aria-label="선택"></label><button type="button" data-act="post">확정</button><button type="button" data-act="discard">삭제</button></div>"#
            );
            drafts += &txn_li(t, &extra, &attrs)?;
        } else {
            let extra = if sk(t, "source") == "migrate" && !r.hold {
                r#"<div class="lacts"><button type="button" data-act="ok">확인</button><button type="button" data-act="fix">수정</button><button type="button" data-act="unv">확인 못 함</button></div>"#
            } else {
                r#"<div class="lacts"><button type="button" data-act="ok">확인</button><button type="button" data-act="fix">수정</button></div>"#
            };
            if r.hold {
                nh += 1;
                held += &txn_li(t, extra, &attrs)?;
            } else if !grouped.contains(&str_of(get(t, "id")?)) {
                nc += 1;
                check += &txn_li(t, extra, &attrs)?;
            }
        }
    }
    let mut body = String::new();
    if !rows.is_empty() {
        let mut cells = vec![("검토할 거래", format!("{}건", rows.len()))];
        for (name, k) in [("임시 저장", nd), ("거래처 묶음", ngt), ("개별 확인", nc), ("가져오기 보류", nh)] {
            if k > 0 {
                cells.push((name, format!("{k}건")));
            }
        }
        body += &format!(r#"<section class="card lsec lrevsum"><h2>검토</h2>{}</section>"#, sumline(&cells, ""));
    }
    if nd > 0 {
        body += &format!(
            r#"<section class="card lsec"><h2>임시 저장 <span class="c">{nd}</span></h2><p class="sub">확정해야 통계에 들어가요.</p><p class="acts"><button type="button" data-act="post-picked" class="pri">선택 확정</button><button type="button" data-act="post-all">모두 확정</button></p><ul class="ltxs">{drafts}</ul></section>"#
        );
    }
    if nh > 0 {
        body += &format!(
            r#"<section class="card lsec"><h2>가져오기 보류 <span class="c">{nh}</span></h2><p class="sub">시트에서 가져올 때 분류가 맞지 않은 거래예요. 수정에서 계정을 바꿔 주세요.</p><ul class="ltxs">{held}</ul></section>"#
        );
    }
    if ng > 0 {
        body += &format!(r#"<section class="card lsec"><h2>거래처별 분류 <span class="c">{ngt}</span></h2>{glist}</section>"#);
    }
    if nc > 0 {
        body +=
            &format!(r#"<section class="card lsec"><h2>개별 확인 <span class="c">{nc}</span></h2><ul class="ltxs">{check}</ul></section>"#);
    }
    let rule_rows: String = items(rules)?
        .iter()
        .map(|r| {
            let what = [sk(r, "account_name"), sk(r, "entity_name")].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" | ");
            format!(
                r#"<li data-pattern="{}" data-side="{}"><span class="lw"><b>{}</b><small>{} | {}</small></span><button type="button" data-act="rule-drop">삭제</button></li>"#,
                e(sk(r, "pattern")),
                e(sk(r, "side")),
                e(sk(r, "pattern")),
                if sk(r, "side") == "in" { "수입" } else { "지출" },
                e(&what)
            )
        })
        .collect();
    if !rule_rows.is_empty() {
        let nr = items(rules)?.len();
        let list = format!(r#"<ul class="lrules">{rule_rows}</ul><p class="msg" role="status"></p>"#);
        body += &format!(
            r#"<section class="card lsec"><h2>자동 분류 규칙</h2>{}</section>"#,
            grp("규칙 보기", &format!("{nr}개"), "", &list, false, "")
        );
    }
    if body.is_empty() {
        body = r#"<section class="card"><p class="m">검토할 내역이 없어요</p></section>"#.to_owned();
    }
    Ok(format!(
        r#"{}<div class="lsheet fields lreview" data-picks="{}">{body}<p class="msg" role="status"></p></div>"#,
        head("/ledger/review", rows.len()),
        picks_json(accounts, entities)?
    ))
}

/// 거래 하나: 머리 칸, 줄, 영수증, 동작.
pub fn ledger_txn(t: &Value, accounts: &Value, entities: &Value, waiting: usize) -> R<String> {
    let id = str_of(get(t, "id")?);
    let (state, review) = (sk(t, "state"), sk(t, "review"));
    let r = row_of(t)?;
    let amount = if r.transfer { format!(r#"<span class="amt zero">{}</span>"#, won(r.amount)) } else { signed(r.amount) };
    let mut top = vec![("금액", amount), ("날짜", e(format!("{} {}", sk(t, "date"), hour_min(sk(t, "time"))).trim()))];
    // 확정과 검토 끝은 당연한 상태라 적지 않고, 남은 것만 적는다
    match state {
        "draft" => top.push(("상태", "임시 저장".to_owned())),
        "posted" => {}
        _ => top.push(("상태", "취소".to_owned())),
    }
    let left = match review {
        "needs_review" => "필요",
        "unverified" => "확인 못 함",
        _ => "",
    };
    if state != "void" && !left.is_empty() {
        top.push(("검토", left.to_owned()));
    }
    let mut facts: Vec<(&str, String)> = Vec::new();
    for (k, name) in [("counterparty", "거래처"), ("memo", "메모"), ("void_reason", "취소 사유")] {
        if !sk(t, k).is_empty() {
            facts.push((name, sk(t, k).to_owned()));
        }
    }
    if let Ok(Value::Int(a)) = get(t, "adjusts") {
        facts.push(("원래 거래", format!("#{a}")));
    }
    let facts: String = facts.iter().map(|(k, v)| format!("<dt>{k}</dt><dd>{}</dd>", e(v))).collect();
    let facts = if facts.is_empty() { String::new() } else { format!(r#"<dl class="lfacts">{facts}</dl>"#) };
    let mut lines = String::new();
    for l in items(get(t, "lines")?).unwrap_or(&[]) {
        let a = nk(l, "amount");
        let ent = sk(l, "entity");
        lines += &format!(
            r#"<tr><td>{}</td><td class="num">{}</td><td class="num">{}</td><td>{}</td></tr>"#,
            e(if sk(l, "account_name").is_empty() { sk(l, "account") } else { sk(l, "account_name") }),
            if a > 0 { won(a) } else { String::new() },
            if a < 0 { won(-a) } else { String::new() },
            e(items(entities)?.iter().find(|x| sk(x, "code") == ent).map_or(ent, |x| sk(x, "name"))),
        );
    }
    let receipts: String = items(get(t, "receipts")?)
        .unwrap_or(&[])
        .iter()
        .map(|f| {
            let fid = str_of(get(f, "file_id").unwrap_or(&Value::Null));
            format!(
                r#"<li><a href="/file/{fid}">{}</a>{}</li>"#,
                e(sk(f, "name")),
                if state == "void" {
                    String::new()
                } else {
                    format!(r#"<button type="button" data-act="receipt-drop" data-file="{fid}">삭제</button>"#)
                }
            )
        })
        .collect();
    let receipts = if receipts.is_empty() {
        r#"<p class="m">첨부한 영수증이 없어요</p>"#.to_owned()
    } else {
        format!(r#"<ul class="lfiles">{receipts}</ul>"#)
    };
    let upload = if state == "void" {
        String::new()
    } else {
        r#"<label class="lup"><span>영수증 첨부</span><input type="file" name="receipt" accept="image/*,application/pdf"></label>"#
            .to_owned()
    };
    let acts = match state {
        "draft" => r#"<p class="acts"><button type="button" data-act="post">확정</button><button type="button" data-act="discard">삭제</button></p>"#.to_owned(),
        "posted" => format!(
            r#"<p class="acts">{}<button type="button" data-act="fix">수정</button></p>{}"#,
            if review == "needs_review" { r#"<button type="button" data-act="ok">확인</button>"# } else { r#"<button type="button" data-act="recheck">검토 필요로 표시</button>"# },
            grp(
                "거래 취소",
                "취소한 거래는 통계에서 빠지고 기록은 남아요",
                "",
                r#"<form class="lvoid"><label>취소 사유<input name="reason" maxlength="200" required></label><button type="submit">거래 취소</button></form>"#,
                false,
                r#" data-void="1""#
            )
        ),
        _ => String::new(),
    };
    let title = [sk(t, "counterparty"), sk(t, "memo")].into_iter().find(|s| !s.is_empty()).unwrap_or(&r.what).to_owned();
    Ok(format!(
        r#"{}<div class="lsheet fields ltxn" data-picks="{}"><section class="card"><h2>{}</h2>{}{facts}<h3 class="lh3">줄</h3><div class="scroll"><table class="llines"><thead><tr><th>계정</th><th class="num">차변</th><th class="num">대변</th><th>개인/사업</th></tr></thead><tbody>{lines}</tbody></table></div><div class="lbox" data-id="{id}" data-ver="{}" data-lines="{}">{acts}<p class="msg" role="status"></p></div></section><section class="card"><h2>영수증</h2>{receipts}<div class="lbox" data-id="{id}">{upload}<p class="msg" role="status"></p></div></section></div>"#,
        head("", waiting),
        picks_json(accounts, entities)?,
        e(&title),
        sumline(&top, ""),
        str_of(get(t, "version")?),
        lines_attr(t)?,
    ))
}

/// 그림 세로 눈금의 맨 위 값: 가장 큰 값보다 크거나 같은 1·2·4·5·10 곱. 절반도 딱 떨어진다.
fn nice_top(top: i128) -> i128 {
    let mut p = 10;
    while p * 10 <= top {
        p *= 10;
    }
    [1, 2, 4, 5, 10].into_iter().map(|k| k * p).find(|v| *v >= top).unwrap_or(top)
}

/// 눈금 글자. 만 단위로 떨어지면 `250만` 처럼 줄인다.
fn tick(v: i128) -> String {
    if v >= 10_000 && v % 10_000 == 0 { format!("{}만", won(v / 10_000)) } else { won(v) }
}

/// 월별 수입·지출 묶음 막대. 값은 아래 표에 그대로 있고, 그림은 달끼리 견주는 데 쓴다.
/// 화면 정책이 인라인 style 을 막아 길이는 SVG 속성으로 넣는다. 한 해 열두 달 자리를 늘 둔다.
fn month_chart(year: i32, months: &[Value]) -> String {
    let rows: Vec<(usize, i128, i128)> = months
        .iter()
        .filter_map(|m| {
            let n: usize = sk(m, "month").get(5..7)?.parse().ok()?;
            (1..=12).contains(&n).then(|| (n, nk(m, "income").max(0), nk(m, "expense").max(0)))
        })
        .collect();
    let top = rows.iter().map(|r| r.1.max(r.2)).max().unwrap_or(0);
    if top <= 0 {
        return String::new();
    }
    let top = nice_top(top);
    let mut bars = String::new();
    for (n, i, x) in &rows {
        for (cls, name, v, dx) in [("in", "수입", *i, 2.5), ("out", "지출", *x, 10.5)] {
            if v > 0 {
                let h = (v * 100 / top).clamp(1, 100);
                bars += &format!(
                    r#"<rect class="{cls}" x="{}" y="{}" width="7" height="{h}"><title>{n}월 {name} {}</title></rect>"#,
                    (*n as f64 - 1.0) * 20.0 + dx,
                    100 - h,
                    won(v)
                );
            }
        }
    }
    let best = |f: fn(&(usize, i128, i128)) -> i128| rows.iter().max_by_key(|r| f(r)).map(|r| (r.0, f(r))).unwrap_or((0, 0));
    let ((im, iv), (xm, xv)) = (best(|r| r.1), best(|r| r.2));
    let ticks: String = (1..=12).map(|n| format!("<li>{n}</li>")).collect();
    format!(
        r#"<figure class="lchart"><figcaption><span class="k in"></span>수입<span class="k out"></span>지출</figcaption><div class="lplot"><div class="ly" aria-hidden="true"><span>{}</span><span>{}</span><span>0</span></div><svg class="lbars" viewBox="0 0 240 100" preserveAspectRatio="none" role="img" aria-label="{year}년 월별 수입과 지출 막대 그림. 수입이 가장 큰 달은 {im}월 {}, 지출이 가장 큰 달은 {xm}월 {}. 달마다 값은 아래 표에 있어요."><path class="grid" d="M0 0H240M0 50H240"/>{bars}<path class="base" d="M0 100H240"/></svg><ol class="lx" aria-hidden="true">{ticks}</ol></div></figure>"#,
        tick(top),
        tick(top / 2),
        won(iv),
        won(xv)
    )
}

/// 분류별 표 하나(지출 또는 수입). 큰 것부터, 이름 옆 막대는 가장 큰 분류에 견준 길이, 비중은 합에 견준 값이다.
fn cat_table(title: &str, cls: &str, rows: &[&(&str, &str, i128)]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let sum: i128 = rows.iter().map(|r| r.2).sum();
    let top = rows.iter().map(|r| r.2).max().unwrap_or(0);
    let body: String = rows
        .iter()
        .map(|(_, name, v)| {
            let share = match (*v > 0 && sum > 0).then(|| v * 100 / sum) {
                Some(0) => "1% 미만".to_owned(),
                Some(p) => format!("{p}%"),
                None => String::new(),
            };
            format!(
                r#"<tr><th scope="row"><span class="n">{}</span>{}</th><td class="num">{}</td><td class="num">{share}</td></tr>"#,
                e(name),
                bar(*v, top),
                won(*v)
            )
        })
        .collect();
    format!(
        r#"<div class="scroll"><table class="lrep lcat {cls}"><caption>{title} {}</caption><thead><tr><th scope="col">분류</th><th scope="col" class="num">금액</th><th scope="col" class="num">비중</th></tr></thead><tbody>{body}</tbody></table></div>"#,
        won(sum)
    )
}

/// 보고서: 주체 거름, 월별 손익, 분류별 합, 프로젝트별 손익, 부가세 요약.
pub fn ledger_report(year: i32, entity: &str, pnl: &Value, by_project: &Value, vat: &Value, entities: &Value, waiting: usize) -> R<String> {
    let mut seg = format!(r#"<a href="/ledger/report?year={year}"{}>전체</a>"#, if entity.is_empty() { r#" class="on""# } else { "" });
    for x in items(entities)? {
        let code = sk(x, "code");
        seg += &format!(
            r#"<a href="/ledger/report?year={year}&amp;entity={}"{}>{}</a>"#,
            e(code),
            if code == entity { r#" class="on""# } else { "" },
            e(sk(x, "name"))
        );
    }
    let q = if entity.is_empty() { String::new() } else { format!("&amp;entity={}", e(entity)) };
    let years = format!(
        r#"<div class="lmonth"><a class="arr" href="/ledger/report?year={}{q}" aria-label="{}년 보기">{}</a><b>{year}년</b><a class="arr" href="/ledger/report?year={}{q}" aria-label="{}년 보기">{}</a></div>"#,
        year - 1,
        year - 1,
        icon("chevron-left"),
        year + 1,
        year + 1,
        icon("chevron-right")
    );
    let mut months = String::new();
    for m in items(get(pnl, "months")?).unwrap_or(&[]) {
        let (i, x) = (nk(m, "income"), nk(m, "expense"));
        if i == 0 && x == 0 {
            continue;
        }
        months += &format!(
            r#"<tr><td><a href="/ledger?month={0}">{1}</a></td><td class="num">{2}</td><td class="num">{3}</td><td class="num">{4}</td></tr>"#,
            e(sk(m, "month")),
            e(&month_label(sk(m, "month"))),
            won(i),
            won(x),
            won(i - x)
        );
    }
    let total = get(pnl, "total")?;
    let months = if months.is_empty() {
        r#"<p class="m">확정한 내역이 없어요</p>"#.to_owned()
    } else {
        format!(
            r#"{}<div class="scroll"><table class="lrep" aria-label="월별 수입 지출"><thead><tr><th scope="col">달</th><th scope="col" class="num">수입</th><th scope="col" class="num">지출</th><th scope="col" class="num">차액</th></tr></thead><tbody>{months}</tbody><tfoot><tr><th scope="row">합계</th><th class="num">{}</th><th class="num">{}</th><th class="num">{}</th></tr></tfoot></table></div>"#,
            month_chart(year, items(get(pnl, "months")?).unwrap_or(&[])),
            won(nk(total, "income")),
            won(nk(total, "expense")),
            won(nk(total, "net"))
        )
    };
    let mut cats: Vec<(&str, &str, i128)> = items(get(pnl, "accounts")?)
        .unwrap_or(&[])
        .iter()
        .map(|a| (sk(a, "type"), sk(a, "name"), nk(a, "total")))
        .filter(|x| x.2 != 0)
        .collect();
    cats.sort_by_key(|x| std::cmp::Reverse(x.2));
    let (spent, earned): (Vec<_>, Vec<_>) = cats.iter().partition(|x| x.0 == "expense");
    let cats = if cats.is_empty() {
        String::new()
    } else {
        format!(
            r#"<section class="card"><h2>분류별</h2>{}{}</section>"#,
            cat_table("지출", "out", &spent),
            cat_table("수입", "in", &earned)
        )
    };
    let mut projects = String::new();
    for r in items(get(by_project, "rows")?).unwrap_or(&[]) {
        let name = match get(r, "name")? {
            Value::Str(s) => s.clone(),
            _ if matches!(get(r, "key")?, Value::Null) => "프로젝트 없음".to_owned(),
            _ => "지운 프로젝트".to_owned(),
        };
        projects += &format!(
            r#"<tr><td>{}</td><td class="num">{}</td><td class="num">{}</td><td class="num">{}</td></tr>"#,
            e(&name),
            won(nk(r, "income")),
            won(nk(r, "expense")),
            won(nk(r, "net"))
        );
    }
    let projects = if projects.is_empty() {
        String::new()
    } else {
        format!(
            r#"<section class="card"><h2>프로젝트별</h2><div class="scroll"><table class="lrep" aria-label="프로젝트별"><thead><tr><th scope="col">프로젝트</th><th scope="col" class="num">수입</th><th scope="col" class="num">지출</th><th scope="col" class="num">차액</th></tr></thead><tbody>{projects}</tbody></table></div></section>"#
        )
    };
    let mut vats = String::new();
    for p in items(get(vat, "periods")?).unwrap_or(&[]) {
        let label = match sk(p, "period") {
            "H1" => "1기(1~6월)".to_owned(),
            "H2" => "2기(7~12월)".to_owned(),
            q => format!("{}분기", q.trim_start_matches('Q')),
        };
        vats += &format!(
            r#"<tr{}><td>{label}</td><td class="num">{}</td><td class="num">{}</td><td class="num">{}</td><td class="num">{}</td></tr>"#,
            if sk(p, "period").starts_with('H') { r#" class="lhalf""# } else { "" },
            won(nk(p, "sales_supply")),
            won(nk(p, "output_tax")),
            won(nk(p, "input_tax")),
            won(nk(p, "net"))
        );
    }
    let vat_note = if matches!(get(get(vat, "vat_accounts")?, "input")?, Value::Null) {
        r#"<p class="m">부가세 계정이 없어 세액을 계산하지 못해요</p>"#
    } else {
        ""
    };
    let year_sum = if truthy(total) && (nk(total, "income") != 0 || nk(total, "expense") != 0) {
        sumline(
            &[
                ("수입", format!(r#"<span class="amt in">{}</span>"#, won(nk(total, "income")))),
                ("지출", format!(r#"<span class="amt">{}</span>"#, won(nk(total, "expense")))),
                ("차액", signed(nk(total, "net"))),
            ],
            "",
        )
    } else {
        String::new()
    };
    let drafts = nk(pnl, "drafts");
    let draft_note =
        if drafts > 0 { format!(r#"<p class="lnote">임시 저장 {drafts}건은 빠져 있어요.</p>"#) } else { String::new() };
    Ok(format!(
        r#"{}<div class="lsheet fields lreport"><div class="seg kinds" role="navigation" aria-label="개인/사업">{seg}</div>{years}{year_sum}{draft_note}<section class="card"><h2>월별 수입 지출</h2>{months}</section>{cats}{projects}<section class="card"><h2>부가세 요약</h2><p class="sub">참고용이에요. 신고는 세무사와 홈택스에서 해요.</p>{vat_note}<div class="scroll"><table class="lrep" aria-label="부가세 요약"><thead><tr><th scope="col">기간</th><th scope="col" class="num">매출 공급가액</th><th scope="col" class="num">매출세액</th><th scope="col" class="num">매입세액</th><th scope="col" class="num">납부세액</th></tr></thead><tbody>{vats}</tbody></table></div></section></div>"#,
        head("/ledger/report", waiting)
    ))
}

/// 마감: 달마다 잠김 여부, 고른 달의 잠금 검사와 잠그기·풀기.
/// `posted` 는 그 달에 확정한 거래가 있는지다. 없으면 마감 단추를 끈다(빈 달을 잠그지 않게).
pub fn ledger_close(month: &str, periods: &Value, check: &Value, integrity: &Value, posted: bool, waiting: usize) -> R<String> {
    let mut rows = String::new();
    for p in items(periods)? {
        let m = sk(p, "month");
        let locked = sk(p, "status") == "locked";
        let intact = match get(p, "intact")? {
            Value::Bool(false) => r#" <span class="lbadge warn">마감 뒤 변경됨</span>"#,
            _ => "",
        };
        rows += &format!(
            r#"<li><a href="/ledger/close?month={0}"{1}><span>{2}</span>{3}{intact}{4}</a></li>"#,
            e(m),
            if m == month { r#" aria-current="true" class="on""# } else { "" },
            e(&month_label(m)),
            if locked { r#"<span class="lbadge">마감</span>"# } else { "" },
            icon("chevron-right")
        );
    }
    let locked = truthy(get(check, "locked")?);
    let mismatch = items(get(check, "balance_mismatch")?).unwrap_or(&[]);
    let mut blocks = String::new();
    for (k, name, link) in
        [("drafts", "임시 저장", true), ("needs_review", "검토 필요", true), ("missing_receipts", "영수증 없는 사업 비용", false)]
    {
        let c = nk(check, k);
        let mark = if c == 0 {
            format!(r#"<span class="lok">{}없음</span>"#, icon("check"))
        } else {
            format!(r#"<span class="lbad">{c}건 정리 필요</span>"#)
        };
        let text = if link && c > 0 { format!(r#"<a href="/ledger/review">{name}</a>"#) } else { name.to_owned() };
        blocks += &format!("<li>{text} {mark}</li>");
    }
    let bal = if mismatch.is_empty() {
        format!(r#"<li>잔액 대조 <span class="lok">{}일치</span></li>"#, icon("check"))
    } else {
        let list: String = mismatch
            .iter()
            .map(|b| {
                format!(
                    "{} {} 실제 {} / 장부 {}",
                    if sk(b, "name").is_empty() { sk(b, "account") } else { sk(b, "name") },
                    sk(b, "as_of"),
                    won(nk(b, "balance")),
                    won(nk(b, "ledger"))
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            r#"<li><a href="/ledger/balances">잔액 대조</a> <span class="lbad">{}건 불일치</span><small>{}</small></li>"#,
            mismatch.len(),
            e(&list)
        )
    };
    let blocking = nk(check, "drafts") + nk(check, "needs_review") + nk(check, "missing_receipts") + mismatch.len() as i128;
    let (auto, inbox_new) = (nk(check, "auto"), nk(check, "inbox_new"));
    let mut cells = vec![("마감 전에 정리", if blocking == 0 { "없음".to_owned() } else { format!("{blocking}건") })];
    if auto > 0 {
        cells.push(("한 번에 확정", format!("{auto}건")));
    }
    if inbox_new > 0 {
        cells.push(("받은 내역 남음", format!("{inbox_new}건")));
    }
    let close_sum = sumline(&cells, "");
    let mut notes = String::new();
    if auto > 0 {
        notes += &format!(
            r#"<li>받은 내역 한 번에 확정 <span class="lok">{auto}건</span><small>마감하면 이 달이 든 확정 묶음은 받은 내역에서 취소할 수 없어요.</small></li>"#
        );
    }
    if inbox_new > 0 {
        notes += &format!(
            r#"<li><a href="/ledger/inbox">받은 내역</a> <span class="lbad">{inbox_new}건 남음</span><small>마감을 막지는 않아요. 마감한 달의 받은 내역은 넣을 수 없어요.</small></li>"#
        );
    }
    let act = if locked {
        format!(
            r#"<form class="lunlock" data-month="{0}"><p class="sub">{1}은 마감했어요. 수정할 것은 열린 달에 조정 거래로 넣어 주세요.</p><label>마감 취소 사유<input name="reason" maxlength="200" required></label><button type="submit">마감 취소</button></form>"#,
            e(month),
            e(&month_label(month))
        )
    } else {
        let ok = truthy(get(check, "ok")?);
        format!(
            r#"<p class="acts lockact" data-month="{}"><button type="button" data-act="lock" class="pri"{}>{} 마감</button></p>{}"#,
            e(month),
            if ok && posted { "" } else { " disabled" },
            e(&month_label(month)),
            if !ok {
                r#"<p class="sub">남은 항목을 처리하면 마감할 수 있어요.</p>"#
            } else if !posted {
                r#"<p class="sub">이 달에는 내역이 없어요. 내역을 적으면 마감할 수 있어요.</p>"#
            } else {
                ""
            }
        )
    };
    let integ = match get(integrity, "ok")? {
        Value::Bool(false) => r#"<p class="lnote bad">회계 검사에서 문제가 나왔어요. 시스템 화면을 확인해 주세요.</p>"#,
        _ => "",
    };
    Ok(format!(
        r#"{}<div class="lsheet fields lclose">{integ}<div class="lgrid"><section class="lmain card"><h2>{}</h2>{close_sum}<ul class="lblocks">{blocks}{bal}{notes}</ul>{act}<p class="msg" role="status"></p></section><aside class="lside card"><h2>월</h2><ul class="lperiods">{rows}</ul></aside></div></div>"#,
        head("/ledger/close", waiting),
        e(&month_label(month))
    ))
}

/// 잔액: 통장·카드마다 장부 잔액과 마지막 확인, 그날 잔액을 넣어 기초 잔액을 맞추는 칸.
pub fn ledger_balances(rows: &Value, today: Date, waiting: usize) -> R<String> {
    let mut list = String::new();
    for r in items(rows)? {
        let code = sk(r, "code");
        let checked = get(r, "checked")?;
        let last = if truthy(checked) {
            let diff = nk(checked, "balance") - nk(checked, "ledger");
            let state = if diff == 0 {
                r#"<span class="lok">일치</span>"#.to_owned()
            } else {
                format!(r#"<span class="lbad">차이 {}</span>"#, won(diff))
            };
            format!("{} 실제 {} {state}", e(sk(checked, "as_of")), won(nk(checked, "balance")))
        } else {
            "대조한 잔액 없음".to_owned()
        };
        // 자산이 0 아래면 기초 잔액이 없거나 입금이 빠진 것이다. 마이너스 통장이면 실제 값이어도 뜬다
        let below = sk(r, "type") == "asset" && nk(r, "now") < 0;
        let (flag, last) = if below {
            (
                r#"<span class="lbadge warn">확인 필요</span>"#,
                format!("{last} | 자산인데 잔액이 0보다 작아요. 기초 잔액이나 빠진 입금을 확인하세요."),
            )
        } else {
            ("", last)
        };
        list += &format!(
            r#"<li class="card lbal"><div class="lbh"><b>{}</b><small>{}{flag}</small><span class="amt">{}</span></div><p class="sub">{last}</p><form class="lopen" data-account="{}"><label>날짜<input name="as_of" value="{today}" inputmode="numeric" pattern="\d{{4}}-\d{{2}}-\d{{2}}" required></label><label>{}<input name="balance" inputmode="numeric" pattern="-?[0-9,]*" required></label><button type="submit" class="pri">잔액 맞추기</button><p class="msg" role="status"></p></form></li>"#,
            e(sk(r, "name")),
            type_name(sk(r, "type")),
            won(nk(r, "now")),
            e(code),
            if sk(r, "type") == "liability" { "그날 갚을 금액" } else { "그날 잔액" }
        );
    }
    let all = items(rows)?;
    let off = all
        .iter()
        .filter(|r| {
            let c = get(r, "checked").unwrap_or(&Value::Null);
            (truthy(c) && nk(c, "balance") != nk(c, "ledger")) || (sk(r, "type") == "asset" && nk(r, "now") < 0)
        })
        .count();
    let never = all.iter().filter(|r| !truthy(get(r, "checked").unwrap_or(&Value::Null))).count();
    let summary = if all.is_empty() {
        String::new()
    } else {
        sumline(
            &[
                ("통장, 카드", format!("{}개", all.len())),
                ("차이 있음", if off == 0 { "없음".to_owned() } else { format!("{off}개") }),
                ("대조 안 함", format!("{never}개")),
            ],
            "",
        )
    };
    let list = if list.is_empty() {
        r#"<p class="m">통장, 카드 계정이 없어요</p>"#.to_owned()
    } else {
        format!(r#"<ul class="lbals">{list}</ul>"#)
    };
    Ok(format!(
        r#"{}<div class="lsheet fields lbalances">{summary}<p class="sub">은행, 카드 앱의 잔액을 넣으면 차이를 기초 잔액으로 맞춰요.</p>{list}</div>"#,
        head("/ledger/balances", waiting)
    ))
}

/// 계정 화면의 종류 차례와 고르기 칸 이름.
const ACCOUNT_KINDS: [(&str, &str); 5] =
    [("expense", "지출"), ("income", "수입"), ("asset", "자산(통장, 현금)"), ("liability", "부채(카드, 대출)"), ("equity", "자본")];

/// 개인/사업의 종류(DB 값 → 화면 말). 추가 칸은 앞의 둘만 고른다.
const ENTITY_KINDS: [(&str, &str); 3] = [("household", "개인"), ("business", "사업"), ("spouse_business", "배우자 사업")];

fn entity_kind(k: &str) -> &str {
    ENTITY_KINDS.iter().find(|x| x.0 == k).map_or(k, |x| x.1)
}

/// 계정 한 줄. 고치기 칸은 ledger.js 가 `data-acc` 로 만든다.
fn account_li(a: &Value) -> String {
    let code = sk(a, "code");
    let uses = nk(a, "lines");
    let mut sub = Vec::new();
    for k in ["institution", "holder"] {
        if !sk(a, k).is_empty() {
            sub.push(sk(a, k).to_owned());
        }
    }
    sub.push(if uses > 0 { format!("사용 {}회", won(uses)) } else { "미사용".to_owned() });
    let mut tags = String::new();
    match sk(a, "vat") {
        "input" => tags += r#"<span class="lbadge">부가세대급금</span>"#,
        "output" => tags += r#"<span class="lbadge">부가세예수금</span>"#,
        _ => {}
    }
    if code.ends_with(HOLD_SUFFIX) {
        tags += r#"<span class="lbadge warn">가져오기 보류</span>"#;
    }
    let data = Value::dict([
        ("code", Value::str(code)),
        ("name", Value::str(sk(a, "name"))),
        ("type", Value::str(sk(a, "type"))),
        ("institution", Value::str(sk(a, "institution"))),
        ("holder", Value::str(sk(a, "holder"))),
        ("archived", Value::Bool(truthy(get(a, "archived").unwrap_or(&Value::Null)))),
        ("lines", Value::Int(uses.to_string())),
    ]);
    format!(
        r#"<li class="lacc" data-acc="{}"><div class="lah"><span class="lw"><b>{}</b><small>{}{tags}</small></span><button type="button" class="licon" data-act="acc-edit" aria-label="{} 수정" title="수정">{}</button></div></li>"#,
        e(&json::dumps(&data, false, false)),
        e(sk(a, "name")),
        e(&sub.join(" | ")),
        e(sk(a, "name")),
        icon("pencil")
    )
}

/// 계정 화면: 종류마다 계정 목록(이름·종류·기관·명의 고치기, 보관), 보관한 계정, 계정 추가 칸.
/// 계정은 지우지 않는다. 거래 줄이 있어도 보관하면 고르기 칸에서만 빠지고 기록은 남는다.
pub fn ledger_accounts(accounts: &Value, entities: &Value, waiting: usize) -> R<String> {
    let all = items(accounts)?;
    let off = |a: &Value| truthy(get(a, "archived").unwrap_or(&Value::Null));
    let mut body = String::new();
    for (t, name) in ACCOUNT_KINDS {
        let rows: Vec<&Value> = all.iter().filter(|a| sk(a, "type") == t && !off(a)).collect();
        if rows.is_empty() {
            continue;
        }
        body += &format!(
            r#"<section class="card lsec"><h2>{} <span class="c">{}</span></h2><ul class="laccs">{}</ul></section>"#,
            name.split('(').next().unwrap_or(name),
            rows.len(),
            rows.iter().map(|a| account_li(a)).collect::<String>()
        );
    }
    let archived: Vec<&Value> = all.iter().filter(|a| off(a)).collect();
    if !archived.is_empty() {
        body += &format!(
            r#"<details class="card lsec laccoff"><summary><h2>보관한 계정 <span class="c">{}</span></h2></summary><ul class="laccs">{}</ul></details>"#,
            archived.len(),
            archived.iter().map(|a| account_li(a)).collect::<String>()
        );
    }
    if body.is_empty() {
        body = r#"<section class="card"><p class="m">계정이 없어요. <a href="/ledger">내역</a>에서 시작 세트를 만들거나 계정 추가에서 추가해 주세요.</p></section>"#.to_owned();
    }
    // 개인/사업. 내역의 「개인/사업」 고르기에 나오는 것이다. 보관한 것은 빼고 보인다
    let ents: String = items(entities)?
        .iter()
        .filter(|x| !truthy(get(x, "archived").unwrap_or(&Value::Null)))
        .map(|x| {
            format!(
                r#"<li class="lent"><div class="lah"><span class="lw"><b>{}</b><small>{}</small></span></div></li>"#,
                e(sk(x, "name")),
                entity_kind(sk(x, "kind"))
            )
        })
        .collect();
    let ents =
        if ents.is_empty() { r#"<p class="m">아직 없어요</p>"#.to_owned() } else { format!(r#"<ul class="laccs">{ents}</ul>"#) };
    // 추가 칸은 목록 아래(좁은 화면에서 계정 추가 칸 위에 쌓이지 않게)
    let ent_kinds: String = ENTITY_KINDS[..2].iter().map(|(t, name)| option(t, name, false, "")).collect();
    body += &format!(
        r#"<section class="card lsec lents"><h2>개인/사업</h2>{ents}<form class="lentnew" autocomplete="off"><h3>개인/사업 추가</h3><label>이름<input name="name" maxlength="40" placeholder="예: 개인, 가게 이름" required></label><label>종류<select name="kind" required>{ent_kinds}</select></label><p class="acts"><button type="submit" class="pri">추가</button></p><p class="msg" role="status"></p></form></section>"#
    );
    let kinds: String = ACCOUNT_KINDS.iter().map(|(t, name)| option(t, name, false, "")).collect();
    Ok(format!(
        r#"{}<div class="lsheet fields laccounts"><div class="lgrid"><section class="lmain">{body}</section><aside class="lside"><form class="laccnew card" autocomplete="off"><h2>계정 추가</h2><label>이름<input name="name" maxlength="80" required></label><label>종류<select name="type" required>{kinds}</select></label><label>기관<input name="institution" maxlength="80" placeholder="은행 또는 카드사(선택)"></label><p class="acts"><button type="submit" class="pri">추가</button></p><p class="msg" role="status"></p></form></aside></div><p class="msg" role="status"></p></div>"#,
        head("/ledger/accounts", waiting)
    ))
}

/// 주인 기기가 아닐 때.
pub fn ledger_not_mine() -> String {
    format!(r#"{}<section class="card"><p class="m">회계는 주인 기기에서만 열려요.</p></section>"#, page_head("회계", ""))
}

/// 소유자 토큰이 없거나 범위가 모자랄 때.
pub fn ledger_no_token() -> String {
    format!(
        r#"{}<section class="card"><p class="m">회계를 읽으려면 소유자 토큰이 필요해요.</p><p class="sub">설정 <code>token_dir</code> 폴더에 <code>owner_actor</code> 이름의 토큰 파일(owner 범위)이 있어야 해요. 맥에서 <code>engram-token --list</code> 로 확인해 주세요.</p></section>"#,
        page_head("회계", "")
    )
}

/// 찾기 화면의 거름 값(주소의 칸 그대로). 화면이 칸을 다시 채우고, API 주소를 만든다.
#[derive(Default)]
pub struct LedgerFind {
    pub q: String,
    pub from: String,
    pub to: String,
    pub account: String,
    pub min: String,
    pub max: String,
    pub state: String,
}

impl LedgerFind {
    /// 거름이 하나라도 있는지.
    pub fn any(&self) -> bool {
        [&self.q, &self.from, &self.to, &self.account, &self.min, &self.max, &self.state].iter().any(|s| !s.is_empty())
    }
}

/// 찾기 칸의 계정 고르기: 「모든 계정」과 보류를 뺀 계정(보관한 것도), 종류마다.
fn find_account_select(accounts: &Value, on: &str) -> R<String> {
    let mut groups = String::new();
    for (t, name) in TYPE_NAMES {
        let opts: String = items(accounts)?
            .iter()
            .filter(|a| sk(a, "type") == t && !sk(a, "code").ends_with(HOLD_SUFFIX))
            .map(|a| {
                let off = if truthy(get(a, "archived").unwrap_or(&Value::Null)) { " (보관)" } else { "" };
                option(sk(a, "code"), &format!("{}{off}", sk(a, "name")), sk(a, "code") == on, "")
            })
            .collect();
        if !opts.is_empty() {
            groups += &format!(r#"<optgroup label="{name}">{opts}</optgroup>"#);
        }
    }
    Ok(format!(r#"<label>계정<select name="account"><option value="">모든 계정</option>{groups}</select></label>"#))
}

/// 찾기 화면에 보일 결과.
pub enum Found<'a> {
    /// 거름이 없다.
    None,
    /// 칸 꼴이 틀렸다(API 400).
    Bad,
    /// `/ledger/find` 의 답(`{rows, more}`).
    Got(&'a Value),
}

/// 찾기 화면: 거름 칸과 찾은 거래(달마다 묶음).
pub fn ledger_find(f: &LedgerFind, found: Found<'_>, accounts: &Value, waiting: usize) -> R<String> {
    let states: String = [("", "모든 상태"), ("posted", "확정"), ("draft", "임시"), ("void", "취소")]
        .iter()
        .map(|(v, t)| option(v, t, f.state == *v, ""))
        .collect();
    let more_on = [&f.from, &f.to, &f.account, &f.min, &f.max, &f.state].iter().any(|s| !s.is_empty());
    let form = format!(
        r#"<form class="lfind card" method="get" action="/ledger/find" role="search" autocomplete="off"><h2>찾기</h2>
<div class="lqrow"><label>찾을 말<input type="search" name="q" value="{}" maxlength="100" placeholder="거래처, 메모, 분류, 금액"></label><button type="submit" class="pri">찾기</button></div>
<details class="lmore"{}><summary>기간, 금액, 계정, 상태</summary>
<div class="lrange"><label>시작일<input name="from" value="{}" pattern="\d{{4}}-\d{{2}}-\d{{2}}" placeholder="YYYY-MM-DD"></label><label>종료일<input name="to" value="{}" pattern="\d{{4}}-\d{{2}}-\d{{2}}" placeholder="YYYY-MM-DD"></label></div>
<div class="lrange"><label>최소 금액<input name="min" value="{}" inputmode="numeric" pattern="[0-9,]*" placeholder="0"></label><label>최대 금액<input name="max" value="{}" inputmode="numeric" pattern="[0-9,]*" placeholder="0"></label></div>
{}<label>상태<select name="state">{states}</select></label>
<a class="lclear" href="/ledger/find">모두 지우기</a></details></form>"#,
        e(&f.q),
        if more_on { " open" } else { "" },
        e(&f.from),
        e(&f.to),
        e(&f.min),
        e(&f.max),
        find_account_select(accounts, &f.account)?,
    );
    let main = match found {
        Found::None => String::new(),
        Found::Bad => r#"<p class="lnote bad">칸을 확인해 주세요. 날짜는 YYYY-MM-DD, 금액은 숫자로, 시작일은 종료일보다 앞, 최소 금액은 최대 금액보다 작게 넣어요.</p>"#.to_owned(),
        Found::Got(got) => {
            let rows = items(get(got, "rows")?)?;
            let more = truthy(get(got, "more").unwrap_or(&Value::Null));
            if rows.is_empty() {
                r#"<p class="m">찾은 내역이 없어요</p>"#.to_owned()
            } else {
                let (mut inflow, mut outflow) = (0i128, 0i128);
                let mut out = String::new();
                let mut month = "";
                let mut list = String::new();
                for t in rows {
                    let r = row_of(t)?;
                    if sk(t, "state") != "void" && !r.transfer {
                        if r.amount > 0 { inflow += r.amount } else { outflow += r.amount }
                    }
                    let m = sk(t, "date").get(..7).unwrap_or("");
                    if m != month {
                        if !list.is_empty() {
                            out += &format!(r#"<ul class="ltxs">{list}</ul>"#);
                            list.clear();
                        }
                        out += &format!(r#"<h2 class="lh">{}</h2>"#, e(&month_label(m)));
                        month = m;
                    }
                    list += &txn_li(t, "", "")?;
                }
                out += &format!(r#"<ul class="ltxs">{list}</ul>"#);
                let cut = if more { format!(r#"<p class="lnote">앞의 {}건만 보여요. 거름을 더 좁혀 주세요.</p>"#, rows.len()) } else { String::new() };
                let mut sums = String::new();
                if inflow != 0 {
                    sums += &format!("<span>들어온 돈 {}</span>", signed(inflow));
                }
                if outflow != 0 {
                    sums += &format!("<span>나간 돈 {}</span>", signed(outflow));
                }
                format!(r#"{cut}<p class="lfound"><b>{}건</b>{sums}</p>{out}"#, rows.len())
            }
        }
    };
    Ok(format!(
        r#"{}<div class="lsheet fields lfindp"><div class="lgrid"><section class="lmain">{main}</section><aside class="lside">{form}</aside></div></div>"#,
        head("/ledger", waiting)
    ))
}
