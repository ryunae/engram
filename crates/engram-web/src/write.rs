//! 쓰기 처리기. 동작 표(`actions`)의 검사를 지난 요청만 온다. 모두 엔그램 API 하나나 둘을 부른다.
//!
//! - 적기(`POST /items`): 입력 칸 한 줄을 풀어(`capture`) 할 일과 일정은 `POST /capture`, 기억은 `POST /remember`,
//!   식단은 `POST /daily`(그날 식단 노트의 끼니 칸, 있던 것 뒤에 잇는다)로 넣는다. 열쇠(`key`)가 같으면 한 번만 들어간다.
//!   `?낱말` 은 쓰지 않고 찾기 화면으로 보낸다. `@이름표` 맡기기는 사람만 하는 따로 된 동작이라 여기서 막는다(다음 판).
//! - 끝내기·그만두기(`POST /tasks/{id}/done|drop`): `GET /item` 으로 할 일인지, 열려 있는지, 읽은 판(`v`)과 같은지 보고 `PUT /item`.
//!   다시 열기(`POST /tasks/{id}/reopen`)는 끝냈거나 그만둔 할 일을 `todo` 로. 칸 `back`(할 일 다 보기, 그 항목 화면)이 있으면 그리로 돌아간다.
//! - 휴지통·되살리기(`POST /items/{id}/trash|restore`): 사람만. 노트, 작업일지, 일정의 상태를 `cancelled`, `active` 로. 할 일은 그만두기다.
//! - 잇기·떼기(`POST /items/{id}/links`, `POST /items/{id}/links/{연결}/remove`): 칸 `kind`(depends_on 은 할 일만, with 는 할 일과 일정),
//!   `to` 를 API `POST /link` 로. 떼기는 그 연결이 이 항목의 것(`GET /links` 의 앞뒤, `/item` 의 with)인지 보고 `POST /link/remove`.
//! - 반복 일정의 한 회차(`POST /items/{id}/days/{날}/skip|unskip|detach`): 일정 화면 줄이 여는 항목 화면(`?on=`)의 단추다.
//!   그 날이 정말 회차인지 API `/period` 로 본 뒤, 이 날만 제외(skip)는 규칙의 `skip` 에 그 날을 더해 `PUT /item`, 복원(unskip)은
//!   그 날을 빼 `PUT /item` 이다. 판은 지금 읽은 판이다. 이 날만 수정(detach)은 그 회차와 같은 한 번짜리 일정을 `POST /capture` 로
//!   만들고(제목, 시각, 길이, 본문, 태그, 시간대, 프로젝트) 그 날을 제외한 뒤 새 일정의 고치기 양식으로 간다. 옛 화면과 같은 차례다.
//!   만들기의 열쇠는 일정, 날, 판으로 정해 다시 눌러도 하나만 생긴다.
//! - 일정에 할 일 달기(`POST /items/{id}/tasks`): 칸 `text`(적기 칸과 같은 풀이, 할 일만), `day`(날짜 낱말이 없을 때의 날)로
//!   할 일을 `POST /capture` 로 만들고 `POST /link`(할 일에서 일정으로, related)로 잇는다. 옛 화면 달력의 「할 일 추가」와 같다.
//! - 고치기(`POST /items/{id}`): 항목 화면의 양식. 제목, 본문, 날짜(`day`), 시작 시각(`start`), 태그(`tags`), 틀 칸(`f.<이름>`) 가운데
//!   지금 값과 다른 것만 `PUT /item` 으로 보낸다. 읽은 판(`v`)이 지금 판과 다르면 고치지 않는다. 봇은 노트·작업일지 본문을 못 고친다.
//!   화면 양식이 거절되면 친 글을 그대로 둔 양식을 다시 그린다(본문을 잃지 않게).
//! - 제안 고르기(`POST /proposals/{id}/accept|reject|later`): 사람만. `GET /proposal` 로 종류와 대상을 읽고 API 의
//!   `/proposals/accept|reject|later` 를 주인 토큰으로 부른다. 받아들이기는 읽은 항목 판(`v`)이 꼭 있고, 「고쳐서」는
//!   `c.<이름>` 칸 가운데 제안과 다른 것만 `change` 로 보낸다. `back`(그 항목이나 그 제안 화면)이 있으면 거절 때 그리로 돌아간다.
//! - 제안 남기기(`POST /proposals`): 봇만. `item_id`, `kind`(tags, text, change, split), `change`(JSON), `why`, `key` 를 API 로 넘긴다.
//!   나누기 제안(split)은 `item_id` 가 큰 별이고 `change` 가 `{name, ids, types, tags}` 다. 사람이 받아들여야 나눈다.
//! - 되돌리기(`POST /changes/{항목}-{판}/revert`): 그 판이 마지막이고 상태만 바꾼 변경이면 앞 상태로 `PUT /item`.
//!   봇은 그 변경을 한 이름표를 `actor` 로 함께 보낸다. 토큰의 이름표와 다르면 API 가 actor_mismatch 로 막는다(봇은 자기 것만).
//!
//! - 별 나누기(`POST /about/{별}/split`): 사람만. 양식의 `name`(새 아래 별 이름), `g`(`type:<틀>`, `tag:<태그>`, 여럿),
//!   `n`(노트 번호, 여럿)을 주인 토큰과 주인 이름표로 API `POST /stars/split` 에 넘긴다. 나눈 것은 한 묶음이라 큰 별 판의 알림에서
//!   묶음째 되돌린다. 거절되면 친 이름과 고른 것을 그대로 둔 양식으로 돌아간다.
//! - 나누기 권하기 넘기기(`POST /about/{별}/split/skip`): 사람만. API `POST /stars/skip`. 열린 나누기 제안도 그대로 두기로 닫힌다.
//! - 별 고치기(`POST /about/{별}/fix`, `POST /items/{id}/stars/fix`): 사람만. 칸 `n`(노트) 또는 `s`(별), `do`(remove, move),
//!   `to`(옮길 별)를 API `POST /stars/fix` 에 넘긴다. 별 판은 그 별과 아래 별에서 떼고(deep), 항목 화면은 고른 별에서만 뗀다.
//!   한 번이 묶음 하나라 돌아간 화면의 알림에서 되돌린다. 거절되면 고른 것을 그대로 둔 양식으로 돌아간다.
//! - 별 이름 바꾸기(`POST /about/{별}/rename`): 사람만. API `POST /stars/rename`. 주소 조각과 겹치는 낱말(split, fix, rename,
//!   merge, pin)은 받지 않는다. 바꾸면 새 이름의 별 판으로 가고, 알림의 되돌리기는 옛 이름의 판으로 돌아온다.
//! - 나누기 제안 받아들이기는 제안 고르기와 같은 길이다(본 판 `v` 는 없어도 된다). 받아들이면 큰 별 판으로 가서 되돌리기를 띄운다.
//!
//! - 연결 열고 닫기(`POST /modules/{이름}`): 사람만. 켜진 바깥 연결(론도)만 된다. 칸 `on`(1, 0)을 주인 토큰과 주인
//!   이름표로 API `POST <머리>/switch` 에 넘긴다. 화면 양식은 봇 화면으로 돌아간다. 모듈 자체는 설정 파일에서 켠다.
//!
//! - 리베레토로 보내기(`POST /modules/libretto/send/{노트}`): 사람만. 보내기 전 확인 화면이 본 노트 판(`v`)과 나갈 글의
//!   지문(`print`)을 주인 토큰, 주인 이름표로 API `POST /libretto/send` 에 넘긴다. 그사이 노트나 나갈 글이 바뀌면 API 가
//!   거절한다(version_conflict, send_changed). 받으면 노트 화면으로, 늦거나 끊기거나 거절되면 그 보낸 줄 화면으로 간다.
//!   이미 받은 노트를 고친 뒤 다시 보내는 것도 같은 길이다(같은 doc, 다음 rev). 지난번에 받은 글과 제목, 본문이 똑같으면
//!   API 가 already_sent 로 거절한다. 받으면 노트 화면으로 가서 받은 답(초안을 바꿈, 곁에 둠)을 알린다.
//! - 이번에는 안 보냄(`POST /modules/libretto/send/{노트}/skip`): 사람만. 고친 노트를 이번에는 보내지 않는다(본 판 `v`).
//!   API `POST /libretto/skip` 이 그 판까지를 적어 두고, 노트를 또 고치기 전까지 손볼 글에서 묻지 않는다.
//! - 다시 보내기·보내기 취소(`POST /modules/libretto/sends/{줄}/again|cancel`): 사람만. 멈춘 보내기(다시 보낼 차례, 꺼져서 멈춤,
//!   멈춤)만 된다. 다시 보내기는 같은 글, 같은 메시지 id 다. 취소해도 앞서 보낸 것이 이미 도착했을 수 있다.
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
use crate::views::{now, stars};
use crate::words;

/// 양식 본문 한도. 입력 칸 한 줄과 숨은 칸 몇 개뿐이다.
const BODY_MAX: usize = 16 * 1024;
/// 고치기 양식 한도. 본문(다섯 쪽, 40000자)이 한 글자에 퍼센트 인코딩 12바이트까지 늘어도 들어간다. 새 노트도 같다.
pub(crate) const EDIT_BODY_MAX: usize = crate::views::item::NOTE_EDIT_MAX * 12 + 32 * 1024;
/// 원고 글 고치기 양식 한도. 본문 4만 자(한글 한 글자가 퍼센트 인코딩 9바이트)와 줄거리가 들어간다.
const MS_BODY_MAX: usize = 512 * 1024;
const OPEN: [&str; 2] = ["todo", "blocked"];
/// 식단 틀 이름(하루 기록 틀, `POST /daily`).
const MEAL_TYPE: &str = crate::meals::TYPE;

/// 거절: (상태 코드, 까닭 코드).
type Fail = (u16, &'static str);

/// 받은 칸. 양식(`application/x-www-form-urlencoded`)과 JSON 둘 다 받는다(봇은 JSON 이 쉽다).
pub struct Form(Vec<(String, String)>);

impl Form {
    fn get(&self, k: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
}

async fn read_form(req: Request, max: usize) -> Result<Form, Fail> {
    let json = req.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("application/json"));
    let raw = to_bytes(req.into_body(), max).await.map_err(|_| (413, "bad_form"))?;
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
                Value::Bool(b) => b.to_string(),
                Value::Null => continue,
                // 제안의 바꿀 것(`change`)처럼 묶음 값은 JSON 글로 받아 처리기가 다시 읽는다
                v @ (Value::Dict(_) | Value::List(_)) => json::dumps(&v, true, false),
                _ => return Err((400, "bad_form")),
            };
            out.push((k, v));
        }
        return Ok(Form(out));
    }
    let text = std::str::from_utf8(&raw).map_err(|_| (400, "bad_form"))?;
    // 빈 값도 남긴다: 고치기에서 빈 칸은 「지운다」는 뜻이다(parse_qs 는 빈 값을 버린다)
    let plus = |s: &str| engram_core::url::unquote(&s.replace('+', " "));
    Ok(Form(text.split('&').filter_map(|f| f.split_once('=')).filter(|(k, _)| !k.is_empty()).map(|(k, v)| (plus(k), plus(v))).collect()))
}

/// 해낸 것.
#[derive(Clone)]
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
    /// 해낸 것 대신 갈 곳(찾기, 항목 화면).
    goto: Option<String>,
    /// 봇이 남긴 제안의 번호.
    proposal: Option<String>,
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
            proposal: None,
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
    let key = form_key(form)?;
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    match p.kind {
        capture::Kind::Task | capture::Kind::Event => {
            let project = form.get("project").filter(|x| digits(x));
            // 사람(장소) 화면의 입력 칸: 그 사람(장소)의 지금 이름으로 잇는다(API 의 with 는 이름을 받는다)
            let with = match form.get("with").filter(|x| digits(x)) {
                Some(id) => Some(who_name(web, who, id).await?),
                None => None,
            };
            add_item(web, who, &p, raw.trim(), &key, today, project, with).await
        }
        capture::Kind::Memory => remember(web, who, &p, &key).await,
        capture::Kind::Meal => meal(web, who, &p, raw.trim(), &key, today).await,
    }
}

/// 사람(장소) 번호의 지금 이름. 사람, 장소가 아니면 거절한다.
async fn who_name(web: &Web, who: &Caller, id: &str) -> Result<String, Fail> {
    let page = web.api.get(bearer(who, || web.cfg.owner_token()), format!("/project?id={id}")).await.map_err(api_fail)?;
    let p = get(&page, "project").cloned().unwrap_or(Value::Null);
    let is_who = matches!(get(&p, "subkind"), Some(Value::Str(k)) if crate::views::people::Who::of(k).is_some());
    match get(&p, "name") {
        Some(Value::Str(n)) if is_who && !n.is_empty() => Ok(n.clone()),
        _ => Err((404, "who_gone")),
    }
}

/// 열쇠는 화면이 페이지마다 새로 준다. 없으면(봇) 여기서 만든다. 같은 열쇠로 같은 글을 다시 보내면 API 가 한 번만 넣는다.
fn form_key(form: &Form) -> Result<String, Fail> {
    match form.get("key") {
        Some(k) if (8..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric()) => Ok(k.to_owned()),
        Some(k) if !k.is_empty() => Err((400, "bad_form")),
        _ => Ok(engram_cli::ids::uuid4().replace('-', "")),
    }
}

/// 일정 화면의 고른 날에 일정 하나(`POST /items`, 칸 `text` 와 `day`). 시각은 줄 앞의 `15:00`, `15:00~16:30` 이나
/// `오후 3시` 이고(`capture::event_line`) 날짜는 칸 `day` 다. 종류 낱말 없이 쓴 줄도 일정이다.
async fn write_on_day(web: &Web, who: &Caller, form: &Form) -> Result<Done, Fail> {
    let raw = form.get("text").unwrap_or("").trim();
    let day = crate::events::day(form.get("day").unwrap_or("").trim()).ok_or((422, "bad_day"))?;
    let line = capture::event_line(raw).map_err(|code| (422, code))?;
    let key = form_key(form)?;
    let mut item = vec![("kind", Value::str("event")), ("title", Value::str(&line.title)), ("day", Value::str(day.to_string()))];
    for (name, at) in [("starts_at", line.start), ("ends_at", line.end)] {
        if let Some((h, m)) = at {
            item.push((name, Value::str(format!("{h:02}:{m:02}"))));
        }
    }
    if !line.tags.is_empty() {
        item.push(("tags", Value::List(line.tags.iter().map(Value::str).collect())));
    }
    send_capture(web, who, item, raw, &key, true, &line.title).await
}

