//! 쓰기 처리기. 동작 표(`actions`)의 검사를 지난 요청만 온다. 모두 엔그램 API 하나나 둘을 부른다.
//!
//! - 적기(`POST /items`): 입력 칸 한 줄을 풀어(`capture`) 할 일과 일정은 `POST /capture`, 기억은 `POST /remember`,
//!   식단은 `POST /daily`(그날 식단 노트의 끼니 칸, 있던 것 뒤에 잇는다)로 넣는다. 열쇠(`key`)가 같으면 한 번만 들어간다.
//!   `?낱말` 은 쓰지 않고 찾기 화면으로 보낸다. `@이름표` 맡기기는 사람만 하는 따로 된 동작이라 여기서 막는다(다음 판).
//! - 끝내기·그만두기(`POST /tasks/{id}/done|drop`): `GET /item` 으로 할 일인지, 열려 있는지, 읽은 판(`v`)과 같은지 보고 `PUT /item`.
//! - 되돌리기(`POST /changes/{항목}-{판}/revert`): 그 판이 마지막이고 상태만 바꾼 변경이면 앞 상태로 `PUT /item`.
//!   봇은 그 변경을 한 이름표를 `actor` 로 함께 보낸다. 토큰의 이름표와 다르면 API 가 actor_mismatch 로 막는다(봇은 자기 것만).
//!
//! 답: 화면 양식(HTML)은 303 으로 「지금」에 돌아가 알림을 띄운다. `.json`·`.md`(Accept)로 물으면 결과를 바로 준다.

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::json::{self, Value, dumps_indent};
use engram_core::py::quote_plus;

use crate::Web;
use crate::actions::{Action, find, params};
use crate::api::{ApiFail, bearer};
use crate::capture::{self, Line};
use crate::format::Format;
use crate::guard::Caller;
use crate::views::now;
use crate::words;

/// 양식 본문 한도. 입력 칸 한 줄과 숨은 칸 몇 개뿐이다.
const BODY_MAX: usize = 16 * 1024;
const OPEN: [&str; 2] = ["todo", "blocked"];
/// 식단 틀 이름(하루 기록 틀, `POST /daily`).
const MEAL_TYPE: &str = "식단";

/// 거절: (상태 코드, 까닭 코드).
type Fail = (u16, &'static str);

/// 받은 칸. 양식(`application/x-www-form-urlencoded`)과 JSON 둘 다 받는다(봇은 JSON 이 쉽다).
struct Form(Vec<(String, String)>);

impl Form {
    fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
}

async fn read_form(req: Request) -> Result<Form, Fail> {
    let json = req.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("application/json"));
    let raw = to_bytes(req.into_body(), BODY_MAX).await.map_err(|_| (413, "bad_form"))?;
    if raw.is_empty() {
        return Ok(Form(Vec::new()));
    }
    if json {
        let Ok(Value::Dict(m)) = json::loads_bytes(&raw) else { return Err((400, "bad_form")) };
        let mut out = Vec::new();
        for (k, v) in m {
            let v = match v {
                Value::Str(s) => s,
                Value::Int(n) => n,
                Value::Null => continue,
                _ => return Err((400, "bad_form")),
            };
            out.push((k, v));
        }
        return Ok(Form(out));
    }
    let text = std::str::from_utf8(&raw).map_err(|_| (400, "bad_form"))?;
    Ok(Form(engram_core::url::parse_qs(text).into_iter().filter_map(|(k, v)| v.into_iter().next().map(|v| (k, v))).collect()))
}

/// 해낸 것.
struct Done {
    /// `added`, `added_event`, `remembered`, `ate`, `done`, `done_next`, `dropped`, `reverted`, `find`.
    did: &'static str,
    item: String,
    title: String,
    status: String,
    version: String,
    /// 되돌릴 수 있으면 그 변경(`<항목>-<판>`).
    undo: Option<String>,
    /// 반복 할 일을 끝내 생긴 다음 회차.
    next: Option<String>,
    /// 해낸 것 대신 갈 곳(찾기).
    goto: Option<String>,
}

impl Done {
    fn goto(to: String) -> Done {
        Done {
            did: "find",
            item: String::new(),
            title: String::new(),
            status: String::new(),
            version: String::new(),
            undo: None,
            next: None,
            goto: Some(to),
        }
    }
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(s)) => Some(s),
        _ => None,
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit())
}

