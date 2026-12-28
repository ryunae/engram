//! 루틴(`/about/_routines`, 별자리 안). 옛 화면의 루틴 화면(`/routines`)과 첫 화면 루틴 칸을 옮겼다(2026-12-29).
//!
//! 화면: 오늘 할 루틴(줄 앞 둥근 칸을 누르면 했음과 풀기가 바뀐다), 모든 루틴(줄을 누르면 아래에 이름과 요일 고치기, 쉬기와
//! 다시 하기가 펼쳐진다), 새 루틴(이름과 요일). 옛 화면 주소 `/routines` 는 이 화면으로 넘긴다.
//!
//! 읽기: `GET /routines`(오늘 하루의 칸, `cells[0]` 이 오늘). 쓰기(사람만, 동작 표의 `routine_*`)는 옛 화면과 같은 API 를 부른다.
//! - 했음 표시(`POST /routines/check`): 칸 `key`, `day`, `done`(1 이면 했음, 0 이면 풀기). `POST /daily`(틀 루틴, 그날 노트의 칸).
//! - 새 루틴(`POST /routines/add`): `v`(읽은 판), `name`, `days`(1~7 여럿). `POST /routine` op add.
//! - 고치기(`POST /routines/set`): `v`, `key`, `name`, `days`. 바뀐 것만 op set 으로 보낸다(쉬는 루틴은 요일 칸이 없다).
//! - 쉬기, 다시 하기(`POST /routines/pause`, `/routines/resume`): `v`, `key`.
//!   판이 그사이 바뀌었으면 API 가 version_conflict 로 거절한다.
//!
//! 지우기(op remove)는 넣지 않았다. 지운 루틴은 다시 살릴 수 없다(API 가 끝난 루틴의 resume 을 unknown_routine 으로 거절한다).
//! API, DB 함수, 마이그레이션은 바꾸지 않았다.

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::json::Value;

use crate::Web;
use crate::actions::{Action, find};
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Doc, StarHead, StarsPage, Tab, Toast, You, act_value, inline};
use crate::format::Format;
use crate::guard::Caller;
use crate::views::stars;
use crate::words;

pub const PATH: &str = "/about/_routines";
/// 옛 화면 주소. 들어오면 이 화면으로 넘긴다.
pub const OLD_PATH: &str = "/routines";
/// 이 화면의 쓰기(동작 표 이름).
pub const WRITES: [&str; 5] = ["routine_check", "routine_add", "routine_set", "routine_pause", "routine_resume"];
/// 루틴 이름 길이 한도(옛 화면 칸과 같다).
pub const NAME_MAX: usize = 40;

