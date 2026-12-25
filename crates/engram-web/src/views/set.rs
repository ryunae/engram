//! 봇 묶음 하나(`/sets/{id}`). API `GET /set` 하나를 부른다. 별자리의 봇 자취(화면 9)가 생기기 전까지 묶음을 여는 곳이다.
//!
//! - 누가, 언제(처음 쓴 때부터 마지막 때까지), 왜, 어디서, 바뀐 항목(바꾼 칸, 새로 만든 것), 바뀐 연결.
//! - 되돌리기는 사람은 아무 묶음, 봇은 제 묶음(API 가 막는다). 7일이 지났거나 되돌렸으면 상태 한 줄만.
//! - 되돌린 뒤 그 뒤 다른 쓰기가 같은 칸을 고쳐 둔 것은 「되돌리지 않고 둔 것」에 지금 값과 묶음 앞 값을 나란히 보인다.

use engram_core::json::Value;
use jiff::Timestamp;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, Block, Doc, Kind, Row, SetView, Tab, Toast, You};
use crate::guard::Caller;
use crate::views::bots;
use crate::views::item;
use crate::views::proposal::{value_text, who_of};
use crate::words;

pub const PREFIX: &str = "/sets/";
/// 칸 값 한 줄의 끝.
const VALUE_MAX: usize = 80;

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(x)) => Some(x),
        _ => None,
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn truthy(v: &Value, k: &str) -> bool {
    matches!(get(v, k), Some(Value::Bool(true)))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

/// 주소의 묶음 번호(`/sets/7`, `/sets/7.md`). 숫자가 아니면 없다.
pub fn id_of(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(PREFIX)?;
    let id = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    item::digits(id).then_some(id)
}

fn kind_of(k: Option<&str>) -> Kind {
    match k {
        Some("task") => Kind::Task,
        Some("event") => Kind::Event,
        Some("log") => Kind::Log,
        _ => Kind::Note,
    }
}

/// `오늘 03:12`, `어제 22:40`, `12월 20일 일요일 09:00`.
fn day_time(web: &Web, at: Option<&str>, today: Date) -> Option<(Date, String)> {
    let t: Timestamp = at?.parse().ok()?;
    let z = t.to_zoned_datetime(web.cfg.tz.clone());
    let day = if z.date() == today { words::TODAY.to_owned() } else { words::day_label(z.date(), today) };
    Some((z.date(), format!("{day} {}", words::hm(z.hour(), z.minute()))))
}

/// 처음 쓴 때 - 마지막 때. 같은 날이면 끝은 시각만.
fn span(web: &Web, set: &Value, today: Date) -> String {
    let start = day_time(web, s(set, "started_at"), today);
    let end = day_time(web, s(set, "last_at"), today);
    match (start, end) {
        (Some((_, a)), Some((_, b))) if a == b => a,
        (Some((d1, a)), Some((d2, b))) if d1 == d2 => format!("{a} - {}", b.rsplit(' ').next().unwrap_or(&b)),
        (Some((_, a)), Some((_, b))) => format!("{a} - {b}"),
        (Some((_, a)), None) | (None, Some((_, a))) => a,
        (None, None) => String::new(),
    }
}

fn item_href(id: &str) -> String {
    format!("{}{id}", item::PREFIX)
}

fn item_row(x: &Value) -> Row {
    let mut r = Row::new(kind_of(s(x, "kind")), s(x, "title").unwrap_or(""));
    r.id = int(x, "item_id");
    if truthy(x, "made") {
        r.meta.push(words::SET_MADE.to_owned());
    }
    let fields: Vec<&str> = list(x, "fields")
        .iter()
        .filter_map(|f| if let Value::Str(f) = f { Some(words::field_word(f)) } else { None })
        .fold(Vec::new(), |mut acc, w| {
            if !acc.contains(&w) {
                acc.push(w);
            }
            acc
        });
    if !fields.is_empty() {
        r.meta.push(fields.join(", "));
    }
    r.done = matches!(s(x, "status"), Some("done" | "cancelled"));
    r.href = r.id.as_deref().map(item_href);
    r
}

fn link_row(x: &Value) -> Row {
    let from = get(x, "from").and_then(|f| s(f, "title")).unwrap_or("");
    let to = get(x, "to").and_then(|f| s(f, "title")).unwrap_or("");
    // 화살표 글자(->)는 글꼴이 합자로 바꿔 그려 칸 구분 세로줄로 잇는다
    let mut r = Row::new(Kind::Changes, format!("{from} | {to}"));
    r.meta.push(if s(x, "op") == Some("remove") { words::LINK_REMOVE } else { words::LINK_ADD }.to_owned());
    // 연결 종류는 사람 말(link_kinds 의 이름)로. 없으면 싣지 않는다(내부 코드를 보이지 않는다)
    if let Some(l) = s(x, "label").filter(|l| !l.is_empty()) {
        r.meta.push(l.to_owned());
    }
    r.href = get(x, "from").and_then(|f| int(f, "id")).map(|i| item_href(&i));
    r
}

/// 되돌리지 않고 둔 칸. 지금 값과 묶음 앞 값(본문은 값을 싣지 않는다).
fn kept_row(x: &Value) -> Row {
    let mut r = Row::new(kind_of(s(x, "kind")), s(x, "title").unwrap_or(""));
    r.id = int(x, "item_id");
    let field = s(x, "field").unwrap_or("");
    r.meta.push(words::field_word(field).to_owned());
    if field != "made" && field != "*" && field != "body" {
        r.meta.push(format!("{}: {}", words::SET_NOW, words::clip(&value_text(get(x, "now")), VALUE_MAX)));
        r.meta.push(format!("{}: {}", words::SET_BEFORE, words::clip(&value_text(get(x, "before")), VALUE_MAX)));
    }
    // 쓰기가 거절돼 못 돌린 칸은 그 까닭을 사람 말로
    if let Some(why) = s(x, "why").filter(|w| *w != "changed_after") {
        r.meta.push(words::reason(why).to_owned());
    }
    r.flagged = true;
    r.href = r.id.as_deref().map(item_href);
    r
}

pub fn view(web: &Web, set: &Value, today: Date) -> SetView {
    let id = int(set, "id").unwrap_or_default();
    let actor = s(set, "actor").unwrap_or("").to_owned();
    let reverted = s(set, "reverted_at").is_some();
    let live = truthy(set, "live");
    let can = truthy(set, "can_revert");
    let state = if reverted {
        let who = who_of(web, s(set, "reverted_by")).map_or_else(String::new, |w| w.name().to_owned());
        let at = day_time(web, s(set, "reverted_at"), today).map_or_else(String::new, |(_, t)| t);
        Some(words::reverted_by(&who, &at))
    } else if !can {
        Some(words::SET_OLD.to_owned())
    } else if live {
        Some(words::SET_LIVE.to_owned())
    } else {
        None
    };
    let mut acts = Vec::new();
    if can && !id.is_empty() {
        let back = format!("{PREFIX}{id}");
        acts.extend(Act::new(find("revert_set"), &[&id], true).map(|a| a.with("back", Some(back))));
    }
    let why = s(set, "why").filter(|w| !w.is_empty()).map(str::to_owned);
    SetView {
        title: why.clone().unwrap_or_else(|| words::set_title(&id)),
        who: who_of(web, Some(&actor)),
        bot_href: bots::href_of(&actor),
        why,
        source: s(set, "source").filter(|w| !w.is_empty()).map(str::to_owned),
        when: span(web, set, today),
        state,
        live,
        reverted,
        items: list(set, "items").iter().map(item_row).collect(),
        links: list(set, "links").iter().map(link_row).collect(),
        kept: list(set, "kept").iter().map(kept_row).collect(),
        acts,
        actor,
        id,
    }
}

pub struct Ask<'a> {
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
}