fn num(s: &str) -> Value {
    Value::int(s.parse::<i128>().unwrap_or(0))
}

/// API 거절을 화면의 까닭으로. 쓰기에서 뜻이 있는 것만 따로 가른다.
fn api_fail(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(409, w) if w == "version_conflict" => (409, "version_conflict"),
        ApiFail::Refused(409, w) if w == "source_key_reused" => (409, "key_reused"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        _ => e.status(),
    }
}

/// 사람 쪽은 주인 이름표로 쓴다(주인 토큰이 있으면 API 가 같은 이름표로 찍는다). 봇은 토큰의 이름표다.
fn said(web: &Web, who: &Caller) -> (&'static str, Option<Value>) {
    match who {
        Caller::Bot { .. } => ("bot", None),
        _ => ("user", web.cfg.owner.as_deref().map(Value::str)),
    }
}

async fn write_line(web: &Web, who: &Caller, form: &Form) -> Result<Done, Fail> {
    let raw = form.get("text").unwrap_or("");
    let p = match capture::parse(raw) {
        Line::Empty => return Err((422, "empty_text")),
        // 찾기는 쓰기가 아니다. 찾기 화면으로 보낸다
        Line::Find(q) if q.is_empty() => return Err((422, "empty_text")),
        Line::Find(q) => return Ok(Done::goto(format!("{}?q={}", crate::views::find::PATH, quote_plus(&q)))),
        Line::Write(p) => p,
    };
    // 맡기기는 사람만 하는 따로 된 동작(delegate)이다. 적기 길로 돌아가지 않게 여기서 막는다
    if p.to.is_some() {
        return Err((501, "delegate_not_built"));
    }
    if let Some(why) = p.problem() {
        return Err((422, why));
    }
    // 열쇠는 화면이 페이지마다 새로 준다. 없으면(봇) 여기서 만든다. 같은 열쇠로 같은 글을 다시 보내면 API 가 한 번만 넣는다
    let key = match form.get("key") {
        Some(k) if (8..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric()) => k.to_owned(),
        Some(_) => return Err((400, "bad_form")),
        None => engram_cli::ids::uuid4().replace('-', ""),
    };
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    match p.kind {
        capture::Kind::Task | capture::Kind::Event => add_item(web, who, &p, raw.trim(), &key, today).await,
        capture::Kind::Memory => remember(web, who, &p, &key).await,
        capture::Kind::Meal => meal(web, who, &p, raw.trim(), &key, today).await,
    }
}

fn dict(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// 할 일과 일정은 `POST /capture` 하나로 넣는다. 일정은 날짜가 꼭 있고 시각은 시작 칸이다.
async fn add_item(web: &Web, who: &Caller, p: &capture::Parsed, raw: &str, key: &str, today: jiff::civil::Date) -> Result<Done, Fail> {
    let event = p.kind == capture::Kind::Event;
    let mut item = vec![("kind", Value::str(if event { "event" } else { "task" })), ("title", Value::str(&p.title))];
    if let Some(d) = p.date(today) {
        item.push(("day", Value::str(d.to_string())));
    }
    if event && let Some((h, m)) = p.at {
        item.push(("starts_at", Value::str(format!("{h:02}:{m:02}"))));
    }
    if !p.tags.is_empty() {
        item.push(("tags", Value::List(p.tags.iter().map(Value::str).collect())));
    }
    let (said_by, actor) = said(web, who);
    let mut body = vec![
        ("source_key", Value::str(format!("web:{key}"))),
        ("said_by", Value::str(said_by)),
        ("text", Value::str(raw)),
        ("items", Value::List(vec![dict(item)])),
    ];
    if let Some(a) = actor {
        body.push(("actor", a));
    }
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/capture", &dict(body)).await.map_err(api_fail)?;
    let made = match get(&out, "items") {
        Some(Value::List(l)) => l.first().cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };
    let id = int(&made, "id").ok_or((502, "api_broken"))?;
    Ok(Done {
        did: if event { "added_event" } else { "added" },
        item: id,
        title: text(&made, "title").unwrap_or(&p.title).to_owned(),
        status: text(&made, "status").unwrap_or(if event { "active" } else { "todo" }).to_owned(),
        version: int(&made, "version").unwrap_or_else(|| "1".to_owned()),
        undo: None,
        next: None,
        goto: None,
    })
}

/// 기억은 `POST /remember`(틀 기억, 태그 지식, 다시 볼 날을 API 가 채운다). 사람은 주인 토큰이라 확인된 기억으로 바로 들어간다.
async fn remember(web: &Web, who: &Caller, p: &capture::Parsed, key: &str) -> Result<Done, Fail> {
    let (said_by, actor) = said(web, who);
    let mut body = vec![
        ("source_key", Value::str(format!("web:{key}"))),
        ("kind", Value::str(p.sub.unwrap_or(capture::MEMORY_DEFAULT))),
        ("title", Value::str(&p.title)),
        ("source", Value::str(if said_by == "user" { "사용자가 말함" } else { "봇이 짐작함" })),
    ];
    if let Some(a) = actor {
        body.push(("actor", a));
    }
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/remember", &dict(body)).await.map_err(|e| match &e {
        ApiFail::Refused(_, w) if w == "too_many_proposals" => (409, "too_many_proposals"),
        _ => api_fail(e),
    })?;
    let made = match get(&out, "items") {
        Some(Value::List(l)) => l.first().cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };
    let id = int(&made, "id").ok_or((502, "api_broken"))?;
    Ok(Done {
        did: "remembered",
        item: id,
        title: text(&made, "title").unwrap_or(&p.title).to_owned(),
        status: text(&made, "status").unwrap_or("active").to_owned(),
        version: int(&made, "version").unwrap_or_else(|| "1".to_owned()),
        undo: None,
        next: None,
        goto: None,
    })
}

