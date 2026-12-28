//! 노트 손보기 화면 읽기(2026-12-28 옛 화면에서 옮김): 새 노트(`/notes/new`), 버전 관리(`/items/N/versions`), 태그(`/tags`).
//! 내용과 그리기는 `crate::notes`, 쓰기는 `crate::notes_write` 다.
//!
//! - 버전 관리는 `GET /item`(제목, 종류), `GET /item/versions`(본문이 바뀐 버전), 고른 버전이면 `GET /item/version`(그때 글, 쪽을
//!   이어 붙인다)이나 `GET /item/version/compare`(지금 글과의 다른 줄)를 부른다. 노트와 작업일지만 받는다(옛 화면과 같다).
//! - 태그는 `GET /tags`(쓴 수로 거르면 `?max=`)를 부르고, 미리 보기(`?look=1`)는 `POST /tags`(apply 없이, 주인만)로 바뀔 수를 묻는다.
//!   미리 보기는 DB 를 바꾸지 않는다(`core.tag_preview`).

use engram_core::json::Value;
use engram_core::py::quote_plus;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Chip, Doc, Tab, Toast, You};
use crate::guard::Caller;
use crate::notes::{
    self, MAX_CHIPS, NEW_PATH, NewNote, NotesView, PICK_MAX, Shown, TAG_NAME_MAX, TAG_WORK, TAGS_PATH, TAGS_TOP, TagForm, TagOp,
    TagPreview, TagRow, TagsView, VERSIONS_TOP, VerRow, Versions,
};
use crate::views::item::{JOIN_PARTS, PREFIX, digits};
use crate::words;

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    match get(v, k) {
        Some(Value::Str(x)) => x,
        _ => "",
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn n(v: &Value, k: &str) -> usize {
    int(v, k).and_then(|x| x.parse().ok()).unwrap_or(0)
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

fn strs(v: &Value, k: &str) -> Vec<String> {
    list(v, k).iter().filter_map(|t| if let Value::Str(x) = t { Some(x.clone()) } else { None }).collect()
}

fn fail(e: ApiFail) -> Doc {
    match e {
        ApiFail::Refused(404, _) => Doc::fail(404, "not_found", None),
        e => {
            let (code, why) = e.status();
            Doc::fail(code, why, None)
        }
    }
}

/// 거절 알림(정해 둔 까닭만).
fn say_toast(say: Option<&str>) -> Option<Toast> {
    let code = say.and_then(|c| SAY_CODES.iter().find(|x| **x == c))?;
    Some(Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None })
}

/// 주소로 받는 까닭 코드.
pub const SAY_CODES: &[&str] = &[
    "version_conflict",
    "version_gone",
    "version_same",
    "not_found",
    "bad_form",
    "empty_title",
    "too_long",
    "tag_too_long",
    "too_many_tags",
    "key_reused",
    "tag_none",
    "tag_one",
    "tag_target",
    "tag_same",
    "tag_protected",
    "tag_bad",
    "tag_op_gone",
    "not_owner",
];

// --- 새 노트 ---

/// 새 노트 양식에 미리 넣는 것(`?title=`, 거절된 뒤 친 글).
#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub title: String,
    pub body: String,
    pub tags: String,
}

pub fn new_note(web: &Web, who: &Caller, draft: Draft, say: Option<&str>) -> Doc {
    let you = You::of(who);
    let _ = web;
    let up = Act::new(find("file_add"), &[], false);
    let view = NewNote {
        act: Act::new(find("note_new"), &[], true).expect("경로 값이 없다"),
        up,
        key: engram_cli::ids::uuid4().replace('-', ""),
        title: draft.title.chars().take(crate::views::item::TITLE_MAX).collect(),
        body: draft.body,
        tags: draft.tags,
    };
    let mut d = Doc::page(NEW_PATH, words::NOTE_NEW, Tab::Notes, you);
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = say_toast(say);
    d.blocks.push(Block::Notes(Box::new(NotesView::New(Box::new(view)))));
    d
}

// --- 버전 관리 ---

#[derive(Clone, Debug, Default)]
pub struct VerAsk<'a> {
    pub v: Option<&'a str>,
    pub cmp: bool,
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
}

