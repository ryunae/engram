//! `engram-mcp-http`. Engram 읽기 MCP 의 바깥 문(Streamable HTTP). 인터넷에서 붙는 MCP 손님(맞춤 커넥터 등)이 쓰는 곳이라 stdio 쪽과 따로 돈다.
//!
//! - 127.0.0.1 의 한 포트(설정 `[mcp] url`, `http://127.0.0.1:<포트>`)만 듣는다. 바깥에는 443 HTTPS 입구(터널, 리버스 프록시 등)를 앞에 둔다.
//!   설정에 `[mcp]` 칸이 없으면 시작하지 않는다.
//! - 도구는 search, get, status, agenda, todos, brief 여섯뿐이다(`lib.rs` 의 `REMOTE_TOOLS`). 쓰기 도구는 없다. 같은 폴더의 `engram-cli` 를 띄우고, DB 에도 API 에도 직접 붙지 않는다.
//! - 받는 토큰은 하나다. `Authorization: Bearer egt_…` 의 sha256 이 설정 `[mcp] token_sha256` 과 같아야 한다(상수 시간 비교).
//!   그 토큰은 `remote` 범위로 만든다(`engram-token --scope remote`). 다른 봇의 토큰이 새어 이 문으로 와도 401 이다.
//!   API 가 끊김·만료·범위를 다시 보고, `remote` 범위에서 가릴 글을 거른다. 이 문은 글자만 나른다.
//! - 요청을 보는 순서(앞에서 걸리면 뒤는 보지 않는다): 경로(`/mcp`, `/`) 404 → `Host` 404 → 토큰 401 → `Origin`·`Sec-Fetch-Site` 403
//!   → POST 가 아니면 405 → 모르는 `MCP-Protocol-Version` 400 → 본문 64KB 초과 413 → 양 제한 429.
//!   401 에 `WWW-Authenticate` 는 붙이지 않는다(OAuth 가 없다).
//! - POST 하나에 JSON-RPC 메시지 하나. 요청이면 `application/json` 답 하나, 알림이면 202. SSE 와 세션 id 는 쓰지 않는다.
//! - 전역 잠금은 없다. 틀린 토큰은 그 요청만 401 이고 자식도 API 도 건드리지 않는다. 제한은 둘이고 서로 섞이지 않는다:
//!   토큰이 틀린 요청은 분당 30회를 넘으면 그 뒤 틀린 요청에만 429, 토큰이 맞는 요청은 분당 60회와 동시 4개.
//! - 자식(`engram-cli`)은 환경을 물려받지 않는다(PATH, HOME, 설정 경로, 방금 확인한 토큰만). 60초를 넘기면 죽인다.
//!   자식의 stderr 는 답에 싣지 않고 이 서버의 로그에만 남긴다. 도구 결과는 100,000자에서 자른다.
//! - 로그는 토큰이 맞은 요청마다 한 줄(시각, 요청 이름, 상태 코드, 걸린 시간, 답 글자 수)이다. 검색어, 번호, 토큰, 상대 주소는 적지 않는다.
//!   토큰이 틀렸거나 경로가 틀린 요청은 분마다 한 줄로 묶는다.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use engram_core::json::dumps;
use engram_mcp::{Door, NO_CLI, Remote, VERSIONS, cli_path, handle, label};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::http::request::Parts;
use hyper::{HeaderMap, Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

const USAGE: &str = "usage: engram-mcp-http [-h] --config CONFIG";
const PATHS: [&str; 2] = ["/mcp", "/"];
/// 본문의 끝. 넘으면 413.
const BODY_MAX: usize = 64 * 1024;
const BODY_WAIT: Duration = Duration::from_secs(10);
const HEADER_WAIT: Duration = Duration::from_secs(10);
const ACCEPT_WAIT: Duration = Duration::from_millis(200);
/// 함께 도는 자식 수. 넘으면 429.
const CHILDREN: usize = 4;
/// 토큰이 맞는 요청의 분당 한도.
const PER_MINUTE: u32 = 60;
/// 토큰이 틀린 요청의 분당 한도. 넘으면 틀린 요청에만 429.
const BAD_PER_MINUTE: u32 = 30;

/// 지금 분에 센 요청 수.
#[derive(Default)]
struct Window {
    minute: u64,
    ok: u32,
    bad: u32,
    missing: u32,
}

enum Seen {
    Ok,
    Bad,
    Missing,
}

struct App {
    cli: PathBuf,
    config: String,
    /// 바깥 이름(소문자). `Host` 가 이것과 같아야 한다.
    host: String,
    sha: [u8; 32],
    slots: Arc<Semaphore>,
    started: Instant,
    window: Mutex<Window>,
}

impl App {
    /// 이 요청까지 지금 분에 같은 종류가 몇 번 왔나. 분이 바뀌면 지난 분의 거절 수를 한 줄로 적는다.
    // ponytail: 지난 분의 줄은 다음 요청이 올 때 찍힌다. 아무도 안 오면 안 찍힌다. 제때 봐야 하면 타이머를 둔다
    fn count(&self, seen: Seen) -> u32 {
        let now = self.started.elapsed().as_secs() / 60;
        let mut w = self.window.lock().unwrap_or_else(|e| e.into_inner());
        if w.minute != now {
            if w.bad + w.missing > 0 {
                eprintln!("engram-mcp-http: 지난 분 거절 401 {}회, 404 {}회", w.bad, w.missing);
            }
            *w = Window { minute: now, ..Window::default() };
        }
        let n = match seen {
            Seen::Ok => &mut w.ok,
            Seen::Bad => &mut w.bad,
            Seen::Missing => &mut w.missing,
        };
        *n += 1;
        *n
    }
}

/// `Authorization: Bearer egt_<소문자 16진수 64자>` 의 토큰.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")?;
    let hex = raw.strip_prefix("egt_")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(raw)
}