/// 식단 표의 적기 칸(`POST /items`, 칸 kind=meal 과 text). 입력 칸의 `식단 점심 비빔밥` 과 같은 쓰기이고, 앞의 종류 낱말은
/// 없어도 된다(`점심 비빔밥`, `어제 저녁 김치찌개`). 끼니 낱말이 없으면 거절한다.
async fn write_meal(web: &Web, who: &Caller, form: &Form) -> Result<Done, Fail> {
    let raw = form.get("text").unwrap_or("").trim();
    if raw.is_empty() {
        return Err((422, "empty_text"));
    }
    let line =
        if raw.split_whitespace().next() == Some(crate::meals::TYPE) { raw.to_owned() } else { format!("{} {raw}", crate::meals::TYPE) };
    let p = match capture::parse(&line) {
        Line::Write(p) if p.kind == capture::Kind::Meal => p,
        _ => return Err((422, "meal_needs_slot")),
    };
    if let Some(why) = p.problem() {
        return Err((422, why));
    }
    let key = form_key(form)?;
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    meal(web, who, &p, &line, &key, today).await
}

fn dict(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// 할 일과 일정은 `POST /capture` 하나로 넣는다. 일정은 날짜가 꼭 있고 시각은 시작 칸이다.
/// 프로젝트 화면의 입력 칸은 그 프로젝트에 넣고(`project`), 사람(장소) 화면의 입력 칸은 그 이름과 잇는다(`with`).
#[allow(clippy::too_many_arguments)]
async fn add_item(
    web: &Web,
    who: &Caller,
    p: &capture::Parsed,
    raw: &str,
    key: &str,
    today: jiff::civil::Date,
    project: Option<&str>,
    with: Option<String>,
) -> Result<Done, Fail> {
    let event = p.kind == capture::Kind::Event;
    let mut item = vec![("kind", Value::str(if event { "event" } else { "task" })), ("title", Value::str(&p.title))];
    if let Some(id) = project {
        item.push(("project_id", num(id)));
    }
    if let Some(n) = with {
        item.push(("with", Value::List(vec![Value::Str(n)])));
    }
    if let Some(d) = p.date(today) {
        item.push(("day", Value::str(d.to_string())));
    }
    if event && let Some((h, m)) = p.at {
        item.push(("starts_at", Value::str(format!("{h:02}:{m:02}"))));
    }
    if event && let Some((h, m)) = p.end {
        item.push(("ends_at", Value::str(format!("{h:02}:{m:02}"))));
    }
    if !p.tags.is_empty() {
        item.push(("tags", Value::List(p.tags.iter().map(Value::str).collect())));
    }
    send_capture(web, who, item, raw, key, event, &p.title).await
}

/// 항목 하나를 `POST /capture` 로 넣는다. 받은 줄의 번호와 판으로 답한다.
async fn send_capture(
    web: &Web,
    who: &Caller,
    item: Vec<(&str, Value)>,
    raw: &str,
    key: &str,
    event: bool,
    title: &str,
) -> Result<Done, Fail> {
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
        title: text(&made, "title").unwrap_or(title).to_owned(),
        status: text(&made, "status").unwrap_or(if event { "active" } else { "todo" }).to_owned(),
        version: int(&made, "version").unwrap_or_else(|| "1".to_owned()),
        undo: None,
        next: None,
        proposal: None,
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
        proposal: None,
        goto: None,
    })
}

/// 식단은 날마다 노트 하나(`POST /daily`, 틀 식단)의 끼니 칸이다. 그 끼니에 이미 적힌 것이 있으면 뒤에 이어 적는다(덮어쓰지 않는다).
/// 같은 양식 열쇠가 다시 오면(두 번 누름) 다시 하지 않고 첫째의 답을 준다. 둘째를 그대로 하면 첫째가 적은 것을 읽어
/// 「그 끼니에 이미 같은 것」으로 거절했다.
async fn meal(web: &Web, who: &Caller, p: &capture::Parsed, raw: &str, key: &str, today: jiff::civil::Date) -> Result<Done, Fail> {
    web.once.run(&format!("meal:{key}"), (409, "form_busy"), || meal_put(web, who, p, raw, key, today)).await
}

async fn meal_put(web: &Web, who: &Caller, p: &capture::Parsed, raw: &str, key: &str, today: jiff::civil::Date) -> Result<Done, Fail> {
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
        proposal: None,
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
        proposal: None,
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

/// 끝낸 할 일과 그만둔 할 일을 다시 연다(todo). 반복 할 일을 끝내 생긴 다음 회차는 그대로 둔다(알림이 그렇게 말한다).
async fn reopen(web: &Web, who: &Caller, id: &str, form: &Form) -> Result<Done, Fail> {
    let item = task(web, bearer(who, || web.cfg.owner_token()), id).await?;
    let was = text(&item, "status").unwrap_or("").to_owned();
    if !["done", "cancelled"].contains(&was.as_str()) {
        return Err((409, "not_closed"));
    }
    let version = int(&item, "version").ok_or((502, "api_broken"))?;
    if let Some(v) = form.get("v")
        && v != version
    {
        return Err((409, "version_conflict"));
    }
    let out = put_status(web, who, id, &version, "todo", None).await?;
    let repeat = !matches!(get(&item, "repeat"), None | Some(Value::Null));
    Ok(done_of(if repeat && was == "done" { "reopened_repeat" } else { "reopened" }, id, &out, false))
}

/// 노트, 작업일지, 일정을 휴지통으로 보내고(`cancelled`) 되살린다(`active`). 목록에서 숨을 뿐 지우지 않는다.
async fn trash(web: &Web, who: &Caller, id: &str, to: &'static str, form: &Form) -> Result<Done, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let item = web.api.get(bearer(who, || web.cfg.owner_token()), format!("/item?id={id}")).await.map_err(api_fail)?;
    if !matches!(text(&item, "kind"), Some("note" | "log" | "event")) {
        return Err((422, "not_trashable"));
    }
    let trashed = text(&item, "status") == Some("cancelled");
    match (to, trashed) {
        ("cancelled", true) => return Err((409, "in_trash")),
        ("active", false) => return Err((409, "not_in_trash")),
        _ => {}
    }
    let version = int(&item, "version").ok_or((502, "api_broken"))?;
    if let Some(v) = form.get("v")
        && v != version
    {
        return Err((409, "version_conflict"));
    }
    let out = put_status(web, who, id, &version, to, None).await?;
    Ok(done_of(if to == "cancelled" { "trashed" } else { "restored" }, id, &out, false))
}

/// 연결 쓰기의 API 거절 가운데 화면이 따로 알리는 것.
fn link_fail(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(_, w) if w == "link_cycle" => (409, "link_cycle"),
        ApiFail::Refused(_, w) if w == "invalid_link" || w == "parent_exists" => (422, "invalid_link"),
        _ => api_fail(e),
    }
}

