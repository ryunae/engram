//! 리베레토로 보내기 화면. 고른 노트만, 주인이 누를 때 초안으로 보낸다(2026-12-27 사용자 선택). 보낸 뒤 글의 원본은 리베레토다.
//!
//! - 노트 화면의 칸([`side`]): 보낸 적 없으면 「리베레토로 보내기」(보내기 전 확인으로), 보냈으면 보낸 때와 「리베레토에서 열기」,
//!   끝나지 않은 보내기가 있으면 그 상태와 「보낼 글 확인」. 리베레토 연결이 켜졌고 주인 쪽이 볼 때만 있다.
//! - 보내기 전 확인(`/modules/libretto/send/<노트>`): API `GET /libretto/preview` 가 바꾼 그대로의 나갈 글, 바꾼 것(빠진 그림,
//!   푼 링크, 가린 노트, 안쪽 주소, 사람 이름), 막는 까닭. 막는 까닭이 없을 때만 보내기 단추(동작 `libretto_send`, 본 판과 지문).
//! - 보낸 줄 하나(`/modules/libretto/sends/<줄>`): 그 줄이 보낼 글 그대로, 상태와 까닭, 「다시 보내기」와 「보내기 취소」.
//! - 리베레토 화면(`/modules/libretto`, [`module_blocks`]): 손볼 글(다시 보낼 차례, 꺼져서 멈춤, 멈춤, 보내는 중)과 보낸 글.
//!   리베레토의 글 목록은 그쪽이 목록을 내주면(posts.read) 더한다.
//!
//! 읽기는 모두 주인만인 API 라 봇 토큰은 API 가 막고(403), 쓰기 셋은 동작 표에서 사람만이다. 토큰 값은 화면에 오지 않는다.

use engram_core::json::Value;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Doc, Group, Kind, Level, Notice, Row, Section, SendSide, SendView, Style, Tab, Toast, You};
use crate::guard::Caller;
use crate::outer;
use crate::views::item::PREFIX as ITEM;
use crate::views::proposal::when;
use crate::words;

pub const MODULE: &str = "libretto";
/// 보내기 전 확인(노트 번호). 같은 주소의 POST 가 보내기다.
pub const SEND_PREFIX: &str = "/modules/libretto/send/";
/// 보낸 줄 하나(줄 번호). `…/again`, `…/cancel` 의 POST 가 다시 보내기와 취소다.
pub const SENT_PREFIX: &str = "/modules/libretto/sends/";
/// 원고 글은 원고 모듈이 묶어 내보내니 보내지 않는다(API 도 막는다).
const MANUSCRIPT_TYPE: &str = "원고 글";

/// 주소로 받는 알림 코드. 보내기와 다시 보내기, 취소가 끝나거나 거절되면 이 화면들로 돌아온다.
pub const DID_CODES: &[&str] = &["lib_sent", "lib_sending", "lib_retry", "lib_stopped", "lib_cancelled"];
pub const SAY_CODES: &[&str] = &[
    "link_off",
    "link_not_ready",
    "version_conflict",
    "send_changed",
    "link_sensitive",
    "link_secret",
    "link_not_note",
    "link_no_title",
    "link_empty",
    "link_too_long",
    "send_open",
    "already_sent",
    "send_busy",
    "send_closed",
    "not_owner",
    "not_found",
    "bad_form",
    "api_down",
    "api_timeout",
    "api_refused",
    "api_broken",
];
/// 보내기 전 확인의 막는 까닭(API `blocks`). 이 밖의 코드는 받지 않는다.
const BLOCKS: &[&str] = &[
    "link_not_note",
    "link_sensitive",
    "link_secret",
    "link_no_title",
    "link_empty",
    "link_too_long",
    "link_off",
    "link_not_ready",
    "send_open",
    "already_sent",
];
/// 끝나지 않은 보내기 가운데 사람이 손볼 수 있는 것(다시 보내기, 취소).
const FIXABLE: [&str; 3] = ["retry", "off", "stopped"];
/// 리베레토 화면의 손볼 글과 보낸 글 한 쪽.
const LIST: usize = 50;

pub struct Ask<'a> {
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
}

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

fn num(v: &Value, k: &str) -> usize {
    int(v, k).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn strs(v: &Value, k: &str) -> Vec<String> {
    match get(v, k) {
        Some(Value::List(l)) => l.iter().filter_map(|x| if let Value::Str(t) = x { Some(t.clone()) } else { None }).collect(),
        _ => Vec::new(),
    }
}

fn rows(v: &Value) -> &[Value] {
    match v {
        Value::List(l) => l,
        _ => &[],
    }
}

/// `/modules/libretto/send/301`, `…/301.md` 의 번호.
pub fn id_of<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(prefix)?;
    let id = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    crate::views::item::digits(id).then_some(id)
}

