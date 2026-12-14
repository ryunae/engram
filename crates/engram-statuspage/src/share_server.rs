//! `engram-share`. 노트 공유 링크의 공개 쪽이다. 링크를 받은 사람(인터넷 손님)이 여는 곳이라 화면 서버와 따로 돈다.
//!
//! - 127.0.0.1 의 한 포트(설정 `share_url`, 보통 `http://127.0.0.1:8770`)만 듣는다. 바깥에는 Tailscale Funnel 이 `/s` 경로만 잇는다.
//! - GET·HEAD 만 받는다. 경로는 `/s/<토큰>`(글), `/s/<토큰>/img/<n>`(그림), `/s/-/share.css`(모양) 셋뿐이다.
//!   Funnel 이 앞의 `/s` 를 떼고 넘겨도 되게 `/<토큰>` 꼴도 받는다. 나머지는 모두 같은 404 다.
//! - DB 에는 공개 전용 역할(`[share] user`, 보통 engram_share)로 붙는다. 그 역할은 `share.view`·`share.image` 만 부를 수 있다
//!   (`engram/share-role.sql`). 표와 다른 스키마(확장 함수가 있는 `public` 포함)는 못 쓴다. 그래서 이 서버가 뚫려도 다른 노트·첨부·장부에 닿지 못한다.
//! - 없는 링크, 끊은 링크, 끝난 링크는 구별하지 않고 같은 404 다. 토큰은 로그에 남기지 않는다.
//!   `share.view` 가 글을 내줄 때마다 열어 본 횟수를 하나 올린다. 요청한 쪽의 주소나 기기는 어디에도 적지 않는다.
//! - 응답마다 noindex, no-referrer, no-store, nosniff, 다른 사이트 안에 못 넣기, 이 서버 밖으로 아무것도 못 부르는 CSP 를 단다.
//! - 본문은 화면과 같은 `mdhtml` 로 그린다. `[[링크]]` 는 글자로, 이 서버 안 주소(`/file/…`, `/item/…`)를 가리키는 링크는 글자만 남긴다.

#[allow(dead_code)]
mod mathml;
#[allow(dead_code)]
mod mdhtml;
#[allow(dead_code, unused_imports)]
mod v;
// `mathml` 의 시험이 입력 도우미 목록을 본다
#[cfg(test)]
#[allow(dead_code)]
mod assets;

use std::convert::Infallible;
use std::io::Write as _;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use engram_core::json::Value;
use engram_core::pg::Pg;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;

use crate::v::e;

const USAGE: &str = "usage: engram-share [-h] --config CONFIG [--port PORT] [--db NAME]";
/// 링크 토큰은 32바이트를 URL 글자 base64 로 적은 43자다(`engram-api` `share.rs`).
const TOKEN_LEN: usize = 43;
/// 공유본 하나의 그림은 50장까지다(마이그레이션 087).
const MAX_IMAGE: u32 = 50;
const HEADER_WAIT: Duration = Duration::from_secs(10);
const ACCEPT_WAIT: Duration = Duration::from_millis(200);

/// 모든 응답에 붙는다. 그림과 모양은 이 서버에서만, 스크립트·글꼴·폼·틀 넣기는 아무 데서도 안 된다.
const CSP: &str = "default-src 'none'; img-src 'self'; style-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const CSS_PATH: &str = "/s/-/share.css";

/// 화면과 같은 색·글자 크기 변수에 공유 쪽 모양을 붙인다. 글꼴 파일은 싣지 않는다(이 서버에 없고 CSP 가 막는다).
fn css() -> String {
    const TOKENS: &str = include_str!("../../../engram/static/tokens.css");
    const SHARE: &str = include_str!("../assets/share.css");
    let tokens: String = TOKENS.lines().filter(|l| !l.starts_with("@font-face")).map(|l| format!("{l}\n")).collect();
    format!("{tokens}{SHARE}")
}

#[derive(Debug, PartialEq)]
enum Route {
    Css,
    Page(String),
    Image(String, u32),
    Missing,
}

