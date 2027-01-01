//! `engram-mcp-http`. Engram MCP 의 바깥 문(Streamable HTTP). 인터넷에서 붙는 MCP 손님(맞춤 커넥터 등)이 쓰는 곳이라 stdio 쪽과 따로 돈다.
//!
//! - 127.0.0.1 의 한 포트(설정 `[mcp] url`, `http://127.0.0.1:<포트>`)만 듣는다. 바깥에는 HTTPS 입구(터널, 리버스 프록시 등)를 앞에 둔다.
//!   설정에 `[mcp]` 칸이 없으면 시작하지 않는다.
//! - 도구는 읽기 여섯(search, get, status, agenda, todos, brief)이 기본이다. 설정에 `actor` 와 `write_token_file` 이 있으면
//!   작업판 여섯(work_list, work_add, work_post, work_claim, work_done, work_report)을 더 연다(`lib.rs` 의 `REMOTE_READS`, `REMOTE_WORK`).
//!   `puts`(meal_put, ledger_inbox_put)에 적은 넣기 도구는 쓰기 토큰으로 띄운다. 넣기만 하고 읽지 못한다(`REMOTE_PUTS`).
//!   같은 폴더의 `engram-cli` 를 띄우고, DB 에도 API 에도 직접 붙지 않는다.
//! - 손님 확인은 두 가지이고 하나 이상 있어야 한다.
//!   고정 토큰: `Authorization: Bearer egt_…` 의 sha256 이 `[mcp] token_sha256` 과 같아야 한다(상수 시간 비교). 그 토큰은 `remote` 범위로 만들고
//!   읽기에 그대로 쓴다. 다른 봇의 토큰이 새어 이 문으로 와도 401 이다.
//!   OAuth(`[mcp.oauth]`, `oauth.rs`): claude.ai 맞춤 커넥터가 쓴다. 접근 토큰(`ema_…`)이 맞으면 읽기에는 `read_token_file` 의 remote 토큰을 쓴다.
//!   허락 화면은 이 문과 다른 포트(`consent_url`)에만 있다. 그 포트는 tailnet 안(`tailscale serve`)에만 걸고 인터넷(Funnel)에는 걸지 않는다.
//!   허락은 `X-Forwarded-For` 의 tailnet 주소를 `tailscale whois` 로 물어 등록 기기(`devices`, 없으면 `[status] edit_devices`)일 때만 받는다.
//! - 쓰기는 손님이 누구든 설정의 이름표(`actor`)와 work 범위 토큰(`write_token_file`)으로만 한다. remote 범위가 든 토큰은 API 가 쓰기를 막으니 둘은 따로 만든다.
//!   API 가 끊김·만료·범위를 다시 보고, `remote` 범위에서 가릴 글을 거른다. 이 문은 글자만 나른다.
//! - 앱(`[mcp.apps.<이름>]`): Claude 말고 다른 에이전트 앱이 붙는 칸이다. 앱마다 읽기 토큰, 이름표와 쓰기 토큰, 돌아갈 곳, 도구, 하루 한도가 따로다.
//!   손님 확인은 OAuth(돌아갈 곳이 그 앱의 것과 글자 그대로 같은 손님)나 고정 키(`Authorization: Bearer emk_…`, 설정에는 sha256 만)다.
//!   `off = true` 나 칸을 지우고 다시 띄우면 그 앱만 끊긴다(그 앱의 OAuth 손님과 허락도 지운다). 이름표는 API 가 바깥 이름표로 본다(가린 프로젝트와 일은 없는 것).
//!   등록을 거절한 돌아갈 곳은 로그에 한 줄로 남긴다. 주인이 그 값을 보고 앱 칸에 그대로 적는다(앞부분 맞추기는 하지 않는다).
//! - `allow_from`(CIDR 목록)이 있으면 바깥 문의 요청은 `X-Forwarded-For` 한 값이 그 안일 때만 받는다(앤트로픽 나가는 주소 등). 없으면 보지 않는다.
//! - 요청을 보는 순서(앞에서 걸리면 뒤는 보지 않는다): 경로 404 → `Host` 404 → `allow_from` 403 → (OAuth 길) → 토큰 401 → `Origin`·`Sec-Fetch-Site` 403
//!   → POST 가 아니면 405 → 모르는 `MCP-Protocol-Version` 400 → 본문 64KB 초과 413 → 양 제한 429.
//!   401 의 `WWW-Authenticate` 는 OAuth 가 있을 때만 붙인다(보호 자원 정보 주소).
//! - POST 하나에 JSON-RPC 메시지 하나. 요청이면 `application/json` 답 하나, 알림이면 202. SSE 와 세션 id 는 쓰지 않는다.
//! - 전역 잠금은 없다. 틀린 토큰은 그 요청만 401 이고 자식도 API 도 건드리지 않는다. 제한은 둘이고 서로 섞이지 않는다:
//!   토큰이 틀린 요청(토큰 길의 실패 포함)은 분당 30회를 넘으면 그 뒤 틀린 요청에만 429, 토큰이 맞는 요청은 앱마다 분당 60회(앱 설정 `per_day` 가 있으면
//!   하루(UTC, 한국 시각 9시에 다시 셈)에도 그만큼), 동시 자식은 모두 합쳐 4개. 손님 등록은 분당 10회.
//! - 자식(`engram-cli`)은 환경을 물려받지 않는다(PATH, HOME, 설정 경로, 그 부름의 토큰, 작업판 쓰기에 `thread` 를 주면 그 세션만). 60초를 넘기면 죽인다.
//!   자식의 stderr 는 답에 싣지 않고 이 서버의 로그에만 남긴다. 도구 결과는 100,000자에서 자른다.
//! - 로그는 토큰이 맞은 요청마다 한 줄(시각, 앱, 요청 이름, 상태 코드, 걸린 시간, 답 글자 수)이다. 검색어, 번호, 토큰, 상대 주소는 적지 않는다.
//!   허락 화면의 허락·거절은 앱과 기기 이름과 함께 한 줄. 토큰이 틀렸거나 경로가 틀린 요청은 분마다 한 줄로 묶는다.
//! - 허락 화면은 허락·거절 뒤 303 이 아니라 바로 넘어가는 작은 화면(`<meta http-equiv="refresh">`)으로 돌려보낸다. 폼 전송 뒤의 넘김은 CSP `form-action` 이
//!   모든 단계를 보므로, 돌아갈 곳이 다시 다른 곳으로 넘기는 앱(제미나이의 중계 주소 등)에서 막힌다.
//! - `--new-key`(앱 고정 키 `emk_`)와 `--new-secret`(미리 등록한 손님의 비밀 `ems_`)은 새 값과 설정에 적을 sha256 을 찍고 끝난다.

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use engram_core::json::{Value, dumps, loads};
use engram_core::url::{parse_qs, unquote, urlsplit};
use engram_mcp::oauth::{self, ACCESS_PREFIX, Bad, CLAUDE, SECRET_PREFIX, Store};
use engram_mcp::{Door, NO_CLI, REMOTE_PUTS, REMOTE_READS, REMOTE_WORK, Remote, VERSIONS, Writer, cli_path, handle, label};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::http::request::Parts;
use hyper::{HeaderMap, Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

const USAGE: &str = "usage: engram-mcp-http [-h] (--config CONFIG | --new-key | --new-secret)";
/// 앱 고정 키의 머리.
const KEY_PREFIX: &str = "emk_";
/// 앱 설정 칸. 모르는 칸(틀린 철자 등)이 있으면 띄우지 않는다.
const APP_KEYS: [&str; 13] = [
    "label",
    "read_token_file",
    "actor",
    "write_token_file",
    "redirect_uris",
    "key_sha256",
    "client_id",
    "client_secret_sha256",
    "rotate_refresh",
    "tools",
    "puts",
    "per_day",
    "off",
];
const PATHS: [&str; 2] = ["/mcp", "/"];
const PRM: &str = "/.well-known/oauth-protected-resource";
const OAUTH_PATHS: [&str; 5] =
    [PRM, "/.well-known/oauth-protected-resource/mcp", "/.well-known/oauth-authorization-server", "/oauth/register", "/oauth/token"];
const AUTHORIZE: &str = "/oauth/authorize";
/// claude.ai 가 로그인 뒤 돌아오는 곳(공식 문서). 설정 `redirect_uris` 가 없으면 이것 하나만 받는다.
const CLAUDE_CALLBACK: &str = "https://claude.ai/api/mcp/auth_callback";
/// 본문의 끝. 넘으면 413.
const BODY_MAX: usize = 64 * 1024;
const BODY_WAIT: Duration = Duration::from_secs(10);
const HEADER_WAIT: Duration = Duration::from_secs(10);
const ACCEPT_WAIT: Duration = Duration::from_millis(200);
const WHOIS_WAIT: Duration = Duration::from_secs(3);
/// 함께 도는 자식 수. 넘으면 429.
const CHILDREN: usize = 4;
/// 토큰이 맞는 요청의 앱마다 분당 한도.
const PER_MINUTE: u32 = 60;
/// 토큰이 틀린 요청의 분당 한도. 넘으면 틀린 요청에만 429.
const BAD_PER_MINUTE: u32 = 30;
/// 손님 등록의 분당 한도.
const REGISTER_PER_MINUTE: u32 = 10;
/// 허락 화면 요청의 분당 한도.
const CONSENT_PER_MINUTE: u32 = 30;

/// 지금 분에 센 요청 수.
#[derive(Default)]
struct Window {
    minute: u64,
    bad: u32,
    missing: u32,
    outside: u32,
    register: u32,
    consent: u32,
}

enum Seen {
    Bad,
    Missing,
    Outside,
    Register,
    Consent,
}

/// CIDR 하나.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Net {
    ip: IpAddr,
    bits: u8,
}

impl Net {
    fn parse(s: &str) -> Option<Net> {
        let (ip, bits) = s.split_once('/')?;
        let (ip, bits): (IpAddr, u8) = (ip.parse().ok()?, bits.parse().ok()?);
        let max = if ip.is_ipv4() { 32 } else { 128 };
        (bits <= max && bits.to_string() == s.split_once('/')?.1).then_some(Net { ip, bits })
    }

    fn has(&self, ip: IpAddr) -> bool {
        match (self.ip, ip) {
            (IpAddr::V4(n), IpAddr::V4(a)) => {
                let mask = if self.bits == 0 { 0 } else { u32::MAX << (32 - self.bits) };
                u32::from(n) & mask == u32::from(a) & mask
            }
            (IpAddr::V6(n), IpAddr::V6(a)) => {
                let mask = if self.bits == 0 { 0 } else { u128::MAX << (128 - self.bits) };
                u128::from(n) & mask == u128::from(a) & mask
            }
            _ => false,
        }
    }
}