/// 식단은 날마다 노트 하나(`POST /daily`, 틀 식단)의 끼니 칸이다. 그 끼니에 이미 적힌 것이 있으면 뒤에 이어 적는다(덮어쓰지 않는다).
async fn meal(web: &Web, who: &Caller, p: &capture::Parsed, raw: &str, key: &str, today: jiff::civil::Date) -> Result<Done, Fail> {
    let slot = p.sub.ok_or((422, "meal_needs_slot"))?;
    let day = p.date(today).unwrap_or(today).to_string();
    let b = bearer(who, || web.cfg.owner_token());
    let had = web.api.get(b.clone(), format!("/daily?type={}&day={day}", quote_plus(MEAL_TYPE))).await.map_err(api_fail)?;
    let old = match &had {
        Value::List(l) => l.first().and_then(|n| get(n, "props")).and_then(|ps| text(ps, slot)).unwrap_or("").trim().to_owned(),
        _ => String::new(),
    };
    let value = if old.is_empty() {
        p.title.clone()
    } else if old.split(", ").any(|x| x == p.title) {
        old.clone()
    } else {
        format!("{old}, {}", p.title)
    };
    if value == old {
        return Err((409, "meal_same"));
    }
    if value.chars().count() > capture::MEAL_MAX {
        return Err((422, "too_long"));
    }
    let (_, actor) = said(web, who);
    let mut body = vec![
        ("type", Value::str(MEAL_TYPE)),
        ("day", Value::str(&day)),
        ("set", dict(vec![(slot, Value::str(&value))])),
        ("source_key", Value::str(format!("web:{key}"))),
        ("text", Value::str(raw)),
    ];
    if let Some(a) = actor {
        body.push(("actor", a));
    }
    let out = web.api.send(b, "POST", "/daily", &dict(body)).await.map_err(|e| match &e {
        ApiFail::Refused(_, w) if w == "invalid_props" || w == "invalid_type" => (422, "meal_slot_unknown"),
        _ => api_fail(e),
    })?;
    let made = get(&out, "item").cloned().unwrap_or(Value::Null);
    let id = int(&made, "id").ok_or((502, "api_broken"))?;
    Ok(Done {
        did: "ate",
        item: id,
        title: format!("{slot} {value}"),
        status: text(&made, "status").unwrap_or("active").to_owned(),
        version: int(&made, "version").unwrap_or_else(|| "1".to_owned()),
        undo: None,
        next: None,
        goto: None,
    })
}

/// 할 일 하나를 읽는다. 할 일이 아니면 거절.
async fn task(web: &Web, b: Option<String>, id: &str) -> Result<Value, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let item = web.api.get(b, format!("/item?id={id}")).await.map_err(api_fail)?;
    if text(&item, "kind") != Some("task") {
        return Err((422, "not_task"));
    }
    Ok(item)
}