/// 길이가 같은 두 값을 끝까지 비교한다(처음 다른 자리에서 멈추지 않는다).
fn same(a: &[u8; 32], b: &[u8]) -> bool {
    b.len() == 32 && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// 브라우저가 보낸 요청. 이 문의 손님은 서버라 `Origin` 을 달지 않는다.
fn from_browser(headers: &HeaderMap) -> bool {
    headers.contains_key("origin") || headers.get("sec-fetch-site").is_some_and(|v| v.as_bytes() != b"none")
}

/// 토큰까지 맞은 요청의 답. `(상태, 본문, 로그에 적을 이름)`.
async fn call(app: &Arc<App>, head: &Parts, body: Option<Bytes>, token: &str) -> (StatusCode, String, &'static str) {
    let no = |code: StatusCode| (code, String::new(), "-");
    if from_browser(&head.headers) {
        return no(StatusCode::FORBIDDEN);
    }
    if head.method != Method::POST {
        return no(StatusCode::METHOD_NOT_ALLOWED);
    }
    if let Some(v) = head.headers.get("mcp-protocol-version")
        && !v.to_str().is_ok_and(|v| VERSIONS.contains(&v))
    {
        return no(StatusCode::BAD_REQUEST);
    }
    let Some(body) = body else { return no(StatusCode::PAYLOAD_TOO_LARGE) };
    if app.count(Seen::Ok) > PER_MINUTE {
        return no(StatusCode::TOO_MANY_REQUESTS);
    }
    // 자리는 자식이 끝날 때까지 쥔다. 손님이 끊겨도 자식은 끝까지(60초 안에) 돌기 때문이다
    let Ok(slot) = app.slots.clone().try_acquire_owned() else { return no(StatusCode::TOO_MANY_REQUESTS) };
    let (app, remote) = (app.clone(), Remote { token: token.to_owned(), config: app.config.clone() });
    let done = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let door = Door { cli: &app.cli, remote: Some(&remote) };
        (label(&door, &body), handle(&door, &body))
    })
    .await;
    match done {
        Ok((name, Some(reply))) => (StatusCode::OK, dumps(&reply, false, false), name),
        Ok((name, None)) => (StatusCode::ACCEPTED, String::new(), name),
        Err(_) => no(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

async fn serve(app: Arc<App>, req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let t0 = Instant::now();
    let (head, body) = req.into_parts();
    // 본문은 늘 읽는다. 안 읽은 바이트가 남은 채 연결을 닫으면 상대가 답을 읽기 전에 끊길 수 있다(engram-share 와 같다)
    let body = tokio::time::timeout(BODY_WAIT, Limited::new(body, BODY_MAX).collect()).await;
    let body = body.ok().and_then(Result::ok).map(http_body_util::Collected::to_bytes);
    let host = head.headers.get("host").and_then(|v| v.to_str().ok()).unwrap_or("");
    let (code, text) = if !PATHS.contains(&head.uri.path()) || !host.eq_ignore_ascii_case(&app.host) {
        app.count(Seen::Missing);
        (StatusCode::NOT_FOUND, String::new())
    } else if let Some(token) = bearer(&head.headers).filter(|t| same(&app.sha, &Sha256::digest(t.as_bytes()))) {
        let (code, text, name) = call(&app, &head, body, token).await;
        let stamp = format!("{}{}", engram_core::local_stamp(), engram_core::local_zone());
        eprintln!("{stamp} {name} {} {}ms {}자", code.as_u16(), t0.elapsed().as_millis(), text.chars().count());
        (code, text)
    } else if app.count(Seen::Bad) > BAD_PER_MINUTE {
        (StatusCode::TOO_MANY_REQUESTS, String::new())
    } else {
        (StatusCode::UNAUTHORIZED, String::new())
    };
    let mut res = Response::builder().status(code).header("cache-control", "no-store").header("x-content-type-options", "nosniff");
    if code == StatusCode::OK {
        res = res.header("content-type", "application/json");
    }
    if code == StatusCode::METHOD_NOT_ALLOWED {
        res = res.header("allow", "POST");
    }
    Ok(res.body(Full::new(Bytes::from(text))).expect("상태 코드와 머리글이 고정이다"))
}

fn config_arg(mut it: impl Iterator<Item = String>) -> Result<Option<String>, String> {
    let mut config = None;
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return Ok(None),
            "--config" => config = Some(it.next().ok_or("argument --config: expected one argument")?),
            other => return Err(format!("unrecognized arguments: {other}")),
        }
    }
    Ok(Some(config.ok_or("the following arguments are required: --config")?))
}