/// tailnet 주소(Tailscale 이 나눠 주는 범위).
fn tailnet(ip: IpAddr) -> bool {
    [Net { ip: IpAddr::from([100, 64, 0, 0]), bits: 10 }, Net { ip: "fd7a:115c:a1e0::".parse().expect("고정"), bits: 48 }]
        .iter()
        .any(|n| n.has(ip))
}

/// 앞 입구(`tailscale serve`)가 적은 손님 주소. 머리가 꼭 하나이고 값도 주소 하나여야 한다(이어 붙인 목록은 받지 않는다).
fn forwarded(headers: &HeaderMap) -> Option<IpAddr> {
    let mut all = headers.get_all("x-forwarded-for").iter();
    let v = all.next()?.to_str().ok()?;
    if all.next().is_some() {
        return None;
    }
    let ip: IpAddr = v.parse().ok()?;
    (ip.to_string() == v).then_some(ip)
}

/// `[mcp.oauth]` 의 허락 화면 쪽.
struct Consent {
    /// 허락 화면 주소의 이름(소문자). `Host` 의 이름이 이것과 같아야 한다.
    host: String,
    /// 허락 화면 주소의 `scheme://이름[:포트]`. 허락 POST 의 `Origin` 이 이것과 같아야 한다.
    origin: String,
    devices: Vec<String>,
    tailscale: String,
}

struct Oauth {
    conf: oauth::Conf,
    consent: Consent,
    store: Mutex<Store>,
}

/// 설정 `[mcp]` 를 읽은 것. 토큰 파일은 아직 안 읽었다.
#[derive(Debug, PartialEq)]
struct Conf {
    port: u16,
    host: String,
    sha: Option<[u8; 32]>,
    read_token_file: Option<PathBuf>,
    /// (이름표, work 토큰 파일)
    writer: Option<(String, PathBuf)>,
    allow_from: Vec<Net>,
    oauth: Option<OauthConf>,
    /// `[mcp.apps.<이름>]`(꺼 둔 앱 포함, 이름 차례).
    apps: Vec<AppConf>,
    /// `[mcp] puts`: claude 손님이 쓰는 넣기 도구.
    puts: Vec<String>,
}

/// 설정 `[mcp.apps.<이름>]` 하나.
#[derive(Debug, PartialEq)]
struct AppConf {
    name: String,
    label: String,
    read_token_file: PathBuf,
    /// (이름표, work 토큰 파일)
    writer: Option<(String, PathBuf)>,
    /// OAuth 로 돌아갈 곳(글자 그대로). 비면 OAuth 로는 못 붙는다.
    redirects: Vec<String>,
    /// 고정 키(`emk_…`)의 sha256.
    key: Option<[u8; 32]>,
    preset: Option<oauth::Preset>,
    rotate: bool,
    tools: Option<Vec<String>>,
    /// 넣기 도구(`puts`, [`REMOTE_PUTS`] 안). 쓰기가 있어야 적는다.
    puts: Vec<String>,
    per_day: Option<u32>,
    off: bool,
}

#[derive(Debug, PartialEq)]
struct OauthConf {
    public: String,
    authorize: String,
    consent_port: u16,
    redirects: Vec<String>,
    state: PathBuf,
    devices: Vec<String>,
    tailscale: String,
}

/// 앱 하나의 지금 분과 오늘(UTC 날) 요청 수.
#[derive(Default)]
struct Used {
    minute: u64,
    n: u32,
    day: u64,
    d: u32,
}

/// 붙는 앱 하나(첫 칸은 늘 `claude`). 이름표·토큰·도구·한도가 앱마다 따로다.
struct Guest {
    name: String,
    label: String,
    /// 읽기 토큰(remote 범위). claude 의 고정 토큰 길은 손님이 보낸 토큰을 그대로 쓴다.
    read_token: Option<String>,
    writer: Option<(String, String)>,
    /// 고정 키의 sha256.
    key: Option<[u8; 32]>,
    tools: Option<Vec<String>>,
    puts: Vec<String>,
    per_day: Option<u32>,
    used: Mutex<Used>,
}

impl Guest {
    /// 이 요청까지 지금 분에 몇 번, 오늘 몇 번.
    fn bump(&self, minute: u64, day: u64) -> (u32, u32) {
        let mut u = self.used.lock().unwrap_or_else(|e| e.into_inner());
        if u.minute != minute {
            (u.minute, u.n) = (minute, 0);
        }
        if u.day != day {
            (u.day, u.d) = (day, 0);
        }
        u.n += 1;
        u.d += 1;
        (u.n, u.d)
    }

    fn open(&self, tool: &str) -> bool {
        self.tools.as_ref().is_none_or(|t| t.iter().any(|x| x == tool))
    }

    /// 허락 화면에 보일 이 앱의 범위.
    fn scope(&self) -> String {
        let mut out = String::new();
        match &self.tools {
            None => out.push_str("<li>읽기: 찾기, 항목, 일정, 할 일, 시작 안내(민감 태그와 가린 영역 빼고)</li>"),
            Some(t) => out.push_str(&format!("<li>도구: {}</li>", esc(&t.join(", ")))),
        }
        if let Some((actor, _)) = &self.writer
            && REMOTE_WORK.iter().any(|n| self.open(n))
        {
            out.push_str(&format!("<li>쓰기: 작업판 일 만들기, 잡기, 글, 끝내기(이름표 {})</li>", esc(actor)));
        }
        if let Some((actor, _)) = &self.writer
            && !self.puts.is_empty()
        {
            let what: Vec<&str> =
                self.puts.iter().map(|p| if p == "meal_put" { "식단" } else { "가계부 받은 내역(확인 뒤 장부)" }).collect();
            out.push_str(&format!("<li>넣기만: {}. 읽지는 못함(이름표 {})</li>", what.join(", "), esc(actor)));
        }
        out
    }
}