async fn put_status(web: &Web, who: &Caller, id: &str, version: &str, to: &str, actor: Option<Value>) -> Result<Value, Fail> {
    let (said_by, owner) = said(web, who);
    let mut body = vec![
        ("id", num(id)),
        ("expected_version", num(version)),
        ("changes", Value::dict([("status", Value::str(to))])),
        ("said_by", Value::str(said_by)),
    ];
    if let Some(a) = actor.or(owner) {
        body.push(("actor", a));
    }
    let body = Value::Dict(body.into_iter().map(|(k, v)| (k.to_owned(), v)).collect());
    web.api.send(bearer(who, || web.cfg.owner_token()), "PUT", "/item", &body).await.map_err(|e| match &e {
        ApiFail::Refused(403, w) if w == "actor_mismatch" => (403, "own_only"),
        _ => api_fail(e),
    })
}

fn done_of(did: &'static str, id: &str, out: &Value, undo: bool) -> Done {
    let item = get(out, "item").cloned().unwrap_or(Value::Null);
    let version = int(&item, "version").unwrap_or_default();
    let next = get(out, "next").and_then(|n| int(n, "id"));
    let did = if did == "done" && next.is_some() { "done_next" } else { did };
    Done {
        did,
        item: id.to_owned(),
        title: text(&item, "title").unwrap_or("").to_owned(),
        status: text(&item, "status").unwrap_or("").to_owned(),
        undo: (undo && next.is_none() && !version.is_empty()).then(|| format!("{id}-{version}")),
        version,
        next,
        goto: None,
    }
}

async fn set_task(web: &Web, who: &Caller, id: &str, to: &'static str, form: &Form) -> Result<Done, Fail> {
    let item = task(web, bearer(who, || web.cfg.owner_token()), id).await?;
    if !OPEN.contains(&text(&item, "status").unwrap_or("")) {
        return Err((409, "not_open"));
    }
    let version = int(&item, "version").ok_or((502, "api_broken"))?;
    // 화면이 읽은 판과 다르면 그사이 누가 바꾼 것이다. 고치지 않고 새로 읽게 한다
    if let Some(v) = form.get("v")
        && v != version
    {
        return Err((409, "version_conflict"));
    }
    let out = put_status(web, who, id, &version, to, None).await?;
    Ok(done_of(if to == "done" { "done" } else { "dropped" }, id, &out, true))
}

/// 할 일의 상태만 바꾼 마지막 변경을 앞 상태로 돌린다.
async fn revert(web: &Web, who: &Caller, change: &str) -> Result<Done, Fail> {
    let Some((id, v)) = now::change_id(change) else { return Err((404, "not_found")) };
    let b = bearer(who, || web.cfg.owner_token());
    let item = task(web, b.clone(), id).await.map_err(|e| if e.1 == "not_task" { (422, "cannot_revert") } else { e })?;
    if int(&item, "version").as_deref() != Some(v) {
        return Err((409, "not_latest"));
    }
    let rows = web.api.get(b, format!("/changes?id={id}&limit=20")).await.map_err(api_fail)?;
    let rows: Vec<&Value> = match &rows {
        Value::List(l) => l.iter().filter(|r| text(r, "type") == Some("event") && int(r, "item_id").as_deref() == Some(id)).collect(),
        _ => Vec::new(),
    };
    let status_of = |r: &Value| get(r, "changes").and_then(|c| text(c, "status")).map(str::to_owned);
    let ver = |r: &Value| int(r, "version").and_then(|n| n.parse::<i64>().ok()).unwrap_or(0);
    let want: i64 = v.parse().unwrap_or(0);
    let Some(this) = rows.iter().find(|r| ver(r) == want && status_of(r).is_some()) else { return Err((422, "cannot_revert")) };
    // 상태 한 칸만 바꾼 변경만 되돌린다. 다른 칸도 함께 바뀌었으면 앞 값을 다 알 수 없다
    let only_status = matches!(get(this, "changes"), Some(Value::Dict(c)) if c.len() == 1);
    let now_status = status_of(this).unwrap_or_default();
    if !only_status || !["done", "cancelled"].contains(&now_status.as_str()) {
        return Err((422, "cannot_revert"));
    }
    if now_status == "done" && !matches!(get(&item, "repeat"), None | Some(Value::Null)) {
        return Err((422, "repeat_no_undo"));
    }
    let before = rows
        .iter()
        .filter(|r| ver(r) < want)
        .filter_map(|r| status_of(r).map(|s| (ver(r), s)))
        .max_by_key(|(n, _)| *n)
        .map_or_else(|| "todo".to_owned(), |(_, s)| s);
    if before == now_status {
        return Err((422, "cannot_revert"));
    }
    // 봇은 그 변경을 한 이름표로 보낸다. 토큰의 이름표와 다르면 API 가 막는다
    let actor = match who {
        Caller::Bot { .. } => Some(Value::str(text(this, "actor").unwrap_or(""))),
        _ => None,
    };
    let out = put_status(web, who, id, v, &before, actor).await?;
    Ok(done_of("reverted", id, &out, false))
}