pub type Fail = (u16, &'static str);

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

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

fn version_of(data: &Value) -> String {
    match get(data, "version") {
        Some(Value::Int(n)) => n.clone(),
        _ => String::new(),
    }
}

/// 요일 수(1 월요일 ~ 7 일요일) 목록. 모르는 값은 뺀다.
fn days_of(r: &Value) -> Vec<u8> {
    let mut out: Vec<u8> = list(r, "days")
        .iter()
        .filter_map(|d| match d {
            Value::Int(n) => n.parse::<u8>().ok().filter(|n| (1..=7).contains(n)),
            _ => None,
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// `매일` 이나 `월수금`(옛 화면과 같다).
pub fn days_text(days: &[u8]) -> String {
    if days.len() == 7 {
        return words::RT_EVERY.to_owned();
    }
    days.iter().map(|d| words::RT_DAYS[usize::from(*d - 1)]).collect()
}

/// `2026-12-01` 을 `12월 1일부터`(올해가 아니면 해도).
fn since_text(since: &str, today: &str) -> String {
    let year = today.get(..4).and_then(|y| y.parse::<i16>().ok()).unwrap_or(0);
    match since.get(..10).and_then(|d| d.parse::<jiff::civil::Date>().ok()) {
        Some(d) => format!("{}부터", words::date_short(d, year)),
        None => String::new(),
    }
}

// --- 읽기 ---

/// 오늘 칸 하나(줄 앞 둥근 칸). `cell` 은 API 값 그대로: due(할 날), done(했음), free(쉬는 날이지만 해도 된다).
#[derive(Clone, Debug)]
pub struct Check {
    pub key: String,
    pub label: String,
    pub cell: String,
    pub act: Option<Act>,
}

impl Check {
    pub fn done(&self) -> bool {
        self.cell == "done"
    }
}

/// 루틴 한 줄(누르면 아래에 고치기가 펼쳐진다).
#[derive(Clone, Debug)]
pub struct Routine {
    pub key: String,
    pub label: String,
    pub days: Vec<u8>,
    pub paused: bool,
    pub since: String,
    pub set: Option<Act>,
    /// 쉬기(하는 루틴) 또는 다시 하기(쉬는 루틴).
    pub turn: Option<Act>,
}

impl Routine {
    pub fn meta(&self) -> Vec<String> {
        let first = if self.paused { words::RT_PAUSED.to_owned() } else { days_text(&self.days) };
        [first, self.since.clone()].into_iter().filter(|m| !m.is_empty()).collect()
    }
}

#[derive(Clone, Debug)]
pub struct RoutinesView {
    pub today: String,
    pub checks: Vec<Check>,
    pub rows: Vec<Routine>,
    pub add: Option<Act>,
}

impl RoutinesView {
    pub fn acts(&self) -> Vec<&Act> {
        let mut out: Vec<&Act> = self.checks.iter().filter_map(|c| c.act.as_ref()).collect();
        for r in &self.rows {
            out.extend(r.set.iter().chain(r.turn.iter()));
        }
        out.extend(self.add.iter());
        out
    }
}

/// `GET /routines` 의 답으로 화면 내용을 만든다. 끝난 루틴은 빼고, 오늘 칸이 none(쉬는 중, 아직 시작 전)인 루틴은 오늘 줄에 없다.
pub fn view_of(data: &Value, can: bool) -> RoutinesView {
    let today = s(data, "today").to_owned();
    let v = version_of(data);
    let mk = |name: &'static str| can.then(|| Act::new(find(name), &[], false)).flatten();
    let with_v = |a: Act| a.with("v", (!v.is_empty()).then(|| v.clone()));
    let live: Vec<&Value> = list(data, "routines").iter().filter(|r| s(r, "state") != "ended" && !s(r, "key").is_empty()).collect();
    let checks = live
        .iter()
        .filter_map(|r| {
            let cell = list(r, "cells").first().and_then(|c| if let Value::Str(c) = c { Some(c.as_str()) } else { None })?;
            matches!(cell, "due" | "done" | "free").then(|| {
                let done = cell == "done";
                let act = mk("routine_check").map(|a| {
                    a.named(if done { words::RT_UNCHECK } else { words::RT_CHECK })
                        .with("key", Some(s(r, "key").to_owned()))
                        .with("day", Some(today.clone()))
                        .with("done", Some(if done { "0" } else { "1" }.to_owned()))
                });
                Check { key: s(r, "key").to_owned(), label: s(r, "label").to_owned(), cell: cell.to_owned(), act }
            })
        })
        .collect();
    let rows = live
        .iter()
        .map(|r| {
            let key = s(r, "key").to_owned();
            let paused = s(r, "state") == "paused";
            // 저장은 다른 고치기 칸처럼 주 단추, 쉬기와 다시 하기는 보통 단추다.
            let set = can.then(|| Act::new(find("routine_set"), &[], true)).flatten().map(|a| with_v(a.with("key", Some(key.clone()))));
            let turn = mk(if paused { "routine_resume" } else { "routine_pause" }).map(|a| with_v(a.with("key", Some(key.clone()))));
            Routine { label: s(r, "label").to_owned(), days: days_of(r), paused, since: since_text(s(r, "since"), &today), set, turn, key }
        })
        .collect();
    let add = can.then(|| Act::new(find("routine_add"), &[], true)).flatten().map(with_v);
    RoutinesView { today, checks, rows, add }
}

/// 주소로 받는 알림 코드(해낸 것).
pub const DID_CODES: [&str; 6] =
    ["routine_checked", "routine_unchecked", "routine_added", "routine_saved", "routine_paused", "routine_resumed"];
/// 주소로 받는 알림 코드(거절).
pub const SAY_CODES: &[&str] = &[
    "routine_exists",
    "routine_gone",
    "routine_no_days",
    "routine_bad_name",
    "routine_same",
    "routine_bad",
    "version_conflict",
    "not_found",
    "form_busy",
    // API 가 받고 거절한 것(그 밖의 까닭)도 알린다. 빠지면 아무 말 없이 화면만 다시 열려 된 줄 안다
    "api_refused",
    "api_down",
    "api_timeout",
    "api_broken",
];

fn toast(did: Option<&str>, say: Option<&str>) -> Option<Toast> {
    if let Some(code) = say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::rt_say(code).to_owned(), warn: true, undo: None });
    }
    let code = did.and_then(|c| DID_CODES.iter().find(|x| **x == c))?;
    Some(Toast { code, text: words::rt_did(code).to_owned(), warn: false, undo: None })
}

/// 루틴 화면(`/about/_routines`).
pub async fn page(web: &Web, who: &Caller, did: Option<&str>, say: Option<&str>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let data = match web.api.get(b, OLD_PATH.to_owned()).await {
        Ok(v) => v,
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let can = you.can_write() && you.can(find("routine_add"));
    let view = view_of(&data, can);
    let mut d = Doc::page(PATH, format!("{} | {}", words::RT_TITLE, words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(StarHead {
        id: None,
        name: words::RT_TITLE.to_owned(),
        crumbs: vec![(words::STARS_TITLE.to_owned(), stars::PATH.to_owned())],
        counts: Vec::new(),
        note: None,
        split: None,
        split_open: None,
        fix_open: None,
        rename_open: None,
        merge_open: None,
        merged: None,
        chips: Vec::new(),
    })));
    d.blocks.push(Block::Routines(Box::new(view)));
    d.toast = toast(did, say);
    d.stars = Some(StarsPage { side: Some(format!("{}?part={}", stars::PATH, stars::PART)) });
    d
}

// --- .json, .md ---

fn opt_act(a: Option<&Act>) -> Value {
    a.map_or(Value::Null, act_value)
}

pub fn to_json(v: &RoutinesView) -> Value {
    let checks = v
        .checks
        .iter()
        .map(|c| {
            Value::dict([
                ("key", Value::str(&c.key)),
                ("label", Value::str(&c.label)),
                ("cell", Value::str(&c.cell)),
                ("act", opt_act(c.act.as_ref())),
            ])
        })
        .collect();
    let rows = v
        .rows
        .iter()
        .map(|r| {
            Value::dict([
                ("key", Value::str(&r.key)),
                ("label", Value::str(&r.label)),
                ("days", Value::List(r.days.iter().map(|d| Value::int(i128::from(*d))).collect())),
                ("state", Value::str(if r.paused { "paused" } else { "active" })),
                ("meta", Value::List(r.meta().iter().map(Value::str).collect())),
                ("set", opt_act(r.set.as_ref())),
                ("turn", opt_act(r.turn.as_ref())),
            ])
        })
        .collect();
    Value::dict([
        ("role", Value::str(crate::role::ROUTINES)),
        ("today", Value::str(&v.today)),
        ("name_max", Value::int(NAME_MAX as i128)),
        ("checks", Value::List(checks)),
        ("routines", Value::List(rows)),
        ("add", opt_act(v.add.as_ref())),
    ])
}

pub fn to_md(v: &RoutinesView) -> String {
    let mut out = format!("## {}\n\n", words::RT_TODAY);
    if v.checks.is_empty() {
        out.push_str(&format!("{}\n", words::RT_TODAY_EMPTY));
    }
    for c in &v.checks {
        let tail = if c.cell == "free" { format!(" ({})", words::RT_FREE) } else { String::new() };
        out.push_str(&format!("- [{}] {}{tail}\n", if c.done() { "x" } else { " " }, inline(&c.label)));
    }
    out.push_str(&format!("\n## {}\n\n", words::RT_ALL));
    if v.rows.is_empty() {
        out.push_str(&format!("{}\n", words::RT_EMPTY));
    }
    for r in &v.rows {
        out.push_str(&format!("- {} ({}, {})\n", inline(&r.label), r.meta().join(", "), r.key));
    }
    if v.add.is_some() {
        out.push_str(&format!("\n{}: POST {}/add (v, name, days)\n", words::RT_NEW, OLD_PATH));
    }
    out
}

// --- 쓰기 ---

fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
}

fn fail_of(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(_, w) if w == "version_conflict" => (409, "version_conflict"),
        ApiFail::Refused(_, w) if w == "routine_exists" => (409, "routine_exists"),
        ApiFail::Refused(_, w) if w == "unknown_routine" || w == "invalid_props" => (404, "routine_gone"),
        ApiFail::Refused(400 | 422, _) => (422, "routine_bad"),
        _ => e.status(),
    }
}

