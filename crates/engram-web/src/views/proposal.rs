//! 제안 하나(`/proposals/{id}`, 화면 11). API `GET /proposal` 하나를 부른다. 지금 선의 「기다림」과 항목 화면의 여백도
//! 이 모듈이 `GET /proposals` 의 줄을 만든다.
//!
//! - 묻는 것, 누가 언제, 까닭, 바뀔 값(종류마다: 기억 글, 태그 칩, 본문 앞뒤와 지울 글·넣을 글, 칸 표), 대상 항목.
//! - 고르기는 사람만: 받아들이기(읽은 항목 판 `v`), 고쳐서(`?edit=1` 양식, 같은 받아들이기 길에 `c.<이름>` 칸), 나중에, 그대로 두기.
//! - 끝난 제안과 대상이 그사이 끝난 제안은 한 줄 상태만 보이고 고를 수 없다. 봇은 같은 화면을 보기만 한다.
//! - 나누기 제안(split)은 대상이 큰 별이고 바뀔 값이 새 아래 별 이름, 옮길 노트 수와 새것 제목이다. 「고쳐서」는 이름만 고친다.

use engram_core::json::{Value, dumps};
use jiff::Timestamp;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, Block, Change, Doc, Fix, FixField, Kind, ProposalView, Row, Tab, Target, Toast, Who, You};
use crate::guard::Caller;
use crate::views::item;
use crate::words;

pub const PREFIX: &str = "/proposals/";
/// 「고쳐서」에서 기억 본문을 고칠 수 있는 길이(API 가 제안 하나에 앞 4000자만 준다).
pub const MEMORY_BODY_MAX: usize = 4000;
/// 본문 바꾸기의 넣을 글 한도(API 와 같다).
pub const REPLACE_MAX: usize = 8000;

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

fn strs(v: &Value, k: &str) -> Vec<String> {
    match get(v, k) {
        Some(Value::List(l)) => l.iter().filter_map(|t| if let Value::Str(x) = t { Some(x.clone()) } else { None }).collect(),
        _ => Vec::new(),
    }
}

/// 칸 값을 글자로(글자, 숫자, 참거짓, 목록). 없으면 빈 글.
pub fn value_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::Str(x)) => x.clone(),
        Some(Value::Int(n)) => n.clone(),
        Some(Value::Bool(b)) => if *b { words::YES } else { words::NO }.to_owned(),
        Some(Value::List(l)) => l.iter().map(|x| value_text(Some(x))).collect::<Vec<_>>().join(" "),
        Some(other) => dumps(other, true, false),
    }
}

/// 주소의 제안 번호(`/proposals/7`, `/proposals/7.md`). 숫자가 아니면 없다.
pub fn id_of(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(PREFIX)?;
    let id = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    item::digits(id).then_some(id)
}

pub fn who_of(web: &Web, actor: Option<&str>) -> Option<Who> {
    let a = actor.filter(|a| !a.is_empty())?;
    Some(if web.cfg.is_owner(a) {
        Who::Me
    } else {
        let b = web.cfg.bot(a);
        Who::Bot { actor: a.to_owned(), name: b.name, badge: b.badge }
    })
}

/// 남긴 때: 오늘이면 시각, 아니면 날 이름.
pub fn when(web: &Web, at: Option<&str>, today: Date) -> Option<String> {
    let t: Timestamp = at?.parse().ok()?;
    let z = t.to_zoned_datetime(web.cfg.tz.clone());
    Some(if z.date() == today { words::hm(z.hour(), z.minute()) } else { words::day_label(z.date(), today) })
}

fn field_label(k: &str) -> &str {
    match k {
        "title" => words::ITEM_TITLE_LABEL,
        "day" => words::ITEM_DAY_LABEL,
        "starts_at" => words::ITEM_START_LABEL,
        _ => k,
    }
}

/// 칸 제안의 (이름, 지금, 바뀐 뒤). 틀 칸은 칸마다 한 줄이다.
pub fn change_fields(change: &Value, it: &Value) -> Vec<(String, String, String)> {
    let Value::Dict(m) = change else { return Vec::new() };
    let mut out = Vec::new();
    for (k, v) in m {
        match k.as_str() {
            "props" => {
                let now = get(it, "props");
                if let Value::Dict(ps) = v {
                    for (pk, pv) in ps {
                        out.push((pk.clone(), value_text(now.and_then(|n| get(n, pk))), value_text(Some(pv))));
                    }
                }
            }
            "starts_at" => out.push((
                field_label(k).to_owned(),
                s(it, k).map(item::hm).unwrap_or("").to_owned(),
                item::hm(&value_text(Some(v))).to_owned(),
            )),
            _ => out.push((field_label(k).to_owned(), value_text(get(it, k)), value_text(Some(v)))),
        }
    }
    out
}