pub async fn load(web: &Web, who: &Caller, id: &str, ask: &Ask<'_>) -> Doc {
    let got = web.api.get(bearer(who, || web.cfg.owner_token()), format!("/set?id={id}")).await;
    let set = match got {
        Ok(v) => v,
        Err(crate::api::ApiFail::Refused(404, _)) => return Doc::fail(404, "not_found", None),
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    let v = view(web, &set, today);
    let title = format!("{} | {}", v.title, words::SET_TITLE);
    let mut d = Doc::page(format!("{PREFIX}{id}"), title, Tab::Bots, You::of(who));
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    if let Some(code) = ask.did.and_then(|c| bots::DID_CODES.iter().find(|x| **x == c)) {
        d.toast = Some(Toast { code, text: words::did(code, ""), warn: false, undo: None });
    } else if let Some(code) = ask.say.and_then(|c| bots::SAY_CODES.iter().find(|x| **x == c)) {
        d.toast = Some(Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    }
    d.blocks.push(Block::Set(Box::new(v)));
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_come_only_from_digits() {
        assert_eq!(id_of("/sets/31"), Some("31"));
        assert_eq!(id_of("/sets/31.md"), Some("31"));
        assert_eq!(id_of("/sets/31/revert"), None);
        assert_eq!(id_of("/sets/x"), None);
    }

    #[test]
    fn kept_rows_show_both_values_but_not_bodies() {
        let v = |t: &str| engram_core::json::loads(t).unwrap();
        let r = kept_row(&v(r#"{"item_id": 3, "title": "글", "kind": "note", "field": "tags", "now": ["가", "나"], "before": ["가"]}"#));
        assert_eq!(r.meta, ["태그", "지금: 가 나", "묶음 앞: 가"]);
        let r = kept_row(&v(r#"{"item_id": 3, "title": "글", "kind": "note", "field": "body", "now": null, "before": null}"#));
        assert_eq!(r.meta, ["본문"]);
        let r = kept_row(&v(r#"{"item_id": 3, "title": "글", "kind": "task", "field": "*", "why": "not_owner"}"#));
        assert_eq!(r.meta, ["칸", words::reason("not_owner")]);
    }
}