fn owner(web: &Web) -> Value {
    web.cfg.owner.as_deref().map_or(Value::Null, Value::str)
}

/// 고른 요일(`days` 칸 여럿, 1~7). 없거나 모르는 값이면 거절.
pub fn days_in(form: &[(String, String)]) -> Result<Vec<u8>, Fail> {
    let mut out = Vec::new();
    for (k, v) in form {
        if k == "days" {
            let d = v.parse::<u8>().ok().filter(|d| (1..=7).contains(d)).ok_or((422, "routine_bad"))?;
            out.push(d);
        }
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() { Err((422, "routine_no_days")) } else { Ok(out) }
}

/// 이름 칸. 앞뒤 빈칸을 떼고, 비었거나 40자를 넘으면 거절.
pub fn name_in(form: &[(String, String)]) -> Result<String, Fail> {
    let n = field(form, "name").unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() || n.chars().count() > NAME_MAX { Err((422, "routine_bad_name")) } else { Ok(n) }
}

fn days_value(days: &[u8]) -> Value {
    Value::List(days.iter().map(|d| Value::int(i128::from(*d))).collect())
}

/// 읽은 판(`v`). 없으면(아직 루틴 틀이 없을 때) 보내지 않는다.
fn version_in(form: &[(String, String)]) -> Result<Option<Value>, Fail> {
    match field(form, "v").filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) if v.len() <= 9 && v.bytes().all(|c| c.is_ascii_digit()) => Ok(Some(Value::Int(v.to_owned()))),
        Some(_) => Err((409, "version_conflict")),
    }
}