/// 주소의 항목 번호(`/items/7/versions`, `.md`, `.json`).
pub fn versions_id(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(PREFIX)?;
    let rest = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    let id = rest.strip_suffix(notes::VERSIONS_END)?;
    digits(id).then_some(id)
}

/// 버전 하나의 그때 글. 쪽으로 나뉘었으면 `JOIN_PARTS` 쪽까지 이어 붙인다(더 길면 앞만, `cut`).
async fn version_body(web: &Web, b: Option<String>, id: &str, v: &str) -> Result<(Value, String, bool), ApiFail> {
    let first = web.api.get(b.clone(), format!("/item/version?id={id}&v={v}")).await?;
    let parts = int(&first, "body_parts").and_then(|x| x.parse::<u32>().ok()).unwrap_or(1).max(1);
    let mut body = s(&first, "body").to_owned();
    let upto = parts.min(JOIN_PARTS);
    if upto > 1 {
        let mut set = tokio::task::JoinSet::new();
        for p in 2..=upto {
            let (api, b, path) = (web.api.clone(), b.clone(), format!("/item/version?id={id}&v={v}&part={p}"));
            set.spawn(async move { (p, api.get(b, path).await) });
        }
        let mut got = set.join_all().await;
        got.sort_by_key(|(p, _)| *p);
        for (_, page) in got {
            body.push_str(s(&page?, "body"));
        }
    }
    Ok((first, body, parts > JOIN_PARTS))
}

fn who_of(web: &Web, actor: &str) -> String {
    if web.cfg.is_owner(actor) { words::ME.to_owned() } else { web.cfg.bot(actor).name }
}

pub async fn versions(web: &Web, who: &Caller, id: &str, ask: &VerAsk<'_>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let (item, rows) = tokio::join!(
        web.api.get(b.clone(), format!("/item?id={id}")),
        web.api.get(b.clone(), format!("/item/versions?id={id}&limit={VERSIONS_TOP}")),
    );
    let item = match item {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    if !crate::views::item::note_like(&item) {
        return Doc::fail(404, "not_found", None);
    }
    let rows = match rows {
        Ok(Value::List(l)) => l,
        Ok(_) => return Doc::fail(502, "api_broken", None),
        Err(e) => return fail(e),
    };
    let base = notes::versions_path(id);
    let newest = rows.first().and_then(|r| int(r, "version"));
    let picked = ask.v.filter(|v| digits(v));
    let line = |r: &Value| -> (VerRow, Option<i64>, String) {
        let v = int(r, "version").unwrap_or_default();
        let at = s(r, "at");
        let t = at.parse::<jiff::Timestamp>().ok().map(|t| t.as_second());
        let row = VerRow {
            href: format!("{base}?v={v}"),
            at: notes::short_at(at),
            who: who_of(web, s(r, "actor")),
            chars: n(r, "chars"),
            now: newest.as_deref() == Some(v.as_str()),
            on: picked == Some(v.as_str()),
            v,
            folded: Vec::new(),
        };
        (row, t, s(r, "actor").to_owned())
    };
    let list = notes::fold(rows.iter().map(line).collect());
    let title = s(&item, "title").to_owned();
    let shown = match picked {
        Some(v) => match shown(web, b, &item, id, v, ask.cmp, newest.as_deref(), &base).await {
            Ok(s) => Some(s),
            Err(ApiFail::Refused(404, _)) => return Doc::fail(404, "not_found", None),
            Err(e) => return fail(e),
        },
        None => None,
    };
    let view = Versions { id: id.to_owned(), title: title.clone(), back: format!("{PREFIX}{id}"), rows: list, shown };
    let mut d = Doc::page(base, format!("{title} | {}", words::VERSIONS), crate::views::item::tab_of(&item), you);
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = say_toast(ask.say);
    d.blocks.push(Block::Notes(Box::new(NotesView::Versions(Box::new(view)))));
    d
}