/// 설정 `[modules] enabled` 에 리베레토가 있는가.
pub fn built(web: &Web) -> bool {
    web.cfg.modules.iter().any(|m| m.name == MODULE && m.on)
}

fn today(web: &Web) -> jiff::civil::Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

/// 받는 쪽이 준 글 주소. API 가 등록한 https 사이트 안의 것만 남기지만 여기서도 https 만 링크로 만든다.
fn away(url: Option<&str>) -> Option<String> {
    url.filter(|u| u.starts_with("https://") && u.len() <= 2000 && !u.chars().any(|c| c.is_whitespace() || c.is_control()))
        .map(str::to_owned)
}

fn notice(level: Level, code: &'static str, text: String, link: Option<(&str, String)>) -> Notice {
    Notice { level, code, text, link: link.map(|(t, h)| (t.to_owned(), h)) }
}

fn toast(ask: &Ask<'_>, title: &str) -> Option<Toast> {
    if let Some(code) = ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    }
    ask.did.and_then(|c| DID_CODES.iter().find(|x| **x == c)).map(|code| Toast {
        code,
        text: words::did(code, title),
        warn: matches!(*code, "lib_retry" | "lib_stopped"),
        undo: None,
    })
}

fn fail_of(e: ApiFail) -> Doc {
    match e {
        ApiFail::Refused(404, _) => Doc::fail(404, "not_found", None),
        e => {
            let (code, why) = e.status();
            Doc::fail(code, why, None)
        }
    }
}

/// 노트 판이 보낸 판보다 새가(보낸 뒤 고침).
fn edited(row: &Value) -> bool {
    let sent = num(row, "item_version");
    get(row, "item_now").is_some_and(|n| num(n, "version") > sent)
}