/// `[mcp]` 의 `(포트, 바깥 이름, 토큰 sha256)`. 하나라도 없거나 틀리면 띄우지 않는다.
fn mcp_conf(raw: &toml::Table) -> Result<(u16, String, [u8; 32]), String> {
    let mcp = raw.get("mcp").and_then(toml::Value::as_table).ok_or("설정에 [mcp] 가 없어 시작하지 않음")?;
    let text = |k: &str| mcp.get(k).and_then(toml::Value::as_str).ok_or(format!("설정 mcp.{k} 가 없음"));
    let port = text("url")?
        .strip_prefix("http://127.0.0.1:")
        .and_then(|p| p.trim_end_matches('/').parse::<u16>().ok())
        .filter(|p| *p > 0)
        .ok_or("설정 mcp.url 은 http://127.0.0.1:<포트> 만")?;
    let host = text("host")?.trim().to_ascii_lowercase();
    if host.is_empty() {
        return Err("설정 mcp.host 가 비었음".to_owned());
    }
    let hex = text("token_sha256")?;
    let mut sha = [0u8; 32];
    if hex.len() != 64 || !hex.is_ascii() {
        return Err("설정 mcp.token_sha256 은 16진수 64자".to_owned());
    }
    for (i, b) in sha.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| "설정 mcp.token_sha256 은 16진수 64자")?;
    }
    Ok((port, host, sha))
}

fn main() -> ExitCode {
    let config = match config_arg(std::env::args().skip(1)) {
        Ok(Some(c)) => c,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(m) => {
            eprintln!("{USAGE}\nengram-mcp-http: error: {m}");
            return ExitCode::from(2);
        }
    };
    let (port, host, sha) = match engram_core::config::load_config(&config).and_then(|raw| mcp_conf(&raw)) {
        Ok(x) => x,
        Err(m) => {
            eprintln!("engram-mcp-http: {m}");
            return ExitCode::from(2);
        }
    };
    let Some(cli) = cli_path() else {
        eprintln!("{NO_CLI}");
        return ExitCode::from(1);
    };
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("engram-mcp-http: {e}");
            return ExitCode::from(1);
        }
    };
    rt.block_on(async move {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("engram-mcp-http: {addr} 를 못 엶: {e}");
                return ExitCode::from(1);
            }
        };
        eprintln!("engram-mcp-http: http://{addr}/mcp 듣는 중");
        let app = Arc::new(App {
            cli,
            config,
            host,
            sha,
            slots: Arc::new(Semaphore::new(CHILDREN)),
            started: Instant::now(),
            window: Mutex::default(),
        });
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

    #[test]
    fn tokens_and_conf() {
        let token = format!("egt_{}", "a1".repeat(32));
        let mut h = HeaderMap::new();
        assert_eq!(bearer(&h), None);
        for bad in [
            token.clone(),
            format!("bearer {token}"),
            format!("Bearer {}", token.to_uppercase()),
            format!("Bearer {token}0"),
            "Bearer x".into(),
        ] {
            h.insert("authorization", bad.parse().unwrap());
            assert_eq!(bearer(&h), None, "{bad}");
        }
        h.insert("authorization", format!("Bearer {token}").parse().unwrap());
        assert_eq!(bearer(&h), Some(token.as_str()));

        let sha: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        assert!(same(&sha, &sha));
        assert!(!same(&sha, &sha[..31]));
        let mut other = sha;
        other[31] ^= 1;
        assert!(!same(&sha, &other));

        let hex: String = sha.iter().map(|b| format!("{b:02x}")).collect();
        let conf = |url: &str, host: &str, hex: &str| {
            mcp_conf(&toml::from_str(&format!("[mcp]\nurl = \"{url}\"\nhost = \"{host}\"\ntoken_sha256 = \"{hex}\"\n")).unwrap())
        };
        assert_eq!(conf("http://127.0.0.1:8771", "MCP.Example.com", &hex), Ok((8771, "mcp.example.com".to_owned(), sha)));
        for url in ["http://0.0.0.0:8771", "http://localhost:8771", "https://127.0.0.1:8771", "http://127.0.0.1:0", "http://127.0.0.1"] {
            assert!(conf(url, "a.example", &hex).is_err(), "{url}");
        }
        assert!(conf("http://127.0.0.1:8771", "", &hex).is_err());
        assert!(conf("http://127.0.0.1:8771", "a.example", &hex[1..]).is_err());
        assert!(conf("http://127.0.0.1:8771", "a.example", &hex.replace('a', "g")).is_err());
        assert!(mcp_conf(&toml::Table::new()).unwrap_err().contains("[mcp]"));
    }
}