/// 앞일(`depends_on`, 할 일만)과 함께하는 사람, 장소(`with`, 할 일과 일정)를 잇는다. 이미 이었으면 API 가 그 연결을 그대로 준다.
async fn link_add(web: &Web, who: &Caller, id: &str, form: &Form) -> Result<Done, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let to = form.get("to").filter(|t| digits(t)).ok_or((400, "bad_form"))?;
    let kind = match form.get("kind") {
        Some("depends_on") => "depends_on",
        Some("with") => "with",
        _ => return Err((400, "bad_form")),
    };
    if to == id {
        return Err((422, "link_self"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let item = web.api.get(b.clone(), format!("/item?id={id}")).await.map_err(api_fail)?;
    if !matches!((kind, text(&item, "kind")), ("depends_on", Some("task")) | ("with", Some("task" | "event"))) {
        return Err((422, "not_linkable"));
    }
    let (_, owner) = said(web, who);
    let mut body = vec![("from", num(id)), ("to", num(to)), ("kind", Value::str(kind))];
    if let Some(a) = owner {
        body.push(("actor", a));
    }
    web.api.send(b, "POST", "/link", &dict(body)).await.map_err(link_fail)?;
    Ok(link_done("linked", id, &item))
}

/// 이 항목의 연결 하나를 뗀다. 남의 연결 번호로 떼지 못하게 이 항목의 연결(`GET /links` 의 앞뒤, `/item` 의 with)인지 먼저 본다.
async fn link_remove(web: &Web, who: &Caller, id: &str, link: &str) -> Result<Done, Fail> {
    if !digits(id) || !digits(link) {
        return Err((404, "not_found"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (item, links) = tokio::join!(web.api.get(b.clone(), format!("/item?id={id}")), web.api.get(b.clone(), format!("/links?id={id}")));
    let (item, links) = (item.map_err(api_fail)?, links.map_err(api_fail)?);
    let ids = |v: &Value, k: &str, id_key: &str| -> Vec<String> {
        match get(v, k) {
            Some(Value::List(l)) => l.iter().filter_map(|x| int(x, id_key)).collect(),
            _ => Vec::new(),
        }
    };
    let mine = ids(&links, "out", "id").into_iter().chain(ids(&links, "in", "id")).chain(ids(&item, "with", "link_id")).any(|x| x == link);
    if !mine {
        return Err((404, "link_gone"));
    }
    let (_, owner) = said(web, who);
    let mut body = vec![("id", num(link))];
    if let Some(a) = owner {
        body.push(("actor", a));
    }
    web.api.send(b, "POST", "/link/remove", &dict(body)).await.map_err(|e| match &e {
        ApiFail::Refused(404, _) => (404, "link_gone"),
        _ => link_fail(e),
    })?;
    Ok(link_done("unlinked", id, &item))
}

fn link_done(did: &'static str, id: &str, item: &Value) -> Done {
    Done {
        did,
        item: id.to_owned(),
        title: text(item, "title").unwrap_or("").to_owned(),
        status: text(item, "status").unwrap_or("").to_owned(),
        version: int(item, "version").unwrap_or_default(),
        undo: None,
        next: None,
        proposal: None,
        goto: None,
    }
}

/// 반복 일정과 그 날. 일정이 아니거나, 반복이 아니면 거절한다. 날이 회차인지는 부르는 쪽이 본다(복원은 회차가 아닌 날이다).
async fn repeat_event(web: &Web, b: Option<String>, id: &str, day: &str) -> Result<(Value, jiff::civil::Date), Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let d = crate::events::day(day).ok_or((404, "not_found"))?;
    let item = web.api.get(b, format!("/item?id={id}")).await.map_err(api_fail)?;
    if text(&item, "kind") != Some("event") {
        return Err((422, "not_event"));
    }
    if !matches!(get(&item, "repeat"), Some(Value::Dict(_))) {
        return Err((422, "not_repeat"));
    }
    Ok((item, d))
}

/// 규칙의 제외한 날에 그 날을 더하거나(`add`) 빼서 `PUT /item`. 판은 지금 읽은 판이다(옛 화면도 그렇다).
async fn put_skip(web: &Web, who: &Caller, item: &Value, id: &str, d: jiff::civil::Date, add: bool) -> Result<Value, Fail> {
    let rule = get(item, "repeat").ok_or((422, "not_repeat"))?;
    let day = d.to_string();
    let mut days = engram_ics::repeat::skipped(rule);
    if add {
        days.push(day);
    } else if days.contains(&day) {
        days.retain(|x| *x != day);
    } else {
        return Err((409, "not_skipped"));
    }
    let rule = engram_ics::repeat::with_skip(rule, days).ok_or((422, "too_many_skips"))?;
    let version = int(item, "version").ok_or((502, "api_broken"))?;
    let (said_by, owner) = said(web, who);
    let mut body = vec![
        ("id", num(id)),
        ("expected_version", num(&version)),
        ("changes", dict(vec![("repeat", rule)])),
        ("said_by", Value::str(said_by)),
    ];
    if let Some(a) = owner {
        body.push(("actor", a));
    }
    web.api.send(bearer(who, || web.cfg.owner_token()), "PUT", "/item", &dict(body)).await.map_err(api_fail)
}

/// 반복 일정의 그 날만 제외한다. 그 날이 지금 회차여야 한다(제외한 날, 규칙 밖, 첫 날 앞은 거절).
async fn event_skip(web: &Web, who: &Caller, id: &str, day: &str) -> Result<Done, Fail> {
    let b = bearer(who, || web.cfg.owner_token());
    let (item, d) = repeat_event(web, b.clone(), id, day).await?;
    if !crate::views::item::occurs(web, b, id, d).await {
        return Err((422, "not_occurrence"));
    }
    let out = put_skip(web, who, &item, id, d, true).await?;
    Ok(done_of("skipped", id, &out, false))
}

/// 제외한 날을 복원한다. 규칙의 제외한 날에 있어야 한다.
async fn event_unskip(web: &Web, who: &Caller, id: &str, day: &str) -> Result<Done, Fail> {
    let (item, d) = repeat_event(web, bearer(who, || web.cfg.owner_token()), id, day).await?;
    let out = put_skip(web, who, &item, id, d, false).await?;
    Ok(done_of("unskipped", id, &out, false))
}

/// 이 날만 수정: 그 회차와 같은 한 번짜리 일정을 만들고 그 날을 제외한다. 만들기가 먼저라 중간에 끊겨도 일정이 사라지지 않는다
/// (그 날 둘로 보일 뿐이고, 다시 누르면 같은 열쇠라 새로 만들지 않고 제외만 한다). 새 일정의 고치기 양식으로 간다.
async fn event_detach(web: &Web, who: &Caller, id: &str, day: &str) -> Result<Done, Fail> {
    let b = bearer(who, || web.cfg.owner_token());
    let (item, d) = repeat_event(web, b.clone(), id, day).await?;
    if !crate::views::item::occurs(web, b, id, d).await {
        return Err((422, "not_occurrence"));
    }
    let title = text(&item, "title").unwrap_or("").to_owned();
    let version = int(&item, "version").ok_or((502, "api_broken"))?;
    let mut one = vec![("kind", Value::str("event")), ("title", Value::str(&title)), ("day", Value::str(d.to_string()))];
    for k in ["starts_at", "ends_at"] {
        if let Some(t) = text(&item, k).and_then(|t| t.get(..5)) {
            one.push((k, Value::str(t)));
        }
    }
    // 여러 날 일정은 그 회차도 같은 길이로
    let first = text(&item, "day").and_then(crate::events::day);
    let last = text(&item, "end_day").and_then(|t| t.get(..10)).and_then(crate::events::day);
    if let (Some(f), Some(l)) = (first, last)
        && l > f
        && let Ok(end) = d.checked_add(l - f)
    {
        one.push(("end_day", Value::str(end.to_string())));
    }
    // 쪽으로 나뉜 긴 본문은 첫 쪽만 와 있어 옮기지 않는다
    let whole = matches!(get(&item, "body_parts"), None | Some(Value::Null)) || int(&item, "body_parts").as_deref() == Some("1");
    if whole && let Some(body) = text(&item, "body").filter(|t| !t.is_empty()) {
        one.push(("body", Value::str(body)));
    }
    if let Some(Value::List(tags)) = get(&item, "tags")
        && !tags.is_empty()
    {
        one.push(("tags", Value::List(tags.clone())));
    }
    if let Some(tz) = text(&item, "tz").filter(|t| !t.is_empty()) {
        one.push(("tz", Value::str(tz)));
    }
    if let Some(p) = int(&item, "project_id") {
        one.push(("project_id", num(&p)));
    }
    let key = format!("detach-{id}-{d}-v{version}");
    let made = send_capture(web, who, one, &title, &key, true, &title).await?;
    put_skip(web, who, &item, id, d, true).await?;
    let to = format!("{}{}?edit=1&did=detached&day={d}", crate::views::item::PREFIX, made.item);
    Ok(Done { did: "detached", goto: Some(to), ..made })
}

/// 일정에 할 일 하나를 달아 둔다. 글은 적기 칸과 같은 풀이(날짜 낱말, `#태그`)이고 할 일로만 넣는다(종류 낱말은 제목에 남는다).
/// 날짜 낱말이 없으면 칸 `day`(화면은 연 회차나 일정의 날)다. 할 일을 만든 뒤 할 일에서 일정으로 잇는다(related).
async fn task_attach(web: &Web, who: &Caller, id: &str, form: &Form) -> Result<Done, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let raw = form.get("text").unwrap_or("").trim();
    let day = match form.get("day").map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => Some(crate::events::day(d).ok_or((422, "bad_day"))?),
        None => None,
    };
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    let (title, on, tags) = match capture::parse(raw) {
        Line::Empty => return Err((422, "empty_text")),
        Line::Write(p) if p.kind == capture::Kind::Task && p.to.is_none() => (p.title.clone(), p.date(today).or(day), p.tags),
        _ => (raw.to_owned(), day, Vec::new()),
    };
    if title.is_empty() {
        return Err((422, "empty_text"));
    }
    if title.chars().count() > capture::TITLE_MAX {
        return Err((422, "too_long"));
    }
    let key = form_key(form)?;
    let b = bearer(who, || web.cfg.owner_token());
    let event = web.api.get(b.clone(), format!("/item?id={id}")).await.map_err(api_fail)?;
    if text(&event, "kind") != Some("event") {
        return Err((422, "not_event"));
    }
    if text(&event, "status") == Some("cancelled") {
        return Err((409, "in_trash"));
    }
    let mut item = vec![("kind", Value::str("task")), ("title", Value::str(&title))];
    if let Some(d) = on {
        item.push(("day", Value::str(d.to_string())));
    }
    if !tags.is_empty() {
        item.push(("tags", Value::List(tags.iter().map(Value::str).collect())));
    }
    let made = send_capture(web, who, item, raw, &key, false, &title).await?;
    let (_, owner) = said(web, who);
    let mut body = vec![("from", num(&made.item)), ("to", num(id)), ("kind", Value::str("related"))];
    if let Some(a) = owner {
        body.push(("actor", a));
    }
    web.api.send(b, "POST", "/link", &dict(body)).await.map_err(link_fail)?;
    Ok(Done { did: "attached", ..made })
}

/// 할 일과 상태 동작 뒤 돌아갈 곳: 할 일 다 보기와 인박스, 그 항목 화면(반복 일정은 연 회차 `?on=` 까지), 원고 차례와 글, 일정 화면, 기억 화면. 그 밖은 지금.
fn task_back(form: &Form) -> String {
    match form.get("back") {
        Some(b) if b == crate::views::tasks::PATH || b == crate::views::inbox::PATH => b.to_owned(),
        Some(b) if b.strip_prefix(crate::views::item::PREFIX).is_some_and(digits) => b.to_owned(),
        // 프로젝트 화면(할 일 끝내기, 그만두기)
        Some(b) if b.strip_prefix(crate::views::projects::PREFIX).is_some_and(digits) => b.to_owned(),
        // 원고 차례와 글(휴지통으로 보내기, 되살리기)
        Some(b) if crate::views::ms::is_back(b) => b.to_owned(),
        Some(b)
            if b.strip_prefix(crate::views::item::PREFIX)
                .and_then(|r| r.split_once("?on="))
                .is_some_and(|(id, d)| digits(id) && crate::events::day(d).is_some()) =>
        {
            b.to_owned()
        }
        // 일정 화면(틀과 고른 날은 받는 값만 남긴다)
        Some(b) if b.split('?').next() == Some(crate::events::PATH) => crate::events::back_href(b.split_once('?').map_or("", |(_, q)| q)),
        // 기억 화면에서 버리고 되살리기(거르기는 받는 값만 남긴다)
        Some(b) if b.split('?').next() == Some(crate::views::memory::PATH) => {
            crate::memory::Look::parse(b.split_once('?').map_or("", |(_, q)| q)).href(crate::views::memory::PATH, None)
        }
        _ => now::PATH.to_owned(),
    }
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

/// 묶음째 되돌리기(`POST /sets/revert`). 사람은 주인 이름표로 아무 묶음이나, 봇은 그 묶음의 이름표로 보낸다
/// (토큰의 이름표와 다르면 API 가 막는다). 답은 API 의 `{set, items, links, kept}` 그대로다.
async fn revert_set(web: &Web, who: &Caller, id: &str) -> Result<Value, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let actor = match who {
        Caller::Bot { .. } => {
            let set = web.api.get(b.clone(), format!("/set?id={id}")).await.map_err(|e| match &e {
                ApiFail::Refused(404, _) => (404, "not_found"),
                _ => api_fail(e),
            })?;
            Value::str(text(&set, "actor").unwrap_or(""))
        }
        _ => match web.cfg.owner.as_deref() {
            Some(o) => Value::str(o),
            None => return Err((403, "own_only")),
        },
    };
    let body = Value::dict([("id", num(id)), ("actor", actor)]);
    web.api.send(b, "POST", "/sets/revert", &body).await.map_err(|e| match &e {
        ApiFail::Refused(403, w) if w == "actor_mismatch" || w == "not_owner" => (403, "own_only"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        ApiFail::Refused(st, w) if w == "set_reverted" => (*st, "set_reverted"),
        ApiFail::Refused(st, w) if w == "set_too_old" => (*st, "set_too_old"),
        ApiFail::Refused(st, w) if w == "merge_later" => (*st, "merge_later"),
        _ => api_fail(e),
    })
}

/// 바깥 연결을 열거나 닫는다. 켜진 바깥 연결이 아니면 404, `on` 이 1·0(true·false)이 아니면 400 이다.
/// 사람 쪽은 주인 토큰과 주인 이름표로만 부른다(API 도 주인만 받는다). 같은 상태면 그대로 두고 door_same 이다.
async fn door_set(web: &Web, who: &Caller, name: &str, form: &Form) -> Result<(&'static str, Value), Fail> {
    let Some(head) = web.cfg.modules.iter().find(|m| m.name == name && m.on).and_then(|m| m.door) else {
        return Err((404, "not_door"));
    };
    let on = match form.get("on") {
        Some("1" | "true") => true,
        Some("0" | "false") => false,
        _ => return Err((400, "bad_form")),
    };
    let (Some(owner), Some(b)) = (web.cfg.owner.as_deref(), bearer(who, || web.cfg.owner_token())) else {
        return Err((403, "door_owner"));
    };
    let body = Value::dict([("on", Value::Bool(on)), ("actor", Value::str(owner))]);
    let out = web.api.send(Some(b), "POST", &format!("{head}/switch"), &body).await.map_err(|e| match &e {
        ApiFail::Refused(401 | 403, _) => (403, "door_owner"),
        ApiFail::Refused(404, _) => (404, "not_door"),
        _ => api_fail(e),
    })?;
    let changed = matches!(get(&out, "changed"), Some(Value::Bool(true)));
    Ok((
        match (changed, on) {
            (false, _) => "door_same",
            (true, true) => "door_open",
            (true, false) => "door_shut",
        },
        out,
    ))
}

/// 켜고 끈 뒤 돌아갈 곳: 연결 화면(`/modules`, 기본)이나 아는 모듈 화면(`/modules/<이름>`). 다른 주소는 받지 않는다.
fn door_back(form: &Form) -> String {
    use crate::outer;
    match form.get("back") {
        Some(b) if b != outer::PATH => {
            b.strip_prefix(outer::PREFIX).and_then(outer::find_outer).map_or(outer::PATH.to_owned(), |o| outer::href(o.name))
        }
        _ => outer::PATH.to_owned(),
    }
}

/// 켜고 끄기의 답. 화면은 연결 화면이나 그 모듈 화면으로 돌아가 알림을 띄운다(`module` 은 알림 글의 이름).
fn door_answer(fmt: Format, name: &str, back: String, got: Result<(&'static str, Value), Fail>) -> Response {
    let known = crate::outer::find_outer(name);
    let title = known.map_or("", |o| o.title);
    let tag = known.map_or(String::new(), |o| format!("&module={}", o.name));
    match (fmt, got) {
        (Format::Html, Ok((did, _))) => see(format!("{back}?did={did}{tag}")),
        (Format::Html, Err((_, code))) => see(format!("{back}?say={code}{tag}")),
        (Format::Json, Ok((did, out))) => reply(
            200,
            fmt,
            json_body(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str(did)),
                ("text", Value::str(words::did(did, title))),
                ("module", Value::str(name)),
                ("open", Value::Bool(matches!(get(&out, "on"), Some(Value::Bool(true))))),
                ("at", get(&out, "at").cloned().unwrap_or(Value::Null)),
            ])),
        ),
        (fmt, Ok((did, _))) => reply(200, fmt, format!("# {}\n", words::did(did, title))),
        (fmt, Err(e)) => answer(fmt, Err(e)),
    }
}

/// 리베레토 쓰기의 API 거절 가운데 화면이 따로 알리는 것.
const LIB_CODES: &[&str] = &[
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
];

fn lib_fail(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(st, w) if LIB_CODES.contains(&w.as_str()) => {
            (*st, LIB_CODES.iter().find(|c| **c == w).copied().unwrap_or("api_refused"))
        }
        ApiFail::Refused(403, w) if w == "actor_mismatch" => (403, "not_owner"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        _ => api_fail(e),
    }
}

/// 리베레토 쓰기의 주인 이름표와 토큰. 설정에 리베레토가 없으면 404 다(API 도 그 길이 없다).
fn lib_owner(web: &Web, who: &Caller) -> Result<(Value, Option<String>), Fail> {
    if !crate::views::libretto::built(web) {
        return Err((404, "not_found"));
    }
    owner_of(web, who)
}

/// 고른 노트 하나를 리베레토로 보낸다. 답은 그 보낸 줄이다(받음, 보내는 중, 다시 보낼 차례, 멈춤).
async fn libretto_send(web: &Web, who: &Caller, id: &str, form: &Form) -> Result<Value, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let v = form.get("v").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
    let print = form.get("print").filter(|p| p.len() == 64 && p.bytes().all(|b| b.is_ascii_hexdigit())).ok_or((400, "bad_form"))?;
    let (owner, b) = lib_owner(web, who)?;
    let body = Value::dict([("item", num(id)), ("version", num(v)), ("print", Value::str(print)), ("actor", owner)]);
    web.api.send(b, "POST", "/libretto/send", &body).await.map_err(lib_fail)
}

/// 고친 노트를 이번에는 보내지 않는다. 확인 화면이 본 판(`v`)까지를 API 가 적어 두고, 노트를 또 고치면 다시 묻는다.
async fn libretto_skip(web: &Web, who: &Caller, id: &str, form: &Form) -> Result<Value, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let v = form.get("v").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
    let (owner, b) = lib_owner(web, who)?;
    let body = Value::dict([("item", num(id)), ("version", num(v)), ("actor", owner)]);
    web.api.send(b, "POST", "/libretto/skip", &body).await.map_err(lib_fail)
}

/// 멈춘 보내기를 같은 글로 다시 보내거나(`again`) 취소한다(`cancel`).
async fn libretto_row(web: &Web, who: &Caller, sid: &str, what: &str) -> Result<Value, Fail> {
    if !digits(sid) {
        return Err((404, "not_found"));
    }
    let (owner, b) = lib_owner(web, who)?;
    let body = Value::dict([("id", num(sid)), ("actor", owner)]);
    web.api.send(b, "POST", &format!("/libretto/{what}"), &body).await.map_err(lib_fail)
}