fn json_body(v: &Value) -> String {
    let mut out = dumps_indent(v);
    out.push('\n');
    out
}

fn reply(status: u16, fmt: Format, body: String) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(CONTENT_TYPE, fmt.content_type())
        .header(VARY, "Accept")
        .body(Body::from(body))
        .unwrap()
}

fn see(location: String) -> Response {
    Response::builder().status(StatusCode::SEE_OTHER).header(LOCATION, location).body(Body::empty()).unwrap()
}

fn answer(fmt: Format, got: Result<Done, Fail>) -> Response {
    match (fmt, got) {
        (Format::Html, Ok(Done { goto: Some(to), .. })) => see(to),
        (fmt, Ok(Done { goto: Some(to), .. })) => match fmt {
            Format::Json => reply(
                200,
                fmt,
                json_body(&Value::dict([("ok", Value::Bool(true)), ("did", Value::str("find")), ("goto", Value::str(&to))])),
            ),
            _ => reply(200, fmt, format!("- find: `GET {to}`\n")),
        },
        (Format::Html, Ok(d)) => {
            let mut to = format!("{}?did={}&item={}", now::PATH, d.did, d.item);
            if let Some(u) = &d.undo {
                to.push_str(&format!("&change={}", quote_plus(u)));
            }
            see(to)
        }
        (Format::Html, Err((_, code))) => see(format!("{}?say={code}", now::PATH)),
        (fmt, Ok(d)) => {
            let undo = d.undo.as_ref().and_then(|u| find("revert_change").path_with(&[u]));
            match fmt {
                Format::Json => reply(
                    200,
                    fmt,
                    json_body(&Value::dict([
                        ("ok", Value::Bool(true)),
                        ("did", Value::str(d.did)),
                        ("text", Value::str(words::did(d.did, &d.title))),
                        (
                            "item",
                            Value::dict([
                                ("id", Value::str(&d.item)),
                                ("title", Value::str(&d.title)),
                                ("status", Value::str(&d.status)),
                                ("version", Value::str(&d.version)),
                            ]),
                        ),
                        (
                            "undo",
                            undo.as_ref().map_or(Value::Null, |p| {
                                Value::dict([
                                    ("name", Value::str("revert_change")),
                                    ("method", Value::str("POST")),
                                    ("path", Value::str(p)),
                                ])
                            }),
                        ),
                        ("next", d.next.as_ref().map_or(Value::Null, |n| Value::dict([("id", Value::str(n))]))),
                    ])),
                ),
                _ => {
                    let mut md = format!("# {}\n\n- #{} | {} | v{}\n", words::did(d.did, &d.title), d.item, d.status, d.version);
                    if let Some(p) = undo {
                        md.push_str(&format!("- {}: `POST {p}`\n", words::ACT_REVERT));
                    }
                    if let Some(n) = &d.next {
                        md.push_str(&format!("- next #{n}\n"));
                    }
                    reply(200, fmt, md)
                }
            }
        }
        (Format::Json, Err((status, code))) => {
            reply(status, Format::Json, json_body(&Value::dict([("error", Value::str(code)), ("text", Value::str(words::reason(code)))])))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::reason(code))),
    }
}

/// 검사를 지난 쓰기 하나.
pub async fn run(web: &Web, who: &Caller, action: &'static Action, path: &str, req: Request, fmt: Format) -> Response {
    let Some(vals) = params(action.path, path) else { return answer(fmt, Err((404, "not_found"))) };
    let form = match read_form(req).await {
        Ok(f) => f,
        Err(e) => return answer(fmt, Err(e)),
    };
    let first = vals.first().map_or("", String::as_str);
    let got = match action.name {
        "write" => write_line(web, who, &form).await,
        "task_done" => set_task(web, who, first, "done", &form).await,
        "task_drop" => set_task(web, who, first, "cancelled", &form).await,
        "revert_change" => revert(web, who, first).await,
        _ => Err((501, "not_built")),
    };
    answer(fmt, got)
}