struct App {
    cli: PathBuf,
    config: String,
    /// 바깥 이름(소문자). `Host` 가 이것과 같아야 한다.
    host: String,
    sha: Option<[u8; 32]>,
    /// 첫 칸은 `claude`(`[mcp]` 의 읽기 토큰·이름표), 그 뒤는 켜진 `[mcp.apps.*]`.
    guests: Vec<Guest>,
    allow_from: Vec<Net>,
    oauth: Option<Oauth>,
    slots: Arc<Semaphore>,
    started: Instant,
    window: Mutex<Window>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl App {
    /// 이 요청까지 지금 분에 같은 종류가 몇 번 왔나. 분이 바뀌면 지난 분의 거절 수를 한 줄로 적는다.
    // ponytail: 지난 분의 줄은 다음 요청이 올 때 찍힌다. 아무도 안 오면 안 찍힌다. 제때 봐야 하면 타이머를 둔다
    fn count(&self, seen: Seen) -> u32 {
        let now = self.started.elapsed().as_secs() / 60;
        let mut w = self.window.lock().unwrap_or_else(|e| e.into_inner());
        if w.minute != now {
            if w.bad + w.missing + w.outside > 0 {
                eprintln!("engram-mcp-http: 지난 분 거절 401 {}회, 404 {}회, allow_from 밖 {}회", w.bad, w.missing, w.outside);
            }
            *w = Window { minute: now, ..Window::default() };
        }
        let n = match seen {
            Seen::Bad => &mut w.bad,
            Seen::Missing => &mut w.missing,
            Seen::Outside => &mut w.outside,
            Seen::Register => &mut w.register,
            Seen::Consent => &mut w.consent,
        };
        *n += 1;
        *n
    }

    fn store(&self) -> Option<std::sync::MutexGuard<'_, Store>> {
        Some(self.oauth.as_ref()?.store.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// `Authorization: Bearer egt_<소문자 16진수 64자>` 의 토큰.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")?;
    let hex = raw.strip_prefix("egt_")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(raw)
}

/// `Authorization: Bearer emk_<소문자 16진수 64자>`(앱 고정 키).
fn app_key(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")?;
    let hex = raw.strip_prefix(KEY_PREFIX)?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(raw)
}

/// 토큰 길의 `Authorization: Basic`(RFC 6749 2.3.1, id 와 비밀은 폼 글자로 적은 뒤 base64). 머리가 없으면 None, 모양이 틀리면 Err.
fn basic(headers: &HeaderMap) -> Result<Option<(String, String)>, ()> {
    let Some(v) = headers.get("authorization") else { return Ok(None) };
    let v = v.to_str().map_err(|_| ())?;
    let Some((scheme, rest)) = v.split_once(' ') else { return Err(()) };
    if !scheme.eq_ignore_ascii_case("basic") {
        return Err(());
    }
    let raw = String::from_utf8(STANDARD.decode(rest.trim()).map_err(|_| ())?).map_err(|_| ())?;
    let (id, secret) = raw.split_once(':').ok_or(())?;
    let form = |s: &str| unquote(&s.replace('+', " "));
    Ok(Some((form(id), form(secret))))
}

/// `Authorization: Bearer ema_…`(OAuth 접근 토큰). 모양은 `Store::check` 가 본다.
fn access(headers: &HeaderMap) -> Option<&str> {
    headers.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ").filter(|t| t.starts_with(ACCESS_PREFIX))
}

/// 길이가 같은 두 값을 끝까지 비교한다(처음 다른 자리에서 멈추지 않는다).
fn same(a: &[u8; 32], b: &[u8]) -> bool {
    b.len() == 32 && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// 브라우저가 보낸 요청. 이 문의 손님은 서버라 `Origin` 을 달지 않는다.
fn from_browser(headers: &HeaderMap) -> bool {
    headers.contains_key("origin") || headers.get("sec-fetch-site").is_some_and(|v| v.as_bytes() != b"none")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

struct Reply {
    code: StatusCode,
    ctype: Option<&'static str>,
    body: String,
    head: Vec<(&'static str, String)>,
}

impl Reply {
    fn empty(code: StatusCode) -> Reply {
        Reply { code, ctype: None, body: String::new(), head: Vec::new() }
    }

    fn json(code: StatusCode, v: &Value) -> Reply {
        Reply { code, ctype: Some("application/json"), body: dumps(v, false, false), head: Vec::new() }
    }

    fn oauth_error(code: StatusCode, e: &str) -> Reply {
        Reply::json(code, &Value::dict([("error", Value::str(e))]))
    }

    fn with(mut self, k: &'static str, v: String) -> Reply {
        self.head.push((k, v));
        self
    }

    fn response(self) -> Response<Full<Bytes>> {
        let mut res = Response::builder().status(self.code).header("cache-control", "no-store").header("x-content-type-options", "nosniff");
        if let Some(t) = self.ctype {
            res = res.header("content-type", t);
        }
        for (k, v) in self.head {
            res = res.header(k, v);
        }
        res.body(Full::new(Bytes::from(self.body))).expect("상태 코드와 머리글이 고정이다")
    }
}

/// 토큰까지 맞은 요청의 답. `(상태, 본문, 로그에 적을 이름)`. `guest` 는 `app.guests` 의 자리, `token` 은 자식의 읽기 토큰이다.
async fn call(app: &Arc<App>, head: &Parts, body: Option<Bytes>, guest: usize, token: String) -> (StatusCode, String, &'static str) {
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
    let g = &app.guests[guest];
    let (minute, day) = g.bump(app.started.elapsed().as_secs() / 60, now() / 86400);
    if minute > PER_MINUTE || g.per_day.is_some_and(|max| day > max) {
        return no(StatusCode::TOO_MANY_REQUESTS);
    }
    // 자리는 자식이 끝날 때까지 쥔다. 손님이 끊겨도 자식은 끝까지(60초 안에) 돌기 때문이다
    let Ok(slot) = app.slots.clone().try_acquire_owned() else { return no(StatusCode::TOO_MANY_REQUESTS) };
    let writer = g.writer.as_ref().map(|(actor, token)| Writer { actor: actor.clone(), token: token.clone() });
    let (app, remote) = (app.clone(), Remote { token, config: app.config.clone(), writer, tools: g.tools.clone(), puts: g.puts.clone() });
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

/// 바깥 문의 OAuth 길(정보 둘, 손님 등록, 토큰).
fn oauth_public(app: &App, o: &Oauth, head: &Parts, body: Option<Bytes>) -> Reply {
    let path = head.uri.path();
    if path.starts_with("/.well-known/") {
        if head.method != Method::GET {
            return Reply::empty(StatusCode::METHOD_NOT_ALLOWED).with("allow", "GET".to_owned());
        }
        let doc = if path.starts_with(PRM) { o.conf.protected() } else { o.conf.server() };
        return Reply::json(StatusCode::OK, &doc);
    }
    if head.method != Method::POST {
        return Reply::empty(StatusCode::METHOD_NOT_ALLOWED).with("allow", "POST".to_owned());
    }
    if from_browser(&head.headers) {
        return Reply::empty(StatusCode::FORBIDDEN);
    }
    let Some(body) = body else { return Reply::empty(StatusCode::PAYLOAD_TOO_LARGE) };
    let Some(mut store) = app.store() else { return Reply::empty(StatusCode::NOT_FOUND) };
    if path == "/oauth/register" {
        if app.count(Seen::Register) > REGISTER_PER_MINUTE {
            return Reply::empty(StatusCode::TOO_MANY_REQUESTS);
        }
        let Ok(parsed) = std::str::from_utf8(&body).map_err(|_| ()).and_then(|t| loads(t).map_err(|_| ())) else {
            return Reply::oauth_error(StatusCode::BAD_REQUEST, "invalid_client_metadata");
        };
        return match store.register(&parsed, &o.conf, now()) {
            Ok((v, name)) => {
                if let Err(e) = store.save() {
                    eprintln!("engram-mcp-http: {e}");
                }
                eprintln!("{} 손님 등록 {name}", stamp());
                Reply::json(StatusCode::CREATED, &v)
            }
            Err(Bad(e)) => {
                if e == "invalid_redirect_uri" {
                    // 주인이 이 값을 보고 그 앱 칸의 redirect_uris 에 그대로 적는다
                    eprintln!("{} 손님 등록 거절 돌아갈 곳 {}", stamp(), refused(&parsed));
                }
                Reply::oauth_error(StatusCode::BAD_REQUEST, e)
            }
        };
    }
    let Ok(text) = std::str::from_utf8(&body) else { return Reply::oauth_error(StatusCode::BAD_REQUEST, "invalid_request") };
    let Ok(basic) = basic(&head.headers) else {
        drop(store);
        if app.count(Seen::Bad) > BAD_PER_MINUTE {
            return Reply::empty(StatusCode::TOO_MANY_REQUESTS);
        }
        return Reply::oauth_error(StatusCode::UNAUTHORIZED, "invalid_client").with("www-authenticate", "Basic".to_owned());
    };
    match store.token(&parse_qs(text), basic.as_ref().map(|(i, s)| (i.as_str(), s.as_str())), &o.conf, now()) {
        Ok(v) => {
            if let Err(e) = store.save() {
                eprintln!("engram-mcp-http: {e}");
            }
            Reply::json(StatusCode::OK, &v).with("pragma", "no-cache".to_owned())
        }
        Err(Bad(e)) => {
            drop(store);
            if app.count(Seen::Bad) > BAD_PER_MINUTE {
                return Reply::empty(StatusCode::TOO_MANY_REQUESTS);
            }
            let code = if e == "invalid_client" { StatusCode::UNAUTHORIZED } else { StatusCode::BAD_REQUEST };
            let r = Reply::oauth_error(code, e);
            if e == "invalid_client" && basic.is_some() { r.with("www-authenticate", "Basic".to_owned()) } else { r }
        }
    }
}

/// 등록을 거절한 돌아갈 곳(로그 한 줄). 보낸 수와, 보이는 ASCII 만 받는 수(`MAX_REDIRECTS`)까지, 하나에 300자까지.
fn refused(body: &Value) -> String {
    let Value::Dict(d) = body else { return "없음".to_owned() };
    let Some(Value::List(l)) = d.get("redirect_uris") else { return "없음".to_owned() };
    let shown: Vec<String> = l
        .iter()
        .take(oauth::MAX_REDIRECTS)
        .map(|v| match v {
            Value::Str(s) => s.chars().filter(|c| c.is_ascii_graphic()).take(300).collect(),
            _ => "?".to_owned(),
        })
        .collect();
    if shown.is_empty() { "없음".to_owned() } else { format!("{}개: {}", l.len(), shown.join(" ")) }
}

fn stamp() -> String {
    format!("{}{}", engram_core::local_stamp(), engram_core::local_zone())
}

async fn serve(app: Arc<App>, req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let t0 = Instant::now();
    let (head, body) = req.into_parts();
    // 본문은 늘 읽는다. 안 읽은 바이트가 남은 채 연결을 닫으면 상대가 답을 읽기 전에 끊길 수 있다(engram-share 와 같다)
    let body = tokio::time::timeout(BODY_WAIT, Limited::new(body, BODY_MAX).collect()).await;
    let body = body.ok().and_then(Result::ok).map(http_body_util::Collected::to_bytes);
    let host = head.headers.get("host").and_then(|v| v.to_str().ok()).unwrap_or("");
    let path = head.uri.path();
    let known = PATHS.contains(&path) || (app.oauth.is_some() && OAUTH_PATHS.contains(&path));
    if !known || !host.eq_ignore_ascii_case(&app.host) {
        app.count(Seen::Missing);
        return Ok(Reply::empty(StatusCode::NOT_FOUND).response());
    }
    if !app.allow_from.is_empty() && !forwarded(&head.headers).is_some_and(|ip| app.allow_from.iter().any(|n| n.has(ip))) {
        app.count(Seen::Outside);
        return Ok(Reply::empty(StatusCode::FORBIDDEN).response());
    }
    if let Some(o) = app.oauth.as_ref().filter(|_| OAUTH_PATHS.contains(&path)) {
        return Ok(oauth_public(&app, o, &head, body).response());
    }
    // (앱 자리, 자식의 읽기 토큰)
    let child = if let Some(sha) = &app.sha
        && let Some(token) = bearer(&head.headers).filter(|t| same(sha, &Sha256::digest(t.as_bytes())))
    {
        Some((0, token.to_owned()))
    } else if let Some(key) = app_key(&head.headers) {
        let digest = Sha256::digest(key.as_bytes());
        app.guests.iter().position(|g| g.key.is_some_and(|k| same(&k, &digest))).and_then(|i| Some((i, app.guests[i].read_token.clone()?)))
    } else if let Some(token) = access(&head.headers) {
        let at = app.store().and_then(|s| s.check(token, now()).and_then(|name| app.guests.iter().position(|g| g.name == name)));
        at.and_then(|i| Some((i, app.guests[i].read_token.clone()?)))
    } else {
        None
    };
    let reply = if let Some((guest, token)) = child {
        let (code, text, name) = call(&app, &head, body, guest, token).await;
        let who = &app.guests[guest].name;
        eprintln!("{} {who} {name} {} {}ms {}자", stamp(), code.as_u16(), t0.elapsed().as_millis(), text.chars().count());
        let mut r = Reply { code, ctype: None, body: text, head: Vec::new() };
        if code == StatusCode::OK {
            r.ctype = Some("application/json");
        }
        if code == StatusCode::METHOD_NOT_ALLOWED {
            r = r.with("allow", "POST".to_owned());
        }
        r
    } else if app.count(Seen::Bad) > BAD_PER_MINUTE {
        Reply::empty(StatusCode::TOO_MANY_REQUESTS)
    } else {
        let r = Reply::empty(StatusCode::UNAUTHORIZED);
        match &app.oauth {
            // 손님이 이 주소를 읽고 로그인을 시작한다. 토큰을 보냈는데 틀렸으면 갱신하라는 뜻을 붙인다
            Some(o) => {
                let meta = o.conf.resource_metadata_url();
                let v = if head.headers.contains_key("authorization") {
                    format!("Bearer error=\"invalid_token\", resource_metadata=\"{meta}\"")
                } else {
                    format!("Bearer resource_metadata=\"{meta}\"")
                };
                r.with("www-authenticate", v)
            }
            None => r,
        }
    };
    Ok(reply.response())
}

/// `tailscale whois --json <주소>` 의 기기가 `devices`(StableID) 안이면 그 기기 이름이다.
fn device_of(tailscale: &str, ip: IpAddr, devices: &[String]) -> Result<String, &'static str> {
    if devices.is_empty() {
        return Err("no_devices");
    }
    let mut cmd = Command::new(tailscale);
    cmd.args(["whois", "--json", &ip.to_string()]);
    // 앱 안 CLI 는 TERM 이 없으면(launchd) GUI 를 띄우려다 실패한다
    cmd.env("TERM", std::env::var_os("TERM").filter(|t| !t.is_empty()).unwrap_or_else(|| "dumb".into()));
    let out = engram_core::proc::run(&mut cmd, WHOIS_WAIT).map_err(|_| "whois_failed")?;
    if !out.status.success() {
        return Err("whois_exit");
    }
    let got = engram_core::proc::text(&out.stdout).and_then(|t| loads(&t).ok());
    let node = match &got {
        Some(Value::Dict(d)) => match d.get("Node") {
            Some(Value::Dict(n)) => n,
            _ => return Err("whois_bad_json"),
        },
        _ => return Err("whois_bad_json"),
    };
    let (Some(Value::Str(sid)), Some(Value::Str(name))) = (node.get("StableID"), node.get("Name")) else { return Err("whois_bad_json") };
    if sid.is_empty() || !devices.contains(sid) {
        return Err("not_listed");
    }
    Ok(name.trim_end_matches('.').chars().filter(|c| c.is_ascii_alphanumeric() || ".-".contains(*c)).take(253).collect())
}

fn page(code: StatusCode, title: &str, inner: &str) -> Reply {
    page_with(code, title, inner, "")
}

/// `more` 는 `<head>` 에 더할 것(이미 글자를 가린 것)이다.
fn page_with(code: StatusCode, title: &str, inner: &str, more: &str) -> Reply {
    let body = format!(
        "<!doctype html><html lang=\"ko\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">{more}\
         <title>{t}</title><style>body{{font:16px/1.5 -apple-system,system-ui,sans-serif;margin:0;padding:24px;max-width:560px}}\
         h1{{font-size:20px;margin:0 0 16px}}ul{{padding-left:20px}}li{{margin:4px 0}}.row{{display:flex;gap:12px;margin-top:24px}}\
         button{{font:inherit;min-height:44px;padding:0 20px;border-radius:8px;border:1px solid #888;background:#fff;color:#111}}\
         button.pri{{background:#111;color:#fff;border-color:#111}}@media (prefers-color-scheme:dark){{body{{background:#111;color:#eee}}\
         button{{background:#222;color:#eee}}button.pri{{background:#eee;color:#111;border-color:#eee}}}}</style></head>\
         <body><h1>{t}</h1>{inner}</body></html>",
        t = esc(title)
    );
    Reply { code, ctype: Some("text/html; charset=utf-8"), body, head: Vec::new() }
}

/// 허락 화면 답의 보안 머리. 다른 사이트가 이 화면을 틀에 넣어 누르게 하지 못하게 한다.
/// `Referrer-Policy` 는 `same-origin` 이다. `no-referrer` 면 브라우저가 허락 글(POST)에 `Origin: null` 을 붙여(Fetch 표준)
/// `Origin` 검사에 늘 막힌다. `same-origin` 은 같은 곳에만 주소를 보내니, 돌아가는 앱에는 허락 화면 주소가 가지 않는다.
/// 폼은 이 화면에만 보낸다(`form-action 'self'`). 앱으로 돌아가는 것은 폼의 넘김이 아니라 [`relay`] 화면이 한다.
fn guarded(r: Reply) -> Reply {
    r.with("x-frame-options", "DENY".to_owned()).with("referrer-policy", "same-origin".to_owned()).with(
        "content-security-policy",
        "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; form-action 'self'".to_owned(),
    )
}

/// 허락·거절 뒤 앱으로 바로 넘기는 화면. 303 으로 넘기면 브라우저가 그 뒤의 넘김(앱의 중계 주소가 또 넘기는 것)까지
/// `form-action` 으로 보고 막는다(제미나이 포럼에 같은 일이 적혀 있다). 이 화면은 폼 전송의 넘김이 아니라 새 이동이라 막히지 않는다.
fn relay(to: &str, allow: bool) -> Reply {
    let u = esc(to);
    let title = if allow { "허락했어요" } else { "거절했어요" };
    let more = format!("<meta http-equiv=\"refresh\" content=\"0;url={u}\">");
    guarded(page_with(StatusCode::OK, title, &format!("<p><a href=\"{u}\">돌아가기</a></p>"), &more))
}

/// 허락 화면(tailnet 안). GET 은 요청을 보고 화면을, POST 는 등록 기기에서 누른 허락·거절을 받는다.
async fn consent(app: Arc<App>, req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    let (head, body) = req.into_parts();
    let body = tokio::time::timeout(BODY_WAIT, Limited::new(body, BODY_MAX).collect()).await;
    let body = body.ok().and_then(Result::ok).map(http_body_util::Collected::to_bytes);
    let Some(o) = app.oauth.as_ref() else { return Ok(Reply::empty(StatusCode::NOT_FOUND).response()) };
    let host = head.headers.get("host").and_then(|v| v.to_str().ok()).and_then(|h| urlsplit(&format!("//{h}")).ok()?.hostname());
    if head.uri.path() != AUTHORIZE || host.as_deref() != Some(o.consent.host.as_str()) {
        app.count(Seen::Missing);
        return Ok(Reply::empty(StatusCode::NOT_FOUND).response());
    }
    if app.count(Seen::Consent) > CONSENT_PER_MINUTE {
        return Ok(Reply::empty(StatusCode::TOO_MANY_REQUESTS).response());
    }
    let wrong = |code, why: &str| guarded(page(code, "Engram 연결", &format!("<p>{}</p>", esc(why))));
    let reply = match head.method {
        Method::GET => {
            let q = parse_qs(head.uri.query().unwrap_or(""));
            let mut store = o.store.lock().unwrap_or_else(|e| e.into_inner());
            match store.ask(&q, &o.conf, now()) {
                Ok(id) => {
                    let asked = store.asked(&id, now());
                    let back = asked.and_then(|a| urlsplit(&a.redirect).ok()?.hostname()).unwrap_or_default();
                    let guest = asked.and_then(|a| app.guests.iter().find(|g| g.name == a.app)).unwrap_or(&app.guests[0]);
                    let inner = format!(
                        "<p>돌아갈 곳: <b>{}</b></p><p>방금 {label} 에서 직접 연결을 누른 게 아니면 거절하세요.</p><ul>{}</ul>\
                         <form method=\"post\" action=\"{AUTHORIZE}\"><input type=\"hidden\" name=\"req\" value=\"{}\"><div class=\"row\">\
                         <button class=\"pri\" name=\"decision\" value=\"allow\">허락</button><button name=\"decision\" value=\"deny\">거절</button></div></form>",
                        esc(&back),
                        guest.scope(),
                        esc(&id),
                        label = esc(&guest.label)
                    );
                    guarded(page(StatusCode::OK, &format!("{} 연결 허락", guest.label), &inner))
                }
                Err(r) => {
                    // 칸 이름만 남긴다. 값(state, code_challenge 등)은 손님이 정한 글자라 남기지 않는다
                    eprintln!("{} 허락 화면 거절 칸 {}", stamp(), r.field);
                    wrong(StatusCode::BAD_REQUEST, r.shown)
                }
            }
        }
        Method::POST => 'post: {
            // 다른 사이트의 글이 이 화면으로 허락을 보내지 못하게 한다
            if head.headers.get("origin").and_then(|v| v.to_str().ok()) != Some(o.consent.origin.as_str())
                || head.headers.get("sec-fetch-site").is_some_and(|v| v.as_bytes() != b"same-origin")
            {
                break 'post wrong(StatusCode::FORBIDDEN, "다른 곳에서 온 요청이에요");
            }
            let form = body.as_deref().and_then(|b| std::str::from_utf8(b).ok()).map(parse_qs).unwrap_or_default();
            let one = |k: &str| match form.get(k).map(Vec::as_slice) {
                Some([v]) => Some(v.clone()),
                _ => None,
            };
            let (Some(id), Some(decision)) = (one("req"), one("decision").filter(|d| d == "allow" || d == "deny")) else {
                break 'post wrong(StatusCode::BAD_REQUEST, "요청 모양이 틀려요");
            };
            let Some(ip) = forwarded(&head.headers).filter(|ip| tailnet(*ip)) else {
                break 'post wrong(StatusCode::FORBIDDEN, "tailnet 안의 등록 기기에서만 허락할 수 있어요");
            };
            let (tailscale, devices) = (o.consent.tailscale.clone(), o.consent.devices.clone());
            let who = tokio::task::spawn_blocking(move || device_of(&tailscale, ip, &devices)).await.unwrap_or(Err("whois_failed"));
            let name = match who {
                Ok(name) => name,
                Err(why) => {
                    eprintln!("{} 허락 화면 거절 {why}", stamp());
                    break 'post wrong(StatusCode::FORBIDDEN, "이 기기에서는 허락할 수 없어요. 등록한 기기에서 여세요");
                }
            };
            let allow = decision == "allow";
            let to = o.store.lock().unwrap_or_else(|e| e.into_inner()).decide(&id, allow, &o.conf, now());
            match to {
                Ok((to, which)) => {
                    eprintln!("{} {} {which} {name}", stamp(), if allow { "허락" } else { "거절" });
                    relay(&to, allow)
                }
                Err(why) => wrong(StatusCode::BAD_REQUEST, why),
            }
        }
        _ => Reply::empty(StatusCode::METHOD_NOT_ALLOWED).with("allow", "GET, POST".to_owned()),
    };
    Ok(reply.response())
}

#[derive(Debug, PartialEq)]
enum Cmd {
    Help,
    Serve(String),
    /// 새 값을 만들 머리(`emk_` 나 `ems_`)와 설정에 적을 칸 이름.
    New(&'static str, &'static str),
}

fn config_arg(mut it: impl Iterator<Item = String>) -> Result<Cmd, String> {
    let mut config = None;
    let mut new = None;
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return Ok(Cmd::Help),
            "--config" => config = Some(it.next().ok_or("argument --config: expected one argument")?),
            "--new-key" => new = Some(Cmd::New(KEY_PREFIX, "key_sha256")),
            "--new-secret" => new = Some(Cmd::New(SECRET_PREFIX, "client_secret_sha256")),
            other => return Err(format!("unrecognized arguments: {other}")),
        }
    }
    match (config, new) {
        (None, Some(n)) => Ok(n),
        (Some(c), None) => Ok(Cmd::Serve(c)),
        (Some(_), Some(_)) => Err("--config 와 --new-key·--new-secret 은 함께 쓰지 않음".to_owned()),
        (None, None) => Err("the following arguments are required: --config".to_owned()),
    }
}

/// `http://127.0.0.1:<포트>` 의 포트.
fn local_port(url: &str) -> Option<u16> {
    url.strip_prefix("http://127.0.0.1:").and_then(|p| p.trim_end_matches('/').parse::<u16>().ok()).filter(|p| *p > 0)
}

/// `https://이름[:포트]` 인지, 끝 `/` 와 경로가 없는지.
fn https_origin(s: &str) -> bool {
    urlsplit(s).is_ok_and(|u| {
        u.scheme.as_deref() == Some("https") && u.hostname().is_some() && u.port().is_ok() && u.path.is_empty() && u.query.is_none()
    }) && !s.contains('@')
}

/// 16진수 64자(sha256).
fn sha_hex(hex: &str, key: &str) -> Result<[u8; 32], String> {
    let mut sha = [0u8; 32];
    if hex.len() != 64 || !hex.is_ascii() {
        return Err(format!("설정 {key} 는 16진수 64자"));
    }
    for (i, b) in sha.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| format!("설정 {key} 는 16진수 64자"))?;
    }
    Ok(sha)
}

/// 돌아갈 곳 하나. https 이고, 이름이 있고, 보이는 ASCII 만이고, 조각(`#`)·별표·따옴표·꺾쇠가 없다(허락 뒤 화면의 주소 칸에 그대로 들어간다).
fn redirect_ok(r: &str) -> bool {
    r.starts_with("https://")
        && r.bytes().all(|b| b.is_ascii_graphic() && !b"#*\"'<>\\`{}|^".contains(&b))
        && urlsplit(r).is_ok_and(|u| u.hostname().is_some() && u.port().is_ok() && !u.netloc.unwrap_or_default().contains('@'))
}

fn actor_ok(a: &str) -> bool {
    a.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.()".contains(&b))
}

/// 넣기 도구 칸(`puts`). [`REMOTE_PUTS`] 안의 이름만, 겹침 없이. 쓰기 이름표가 있어야 적는다.
fn puts_conf(v: Option<&toml::Value>, key: &str, actor: &str, writer: bool) -> Result<Vec<String>, String> {
    let list = strings(v, key)?.unwrap_or_default();
    let known = |n: &String| n == "meal_put" || (n == "ledger_inbox_put" && cfg!(feature = "ledger"));
    if !list.iter().all(known) || (1..list.len()).any(|i| list[..i].contains(&list[i])) {
        return Err(format!("설정 {key} 는 넣기 도구 이름 목록({})", REMOTE_PUTS.join(", ")));
    }
    if !list.is_empty() && !writer {
        return Err(format!("설정 {key} 는 {actor} 가 있어야 씀"));
    }
    Ok(list)
}

fn strings(v: Option<&toml::Value>, key: &str) -> Result<Option<Vec<String>>, String> {
    let Some(v) = v else { return Ok(None) };
    let list = v.as_array().ok_or(format!("설정 {key} 는 글자 목록"))?;
    list.iter().map(|x| x.as_str().map(str::to_owned).ok_or(format!("설정 {key} 는 글자 목록"))).collect::<Result<Vec<_>, _>>().map(Some)
}

/// `[mcp]` 를 읽는다. 하나라도 없거나 틀리면 띄우지 않는다.
fn mcp_conf(raw: &toml::Table) -> Result<Conf, String> {
    let mcp = raw.get("mcp").and_then(toml::Value::as_table).ok_or("설정에 [mcp] 가 없어 시작하지 않음")?;
    let text = |k: &str| mcp.get(k).and_then(toml::Value::as_str).ok_or(format!("설정 mcp.{k} 가 없음"));
    let maybe = |k: &str| match mcp.get(k) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(|s| Some(s.trim().to_owned()))
            .ok_or(format!("설정 mcp.{k} 는 빈 글자가 아닌 글자")),
    };
    let port = local_port(text("url")?).ok_or("설정 mcp.url 은 http://127.0.0.1:<포트> 만")?;
    let host = text("host")?.trim().to_ascii_lowercase();
    if host.is_empty() {
        return Err("설정 mcp.host 가 비었음".to_owned());
    }
    let sha = maybe("token_sha256")?.map(|hex| sha_hex(&hex, "mcp.token_sha256")).transpose()?;
    let writer = match (maybe("actor")?, maybe("write_token_file")?) {
        (Some(a), Some(f)) if actor_ok(&a) => Some((a, engram_core::expand(&f))),
        (Some(_), Some(_)) => return Err("설정 mcp.actor 는 영문·숫자·-_.() 만".to_owned()),
        (None, None) => None,
        _ => return Err("설정 mcp.actor 와 mcp.write_token_file 은 함께 적음".to_owned()),
    };
    let allow_from = strings(mcp.get("allow_from"), "mcp.allow_from")?
        .unwrap_or_default()
        .iter()
        .map(|s| Net::parse(s).ok_or(format!("설정 mcp.allow_from 의 {s} 는 CIDR 이 아님")))
        .collect::<Result<Vec<_>, _>>()?;
    let read_token_file = maybe("read_token_file")?.map(|f| engram_core::expand(&f));
    let oauth = match mcp.get("oauth") {
        None => None,
        Some(t) => {
            let t = t.as_table().ok_or("설정 mcp.oauth 는 표")?;
            let text = |k: &str| {
                t.get(k).and_then(toml::Value::as_str).map(str::trim).filter(|s| !s.is_empty()).ok_or(format!("설정 mcp.oauth.{k} 가 없음"))
            };
            let public = text("public_url")?.to_owned();
            if !https_origin(&public) {
                return Err("설정 mcp.oauth.public_url 은 https://이름[:포트] 만(끝 / 없이)".to_owned());
            }
            let authorize = text("authorize_url")?.to_owned();
            let a = urlsplit(&authorize).map_err(|_| "설정 mcp.oauth.authorize_url 이 주소가 아님")?;
            if a.scheme.as_deref() != Some("https")
                || a.hostname().is_none()
                || a.path != AUTHORIZE
                || a.query.is_some()
                || authorize.contains('@')
            {
                return Err(format!("설정 mcp.oauth.authorize_url 은 https://이름[:포트]{AUTHORIZE} 만"));
            }
            let consent_port = local_port(text("consent_url")?).ok_or("설정 mcp.oauth.consent_url 은 http://127.0.0.1:<포트> 만")?;
            if consent_port == port {
                return Err("설정 mcp.oauth.consent_url 은 mcp.url 과 다른 포트".to_owned());
            }
            let redirects = strings(t.get("redirect_uris"), "mcp.oauth.redirect_uris")?.unwrap_or_else(|| vec![CLAUDE_CALLBACK.to_owned()]);
            if redirects.is_empty() || !redirects.iter().all(|r| redirect_ok(r)) {
                return Err("설정 mcp.oauth.redirect_uris 는 https 주소 목록".to_owned());
            }
            let status = raw.get("status").and_then(toml::Value::as_table);
            let devices = match strings(t.get("devices"), "mcp.oauth.devices")? {
                Some(d) => d,
                None => strings(status.and_then(|s| s.get("edit_devices")), "status.edit_devices")?.unwrap_or_default(),
            };
            if devices.is_empty() {
                return Err("허락할 기기가 없음(mcp.oauth.devices 나 status.edit_devices 에 StableID)".to_owned());
            }
            let tailscale = t
                .get("tailscale_bin")
                .or_else(|| status.and_then(|s| s.get("tailscale_bin")))
                .and_then(toml::Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("tailscale")
                .to_owned();
            if read_token_file.is_none() {
                return Err("[mcp.oauth] 에는 mcp.read_token_file(remote 범위 토큰)이 있어야 함".to_owned());
            }
            Some(OauthConf {
                public,
                authorize,
                consent_port,
                redirects,
                state: engram_core::expand(text("state_file")?),
                devices,
                tailscale,
            })
        }
    };
    let puts = puts_conf(mcp.get("puts"), "mcp.puts", "mcp.actor", writer.is_some())?;
    let apps = apps_conf(mcp, oauth.as_ref(), writer.as_ref().map(|(a, _)| a.as_str()), sha)?;
    if sha.is_none() && oauth.is_none() && !apps.iter().any(|a| !a.off && a.key.is_some()) {
        return Err("설정 mcp.token_sha256 이나 [mcp.oauth] 나 앱 고정 키가 있어야 함".to_owned());
    }
    Ok(Conf { port, host, sha, read_token_file, writer, allow_from, oauth, apps, puts })
}

/// `[mcp.apps.<이름>]` 을 읽는다. 이름표·키·손님 id·돌아갈 곳은 앱끼리, 그리고 `[mcp]`·`[mcp.oauth]` 의 것과 겹치지 않아야 한다.
fn apps_conf(mcp: &toml::Table, oauth: Option<&OauthConf>, actor: Option<&str>, sha: Option<[u8; 32]>) -> Result<Vec<AppConf>, String> {
    let Some(apps) = mcp.get("apps") else { return Ok(Vec::new()) };
    let apps = apps.as_table().ok_or("설정 mcp.apps 는 표")?;
    let mut actors: Vec<String> = actor.into_iter().map(str::to_owned).collect();
    let mut keys: Vec<[u8; 32]> = sha.into_iter().collect();
    let mut redirects: Vec<String> = oauth.map(|o| o.redirects.clone()).unwrap_or_default();
    let mut clients: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (name, t) in apps {
        let at = |k: &str| format!("mcp.apps.{name}.{k}");
        if !(name.len() <= 32
            && name.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
            && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
            || name == CLAUDE
        {
            return Err(format!("설정 mcp.apps 의 이름 {name} 은 영문 소문자로 시작하는 소문자·숫자·- 32자까지(claude 빼고)"));
        }
        let t = t.as_table().ok_or(format!("설정 mcp.apps.{name} 은 표"))?;
        if let Some(k) = t.keys().find(|k| !APP_KEYS.contains(&k.as_str())) {
            return Err(format!("설정 {} 는 모르는 칸", at(k)));
        }
        let text = |k: &str| match t.get(k) {
            None => Ok(None),
            Some(v) => v
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| Some(s.to_owned()))
                .ok_or(format!("설정 {} 는 빈 글자가 아닌 글자", at(k))),
        };
        let flag = |k: &str, default: bool| match t.get(k) {
            None => Ok(default),
            Some(v) => v.as_bool().ok_or(format!("설정 {} 는 true 나 false", at(k))),
        };
        let label = text("label")?.unwrap_or_else(|| name.clone());
        if label.chars().count() > 40 || label.chars().any(char::is_control) {
            return Err(format!("설정 {} 는 40자까지", at("label")));
        }
        let read_token_file =
            engram_core::expand(&text("read_token_file")?.ok_or(format!("설정 {} 가 없음(remote 범위 토큰)", at("read_token_file")))?);
        let writer = match (text("actor")?, text("write_token_file")?) {
            (Some(a), Some(f)) if actor_ok(&a) => Some((a, engram_core::expand(&f))),
            (Some(_), Some(_)) => return Err(format!("설정 {} 는 영문·숫자·-_.() 만", at("actor"))),
            (None, None) => None,
            _ => return Err(format!("설정 {} 와 {} 는 함께 적음", at("actor"), at("write_token_file"))),
        };
        if let Some((a, _)) = &writer {
            if actors.contains(a) {
                return Err(format!("설정 {} 의 {a} 는 다른 칸의 이름표와 같음", at("actor")));
            }
            actors.push(a.clone());
        }
        let uris = strings(t.get("redirect_uris"), &at("redirect_uris"))?.unwrap_or_default();
        if uris.len() > 8 || !uris.iter().all(|r| redirect_ok(r)) {
            return Err(format!("설정 {} 는 https 주소 여덟 개까지(#·*·따옴표 없이)", at("redirect_uris")));
        }
        if !uris.is_empty() && oauth.is_none() {
            return Err(format!("설정 {} 는 [mcp.oauth] 가 있어야 씀", at("redirect_uris")));
        }
        for r in &uris {
            if redirects.contains(r) {
                return Err(format!("설정 {} 의 {r} 는 다른 앱의 돌아갈 곳과 같음", at("redirect_uris")));
            }
            redirects.push(r.clone());
        }
        let key = text("key_sha256")?.map(|h| sha_hex(&h, &at("key_sha256"))).transpose()?;
        if let Some(k) = key {
            if keys.contains(&k) {
                return Err(format!("설정 {} 는 다른 키·토큰과 같음", at("key_sha256")));
            }
            keys.push(k);
        }
        let preset = match (text("client_id")?, text("client_secret_sha256")?) {
            (None, None) => None,
            (None, Some(_)) => return Err(format!("설정 {} 는 {} 와 함께 적음", at("client_secret_sha256"), at("client_id"))),
            (Some(id), secret) => {
                let shape = (8..=200).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
                if !shape || id.starts_with("emc_") {
                    return Err(format!("설정 {} 는 영문·숫자·._- 8~200자(emc_ 로 시작하지 않음)", at("client_id")));
                }
                if uris.is_empty() {
                    return Err(format!("설정 {} 는 {} 가 있어야 씀", at("client_id"), at("redirect_uris")));
                }
                if clients.contains(&id) {
                    return Err(format!("설정 {} 는 다른 앱의 손님 id 와 같음", at("client_id")));
                }
                clients.push(id.clone());
                let secret = secret
                    .map(|h| sha_hex(&h, &at("client_secret_sha256")).map(|b| b.iter().map(|x| format!("{x:02x}")).collect()))
                    .transpose()?;
                Some(oauth::Preset { id, secret })
            }
        };
        let tools = strings(t.get("tools"), &at("tools"))?;
        if let Some(list) = &tools {
            if list.is_empty() || !list.iter().all(|n| REMOTE_READS.contains(&n.as_str()) || REMOTE_WORK.contains(&n.as_str())) {
                return Err(format!(
                    "설정 {} 는 바깥 문 도구 이름 목록({}, {})",
                    at("tools"),
                    REMOTE_READS.join(", "),
                    REMOTE_WORK.join(", ")
                ));
            }
            if writer.is_none() && list.iter().any(|n| REMOTE_WORK.contains(&n.as_str())) {
                return Err(format!("설정 {} 의 작업판 도구는 {} 가 있어야 씀", at("tools"), at("actor")));
            }
        }
        let puts = puts_conf(t.get("puts"), &at("puts"), &at("actor"), writer.is_some())?;
        let per_day = match t.get("per_day") {
            None => None,
            Some(v) => Some(
                v.as_integer()
                    .filter(|n| (1..=100_000).contains(n))
                    .map(|n| n as u32)
                    .ok_or(format!("설정 {} 는 1~100000", at("per_day")))?,
            ),
        };
        let off = flag("off", false)?;
        if !off && key.is_none() && uris.is_empty() {
            return Err(format!("설정 mcp.apps.{name} 은 key_sha256 이나 redirect_uris 가 있어야 함(끄려면 off = true)"));
        }
        out.push(AppConf {
            name: name.clone(),
            label,
            read_token_file,
            writer,
            redirects: uris,
            key,
            preset,
            rotate: flag("rotate_refresh", true)?,
            tools,
            puts,
            per_day,
            off,
        });
    }
    Ok(out)
}

/// 토큰 파일의 첫 줄(`egt_…`).
fn token_file(path: &Path, what: &str) -> Result<String, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("{what} 토큰 파일을 못 읽음: {e}"))?;
    let t = raw.lines().next().unwrap_or("").trim().to_owned();
    let hex = t.strip_prefix("egt_").unwrap_or("");
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(format!("{what} 토큰 파일의 첫 줄이 egt_ 토큰이 아님"));
    }
    Ok(t)
}

async fn listen(addr: SocketAddr) -> Result<TcpListener, ExitCode> {
    TcpListener::bind(addr).await.map_err(|e| {
        eprintln!("engram-mcp-http: {addr} 를 못 엶: {e}");
        ExitCode::from(1)
    })
}

/// 한 포트의 연결을 받아 `f` 로 답한다.
async fn accept<F, Fut>(listener: TcpListener, app: Arc<App>, f: F)
where
    F: Fn(Arc<App>, Request<Incoming>) -> Fut + Copy + Send + Sync + 'static,
    Fut: std::future::Future<Output = Result<Response<Full<Bytes>>, Infallible>> + Send + 'static,
{
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            tokio::time::sleep(ACCEPT_WAIT).await;
            continue;
        };
        let app = app.clone();
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |req| f(app.clone(), req));
            let mut conn = hyper::server::conn::http1::Builder::new();
            conn.keep_alive(false).timer(TokioTimer::new()).header_read_timeout(HEADER_WAIT);
            let _ = conn.serve_connection(TokioIo::new(stream), service).await;
        });
    }
}