/// 보내기 전 확인 화면.
pub async fn check(web: &Web, who: &Caller, id: &str, ask: &Ask<'_>) -> Doc {
    if !built(web) {
        return Doc::fail(404, "not_found", None);
    }
    let b = bearer(who, || web.cfg.owner_token());
    let v = match web.api.get(b, format!("/libretto/preview?id={id}")).await {
        Ok(v) => v,
        Err(e) => return fail_of(e),
    };
    let today = today(web);
    let item = get(&v, "item").cloned().unwrap_or(Value::Null);
    let note_title = s(&item, "title").unwrap_or("").to_owned();
    let version = int(&item, "version").unwrap_or_default();
    let blocks: Vec<&'static str> = strs(&v, "blocks").iter().filter_map(|c| BLOCKS.iter().find(|x| *x == c).copied()).collect();
    let open = get(&v, "open").filter(|o| !matches!(o, Value::Null));
    let last = get(&v, "last").filter(|o| !matches!(o, Value::Null));

    let mut notes = vec![notice(Level::Info, "libretto_after", words::LIB_AFTER.to_owned(), None)];
    for code in &blocks {
        let link = match *code {
            "link_off" => Some((words::LINK_OFF_GO, outer::PATH.to_owned())),
            "send_open" => open.and_then(|o| int(o, "id")).map(|sid| (words::LIB_CHECK, format!("{SENT_PREFIX}{sid}"))),
            _ => None,
        };
        notes.push(notice(Level::Warn, code, words::reason(code).to_owned(), link));
    }

    let mut fields: Vec<(&'static str, String)> = Vec::new();
    fields.push((words::F_SITE, s(&v, "site").map_or_else(|| words::NOT_SET.to_owned(), str::to_owned)));
    fields.push((words::F_CHARS, words::lib_chars(num(&v, "chars"))));
    let people = strs(&v, "people");
    if !people.is_empty() {
        fields.push((words::F_PEOPLE, people.join(", ")));
    }
    let images: Vec<String> =
        strs(&v, "images").into_iter().map(|a| if a.trim().is_empty() { words::LIB_NO_NAME.to_owned() } else { a }).collect();
    if !images.is_empty() {
        fields.push((words::F_IMAGES, format!("{} | {}", words::lib_count(images.len()), images.join(", "))));
    }
    let links = strs(&v, "links");
    if !links.is_empty() {
        fields.push((words::F_LINKS, format!("{} | {}", words::lib_count(links.len()), links.join(", "))));
    }
    for (k, n) in [(words::F_HIDDEN, num(&v, "hidden")), (words::F_INNER, num(&v, "inner"))] {
        if n > 0 {
            fields.push((k, words::lib_count(n)));
        }
    }
    let lowered = num(&v, "lowered");
    if lowered > 0 {
        fields.push((words::F_LOWERED, words::lib_lowered(lowered)));
    }
    let marks = num(&v, "marks");
    if marks > 0 {
        fields.push((words::F_MARKS, words::lib_marks(marks)));
    }
    if let Some(l) = last {
        fields.push((words::F_SENT_AT, when(web, s(l, "done_at"), today).unwrap_or_default()));
    }

    let acts = if blocks.is_empty() {
        Act::new(find("libretto_send"), &[id], true)
            .map(|a| a.with("v", Some(version.clone())).with("print", s(&v, "print").map(str::to_owned)))
            .into_iter()
            .collect()
    } else {
        Vec::new()
    };
    let view = SendView {
        code: "check",
        id: None,
        state: None,
        title: s(&v, "title").unwrap_or("").to_owned(),
        body: s(&v, "body").unwrap_or("").to_owned(),
        note: Some((id.to_owned(), note_title.clone())),
        fields,
        notes,
        acts,
        open: last.and_then(|l| away(s(l, "url"))),
        back: (words::LIB_BACK_NOTE, format!("{ITEM}{id}")),
    };
    let mut d =
        Doc::page(format!("{SEND_PREFIX}{id}"), format!("{} | {}", words::LIB_CHECK, words::LIBRETTO), Tab::Module(MODULE), You::of(who));
    d.toast = toast(ask, &note_title);
    d.blocks.push(Block::Send(Box::new(view)));
    d
}

/// 보낸 줄 하나의 상태 풀이.
fn state_note(state: &str) -> Option<Notice> {
    let level = if matches!(state, "off" | "stopped") { Level::Warn } else { Level::Info };
    let code = match state {
        "sending" => "lib_state_sending",
        "retry" => "lib_state_retry",
        "off" => "lib_state_off",
        "stopped" => "lib_state_stopped",
        "done" => "lib_state_done",
        "cancelled" => "lib_state_cancelled",
        _ => return None,
    };
    Some(notice(level, code, words::lib_state_note(state).to_owned(), None))
}

/// 보낸 줄 하나의 화면.
pub async fn sent(web: &Web, who: &Caller, sid: &str, ask: &Ask<'_>) -> Doc {
    if !built(web) {
        return Doc::fail(404, "not_found", None);
    }
    let b = bearer(who, || web.cfg.owner_token());
    let row = match web.api.get(b, format!("/libretto/send?id={sid}")).await {
        Ok(v) => v,
        Err(e) => return fail_of(e),
    };
    let today = today(web);
    let state = s(&row, "state").unwrap_or("").to_owned();
    let fixable = FIXABLE.contains(&state.as_str());
    let here = format!("{SENT_PREFIX}{sid}");

    let mut fields: Vec<(&'static str, String)> = vec![(words::F_STATE, words::lib_state(&state).to_owned())];
    if state != "done" && state != "cancelled" {
        fields.push((words::F_TRIES, words::lib_tries(num(&row, "tries"))));
    }
    if let Some(t) = when(web, s(&row, "tried_at"), today) {
        fields.push((words::F_TRIED, t));
    }
    if state == "retry"
        && let Some(t) = when(web, s(&row, "next_at"), today)
    {
        fields.push((words::F_NEXT, t));
    }
    if let Some(e) = s(&row, "error").filter(|e| !e.is_empty()) {
        let mut why = words::lib_error(e);
        if let Some(st) = int(&row, "status").filter(|n| n != "0") {
            why.push_str(&format!(" | HTTP {st}"));
        }
        if let Some(dt) = s(&row, "detail").filter(|d| !d.trim().is_empty()) {
            why.push_str(&format!(" | {dt}"));
        }
        fields.push((words::F_WHY, why));
    }
    if let Some(a) = s(&row, "answer") {
        fields.push((words::F_ANSWER, words::lib_answer(a).to_owned()));
    }
    if let Some(t) = when(web, s(&row, "done_at"), today).filter(|_| state == "done") {
        fields.push((words::F_SENT_AT, t));
    }
    fields.push((words::F_CHARS, words::lib_chars(s(&row, "body").map_or(0, |b| b.chars().count()))));

    let mut notes: Vec<Notice> = state_note(&state).into_iter().collect();
    if edited(&row) {
        notes.push(notice(Level::Info, "lib_edited", words::LIB_EDITED.to_owned(), None));
    }
    let mut acts = Vec::new();
    if fixable {
        acts.extend(Act::new(find("libretto_again"), &[sid], true));
        acts.extend(Act::new(find("libretto_cancel"), &[sid], false).map(|a| a.with("back", Some(here.clone()))));
        notes.push(notice(Level::Info, "lib_cancel_note", words::LIB_CANCEL_NOTE.to_owned(), None));
    }
    let note = int(&row, "item_id").map(|i| {
        let t = get(&row, "item_now").and_then(|n| s(n, "title")).or(s(&row, "title")).unwrap_or("").to_owned();
        (i, t)
    });
    let title = s(&row, "title").unwrap_or("").to_owned();
    let view = SendView {
        code: "sent",
        id: Some(sid.to_owned()),
        state: Some(state.clone()),
        title: title.clone(),
        body: s(&row, "body").unwrap_or("").to_owned(),
        note,
        fields,
        notes,
        acts,
        open: (state == "done").then(|| away(s(&row, "url"))).flatten(),
        back: (words::LIB_BACK_MODULE, outer::href(MODULE)),
    };
    let head = if fixable || state == "sending" { words::LIB_CHECK } else { words::LIB_SENT_ONE };
    let mut d = Doc::page(here, format!("{head} | {}", words::LIBRETTO), Tab::Module(MODULE), You::of(who));
    d.toast = toast(ask, &title);
    d.blocks.push(Block::Send(Box::new(view)));
    d
}

/// 노트 화면의 리베레토 칸. 노트(원고 글 빼고)이고, 리베레토가 설정에 있고 켜졌으며, 주인 쪽(사람 기기, 이 맥 안)이 볼 때만.
/// 연결 상태(`GET /libretto`)와 그 노트의 보낸 줄(`GET /libretto/sends?item=`)을 함께 읽는다. 못 읽으면 칸이 없다.
pub async fn side(web: &Web, who: &Caller, item: &Value) -> Option<SendSide> {
    if !built(web) || who.is_bot() || s(item, "kind") != Some("note") || s(item, "type") == Some(MANUSCRIPT_TYPE) {
        return None;
    }
    let id = int(item, "id")?;
    let o = outer::find_outer(MODULE)?;
    let b = bearer(who, || web.cfg.owner_token());
    b.as_ref()?;
    let today = today(web);
    let (st, list) = tokio::join!(
        outer::read_one(web, who, o, today, outer::PATH),
        web.api.get(b.clone(), format!("/libretto/sends?item={id}&limit=5"))
    );
    if !st.link.in_menu() {
        return None;
    }
    let list = list.ok()?;
    let open = rows(&list).iter().find(|r| matches!(s(r, "state"), Some("sending" | "retry" | "off" | "stopped")));
    let done = rows(&list).iter().find(|r| s(r, "state") == Some("done"));
    Some(match (open, done) {
        (Some(r), _) => {
            let state = s(r, "state").unwrap_or("");
            SendSide {
                code: "open",
                line: Some(words::lib_open_line(state)),
                warn: state != "sending",
                go: int(r, "id").map(|sid| (words::LIB_CHECK, format!("{SENT_PREFIX}{sid}"))),
                open: None,
            }
        }
        (None, Some(r)) => {
            let mut line = words::lib_sent_line(&when(web, s(r, "done_at"), today).unwrap_or_default());
            if edited(r) {
                line.push_str(&format!(" | {}", words::LIB_EDITED_SHORT));
            }
            SendSide { code: "sent", line: Some(line), warn: false, go: None, open: away(s(r, "url")) }
        }
        (None, None) => {
            SendSide { code: "new", line: None, warn: false, go: Some((words::LIB_SEND, format!("{SEND_PREFIX}{id}"))), open: None }
        }
    })
}

fn list_fail(e: ApiFail) -> Block {
    let code = e.status().1;
    Block::Notice(notice(Level::Warn, code, words::reason(code).to_owned(), None))
}

/// 리베레토 화면의 손볼 글과 보낸 글(켜졌을 때만 부른다). 글 목록 자리는 알림으로 남긴다.
pub async fn module_blocks(web: &Web, who: &Caller) -> Vec<Block> {
    let b = bearer(who, || web.cfg.owner_token());
    let today = today(web);
    let (open, all) = tokio::join!(
        web.api.get(b.clone(), format!("/libretto/sends?open=1&limit={LIST}")),
        web.api.get(b.clone(), format!("/libretto/sends?limit={LIST}"))
    );
    let mut out = vec![Block::Notice(notice(Level::Info, "libretto_list_later", words::LIB_LIST_LATER.to_owned(), None))];
    let back = outer::href(MODULE);
    match open {
        Ok(v) => {
            let fix: Vec<Row> = rows(&v)
                .iter()
                .filter_map(|r| {
                    let sid = int(r, "id")?;
                    let state = s(r, "state").unwrap_or("");
                    let mut row = Row::new(Kind::Note, s(r, "title").unwrap_or(""));
                    row.href = Some(format!("{SENT_PREFIX}{sid}"));
                    row.meta.push(words::lib_state(state).to_owned());
                    if let Some(e) = s(r, "error").filter(|e| !e.is_empty()) {
                        row.meta.push(words::lib_error_short(e).to_owned());
                    }
                    if let Some(t) = when(web, s(r, "tried_at"), today) {
                        row.meta.push(t);
                    }
                    row.flagged = state != "sending";
                    if FIXABLE.contains(&state) {
                        row.acts.extend(Act::new(find("libretto_cancel"), &[&sid], false).map(|a| a.with("back", Some(back.clone()))));
                    }
                    Some(row)
                })
                .collect();
            out.push(Block::Section(Section {
                role: "libretto-fix",
                title: words::LIB_FIX,
                note: Some(words::LIB_FIX_NOTE),
                style: Style::List,
                groups: vec![Group { label: None, rows: fix }],
                empty: words::LIB_FIX_EMPTY,
                more: 0,
                next: None,
            }));
        }
        Err(e) => out.push(list_fail(e)),
    }
    match all {
        Ok(v) => {
            let sent: Vec<Row> = rows(&v)
                .iter()
                .filter(|r| s(r, "state") == Some("done"))
                .filter_map(|r| {
                    let sid = int(r, "id")?;
                    let mut row = Row::new(Kind::Note, s(r, "title").unwrap_or(""));
                    match away(s(r, "url")) {
                        Some(u) => {
                            row.href = Some(u);
                            row.away = true;
                        }
                        None => row.href = Some(format!("{SENT_PREFIX}{sid}")),
                    }
                    if let Some(t) = when(web, s(r, "done_at"), today) {
                        row.meta.push(t);
                    }
                    if let Some(a) = s(r, "answer") {
                        row.meta.push(words::lib_answer(a).to_owned());
                    }
                    if edited(r) {
                        row.meta.push(words::LIB_EDITED_SHORT.to_owned());
                    }
                    Some(row)
                })
                .collect();
            out.push(Block::Section(Section {
                role: "libretto-sent",
                title: words::LIB_SENT,
                note: Some(words::LIB_SENT_NOTE),
                style: Style::List,
                groups: vec![Group { label: None, rows: sent }],
                empty: words::LIB_SENT_EMPTY,
                more: 0,
                next: None,
            }));
        }
        Err(e) => out.push(list_fail(e)),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_take_only_digits() {
        assert_eq!(id_of("/modules/libretto/send/301", SEND_PREFIX), Some("301"));
        assert_eq!(id_of("/modules/libretto/send/301.md", SEND_PREFIX), Some("301"));
        assert_eq!(id_of("/modules/libretto/sends/7.json", SENT_PREFIX), Some("7"));
        assert_eq!(id_of("/modules/libretto/send/x", SEND_PREFIX), None);
        assert_eq!(id_of("/modules/libretto/send/", SEND_PREFIX), None);
        assert_eq!(id_of("/modules/libretto/send/../now", SEND_PREFIX), None);
    }

    #[test]
    fn only_https_answers_become_links() {
        assert_eq!(away(Some("https://example.com/p/1")).as_deref(), Some("https://example.com/p/1"));
        assert_eq!(away(Some("http://example.com/p/1")), None);
        assert_eq!(away(Some("javascript:alert(1)")), None);
        assert_eq!(away(Some("https://example.com/a b")), None);
        assert_eq!(away(None), None);
    }

    #[test]
    fn codes_have_words() {
        for c in SAY_CODES.iter().chain(BLOCKS) {
            assert_ne!(words::reason(c), words::reason("__nope__"), "{c} 의 글이 없음");
        }
        for c in DID_CODES {
            assert!(!words::did(c, "").is_empty(), "{c} 의 글이 없음");
        }
    }
}