/// 줄 하나의 제목(지금 선의 기다림, 항목 여백). 기억은 그 기억의 제목이다.
pub fn line(kind: &str, change: &Value, item_title: &str) -> String {
    match kind {
        "tags" => {
            let mut parts: Vec<String> = strs(change, "add").iter().map(|t| words::tag_add(t)).collect();
            parts.extend(strs(change, "remove").iter().map(|t| words::tag_remove(t)));
            parts.join(" ")
        }
        "text" => words::text_change(s(change, "replace").unwrap_or("")),
        "split" => words::split_line(s(change, "name").unwrap_or("")),
        "change" => {
            let Value::Dict(m) = change else { return item_title.to_owned() };
            let mut parts = Vec::new();
            for (k, v) in m {
                if let ("props", Value::Dict(ps)) = (k.as_str(), v) {
                    parts.extend(ps.iter().map(|(pk, pv)| format!("{pk} {}", words::clip(&value_text(Some(pv)), 40))));
                } else {
                    parts.push(format!("{} {}", field_label(k), words::clip(&value_text(Some(v)), 40)));
                }
            }
            parts.join(" | ")
        }
        _ => item_title.to_owned(),
    }
}

/// `GET /proposals` 의 줄들. 항목 여백(`back` 이 그 항목 화면)은 대상 이름과 나중에를 빼고 받아들이기·그대로 두기만 단다.
pub fn rows(web: &Web, list: &Value, today: Date, back: Option<&str>) -> (Vec<Row>, usize) {
    let all = match get(list, "rows") {
        Some(Value::List(l)) => l.as_slice(),
        _ => &[],
    };
    let total = int(list, "total").and_then(|n| n.parse().ok()).unwrap_or(all.len());
    let mut out = Vec::new();
    for p in all {
        let (Some(pid), Some(it)) = (int(p, "id"), get(p, "item")) else { continue };
        let kind = s(p, "kind").unwrap_or("");
        let change = get(p, "change").cloned().unwrap_or(Value::Null);
        let title = s(it, "title").unwrap_or("");
        let mut r = Row::new(Kind::Proposal, line(kind, &change, title));
        r.who = who_of(web, s(p, "actor"));
        r.time = when(web, s(p, "created_at"), today);
        if kind == "memory" {
            r.meta.push(words::PROPOSAL_MEMORY.to_owned());
        } else if back.is_none() {
            r.meta.push(title.to_owned());
        }
        r.body = s(p, "why").filter(|w| !w.is_empty()).map(|w| words::clip(w, 160));
        r.href = Some(format!("{PREFIX}{pid}"));
        let v = int(it, "version");
        let picks: &[(&str, bool)] =
            if back.is_some() { &[("accept", true), ("reject", false)] } else { &[("accept", true), ("later", false), ("reject", false)] };
        r.acts = picks
            .iter()
            .filter_map(|(n, primary)| {
                let a = Act::new(find(n), &[&pid], *primary)?;
                let a = if *n == "accept" { a.with("v", v.clone()) } else { a };
                Some(a.with("back", back.map(str::to_owned)))
            })
            .collect();
        r.id = Some(pid);
        out.push(r);
    }
    (out, total)
}