/// 띄울 준비. `(몸통, 바깥 문 포트, 허락 화면 포트)`.
fn build(config: &str) -> Result<(App, u16, Option<u16>), String> {
    let conf = engram_core::config::load_config(config).and_then(|raw| mcp_conf(&raw))?;
    let read_token = conf.read_token_file.as_deref().map(|p| token_file(p, "mcp.read_token_file")).transpose()?;
    let writer = match &conf.writer {
        Some((actor, path)) => Some((actor.clone(), token_file(path, "mcp.write_token_file")?)),
        None => None,
    };
    let guest = |name: &str, label: &str, read_token, writer, key, tools, puts, per_day| Guest {
        name: name.to_owned(),
        label: label.to_owned(),
        read_token,
        writer,
        key,
        tools,
        puts,
        per_day,
        used: Mutex::default(),
    };
    let mut guests = vec![guest(CLAUDE, "Claude", read_token, writer, None, None, conf.puts.clone(), None)];
    for a in conf.apps.iter().filter(|a| !a.off) {
        let read = token_file(&a.read_token_file, &format!("mcp.apps.{}.read_token_file", a.name))?;
        let writer = match &a.writer {
            Some((actor, path)) => Some((actor.clone(), token_file(path, &format!("mcp.apps.{}.write_token_file", a.name))?)),
            None => None,
        };
        guests.push(guest(&a.name, &a.label, Some(read), writer, a.key, a.tools.clone(), a.puts.clone(), a.per_day));
    }
    // 토큰은 앱마다 따로다. 읽기 토큰과 쓰기 토큰도 따로다(remote 범위가 들면 API 가 쓰기를 막음). 하나만 끊을 수 있어야 한다
    let mut seen: Vec<&String> = Vec::new();
    for g in &guests {
        for t in g.read_token.iter().chain(g.writer.iter().map(|(_, t)| t)) {
            if seen.contains(&t) {
                return Err(format!("토큰 파일 둘이 같은 토큰({})이어야 하지 않음. 읽기와 쓰기, 앱마다 다른 토큰을 씀", g.name));
            }
            seen.push(t);
        }
    }
    let (oauth, consent_port) = match conf.oauth {
        Some(o) => {
            let a = urlsplit(&o.authorize).map_err(|_| "authorize_url")?;
            let (host, netloc) = (a.hostname().unwrap_or_default(), a.netloc.unwrap_or_default());
            let mut store = Store::open(o.state.clone())?;
            let port = o.consent_port;
            let consent =
                Consent { host, origin: format!("https://{}", netloc.to_ascii_lowercase()), devices: o.devices, tailscale: o.tailscale };
            let mut apps = vec![oauth::App {
                name: CLAUDE.to_owned(),
                label: "Claude".to_owned(),
                redirects: o.redirects,
                preset: None,
                rotate: true,
            }];
            for a in conf.apps.iter().filter(|a| !a.off && !a.redirects.is_empty()) {
                apps.push(oauth::App {
                    name: a.name.clone(),
                    label: a.label.clone(),
                    redirects: a.redirects.clone(),
                    preset: a.preset.clone(),
                    rotate: a.rotate,
                });
            }
            let conf = oauth::Conf { public: o.public, authorize: o.authorize, apps, state: o.state };
            // 빠졌거나 꺼진 앱의 손님과 허락은 여기서 끊긴다
            let (clients, grants) = store.prune(&conf);
            if clients + grants > 0 {
                store.save()?;
                eprintln!("engram-mcp-http: 설정에 없는 앱의 손님 {clients}, 허락 {grants} 지움");
            }
            (Some(Oauth { conf, consent, store: Mutex::new(store) }), Some(port))
        }
        None => (None, None),
    };
    let off: Vec<&str> = conf.apps.iter().filter(|a| a.off).map(|a| a.name.as_str()).collect();
    if !off.is_empty() {
        eprintln!("engram-mcp-http: 꺼 둔 앱 {}", off.join(", "));
    }
    let cli = cli_path().ok_or(NO_CLI)?;
    let app = App {
        cli,
        config: config.to_owned(),
        host: conf.host,
        sha: conf.sha,
        guests,
        allow_from: conf.allow_from,
        oauth,
        slots: Arc::new(Semaphore::new(CHILDREN)),
        started: Instant::now(),
        window: Mutex::default(),
    };
    Ok((app, conf.port, consent_port))
}