/// 쓰기 하나. 사람만 오고(동작 표가 봇을 막는다) 주인 토큰과 이름표로 API 를 부른다. 답은 알림 코드다.
pub async fn act(web: &Web, who: &Caller, name: &str, form: &[(String, String)]) -> Result<&'static str, Fail> {
    let b = bearer(who, || web.cfg.owner_token());
    let now = web.api.get(b.clone(), OLD_PATH.to_owned()).await.map_err(fail_of)?;
    let key = field(form, "key").unwrap_or("");
    let found = list(&now, "routines").iter().find(|r| !key.is_empty() && s(r, "key") == key && s(r, "state") != "ended");
    if name == "routine_check" {
        let r = found.ok_or((404, "routine_gone"))?;
        let day = field(form, "day").unwrap_or("");
        // 오늘이나 지난 날만(옛 화면도 앞날은 누르지 못했다)
        let ok = day.len() == 10 && day.parse::<jiff::civil::Date>().is_ok() && day <= s(&now, "today");
        if !ok {
            return Err((422, "routine_bad"));
        }
        let done = field(form, "done") == Some("1");
        let set = Value::dict([(key, Value::str(if done { engram_core::CHECKED } else { "" }))]);
        let text = format!("{} {}", s(r, "label"), if done { engram_core::CHECKED } else { words::RT_UNCHECK_LOG });
        let body = Value::dict([
            ("actor", owner(web)),
            ("type", Value::str(engram_core::ROUTINE)),
            ("day", Value::str(day)),
            ("set", set),
            ("source_key", Value::str(format!("web:{}", engram_cli::ids::uuid4().replace('-', "")))),
            ("text", Value::Str(text)),
        ]);
        web.api.send(b, "POST", "/daily", &body).await.map_err(fail_of)?;
        return Ok(if done { "routine_checked" } else { "routine_unchecked" });
    }
    let ev = version_in(form)?;
    let mut body = vec![("actor", owner(web))];
    let code = match name {
        "routine_add" => {
            body.push(("op", Value::str("add")));
            body.push(("name", Value::str(name_in(form)?)));
            body.push(("days", days_value(&days_in(form)?)));
            "routine_added"
        }
        "routine_set" => {
            let r = found.ok_or((404, "routine_gone"))?;
            let new = name_in(form)?;
            body.push(("op", Value::str("set")));
            body.push(("key", Value::str(key)));
            let mut changed = false;
            if new != s(r, "label") {
                body.push(("new_name", Value::str(new)));
                changed = true;
            }
            // 쉬는 루틴은 요일 칸이 없다(요일을 보내면 다시 하는 루틴이 된다)
            if s(r, "state") != "paused" {
                let days = days_in(form)?;
                if days != days_of(r) {
                    body.push(("days", days_value(&days)));
                    changed = true;
                }
            }
            if !changed {
                return Err((409, "routine_same"));
            }
            "routine_saved"
        }
        "routine_pause" | "routine_resume" => {
            found.ok_or((404, "routine_gone"))?;
            let pause = name == "routine_pause";
            body.push(("op", Value::str(if pause { "pause" } else { "resume" })));
            body.push(("key", Value::str(key)));
            if pause { "routine_paused" } else { "routine_resumed" }
        }
        _ => return Err((404, "not_found")),
    };
    if let Some(v) = ev {
        body.push(("expected_version", v));
    }
    let body = Value::Dict(body.into_iter().map(|(k, v)| (k.to_owned(), v)).collect());
    web.api.send(b, "POST", "/routine", &body).await.map_err(fail_of)?;
    Ok(code)
}