/// 보낸 줄의 상태를 알림 코드로. 받은 줄은 받은 답으로 가른다: 곁에 둠(리베레토에서도 고친 글이 있음), 고친 글을 받음
/// (`resend`: 고친 글 다시 보내기 화면에서 보냄), 처음 받음. rev 로 가르지 않는다(취소한 보내기도 rev 를 하나 쓴다).
fn lib_did(row: &Value, resend: bool) -> &'static str {
    match text(row, "state") {
        Some("done") if text(row, "answer") == Some("held") => "lib_held",
        Some("done") if resend => "lib_resent",
        Some("done") => "lib_sent",
        Some("retry") => "lib_retry",
        Some("stopped" | "off") => "lib_stopped",
        Some("cancelled") => "lib_cancelled",
        _ => "lib_sending",
    }
}

/// 취소한 뒤 돌아갈 곳: 리베레토 화면(손볼 글)이나 그 보낸 줄 화면(기본). 다른 주소는 받지 않는다.
fn lib_back(form: &Form, sid: &str) -> String {
    use crate::views::libretto::{MODULE, SENT_PREFIX};
    let module = crate::outer::href(MODULE);
    match form.get("back") {
        Some(b) if b == module => module,
        _ => format!("{SENT_PREFIX}{sid}"),
    }
}

/// 리베레토 쓰기의 답. `first` 는 보내기면 노트 번호, 다시 보내기와 취소면 보낸 줄 번호다.
fn lib_answer(fmt: Format, name: &str, first: &str, form: &Form, got: Result<Value, Fail>) -> Response {
    use crate::views::libretto::{SEND_PREFIX, SENT_PREFIX};
    let back = match name {
        "libretto_send" | "libretto_skip" => format!("{SEND_PREFIX}{first}"),
        "libretto_cancel" => lib_back(form, first),
        _ => format!("{SENT_PREFIX}{first}"),
    };
    match (fmt, got) {
        (Format::Html, Ok(row)) => {
            let did = if name == "libretto_skip" { "lib_skipped" } else { lib_did(&row, form.get("resend") == Some("1")) };
            let sid = int(&row, "id").unwrap_or_else(|| first.to_owned());
            see(match (name, did) {
                ("libretto_send", "lib_sent" | "lib_resent" | "lib_held") | ("libretto_skip", _) => {
                    format!("{}{first}?did={did}", crate::views::item::PREFIX)
                }
                ("libretto_cancel", _) => format!("{back}?did={did}"),
                _ => format!("{SENT_PREFIX}{sid}?did={did}"),
            })
        }
        (Format::Html, Err((_, code))) => see(format!("{back}?say={code}")),
        (fmt, Ok(row)) => {
            let did = if name == "libretto_skip" { "lib_skipped" } else { lib_did(&row, form.get("resend") == Some("1")) };
            let sid = int(&row, "id").unwrap_or_default();
            let title = text(&row, "title").unwrap_or("");
            let href = format!("{SENT_PREFIX}{sid}");
            match fmt {
                Format::Json => reply(
                    200,
                    fmt,
                    json_body(&Value::dict([
                        ("ok", Value::Bool(true)),
                        ("did", Value::str(did)),
                        ("text", Value::str(words::did(did, title))),
                        (
                            "send",
                            Value::dict([
                                ("id", Value::str(&sid)),
                                ("state", text(&row, "state").map_or(Value::Null, Value::str)),
                                ("tries", get(&row, "tries").cloned().unwrap_or(Value::Null)),
                                ("answer", text(&row, "answer").map_or(Value::Null, Value::str)),
                                ("url", text(&row, "url").map_or(Value::Null, Value::str)),
                                ("error", text(&row, "error").map_or(Value::Null, Value::str)),
                                ("item_id", get(&row, "item_id").cloned().unwrap_or(Value::Null)),
                                ("href", Value::str(&href)),
                            ]),
                        ),
                    ])),
                ),
                _ => reply(
                    200,
                    fmt,
                    format!(
                        "# {}\n\n- {} | {}: {href}.md\n",
                        words::did(did, title),
                        words::lib_state(text(&row, "state").unwrap_or("")),
                        words::LIBRETTO
                    ),
                ),
            }
        }
        (fmt, Err(e)) => answer(fmt, Err(e)),
    }
}

/// 되돌린 뒤 돌아갈 곳: 봇 화면(`/bots`, `/bots/<이름표>`), 묶음 화면, 지금, 별 판(나누기·고치기·이름 바꾸기를 되돌릴 때),
/// 항목 화면(그 화면에서 별을 고친 것을 되돌릴 때).
fn set_back(form: &Form) -> Option<&str> {
    let b = form.get("back")?;
    let ok = b == crate::views::bots::PATH
        || b == now::PATH
        || b.strip_prefix(crate::views::set::PREFIX).is_some_and(digits)
        || crate::views::bots::actor_of(b).is_some_and(|a| crate::views::bots::href_of(&a) == b)
        || stars::is_board(b)
        || item_back(b).is_some();
    ok.then_some(b)
}

/// 항목 화면 주소(`/items/<번호>`)면 그 번호.
fn item_back(b: &str) -> Option<&str> {
    b.strip_prefix(crate::views::item::PREFIX).filter(|i| digits(i))
}

/// 별 판 주소(나누기·넘기기 뒤에 돌아갈 곳). 이 화면이 만드는 별 판 꼴만 받는다.
fn board_back(form: &Form) -> Option<&str> {
    form.get("back").filter(|b| stars::is_board(b))
}

/// 나누기의 API 거절 가운데 화면이 따로 알리는 것.
const SPLIT_CODES: &[&str] = &["bad_star_name", "nothing_to_split", "not_top_star", "alias_taken", "too_long"];

fn split_fail(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(st, w) if SPLIT_CODES.contains(&w.as_str()) => {
            (*st, SPLIT_CODES.iter().find(|c| **c == w).copied().unwrap_or("api_refused"))
        }
        ApiFail::Refused(400, w) if w.starts_with("invalid_change") => (400, "bad_pick"),
        ApiFail::Refused(403, w) if w == "not_owner" || w == "actor_mismatch" => (403, "not_owner"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        _ => api_fail(e),
    }
}

/// 별 판 쓰기의 주인 이름표와 토큰. 주인 이름표가 설정에 없으면 쓰지 않는다(API 도 주인만 받는다).
fn owner_of(web: &Web, who: &Caller) -> Result<(Value, Option<String>), Fail> {
    match web.cfg.owner.as_deref() {
        Some(o) => Ok((Value::str(o), bearer(who, || web.cfg.owner_token()))),
        None => Err((403, "not_owner")),
    }
}

/// 별 이름 칸(앞뒤 빈칸은 뗀다). 비었거나 100자를 넘으면 bad_star_name 이다. 글자 규칙은 API 가 다시 본다.
fn star_name(v: Option<&str>) -> Result<String, Fail> {
    let n = v.map(str::trim).unwrap_or("");
    if n.is_empty() || n.chars().count() > 100 {
        return Err((400, "bad_star_name"));
    }
    Ok(n.to_owned())
}

/// 나누기 양식의 고른 것을 API 의 `pick` 으로. `g` 는 `type:<틀>`·`tag:<태그>`, `n` 은 노트 번호다. 겹치는 것은 하나로.
fn split_pick(form: &Form) -> Result<Value, Fail> {
    let (mut ids, mut types, mut tags): (Vec<String>, Vec<String>, Vec<String>) = (Vec::new(), Vec::new(), Vec::new());
    let add = |l: &mut Vec<String>, v: &str| {
        if !l.iter().any(|x| x == v) {
            l.push(v.to_owned());
        }
    };
    for (k, v) in &form.0 {
        match (k.as_str(), v.split_once(':')) {
            ("n", _) if digits(v) => add(&mut ids, v),
            ("g", Some(("type", t))) if !t.trim().is_empty() && t.chars().count() <= 100 => add(&mut types, t),
            ("g", Some(("tag", t))) if !t.trim().is_empty() && t.chars().count() <= 100 => add(&mut tags, t),
            ("n" | "g", _) => return Err((400, "bad_pick")),
            _ => {}
        }
    }
    if ids.len() > 2000 || types.len() > 20 || tags.len() > 20 {
        return Err((400, "bad_pick"));
    }
    if ids.is_empty() && types.is_empty() && tags.is_empty() {
        return Err((400, "nothing_picked"));
    }
    let mut out: Vec<(&str, Value)> = Vec::new();
    if !ids.is_empty() {
        out.push(("ids", Value::List(ids.iter().map(|i| num(i)).collect())));
    }
    if !types.is_empty() {
        out.push(("types", Value::List(types.iter().map(Value::str).collect())));
    }
    if !tags.is_empty() {
        out.push(("tags", Value::List(tags.iter().map(Value::str).collect())));
    }
    Ok(dict(out))
}

/// 별 나누기(사람만). 답은 API 의 `{set, moved, made, star, parent}` 그대로다.
async fn star_split(web: &Web, who: &Caller, star: &str, form: &Form) -> Result<Value, Fail> {
    if !digits(star) {
        return Err((404, "not_found"));
    }
    let name = star_name(form.get("name"))?;
    let pick = split_pick(form)?;
    let (actor, b) = owner_of(web, who)?;
    let body = dict(vec![("actor", actor), ("id", num(star)), ("name", Value::Str(name)), ("pick", pick)]);
    web.api.send(b, "POST", "/stars/split", &body).await.map_err(split_fail)
}

/// 나누기 권하기 넘기기(사람만). 답은 API 의 `{star, skip, again, closed, split}` 그대로다.
async fn star_skip(web: &Web, who: &Caller, star: &str) -> Result<Value, Fail> {
    if !digits(star) {
        return Err((404, "not_found"));
    }
    let (actor, b) = owner_of(web, who)?;
    web.api.send(b, "POST", "/stars/skip", &dict(vec![("actor", actor), ("id", num(star))])).await.map_err(split_fail)
}

/// 고치기·이름 바꾸기의 API 거절 가운데 화면이 따로 알리는 것.
const FIX_CODES: &[&str] = &["nothing_to_fix", "same_star", "star_not_live", "same_name", "bad_star_name", "alias_taken", "too_long"];

fn fix_fail(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(st, w) if FIX_CODES.contains(&w.as_str()) => {
            (*st, FIX_CODES.iter().find(|c| **c == w).copied().unwrap_or("api_refused"))
        }
        ApiFail::Refused(400, w) if w.starts_with("invalid_change") => (400, "bad_pick"),
        ApiFail::Refused(403, w) if w == "not_owner" || w == "actor_mismatch" => (403, "not_owner"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        _ => api_fail(e),
    }
}

/// 고치기 양식의 번호 칸(`n` 노트, `s` 별). 겹치면 하나로, 숫자가 아니면 bad_pick, 없으면 nothing_chosen.
fn fix_ids(form: &Form, key: &str, top: usize) -> Result<Vec<String>, Fail> {
    let mut out: Vec<String> = Vec::new();
    for (_, v) in form.0.iter().filter(|(k, _)| k == key) {
        if !digits(v) {
            return Err((400, "bad_pick"));
        }
        if !out.contains(v) {
            out.push(v.clone());
        }
    }
    if out.is_empty() {
        return Err((400, "nothing_chosen"));
    }
    if out.len() > top {
        return Err((400, "bad_pick"));
    }
    Ok(out)
}

/// 떼기인지 옮기기인지(`do`)와 옮길 별(`to`). `do` 가 없으면 `to` 가 있을 때 옮기기다. 옮기기에 `to` 가 없으면 no_target.
fn fix_to(form: &Form) -> Result<Option<String>, Fail> {
    let to = form.get("to").filter(|t| !t.is_empty());
    match (form.get("do"), to) {
        (Some("remove"), _) | (None, None) => Ok(None),
        (Some("move") | None, Some(t)) if digits(t) => Ok(Some(t.to_owned())),
        (Some("move") | None, Some(_)) => Err((400, "bad_pick")),
        (Some("move"), None) => Err((400, "no_target")),
        _ => Err((400, "bad_pick")),
    }
}

/// 별 고치기(사람만). 별 판(`star_fix`)은 그 별과 아래 별에서 노트를, 항목 화면(`star_move`)은 그 항목을 고른 별에서 뗀다.
/// 답은 API 의 `{set, items, removed, added, skipped, from, to}` 그대로다.
async fn star_fix(web: &Web, who: &Caller, first: &str, form: &Form, board: bool) -> Result<Value, Fail> {
    if !digits(first) {
        return Err((404, "not_found"));
    }
    let (items, from) =
        if board { (fix_ids(form, "n", 200)?, vec![first.to_owned()]) } else { (vec![first.to_owned()], fix_ids(form, "s", 20)?) };
    let to = fix_to(form)?;
    let (actor, b) = owner_of(web, who)?;
    let list = |l: &[String]| Value::List(l.iter().map(|i| num(i)).collect());
    let mut body = vec![("actor", actor), ("items", list(&items)), ("from", list(&from)), ("deep", Value::Bool(board))];
    if let Some(t) = &to {
        body.push(("to", num(t)));
    }
    web.api.send(b, "POST", "/stars/fix", &dict(body)).await.map_err(fix_fail)
}