/// 시작 로그의 앱 하나. `claude(쓰기 claude-cloud, OAuth 허락 1)` 같은 꼴.
fn describe(app: &App, g: &Guest) -> String {
    let mut parts = vec![g.writer.as_ref().map_or("읽기만".to_owned(), |(a, _)| format!("쓰기 {a}"))];
    if let Some(o) = &app.oauth
        && o.conf.app(&g.name).is_some()
    {
        parts.push(format!("OAuth 허락 {}", app.store().map_or(0, |s| s.grants_of(&g.name))));
    }
    if g.key.is_some() {
        parts.push("키".to_owned());
    }
    if let Some(t) = &g.tools {
        parts.push(format!("도구 {}개", t.len()));
    }
    if !g.puts.is_empty() {
        parts.push(format!("넣기 {}", g.puts.join("·")));
    }
    if let Some(n) = g.per_day {
        parts.push(format!("하루 {n}회"));
    }
    format!("{}({})", g.name, parts.join(", "))
}

fn main() -> ExitCode {
    let config = match config_arg(std::env::args().skip(1)) {
        Ok(Cmd::Serve(c)) => c,
        Ok(Cmd::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Cmd::New(prefix, key)) => {
            // 값은 앱 설정 화면(비밀 칸)에 넣고, 설정 파일에는 sha256 만 적는다
            let Some((value, sha)) = oauth::new_value(prefix) else {
                eprintln!("engram-mcp-http: 난수를 못 읽음");
                return ExitCode::from(1);
            };
            println!("{value}\n{key} = \"{sha}\"");
            return ExitCode::SUCCESS;
        }
        Err(m) => {
            eprintln!("{USAGE}\nengram-mcp-http: error: {m}");
            return ExitCode::from(2);
        }
    };
    let (app, port, consent_port) = match build(&config) {
        Ok(x) => x,
        Err(m) if m == NO_CLI => {
            eprintln!("{NO_CLI}");
            return ExitCode::from(1);
        }
        Err(m) => {
            eprintln!("engram-mcp-http: {m}");
            return ExitCode::from(2);
        }
    };
    let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("engram-mcp-http: {e}");
            return ExitCode::from(1);
        }
    };
    rt.block_on(async move {
        let app = Arc::new(app);
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = match listen(addr).await {
            Ok(l) => l,
            Err(code) => return code,
        };
        if let Some(cp) = consent_port {
            let caddr = SocketAddr::from(([127, 0, 0, 1], cp));
            let clistener = match listen(caddr).await {
                Ok(l) => l,
                Err(code) => return code,
            };
            let grants = app.store().map_or(0, |s| s.grants());
            eprintln!("engram-mcp-http: 허락 화면 http://{caddr}{AUTHORIZE} 듣는 중(tailnet 안에만 걸 것), 허락 {grants}개");
            tokio::spawn(accept(clistener, app.clone(), consent));
        }
        let guests: Vec<String> = app.guests.iter().map(|g| describe(&app, g)).collect();
        eprintln!("engram-mcp-http: http://{addr}/mcp 듣는 중, 앱 {}", guests.join(", "));
        accept(listener, app, serve).await;
        ExitCode::SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tailnet 대역(100.64.0.0/10)의 `n` 번째 주소. 주소를 글로 적지 않는다(공개 저장소 경계 검사).
    fn cg(n: u32) -> String {
        std::net::Ipv4Addr::from(0x6440_0000 + n).to_string()
    }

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
        let c = conf("http://127.0.0.1:8771", "MCP.Example.com", &hex).unwrap();
        assert_eq!((c.port, c.host.as_str(), c.sha, c.writer, c.oauth), (8771, "mcp.example.com", Some(sha), None, None));
        for url in ["http://0.0.0.0:8771", "http://localhost:8771", "https://127.0.0.1:8771", "http://127.0.0.1:0", "http://127.0.0.1"] {
            assert!(conf(url, "a.example", &hex).is_err(), "{url}");
        }
        assert!(conf("http://127.0.0.1:8771", "", &hex).is_err());
        assert!(conf("http://127.0.0.1:8771", "a.example", &hex[1..]).is_err());
        assert!(conf("http://127.0.0.1:8771", "a.example", &hex.replace('a', "g")).is_err());
        assert!(mcp_conf(&toml::Table::new()).unwrap_err().contains("[mcp]"));
        // 손님 확인이 하나도 없으면 띄우지 않는다
        assert!(mcp_conf(&toml::from_str("[mcp]\nurl = \"http://127.0.0.1:8771\"\nhost = \"a.example\"\n").unwrap()).is_err());
    }

    const BASE: &str = "[mcp]\nurl = \"http://127.0.0.1:8771\"\nhost = \"mcp.example.com:10000\"\nread_token_file = \"/t/read\"\n";
    const OAUTH: &str = "[mcp.oauth]\npublic_url = \"https://mcp.example.com:10000\"\n\
                         authorize_url = \"https://door.example.ts.net:8774/oauth/authorize\"\nconsent_url = \"http://127.0.0.1:8774\"\n\
                         state_file = \"/t/oauth.json\"\n";

    fn parse(extra: &str, oauth: &str, status: &str) -> Result<Conf, String> {
        mcp_conf(&toml::from_str(&format!("{BASE}{extra}{oauth}{status}")).unwrap())
    }

    #[test]
    fn oauth_conf() {
        let status = "[status]\nedit_devices = [\"nPHONE\"]\ntailscale_bin = \"/x/tailscale\"\n";
        let c = parse("", OAUTH, status).unwrap();
        let o = c.oauth.unwrap();
        assert_eq!(
            (o.consent_port, o.redirects, o.devices, o.tailscale.as_str(), c.sha),
            (8774, vec![CLAUDE_CALLBACK.to_owned()], vec!["nPHONE".to_owned()], "/x/tailscale", None)
        );
        // 기기는 따로 적으면 그것만
        let own = OAUTH.to_owned() + "devices = [\"nMAC\"]\n";
        assert_eq!(parse("", &own, status).unwrap().oauth.unwrap().devices, ["nMAC"]);
        // 허락할 기기가 없거나, 읽기 토큰이 없거나, 같은 포트거나, 주소 모양이 틀리면 띄우지 않는다
        assert!(parse("", OAUTH, "").unwrap_err().contains("기기"));
        let no_read =
            mcp_conf(&toml::from_str(&format!("{}{OAUTH}{status}", BASE.replace("read_token_file = \"/t/read\"\n", ""))).unwrap());
        assert!(no_read.unwrap_err().contains("read_token_file"));
        for (from, to) in [
            ("http://127.0.0.1:8774", "http://127.0.0.1:8771"),
            ("https://mcp.example.com:10000\"", "https://mcp.example.com:10000/\""),
            ("https://mcp.example.com:10000\"", "http://mcp.example.com:10000\""),
            ("https://mcp.example.com:10000\"", "https://u@example.com:10000\""),
            ("8774/oauth/authorize", "8774/oauth/authorize?x=1"),
            ("8774/oauth/authorize", "8774/consent"),
            ("https://door.example", "http://door.example"),
        ] {
            assert!(parse("", &OAUTH.replace(from, to), status).is_err(), "{to}");
        }
    }

    #[test]
    fn writer_and_allow_from_conf() {
        let sha = format!("token_sha256 = \"{}\"\n", "0".repeat(64));
        let c =
            parse(&format!("{sha}actor = \"claude-cloud\"\nwrite_token_file = \"/t/work\"\nallow_from = [\"160.79.104.0/21\"]\n"), "", "")
                .unwrap();
        assert_eq!(c.writer, Some(("claude-cloud".to_owned(), PathBuf::from("/t/work"))));
        assert_eq!(c.allow_from, [Net { ip: IpAddr::from([160, 79, 104, 0]), bits: 21 }]);
        assert!(c.puts.is_empty());
        let w = format!("{sha}actor = \"claude-cloud\"\nwrite_token_file = \"/t/work\"\n");
        let c = parse(&format!("{w}puts = [\"meal_put\", \"ledger_inbox_put\"]\n"), "", "").unwrap();
        assert_eq!(c.puts, ["meal_put", "ledger_inbox_put"]);
        // 넣기 도구는 이름표가 있어야 하고, 아는 이름만 겹침 없이 받는다
        for bad in ["puts = [\"work_add\"]\n", "puts = [\"meal_put\", \"meal_put\"]\n", "puts = \"meal_put\"\n"] {
            assert!(parse(&format!("{w}{bad}"), "", "").is_err(), "{bad}");
        }
        assert!(parse(&format!("{sha}puts = [\"meal_put\"]\n"), "", "").unwrap_err().contains("mcp.actor"));
        for bad in [
            "actor = \"claude-cloud\"\n",
            "write_token_file = \"/t/work\"\n",
            "actor = \"a b\"\nwrite_token_file = \"/t/w\"\n",
            "allow_from = [\"160.79.104.0\"]\n",
            "allow_from = [\"160.79.104.0/33\"]\n",
            "allow_from = \"x\"\n",
        ] {
            assert!(parse(&format!("{sha}{bad}"), "", "").is_err(), "{bad}");
        }
    }

    const APP: &str = "[mcp.apps.gemini]\nread_token_file = \"/t/gemini-read\"\nactor = \"gemini\"\nwrite_token_file = \"/t/gemini-work\"\n\
                       redirect_uris = [\"https://oauth-redirect.googleusercontent.com/r/x\"]\nrotate_refresh = false\n";

    #[test]
    fn apps_conf() {
        let status = "[status]\nedit_devices = [\"nPHONE\"]\n";
        let main = "actor = \"claude-cloud\"\nwrite_token_file = \"/t/work\"\n";
        let c = parse(main, &format!("{OAUTH}{APP}"), status).unwrap();
        let g = &c.apps[0];
        assert_eq!(
            (g.name.as_str(), g.label.as_str(), g.writer.clone(), g.rotate, g.key, g.off, g.tools.clone(), g.per_day),
            ("gemini", "gemini", Some(("gemini".to_owned(), PathBuf::from("/t/gemini-work"))), false, None, false, None, None)
        );
        // 키만 있는 앱은 OAuth 없이도 되고, 문을 여는 유일한 길이어도 된다
        let hex = "ab".repeat(32);
        let keyed = format!(
            "[mcp.apps.pickle]\nlabel = \"Pickle\"\nread_token_file = \"/t/p\"\nactor = \"pickle\"\nwrite_token_file = \"/t/pw\"\n\
             key_sha256 = \"{hex}\"\ntools = [\"work_list\", \"work_add\"]\nper_day = 200\n"
        );
        let c = mcp_conf(&toml::from_str(&format!("{BASE}{keyed}")).unwrap()).unwrap();
        assert_eq!(
            (c.sha, c.apps[0].key.map(|k| k[0]), c.apps[0].per_day, c.apps[0].label.as_str()),
            (None, Some(0xab), Some(200), "Pickle")
        );
        // 꺼 둔 앱만으로는 문을 열 수 없다
        let off = keyed.replace("per_day = 200", "off = true");
        assert!(mcp_conf(&toml::from_str(&format!("{BASE}{off}")).unwrap()).unwrap_err().contains("앱 고정 키"));
        for (from, to) in [
            ("[mcp.apps.gemini]", "[mcp.apps.claude]"),
            ("[mcp.apps.gemini]", "[mcp.apps.Gemini]"),
            ("[mcp.apps.gemini]", "[mcp.apps.1x]"),
            ("rotate_refresh = false", "rotate_refresh = \"no\""),
            ("rotate_refresh = false", "redirect_uri = \"x\""),
            ("actor = \"gemini\"", "actor = \"claude-cloud\""),
            ("actor = \"gemini\"\n", ""),
            ("read_token_file = \"/t/gemini-read\"\n", ""),
            ("/r/x\"]", "/r/x\", \"https://claude.ai/api/mcp/auth_callback\"]"),
            ("/r/x\"]", "/r/*\"]"),
            ("/r/x\"]", "/r/x#y\"]"),
            ("/r/x\"]", "/r/x\\\"y\"]"),
            ("https://oauth-redirect", "http://oauth-redirect"),
            ("https://oauth-redirect", "https://u@oauth-redirect"),
            ("rotate_refresh = false", "client_secret_sha256 = \"00\""),
            ("rotate_refresh = false", "client_id = \"emc_0123456789\""),
            ("rotate_refresh = false", "client_id = \"short\""),
            ("rotate_refresh = false", "tools = [\"remember\"]"),
            ("rotate_refresh = false", "tools = []"),
            ("rotate_refresh = false", "puts = [\"search\"]"),
            ("rotate_refresh = false", "puts = [\"meal_put\", \"meal_put\"]"),
            ("rotate_refresh = false", "per_day = 0"),
            ("rotate_refresh = false", "label = \"a\\nb\""),
        ] {
            let app = APP.replace(from, to);
            assert_ne!(app, APP, "{from}");
            assert!(parse(main, &format!("{OAUTH}{app}"), status).is_err(), "{to}");
        }
        // 돌아갈 곳이 있는 앱은 [mcp.oauth] 가 있어야 한다. 작업판 도구는 이름표가 있어야 한다
        assert!(parse(&format!("token_sha256 = \"{}\"\n", "0".repeat(64)), APP, "").unwrap_err().contains("[mcp.oauth]"));
        let bare = keyed.replace("actor = \"pickle\"\nwrite_token_file = \"/t/pw\"\n", "");
        assert!(mcp_conf(&toml::from_str(&format!("{BASE}{bare}")).unwrap()).unwrap_err().contains("actor"));
        // 넣기 도구는 tools 와 따로 정하고, 이름표가 있어야 쓴다
        let put = keyed.replace("per_day = 200", "puts = [\"meal_put\"]");
        let c = mcp_conf(&toml::from_str(&format!("{BASE}{put}")).unwrap()).unwrap();
        assert_eq!(
            (c.apps[0].puts.clone(), c.apps[0].tools.clone()),
            (vec!["meal_put".to_owned()], Some(vec!["work_list".to_owned(), "work_add".to_owned()]))
        );
        let bare =
            put.replace("actor = \"pickle\"\nwrite_token_file = \"/t/pw\"\n", "").replace("tools = [\"work_list\", \"work_add\"]\n", "");
        assert!(mcp_conf(&toml::from_str(&format!("{BASE}{bare}")).unwrap()).unwrap_err().contains("mcp.apps.pickle.actor"));
        // 키는 앱끼리, [mcp] 토큰과 겹치지 않는다. 손님 id 도 앱끼리 겹치지 않는다
        let twin = format!("{keyed}{}", keyed.replace("pickle]", "muse]").replace("\"pickle\"", "\"muse\""));
        assert!(mcp_conf(&toml::from_str(&format!("{BASE}{twin}")).unwrap()).unwrap_err().contains("key_sha256"));
        let same = format!("token_sha256 = \"{hex}\"\n{keyed}");
        assert!(mcp_conf(&toml::from_str(&format!("{BASE}{same}")).unwrap()).unwrap_err().contains("key_sha256"));
        let preset = APP.replace("rotate_refresh = false", "client_id = \"1234-abc.apps.example.com\"");
        let c = parse(main, &format!("{OAUTH}{preset}"), status).unwrap();
        assert_eq!(c.apps[0].preset, Some(oauth::Preset { id: "1234-abc.apps.example.com".to_owned(), secret: None }));
        let other = preset.replace("gemini", "muse").replace("/r/x", "/r/y");
        assert!(parse(main, &format!("{OAUTH}{preset}{other}"), status).unwrap_err().contains("client_id"));
        assert_eq!(config_arg(["--new-key".to_owned()].into_iter()), Ok(Cmd::New(KEY_PREFIX, "key_sha256")));
        assert!(config_arg(["--new-key".to_owned(), "--config".to_owned(), "x".to_owned()].into_iter()).is_err());
    }

    #[test]
    fn basic_and_key_headers() {
        let mut h = HeaderMap::new();
        assert_eq!(basic(&h), Ok(None));
        // id 와 비밀은 폼 글자로 적은 뒤 base64 다(RFC 6749 2.3.1)
        h.insert("authorization", format!("Basic {}", STANDARD.encode("emc_a%3Ab:ems_%2B+x")).parse().unwrap());
        assert_eq!(basic(&h), Ok(Some(("emc_a:b".to_owned(), "ems_+ x".to_owned()))));
        for bad in ["Basic !!", "Basic", "Bearer x", &format!("Basic {}", STANDARD.encode("no-colon"))] {
            h.insert("authorization", bad.parse().unwrap());
            assert_eq!(basic(&h), Err(()), "{bad}");
        }
        let k = format!("emk_{}", "c3".repeat(32));
        h.insert("authorization", format!("Bearer {k}").parse().unwrap());
        assert_eq!((app_key(&h), bearer(&h)), (Some(k.as_str()), None));
        h.insert("authorization", format!("Bearer {}", k.to_uppercase()).parse().unwrap());
        assert_eq!(app_key(&h), None);
        assert!(!redirect_ok("https://a.example/cb?x='1'") && redirect_ok("https://a.example:444/cb?x=1&y=2"));
    }

    #[test]
    fn nets_and_forwarded() {
        let anthropic = Net::parse("160.79.104.0/21").unwrap();
        assert!(anthropic.has("160.79.104.1".parse().unwrap()) && anthropic.has("160.79.111.255".parse().unwrap()));
        assert!(!anthropic.has("160.79.112.0".parse().unwrap()) && !anthropic.has("::1".parse().unwrap()));
        assert!(Net::parse("0.0.0.0/0").unwrap().has("8.8.8.8".parse().unwrap()));
        assert!(Net::parse("2001:db8::/32").unwrap().has("2001:db8::5".parse().unwrap()));
        for bad in ["160.79.104.0/021", "x/8", "1.2.3.4/", "::/129"] {
            assert_eq!(Net::parse(bad), None, "{bad}");
        }
        assert!(
            tailnet(cg(1).parse().unwrap()) && tailnet(cg(0x3f_ffff).parse().unwrap()) && tailnet("fd7a:115c:a1e0::1".parse().unwrap())
        );
        assert!(!tailnet(cg(0x40_0000).parse().unwrap()) && !tailnet("160.79.104.1".parse().unwrap()));

        let mut h = HeaderMap::new();
        assert_eq!(forwarded(&h), None);
        h.insert("x-forwarded-for", "160.79.104.9".parse().unwrap());
        assert_eq!(forwarded(&h), Some("160.79.104.9".parse().unwrap()));
        // 이어 붙인 목록, 두 머리, 모양이 다른 주소는 받지 않는다
        for v in ["1.2.3.4, 160.79.104.9", " 160.79.104.9", "160.079.104.9", "::ffff:160.79.104.9x"] {
            h.insert("x-forwarded-for", v.parse().unwrap());
            assert_eq!(forwarded(&h), None, "{v}");
        }
        h.insert("x-forwarded-for", "160.79.104.9".parse().unwrap());
        h.append("x-forwarded-for", "160.79.104.10".parse().unwrap());
        assert_eq!(forwarded(&h), None);
    }

    #[test]
    fn whois_picks_listed_devices_only() {
        let dir = std::env::temp_dir().join(format!("engram-mcp-whois-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("tailscale");
        let text = format!(
            "#!/bin/sh\n[ \"$1 $2\" = \"whois --json\" ] || exit 9\ncase \"$3\" in\n\
             {}) echo '{{\"Node\":{{\"StableID\":\"nPHONE\",\"Name\":\"phone.example.ts.net.\"}}}}' ;;\n\
             {}) echo '{{\"Node\":{{\"StableID\":\"nBOX\",\"Name\":\"box.example.ts.net.\"}}}}' ;;\n\
             {}) echo 'nope' ;;\n*) exit 1 ;;\nesac\n",
            cg(1),
            cg(2),
            cg(3)
        );
        std::fs::write(&bin, text).unwrap();
        let mut perm = std::fs::metadata(&bin).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
        std::fs::set_permissions(&bin, perm).unwrap();
        let t = bin.to_string_lossy().to_string();
        let list = vec!["nPHONE".to_owned()];
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        assert_eq!(device_of(&t, ip(&cg(1)), &list), Ok("phone.example.ts.net".to_owned()));
        assert_eq!(device_of(&t, ip(&cg(2)), &list), Err("not_listed"));
        assert_eq!(device_of(&t, ip(&cg(3)), &list), Err("whois_bad_json"));
        assert_eq!(device_of(&t, ip(&cg(4)), &list), Err("whois_exit"));
        assert_eq!(device_of(&t, ip(&cg(1)), &[]), Err("no_devices"));
        assert_eq!(device_of("/없는/tailscale", ip(&cg(1)), &list), Err("whois_failed"));
    }
}