// --- 답 ---

fn reply(status: u16, fmt: Format, text: String) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(CONTENT_TYPE, fmt.content_type())
        .header(VARY, "Accept")
        .body(Body::from(text))
        .unwrap()
}

fn see(location: String) -> Response {
    Response::builder().status(StatusCode::SEE_OTHER).header(LOCATION, location).body(Body::empty()).unwrap()
}

/// 동작 표의 `routine_*` 쓰기(`write::run` 이 칸을 읽어 넘긴다). 화면 양식은 이 화면으로 303(거절이면 `?say=`),
/// `.json`·`.md` 는 결과를 바로 준다.
pub async fn run(web: &Web, who: &Caller, action: &'static Action, form: &[(String, String)], fmt: Format) -> Response {
    // 더하기와 고치기는 루틴 판(v)을 든다. 두 번 누르면 둘째가 「판이 바뀜」이나 「같은 이름」으로 거절되니 같은 양식이면 첫째의
    // 답을 준다. 「했음」은 판이 없고, 했음과 풀기를 잇달아 누르는 일이 있어 그대로 한다
    let work = || act(web, who, action.name, form);
    let got = match action.name {
        "routine_check" => work().await,
        _ => web.once.same(who, action.name, PATH, form, (409, "form_busy"), work).await,
    };
    // API 에 닿지 못하면 친 이름과 고른 요일을 「다시 저장」 양식으로 남긴다
    if let (Format::Html, Err((status, code)), "routine_add" | "routine_set") = (fmt, &got, action.name)
        && let Some(mut d) = crate::doc::Doc::kept(*status, code, action.path.to_owned(), form, &[("name", words::RT_NAME, false)])
    {
        crate::views::fill_menu(web, who, &mut d).await;
        return crate::views::render(web, &d, Format::Html);
    }
    match (fmt, got) {
        (Format::Html, Ok(code)) => see(format!("{PATH}?did={code}")),
        (Format::Html, Err((_, code))) => see(format!("{PATH}?say={code}")),
        (Format::Json, Ok(code)) => {
            let out = Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str(code)),
                ("text", Value::str(words::rt_did(code))),
                ("href", Value::str(PATH)),
            ]);
            reply(200, fmt, format!("{}\n", engram_core::json::dumps_indent(&out)))
        }
        (fmt, Ok(code)) => reply(200, fmt, format!("# {}\n\n- href: {PATH}\n", words::rt_did(code))),
        (Format::Json, Err((status, code))) => {
            let out = Value::dict([("error", Value::str(code)), ("text", Value::str(words::rt_say(code)))]);
            reply(status, fmt, format!("{}\n", engram_core::json::dumps_indent(&out)))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::rt_say(code))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn days_and_names_are_checked() {
        assert_eq!(days_text(&[1, 2, 3, 4, 5, 6, 7]), "매일");
        assert_eq!(days_text(&[1, 3, 5]), "월수금");
        assert_eq!(days_in(&form(&[("days", "5"), ("days", "1"), ("days", "5")])), Ok(vec![1, 5]));
        assert_eq!(days_in(&form(&[("name", "x")])), Err((422, "routine_no_days")));
        assert_eq!(days_in(&form(&[("days", "8")])), Err((422, "routine_bad")));
        assert_eq!(name_in(&form(&[("name", "  물   마시기 ")])), Ok("물 마시기".to_owned()));
        assert_eq!(name_in(&form(&[("name", " ")])), Err((422, "routine_bad_name")));
        assert_eq!(name_in(&form(&[("name", &"가".repeat(41))])), Err((422, "routine_bad_name")));
        assert_eq!(since_text("2026-12-01", "2026-12-29"), "12월 1일부터");
        assert_eq!(since_text("2025-03-02", "2026-12-29"), "2025년 3월 2일부터");
    }

    #[test]
    fn today_rows_skip_paused_and_ended() {
        let data = engram_core::json::loads(
            r#"{"today": "2026-12-29", "from": "2026-12-29", "to": "2026-12-29", "version": 4, "routines": [
                {"key": "r1", "label": "물", "days": [1,2,3,4,5,6,7], "state": "active", "since": "2026-12-01", "cells": ["done"]},
                {"key": "r2", "label": "산책", "days": [6, 7], "state": "active", "since": "2026-12-01", "cells": ["free"]},
                {"key": "r3", "label": "피아노", "days": [], "state": "paused", "since": "2026-12-20", "cells": ["none"]},
                {"key": "r4", "label": "옛것", "days": [], "state": "ended", "since": "2026-12-10", "cells": ["none"]}]}"#,
        )
        .unwrap();
        let v = view_of(&data, true);
        let today: Vec<(&str, &str)> = v.checks.iter().map(|c| (c.key.as_str(), c.cell.as_str())).collect();
        assert_eq!(today, [("r1", "done"), ("r2", "free")]);
        assert_eq!(
            v.checks[0].act.as_ref().unwrap().fields,
            [("key", "r1".to_owned()), ("day", "2026-12-29".to_owned()), ("done", "0".to_owned())]
        );
        let rows: Vec<Vec<String>> = v.rows.iter().map(Routine::meta).collect();
        assert_eq!(rows, [vec!["매일", "12월 1일부터"], vec!["토일", "12월 1일부터"], vec!["쉬는 중", "12월 20일부터"]]);
        assert_eq!(v.rows[2].turn.as_ref().unwrap().action.name, "routine_resume");
        assert_eq!(v.rows[0].set.as_ref().unwrap().fields, [("key", "r1".to_owned()), ("v", "4".to_owned())]);
        // 쓸 수 없는 사람에게는 단추가 없다
        assert!(view_of(&data, false).acts().is_empty());
    }
}