/// 「고쳐서」 양식의 칸. 고쳐 보낸 글(`draft`)이 있으면 그 글로 채운다.
fn fix_fields(kind: &str, change: &Value, it: &Value, draft: &[(String, String)]) -> Vec<FixField> {
    let f = |name: String, label: &str, value: String, area: bool, hint: Option<&'static str>| {
        let value = draft.iter().find(|(k, _)| *k == name).map_or(value, |(_, v)| v.clone());
        let max = match name.as_str() {
            "c.body" => MEMORY_BODY_MAX,
            "c.replace" => REPLACE_MAX,
            "c.title" => item::TITLE_MAX,
            "c.name" => 100,
            "c.day" => 20,
            "c.starts_at" => 5,
            _ => item::FIELD_MAX,
        };
        FixField { name, label: label.to_owned(), value, area, max, hint }
    };
    match kind {
        "memory" => {
            let mut out = vec![f("c.title".into(), words::ITEM_TITLE_LABEL, s(it, "title").unwrap_or("").to_owned(), false, None)];
            let chars = int(it, "body_chars").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
            if chars <= MEMORY_BODY_MAX {
                out.push(f("c.body".into(), words::ITEM_BODY_LABEL, s(it, "body").unwrap_or("").to_owned(), true, None));
            }
            out
        }
        "tags" => vec![
            f("c.add".into(), words::PROPOSAL_ADD_LABEL, strs(change, "add").join(" "), false, Some(words::PROPOSAL_TAGS_HINT)),
            f("c.remove".into(), words::PROPOSAL_REMOVE_LABEL, strs(change, "remove").join(" "), false, None),
        ],
        "text" => vec![f("c.replace".into(), words::PROPOSAL_REPLACE_LABEL, s(change, "replace").unwrap_or("").to_owned(), true, None)],
        "split" => vec![f(
            "c.name".into(),
            words::SPLIT_NAME_LABEL,
            s(change, "name").unwrap_or("").to_owned(),
            false,
            Some(words::SPLIT_NAME_HINT),
        )],
        _ => {
            let Value::Dict(m) = change else { return Vec::new() };
            let mut out = Vec::new();
            for (k, v) in m {
                match k.as_str() {
                    "props" => {
                        if let Value::Dict(ps) = v {
                            out.extend(ps.iter().map(|(pk, pv)| f(format!("c.props.{pk}"), pk, value_text(Some(pv)), false, None)));
                        }
                    }
                    "day" => out.push(f("c.day".into(), words::ITEM_DAY_LABEL, value_text(Some(v)), false, Some(words::ITEM_DAY_HINT))),
                    "starts_at" => out.push(f(
                        "c.starts_at".into(),
                        words::ITEM_START_LABEL,
                        item::hm(&value_text(Some(v))).to_owned(),
                        false,
                        Some(words::ITEM_START_HINT),
                    )),
                    _ => out.push(f(format!("c.{k}"), field_label(k), value_text(Some(v)), false, None)),
                }
            }
            out
        }
    }
}

pub struct Ask<'a> {
    pub edit: bool,
    pub say: Option<&'a str>,
}

/// 제안 화면. `draft` 가 있으면 「고쳐서」 양식을 그 글로 연다.
pub fn view(web: &Web, you: &You, p: &Value, edit: bool, draft: Option<&[(String, String)]>, today: Date) -> ProposalView {
    let id = int(p, "id").unwrap_or_default();
    let kind = s(p, "kind").unwrap_or("").to_owned();
    let empty = Value::Null;
    let it = get(p, "item").unwrap_or(&empty);
    let change = get(p, "change").cloned().unwrap_or(Value::Null);
    let item_id = int(it, "id").unwrap_or_default();
    let version = int(it, "version").unwrap_or_default();
    let status = s(p, "status").unwrap_or("").to_owned();
    let live = truthy(p, "live");
    let split = kind == "split";
    let title = s(it, "title").unwrap_or("").to_owned();
    let target = Target {
        id: item_id.clone(),
        kind: if split { Kind::Star } else { item::kind_of(it) },
        version: version.clone(),
        // 나누기 제안의 대상은 큰 별이라 별 판으로 간다
        href: if split { crate::views::stars::href(&title, None) } else { format!("{}{item_id}", item::PREFIX) },
        title,
    };
    let ch = match kind.as_str() {
        "memory" => Change::Memory { title: target.title.clone(), body: s(it, "body").unwrap_or("").to_owned() },
        "tags" => Change::Tags { add: strs(&change, "add"), remove: strs(&change, "remove") },
        "text" => Change::Text {
            before: s(it, "before").unwrap_or("").to_owned(),
            find: s(&change, "find").unwrap_or("").to_owned(),
            replace: s(&change, "replace").unwrap_or("").to_owned(),
            after: s(it, "after").unwrap_or("").to_owned(),
        },
        "split" => {
            let sp = get(it, "split").unwrap_or(&empty);
            Change::Split {
                name: s(&change, "name").unwrap_or("").to_owned(),
                count: int(sp, "count").and_then(|n| n.parse().ok()).unwrap_or(0),
                titles: strs(sp, "titles"),
            }
        }
        _ => Change::Fields(change_fields(&change, it)),
    };
    // 본문 바꾸기는 찾는 글이 지금 본문에 꼭 한 번 있어야 받아들일 수 있다
    let moved = kind == "text" && int(it, "found").as_deref() != Some("1");
    let can = you.can_write() && you.can(find("accept")) && live;
    // 고르기가 거절되면 이 화면으로 돌아온다(back). 해내면 지금 선으로 간다
    let back = Some(format!("{PREFIX}{id}"));
    let accept = || Act::new(find("accept"), &[&id], true).map(|a| a.with("v", Some(version.clone())).with("back", back.clone()));
    let mut acts: Vec<Act> = Vec::new();
    if can {
        if !moved {
            acts.extend(accept());
        }
        acts.extend(Act::new(find("later"), &[&id], false).map(|a| a.with("back", back.clone())));
        acts.extend(Act::new(find("reject"), &[&id], false).map(|a| a.with("back", back.clone())));
    }
    let fix = (can && !moved).then(accept).flatten().map(|act| Fix {
        act,
        open: edit || draft.is_some(),
        fields: fix_fields(&kind, &change, it, draft.unwrap_or(&[])),
    });
    ProposalView {
        ask: words::proposal_ask(&kind),
        who: who_of(web, s(p, "actor")),
        time: when(web, s(p, "created_at"), today),
        why: s(p, "why").filter(|w| !w.is_empty()).map(str::to_owned),
        live,
        later: truthy(p, "later"),
        warn: (moved && live).then_some("text_moved"),
        id,
        kind,
        status,
        item: target,
        change: ch,
        acts,
        fix,
    }
}