fn token_ok(t: &str) -> bool {
    t.len() == TOKEN_LEN && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn route(path: &str) -> Route {
    if path == CSS_PATH || path == "/-/share.css" {
        return Route::Css;
    }
    let rest = path.strip_prefix("/s/").or_else(|| path.strip_prefix('/')).unwrap_or("");
    let parts: Vec<&str> = rest.split('/').collect();
    match parts.as_slice() {
        [t] if token_ok(t) => Route::Page((*t).to_owned()),
        [t, "img", n] if token_ok(t) && !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()) => match n.parse::<u32>() {
            Ok(n) if (1..=MAX_IMAGE).contains(&n) => Route::Image((*t).to_owned(), n),
            _ => Route::Missing,
        },
        _ => Route::Missing,
    }
}

fn sha_hex(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// 이 서버 안 주소(`/`로 시작)를 가리키는 링크는 여는 태그와 닫는 태그를 떼고 글자만 남긴다.
/// 공유본에서는 `/file/…`·`/item/…` 같은 주소가 열리지 않으니 누를 것을 남기지 않는다. 바깥 주소(https)는 그대로다.
fn drop_local_links(html: &str) -> String {
    const OPEN: &str = "<a href=\"/";
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(OPEN) {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let Some(gt) = after.find('>') else {
            out.push_str(after);
            return out;
        };
        let inner = &after[gt + 1..];
        match inner.find("</a>") {
            Some(close) => {
                out.push_str(&inner[..close]);
                rest = &inner[close + 4..];
            }
            None => {
                out.push_str(inner);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 공유본 본문(마크다운)을 HTML 로. 사본 그림 주소 `/share-img/<n>` 을 화면 변환기가 아는 `/img/<n>` 으로 돌려 그린 뒤
/// 이 링크의 그림 주소로 바꾼다. 변환기는 글자 안의 따옴표를 바꿔 쓰니 `<img src="/img/` 는 그림 태그에서만 나온다.
fn body_html(body: &str, token: &str) -> String {
    let text = body.replace("/share-img/", "/img/");
    // 제목 id 는 노트 화면과 같다(주소 끝 #절로 그 자리에 간다)
    let html = mdhtml::render_doc(&text, None, false, false).0;
    drop_local_links(&html.replace("<img src=\"/img/", &format!("<img src=\"/s/{token}/img/")))
}

fn shell(title: &str, inner: &str) -> String {
    format!(
        "<!doctype html><html lang=\"ko\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex, nofollow, noarchive\"><meta name=\"referrer\" content=\"no-referrer\">\
         <title>{}</title><link rel=\"stylesheet\" href=\"{CSS_PATH}\"></head><body><main class=\"share\">{inner}</main></body></html>",
        e(title)
    )
}

fn page_html(view: &Value, token: &str) -> String {
    let get = |k: &str| match view {
        Value::Dict(m) => m.get(k),
        _ => None,
    };
    let title = match get("title") {
        Some(Value::Str(s)) => s.as_str(),
        _ => "",
    };
    let body = match get("body") {
        Some(Value::Str(s)) => s.as_str(),
        _ => "",
    };
    let until = match get("expires_at") {
        Some(Value::Str(s)) if s.len() >= 10 => format!("<p class=\"until\">{}까지 열리는 링크예요.</p>", e(&s[..10])),
        _ => String::new(),
    };
    shell(title, &format!("<h1>{}</h1>{until}<article class=\"md\">{}</article>", e(title), body_html(body, token)))
}

fn missing_html() -> String {
    shell("없는 링크", "<h1>없는 링크예요</h1><p class=\"until\">링크가 틀렸거나, 공유가 끝났거나, 주인이 공유를 끊었어요.</p>")
}

fn hex_bytes(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 == 1 {
        return None;
    }
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect()
}

const IMAGE_MIMES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

struct Got {
    code: StatusCode,
    mime: &'static str,
    body: Vec<u8>,
}

impl Got {
    fn html(code: StatusCode, body: String) -> Got {
        Got { code, mime: "text/html; charset=utf-8", body: body.into_bytes() }
    }
}

fn respond(got: Got) -> Response<Full<Bytes>> {
    let mut b = Response::builder()
        .status(got.code)
        .header("Content-Type", got.mime)
        .header("Content-Security-Policy", CSP)
        .header("X-Robots-Tag", "noindex, nofollow, noarchive")
        .header("Referrer-Policy", "no-referrer")
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Frame-Options", "DENY")
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .header("Server", "engram-share");
    if got.code == StatusCode::METHOD_NOT_ALLOWED {
        b = b.header("Allow", "GET, HEAD");
    }
    b.body(Full::new(Bytes::from(got.body))).unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

struct App {
    pg: Pg,
}

/// DB 를 못 읽으면 `None`. 링크가 없으면 `Some(Null)`.
async fn ask(app: &App, sql: &str) -> Option<Value> {
    let out = app.pg.scalar(sql).await.ok()?;
    if out.is_empty() {
        return Some(Value::Null);
    }
    engram_core::json::loads(&out).ok()
}

async fn answer(app: &App, method: &Method, path: &str) -> (Got, &'static str) {
    if method != Method::GET && method != Method::HEAD {
        return (Got::html(StatusCode::METHOD_NOT_ALLOWED, String::new()), "method");
    }
    let down = || Got::html(StatusCode::SERVICE_UNAVAILABLE, shell("잠시 뒤에", "<h1>잠시 뒤에 다시 열어 주세요</h1>"));
    let missing = || Got::html(StatusCode::NOT_FOUND, missing_html());
    match route(path) {
        Route::Css => (Got { code: StatusCode::OK, mime: "text/css; charset=utf-8", body: css().into_bytes() }, "css"),
        Route::Missing => (missing(), "missing"),
        Route::Page(token) => match ask(app, &format!("select share.view('{}')", sha_hex(&token))).await {
            None => (down(), "page"),
            Some(Value::Null) => (missing(), "page"),
            Some(view) => (Got::html(StatusCode::OK, page_html(&view, &token)), "page"),
        },
        Route::Image(token, n) => match ask(app, &format!("select share.image('{}', {n})", sha_hex(&token))).await {
            None => (down(), "img"),
            Some(Value::Dict(m)) => {
                let mime = match m.get("mime") {
                    Some(Value::Str(s)) => IMAGE_MIMES.iter().copied().find(|x| x == s),
                    _ => None,
                };
                let bytes = match m.get("hex") {
                    Some(Value::Str(h)) => hex_bytes(h),
                    _ => None,
                };
                match (mime, bytes) {
                    (Some(mime), Some(body)) => (Got { code: StatusCode::OK, mime, body }, "img"),
                    _ => (missing(), "img"),
                }
            }
            Some(_) => (missing(), "img"),
        },
    }
}

/// 한 줄 로그. 토큰이 든 경로는 적지 않고 종류만 적는다.
fn log_line(method: &Method, kind: &str, code: StatusCode) {
    let _ = writeln!(std::io::stderr(), "{method} {kind} {}", code.as_u16());
}

/// 읽고 버리는 요청 본문의 끝. 넘으면 그만 읽는다(연결은 어차피 닫는다).
const DRAIN_MAX: usize = 64 * 1024;

async fn serve(app: Arc<App>, req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let (head, body) = req.into_parts();
    // 본문은 쓰지 않지만 읽고 버린다. 안 읽은 바이트가 남은 채 연결을 닫으면 TCP 가 RST 를 보내
    // 상대가 405 답을 읽기 전에 끊길 수 있다(맥에서 POST 시험이 가끔 실패하던 것)
    let _ = http_body_util::Limited::new(body, DRAIN_MAX).collect().await;
    let (got, kind) = answer(&app, &head.method, head.uri.path()).await;
    log_line(&head.method, kind, got.code);
    Ok(respond(got))
}

struct Args {
    config: String,
    port: Option<u16>,
    db: Option<String>,
}

fn args(mut it: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let (mut config, mut port, mut db) = (None, None, None);
    while let Some(a) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("argument {name}: expected one argument"));
        match a.as_str() {
            "-h" | "--help" => return Ok(None),
            "--config" => config = Some(val("--config")?),
            "--port" => port = Some(val("--port")?.parse::<u16>().map_err(|_| "argument --port: 숫자".to_owned())?),
            "--db" => db = Some(val("--db")?),
            other => return Err(format!("unrecognized arguments: {other}")),
        }
    }
    Ok(Some(Args { config: config.ok_or("the following arguments are required: --config")?, port, db }))
}

/// `[db]` 의 주소·DB 이름에 `[share]` 의 역할과 비밀번호 파일을 얹는다. 포트는 `share_url`(`http://127.0.0.1:<포트>`)이다.
/// 둘 중 하나라도 없으면 띄우지 않는다.
fn share_db(raw: &toml::Table) -> Result<(toml::Table, u16), String> {
    let url = raw.get("share_url").and_then(toml::Value::as_str).ok_or("설정에 share_url 이 없음")?;
    let port = url
        .strip_prefix("http://127.0.0.1:")
        .and_then(|p| p.trim_end_matches('/').parse::<u16>().ok())
        .filter(|p| *p > 0)
        .ok_or("설정 share_url 은 http://127.0.0.1:<포트> 만")?;
    let share = raw.get("share").and_then(toml::Value::as_table).ok_or("설정에 [share] 가 없음")?;
    let mut db = raw.get("db").and_then(toml::Value::as_table).cloned().ok_or("설정에 [db] 가 없음")?;
    for k in ["user", "password_file"] {
        let v = share.get(k).and_then(toml::Value::as_str).ok_or(format!("설정 share.{k} 가 없음"))?;
        db.insert(k.to_owned(), toml::Value::String(v.to_owned()));
    }
    Ok((db, port))
}

fn main() -> ExitCode {
    let a = match args(std::env::args().skip(1)) {
        Ok(Some(a)) => a,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(m) => {
            eprintln!("{USAGE}\nengram-share: error: {m}");
            return ExitCode::from(2);
        }
    };
    let start = || -> Result<(Pg, u16), String> {
        let raw = engram_core::config::load_config(&a.config)?;
        let (db, port) = share_db(&raw)?;
        Ok((Pg::new(&db, a.db.as_deref())?, a.port.unwrap_or(port)))
    };
    let (pg, port) = match start() {
        Ok(x) => x,
        Err(m) => {
            eprintln!("engram-share: {m}");
            return ExitCode::from(2);
        }
    };
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("engram-share: {e}");
            return ExitCode::from(1);
        }
    };
    rt.block_on(async move {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("engram-share: {addr} 를 못 엶: {e}");
                return ExitCode::from(1);
            }
        };
        eprintln!("engram-share: http://{addr}/s/ 듣는 중");
        let app = Arc::new(App { pg });
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(ACCEPT_WAIT).await;
                continue;
            };
            let app = app.clone();
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |req| serve(app.clone(), req));
                let mut conn = hyper::server::conn::http1::Builder::new();
                conn.keep_alive(false).timer(TokioTimer::new()).header_read_timeout(HEADER_WAIT);
                let _ = conn.serve_connection(TokioIo::new(stream), service).await;
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJ0123-_x";

    #[test]
    fn routes_are_few() {
        assert_eq!(T.len(), 43);
        assert_eq!(route(&format!("/s/{T}")), Route::Page(T.into()));
        assert_eq!(route(&format!("/{T}")), Route::Page(T.into()), "Funnel 이 /s 를 떼고 넘긴 꼴");
        assert_eq!(route(&format!("/s/{T}/img/1")), Route::Image(T.into(), 1));
        assert_eq!(route(&format!("/s/{T}/img/50")), Route::Image(T.into(), 50));
        assert_eq!(route("/s/-/share.css"), Route::Css);
        for p in [
            "/".to_owned(),
            "/s/".to_owned(),
            "/s".to_owned(),
            format!("/s/{T}/"),
            format!("/s/{T}x"),
            format!("/s/{}", &T[1..]),
            format!("/s/{T}/img/0"),
            format!("/s/{T}/img/51"),
            format!("/s/{T}/img/01x"),
            format!("/s/{T}/img/"),
            format!("/s/{T}/file/1"),
            format!("/s/{}", T.replace('a', "%")),
            "/s/../api/item".to_owned(),
            "/api/items".to_owned(),
            "/img/1".to_owned(),
        ] {
            assert_eq!(route(&p), Route::Missing, "{p}");
        }
    }

    #[test]
    fn body_keeps_only_this_share() {
        let body = "앞 ![그림](/share-img/2) [[다른 노트]] [[#12]] [파일](/file/7) [글](/item/3) [바깥](https://a.b/c)";
        let html = body_html(body, T);
        assert!(html.contains(&format!("<img src=\"/s/{T}/img/2\" alt=\"그림\"")), "{html}");
        for word in ["다른 노트", "#12", "파일", "글"] {
            assert!(html.contains(word), "{word}: {html}");
        }
        assert!(!html.contains("href=\"/"), "이 서버 안 주소 링크가 남으면 안 된다: {html}");
        assert!(html.contains("<a href=\"https://a.b/c\" rel=\"noopener noreferrer\">바깥</a>"), "{html}");
        // 글자로 적은 꺾쇠와 따옴표는 그대로 글자다
        let html = body_html("<script>alert(1)</script> \"<img src=\"/img/1\">\"", T);
        assert!(!html.contains("<script") && !html.contains("<img"), "{html}");
    }

    #[test]
    fn local_links_lose_only_the_tag() {
        assert_eq!(drop_local_links("a <a href=\"/file/1\">b</a> c <a href=\"/item/2\">d</a>"), "a b c d");
        assert_eq!(drop_local_links("<a href=\"https://x.y\">z</a>"), "<a href=\"https://x.y\">z</a>");
        assert_eq!(drop_local_links("<a href=\"/x\">끝 없음"), "끝 없음");
    }

    #[test]
    fn page_shows_title_body_and_end() {
        let view =
            engram_core::json::loads(r#"{"title": "<제목>", "body": "본문", "expires_at": "2026-12-14T12:00:00+09:00", "images": []}"#)
                .unwrap();
        let html = page_html(&view, T);
        assert!(html.contains("<title>&lt;제목&gt;</title>") && html.contains("<h1>&lt;제목&gt;</h1>"), "{html}");
        assert!(html.contains("2026-12-14까지") && html.contains("<p>본문</p>") && html.contains("noindex"), "{html}");
        let forever = engram_core::json::loads(r#"{"title": "t", "body": "", "expires_at": null}"#).unwrap();
        assert!(!page_html(&forever, T).contains("까지"));
    }

    #[test]
    fn css_has_no_fonts_to_fetch() {
        let c = css();
        assert!(!c.contains("@font-face") && !c.contains("url(") && c.contains("--text-1") && c.contains(".share"), "{}", c.len());
    }

    #[test]
    fn hex_and_config() {
        assert_eq!(hex_bytes("00ff10"), Some(vec![0, 255, 16]));
        assert_eq!((hex_bytes("0"), hex_bytes("zz")), (None, None));
        let raw: toml::Table = toml::from_str(
            "share_url = \"http://127.0.0.1:8771\"\n[db]\nhost = \"127.0.0.1\"\nport = 5432\nname = \"k\"\n\
             user = \"knowledge_app\"\npassword_file = \"a\"\n[share]\nuser = \"engram_share\"\npassword_file = \"b\"\n",
        )
        .unwrap();
        let (db, port) = share_db(&raw).unwrap();
        assert_eq!(
            (db["user"].as_str(), db["password_file"].as_str(), db["name"].as_str(), port),
            (Some("engram_share"), Some("b"), Some("k"), 8771)
        );
        for bad in ["[db]\nuser = \"x\"\n", "share_url = \"http://0.0.0.0:8770\"\n[share]\nuser = \"a\"\npassword_file = \"b\"\n[db]\n"] {
            assert!(share_db(&toml::from_str(bad).unwrap()).is_err(), "{bad}");
        }
    }
}