/// 고친 수: 별 판은 고친 항목 수, 항목 화면은 뗀 별 수.
fn fix_count(out: &Value, board: bool) -> usize {
    int(out, if board { "items" } else { "removed" }).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn skipped_of(out: &Value) -> &[Value] {
    match get(out, "skipped") {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

/// 고치기의 답. 화면은 돌아갈 곳(별 판, 항목 화면)으로 가서 알림과 되돌리기를 띄운다. .json·.md 는 결과와 되돌리는 길을 준다.
fn fix_answer(fmt: Format, form: &Form, first: &str, out: &Value, board: bool) -> Response {
    let moved = !matches!(get(out, "to"), None | Some(Value::Null));
    let did = if moved { "star_moved" } else { "star_removed" };
    let set = get(out, "set").and_then(|x| int(x, "id")).unwrap_or_default();
    let n = fix_count(out, board);
    let skipped = skipped_of(out);
    let said = if board { words::fix_done(moved, n, skipped.len()) } else { words::fix_item_done(moved, n) };
    let undo = find("revert_set").path_with(&[&set]);
    match fmt {
        Format::Html => {
            let back =
                if board { board_back(form).unwrap_or(stars::PATH).to_owned() } else { format!("{}{first}", crate::views::item::PREFIX) };
            see(format!("{back}?did={did}&set={set}&moved={n}&skip={}", skipped.len()))
        }
        Format::Json => reply(
            200,
            fmt,
            json_body(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str(did)),
                ("text", Value::str(&said)),
                ("set", get(out, "set").cloned().unwrap_or(Value::Null)),
                ("items", get(out, "items").cloned().unwrap_or(Value::Null)),
                ("removed", get(out, "removed").cloned().unwrap_or(Value::Null)),
                ("added", get(out, "added").cloned().unwrap_or(Value::Null)),
                ("skipped", Value::List(skipped.to_vec())),
                ("from", get(out, "from").cloned().unwrap_or(Value::Null)),
                ("to", get(out, "to").cloned().unwrap_or(Value::Null)),
                (
                    "undo",
                    undo.as_ref().map_or(Value::Null, |p| {
                        Value::dict([("name", Value::str("revert_set")), ("method", Value::str("POST")), ("path", Value::str(p))])
                    }),
                ),
            ])),
        ),
        _ => {
            let mut md = format!("# {said}\n\n- {} #{set}\n", words::SET_TITLE);
            if let Some(p) = undo {
                md.push_str(&format!("- {}: `POST {p}`\n", words::ACT_REVERT_SET));
            }
            for k in skipped {
                md.push_str(&format!(
                    "- {}: #{} {} ({})\n",
                    words::FIX_SKIPPED,
                    int(k, "id").unwrap_or_default(),
                    text(k, "title").unwrap_or(""),
                    text(k, "why").unwrap_or("")
                ));
            }
            reply(200, fmt, md)
        }
    }
}

/// 고치기가 거절되면 고른 것과 옮길 별을 그대로 둔 양식으로 돌아간다.
fn star_fix_again(form: &Form, first: &str, code: &str, board: bool) -> String {
    let (mut to, key) = if board {
        let Some(back) = board_back(form) else { return format!("{}?say={code}", stars::PATH) };
        (format!("{back}?fix=1&say={code}"), "n")
    } else {
        if !digits(first) {
            return format!("{}?say={code}", now::PATH);
        }
        (format!("{}{first}?stars=1&say={code}", crate::views::item::PREFIX), "s")
    };
    for (k, v) in form.0.iter().filter(|(k, _)| k == key).take(200) {
        to.push_str(&format!("&{k}={}", quote_plus(v)));
    }
    if let Some(t) = form.get("to").filter(|t| digits(t)) {
        to.push_str(&format!("&to={t}"));
    }
    to
}

/// 주소 조각과 겹치는 낱말(별 판 아래 길). 별 이름으로 받지 않는다.
const STAR_RESERVED: &[&str] = &["split", "fix", "rename", "merge", "pin"];

/// 별 이름 바꾸기(사람만). 답은 API 의 `{set, star: {id, name, old, parent}}` 그대로다.
async fn star_rename(web: &Web, who: &Caller, star: &str, form: &Form) -> Result<Value, Fail> {
    if !digits(star) {
        return Err((404, "not_found"));
    }
    let name = star_name(form.get("name"))?;
    if STAR_RESERVED.iter().any(|r| r.eq_ignore_ascii_case(&name)) {
        return Err((400, "reserved_name"));
    }
    let (actor, b) = owner_of(web, who)?;
    let body = dict(vec![("actor", actor), ("id", num(star)), ("name", Value::Str(name))]);
    web.api.send(b, "POST", "/stars/rename", &body).await.map_err(fix_fail)
}

/// 합치기의 API 거절을 화면 코드로(고치기와 글이 달라 따로 둔다).
fn merge_fail(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(st, w) => match w.as_str() {
            "same_star" => (*st, "merge_same"),
            "star_not_live" => (*st, "merge_not_live"),
            "into_sub_star" => (*st, "into_sub_star"),
            "no_shelf" => (*st, "merge_no_shelf"),
            "not_owner" | "actor_mismatch" => (403, "not_owner"),
            _ if *st == 404 => (404, "not_found"),
            _ => api_fail(e),
        },
        _ => api_fail(e),
    }
}

/// 별 합치기(사람만). 이 별(`star`)을 고른 별(`into`)에 합친다. 답은 API 의 `{set, from, into, counts, ...}` 그대로다.
async fn star_merge(web: &Web, who: &Caller, star: &str, form: &Form) -> Result<Value, Fail> {
    if !digits(star) {
        return Err((404, "not_found"));
    }
    let into = match form.get("into").filter(|t| !t.is_empty()) {
        None => return Err((400, "merge_no_target")),
        Some(t) if digits(t) => t,
        Some(_) => return Err((400, "bad_pick")),
    };
    let (actor, b) = owner_of(web, who)?;
    let body = dict(vec![("actor", actor), ("from", num(star)), ("into", num(into))]);
    web.api.send(b, "POST", "/stars/merge", &body).await.map_err(merge_fail)
}

/// 합친 뒤의 답. 화면은 합친 별의 판으로 가서 알림과 되돌리기를 띄운다(되돌려도 그 판으로). .json·.md 는 결과와 되돌리는 길.
fn merge_answer(fmt: Format, out: &Value) -> Response {
    let into = get(out, "into").cloned().unwrap_or(Value::Null);
    let name = text(&into, "name").unwrap_or("");
    let parent = get(&into, "parent").and_then(|p| text(p, "name"));
    let old = get(out, "from").and_then(|f| text(f, "name")).unwrap_or("");
    let n = get(out, "counts").and_then(|c| int(c, "notes")).and_then(|n| n.parse().ok()).unwrap_or(0);
    let set = get(out, "set").and_then(|x| int(x, "id")).unwrap_or_default();
    let said = words::merge_done(old, n);
    let undo = find("revert_set").path_with(&[&set]);
    let to = stars::href(name, parent);
    match fmt {
        Format::Html => see(format!("{to}?did=star_merged&set={set}&moved={n}&old={}", quote_plus(old))),
        Format::Json => reply(
            200,
            fmt,
            json_body(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str("star_merged")),
                ("text", Value::str(&said)),
                ("set", get(out, "set").cloned().unwrap_or(Value::Null)),
                ("from", get(out, "from").cloned().unwrap_or(Value::Null)),
                ("into", into.clone()),
                ("counts", get(out, "counts").cloned().unwrap_or(Value::Null)),
                ("pin", get(out, "pin").cloned().unwrap_or(Value::Null)),
                ("skipped", Value::List(skipped_of(out).to_vec())),
                ("href", Value::str(&to)),
                (
                    "undo",
                    undo.as_ref().map_or(Value::Null, |p| {
                        Value::dict([("name", Value::str("revert_set")), ("method", Value::str("POST")), ("path", Value::str(p))])
                    }),
                ),
            ])),
        ),
        _ => {
            let mut md = format!("# {said}\n\n- {} #{set}\n- [{}]({to})\n", words::SET_TITLE, name.replace(['[', ']'], ""));
            if let Some(p) = undo {
                md.push_str(&format!("- {}: `POST {p}`\n", words::ACT_REVERT_SET));
            }
            for k in skipped_of(out) {
                md.push_str(&format!(
                    "- {}: #{} {} ({})\n",
                    words::FIX_SKIPPED,
                    int(k, "id").unwrap_or_default(),
                    text(k, "title").unwrap_or(""),
                    text(k, "why").unwrap_or("")
                ));
            }
            reply(200, fmt, md)
        }
    }
}

/// 합치기가 거절되면 고른 별을 그대로 둔 양식(미리 보기)으로 돌아간다.
fn merge_again(form: &Form, code: &str) -> String {
    let Some(back) = board_back(form) else { return format!("{}?say={code}", stars::PATH) };
    let mut to = format!("{back}?merge=1&say={code}");
    if let Some(i) = form.get("into").filter(|i| digits(i)) {
        to.push_str(&format!("&into={i}"));
    }
    to
}

/// 이름을 바꾼 뒤의 답. 화면은 새 이름의 별 판으로 가서 되돌리기를 띄운다(되돌리면 옛 이름의 판으로).
fn rename_answer(fmt: Format, out: &Value) -> Response {
    let star = get(out, "star").cloned().unwrap_or(Value::Null);
    let name = text(&star, "name").unwrap_or("");
    let old = text(&star, "old").unwrap_or("");
    let parent = get(&star, "parent").and_then(|p| text(p, "name"));
    let set = get(out, "set").and_then(|x| int(x, "id")).unwrap_or_default();
    let said = words::rename_done(name);
    let undo = find("revert_set").path_with(&[&set]);
    match fmt {
        Format::Html => see(format!("{}?did=star_renamed&set={set}&old={}", stars::href(name, parent), quote_plus(old))),
        Format::Json => reply(
            200,
            fmt,
            json_body(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str("star_renamed")),
                ("text", Value::str(&said)),
                ("set", get(out, "set").cloned().unwrap_or(Value::Null)),
                ("star", star.clone()),
                ("href", Value::str(stars::href(name, parent))),
                (
                    "undo",
                    undo.as_ref().map_or(Value::Null, |p| {
                        Value::dict([("name", Value::str("revert_set")), ("method", Value::str("POST")), ("path", Value::str(p))])
                    }),
                ),
            ])),
        ),
        _ => {
            let mut md = format!("# {said}\n\n- {} #{set} | {old}\n", words::SET_TITLE);
            if let Some(p) = undo {
                md.push_str(&format!("- {}: `POST {p}`\n", words::ACT_REVERT_SET));
            }
            reply(200, fmt, md)
        }
    }
}

/// 이름 바꾸기가 거절되면 친 이름을 그대로 둔 양식으로 돌아간다.
fn rename_again(form: &Form, code: &str) -> String {
    let Some(back) = board_back(form) else { return format!("{}?say={code}", stars::PATH) };
    let mut to = format!("{back}?rename=1&say={code}");
    if let Some(n) = form.get("name").filter(|n| !n.trim().is_empty() && n.chars().count() <= 200) {
        to.push_str(&format!("&name={}", quote_plus(n)));
    }
    to
}

/// 나눈 뒤 갈 곳: 큰 별 판에 알림(묶음, 새 아래 별, 옮긴 수). 알림의 되돌리기 단추가 그 묶음을 되돌린다.
fn split_goto(out: &Value) -> Option<String> {
    let big = get(out, "parent").and_then(|p| text(p, "name"))?;
    let set = get(out, "set").and_then(|x| int(x, "id"))?;
    let sub = get(out, "star").and_then(|x| int(x, "id")).unwrap_or_default();
    let moved = int(out, "moved").unwrap_or_default();
    Some(format!("{}?did=split&set={set}&sub={sub}&moved={moved}", stars::href(big, None)))
}

/// 나누기의 답. 화면은 큰 별 판으로, .json·.md 는 결과와 되돌리는 길을 바로 준다.
fn split_answer(fmt: Format, out: &Value) -> Response {
    let set = get(out, "set").and_then(|x| int(x, "id")).unwrap_or_default();
    let sub = get(out, "star").and_then(|x| text(x, "name")).unwrap_or("");
    let moved = int(out, "moved").unwrap_or_default();
    let said = words::split_done(sub, moved.parse().unwrap_or(0));
    let undo = find("revert_set").path_with(&[&set]);
    match fmt {
        Format::Html => see(split_goto(out).unwrap_or_else(|| stars::PATH.to_owned())),
        Format::Json => reply(
            200,
            fmt,
            json_body(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str("split")),
                ("text", Value::str(&said)),
                ("set", get(out, "set").cloned().unwrap_or(Value::Null)),
                ("moved", get(out, "moved").cloned().unwrap_or(Value::Null)),
                ("made", get(out, "made").cloned().unwrap_or(Value::Null)),
                ("star", get(out, "star").cloned().unwrap_or(Value::Null)),
                ("parent", get(out, "parent").cloned().unwrap_or(Value::Null)),
                (
                    "undo",
                    undo.as_ref().map_or(Value::Null, |p| {
                        Value::dict([("name", Value::str("revert_set")), ("method", Value::str("POST")), ("path", Value::str(p))])
                    }),
                ),
            ])),
        ),
        _ => {
            let mut md = format!(
                "# {said}

- {} #{set} | {}
",
                words::SET_TITLE,
                words::split_count(moved.parse().unwrap_or(0))
            );
            if let Some(p) = undo {
                md.push_str(&format!(
                    "- {}: `POST {p}`
",
                    words::ACT_REVERT_SET
                ));
            }
            reply(200, fmt, md)
        }
    }
}

/// 나누기가 거절되면 친 이름과 고른 것을 그대로 둔 양식으로 돌아간다(돌아갈 별 판을 모르면 별자리).
fn split_again(form: &Form, code: &str) -> String {
    let Some(back) = board_back(form) else { return format!("{}?say={code}", stars::PATH) };
    let mut to = format!("{back}?split=1&say={code}");
    if let Some(n) = form.get("name").filter(|n| !n.trim().is_empty()) {
        to.push_str(&format!("&name={}", quote_plus(n)));
    }
    for (k, v) in form.0.iter().filter(|(k, _)| k == "g" || k == "n").take(200) {
        to.push_str(&format!("&{k}={}", quote_plus(v)));
    }
    to
}

/// 넘기기의 답. 화면은 그 별 판으로 돌아가 알림을 띄운다.
fn skip_answer(fmt: Format, form: &Form, out: &Value) -> Response {
    let said = words::did("split_skip", "");
    match fmt {
        Format::Html => see(format!("{}?did=split_skip", board_back(form).unwrap_or(stars::PATH))),
        Format::Json => reply(
            200,
            fmt,
            json_body(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str("split_skip")),
                ("text", Value::str(&said)),
                ("again", get(out, "again").cloned().unwrap_or(Value::Null)),
                ("closed", get(out, "closed").cloned().unwrap_or(Value::Null)),
            ])),
        ),
        _ => reply(
            200,
            fmt,
            format!(
                "# {said}
"
            ),
        ),
    }
}

