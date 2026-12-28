//! 리베레토로 보내기 화면. 고른 노트만, 주인이 누를 때 초안으로 보낸다(2026-12-27 사용자 선택). 보낸 뒤 글의 원본은 리베레토다.
//!
//! - 노트 화면의 칸([`side`]): 보낸 적 없으면 「리베레토로 보내기」(보내기 전 확인으로), 보냈으면 보낸 때와 「리베레토에서 열기」,
//!   끝나지 않은 보내기가 있으면 그 상태와 「보낼 글 확인」. 리베레토 연결이 켜졌고 주인 쪽이 볼 때만 있다.
//! - 보내기 전 확인(`/modules/libretto/send/<노트>`): API `GET /libretto/preview` 가 바꾼 그대로의 나갈 글, 바꾼 것(빠진 그림,
//!   푼 링크, 가린 노트, 안쪽 주소, 사람 이름), 막는 까닭. 막는 까닭이 없을 때만 보내기 단추(동작 `libretto_send`, 본 판과 지문).
//! - 보낸 줄 하나(`/modules/libretto/sends/<줄>`): 그 줄이 보낼 글 그대로, 상태와 까닭, 「다시 보내기」와 「보내기 취소」.
//! - 리베레토 화면(`/modules/libretto`, [`module_blocks`]): 손볼 글(다시 보낼 차례, 꺼져서 멈춤, 멈춤, 보내는 중, 그리고
//!   리베레토 목록의 곁에 둔 새 글, 초안, 고치는 중), 나온 글(공개한 글과 읽음), 버린 글, 목록에 아직 없는 보낸 글.
//!   글 목록은 API 가 리베레토에서 읽어 둔 것(`GET /libretto/posts`, posts.read.v1)이고, 사람이 화면을 열면 먼저 물어 본다.
//!   가는 동작(마무리, 고르기, 열기)은 모두 리베레토 주소의 새 창 링크다. 받은 글자는 글자로만 그린다.
//!
//! 읽기는 모두 주인만인 API 라 봇 토큰은 API 가 막고(403), 쓰기 셋은 동작 표에서 사람만이다. 토큰 값은 화면에 오지 않는다.

use engram_core::json::Value;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{
    Act, Block, Chip, Doc, Group, Kind, Level, Mark, Notice, Row, Section, SendDiff, SendSide, SendView, Style, Tab, Toast, You,
};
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
pub const DID_CODES: &[&str] =
    &["lib_sent", "lib_resent", "lib_held", "lib_skipped", "lib_sending", "lib_retry", "lib_stopped", "lib_cancelled"];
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
    "not_sent",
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
/// 리베레토 화면의 구역 하나에 보이는 줄 수. 나머지는 수만 적는다.
const LIST: usize = 50;
/// 읽어 온 글 목록의 종류(API `GET /libretto` 의 `reads` 칸 이름).
pub const POSTS_KIND: &str = "posts.read.v1";
/// 글 목록을 읽는 동안 리베레토 화면을 다시 읽는 간격(초).
pub const POSTS_POLL: u16 = 5;

pub struct Ask<'a> {
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
    /// 고친 글 다시 보내기에서 달라진 곳 대신 글 전체를 보는가(`?all=1`).
    pub all: bool,
    /// 사람이 HTML 로 열었는가. 글 목록을 API 가 먼저 물어 본다.
    pub fresh: bool,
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

