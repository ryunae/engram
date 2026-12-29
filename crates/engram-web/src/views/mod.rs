//! 화면들. 화면 하나는 주소 셋(`/x`, `/x.md`, `/x.json`)에 같은 처리기로 걸리고, `Doc` 하나를 만들어 형식에 맞게 그린다.

pub mod bots;
pub mod events;
pub mod find;
pub mod inbox;
pub mod item;
pub mod ledger;
pub mod libretto;
pub mod meals;
pub mod media;
pub mod memory;
pub mod modules;
pub mod ms;
pub mod note_list;
pub mod notes;
pub mod now;
pub mod old;
pub mod pair;
pub mod people;
pub mod projects;
pub mod proposal;
pub mod review;
pub mod rondo;
pub mod set;
pub mod stars;
pub mod tasks;
pub mod tri;

use std::sync::Arc;

use axum::Extension;
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{CONTENT_TYPE, RETRY_AFTER, VARY};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;

use crate::Web;
use crate::actions::Action;
use crate::doc::{Block, Doc, FailKind, Go, Tab, to_json, to_md};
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
    let mut r = Response::builder()
        .status(StatusCode::from_u16(d.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(CONTENT_TYPE, fmt.content_type())
        .header(VARY, "Accept");
    // API 에 닿지 않을 때 봇에게도 언제 다시 물을지 알린다
    if let Some(secs) = d.retry() {
        r = r.header(RETRY_AFTER, secs);
    }
    r.body(Body::from(body)).unwrap()
}

/// API 에 닿지 않은 화면이 다시 열어 보는 간격(초).
pub const RETRY_SECS: u32 = 15;

/// 새 화면의 주소. 이 밖의 없는 주소는 옛 화면에 있을 수 있다.
const NEW_PATHS: &[&str] = &[
    "/now",
    "/tasks",
    "/events",
    "/find",
    "/items/",
    "/proposals/",
    "/projects",
    "/people",
    "/bots",
    "/sets/",
    "/about",
    "/memory",
    "/notes/new",
    "/notes/import",
    "/tags",
    "/types",
    "/modules",
    "/write",
    "/pair",
    "/say",
    "/assets/",
    "/llms.txt",
    "/img/",
    "/file/",
    "/open",
    "/old",
    "/seen",
    "/calendar.ics",
    "/manifest.webmanifest",
    "/apple-touch-icon",
    "/favicon.ico",
    "/sw.js",
];

/// 거절 페이지(화면 31)에 이 주소에서 갈 곳을 더한다. `get` 은 화면 읽기라 다시 열어 볼 수 있다.
fn fail_go(web: &Web, d: &mut Doc, path: &str, query: Option<&str>, get: bool) {
    let seats = web.seats.on();
    let old = web.cfg.old_url.as_deref().map(|o| o.trim_end_matches('/').to_owned());
    let Some(f) = d.fail_mut() else { return };
    let at = match query {
        Some(q) if !q.is_empty() => format!("{path}?{q}"),
        _ => path.to_owned(),
    };
    match f.kind {
        FailKind::Down if get => {
            f.retry = Some(RETRY_SECS);
            f.add(Go::Retry, at, true);
        }
        FailKind::Lock if f.code == "device_read_only" && seats => f.add(Go::Seat, crate::seat::PATH.to_owned(), true),
        FailKind::Missing => {
            // 옛 화면의 항목 주소(/item/7)는 새 화면의 항목 화면으로, 새 화면에 없는 그 밖의 주소는 옛 화면에 있을 수 있다
            if let Some(id) = path.strip_prefix("/item/").filter(|id| item::digits(id)) {
                f.add(Go::NewItem, format!("{}{id}", item::PREFIX), true);
            } else if let Some(o) = old.filter(|_| !NEW_PATHS.iter().any(|p| path.starts_with(p.trim_end_matches('/')))) {
                f.add(Go::Old, format!("{o}{at}"), false);
            }
        }
        _ => {}
    }
}

/// 화면 읽기의 답. 거절 페이지면 갈 곳과 다시 열기를 더한다. HTML 한 쪽 전체면 메뉴의 바깥 모듈 칸과 장애 띠를 읽는다
/// (htmx 다시 읽기는 본문만 바꾸니 묻지 않는다). 장애 띠는 거절 페이지에도 그린다(API 가 꺼졌을 때 무엇이 멈췄는지 보인다).
async fn show(web: &Web, who: &Caller, headers: &HeaderMap, mut d: Doc, uri: &Uri, fmt: Format) -> Response {
    fail_go(web, &mut d, uri.path(), uri.query(), true);
    if fmt == Format::Html && !partial(headers) {
        fill_menu(web, who, &mut d).await;
        d.band = crate::band::lines(web, who).await;
    }
    render(web, &d, fmt)
}

/// htmx 가 보낸 다시 읽기(`HX-Request: true`).
fn partial(h: &HeaderMap) -> bool {
    h.get("hx-request").is_some_and(|v| v == "true")
}

/// 메뉴의 바깥 모듈 칸(켜진 모듈만). 이미 읽은 화면(연결, 모듈 화면)과 거절 페이지는 다시 묻지 않는다.
/// 받는 문이 있는 모듈이 설정에 없거나 봇이면 API 를 부르지 않는다(`outer::menu`).
pub async fn fill_menu(web: &Web, who: &Caller, d: &mut Doc) {
    if d.mods.is_none() && d.error.is_none() && d.path.is_some() {
        d.mods = Some(crate::outer::menu(web, who).await);
    }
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
    let mut d = Doc::fail(code, why, link);
    fail_go(web, &mut d, path, None, false);
    render(web, &d, fmt)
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

/// 제안 목록 화면은 따로 없다. 열린 제안은 「지금」의 「나를 기다리는 것」에 있으니 주소창에서 `/proposals` 를 열면
/// 그리로 보낸다(같은 주소의 POST 는 봇이 제안을 남기는 길이라 동작 표가 단다). `.md`·`.json` 은 「지금」의 같은 형식으로.
async fn proposals_list(req: Request) -> Redirect {
    match Format::pick(req.uri().path(), req.headers()).0 {
        Format::Html => Redirect::to(&format!("/now#{}", crate::role::SEC_WAITING)),
        Format::Md => Redirect::to("/now.md"),
        Format::Json => Redirect::to("/now.json"),
    }
}

/// 옛 화면의 기억 주소(`/memory`)는 별자리 안의 기억 화면으로 보낸다. 물음(거르기)은 그대로 넘긴다.
async fn memory_old(req: Request) -> Redirect {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let end = match fmt {
        Format::Html => "",
        Format::Md => ".md",
        Format::Json => ".json",
    };
    let q = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
    Redirect::to(&format!("{}{end}{q}", memory::PATH))
}

async fn llms() -> Response {
    Response::builder().header(CONTENT_TYPE, "text/plain; charset=utf-8").body(Body::from(words::llms_txt())).unwrap()
}

/// 옛 화면 주소의 모양으로 들어온 것(기본 주소를 새 화면으로 돌린 뒤 남은 북마크, 봇이 답에 붙인 링크)을 같은 것을 보이는
/// 새 화면 주소로 보낸다. 항목(`/item/N`, `/item/N/edit`), 하루(`/day/날짜`), 찾기(`/search?q=`)다. 노트 목록(`/notes`, 찾기 `?q=`,
/// 새 노트 `?new=`)은 새 화면에도 같은 주소가 있어 그 처리기가 받는다. 새 화면에 같은 것이 없는 주소(`/project/N` 같은 것)는
/// 넘기지 않고 거절 페이지가 옛 화면으로 잇는다. 옛 화면은 거꾸로 새 화면 주소(`/items/N`, `/now`)를 제 주소로 넘긴다(되돌렸을 때 남은 링크).
pub fn old_address(path: &str, query: Option<&str>) -> Option<String> {
    use engram_core::py::urlencode;
    let qs = engram_core::url::parse_qs(query.unwrap_or(""));
    let one = |k: &str| qs.get(k).and_then(|v| v.first()).map(String::as_str).filter(|v| !v.is_empty());
    if let Some(rest) = path.strip_prefix("/item/") {
        let (id, edit) = rest.strip_suffix("/edit").map_or((rest, false), |id| (id, true));
        let (id, end) = match id.rsplit_once('.') {
            Some((id, e @ ("md" | "json"))) if !edit => (id, format!(".{e}")),
            _ => (id, String::new()),
        };
        return item::digits(id).then(|| format!("{}{id}{end}{}", item::PREFIX, if edit { "?edit=1" } else { "" }));
    }
    if let Some(day) = path.strip_prefix("/day/") {
        return crate::events::day(day).map(|_| format!("{}?{}", crate::events::PATH, urlencode(&[("m", &day[..7]), ("d", day)])));
    }
    match path {
        crate::routines::OLD_PATH => Some(crate::routines::PATH.to_owned()),
        review::OLD_PATH => Some(review::href(one("at").and_then(crate::events::day))),
        inbox::OLD_PATH => Some(inbox::PATH.to_owned()),
        // 옛 회고 목록은 노트 목록을 회고 태그로 거른 것(쓴 사람 가리지 않음)
        "/retro" => Some(review::retro_list_href()),
        "/search" => {
            let mut q: Vec<(&str, &str)> = one("q").map(|q| ("q", q)).into_iter().collect();
            q.extend(one("k").filter(|k| find::KINDS.iter().any(|(c, _)| c == k)).map(|k| ("k", k)));
            Some(if q.is_empty() { find::PATH.to_owned() } else { format!("{}?{}", find::PATH, urlencode(&q)) })
        }
        _ => None,
    }
}

async fn missing(State(web): State<Arc<Web>>, req: Request) -> Response {
    let fmt = Format::pick(req.uri().path(), req.headers()).0;
    let get = req.method() == axum::http::Method::GET;
    if get && let Some(to) = old_address(req.uri().path(), req.uri().query()) {
        return Redirect::to(&to).into_response();
    }
    let mut d = Doc::fail(404, "not_found", None);
    fail_go(&web, &mut d, req.uri().path(), req.uri().query().filter(|_| get), get);
    render(&web, &d, fmt)
}

async fn now_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let flash = now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") };
    let mut d = now::load(&web, &who, &flash).await;
    item::link_rows(&mut d);
    if fmt == Format::Html {
        tri::now_page(&web, &who, &mut d).await;
    }
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

async fn tasks_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let flash = now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") };
    // 사람이 HTML 한 쪽을 새로 열 때만 론도 작업실을 먼저 물어 본다(.md, .json, 다시 읽기는 읽어 둔 것)
    let fresh = fmt == Format::Html && !partial(req.headers());
    let mut d = tasks::load(&web, &who, &flash, fresh).await;
    item::link_rows(&mut d);
    // 넓은 화면은 오른쪽에 맨 위 할 일을 연다(두 칸)
    if fresh {
        pair::list_page(&web, &who, &mut d, pair::List::Tasks).await;
    }
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 인박스(`/tasks/inbox`, 옛 화면 /inbox 에서 옮김): 프로젝트도 영역도 없는 할 일.
async fn inbox_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let flash = now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") };
    let mut d = inbox::load(&web, &who, &flash).await;
    item::link_rows(&mut d);
    if fmt == Format::Html && !partial(req.headers()) {
        pair::list_page(&web, &who, &mut d, pair::List::Inbox).await;
    }
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 프로젝트 목록(`/projects`, `?kind=client|repo`, 옛 화면 「분류」에서 옮김). 넓은 화면은 오른쪽에 맨 위 진행 중인 것을 연다.
async fn projects_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = projects::Ask {
        kind: one("kind"),
        edit: false,
        log: false,
        flash: now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") },
    };
    let d = projects::list_page(&web, &who, &ask).await;
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 프로젝트 하나(`/projects/<번호>`, 옛 화면 `/project/<번호>` 에서 옮김). 고치기(`?edit=1`)와 작업일지(`?log=1`)는 같은 자리에 열린다.
/// 별은 별 판으로, 사람과 장소는 사람 화면으로 넘긴다.
async fn project_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = projects::id_of(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = projects::Ask {
        kind: None,
        edit: one("edit") == Some("1"),
        log: one("log") == Some("1"),
        flash: now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") },
    };
    match projects::project_page(&web, &who, id, &ask).await {
        Ok(d) => show(&web, &who, req.headers(), d, req.uri(), fmt).await,
        Err(to) => Redirect::to(&to).into_response(),
    }
}

/// 사람과 장소 목록(`/people`, `?kind=place`, 옛 화면 「사람과 장소」에서 옮김). 넓은 화면은 오른쪽에 맨 위 줄을 연다.
async fn people_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = people::Ask {
        kind: one("kind"),
        edit: false,
        flash: now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") },
    };
    let d = people::list_page(&web, &who, &ask).await;
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 사람(장소) 하나(`/people/<번호>`, 옛 화면 `/project/<번호>` 에서 옮김). 고치기(`?edit=1`)는 같은 자리에 열린다.
/// 사람, 장소가 아닌 행은 프로젝트 화면으로 넘긴다.
async fn person_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = people::id_of(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = people::Ask {
        kind: None,
        edit: one("edit") == Some("1"),
        flash: now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") },
    };
    match people::person_page(&web, &who, id, &ask).await {
        Ok(d) => show(&web, &who, req.headers(), d, req.uri(), fmt).await,
        Err(to) => Redirect::to(&to).into_response(),
    }
}

/// 일정(`/events`): 달(`m=`), 주(`w=`), 사흘(`t=`), 고른 날(`d=`). 옛 화면과 같은 주소다. 일정 넣기(POST /items)는 동작 표가 단다.
async fn events_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = events::Ask {
        m: one("m"),
        w: one("w"),
        t: one("t"),
        d: one("d"),
        flash: now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") },
    };
    let d = events::load(&web, &who, &ask).await;
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

async fn find_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = find::Ask { q: one("q").unwrap_or(""), k: one("k"), n: one("n") };
    // 뜻이 비슷한 것(쪽이 뜬 뒤 붙이는 HTML 조각). 줄이 없으면 빈 몸이다
    if fmt == Format::Html && one("part") == Some(find::PART) {
        let mut d = Doc::page(find::PATH, String::new(), Tab::Now, crate::doc::You::of(&who));
        if let Some(sec) = find::near(&web, &who, &ask).await {
            d.blocks.push(Block::Section(sec));
            item::link_rows(&mut d);
        }
        let body = d.blocks.iter().map(|b| parts::block(b, &d.you).into_string()).collect::<String>();
        return Response::builder().header(CONTENT_TYPE, "text/html; charset=utf-8").header(VARY, "Accept").body(Body::from(body)).unwrap();
    }
    let mut d = find::load(&web, &who, &ask, fmt == Format::Html).await;
    item::link_rows(&mut d);
    // 넓은 화면은 오른쪽에 맨 위 줄을 연다(두 칸)
    if fmt == Format::Html && !partial(req.headers()) {
        pair::find_page(&web, &who, &mut d).await;
    }
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 항목 화면. 노트 목록에서 연 노트는 주소에 그 목록(`in`)이 실려 오고, 넓은 화면이 왼쪽 칸에 같은 목록을 다시 읽는다.
/// 그 목록은 쿠키에도 담아 노트 화면 안에서 옮겨도(고치기, 저장, 본문 링크) 왼쪽 칸이 그 목록에 머문다.
async fn item_page(
    State(web): State<Arc<Web>>,
    Extension(who): Extension<Caller>,
    Extension(door): Extension<crate::guard::Door>,
    req: Request,
) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = item::id_of(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let all = |k: &str| query.get(k).map(|v| v.iter().map(String::as_str).collect()).unwrap_or_default();
    let ask = item::Ask {
        edit: one("edit") == Some("1"),
        did: one("did"),
        say: one("say"),
        stars: one("stars") == Some("1"),
        picked: all("s"),
        to: one("to"),
        set: one("set"),
        moved: one("moved"),
        part: one("part"),
        link: one("link").filter(|l| ["before", "with"].contains(l)),
        q: one("q"),
        change: one("change"),
        fresh: fmt == Format::Html && !partial(req.headers()),
        on: one("on"),
        day: one("day"),
        up: one("up") == Some("1"),
    };
    let ins = query.get(crate::note_list::IN).cloned().unwrap_or_default();
    let mut d = item::load(&web, &who, id, &ask, None).await;
    // 할 일 다 보기와 인박스에서 연 할 일, 찾은 것에서 연 항목은 넓은 화면에서 그 목록 옆에 연다(두 칸). 아니면 세 칸(노트는 노트 목록 옆)
    let mut paired = None;
    if fmt == Format::Html {
        let from = if who.is_bot() { None } else { pair::from(req.headers()) };
        if let Some(l) = from
            && pair::item_page(&web, &who, &mut d, id, &l).await
        {
            paired = Some(l);
        } else {
            tri::item_page(&web, &who, &mut d, id, &note_list::side_ask(&ins, req.headers())).await;
        }
    }
    let shown = d.status == 200 && fmt == Format::Html && !who.is_bot();
    let ok = shown && note_list::ask_of_in(&ins).is_some();
    let mut r = show(&web, &who, req.headers(), d, req.uri(), fmt).await;
    let cookies = [note_list::in_cookie(&ins, door).filter(|_| ok), pair::cookie(paired.as_ref(), req.headers(), door).filter(|_| shown)];
    for c in cookies.into_iter().flatten() {
        if let Ok(v) = axum::http::HeaderValue::from_str(&c) {
            r.headers_mut().append(axum::http::header::SET_COOKIE, v);
        }
    }
    r
}

/// 노트 목록(`/notes`). 옛 화면 주소의 `?new=제목`(새 노트)은 새 노트 양식으로 넘긴다(봇이 붙인 링크, 북마크).
async fn note_list_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    if let Some(t) = query.get("new").and_then(|v| v.first()).filter(|t| !t.trim().is_empty()) {
        return Redirect::to(&crate::views::notes::new_href(t.trim())).into_response();
    }
    let mut d = match note_list::ask_of(&query) {
        Some(ask) => note_list::load(&web, &who, &ask).await,
        None => Doc::fail(422, "too_long", None),
    };
    // 넓은 화면은 오른쪽에 맨 위 노트를 연다(두 칸)
    if fmt == Format::Html && !partial(req.headers()) {
        pair::notes_page(&web, &who, &mut d).await;
    }
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 새 노트(`/notes/new`, 없는 링크에서 오면 `?title=`). 만들기(POST /notes/new)는 동작 표가 단다.
async fn note_new_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let draft =
        notes::Draft { title: one("title").unwrap_or("").to_owned(), tags: one("tags").unwrap_or("").to_owned(), ..Default::default() };
    let d = notes::new_note(&web, &who, draft, one("say"));
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 노트 파일 가져오기(`/notes/import`, `?say=` 거절 알림). 가져오기(POST)는 동작 표가 단다.
async fn note_import_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let say = query.get("say").and_then(|v| v.first()).map(String::as_str);
    let d = crate::note_import::page(&who, say);
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 노트와 작업일지의 버전 관리(`/items/N/versions`, `?v=` 그 버전, `&cmp=1` 지금 글과 비교). 되돌리기(POST)는 동작 표가 단다.
async fn versions_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = notes::versions_id(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = notes::VerAsk { v: one("v"), cmp: one("cmp") == Some("1"), did: one("did"), say: one("say") };
    let d = notes::versions(&web, &who, id, &ask).await;
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 태그(`/tags`, `?max=1|4` 쓴 수로 거르기, `?look=1` 바꾸기 미리 보기). 바꾸기와 되돌리기(POST)는 동작 표가 단다.
async fn tags_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let picked = query.get("t").map(|v| v.iter().map(String::as_str).collect()).unwrap_or_default();
    let ask = notes::TagAsk {
        max: one("max"),
        look: one("look") == Some("1"),
        op: one("op"),
        to: one("to"),
        picked,
        did: one("did"),
        say: one("say"),
        n: one("n"),
        op_id: one("undo"),
    };
    let d = notes::tags(&web, &who, &ask).await;
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 노트 틀(`/types`, `/types/<이름>`). 틀 이름은 주소 조각을 풀어 읽는다. 쓰기(POST)는 동작 표가 단다.
async fn types_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, base, _) = Format::pick(req.uri().path(), req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let name = base.strip_prefix(crate::note_types::PREFIX).map(crate::note_types::name_of);
    if name.as_deref().is_some_and(str::is_empty) {
        return refuse(&web, req.uri().path(), req.headers(), 404, "not_found");
    }
    let d = crate::note_types::page(&web, &who, name.as_deref(), one("did"), one("say")).await;
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 본문의 없는 링크를 누른 곳(`/open?name=`). 찾은 곳으로 보낸다(`item::open`).
async fn open_name(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let name = query.get("name").and_then(|v| v.first()).map_or("", String::as_str);
    match item::open(&web, &who, name).await {
        Ok(to) => Redirect::to(&to).into_response(),
        Err(crate::api::ApiFail::Refused(404, _)) => refuse(&web, req.uri().path(), req.headers(), 404, "not_found"),
        Err(e) => {
            let (code, why) = e.status();
            refuse(&web, req.uri().path(), req.headers(), code, why)
        }
    }
}

async fn proposal_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = proposal::id_of(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = proposal::Ask { edit: one("edit") == Some("1"), say: one("say") };
    let mut d = proposal::load(&web, &who, id, &ask, None).await;
    if fmt == Format::Html {
        tri::proposal_page(&web, &who, &mut d, id).await;
    }
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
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
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 연결(`/modules`)과 바깥 모듈 하나(`/modules/<이름>`). 켜고 끄기(POST /modules/<이름>)는 동작 표가 단다.
async fn modules_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let fresh = fmt == Format::Html && !partial(req.headers());
    let ask = modules::Ask { did: one("did"), say: one("say"), module: one("module"), fresh };
    let d = if path.starts_with(crate::outer::PREFIX) {
        match modules::outer_of(&path) {
            Some(o) => modules::one(&web, &who, o, &ask).await,
            None => return refuse(&web, &path, req.headers(), 404, "not_found"),
        }
    } else {
        modules::list(&web, &who, &ask).await
    };
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 리베레토로 보내기 전 확인(`/modules/libretto/send/<노트>`, 고친 글이면 달라진 곳과 `?all=1` 글 전체)과 보낸 줄 하나
/// (`/modules/libretto/sends/<줄>`). 보내기, 이번에는 안 보냄, 다시 보내기, 취소(POST)는 동작 표가 단다.
async fn libretto_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = libretto::Ask {
        did: one("did"),
        say: one("say"),
        all: one("all") == Some("1"),
        fresh: fmt == Format::Html && !partial(req.headers()),
    };
    let d = if let Some(id) = libretto::id_of(&path, libretto::SEND_PREFIX) {
        libretto::check(&web, &who, id, &ask).await
    } else if let Some(sid) = libretto::id_of(&path, libretto::SENT_PREFIX) {
        libretto::sent(&web, &who, sid, &ask).await
    } else {
        return refuse(&web, &path, req.headers(), 404, "not_found");
    };
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 옛 화면에서 여는 것(`/old`). 옛 화면 주소가 설정에 없으면 없는 주소다.
async fn old_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let d = old::load(&web, &who);
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

async fn set_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let Some(id) = set::id_of(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = set::Ask { did: one("did"), say: one("say") };
    let d = set::load(&web, &who, id, &ask).await;
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 별자리(`/about`, `/about/<별>`, `/about/<큰 별>/<아래 별>`, 별 밖 판). `?part=map` 은 넓은 화면 별 판의 곁 지도 조각(HTML)이다.
async fn stars_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    if path == stars::PATH && one("part") == Some(stars::PART) {
        let body = parts::side_map(&stars::side_map(&web, &who, one("at")).await).into_string();
        return Response::builder().header(CONTENT_TYPE, "text/html; charset=utf-8").header(VARY, "Accept").body(Body::from(body)).unwrap();
    }
    let Some(t) = stars::target(&path) else { return refuse(&web, &path, req.headers(), 404, "not_found") };
    let (fmt, _, _) = Format::pick(&path, req.headers());
    // 기억은 거르기와 받아들이기가 있는 따로 된 화면이다(옛 화면 /memory 에서 옮김)
    if t == stars::Target::Memory {
        let ask = memory::Ask {
            look: crate::memory::Look::of(one("state"), one("kind"), one("area"), one("by"), one("pick") == Some("1")),
            did: one("did"),
            say: one("say"),
            n: one("n"),
            skip: one("skip"),
            item: one("item"),
        };
        let d = memory::load(&web, &who, &ask).await;
        return show(&web, &who, req.headers(), d, req.uri(), fmt).await;
    }
    // 주간 리뷰(옛 화면 /review 에서 옮김, 읽기만)
    if t == stars::Target::Review {
        let d = review::load(&web, &who, one("at")).await;
        return show(&web, &who, req.headers(), d, req.uri(), fmt).await;
    }
    // 루틴(옛 화면 /routines 와 첫 화면 루틴 칸에서 옮김)
    if t == stars::Target::Routines {
        let d = crate::routines::page(&web, &who, one("did"), one("say")).await;
        return show(&web, &who, req.headers(), d, req.uri(), fmt).await;
    }
    // 식단 표(옛 화면 틀 표와 첫 화면 식단 칸에서 옮김)
    if t == stars::Target::Meals {
        let ask = meals::Ask {
            q: one("q"),
            n: one("n"),
            flash: now::Flash { did: one("did"), item: one("item"), change: one("change"), say: one("say") },
        };
        let d = meals::load(&web, &who, &ask).await;
        return show(&web, &who, req.headers(), d, req.uri(), fmt).await;
    }
    let all = |k: &str| query.get(k).map(|v| v.iter().map(String::as_str).collect()).unwrap_or_default();
    let ask = stars::Ask {
        cursor: one("cursor"),
        own: one("own") == Some("1"),
        split: one("split") == Some("1"),
        name: one("name"),
        groups: all("g"),
        notes: all("n"),
        did: one("did"),
        say: one("say"),
        set: one("set"),
        sub: one("sub"),
        moved: one("moved"),
        fix: one("fix") == Some("1"),
        to: one("to"),
        skip: one("skip"),
        rename: one("rename") == Some("1"),
        old: one("old"),
        map: None,
        merge: one("merge") == Some("1"),
        into: one("into"),
        plan: None,
        projects: None,
    };
    let d = stars::load(&web, &who, &t, &ask).await;
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 회계(모듈 ledger): 받은 내역(`/ledger/inbox`), 검토(`/ledger/review`), 거래 하나(`/ledger/txn/<번호>`), 잔액(`/ledger/balances`),
/// 월 마감(`/ledger/close?month=`), 내역(`/ledger/txns?month=`), 통계(`/ledger/report?year=&entity=`), 찾기(`/ledger/find?q=…`).
/// `/ledger` 는 받은 내역이다(화면은 그리로 보낸다). 쓰기(POST)는 동작 표가 단다.
async fn ledger_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let (fmt, base, _) = Format::pick(&path, req.headers());
    if base == ledger::ROOT && fmt == Format::Html {
        let q = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
        return Redirect::to(&format!("{}{q}", ledger::INBOX)).into_response();
    }
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let look = ledger::Look {
        year: one("year"),
        entity: one("entity"),
        q: one("q"),
        from: one("from"),
        to: one("to"),
        account: one("account"),
        min: one("min"),
        max: one("max"),
        state: one("state"),
        acc: one("acc"),
        ent: one("ent"),
    };
    let ask = ledger::Ask { did: one("did"), say: one("say"), n: one("n"), run: one("run"), month: one("month"), look };
    let d = match base {
        ledger::CLOSE => ledger::close(&web, &who, &ask).await,
        ledger::TXNS => ledger::txns(&web, &who, &ask, None).await,
        ledger::REPORT => ledger::report(&web, &who, &ask).await,
        ledger::FIND => ledger::find_page(&web, &who, &ask).await,
        ledger::REVIEW => ledger::review(&web, &who, &ask).await,
        ledger::BALANCES => ledger::balances(&web, &who, &ask).await,
        crate::ledger_accounts::ACCOUNTS => crate::ledger_accounts::accounts(&web, &who, &ask).await,
        b if b.starts_with(ledger::TXN_PREFIX) => match ledger::txn_id(b) {
            Some(id) => ledger::txn(&web, &who, id, &ask, None).await,
            None => return refuse(&web, &path, req.headers(), 404, "not_found"),
        },
        _ => ledger::inbox(&web, &who, &ask).await,
    };
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
}

/// 원고(모듈 manuscript): 원고 목록(`/write`), 차례(`/write/<원고>`, `?at=<글>` 은 그 글로, 자료집이면 자료집 화면), 글 하나
/// (`/write/<원고>/<글>`), 이어 보기(`/write/<원고>/read?at=&from=`), 파일로 받기(`/write/<원고>/export?format=&at=`). 주소는 옛 화면과 같다. 쓰기(POST)는 동작 표가 단다.
async fn ms_page(State(web): State<Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let path = req.uri().path().to_owned();
    let (fmt, base, ext) = Format::pick(&path, req.headers());
    let query = engram_core::url::parse_qs(req.uri().query().unwrap_or(""));
    let one = |k: &str| query.get(k).and_then(|v| v.first()).map(String::as_str);
    let ask = ms::Ask { did: one("did"), say: one("say") };
    let rest: Vec<&str> = base.strip_prefix(ms::PATH).unwrap_or("").split('/').filter(|x| !x.is_empty()).collect();
    let d = match rest.as_slice() {
        [] => ms::list_page(&web, &who, &ask).await,
        // 옛 화면의 이어 보기 주소(`?view=read`, 장이면 `&at=`)는 새 이어 보기로
        [book] if ms::digits(book) && one("view") == Some("read") && !ext => {
            let at = one("at").filter(|a| ms::digits(a));
            return Redirect::to(&crate::ms_read::read_href(book, at, None)).into_response();
        }
        [book] if ms::digits(book) => match one("at").filter(|a| ms::digits(a)) {
            Some(a) if !ext => return Redirect::to(&crate::ms::piece_path(book, a)).into_response(),
            _ => {
                let mut d = ms::toc_page(&web, &who, book, &ask).await;
                // 넓은 화면은 오른쪽에 맨 위 글을 연다(두 칸)
                if fmt == Format::Html && !partial(req.headers()) {
                    ms::pair_toc(&web, &who, &mut d, book).await;
                }
                d
            }
        },
        [book, "read"] if ms::digits(book) => crate::ms_read::read_page(&web, &who, book, one("at"), one("from"), &ask).await,
        [book, "export"] if ms::digits(book) && !ext => match crate::ms_file::export(&web, &who, book, one("format"), one("at")).await {
            Ok(r) => return r,
            Err(d) => *d,
        },
        [book, at] if ms::digits(book) && ms::digits(at) => ms::piece_page(&web, &who, book, at, &ask, None).await,
        [book, at, "snapshots"] if ms::digits(book) && ms::digits(at) => {
            crate::ms_snap::snaps_page(&web, &who, book, at, one("snap"), one("read") == Some("1"), &ask).await
        }
        _ => return refuse(&web, &path, req.headers(), 404, "not_found"),
    };
    show(&web, &who, req.headers(), d, req.uri(), fmt).await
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
        .route("/tasks", get(tasks_page))
        .route("/tasks.md", get(tasks_page))
        .route("/tasks.json", get(tasks_page))
        .route("/tasks/inbox", get(inbox_page))
        .route("/tasks/inbox.md", get(inbox_page))
        .route("/tasks/inbox.json", get(inbox_page))
        .route("/projects", get(projects_page))
        .route("/projects.md", get(projects_page))
        .route("/projects.json", get(projects_page))
        // 프로젝트 하나. `/projects/7.md` 도 같은 자리에 걸린다. 쓰기(POST)는 동작 표가 단다
        .route("/projects/{id}", get(project_page))
        .route("/people", get(people_page))
        .route("/people.md", get(people_page))
        .route("/people.json", get(people_page))
        // 사람(장소) 하나. `/people/7.md` 도 같은 자리에 걸린다. 쓰기(POST)는 동작 표가 단다
        .route("/people/{id}", get(person_page))
        .route("/events", get(events_page))
        .route("/events.md", get(events_page))
        .route("/events.json", get(events_page))
        .route("/find", get(find_page))
        .route("/find.md", get(find_page))
        .route("/find.json", get(find_page))
        .route("/say.json", get(say_part))
        // 항목 하나. `/items/7.md` 도 같은 자리에 걸린다(끝말은 처리기가 가른다). 저장(POST)은 동작 표가 단다
        .route("/items/{id}", get(item_page))
        // 노트 손보기: 버전 관리, 새 노트, 태그. 쓰기(POST)는 동작 표가 단다
        .route("/items/{id}/versions", get(versions_page))
        .route("/items/{id}/versions.md", get(versions_page))
        .route("/items/{id}/versions.json", get(versions_page))
        // 노트 목록(옛 화면 /notes 의 목록). `?new=` 는 새 노트로 넘긴다
        .route(crate::note_list::PATH, get(note_list_page))
        .route("/notes.md", get(note_list_page))
        .route("/notes.json", get(note_list_page))
        .route(crate::notes::NEW_PATH, get(note_new_page))
        .route("/notes/new.md", get(note_new_page))
        .route("/notes/new.json", get(note_new_page))
        .route(crate::note_import::PATH, get(note_import_page))
        .route("/notes/import.md", get(note_import_page))
        .route("/notes/import.json", get(note_import_page))
        .route(crate::notes::TAGS_PATH, get(tags_page))
        .route("/tags.md", get(tags_page))
        .route("/tags.json", get(tags_page))
        .route(crate::note_types::PATH, get(types_page))
        .route("/types.md", get(types_page))
        .route("/types.json", get(types_page))
        .route("/types/{name}", get(types_page))
        // 노트 본문의 그림과 붙인 파일, 없는 링크
        .route("/img/{id}", get(media::image))
        .route("/file/{id}", get(media::file))
        .route("/open", get(open_name))
        // 제안 목록은 「지금」으로 보낸다. 제안 남기기(POST /proposals)는 동작 표가 단다
        .route("/proposals", get(proposals_list))
        .route("/proposals.md", get(proposals_list))
        .route("/proposals.json", get(proposals_list))
        // 제안 하나. 고르기(POST …/accept 등)는 동작 표가 단다
        .route("/proposals/{id}", get(proposal_page))
        // 봇과 봇 묶음. 묶음 되돌리기(POST …/revert)는 동작 표가 단다
        .route("/bots", get(bots_page))
        .route("/bots.md", get(bots_page))
        .route("/bots.json", get(bots_page))
        .route("/bots/{bot}", get(bots_page))
        .route("/sets/{id}", get(set_page))
        // 연결과 바깥 모듈 화면. 켜고 끄기(POST /modules/<이름>)는 동작 표가 단다
        .route("/modules", get(modules_page))
        .route("/modules.md", get(modules_page))
        .route("/modules.json", get(modules_page))
        .route("/modules/{name}", get(modules_page))
        // 리베레토로 보내기 전 확인과 보낸 줄 하나. 보내기, 다시 보내기, 취소(POST)는 동작 표가 단다
        .route("/modules/libretto/send/{id}", get(libretto_page))
        .route("/modules/libretto/sends/{id}", get(libretto_page))
        // 별자리. 별 만들기·합치기·고정(POST …)은 동작 표가 단다(처리기는 다음 판)
        .route("/about", get(stars_page))
        .route("/about.md", get(stars_page))
        .route("/about.json", get(stars_page))
        .route("/about/{star}", get(stars_page))
        .route("/about/{star}/{sub}", get(stars_page))
        // 기억(옛 화면 주소). 화면은 별자리 안의 /about/_memory 다. 받아들이기(POST /memory/…)는 동작 표가 단다
        .route(memory::OLD_PATH, get(memory_old))
        .route("/memory.md", get(memory_old))
        .route("/memory.json", get(memory_old))
        // 옛 화면에서 여는 것
        .route("/ledger", get(ledger_page))
        .route("/ledger.md", get(ledger_page))
        .route("/ledger.json", get(ledger_page))
        .route("/ledger/inbox", get(ledger_page))
        .route("/ledger/inbox.md", get(ledger_page))
        .route("/ledger/inbox.json", get(ledger_page))
        .route("/ledger/close", get(ledger_page))
        .route("/ledger/close.md", get(ledger_page))
        .route("/ledger/close.json", get(ledger_page))
        .route("/ledger/review", get(ledger_page))
        .route("/ledger/review.md", get(ledger_page))
        .route("/ledger/review.json", get(ledger_page))
        .route("/ledger/balances", get(ledger_page))
        .route("/ledger/balances.md", get(ledger_page))
        .route("/ledger/balances.json", get(ledger_page))
        .route("/ledger/accounts", get(ledger_page))
        .route("/ledger/accounts.md", get(ledger_page))
        .route("/ledger/accounts.json", get(ledger_page))
        .route("/ledger/txns", get(ledger_page))
        .route("/ledger/txns.md", get(ledger_page))
        .route("/ledger/txns.json", get(ledger_page))
        .route("/ledger/report", get(ledger_page))
        .route("/ledger/report.md", get(ledger_page))
        .route("/ledger/report.json", get(ledger_page))
        .route("/ledger/find", get(ledger_page))
        .route("/ledger/find.md", get(ledger_page))
        .route("/ledger/find.json", get(ledger_page))
        // 거래 하나. `/ledger/txn/7.md` 도 같은 자리에 걸린다(끝말은 처리기가 가른다)
        .route("/ledger/txn/{id}", get(ledger_page))
        // 원고(모듈 manuscript). 파일로 받기(`/write/<원고>/export`)도 글 하나 자리에 걸린다(처리기가 가른다).
        // 새 글, 옮기기, 고치기(POST)는 동작 표가 단다
        .route(ms::PATH, get(ms_page))
        .route("/write.md", get(ms_page))
        .route("/write.json", get(ms_page))
        .route("/write/{book}", get(ms_page))
        .route("/write/{book}/{id}", get(ms_page))
        // 스냅샷(지금 글 저장, 이름 바꾸기, 되돌리기는 동작 표가 단다)
        .route("/write/{book}/{id}/snapshots", get(ms_page))
        .route("/write/{book}/{id}/snapshots.md", get(ms_page))
        .route("/write/{book}/{id}/snapshots.json", get(ms_page))
        .route("/old", get(old_page))
        .route("/old.md", get(old_page))
        .route("/old.json", get(old_page))
        // 홈 화면 앱(manifest, 아이콘), 옛 화면이 남긴 오프라인 저장 지우기, 일정 구독, 연 기록
        .route(crate::app::MANIFEST, get(crate::app::manifest_file))
        .route("/apple-touch-icon.png", get(crate::app::touch_icon))
        .route("/apple-touch-icon-precomposed.png", get(crate::app::touch_icon))
        .route("/favicon.ico", get(crate::app::favicon))
        .route("/sw.js", get(crate::app::sw_clear))
        .route(crate::calendar::PATH, get(crate::calendar::feed))
        .route(crate::opens::PATH, get(crate::opens::seen))
        .route("/assets/{*name}", get(crate::assets::serve))
        .fallback(missing)
}