/// 묶음 되돌리기의 답. 화면은 돌아갈 곳으로, 다 못 돌렸으면 묶음 화면에서 둔 것을 보인다.
fn set_answer(fmt: Format, id: &str, out: &Value, form: &Form) -> Response {
    let kept = match get(out, "kept") {
        Some(Value::List(l)) => l.as_slice(),
        _ => &[],
    };
    let did = if kept.is_empty() { "set_reverted" } else { "set_partly" };
    let n = |k: &str| int(out, k).unwrap_or_else(|| "0".to_owned());
    match fmt {
        Format::Html if kept.is_empty() => see(format!("{}?did={did}", set_back(form).unwrap_or(now::PATH))),
        Format::Html => see(format!("{}{id}?did={did}", crate::views::set::PREFIX)),
        Format::Json => reply(
            200,
            fmt,
            json_body(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str(did)),
                ("text", Value::str(words::did(did, ""))),
                ("set", get(out, "set").cloned().unwrap_or(Value::Null)),
                ("items", get(out, "items").cloned().unwrap_or(Value::Null)),
                ("links", get(out, "links").cloned().unwrap_or(Value::Null)),
                ("kept", Value::List(kept.to_vec())),
            ])),
        ),
        _ => {
            let mut md =
                format!("# {}\n\n- {} #{id} | items {} | links {}\n", words::did(did, ""), words::SET_TITLE, n("items"), n("links"));
            for k in kept {
                md.push_str(&format!(
                    "- {}: #{} {} | {}\n",
                    words::SET_KEPT,
                    int(k, "item_id").unwrap_or_default(),
                    text(k, "title").unwrap_or(""),
                    words::field_word(text(k, "field").unwrap_or(""))
                ));
            }
            reply(200, fmt, md)
        }
    }
}

