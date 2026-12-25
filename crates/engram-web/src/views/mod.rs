//! 화면들. 화면 하나는 주소 셋(`/x`, `/x.md`, `/x.json`)에 같은 처리기로 걸리고, `Doc` 하나를 만들어 형식에 맞게 그린다.

pub mod bots;
pub mod find;
pub mod item;
pub mod now;
pub mod proposal;
pub mod set;

use std::sync::Arc;

use axum::Extension;
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{CONTENT_TYPE, VARY};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Redirect, Response};
use axum::routing::get;

use crate::Web;
use crate::actions::Action;
use crate::doc::{Doc, to_json, to_md};
use crate::format::Format;
use crate::guard::Caller;
use crate::parts;
use crate::words;

pub fn render(web: &Web, d: &Doc, fmt: Format) -> Response {
    let body = match fmt {
        Format::Html => parts::page(web, d).into_string(),
        Format::Md => to_md(d, &web.cfg.tz_name),
        Format::Json => to_json(d, &web.cfg.tz_name),
    };
    Response::builder()
        .status(StatusCode::from_u16(d.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(CONTENT_TYPE, fmt.content_type())
        .header(VARY, "Accept")
        .body(Body::from(body))
        .unwrap()
}

fn old_link(web: &Web) -> Option<(String, String)> {
    web.cfg.old_url.as_ref().map(|u| (words::USE_OLD.to_owned(), u.clone()))
}

/// 거절 페이지(문 앞 검사, 동작 검사, API 실패). 형식은 요청을 따른다.
pub fn refuse(web: &Web, path: &str, headers: &HeaderMap, code: u16, why: &'static str) -> Response {
    let fmt = Format::pick(path, headers).0;
    let link = match why {
        "device_read_only" | "not_built" => old_link(web),
        _ => None,
    };
    render(web, &Doc::fail(code, why, link), fmt)
}

/// 처리기가 아직 없는 동작. 검사는 모두 지난 뒤다.
pub fn not_built(web: &Web, action: &'static Action, fmt: Format) -> Response {
    let mut d = Doc::fail(501, "not_built", old_link(web));
    d.title = format!("{} | {}", words::NOT_BUILT_TITLE, action.label);
    render(web, &d, fmt)
}

async fn root() -> Redirect {
    Redirect::to("/now")
}

async fn llms() -> Response {
    Response::builder().header(CONTENT_TYPE, "text/plain; charset=utf-8").body(Body::from(words::llms_txt())).unwrap()
}

async fn missing(State(web): State<Arc<Web>>, req: Request) -> Response {
    refuse(&web, req.uri().path(), req.headers(), 404, "not_found")
}

async fn now_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let flash = now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") };
    let mut d = now::load(&web, &who, &flash).await;
    item::link_rows(&mut d);
    render(&web, &d, fmt)
}

async fn find_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let q = query.get("q").and_then(|v| v.first()).map_or("", String::as_str);
    let mut d = find::load(&web, &who, q).await;
    item::link_rows(&mut d);
    render(&web, &d, fmt)
}

async fn item_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = item::id_of(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = item::Ask { edit: one("edit") == Some("1"), did: one("did"), say: one("say") };
    let d = item::load(&web, &who, id, &ask, None).await;
    render(&web, &d, fmt)
}

async fn proposal_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = proposal::id_of(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = proposal::Ask { edit: one("edit") == Some("1"), say: one("say") };
    let d = proposal::load(&web, &who, id, &ask, None).await;
    render(&web, &d, fmt)
}

async fn bots_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let actor = if path.starts_with(bots::PREFIX) {
        match bots::actor_of(&path) {
            Some(a) => Some(a),
            None => return refuse(&web, &path, req.headers(), 404, "not_found"),
        }
    } else {
        None
    };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = bots::Ask { did: one("did"), say: one("say") };
    let d = bots::load(&web, &who, actor.as_deref(), &ask).await;
    render(&web, &d, fmt)
}

async fn set_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = set::id_of(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = set::Ask { did: one("did"), say: one("say") };
    let d = set::load(&web, &who, id, &ask).await;
    render(&web, &d, fmt)
}

/// 입력 칸의 한 줄 풀이(htmx 가 칸 아래에 넣는 조각). .json 으로 물으면 풀이를 JSON 으로 준다.
async fn say_part(req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let text = query.get("text").and_then(|v| v.first()).map_or("", String::as_str);
    let line = crate::capture::parse(text);
    let (ctype, body) = match fmt {
        Format::Json => (Format::Json.content_type(), crate::capture::to_json(&line)),
        _ => ("text/html; charset=utf-8", parts::say(&line).into_string()),
    };
    Response::builder().header(CONTENT_TYPE, ctype).header(VARY, "Accept").body(Body::from(body)).unwrap()
}

pub fn routes() -> Router<Arc<Web>> {
    Router::new()
        .route("/", get(root))
        .route("/llms.txt", get(llms))
        .route("/now", get(now_page))
        .route("/now.md", get(now_page))
        .route("/now.json", get(now_page))
        .route("/say", get(say_part))
        .route("/find", get(find_page))
        .route("/find.md", get(find_page))
        .route("/find.json", get(find_page))
        .route("/say.json", get(say_part))
        // 항목 하나. `/items/7.md` 도 같은 자리에 걸린다(끝말은 처리기가 가른다). 저장(POST)은 동작 표가 단다
        .route("/items/{id}", get(item_page))
        // 제안 하나. 고르기(POST …/accept 등)는 동작 표가 단다
        .route("/proposals/{id}", get(proposal_page))
        // 봇과 봇 묶음. 묶음 되돌리기(POST …/revert)는 동작 표가 단다
        .route("/bots", get(bots_page))
        .route("/bots.md", get(bots_page))
        .route("/bots.json", get(bots_page))
        .route("/bots/{bot}", get(bots_page))
        .route("/sets/{id}", get(set_page))
        .route("/assets/{*name}", get(crate::assets::serve))
        .fallback(missing)
}