fn yes(v: &Value, k: &str) -> bool {
    matches!(get(v, k), Some(Value::Bool(true)))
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

/// API 의 달라진 곳(`diff`: 줄 단위로 견준 곳마다 그대로, 빠짐, 들어감 조각)을 화면 부품으로. 모르는 조각은 버린다.
fn diff_of(d: &Value, id: &str, all: bool) -> SendDiff {
    let title = get(d, "title")
        .filter(|t| !matches!(t, Value::Null))
        .map(|t| (s(t, "before").unwrap_or("").to_owned(), s(t, "after").unwrap_or("").to_owned()));
    let pieces: Vec<Vec<(Mark, String)>> = get(d, "pieces")
        .map_or(&[][..], rows)
        .iter()
        .map(|p| {
            get(p, "parts")
                .map_or(&[][..], rows)
                .iter()
                .filter_map(|x| {
                    let m = match s(x, "k")? {
                        "cx" => Mark::Same,
                        "del" => Mark::Del,
                        "ins" => Mark::Ins,
                        _ => return None,
                    };
                    Some((m, s(x, "t")?.to_owned()))
                })
                .collect::<Vec<_>>()
        })
        .filter(|p| !p.is_empty())
        .collect();
    let here = format!("{SEND_PREFIX}{id}");
    let chip =
        |code: &'static str, label: &str, href: String, on: bool| Chip { code, label: label.to_owned(), count: None, href, here: on };
    SendDiff {
        note: words::lib_diff_note(num(d, "count"), title.is_some()),
        title,
        pieces,
        more: num(d, "more"),
        chips: vec![chip("diff", words::LIB_DIFF, here.clone(), !all), chip("all", words::LIB_DIFF_ALL, format!("{here}?all=1"), all)],
        all,
    }
}

/// 다시 보낼 글(`GET /libretto/resends`)의 한 줄: 마지막으로 받은 글과 지금 나갈 글이 다른 노트.
struct Resend {
    item: String,
    /// 마지막으로 받은 보낸 줄.
    send: Option<String>,
    title: String,
    doc: Option<String>,
    edited_at: Option<String>,
    /// 지금 나갈 글이 받은 글과 다른가(태그만 바꾼 것은 같다).
    changed: bool,
    /// 이번 고침은 안 보내기로 했는가.
    skipped: bool,
}

fn resends_of(v: &Value) -> Vec<Resend> {
    rows(v)
        .iter()
        .filter_map(|r| {
            Some(Resend {
                item: int(r, "item_id")?,
                send: int(r, "send"),
                title: s(r, "title").unwrap_or("").to_owned(),
                doc: s(r, "doc").map(str::to_owned),
                edited_at: s(r, "edited_at").map(str::to_owned),
                changed: yes(r, "changed"),
                skipped: yes(r, "skipped"),
            })
        })
        .collect()
}

/// 보내기 전 확인 화면. 받은 적 있는 노트를 고쳤으면 「고친 글 다시 보내기」다: 지난번에 보낸 글과 달라진 곳, 리베레토에서
/// 일어날 일, 「고친 글 보내기」와 「이번에는 안 보냄」.
pub async fn check(web: &Web, who: &Caller, id: &str, ask: &Ask<'_>) -> Doc {
    if !built(web) {
        return Doc::fail(404, "not_found", None);
    }
    let b = bearer(who, || web.cfg.owner_token());
    let v = match web.api.get(b.clone(), format!("/libretto/preview?id={id}")).await {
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
    // 받은 적 있고 지난번 글과 다르면 고친 글 다시 보내기(리베레토에서 버린 글이면 같은 글도 다시 간다)
    let resend = last.is_some() && !yes(&v, "same");
    let skipped = resend && yes(&v, "skipped");

    let mut notes = if resend {
        // 보내면 일어날 일은 그 글의 지금 상태에 달렸다. 목록을 못 읽었거나 그 글이 없으면 어느 쪽에도 맞는 말
        let posts = web.api.get(b, posts_path(id, ask.fresh)).await.ok();
        let state = posts.as_ref().and_then(|v| posts_of(v).first()).and_then(|p| s(p, "state")).unwrap_or("");
        vec![
            notice(Level::Info, "lib_resend_post", words::lib_resend_post(state).to_owned(), None),
            notice(Level::Info, "lib_resend_keep", words::LIB_RESEND_KEEP.to_owned(), None),
        ]
    } else {
        vec![notice(Level::Info, "libretto_after", words::LIB_AFTER.to_owned(), None)]
    };
    if skipped {
        notes.push(notice(Level::Info, "lib_skipped", words::LIB_SKIPPED.to_owned(), None));
    }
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

    let mut acts = Vec::new();
    if blocks.is_empty() {
        acts.extend(Act::new(find("libretto_send"), &[id], true).map(|a| {
            let a = a.with("v", Some(version.clone())).with("print", s(&v, "print").map(str::to_owned));
            if resend { a.with("resend", Some("1".to_owned())).named(words::LIB_RESEND_GO) } else { a }
        }));
    }
    // 이번에는 안 보냄: 막는 까닭이 있어도(예: 민감 태그를 붙임) 묻지 않게 할 수 있다. 이미 안 보내기로 한 판이면 없다
    if resend && !skipped {
        acts.extend(Act::new(find("libretto_skip"), &[id], false).map(|a| a.with("v", Some(version.clone()))));
    }
    let view = SendView {
        code: if resend { "resend" } else { "check" },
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
        diff: get(&v, "diff").filter(|d| resend && !matches!(d, Value::Null)).map(|d| diff_of(d, id, ask.all)),
        hint: (resend && !skipped).then(|| words::LIB_SKIP_HINT.to_owned()),
    };
    let head = if resend { words::LIB_RESEND } else { words::LIB_CHECK };
    let mut d = Doc::page(format!("{SEND_PREFIX}{id}"), format!("{head} | {}", words::LIBRETTO), Tab::Module(MODULE), You::of(who));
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
    let row = match web.api.get(b.clone(), format!("/libretto/send?id={sid}")).await {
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
    // 마지막으로 받은 줄이고 그 뒤 나갈 글이 달라졌으면 고친 글 다시 보내기로 가는 길
    if state == "done"
        && let Some(item) = int(&row, "item_id")
        && let Ok(v) = web.api.get(b.clone(), format!("/libretto/resends?item={item}")).await
        && resends_of(&v).iter().any(|r| r.changed && r.send.as_deref() == Some(sid))
    {
        let go = (words::LIB_DIFF_GO, format!("{SEND_PREFIX}{item}"));
        notes.push(notice(Level::Info, "lib_edited", words::LIB_EDITED.to_owned(), Some(go)));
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
        diff: None,
        hint: None,
    };
    let head = if fixable || state == "sending" { words::LIB_CHECK } else { words::LIB_SENT_ONE };
    let mut d = Doc::page(here, format!("{head} | {}", words::LIBRETTO), Tab::Module(MODULE), You::of(who));
    d.toast = toast(ask, &title);
    d.blocks.push(Block::Send(Box::new(view)));
    d
}

/// 노트 화면의 리베레토 칸. 노트(원고 글 빼고)이고, 리베레토가 설정에 있고 켜졌으며, 주인 쪽(사람 기기, 이 맥 안)이 볼 때만.
/// 연결 상태(`GET /libretto`), 그 노트의 보낸 줄(`GET /libretto/sends?item=`), 받은 뒤 고쳤는지(`GET /libretto/resends?item=`)를
/// 함께 읽고, 그다음 리베레토 목록의 그 글(`GET /libretto/posts?item=`)을 읽는다. `fresh` 면(사람이 노트를 열었을 때) 받은 적 있는
/// 노트만 API 가 먼저 리베레토에 물어 본다. 앞의 둘을 못 읽으면 칸이 없고, 뒤의 둘을 못 읽으면 보낸 줄만으로 그린다.
/// 받은 뒤 나갈 글이 달라졌으면 「달라진 곳 보기」(고친 글 다시 보내기)로 가고, 이번 고침을 안 보내기로 했으면 경고는 없다.
pub async fn side(web: &Web, who: &Caller, item: &Value, fresh: bool) -> Option<SendSide> {
    if !built(web) || who.is_bot() || s(item, "kind") != Some("note") || s(item, "type") == Some(MANUSCRIPT_TYPE) {
        return None;
    }
    let id = int(item, "id")?;
    let o = outer::find_outer(MODULE)?;
    let b = bearer(who, || web.cfg.owner_token());
    b.as_ref()?;
    let today = today(web);
    let (st, list, resends) = tokio::join!(
        outer::read_one(web, who, o, today, outer::PATH),
        web.api.get(b.clone(), format!("/libretto/sends?item={id}&limit=5")),
        web.api.get(b.clone(), format!("/libretto/resends?item={id}"))
    );
    if !st.link.in_menu() {
        return None;
    }
    let list = list.ok()?;
    let open = rows(&list).iter().find(|r| matches!(s(r, "state"), Some("sending" | "retry" | "off" | "stopped")));
    let done = rows(&list).iter().find(|r| s(r, "state") == Some("done"));
    let posts = web.api.get(b, posts_path(&id, fresh && done.is_some())).await;
    let post = posts.ok().and_then(|v| posts_of(&v).first().cloned());
    Some(match (open, done) {
        (Some(r), _) => {
            let state = s(r, "state").unwrap_or("");
            SendSide {
                code: "open",
                line: Some(words::lib_open_line(state)),
                warn: state != "sending",
                go: int(r, "id").map(|sid| (words::LIB_CHECK, format!("{SENT_PREFIX}{sid}"))),
                open: post.as_ref().and_then(post_link),
            }
        }
        (None, Some(r)) => {
            let again = resends.ok().and_then(|v| resends_of(&v).into_iter().find(|x| x.changed));
            let line = match &post {
                Some(p) => {
                    let mut extra = post_extra(web, p, today);
                    if again.is_some() {
                        extra.push(words::LIB_EDITED_SHORT.to_owned());
                    }
                    words::lib_post_line(s(p, "state").unwrap_or(""), &extra)
                }
                None => {
                    let mut line = words::lib_sent_line(&when(web, s(r, "done_at"), today).unwrap_or_default());
                    // 목록에 아직 없으면 받은 답으로: 곁에 둔 새 글이면 리베레토에서 골라야 한다
                    if s(r, "answer") == Some("held") {
                        line.push_str(&format!(" | {}", words::LIB_HELD));
                    }
                    if again.is_some() {
                        line.push_str(&format!(" | {}", words::LIB_EDITED_SHORT));
                    }
                    line
                }
            };
            let held_now = match &post {
                Some(p) => held(p),
                None => s(r, "answer") == Some("held"),
            };
            // 곁에 둔 새 글이면 받은 답의 주소가 먼저다(리베레토 어드민의 두 글 견주어 고르기로 간다)
            let open = if s(r, "answer") == Some("held") {
                away(s(r, "url")).or_else(|| post.as_ref().and_then(post_link))
            } else {
                post.as_ref().and_then(post_link).or_else(|| away(s(r, "url")))
            };
            SendSide {
                code: "sent",
                line: Some(line),
                warn: held_now || again.as_ref().is_some_and(|a| !a.skipped),
                go: again.map(|_| (words::LIB_DIFF_GO, format!("{SEND_PREFIX}{id}"))),
                open,
            }
        }
        (None, None) => SendSide {
            code: "new",
            line: post.as_ref().map(|p| words::lib_post_line(s(p, "state").unwrap_or(""), &post_extra(web, p, today))),
            warn: false,
            go: Some((words::LIB_SEND, format!("{SEND_PREFIX}{id}"))),
            open: post.as_ref().and_then(post_link),
        },
    })
}

fn list_fail(e: ApiFail) -> Block {
    let code = e.status().1;
    Block::Notice(notice(Level::Warn, code, words::reason(code).to_owned(), None))
}

/// 그 노트에서 보낸 글의 목록 주소. `fresh` 면 API 가 먼저 리베레토에 물어 본다.
fn posts_path(id: &str, fresh: bool) -> String {
    format!("/libretto/posts?item={id}{}", if fresh { "&fresh=1" } else { "" })
}

/// `GET /libretto/posts` 의 글 목록.
fn posts_of(v: &Value) -> &[Value] {
    get(v, "answer").and_then(|a| get(a, "posts")).map_or(&[], |p| rows(p))
}

fn held(p: &Value) -> bool {
    matches!(get(p, "held"), Some(Value::Bool(true)))
}

/// 리베레토 글의 제목. 빈 제목은 「제목 없음」으로, 리베레토가 줄인 끝의 말줄임표는 키보드 글자 `...` 로.
fn post_title(p: &Value) -> String {
    let t = s(p, "title").unwrap_or("").trim();
    if t.is_empty() { words::LIB_NO_TITLE.to_owned() } else { t.replace('\u{2026}', "...") }
}

/// 글을 여는 주소(새 창). 공개한 글은 공개 주소, 그 밖은 어드민 주소가 먼저다. doc 으로 주소를 만들지 않는다.
fn post_link(p: &Value) -> Option<String> {
    let (page, admin) = (away(s(p, "page")), away(s(p, "admin")));
    match s(p, "state") {
        Some("published" | "going") => page.or(admin),
        _ => admin.or(page),
    }
}

fn stamp(p: &Value, k: &str) -> Option<jiff::Timestamp> {
    s(p, k)?.parse().ok()
}

/// 받는 쪽 날짜(`2026-12-26`)를 줄의 날로.
fn day_text(day: Option<&str>, today: jiff::civil::Date) -> Option<String> {
    let d: jiff::civil::Date = day?.parse().ok()?;
    Some(words::date_short(d, today.year()))
}

/// 공개한 날(이 맥의 시간대).
fn published_day(web: &Web, p: &Value, today: jiff::civil::Date) -> Option<String> {
    let d = stamp(p, "published")?.to_zoned_datetime(web.cfg.tz.clone()).date();
    Some(words::date_short(d, today.year()))
}

/// 글 상태 뒤에 붙는 짧은 글(노트 칸과 손볼 글): 곁에 둔 새 글, 남은 칸, 공개한 날, 읽음.
fn post_extra(web: &Web, p: &Value, today: jiff::civil::Date) -> Vec<String> {
    let mut out = Vec::new();
    if held(p) {
        out.push(words::LIB_HELD.to_owned());
    }
    let blanks = strs(p, "blanks");
    if !blanks.is_empty() && matches!(s(p, "state"), Some("draft" | "editing")) {
        out.push(words::lib_blanks(&blanks));
    }
    if let Some(d) = published_day(web, p, today).filter(|_| matches!(s(p, "state"), Some("published" | "editing"))) {
        out.push(words::lib_published(&d));
    }
    if let Some(n) = int(p, "opens").and_then(|n| n.parse::<u64>().ok()) {
        out.push(words::lib_opens(n));
    }
    out
}

/// 리베레토 글 한 줄. 나온 글(`out`)은 공개 주소가 먼저, 그 밖은 [`post_link`].
fn post_row(p: &Value, out: bool) -> Row {
    let mut row = Row::new(Kind::Note, post_title(p));
    let link = if out { away(s(p, "page")).or_else(|| post_link(p)) } else { post_link(p) };
    if let Some(u) = link {
        row.href = Some(u);
        row.away = true;
    }
    row
}

/// 손볼 글 가운데 리베레토에서 할 것: 곁에 둔 새 글(고르기), 초안과 고치는 중(마무리).
fn post_fix_row(web: &Web, p: &Value, today: jiff::civil::Date) -> Row {
    let mut row = post_row(p, false);
    row.meta.push(words::lib_post_state(s(p, "state").unwrap_or("")).to_owned());
    let blanks = strs(p, "blanks");
    if held(p) {
        row.meta.push(words::LIB_HELD.to_owned());
        row.meta.push(words::LIB_PICK.to_owned());
        row.flagged = true;
    } else {
        if !blanks.is_empty() {
            row.meta.push(words::lib_blanks(&blanks));
        }
        row.meta.push(words::LIB_FINISH.to_owned());
    }
    if let Some(t) = when(web, s(p, "edited"), today) {
        row.meta.push(words::lib_edited_at(&t));
    }
    row
}

/// 나온 글 한 줄: 공개한 날(올라가는 중), 읽음, 어디서 썼는지, 고치는 중.
fn post_out_row(web: &Web, p: &Value, today: jiff::civil::Date) -> Row {
    let mut row = post_row(p, true);
    let state = s(p, "state").unwrap_or("");
    match (state, published_day(web, p, today)) {
        ("going", _) | (_, None) => row.meta.push(words::lib_post_state(state).to_owned()),
        (_, Some(d)) => row.meta.push(words::lib_published(&d)),
    }
    if let Some(n) = int(p, "opens").and_then(|n| n.parse::<u64>().ok()) {
        row.meta.push(words::lib_opens(n));
    }
    row.meta.push(if s(p, "doc").is_some() { words::LIB_FROM_NOTE } else { words::LIB_FROM_SITE }.to_owned());
    if state == "editing" {
        row.meta.push(words::lib_post_state(state).to_owned());
    }
    row
}

fn dropped_row(web: &Web, p: &Value, today: jiff::civil::Date) -> Row {
    let mut row = post_row(p, false);
    row.meta.push(match when(web, s(p, "edited"), today) {
        Some(t) => words::lib_dropped_at(&t),
        None => words::lib_post_state("dropped").to_owned(),
    });
    row.meta.push(if s(p, "doc").is_some() { words::LIB_FROM_NOTE } else { words::LIB_FROM_SITE }.to_owned());
    row
}

fn section(
    role: &'static str,
    title: &'static str,
    note: &'static str,
    label: Option<String>,
    rows: Vec<Row>,
    empty: &'static str,
) -> Block {
    let more = rows.len().saturating_sub(LIST);
    let rows: Vec<Row> = rows.into_iter().take(LIST).collect();
    Block::Section(Section {
        role,
        title,
        note: Some(note),
        style: Style::List,
        groups: vec![Group { label, rows }],
        empty,
        more,
        next: None,
        more_href: None,
    })
}

/// 글 목록을 읽은 상태 알림(읽는 중, 아직 못 받음, 못 읽음). 다 읽었으면 없다.
fn posts_note(web: &Web, v: &Value, today: jiff::civil::Date) -> Option<Block> {
    let read_at = when(web, s(v, "read_at"), today);
    let reading = matches!(get(v, "reading"), Some(Value::Bool(true)));
    if let Some(e) = s(v, "error").filter(|e| !e.is_empty() && !reading) {
        return Some(Block::Notice(notice(Level::Warn, "libretto_posts_failed", words::lib_posts_failed(e, read_at.as_deref()), None)));
    }
    match (read_at, reading) {
        (Some(_), _) => None,
        (None, true) => Some(Block::Notice(notice(Level::Info, "libretto_posts_reading", words::LIB_POSTS_READING.to_owned(), None))),
        (None, false) => Some(Block::Notice(notice(Level::Info, "libretto_posts_none", words::LIB_POSTS_NONE.to_owned(), None))),
    }
}

/// 리베레토 화면의 구역(켜졌을 때만 부른다): 글 목록 알림, 손볼 글(멈춘 보내기와 리베레토에서 할 글), 나온 글(공개한 글과
/// 읽음), 버린 글(있을 때만), 리베레토 목록에 아직 없는 보낸 글. `fresh` 면(사람이 이 화면을 열었을 때) API 가 먼저 리베레토에
/// 물어 본다. 둘째 값은 글 목록을 읽는 중인가(화면이 잠시 뒤 다시 읽는다).
pub async fn module_blocks(web: &Web, who: &Caller, fresh: bool) -> (Vec<Block>, bool) {
    let b = bearer(who, || web.cfg.owner_token());
    let today = today(web);
    let (open, all, posts, resends) = tokio::join!(
        web.api.get(b.clone(), format!("/libretto/sends?open=1&limit={LIST}")),
        web.api.get(b.clone(), format!("/libretto/sends?limit={LIST}")),
        web.api.get(b.clone(), format!("/libretto/posts{}", if fresh { "?fresh=1" } else { "" })),
        web.api.get(b.clone(), format!("/libretto/resends?limit={LIST}"))
    );
    // 받은 뒤 나갈 글이 달라진 노트(안 보내기로 한 고침은 API 가 뺀다). 못 읽으면 없는 것으로 그린다
    let again: Vec<Resend> = resends.map(|v| resends_of(&v)).unwrap_or_default().into_iter().filter(|r| r.changed).collect();
    let mut out = Vec::new();
    let back = outer::href(MODULE);
    let (list, reading) = match &posts {
        Ok(v) => {
            out.extend(posts_note(web, v, today));
            (get(v, "answer").filter(|a| !matches!(a, Value::Null)), matches!(get(v, "reading"), Some(Value::Bool(true))))
        }
        Err(e) => {
            out.push(list_fail(e.clone()));
            (None, false)
        }
    };
    let posts: &[Value] = list.map_or(&[], |a| get(a, "posts").map_or(&[], rows));
    let by_state = |want: &[&str]| -> Vec<&Value> { posts.iter().filter(|p| want.contains(&s(p, "state").unwrap_or(""))).collect() };
    let newest =
        |k: &'static str| move |a: &&Value, b: &&Value| stamp(b, k).cmp(&stamp(a, k)).then_with(|| post_title(a).cmp(&post_title(b)));

    match open {
        Ok(v) => {
            let mut fix: Vec<Row> = rows(&v)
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
            // 고친 노트: 달라진 곳을 보고 다시 보내거나 이번에는 안 보냄(고친 때가 새것부터, API 차례 그대로)
            fix.extend(again.iter().map(|r| {
                let mut row = Row::new(Kind::Note, r.title.as_str());
                row.href = Some(format!("{SEND_PREFIX}{}", r.item));
                if let Some(p) = r.doc.as_deref().and_then(|d| posts.iter().find(|p| s(p, "doc") == Some(d))) {
                    row.meta.push(words::lib_post_state(s(p, "state").unwrap_or("")).to_owned());
                    let blanks = strs(p, "blanks");
                    if held(p) {
                        row.meta.push(words::LIB_HELD.to_owned());
                    } else if !blanks.is_empty() {
                        row.meta.push(words::lib_blanks(&blanks));
                    }
                }
                row.meta.push(words::LIB_EDITED_SHORT.to_owned());
                if let Some(t) = when(web, r.edited_at.as_deref(), today) {
                    row.meta.push(t);
                }
                row.meta.push(words::LIB_DIFF_GO.to_owned());
                row.flagged = true;
                row
            }));
            // 리베레토에서 할 것: 곁에 둔 새 글이 먼저, 그다음 초안과 고치는 중(고친 때가 새것부터). 위의 고친 노트와 같은 글은 뺀다
            let mut todo: Vec<&Value> = posts
                .iter()
                .filter(|p| held(p) || matches!(s(p, "state"), Some("draft" | "editing")))
                .filter(|p| s(p, "doc").is_none_or(|d| !again.iter().any(|r| r.doc.as_deref() == Some(d))))
                .collect();
            todo.sort_by(|a, b| held(b).cmp(&held(a)).then_with(|| newest("edited")(a, b)));
            fix.extend(todo.into_iter().map(|p| post_fix_row(web, p, today)));
            out.push(section("libretto-fix", words::LIB_FIX, words::LIB_FIX_NOTE, None, fix, words::LIB_FIX_EMPTY));
        }
        Err(e) => out.push(list_fail(e)),
    }

    if let Some(a) = list {
        // 나온 글: 올라가는 중이 먼저, 그다음 공개한 때가 새것부터
        let mut shown = by_state(&["going", "published", "editing"]);
        shown.sort_by(|a, b| {
            (s(b, "state") == Some("going")).cmp(&(s(a, "state") == Some("going"))).then_with(|| newest("published")(a, b))
        });
        let label = match (day_text(s(a, "from"), today), day_text(s(a, "to"), today)) {
            (Some(f), Some(t)) => Some(words::lib_opens_days(&f, &t)),
            _ => None,
        };
        let rows: Vec<Row> = shown.into_iter().map(|p| post_out_row(web, p, today)).collect();
        out.push(section("libretto-posts", words::LIB_POSTS, words::LIB_POSTS_NOTE, label, rows, words::LIB_POSTS_EMPTY));
        let mut dropped = by_state(&["dropped"]);
        dropped.sort_by(newest("edited"));
        if !dropped.is_empty() {
            let rows = dropped.into_iter().map(|p| dropped_row(web, p, today)).collect();
            out.push(section("libretto-dropped", words::LIB_DROPPED, words::LIB_DROPPED_NOTE, None, rows, words::LIB_DROPPED_EMPTY));
        }
    }

    match all {
        Ok(v) => {
            // 목록을 받았으면 목록에 아직 없는 보낸 글만(목록에 있는 글은 위 구역에 있다)
            let known: Vec<&str> = posts.iter().filter_map(|p| s(p, "doc")).collect();
            let sent: Vec<Row> = rows(&v)
                .iter()
                .filter(|r| s(r, "state") == Some("done") && !s(r, "doc").is_some_and(|d| known.contains(&d)))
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
                    if int(r, "item_id").is_some_and(|i| again.iter().any(|a| a.item == i)) {
                        row.meta.push(words::LIB_EDITED_SHORT.to_owned());
                    }
                    Some(row)
                })
                .collect();
            if list.is_none() {
                out.push(section("libretto-sent", words::LIB_SENT, words::LIB_SENT_NOTE, None, sent, words::LIB_SENT_EMPTY));
            } else if !sent.is_empty() {
                out.push(section("libretto-sent", words::LIB_SENT, words::LIB_SENT_WAIT_NOTE, None, sent, words::LIB_SENT_EMPTY));
            }
        }
        Err(e) => out.push(list_fail(e)),
    }
    (out, reading)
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