#[allow(clippy::too_many_arguments)] // 고른 버전 하나를 그리는 데 드는 읽은 것들
async fn shown(
    web: &Web,
    b: Option<String>,
    item: &Value,
    id: &str,
    v: &str,
    cmp: bool,
    newest: Option<&str>,
    base: &str,
) -> Result<Shown, ApiFail> {
    let (got, body, cut) = version_body(web, b.clone(), id, v).await?;
    // 고른 번호가 본문을 바꾼 버전이 아니면 API 는 그 앞의 버전을 준다(옛 화면과 같다)
    let real = int(&got, "version").unwrap_or_else(|| v.to_owned());
    let current = newest == Some(real.as_str());
    let cmp = cmp && !current;
    let mut chips = Vec::new();
    if !current {
        chips.push(Chip { code: "read", label: words::VERSION_READ.to_owned(), count: None, href: format!("{base}?v={real}"), here: !cmp });
        chips.push(Chip {
            code: "compare",
            label: words::VERSION_COMPARE.to_owned(),
            count: None,
            href: format!("{base}?v={real}&cmp=1"),
            here: cmp,
        });
    }
    let (mut pieces, mut same) = (Vec::new(), false);
    if cmp {
        let c = web.api.get(b, format!("/item/version/compare?id={id}&v={real}")).await?;
        same = matches!(get(&c, "same"), Some(Value::Bool(true)));
        let marks = list(&c, "marks");
        pieces = list(&c, "pieces")
            .iter()
            .enumerate()
            .map(|(i, p)| notes::piece_of(p, marks.get(i).filter(|m| !matches!(m, Value::Null))))
            .collect();
    }
    let body_html = if cmp || body.trim().is_empty() {
        String::new()
    } else {
        let (html, _) = engram_mdhtml::render_doc(&body, None, false, cut);
        crate::views::item::fix_links(&html, web.cfg.old_url.as_deref().map(|u| u.trim_end_matches('/')))
    };
    let restore =
        (!current).then(|| Act::new(find("version_restore"), &[id, &real], false)).flatten().map(|a| a.with("cur", int(item, "version")));
    Ok(Shown {
        at: notes::short_at(s(&got, "at")),
        who: who_of(web, s(&got, "actor")),
        v: real,
        current,
        cmp,
        chips,
        body,
        body_html,
        cut,
        pieces,
        same,
        restore,
    })
}

// --- 태그 ---

#[derive(Clone, Debug, Default)]
pub struct TagAsk<'a> {
    pub max: Option<&'a str>,
    pub look: bool,
    pub op: Option<&'a str>,
    pub to: Option<&'a str>,
    pub picked: Vec<&'a str>,
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
    pub n: Option<&'a str>,
    pub op_id: Option<&'a str>,
}

/// 고른 태그 작업을 읽는다. 거절이면 까닭 코드다(API 에 묻기 전에 본다).
pub fn tag_work(op: &str, picked: &[&str], to: &str) -> Result<(&'static str, Vec<String>, Option<String>), &'static str> {
    let op = TAG_WORK.iter().map(|(k, _)| *k).find(|k| *k == op).ok_or("bad_form")?;
    let mut tags: Vec<String> = Vec::new();
    for t in picked.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        if t.chars().count() > TAG_NAME_MAX {
            return Err("tag_bad");
        }
        if !tags.iter().any(|x| x == t) {
            tags.push(t.to_owned());
        }
    }
    if tags.is_empty() {
        return Err("tag_none");
    }
    if tags.len() > PICK_MAX {
        return Err("bad_form");
    }
    if op == "rename" && tags.len() > 1 {
        return Err("tag_one");
    }
    if op == "delete" {
        return Ok((op, tags, None));
    }
    let to = to.trim().trim_start_matches('#').trim();
    if to.is_empty() {
        return Err("tag_target");
    }
    if to.chars().count() > crate::views::item::TAG_CHARS || to.chars().any(|c| c.is_whitespace() || c == ',' || c == '#' || c.is_control())
    {
        return Err("tag_bad");
    }
    // 이름 바꾸기는 같은 이름이면 할 일이 없다. 합치기는 고른 태그 하나로 합칠 수 있다(API 가 그 태그를 둔다)
    if op == "rename" && tags.iter().any(|t| t == to) || tags.iter().all(|t| t == to) {
        return Err("tag_same");
    }
    Ok((op, tags, Some(to.to_owned())))
}