/// 주소로 받는 까닭 코드(정해 둔 것만 보인다). 고르기가 거절되면 이 화면으로 돌아온다.
pub const SAY_CODES: &[&str] = &[
    "proposal_closed",
    "proposal_stale",
    "bad_star_name",
    "nothing_to_split",
    "not_top_star",
    "alias_taken",
    "text_moved",
    "version_conflict",
    "bad_change",
    "bad_day",
    "bad_time",
    "empty_title",
    "too_long",
];

pub async fn load(web: &Web, who: &Caller, id: &str, ask: &Ask<'_>, draft: Option<&[(String, String)]>) -> Doc {
    let got = web.api.get(bearer(who, || web.cfg.owner_token()), format!("/proposal?id={id}")).await;
    let p = match got {
        Ok(v) => v,
        Err(crate::api::ApiFail::Refused(404, _)) => return Doc::fail(404, "not_found", None),
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    let you = You::of(who);
    let v = view(web, &you, &p, ask.edit, draft, today);
    let title =
        if v.item.title.is_empty() { words::PROPOSAL_TITLE.to_owned() } else { format!("{} | {}", v.item.title, words::PROPOSAL_TITLE) };
    let mut d = Doc::page(format!("{PREFIX}{id}"), title, Tab::Now, you);
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    if let Some(code) = ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        d.toast = Some(Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    }
    d.blocks.push(Block::Proposal(Box::new(v)));
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Value {
        engram_core::json::loads(s).unwrap()
    }

    #[test]
    fn ids_come_only_from_digits() {
        assert_eq!(id_of("/proposals/31"), Some("31"));
        assert_eq!(id_of("/proposals/31.json"), Some("31"));
        assert_eq!(id_of("/proposals/31/accept"), None);
        assert_eq!(id_of("/proposals/x"), None);
    }

    #[test]
    fn one_line_per_kind() {
        assert_eq!(line("tags", &v(r#"{"add": ["여행"], "remove": ["임시"]}"#), "글"), "#여행 더하기 #임시 빼기");
        assert_eq!(line("memory", &v("{}"), "차는 녹차"), "차는 녹차");
        assert_eq!(line("change", &v(r#"{"day": "2026-12-30", "props": {"점심": "국수"}}"#), "글"), "날짜 2026-12-30 | 점심 국수");
        assert!(line("text", &v(r#"{"find": "a", "replace": "보기 글"}"#), "글").contains("보기 글"));
    }

    #[test]
    fn field_changes_show_now_and_next() {
        let it = v(r#"{"title": "보고서", "day": "2026-12-28", "starts_at": "09:30:00", "props": {"점심": "밥", "저녁": "죽"}}"#);
        let got = change_fields(&v(r#"{"day": "2026-12-30", "starts_at": "10:00", "props": {"점심": "국수"}}"#), &it);
        assert_eq!(
            got,
            [
                ("날짜".to_owned(), "2026-12-28".to_owned(), "2026-12-30".to_owned()),
                ("시작 시각".to_owned(), "09:30".to_owned(), "10:00".to_owned()),
                ("점심".to_owned(), "밥".to_owned(), "국수".to_owned()),
            ]
        );
    }
}