/// 고치기 양식의 칸을 바꿀 것으로. 지금 값과 같은 칸은 보내지 않는다.
/// `now_body` 는 지금 본문 전부다(쪽으로 나뉘었으면 이어 붙인 것).
fn edit_changes(web: &Web, who: &Caller, item: &Value, now_body: Option<&str>, form: &Form) -> Result<Vec<(&'static str, Value)>, Fail> {
    use crate::views::item::{FIELD_MAX, NOTE_EDIT_MAX, TITLE_MAX, hm, note_like, text_fields};
    let mut out: Vec<(&'static str, Value)> = Vec::new();
    let kind = text(item, "kind").unwrap_or("");
    if let Some(t) = form.get("title") {
        let t = t.trim();
        if t.is_empty() {
            return Err((422, "empty_title"));
        }
        if t.chars().count() > TITLE_MAX {
            return Err((422, "too_long"));
        }
        if Some(t) != text(item, "title") {
            out.push(("title", Value::str(t)));
        }
    }
    if let Some(b) = form.get("body") {
        let b = b.replace("\r\n", "\n");
        if matches!(who, Caller::Bot { .. }) && note_like(item) {
            return Err((403, "bot_note_body"));
        }
        let Some(now_body) = now_body else { return Err((422, "body_long")) };
        if b.chars().count() > NOTE_EDIT_MAX {
            return Err((422, "too_long"));
        }
        if b != now_body {
            out.push(("body", Value::Str(b)));
        }
    }
    if matches!(kind, "task" | "event")
        && let Some(d) = form.get("day")
    {
        let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
        let day = capture::day_field(d, today).map_err(|why| (422, why))?.map(|d| d.to_string());
        if kind == "event" && day.is_none() {
            return Err((422, "event_needs_day"));
        }
        if day.as_deref() != text(item, "day") {
            out.push(("day", day.map_or(Value::Null, Value::Str)));
        }
    }
    if kind == "event" {
        for (k, key) in [("start", "starts_at"), ("end", "ends_at")] {
            let Some(t) = form.get(k) else { continue };
            let at = capture::time_field(t).map_err(|why| (422, why))?.map(|(h, m)| format!("{h:02}:{m:02}"));
            if at.as_deref() != text(item, key).map(hm) {
                out.push((key, at.map_or(Value::Null, Value::Str)));
            }
        }
        if let Some(d) = form.get("end_day") {
            let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
            let end = capture::day_field(d, today).map_err(|why| (422, why))?.map(|d| d.to_string());
            if end.as_deref() != text(item, "end_day") {
                out.push(("end_day", end.map_or(Value::Null, Value::Str)));
            }
        }
        // 끝이 시작보다 앞서면 API 도 거절하지만(invalid_event_range), 고친 뒤의 값으로 먼저 본다
        let after = |k: &str| -> Option<String> {
            match out.iter().find(|(x, _)| *x == k) {
                Some((_, Value::Str(v))) => Some(v.clone()),
                Some(_) => None,
                None => text(item, k).map(|v| if k.ends_with("_at") { hm(v).to_owned() } else { v.to_owned() }),
            }
        };
        let (day, end_day) = (after("day"), after("end_day"));
        let one_day = end_day.is_none() || end_day == day;
        if end_day.zip(day).is_some_and(|(e, d)| e < d)
            || (one_day && after("starts_at").zip(after("ends_at")).is_some_and(|(a, b)| b <= a))
        {
            return Err((422, "bad_range"));
        }
    }
    if matches!(kind, "task" | "event")
        && let Some(r) = form.get("repeat")
    {
        let r = r.trim();
        if r.chars().count() > engram_ics::repeat::TEXT_MAX {
            return Err((422, "too_long"));
        }
        // 글이 지금 규칙을 글로 쓴 것과 같으면 손대지 않는다(뺀 날과 규칙 안의 다른 칸을 지킨다)
        if r != crate::views::item::repeat_text(item) {
            let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
            let start = out
                .iter()
                .find(|(k, _)| *k == "day")
                .map(|(_, v)| if let Value::Str(x) = v { Some(x.clone()) } else { None })
                .unwrap_or_else(|| text(item, "day").map(str::to_owned))
                .unwrap_or_else(|| today.to_string());
            let start = engram_base::date::Date::parse(&start).ok_or((422, "bad_day"))?;
            let rule = engram_ics::repeat::parse(r, start).map_err(|()| (422, "bad_repeat"))?;
            let v = match rule {
                None => Value::Null,
                // 일정의 뺀 날은 옮겨 둔다. 할 일의 반복은 뺀 날이 없다
                Some(rule) if kind == "event" => {
                    let old = get(item, "repeat").map(engram_ics::repeat::skipped).unwrap_or_default();
                    engram_ics::repeat::with_skip(&rule.value(), old).ok_or((422, "bad_repeat"))?
                }
                Some(rule) => rule.value(),
            };
            out.push(("repeat", v));
        }
    }
    if matches!(kind, "task" | "event")
        && let Some(p) = form.get("project")
    {
        let p = p.trim();
        if p.chars().count() > TITLE_MAX {
            return Err((422, "too_long"));
        }
        if p != text(item, "project").unwrap_or("") {
            // 비우면 프로젝트에서 뺀다(빈 글이 아니라 null 이라야 받는다)
            out.push(("project", if p.is_empty() { Value::Null } else { Value::str(p) }));
        }
    }
    // 태그는 띄어쓰기나 쉼표로 나눈 글이다. 비우면 모두 뗀다. 바뀐 것이 있으면 목록 전체를 보낸다
    if let Some(t) = form.get("tags") {
        let tags = tag_list(t)?;
        if tags != list_of(item, "tags") {
            out.push(("tags", Value::List(tags.into_iter().map(Value::Str).collect())));
        }
    }
    // 틀 칸은 지금 있는 글자 칸만 고친다. 비우면 그 칸을 뺀다. 바뀐 것이 있으면 칸 전체를 보낸다(API 가 틀로 다시 본다)
    let known = text_fields(item);
    let mut props = match get(item, "props") {
        Some(Value::Dict(m)) => m.clone(),
        _ => Default::default(),
    };
    let mut touched = false;
    for (k, v) in form.0.iter().filter_map(|(k, v)| k.strip_prefix("f.").map(|k| (k, v))) {
        let Some((_, was)) = known.iter().find(|(n, _)| n == k) else { return Err((422, "bad_field")) };
        let v = v.trim();
        if v.chars().count() > FIELD_MAX {
            return Err((422, "too_long"));
        }
        if v == was {
            continue;
        }
        touched = true;
        if v.is_empty() {
            props.shift_remove(k);
        } else {
            props.insert(k.to_owned(), Value::str(v));
        }
    }
    if touched {
        out.push(("props", Value::Dict(props)));
    }
    heading_follows_title(item, &mut out);
    Ok(out)
}

/// 틀 없는 노트는 본문 첫 줄 `# 제목` 이 제목이다(DB `core.update_item`, 작업일지는 뺀다). 제목과 본문이 같이 오면 DB 는 본문 첫 줄을
/// 따르므로, 제목 칸을 바꾸면서 본문도 고치면 바꾼 제목이 말없이 사라졌다. 제목 칸을 바꿨고 본문 첫 줄이 옛 제목 그대로면 그 줄을
/// 새 제목으로 바꿔 보낸다(새 노트와 같은 규칙: 제목 칸이 이긴다). 본문 첫 줄을 직접 바꿨으면 본문을 따른다(DB 그대로).
fn heading_follows_title(item: &Value, out: &mut [(&'static str, Value)]) {
    let tags = match out.iter().find(|(k, _)| *k == "tags") {
        Some((_, Value::List(l))) => l.iter().filter_map(|t| if let Value::Str(x) = t { Some(x.clone()) } else { None }).collect(),
        _ => list_of(item, "tags"),
    };
    let plain = text(item, "kind") == Some("note") && text(item, "type").unwrap_or("").is_empty() && !tags.iter().any(|t| t == "작업일지");
    let Some(new_title) =
        out.iter().find(|(k, _)| *k == "title").and_then(|(_, v)| if let Value::Str(t) = v { Some(t.clone()) } else { None })
    else {
        return;
    };
    let old_title = text(item, "title").unwrap_or("");
    let Some((_, Value::Str(body))) = out.iter_mut().find(|(k, _)| *k == "body") else { return };
    if !plain || crate::notes_write::title_line(body) != Some(old_title) {
        return;
    }
    let rest = body.find('\n').map_or("", |at| &body[at..]);
    *body = format!("# {new_title}{rest}");
}

async fn edit(web: &Web, who: &Caller, id: &str, form: &Form) -> Result<Done, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let item = web.api.get(b.clone(), format!("/item?id={id}")).await.map_err(api_fail)?;
    let version = int(&item, "version").ok_or((502, "api_broken"))?;
    // 읽은 판이 없거나 다르면 고치지 않는다. 그사이 바뀐 것을 덮지 않게
    match form.get("v") {
        Some(v) if v == version => {}
        Some(_) => return Err((409, "version_conflict")),
        None => return Err((400, "bad_form")),
    }
    // 본문을 고치면 지금 본문 전부와 견준다(다섯 쪽까지 이어 붙인다. 읽는 사이 바뀌면 판이 다르다고 거절한다)
    let now_body = match form.get("body") {
        Some(_) => crate::views::item::full_body(web, b.clone(), id, &item).await.map_err(api_fail)?,
        None => None,
    };
    let changes = edit_changes(web, who, &item, now_body.as_deref(), form)?;
    let page = format!("{}{id}", crate::views::item::PREFIX);
    if changes.is_empty() {
        return Ok(Done {
            did: "unchanged",
            item: id.to_owned(),
            title: text(&item, "title").unwrap_or("").to_owned(),
            status: text(&item, "status").unwrap_or("").to_owned(),
            version,
            undo: None,
            next: None,
            proposal: None,
            goto: Some(format!("{page}?did=unchanged")),
        });
    }
    let whole = changes.iter().any(|(k, _)| *k == "body");
    let (said_by, owner) = said(web, who);
    let mut body = vec![("id", num(id)), ("expected_version", num(&version)), ("changes", dict(changes)), ("said_by", Value::str(said_by))];
    // 화면은 늘 본문 전체를 고친다(이어 붙여 보이는 다섯 쪽 안의 본문만 연다)
    if whole {
        body.push(("whole_body", Value::Bool(true)));
    }
    if let Some(a) = owner {
        body.push(("actor", a));
    }
    let out = web.api.send(b, "PUT", "/item", &dict(body)).await.map_err(|e| match &e {
        ApiFail::Refused(_, w) if w == "invalid_props" || w == "invalid_type" => (422, "bad_field"),
        ApiFail::Refused(_, w) if w == "long_body_cut" => (422, "body_long"),
        ApiFail::Refused(_, w) if w == "unknown_project" => (422, "unknown_project"),
        ApiFail::Refused(_, w) if w == "invalid_event_range" => (422, "bad_range"),
        ApiFail::Refused(_, w) if w.starts_with("invalid_change") => (422, "bad_change"),
        _ => api_fail(e),
    })?;
    let saved = get(&out, "item").cloned().unwrap_or(Value::Null);
    Ok(Done {
        did: "saved",
        item: id.to_owned(),
        title: text(&saved, "title").unwrap_or("").to_owned(),
        status: text(&saved, "status").unwrap_or("").to_owned(),
        version: int(&saved, "version").unwrap_or_default(),
        undo: None,
        next: None,
        proposal: None,
        goto: Some(format!("{page}?did=saved")),
    })
}

/// 고치기 양식이 거절되면 친 글을 그대로 둔 양식을 다시 그린다. 항목을 못 읽으면 보통 거절 페이지다.
/// `notes` 는 넓은 화면 노트 화면의 왼쪽 칸 목록(마지막으로 노트를 연 목록)이다.
async fn edit_again(
    web: &Web,
    who: &Caller,
    id: &str,
    form: &Form,
    status: u16,
    code: &'static str,
    notes: &crate::note_list::Ask,
) -> Response {
    use crate::views::item;
    let draft = item::Draft {
        title: form.get("title").map(str::to_owned),
        body: form.get("body").map(|b| b.replace("\r\n", "\n")),
        day: form.get("day").map(str::to_owned),
        start: form.get("start").map(str::to_owned),
        end: form.get("end").map(str::to_owned),
        end_day: form.get("end_day").map(str::to_owned),
        repeat: form.get("repeat").map(str::to_owned),
        project: form.get("project").map(str::to_owned),
        tags: form.get("tags").map(str::to_owned),
        fields: form.0.iter().filter_map(|(k, v)| k.strip_prefix("f.").map(|k| (k.to_owned(), v.clone()))).collect(),
    };
    let ask = item::Ask { edit: true, ..Default::default() };
    let mut d = item::load(web, who, id, &ask, Some(&draft)).await;
    if d.error.is_none() {
        crate::views::tri::item_page(web, who, &mut d, id, notes).await;
        d.status = status;
        d.toast = Some(crate::doc::Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    } else if let Some(f) = d.fail_mut()
        && digits(id)
    {
        // 양식을 다시 그리지 못했으면(API 가 꺼짐 등) 친 글을 거절 페이지에 남긴다
        let shown = [
            ("title", words::ITEM_TITLE_LABEL, false),
            ("day", words::ITEM_DAY_LABEL, false),
            ("end_day", words::ITEM_END_DAY_LABEL, false),
            ("start", words::ITEM_START_LABEL, false),
            ("end", words::ITEM_END_LABEL, false),
            ("repeat", words::ITEM_REPEAT_LABEL, false),
            ("project", words::ITEM_PROJECT_LABEL, false),
            ("body", words::ITEM_BODY_LABEL, true),
            ("tags", words::ITEM_TAGS_LABEL, false),
        ];
        f.kept = Some(crate::doc::Kept::of(format!("{}{id}", item::PREFIX), &form.0, &shown));
    }
    crate::views::fill_menu(web, who, &mut d).await;
    crate::views::render(web, &d, Format::Html)
}

/// 거절 뒤와 받아들인 뒤 돌아갈 곳: 그 항목 화면, 그 제안 화면, 별 판(나누기 제안)만 받는다.
fn back_of(form: &Form) -> Option<&str> {
    let b = form.get("back")?;
    let ok = [crate::views::item::PREFIX, crate::views::proposal::PREFIX].iter().any(|p| b.strip_prefix(p).is_some_and(digits))
        || stars::is_board(b);
    ok.then_some(b)
}

/// 고르기의 API 거절 가운데 화면이 따로 알리는 것.
const DECIDE_CODES: &[&str] = &[
    "proposal_closed",
    "proposal_stale",
    "text_moved",
    "text_not_found",
    "text_ambiguous",
    "item_closed",
    "too_many_proposals",
    "bad_star_name",
    "nothing_to_split",
    "not_top_star",
    "alias_taken",
    "split_not_due",
    "split_open",
];

fn decide_fail(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(st, w) if DECIDE_CODES.contains(&w.as_str()) => {
            (*st, DECIDE_CODES.iter().find(|c| **c == w).copied().unwrap_or("api_refused"))
        }
        ApiFail::Refused(_, w) if w.starts_with("invalid_change") || w == "invalid_props" || w == "invalid_type" => (422, "bad_change"),
        ApiFail::Refused(403, w) if w == "not_owner" => (403, "not_owner"),
        _ => api_fail(e),
    }
}

/// 태그 칸(띄어 쓴 여럿, 앞의 # 은 뗀다). 겹치는 것은 하나로.
/// 태그 칸의 글. 띄어쓰기와 쉼표로 나누고 앞의 `#` 을 떼며 겹친 것은 하나로 둔다. 수와 길이는 옛 화면보다 조금 넉넉하다.
pub(crate) fn tag_list(v: &str) -> Result<Vec<String>, Fail> {
    use crate::views::item::{TAG_CHARS, TAGS_MAX, TAGS_TEXT_MAX};
    if v.chars().count() > TAGS_TEXT_MAX {
        return Err((422, "too_long"));
    }
    let mut out: Vec<String> = Vec::new();
    for t in v.split(|c: char| c == ',' || c.is_whitespace()).map(|t| t.trim_start_matches('#')).filter(|t| !t.is_empty()) {
        if t.chars().count() > TAG_CHARS {
            return Err((422, "tag_too_long"));
        }
        if !out.iter().any(|x| x == t) {
            out.push(t.to_owned());
        }
    }
    if out.len() > TAGS_MAX {
        return Err((422, "too_many_tags"));
    }
    Ok(out)
}

fn tag_words(v: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in v.split_whitespace().map(|t| t.trim_start_matches('#')).filter(|t| !t.is_empty()) {
        if !out.iter().any(|x| x == t) {
            out.push(t.to_owned());
        }
    }
    out
}

fn list_of(v: &Value, k: &str) -> Vec<String> {
    match get(v, k) {
        Some(Value::List(l)) => l.iter().filter_map(|t| if let Value::Str(x) = t { Some(x.clone()) } else { None }).collect(),
        _ => Vec::new(),
    }
}

/// 「고쳐서」의 `c.<이름>` 칸을 API 의 `change` 로. 제안의 값과 같은 칸은 보내지 않는다. 고친 칸이 없으면 없다.
fn fix_change(web: &Web, p: &Value, form: &Form) -> Result<Option<Value>, Fail> {
    use crate::views::item::{FIELD_MAX, TITLE_MAX};
    use crate::views::proposal::{MEMORY_BODY_MAX, REPLACE_MAX, value_text};
    let empty = Value::Null;
    let kind = text(p, "kind").unwrap_or("");
    let change = get(p, "change").unwrap_or(&empty);
    let it = get(p, "item").unwrap_or(&empty);
    let mut out: Vec<(&str, Value)> = Vec::new();
    let title = |t: &str| -> Result<String, Fail> {
        let t = t.trim();
        if t.is_empty() {
            return Err((422, "empty_title"));
        }
        if t.chars().count() > TITLE_MAX {
            return Err((422, "too_long"));
        }
        Ok(t.to_owned())
    };
    match kind {
        "memory" => {
            if let Some(t) = form.get("c.title") {
                let t = title(t)?;
                if Some(t.as_str()) != text(it, "title") {
                    out.push(("title", Value::Str(t)));
                }
            }
            if let Some(b) = form.get("c.body") {
                let b = b.replace("\r\n", "\n");
                let whole = int(it, "body_chars").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0) <= MEMORY_BODY_MAX;
                if !whole {
                    return Err((422, "body_long"));
                }
                if b.chars().count() > MEMORY_BODY_MAX {
                    return Err((422, "too_long"));
                }
                if b != text(it, "body").unwrap_or("") {
                    out.push(("body", Value::Str(b)));
                }
            }
        }
        "tags" => {
            let add = form.get("c.add").map(tag_words);
            let remove = form.get("c.remove").map(tag_words);
            let (a, r) =
                (add.clone().unwrap_or_else(|| list_of(change, "add")), remove.clone().unwrap_or_else(|| list_of(change, "remove")));
            if a.is_empty() && r.is_empty() {
                return Err((422, "bad_change"));
            }
            if a.iter().chain(&r).any(|t| t.chars().count() > 50) {
                return Err((422, "too_long"));
            }
            if add.is_some() && a != list_of(change, "add") {
                out.push(("add", Value::List(a.iter().map(Value::str).collect())));
            }
            if remove.is_some() && r != list_of(change, "remove") {
                out.push(("remove", Value::List(r.iter().map(Value::str).collect())));
            }
        }
        "split" => {
            if let Some(n) = form.get("c.name") {
                let n = star_name(Some(n))?;
                if Some(n.as_str()) != text(change, "name") {
                    out.push(("name", Value::Str(n)));
                }
            }
        }
        "text" => {
            if let Some(r) = form.get("c.replace") {
                let r = r.replace("\r\n", "\n");
                if r.chars().count() > REPLACE_MAX {
                    return Err((422, "too_long"));
                }
                if Some(r.as_str()) != text(change, "replace") {
                    out.push(("replace", Value::Str(r)));
                }
            }
        }
        _ => {
            let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
            let asked = |k: &str| get(change, k).is_some();
            let mut props: Vec<(String, Value)> = Vec::new();
            for (k, v) in form.0.iter().filter_map(|(k, v)| k.strip_prefix("c.").map(|k| (k, v))) {
                match k {
                    "title" if asked("title") => {
                        let t = title(v)?;
                        if Some(t.as_str()) != text(change, "title") {
                            out.push(("title", Value::Str(t)));
                        }
                    }
                    "day" if asked("day") => {
                        let day = capture::day_field(v, today).map_err(|why| (422, why))?.map(|d| d.to_string());
                        if day.as_deref() != text(change, "day") {
                            out.push(("day", day.map_or(Value::Null, Value::Str)));
                        }
                    }
                    "starts_at" if asked("starts_at") => {
                        let at = capture::time_field(v).map_err(|why| (422, why))?.map(|(h, m)| format!("{h:02}:{m:02}"));
                        if at.as_deref() != text(change, "starts_at").map(crate::views::item::hm) {
                            out.push(("starts_at", at.map_or(Value::Null, Value::Str)));
                        }
                    }
                    _ => {
                        let Some(pk) = k.strip_prefix("props.") else { return Err((422, "bad_field")) };
                        let Some(was) = get(change, "props").and_then(|ps| get(ps, pk)) else { return Err((422, "bad_field")) };
                        let v = v.trim();
                        if v.chars().count() > FIELD_MAX {
                            return Err((422, "too_long"));
                        }
                        if v != value_text(Some(was)) {
                            props.push((pk.to_owned(), if v.is_empty() { Value::Null } else { Value::str(v) }));
                        }
                    }
                }
            }
            if !props.is_empty() {
                // 바꾸지 않은 틀 칸은 제안의 값 그대로 함께 보낸다(API 가 제안의 change 에 고친 칸을 덮는다)
                let mut all = match get(change, "props") {
                    Some(Value::Dict(m)) => m.clone(),
                    _ => Default::default(),
                };
                all.extend(props);
                out.push(("props", Value::Dict(all)));
            }
        }
    }
    Ok((!out.is_empty()).then(|| dict(out)))
}

/// 제안 고르기(사람만). `what` 은 accept, reject, later.
async fn decide(web: &Web, who: &Caller, id: &str, what: &'static str, form: &Form) -> Result<Done, Fail> {
    if !digits(id) {
        return Err((404, "not_found"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let p = web.api.get(b.clone(), format!("/proposal?id={id}")).await.map_err(api_fail)?;
    let it = get(&p, "item").cloned().unwrap_or(Value::Null);
    let item_id = int(&it, "id").ok_or((502, "api_broken"))?;
    let (_, owner) = said(web, who);
    let mut body = vec![("id", num(id))];
    if let Some(a) = owner {
        body.push(("actor", a));
    }
    let v = form.get("v").filter(|v| digits(v));
    let split = text(&p, "kind") == Some("split");
    match what {
        // 나누기 제안은 별의 판을 보지 않는다(그사이 늘어난 노트는 고른 묶음에 맞으면 함께 간다)
        "accept" if split => {
            if let Some(c) = fix_change(web, &p, form)? {
                body.push(("change", c));
            }
        }
        "accept" => {
            // 사람이 본 판이 없으면 받아들이지 않는다(그사이 바뀐 것을 덮지 않게)
            body.push(("version", num(v.ok_or((400, "bad_form"))?)));
            if let Some(c) = fix_change(web, &p, form)? {
                body.push(("change", c));
            }
        }
        // 기억을 그대로 두면 그 기억을 휴지통에 넣는다. 본 판이 있으면 그 판으로만
        "reject" => {
            if let Some(v) = v {
                body.push(("version", num(v)));
            }
        }
        _ => {}
    }
    let out = web.api.send(b, "POST", &format!("/proposals/{what}"), &dict(body)).await.map_err(decide_fail)?;
    let did = match what {
        "accept" => "accepted",
        "reject" => "rejected",
        _ => "later",
    };
    let saved = get(&out, "item").unwrap_or(&it);
    // 항목 여백·별 판에서 골랐으면 그리로 돌아간다. 제안 화면에서 골랐으면 지금 선(다음 제안)으로 간다.
    // 나누기를 받아들였으면 어디서 골랐든 큰 별 판으로 가서 되돌리기를 띄운다
    let goto = match get(&out, "split").and_then(split_goto) {
        Some(to) if split && what == "accept" => Some(to),
        _ => back_of(form).filter(|b| b.starts_with(crate::views::item::PREFIX) || stars::is_board(b)).map(|b| format!("{b}?did={did}")),
    };
    Ok(Done {
        did,
        item: item_id,
        title: text(saved, "title").unwrap_or("").to_owned(),
        status: text(saved, "status").unwrap_or("").to_owned(),
        version: int(saved, "version").unwrap_or_default(),
        undo: None,
        next: None,
        proposal: Some(id.to_owned()),
        goto,
    })
}

/// 봇이 항목 하나에 제안을 남긴다. 기억 제안은 적기(`기억 …`)가 만든다.
async fn propose(web: &Web, who: &Caller, form: &Form) -> Result<Done, Fail> {
    let item = form.get("item_id").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
    let kind = form.get("kind").filter(|k| ["tags", "text", "change", "split"].contains(k)).ok_or((400, "bad_form"))?;
    let change = match form.get("change").map(json::loads) {
        Some(Ok(v @ Value::Dict(_))) => v,
        _ => return Err((400, "bad_form")),
    };
    let key = match form.get("key") {
        Some(k) if (8..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric()) => k.to_owned(),
        Some(k) if !k.is_empty() => return Err((400, "bad_form")),
        _ => engram_cli::ids::uuid4().replace('-', ""),
    };
    let mut body =
        vec![("item_id", num(item)), ("kind", Value::str(kind)), ("change", change), ("source_key", Value::str(format!("web:{key}")))];
    if let Some(w) = form.get("why").map(str::trim).filter(|w| !w.is_empty()) {
        if w.chars().count() > 500 {
            return Err((422, "too_long"));
        }
        body.push(("why", Value::str(w)));
    }
    let out = web.api.send(bearer(who, || web.cfg.owner_token()), "POST", "/proposals", &dict(body)).await.map_err(|e| match &e {
        ApiFail::Refused(409, w) if w == "source_key_reused" => (409, "key_reused"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        _ => decide_fail(e),
    })?;
    let pid = int(&out, "id").ok_or((502, "api_broken"))?;
    Ok(Done {
        did: "proposed",
        item: item.to_owned(),
        title: String::new(),
        status: text(&out, "status").unwrap_or("open").to_owned(),
        version: String::new(),
        undo: None,
        next: None,
        proposal: Some(pid),
        goto: None,
    })
}

/// 「고쳐서」가 거절되면 친 글을 그대로 둔 양식을 다시 그린다.
async fn fix_again(web: &Web, who: &Caller, id: &str, draft: &[(String, String)], status: u16, code: &'static str) -> Response {
    use crate::views::proposal;
    let ask = proposal::Ask { edit: true, say: None };
    let mut d = proposal::load(web, who, id, &ask, Some(draft)).await;
    if d.error.is_none() {
        crate::views::tri::proposal_page(web, who, &mut d, id).await;
        d.status = status;
        d.toast = Some(crate::doc::Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    }
    crate::views::fill_menu(web, who, &mut d).await;
    crate::views::render(web, &d, Format::Html)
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
    answer_to(fmt, got, now::PATH)
}

/// `back` 은 화면 양식이 돌아갈 곳(지금, 할 일 다 보기, 항목 화면)이다. 알림은 그 화면이 띄운다.
fn answer_to(fmt: Format, got: Result<Done, Fail>, back: &str) -> Response {
    match (fmt, got) {
        (Format::Html, Ok(Done { goto: Some(to), .. })) => see(to),
        (fmt, Ok(Done { goto: Some(to), did: "find", .. })) => match fmt {
            Format::Json => reply(
                200,
                fmt,
                json_body(&Value::dict([("ok", Value::Bool(true)), ("did", Value::str("find")), ("goto", Value::str(&to))])),
            ),
            _ => reply(200, fmt, format!("- find: `GET {to}`\n")),
        },
        (Format::Html, Ok(d)) => {
            let sep = if back.contains('?') { '&' } else { '?' };
            let mut to = format!("{back}{sep}did={}&item={}", d.did, d.item);
            if let Some(u) = &d.undo {
                to.push_str(&format!("&change={}", quote_plus(u)));
            }
            see(to)
        }
        (Format::Html, Err((_, code))) => see(format!("{back}{}say={code}", if back.contains('?') { '&' } else { '?' })),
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
                        (
                            "proposal",
                            d.proposal.as_ref().map_or(Value::Null, |p| {
                                Value::dict([("id", Value::str(p)), ("href", Value::str(format!("{}{p}", crate::views::proposal::PREFIX)))])
                            }),
                        ),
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
                    if let Some(p) = &d.proposal {
                        md.push_str(&format!("- {}: {}{p}\n", words::PROPOSAL_TITLE, crate::views::proposal::PREFIX));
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
/// 판(`v`)을 들고 온 양식은 같은 양식이 다시 오면(두 번 누름) 다시 하지 않고 첫째의 답을 준다. 둘째를 그대로 하면
/// 판이 어긋나 「다른 곳에서 먼저 바뀌었다」나 「이미 끝냈다」가 떠서, 제 첫 저장이 된 것을 거절로 보이게 했다.
async fn twice<F, W>(web: &Web, who: &Caller, action: &Action, path: &str, form: &Form, work: W) -> Result<Done, Fail>
where
    W: Fn() -> F,
    F: std::future::Future<Output = Result<Done, Fail>>,
{
    match crate::once::same_form(who, action.name, path, &form.0) {
        Some(k) => web.once.again(&k, (409, "form_busy"), work).await,
        None => work().await,
    }
}

/// 별 고치기(옮기기와 떼기, 이름 바꾸기, 나누기, 합치기). 같은 양식을 두 번 누르면 둘째는 늘 빈 일이라(이미 옮겼고, 이름이 같고,
/// 나눌 노트가 없고, 합친 별은 보관됐다) 다시 하지 않고 첫째의 답(알림과 묶음 되돌리기)을 준다. 둘째를 그대로 하면
/// 「보관한 별과는 합치지 않습니다」처럼 제 첫째가 된 것을 거절로 보였다.
async fn star_once<F, W>(web: &Web, who: &Caller, action: &Action, path: &str, form: &Form, work: W) -> Result<Value, Fail>
where
    W: Fn() -> F,
    F: std::future::Future<Output = Result<Value, Fail>>,
{
    let k = crate::once::same_exact(who, action.name, path, &form.0);
    web.once.again(&k, (409, "form_busy"), work).await
}

pub async fn run(web: &Web, who: &Caller, action: &'static Action, path: &str, req: Request, fmt: Format) -> Response {
    let Some(vals) = params(action.path, path) else { return answer(fmt, Err((404, "not_found"))) };
    // 영수증은 파일이라 본문을 따로 읽는다(multipart, 한도가 크다)
    if action.name == "ledger_receipt" {
        return crate::ledger_write::receipt(web, who, action, &vals, req, fmt).await;
    }
    if matches!(action.name, "file_add" | "item_file") {
        return crate::notes_write::upload(web, who, action, &vals, req, fmt).await;
    }
    if action.name == "note_import" {
        return crate::note_import::run(web, who, req, fmt).await;
    }
    let max = match action.name {
        "edit" | "note_new" | "type_body" => EDIT_BODY_MAX,
        "ms_save" => MS_BODY_MAX,
        // 작업일지(1만 자)와 요약(2천 자) 글
        "project_log" | "project_set" => crate::project_write::LOG_MAX * 9 + 8 * 1024,
        // 메모(2천 자) 글
        "who_set" => crate::views::people::MEMO_MAX * 9 + 8 * 1024,
        _ => BODY_MAX,
    };
    // 고치기가 거절되어 양식을 다시 그릴 때 노트 화면 왼쪽 칸의 목록(쿠키)
    let notes = (action.name == "edit").then(|| crate::views::note_list::side_ask(&[], req.headers()));
    let form = match read_form(req, max).await {
        Ok(f) => f,
        Err(e) => return answer(fmt, Err(e)),
    };
    let first = vals.first().map_or("", String::as_str);
    let got = match action.name {
        "edit" => {
            match twice(web, who, action, path, &form, || edit(web, who, first, &form)).await {
                // 화면 양식은 친 글을 잃지 않게 양식을 다시 그린다
                Err((status, code)) if fmt == Format::Html => {
                    return edit_again(web, who, first, &form, status, code, &notes.unwrap_or_default()).await;
                }
                got => got,
            }
        }
        // 식단 표의 적기 칸(칸 kind=meal)은 식단 표로 돌아간다
        "write" if form.get("kind") == Some("meal") => return answer_to(fmt, write_meal(web, who, &form).await, crate::views::meals::PATH),
        // 일정 화면의 고른 날에 넣기(칸 day)는 그 화면으로 돌아간다
        "write" if form.get("day").is_some() => return answer_to(fmt, write_on_day(web, who, &form).await, &task_back(&form)),
        "write" => {
            let got = write_line(web, who, &form).await;
            // 프로젝트 화면과 사람(장소) 화면의 입력 칸은 그 화면으로 돌아간다
            match (form.get("project").filter(|p| digits(p)), form.get("with").filter(|w| digits(w))) {
                (Some(p), _) => return answer_to(fmt, got, &crate::views::projects::page_href(p)),
                (None, Some(w)) => return answer_to(fmt, got, &crate::views::people::page_href(w)),
                (None, None) => got,
            }
        }
        "task_done" | "task_drop" | "task_reopen" | "item_trash" | "item_restore" => {
            let got = twice(web, who, action, path, &form, || async {
                match action.name {
                    "task_done" => set_task(web, who, first, "done", &form).await,
                    "task_drop" => set_task(web, who, first, "cancelled", &form).await,
                    "task_reopen" => reopen(web, who, first, &form).await,
                    "item_trash" => trash(web, who, first, "cancelled", &form).await,
                    _ => trash(web, who, first, "active", &form).await,
                }
            })
            .await;
            return answer_to(fmt, got, &task_back(&form));
        }
        "link_add" => return answer_to(fmt, link_add(web, who, first, &form).await, &task_back(&form)),
        "link_remove" => {
            let link = vals.get(1).map_or("", String::as_str);
            return answer_to(fmt, link_remove(web, who, first, link).await, &task_back(&form));
        }
        // 주소가 그 변경의 판을 가리킨다. 같은 주소가 다시 오면(두 번 누름) 다시 하지 않고 첫째의 답을 준다
        "revert_change" => {
            let k = crate::once::same_path(who, action.name, path);
            let got = web.once.again(&k, (409, "form_busy"), || revert(web, who, first)).await;
            return answer_to(fmt, got, &task_back(&form));
        }
        // 반복 일정의 한 회차. 제외하면 그 날 없이, 복원하면 그 날을 연 채로, 거절되면 연 회차로 돌아간다
        "event_skip" | "event_unskip" | "event_detach" => {
            let day = vals.get(1).map_or("", String::as_str);
            let page = format!("{}{first}", crate::views::item::PREFIX);
            let got = match action.name {
                "event_skip" => event_skip(web, who, first, day).await,
                "event_unskip" => event_unskip(web, who, first, day).await,
                _ => event_detach(web, who, first, day).await,
            };
            // 돌아갈 주소에는 읽은 값만 넣는다(번호와 날이 아니면 지금 화면, 날이 없으면 항목 화면)
            let back = match (&got, action.name, crate::events::day(day)) {
                _ if !digits(first) => now::PATH.to_owned(),
                (_, _, None) | (Err(_), "event_unskip", _) => page,
                (Ok(_), "event_skip", Some(d)) => format!("{page}?day={d}"),
                (Ok(_), _, Some(d)) => format!("{page}?on={d}&day={d}"),
                (Err(_), _, Some(d)) => format!("{page}?on={d}"),
            };
            return answer_to(fmt, got, &back);
        }
        "task_attach" => return answer_to(fmt, task_attach(web, who, first, &form).await, &task_back(&form)),
        "accept" | "reject" | "later" => match decide(web, who, first, action.name, &form).await {
            Err((status, code)) if fmt == Format::Html => {
                let draft: Vec<(String, String)> = form.0.iter().filter(|(k, _)| k.starts_with("c.")).cloned().collect();
                if !draft.is_empty() {
                    return fix_again(web, who, first, &draft, status, code).await;
                }
                return see(format!("{}?say={code}", back_of(&form).unwrap_or(now::PATH)));
            }
            got => got,
        },
        "propose" => propose(web, who, &form).await,
        "module" => return door_answer(fmt, first, door_back(&form), door_set(web, who, first, &form).await),
        "libretto_send" => return lib_answer(fmt, action.name, first, &form, libretto_send(web, who, first, &form).await),
        "libretto_skip" => return lib_answer(fmt, action.name, first, &form, libretto_skip(web, who, first, &form).await),
        "libretto_again" => return lib_answer(fmt, action.name, first, &form, libretto_row(web, who, first, "again").await),
        "libretto_cancel" => return lib_answer(fmt, action.name, first, &form, libretto_row(web, who, first, "cancel").await),
        "star_split" => match star_once(web, who, action, path, &form, || star_split(web, who, first, &form)).await {
            Ok(out) => return split_answer(fmt, &out),
            Err((_, code)) if fmt == Format::Html => return see(split_again(&form, code)),
            Err(e) => Err(e),
        },
        "star_skip" => match star_skip(web, who, first).await {
            Ok(out) => return skip_answer(fmt, &form, &out),
            Err((_, code)) if fmt == Format::Html => return see(format!("{}?say={code}", board_back(&form).unwrap_or(stars::PATH))),
            Err(e) => Err(e),
        },
        "star_fix" | "star_move" => {
            let board = action.name == "star_fix";
            match star_once(web, who, action, path, &form, || star_fix(web, who, first, &form, board)).await {
                Ok(out) => return fix_answer(fmt, &form, first, &out, board),
                Err((_, code)) if fmt == Format::Html => return see(star_fix_again(&form, first, code, board)),
                Err(e) => Err(e),
            }
        }
        "star_rename" => match star_once(web, who, action, path, &form, || star_rename(web, who, first, &form)).await {
            Ok(out) => return rename_answer(fmt, &out),
            Err((_, code)) if fmt == Format::Html => return see(rename_again(&form, code)),
            Err(e) => Err(e),
        },
        "star_merge" => match star_once(web, who, action, path, &form, || star_merge(web, who, first, &form)).await {
            Ok(out) => return merge_answer(fmt, &out),
            Err((_, code)) if fmt == Format::Html => return see(merge_again(&form, code)),
            Err(e) => Err(e),
        },
        "revert_set" => match revert_set(web, who, first).await {
            Ok(out) => return set_answer(fmt, first, &out, &form),
            Err((_, code)) if fmt == Format::Html => {
                let back = set_back(&form).map_or_else(|| format!("{}{first}", crate::views::set::PREFIX), str::to_owned);
                return see(format!("{back}?say={code}"));
            }
            Err(e) => Err(e),
        },
        n if n.starts_with("ledger_") => return crate::ledger_write::run(web, who, action, &vals, &form.0, fmt).await,
        n if n.starts_with("memory_") => return crate::memory_write::run(web, who, action, &vals, &form.0, fmt).await,
        n if n.starts_with("ms_") => return crate::ms_write::run(web, who, action, &vals, &form.0, fmt).await,
        n if crate::note_types::WRITES.contains(&n) => return crate::note_types::run(web, who, action, &form.0, fmt).await,
        n if crate::routines::WRITES.contains(&n) => return crate::routines::run(web, who, action, &form.0, fmt).await,
        n if crate::project_write::WRITES.contains(&n) => {
            return crate::project_write::run(web, who, action, vals.first().map(String::as_str), &form.0, fmt).await;
        }
        n if crate::people_write::WRITES.contains(&n) => {
            return crate::people_write::run(web, who, action, vals.first().map(String::as_str), &form.0, fmt).await;
        }
        "note_new" | "version_restore" | "tag_change" | "tag_undo" => {
            return crate::notes_write::run(web, who, action, &vals, &form.0, fmt).await;
        }
        _ => Err((501, "not_built")),
    };
    answer(fmt, got)
}