/// 태그 API 의 거절을 알림 코드로.
pub fn tag_fail(e: ApiFail) -> (u16, &'static str) {
    match &e {
        ApiFail::Refused(_, w) if w == "tag_protected" => (409, "tag_protected"),
        ApiFail::Refused(_, w) if w == "tag_same" => (409, "tag_same"),
        ApiFail::Refused(_, w) if w == "tag_undone" || w == "not_found" => (409, "tag_op_gone"),
        ApiFail::Refused(_, w) if w.starts_with("invalid_change") => (422, "bad_form"),
        ApiFail::Refused(403, _) => (403, "not_owner"),
        _ => e.status(),
    }
}

/// 태그 작업 본문(`POST /tags`). `apply` 가 아니면 미리 보기다.
pub fn tag_body(web: &Web, op: &str, tags: &[String], to: Option<&str>, apply: bool) -> Value {
    let mut m = vec![
        ("op", Value::str(op)),
        ("tags", Value::List(tags.iter().map(Value::str).collect())),
        ("target", to.map_or(Value::Null, Value::str)),
    ];
    if apply {
        m.push(("apply", Value::Bool(true)));
    }
    if let Some(o) = web.cfg.owner.as_deref() {
        m.push(("actor", Value::str(o)));
    }
    Value::Dict(m.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// 걸러 본 쓴 수(`1`, `4`만).
pub fn max_of(v: Option<&str>) -> Option<u32> {
    v.and_then(|m| m.parse::<u32>().ok()).filter(|m| MAX_CHIPS.contains(m))
}

/// 태그 화면 주소(거르기를 지킨다).
pub fn tags_href(max: Option<u32>) -> String {
    max.map_or_else(|| TAGS_PATH.to_owned(), |m| format!("{TAGS_PATH}?max={m}"))
}

pub async fn tags(web: &Web, who: &Caller, ask: &TagAsk<'_>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let max = max_of(ask.max);
    let path = match max {
        Some(m) => format!("/tags?max={m}"),
        None => "/tags".to_owned(),
    };
    let data = match web.api.get(b.clone(), path).await {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    let can = you.can_write() && you.can(find("tag_change"));
    let all = list(&data, "tags");
    let rows: Vec<TagRow> = all
        .iter()
        .take(TAGS_TOP)
        .map(|t| TagRow {
            tag: s(t, "tag").to_owned(),
            n: n(t, "n"),
            notes: n(t, "notes"),
            tasks: n(t, "tasks"),
            events: n(t, "events"),
            protected: matches!(get(t, "protected"), Some(Value::Bool(true))),
            on: ask.picked.contains(&s(t, "tag")),
        })
        .collect();
    let mut chips = vec![Chip { code: "all", label: words::TAGS_ALL.to_owned(), count: None, href: tags_href(None), here: max.is_none() }];
    for (m, label) in MAX_CHIPS.iter().zip([words::TAGS_ONCE, words::TAGS_FEW]) {
        chips.push(Chip { code: "max", label: label.to_owned(), count: None, href: tags_href(Some(*m)), here: max == Some(*m) });
    }
    let op = ask.op.filter(|o| TAG_WORK.iter().any(|(k, _)| k == o)).unwrap_or("merge");
    let to = ask.to.unwrap_or("").chars().take(TAG_NAME_MAX).collect::<String>();
    let form = can.then(|| TagForm { op: op.to_owned(), target: to.clone() });
    let preview = if ask.look && can { Some(preview(web, b.clone(), max, op, &ask.picked, &to).await) } else { None };
    let ops = list(&data, "ops")
        .iter()
        .map(|o| {
            let id = int(o, "id").unwrap_or_default();
            let undone = !matches!(get(o, "undone_at"), None | Some(Value::Null));
            let target = s(o, "target");
            TagOp {
                line: words::tag_op_line(s(o, "op"), &strs(o, "tags"), (!target.is_empty()).then_some(target)),
                n: n(o, "n"),
                at: notes::short_at(s(o, "created_at")),
                undo: (!undone)
                    .then(|| Act::new(find("tag_undo"), &[&id], false))
                    .flatten()
                    .map(|a| a.with("max", max.map(|m| m.to_string()))),
                undone,
                id,
            }
        })
        .collect();
    let aliases = list(&data, "aliases").iter().map(|a| (s(a, "alias").to_owned(), s(a, "tag").to_owned())).collect();
    let view = TagsView { max, chips, more: all.len().saturating_sub(rows.len()), rows, form, preview, ops, aliases };
    let mut d = Doc::page(TAGS_PATH, words::TAGS, Tab::Notes, you);
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = tag_toast(ask, max);
    d.blocks.push(Block::Notes(Box::new(NotesView::Tags(Box::new(view)))));
    d
}

async fn preview(web: &Web, b: Option<String>, max: Option<u32>, op: &str, picked: &[&str], to: &str) -> TagPreview {
    let cancel = tags_href(max);
    let shown: Vec<String> = picked.iter().map(|t| (*t).to_owned()).collect();
    let line = words::tag_op_line(op, &shown, (op != "delete" && !to.trim().is_empty()).then_some(to.trim()));
    let refused =
        |code| TagPreview { line: line.clone(), count: 0, samples: Vec::new(), act: None, fail: Some(code), cancel: cancel.clone() };
    let (op, tags, to) = match tag_work(op, picked, to) {
        Ok(w) => w,
        Err(code) => return refused(code),
    };
    let line = words::tag_op_line(op, &tags, to.as_deref());
    let out = match web.api.send(b, "POST", "/tags", &tag_body(web, op, &tags, to.as_deref(), false)).await {
        Ok(v) => v,
        Err(e) => return TagPreview { line, ..refused(tag_fail(e).1) },
    };
    let mut act = Act::new(find("tag_change"), &[], true).map(|a| a.with("op", Some(op.to_owned())).with("to", to.clone()));
    if let Some(a) = act.as_mut() {
        for t in &tags {
            a.fields.push(("t", t.clone()));
        }
        if let Some(m) = max {
            a.fields.push(("max", m.to_string()));
        }
    }
    TagPreview { line, count: n(&out, "count"), samples: strs(&out, "samples"), act, fail: None, cancel }
}

fn tag_toast(ask: &TagAsk, max: Option<u32>) -> Option<Toast> {
    if let Some(t) = say_toast(ask.say) {
        return Some(t);
    }
    let code = ["tag_changed", "tag_undone"].into_iter().find(|c| Some(*c) == ask.did)?;
    let count = ask.n.filter(|x| digits(x)).and_then(|x| x.parse().ok()).unwrap_or(0);
    let undo = (code == "tag_changed")
        .then(|| ask.op_id.filter(|o| digits(o)).and_then(|o| Act::new(find("tag_undo"), &[o], false)))
        .flatten()
        .map(|a| a.with("max", max.map(|m| m.to_string())));
    Some(Toast { code, text: words::tag_did(code, count), warn: false, undo })
}

/// 없는 링크의 이름으로 새 노트를 여는 주소.
pub fn new_href(title: &str) -> String {
    format!("{NEW_PATH}?title={}", quote_plus(title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_work_checks_before_asking_the_api() {
        assert_eq!(tag_work("merge", &[], "가"), Err("tag_none"));
        assert_eq!(tag_work("merge", &["가", "나"], " "), Err("tag_target"));
        assert_eq!(tag_work("rename", &["가", "나"], "다"), Err("tag_one"));
        assert_eq!(tag_work("rename", &["가"], "#가"), Err("tag_same"));
        assert_eq!(tag_work("merge", &["가"], "가"), Err("tag_same"));
        assert_eq!(tag_work("merge", &["가"], "다 라"), Err("tag_bad"));
        assert_eq!(tag_work("add", &["가"], "다"), Err("bad_form"));
        assert_eq!(tag_work("merge", &["가", "나", "가"], "#나"), Ok(("merge", vec!["가".into(), "나".into()], Some("나".into()))));
        assert_eq!(tag_work("delete", &["가"], "아무거나"), Ok(("delete", vec!["가".into()], None)));
        assert_eq!(versions_id("/items/7/versions"), Some("7"));
        assert_eq!(versions_id("/items/7/versions.json"), Some("7"));
        assert_eq!(versions_id("/items/x/versions"), None);
        assert_eq!(max_of(Some("4")), Some(4));
        assert_eq!(max_of(Some("3")), None);
    }
}
