//! 요청을 받아 답하는 곳. 보안 경계다. 검사하는 줄 순서가 곧 어떤 거절이 먼저 나는지라 순서를 바꾸지 않는다.
//!
//! `tokio` 는 듣기와 `hyper` 만 한다. 요청은 요청마다 만든 스레드 안의 동기 코드가 처음부터 끝까지 돈다.
//! 손님이 끊겨도 이 작업은 끝까지 돈다.
//! 답 없이 끝나던 자리(`Stop`)는 서비스가 오류를 돌려 연결을 그냥 닫는다.

use std::collections::HashSet;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use engram_base::media::{self, IMAGE_MIMES, disposition, unhex};
use engram_core::json::{self, LONE, Value};
use engram_core::py;
use engram_core::url::{parse_qs, refuse_reason, urlparse};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::HeaderMap;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::time::Instant;

use crate::assets::{ICONS, IMMUTABLE};
use crate::date;
use crate::edits::{self, E, Fail, Op, Refused};
use crate::mdhtml;
use crate::ops::Ops;
use crate::screen;
use crate::v::{R, Stop, at, crash, get, items, s_of, str_of, truthy};

const LOOPBACK_NAMES: [&str; 2] = ["127.0.0.1", "localhost"];
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const ACCEPT_WAIT: Duration = Duration::from_secs(1);
const READ_MAX: u64 = 1 << 18;
/// 붙여 넣는 이미지 한 장의 바이트 수와 종류. API(`writes::image_add`)와 마이그레이션 052 와 같다.
const IMAGE_BYTES: usize = 2 * 1024 * 1024;
/// 이미지 올리기의 본문 최대. 바이트를 16진 글자로 받아 두 배이고, 나머지는 JSON 껍데기다. 고치기 문을 모두 지난 요청만 이만큼 읽는다.
const IMAGE_READ_MAX: u64 = 2 * IMAGE_BYTES as u64 + 1024;
/// 붙이는 일반 파일 한 개의 바이트 수. API(`writes::file_add`)와 마이그레이션 080 과 같다. 화면에는 바이트 그대로 올린다.
const FILE_BYTES: u64 = 10 * 1024 * 1024;
const LINE_MAX: usize = 65537;
const HEAD_MAX: usize = 1 << 19; // hyper 가 받는 머리(약 400KB)보다 크다
const LINE_WAIT: Duration = Duration::from_millis(5);
const ODD_METHOD: &str = "ODD"; // METHODS 에 없는 이름이면 된다. 처리기는 그 뒤로 메서드 이름을 쓰지 않는다
const PROXY_HEADERS: [&str; 3] = ["X-Forwarded-For", "Forwarded", "Tailscale-User-Login"];
const METHODS: [&str; 9] = ["GET", "HEAD", "POST", "PUT", "DELETE", "OPTIONS", "PATCH", "TRACE", "CONNECT"];
const TEXT: &str = "text/plain; charset=utf-8";
const HTML: &str = "text/html; charset=utf-8";
const JSON: &str = "application/json; charset=utf-8";
const CALENDAR: &str = engram_ics::CONTENT_TYPE;
const NO_STORE: &str = "no-store";

/// 듣는 곳 하나. `make_handler(ops, local)` 자리다.
pub struct Site {
    ops: Arc<Ops>,
    local: bool,
    names: HashSet<String>,
    devices: Vec<String>,
    tailscale: String,
    /// tailnet 주소에 묶은 쪽이다. 그 대역에서 온 손님만 받는다.
    tailnet_only: bool,
    /// `tailscale serve`(HTTPS) 뒤의 127.0.0.1 쪽이다. 손님은 그 앞문뿐이고, 사람 기기는 앞문이 적은 `X-Forwarded-For` 로 본다.
    serve: bool,
}

/// tailnet 주소에 묶은 쪽은 tailnet 대역(100.64.0.0/10)의 손님만 받는다. tailscale 을 지나온 연결은 늘 그 대역에서 온다.
/// 같은 LAN 의 기기가 그 주소로 직접 보낸 연결은 이 기기의 tailnet 에 든 적이 없다.
fn admits(tailnet_only: bool, peer: &str) -> bool {
    !tailnet_only || crate::tailnet::in_tailnet(peer) == Ok(true)
}

/// `tailscale serve` 가 넘긴 사람 기기 주소. 앞문은 받은 `X-Forwarded-For` 를 버리고 연결한 주소 하나로 새로 적는다
/// (tailscale `ipn/ipnlocal/serve.go` 의 `addProxyForwardedHeaders`). 그래서 값이 꼭 하나, tailnet 대역 주소 하나여야 한다.
/// 인터넷 손님(Funnel)과 HTTPS 가 아닌 요청은 받지 않는다. 맞지 않으면 `None` 이고 화면도 열지 않는다.
fn served_peer(headers: &HeaderMap) -> Option<String> {
    if headers.contains_key("Tailscale-Funnel-Request") || headers.contains_key("Forwarded") {
        return None;
    }
    let one = |name: &str| {
        let mut all = headers.get_all(name).iter();
        let v = all.next()?.to_str().ok()?;
        all.next().is_none().then_some(v)
    };
    if one("X-Forwarded-Proto") != Some("https") {
        return None;
    }
    let ip = one("X-Forwarded-For")?;
    (crate::tailnet::in_tailnet(ip) == Ok(true) && ip.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.to_string() == ip))
        .then(|| ip.to_owned())
}

impl Site {
    /// `bound` 는 `self.server.server_address[0]` 이다.
    pub fn new(ops: Arc<Ops>, local: bool, bound: &str) -> R<Site> {
        let mut names: HashSet<String> = if local {
            LOOPBACK_NAMES.map(str::to_owned).into()
        } else {
            match engram_cli::render::get_key(&ops.cfg.v, "engram_allowed_hosts")? {
                Some(hosts) => items(hosts)?.iter().map(|h| Ok(s_of(h)?.to_lowercase())).collect::<R<_>>()?,
                None => HashSet::new(),
            }
        };
        let devices = if local { Vec::new() } else { screen::edit_devices(&ops.cfg)? };
        let tailscale = ops.cfg.status("tailscale_bin")?.and_then(|v| s_of(v).ok()).unwrap_or("").to_owned();
        names.insert(bound.to_owned());
        let tailnet_only = crate::tailnet::in_tailnet(bound) == Ok(true);
        Ok(Site { ops, local, names, devices, tailscale, tailnet_only, serve: false })
    }

    /// `tailscale serve` 뒤의 127.0.0.1 쪽. Host 는 `engram_allowed_hosts` 의 이름(MagicDNS 이름)만 받고, 고치기는 tailnet 쪽과 같이 `edit_devices` 의 기기만이다.
    pub fn served(ops: Arc<Ops>) -> R<Site> {
        let mut site = Site::new(ops, false, "127.0.0.1")?;
        site.names.remove("127.0.0.1");
        site.serve = true;
        Ok(site)
    }
}

struct Reply {
    code: u16,
    head: Vec<(&'static str, String)>,
    body: Bytes,
}

impl Reply {
    fn response(self) -> Result<Response<Full<Bytes>>, hyper::http::Error> {
        let mut out = Response::builder().status(self.code).header("Server", "engram-status/0");
        for (k, v) in self.head {
            out = out.header(k, v);
        }
        out.body(Full::new(self.body))
    }
}

/// 압축해 보내는 종류. 이미 압축된 것(글꼴·그림)과 내려받기·오류 글(`text/plain`)·일정 구독(`text/calendar`)은 그대로 보낸다.
fn compressible(ctype: &str) -> bool {
    let kind = ctype.split(';').next().unwrap_or("").trim();
    ["text/html", "text/css", "text/javascript", "application/json", "application/manifest+json", "image/svg+xml"].contains(&kind)
}

/// `Accept-Encoding` 에 `gzip`(또는 `*`)이 있고 `q=0` 이 아니면 받는다. 대소문자는 가리지 않는다.
fn takes_gzip(value: Option<&str>) -> bool {
    let Some(value) = value else { return false };
    value.split(',').any(|part| {
        let mut bits = part.split(';').map(str::trim);
        let name = bits.next().unwrap_or("").to_ascii_lowercase();
        let refused = bits.any(|b| {
            b.split_once('=').is_some_and(|(k, v)| k.trim().eq_ignore_ascii_case("q") && v.trim().parse::<f32>().is_ok_and(|q| q <= 0.0))
        });
        (name == "gzip" || name == "*") && !refused
    })
}

/// 이보다 작은 답은 압축해도 머리글 값을 못 번다.
const GZIP_MIN: usize = 1024;

/// gzip(수준 6). 줄지 않으면 None 이고 원래 글을 보낸다.
fn gzip(data: &[u8]) -> Option<Bytes> {
    use std::io::Write;
    let mut enc = flate2::write::GzEncoder::new(Vec::with_capacity(data.len() / 3), flate2::Compression::default());
    enc.write_all(data).ok()?;
    let packed = enc.finish().ok()?;
    (packed.len() < data.len()).then(|| packed.into())
}

/// 머리글과 요청 줄은 latin-1 로 읽는다.
fn latin1(raw: &[u8]) -> String {
    raw.iter().map(|&b| b as char).collect()
}

/// `email.parser` 가 주는 첫 값. 앞 공백만 떼고 끝 공백은 남긴다. `raw` 첫 줄은 요청 줄이다.
fn raw_header(raw: &[u8], name: &str) -> Option<String> {
    let text = latin1(raw);
    text.split('\n').skip(1).take_while(|l| !l.is_empty() && *l != "\r").find_map(|line| {
        let (k, v) = line.split_once(':')?;
        k.eq_ignore_ascii_case(name).then(|| v.trim_start_matches([' ', '\t']).trim_end_matches('\r').to_owned())
    })
}

/// `email.message.Message.get_content_type`.
fn content_type(value: Option<&str>) -> String {
    let Some(value) = value else { return "text/plain".to_owned() };
    let ctype = py::strip(value.split(';').next().unwrap_or("")).to_lowercase();
    if ctype.matches('/').count() == 1 { ctype } else { "text/plain".to_owned() }
}

/// `max(int(Content-Length or 0), 0)`. 숫자가 아니면 0 이다. `READ_MAX` 를 넘으면 값 자체는 쓰지 않는다.
fn unread_of(value: Option<&str>) -> u64 {
    match value.filter(|v| !v.is_empty()).and_then(py::parse_int) {
        Some(n) if n.starts_with('-') => 0,
        Some(n) => n.parse().unwrap_or(u64::MAX),
        None => 0,
    }
}

/// `json.dumps(obj, ensure_ascii=False).encode()`. 짝 없는 서로게이트는 encode 에서 죽는다.
fn json_bytes(v: &Value) -> R<Bytes> {
    let text = json::dumps(v, false, false);
    if text.contains(LONE) {
        return Err(crash("UnicodeEncodeError: surrogates not allowed"));
    }
    Ok(text.into())
}

fn body_ended(ex: &hyper::Error) -> bool {
    let cause = std::error::Error::source(ex).and_then(|c| c.downcast_ref::<io::Error>());
    ex.is_incomplete_message() || cause.is_some_and(|c| c.kind() == io::ErrorKind::UnexpectedEof)
}

/// `rfile.read(n)`. 손님이 먼저 닫으면 받은 만큼이고, 시간이 다 되거나 소켓 오류면 None 이다.
async fn read_body(mut body: Incoming, n: u64) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    while (out.len() as u64) < n {
        match tokio::time::timeout(REQUEST_TIMEOUT, body.frame()).await {
            Err(_) => return None,
            Ok(None) => break,
            Ok(Some(Ok(frame))) => {
                if let Ok(data) = frame.into_data() {
                    out.extend_from_slice(&data);
                }
            }
            Ok(Some(Err(ex))) if body_ended(&ex) => break,
            Ok(Some(Err(_))) => return None,
        }
    }
    Some(out)
}

/// 요청 하나의 `self`.
struct Asked {
    site: Arc<Site>,
    rt: Handle,
    method: String,
    path: String,
    headers: HeaderMap,
    raw: Vec<u8>,
    peer: String,
    incoming: Option<Incoming>,
    unread: u64,
    got: Option<Vec<u8>>,
    /// 본문을 이만큼까지 읽는다. 기본은 `READ_MAX` 이고, 그림·파일 올리기가 고치기 문을 다 지난 뒤에만 늘린다.
    room: u64,
}

impl Asked {
    fn new(site: Arc<Site>, rt: Handle, peer: String, raw: Vec<u8>, req: Request<Incoming>) -> Asked {
        let (parts, incoming) = req.into_parts();
        let target = latin1(parts.uri.to_string().as_bytes());
        // gh-87389. `//x` 는 다른 주소로 읽힐 수 있어 `/` 하나로 줄인다
        let path = if target.starts_with("//") { format!("/{}", target.trim_start_matches('/')) } else { target };
        Asked {
            site,
            rt,
            method: parts.method.as_str().to_owned(),
            path,
            headers: parts.headers,
            raw,
            peer,
            incoming: Some(incoming),
            unread: 0,
            got: Some(Vec::new()),
            room: READ_MAX,
        }
    }

    /// httparse 는 값 끝 공백을 지운다. `Host: 127.0.0.1 ` 은 거절해야 하므로 원문에서 되살린다.
    /// 원문이 끝 공백 말고도 다르면 hyper 값을 쓴다.
    fn header(&self, name: &str) -> Option<String> {
        let seen = latin1(self.headers.get(name)?.as_bytes());
        Some(raw_header(&self.raw, name).filter(|raw| raw.trim_end_matches([' ', '\t']) == seen).unwrap_or(seen))
    }

    /// `urlparse(self.path)` 의 경로와 물음. `ValueError` 는 답 없이 끊긴다.
    fn url(&self) -> R<(String, String)> {
        let u = urlparse(&self.path).map_err(|_| crash("ValueError: Invalid URL"))?;
        Ok((u.path, u.query.unwrap_or_default()))
    }

    fn task_id(&self) -> R<Option<i64>> {
        let (_, query) = self.url()?;
        Ok(edits::query_id(parse_qs(&query).get("id").and_then(|v| v.first()).map_or("", String::as_str)))
    }

    /// 읽지 않은 본문을 두고 닫으면 TCP 가 RST 를 보내 답이 사라질 수 있어 답 전에 모두 읽는다.
    fn body(&mut self) -> Option<&[u8]> {
        if self.unread > 0 {
            let n = std::mem::take(&mut self.unread);
            self.got = match self.incoming.take() {
                Some(incoming) if n <= self.room => self.rt.block_on(read_body(incoming, n)),
                _ => None,
            };
        }
        self.got.as_deref()
    }

    fn out(&mut self, code: u16, data: impl Into<Bytes>, ctype: &str, headers: Vec<(&'static str, String)>, cache: &str) -> Reply {
        self.body();
        let mut data = data.into();
        let mut head = headers;
        if compressible(ctype) {
            // 같은 주소가 손님에 따라 압축되기도 안 되기도 하니 사이의 저장소가 섞지 않게 한다
            head.push(("Vary", "Accept-Encoding".to_owned()));
            if data.len() >= GZIP_MIN
                && takes_gzip(self.header("Accept-Encoding").as_deref())
                && let Some(packed) = gzip(&data)
            {
                head.push(("Content-Encoding", "gzip".to_owned()));
                data = packed;
            }
        }
        head.push(("Content-Type", ctype.to_owned()));
        // 브라우저가 답을 다른 종류로 짐작해 읽지 않게 한다
        head.push(("X-Content-Type-Options", "nosniff".to_owned()));
        head.push(("Content-Length", data.len().to_string()));
        head.push(("Cache-Control", cache.to_owned()));
        Reply { code, head, body: data }
    }

    /// `send_error`. 머리가 `out` 과 다르고 본문을 읽지 않는다.
    fn send_error(&self, code: u16) -> Reply {
        say!("{} http {code} {}", date::now_kst().iso(), if METHODS.contains(&self.method.as_str()) { &self.method } else { "-" });
        let body = format!("{code}\n");
        let head = vec![("Connection", "close".to_owned()), ("Content-Type", TEXT.to_owned()), ("Content-Length", body.len().to_string())];
        Reply { code, head, body: body.into() }
    }

    /// `parse_request` 뒤 `do_<METHOD>` 까지.
    fn handle(mut self) -> R<Reply> {
        self.unread = unread_of(self.header("Content-Length").as_deref());
        if self.site.serve {
            let Some(peer) = served_peer(&self.headers) else {
                return Ok(self.out(403, "이 문은 tailnet 기기의 HTTPS(tailscale serve)로만 열려요", TEXT, Vec::new(), NO_STORE));
            };
            self.peer = peer;
        }
        let (route, _) = self.url()?;
        let exact = if self.method == "GET" { route == "/edit" } else { self.method == "POST" };
        let (host, origin) = (self.header("Host"), self.header("Origin"));
        let mut why = refuse_reason(host.as_deref(), origin.as_deref(), &self.site.names);
        let scheme = if self.site.serve { "https://" } else { "http://" };
        if why.is_none() && exact && !edits::origin_ok(host.as_deref(), origin.as_deref(), scheme) {
            why = Some("bad_origin");
        }
        if let Some(why) = why {
            if route == "/edit" {
                let code = edits::status(why).ok_or_else(|| crash(format!("KeyError: {why}")))?;
                return self.edit_reply(code, Value::dict([("error", Value::str(why))]), None, None, None);
            }
            return Ok(self.out(403, "이 화면은 이 맥에서 127.0.0.1 로 연 브라우저에서만 돼요", TEXT, Vec::new(), NO_STORE));
        }
        match self.method.as_str() {
            "GET" => self.do_get(),
            "POST" => self.do_post(),
            _ => Ok(self.send_error(501)),
        }
    }

    fn do_get(&mut self) -> R<Reply> {
        let (path, query) = self.url()?;
        if path == "/edit" {
            return self.edit();
        }
        if path == "/seen" {
            return Ok(self.seen(&query));
        }
        if path == "/go" {
            return self.go(&query);
        }
        if path == "/unlinked" {
            return self.unlinked(&query);
        }
        if path == "/peek" {
            return self.peek(&query);
        }
        if path == "/heads" {
            return self.heads(&query);
        }
        if path == "/notes/broken" {
            return self.notes_broken();
        }
        if path == "/libretto/side" && !self.site.ops.modules.screen_off(&path) {
            return self.libretto_side(&query);
        }
        if let Some((_, data, ctype)) = ICONS.iter().find(|i| i.0 == path) {
            return Ok(self.out(200, Bytes::from_static(data), ctype, Vec::new(), "public, max-age=86400"));
        }
        if path.starts_with("/a/") {
            return Ok(self.asset(&path));
        }
        if path == "/mermaid" {
            // Mermaid 틀(`assets/mermaid.js` 가 본문의 mermaid 블록마다 연다). 정책은 이 문서만의 것이다(`assets::MERMAID_CSP`)
            let head = vec![
                ("Content-Security-Policy", crate::assets::MERMAID_CSP.to_owned()),
                ("Cross-Origin-Resource-Policy", "same-origin".to_owned()),
            ];
            return Ok(self.out(200, crate::assets::MERMAID_DOC.clone(), "text/html; charset=utf-8", head, NO_STORE));
        }
        if path == "/sw.js" {
            // 브라우저가 열 때마다 새 판인지 묻게 한다. 범위는 `/` 이고 같은 출처의 GET 만 다룬다(`assets/sw.js`)
            let head = vec![("Cross-Origin-Resource-Policy", "same-origin".to_owned())];
            return Ok(self.out(200, Bytes::from_static(crate::assets::SW.as_bytes()), "text/javascript; charset=utf-8", head, "no-cache"));
        }
        if path.starts_with("/img/") {
            return self.img(&path);
        }
        if path.starts_with("/file/") {
            return self.download(&path);
        }
        let ops = self.site.ops.clone();
        if path == "/canvas.json" {
            let (code, obj) = screen::canvas_json(&|p| ops.call("GET", p, None), &query)?;
            return Ok(self.out(code, json_bytes(&obj)?, JSON, Vec::new(), NO_STORE));
        }
        #[cfg(feature = "work")]
        if path == "/dev.json" {
            let (code, obj) = screen::dev_json(&ops, &|p| ops.call("GET", p, None), &query)?;
            return Ok(self.out(code, json_bytes(&obj)?, JSON, Vec::new(), NO_STORE));
        }
        if path == "/calendar.ics" {
            return self.calendar(&ops);
        }
        #[cfg(feature = "manuscript")]
        if let Some(root) = path.strip_prefix("/write/").and_then(|r| r.strip_suffix("/export"))
            && !ops.modules.screen_off(&path)
        {
            return self.export(&ops, root, &query);
        }
        if let Some(id) = path.strip_prefix("/item/").and_then(|r| r.strip_suffix("/export")) {
            return self.note_export(&ops, id, &query);
        }
        if path == "/status.json" {
            let data = json_bytes(&ops.status()?)?;
            return Ok(self.out(200, data, JSON, Vec::new(), NO_STORE));
        }
        let msg = match query.as_str() {
            "started" => "복원 점검을 시작했어요.",
            "busy" => "이미 실행 중이에요.",
            _ => "",
        };
        let local = self.site.local;
        // 주인 기기(고칠 수 있는 기기)인지. 예약 작업, 장부, 리베레토 연결은 주인 기기에서만 보이고, 주인 범위 읽기(론도 같은 모듈 전용 범위,
        // `/shares`)는 주인 기기에서만 소유자 토큰을 싣는다(`screen::draw`). whois 가 드니 그런 읽기가 있는 화면에서만 묻는다
        let mine = screen::asks_owner(&path) && self.device().is_ok();
        let (code, data, headers) = screen::screen(&ops, &path, &query, if local { msg } else { "" }, local, mine)?;
        Ok(self.out(code, data, HTML, headers, NO_STORE))
    }

    /// 폰 캘린더가 구독하는 일정 글(`ics`). 다른 GET 과 같은 문(Host·Origin, tailnet 쪽은 tailnet 대역)을 지난 뒤에만 온다.
    /// 읽기뿐이고, 같은 문으로 열리는 /events 가 이미 보여 주는 제목·날짜·시각만 싣는다.
    fn calendar(&mut self, ops: &Ops) -> R<Reply> {
        match screen::calendar_ics(&|p| ops.call("GET", p, None)) {
            Ok(text) => {
                let head = vec![("Content-Disposition", engram_ics::DISPOSITION.to_owned())];
                Ok(self.out(200, text, CALENDAR, head, NO_STORE))
            }
            Err(Stop::Api(..)) => Ok(self.out(502, &b"api"[..], "text/plain", Vec::new(), NO_STORE)),
            Err(other) => Err(other),
        }
    }

    #[cfg(feature = "manuscript")]
    /// 원고를 파일로 받기(`/write/<원고 id>/export?format=…`). 다른 GET 과 같은 문을 지난 뒤에만 온다. 읽기뿐이다.
    fn export(&mut self, ops: &Ops, root: &str, query: &str) -> R<Reply> {
        if !(1..=18).contains(&root.len()) || !root.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(self.out(404, "그런 원고가 없어요", TEXT, Vec::new(), NO_STORE));
        }
        let got = crate::compile::export(&|p| ops.call("GET", p, None), root, &parse_qs(query))?;
        Ok(self.got_file(got, "manuscript"))
    }

    /// 노트 한 장을 파일로 받기(`/item/<노트 id>/export?format=…`, `note_export.rs`). 읽기뿐이다.
    /// 주인 화면(맥 안, 고칠 수 있는 기기)에서만 준다. 보기만 하는 기기는 화면의 「인쇄」를 쓴다.
    fn note_export(&mut self, ops: &Ops, id: &str, query: &str) -> R<Reply> {
        if !(1..=18).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(self.out(404, "그런 노트가 없어요", TEXT, Vec::new(), NO_STORE));
        }
        if self.device().is_err() {
            return Ok(self.out(403, "주인 기기에서만 받을 수 있어요", TEXT, Vec::new(), NO_STORE));
        }
        let got = crate::note_export::export(&|p| ops.call("GET", p, None), id, &parse_qs(query))?;
        Ok(self.got_file(got, "note"))
    }

    /// 받기의 답. 옛 브라우저용 이름(`ascii`)은 로마자뿐이고, 한글 이름은 filename* 로 간다.
    fn got_file(&mut self, got: crate::note_export::Got, ascii: &str) -> Reply {
        match got {
            crate::note_export::Got::File(f) => {
                let head = vec![(
                    "Content-Disposition",
                    format!(
                        "attachment; filename=\"{ascii}.{}\"; filename*=UTF-8''{}",
                        f.name.rsplit('.').next().unwrap_or("bin"),
                        crate::v::quote(&f.name, "")
                    ),
                )];
                self.out(200, f.data, f.media_type, head, NO_STORE)
            }
            crate::note_export::Got::No(code, why) => self.out(code, why, TEXT, Vec::new(), NO_STORE),
        }
    }

    fn seen(&self, query: &str) -> Reply {
        let qs = parse_qs(query);
        let page = qs.get("p").and_then(|v| v.first()).map_or("", String::as_str);
        let seen = self.header("X-Engram-Seen");
        if let Some(how) = crate::opens::how(seen.as_deref())
            && screen::seen_page(page)
        {
            let place = if self.site.local { "local" } else { "tailnet" };
            let page = page.split('?').next().unwrap_or("");
            crate::opens::record(&self.site.ops.opens_path, date::now_kst(), place, &self.peer, how, page);
            self.opened(page);
        }
        Reply { code: 204, head: vec![("Cache-Control", NO_STORE.to_owned())], body: Bytes::new() }
    }

    /// 최근 연 항목(2026-12-20). 연 화면이 항목(`/item/번호`, `/project/번호`)이면 그 번호를 서버 설정에 올린다(`POST /recent`).
    /// 빠른 열기와 노트 나무의 「최근」 이 이것을 읽어 맥과 폰이 같은 줄을 본다. 고칠 수 있는 기기에서 연 것만 올리고(주인 토큰으로 쓴다),
    /// 못 올려도 화면은 그대로다. 같은 항목이 이미 맨 앞이면 DB 가 쓰지 않는다.
    fn opened(&self, page: &str) {
        let id = page.strip_prefix("/item/").or_else(|| page.strip_prefix("/project/"));
        let Some(id) = id.filter(|s| s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit())).and_then(|s| s.parse::<i64>().ok()) else {
            return;
        };
        let ops = &self.site.ops;
        if let (Ok(_), Ok(owner)) = (self.device(), edits::owner(&ops.cfg.raw)) {
            let body = json::dumps(&Value::dict([("actor", Value::Str(owner)), ("id", Value::int(i128::from(id)))]), true, false);
            let _ = ops.call_owner("POST", "/recent", Some(body.as_bytes()));
        }
    }

    /// 빠른 이동(go.js)의 제목 찾기. `{"items": 줄들}`(`go_rows`). API 가 답하지 않으면 빈 목록이다(검색 줄은 그대로 뜬다).
    /// 찾을 말이 없으면 `recent` 에 최근 연 항목을 싣는다(`recent_rows`). 창을 열 때 go.js 가 한 번 읽는다.
    fn go(&mut self, query: &str) -> R<Reply> {
        let qs = parse_qs(query);
        let q = qs.get("q").and_then(|v| v.first()).map_or("", |s| py::strip(s));
        let ops = self.site.ops.clone();
        let get = |p: &str| ops.call("GET", p, None);
        let out = if q.is_empty() || q.chars().count() > 200 { Vec::new() } else { go_rows(&get, q) };
        let mut found = Value::dict([("items", Value::List(out))]);
        if let (Value::Dict(d), true) = (&mut found, q.is_empty()) {
            d.insert("recent".to_owned(), Value::List(recent_rows(&get)));
        }
        Ok(self.out(200, json_bytes(&found)?, JSON, Vec::new(), NO_STORE))
    }

    /// 링크 미리보기(노트 본문의 링크에 마우스를 올리거나 초점이 가면 edit.js 가 읽는다). `{"html": 칸}`. 칸은 서버가 이스케이프해 만든
    /// 조각이다. 번호가 아니면 400, API 가 답하지 않으면 502. 공유 서버에는 없다(다른 노트를 보이지 않는다).
    fn peek(&mut self, query: &str) -> R<Reply> {
        let qs = parse_qs(query);
        let id = qs.get("id").and_then(|v| v.first()).filter(|s| (1..=18).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()));
        let Some(id) = id else {
            return Ok(self.out(400, json_bytes(&Value::dict([("error", Value::str("bad_id"))]))?, JSON, Vec::new(), NO_STORE));
        };
        let ops = self.site.ops.clone();
        let (code, v) = match screen::peek(&|p| ops.call("GET", p, None), id) {
            Ok(html) => (200, Value::dict([("html", Value::Str(html))])),
            Err(Stop::Api(..)) => (502, Value::dict([("error", Value::str("api_down"))])),
            Err(e) => return Err(e),
        };
        Ok(self.out(code, json_bytes(&v)?, JSON, Vec::new(), NO_STORE))
    }

    /// 노트 목록의 「끊긴 링크」 칸(`{"html": …}`). 목록을 먼저 그리고 화면 스크립트가 읽는다(`pages::DANGLE_LATER`).
    /// 못 읽으면 빈 글이다(칸이 빠질 뿐 목록은 그대로).
    fn notes_broken(&mut self) -> R<Reply> {
        let ops = self.site.ops.clone();
        let sd = ops.cfg.state_dir().ok();
        let html = screen::notes_broken(&|p| ops.call("GET", p, None), sd.as_deref())?;
        Ok(self.out(200, json_bytes(&Value::dict([("html", Value::Str(html))]))?, JSON, Vec::new(), NO_STORE))
    }

    /// 절 주소의 쪽 찾기(쪽으로 나뉜 노트 화면에서 주소의 `#절` 이 지금 쪽에 없으면 edit.js 가 읽는다). `{"pages": {제목 id: 쪽}}`.
    /// 번호가 아니면 400, API 가 답하지 않으면 502. 공유 서버에는 없다.
    fn heads(&mut self, query: &str) -> R<Reply> {
        let qs = parse_qs(query);
        let id = qs.get("id").and_then(|v| v.first()).filter(|s| (1..=18).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()));
        let Some(id) = id else {
            return Ok(self.out(400, json_bytes(&Value::dict([("error", Value::str("bad_id"))]))?, JSON, Vec::new(), NO_STORE));
        };
        let ops = self.site.ops.clone();
        let (code, v) = match screen::heads(&|p| ops.call("GET", p, None), id) {
            Ok(v) => (200, v),
            Err(Stop::Api(..)) => (502, Value::dict([("error", Value::str("api_down"))])),
            Err(e) => return Err(e),
        };
        Ok(self.out(code, json_bytes(&v)?, JSON, Vec::new(), NO_STORE))
    }

    /// 미연결 언급(노트 화면의 접힌 칸이 열릴 때 읽는다). API `/unlinked` 를 화면에 쓸 모양으로:
    /// `{"items": [{id, version, href, title, kind, name, ctx}]}`. ctx 는 마크다운 표기를 뗀 줄이다.
    fn unlinked(&mut self, query: &str) -> R<Reply> {
        let qs = parse_qs(query);
        let id = qs.get("id").and_then(|v| v.first()).filter(|s| (1..=18).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()));
        let found = match id {
            Some(id) => self.site.ops.call("GET", &format!("/unlinked?id={id}&limit=20"), None).unwrap_or(Value::List(Vec::new())),
            None => Value::List(Vec::new()),
        };
        let mut out = Vec::new();
        for it in items(&found).unwrap_or(&[]) {
            let (Ok(id), Ok(kind), Some(title)) = (crate::v::id_of(it, "id"), at(it, "kind"), get_title(it)) else { continue };
            let text = |k: &str| match get(it, k) {
                Ok(Value::Str(s)) => s.clone(),
                _ => String::new(),
            };
            out.push(Value::dict([
                ("id", Value::Str(id.to_string())),
                ("version", get(it, "version").cloned().unwrap_or(Value::Null)),
                ("href", Value::Str(format!("/item/{id}"))),
                ("title", Value::Str(title)),
                ("kind", kind.clone()),
                ("name", Value::Str(text("name"))),
                ("ctx", Value::Str(crate::mdhtml::plain_line(&crate::mdhtml::wiki_plain(&text("ctx"))))),
            ]));
        }
        Ok(self.out(200, json_bytes(&Value::dict([("items", Value::List(out))]))?, JSON, Vec::new(), NO_STORE))
    }

    fn device(&self) -> Result<String, Refused> {
        if !self.site.local {
            return edits::device(&self.site.devices, &self.site.tailscale, &self.peer);
        }
        if self.peer != "127.0.0.1" {
            return Err(Refused::view_only("not_local"));
        }
        if PROXY_HEADERS.iter().any(|h| self.headers.contains_key(*h)) {
            return Err(Refused::view_only("proxied"));
        }
        Ok("local".to_owned())
    }

    /// `edit()` 의 `try` 안쪽. `who`, `made`, `op` 는 실패해도 그때까지 정해진 값이 남는다.
    fn edit_try(&mut self, post: bool, who: &mut Option<String>, made: &mut Option<String>, used: &mut Option<&'static Op>) -> E<Value> {
        if self.header("X-Engram-Edit").as_deref() != Some("1") {
            return Err(Refused::new("no_edit_header").into());
        }
        if post && content_type(self.header("Content-Type").as_deref()) != "application/json" {
            return Err(Refused::new("bad_content_type").into());
        }
        *who = Some(self.device()?);
        let ops = self.site.ops.clone();
        let owner = edits::owner(&ops.cfg.raw)?;
        let call = |method: &str, path: &str, mut body: Value| -> R<Value> {
            // 화면은 늘 전체 본문을 읽고 고친다. 긴 노트를 짧게 줄이는 사람의 저장이 API 에서 막히지 않게 밝힌다
            if (method, path) == ("PUT", "/item")
                && let Value::Dict(d) = &mut body
            {
                d.insert("whole_body".to_owned(), Value::Bool(true));
            }
            let raw = (!matches!(body, Value::Null)).then(|| json::dumps(&body, true, false));
            // 주인 기기의 고치기라 소유자 토큰을 싣는다. 기억 확인(확인필요 떼기)은 owner 범위 쓰기만 통과한다(`core.memory_confirm`)
            ops.call_owner(method, path, raw.as_deref().map(str::as_bytes))
        };
        if post {
            let mut e = edits::parse(&edits::load(self.body()))?;
            let op = edits::op_of(&e.op).ok_or_else(|| crash(format!("KeyError: {}", e.op)))?;
            *used = Some(op);
            if !matches!(e.id, Value::Null) {
                let item = call("GET", &format!("/item?id={}", str_of(&e.id)), Value::Null)?;
                let kind = at(&item, "kind")?;
                if !op.kinds.iter().any(|k| crate::v::is(kind, k)) {
                    return Err(Refused::new(match op.kinds {
                        ["project"] => "not_a_project",
                        ["task", "project"] => "not_loggable",
                        ["note", "log", "event"] | ["note", "log"] | ["note", "event"] | ["note"] => "not_a_note",
                        _ => "not_a_task",
                    })
                    .into());
                }
                // 메모 붙이기는 읽기 여럿과 쓰기 둘이라 아래의 한 번 쓰기 길을 타지 않는다
                if e.op == "napp" {
                    return edits::note_append(&e, &item, &owner, &call);
                }
                if let Some(prep) = op.prep {
                    let types = if e.changes.contains_key("stage") { call("GET", "/types", Value::Null)? } else { Value::List(Vec::new()) };
                    e = prep(e, &item, &types)?;
                }
            }
            #[cfg(feature = "manuscript")]
            if let Some((method, path, body)) = edits::ms_frames_first(&e, &|| call("GET", "/types", Value::Null), &owner)? {
                call(method, path, body)?;
            }
            let (method, path, body) = edits::to_api(&e, &owner)?;
            let send = || Ok(edits::answer(&e, &call(method, path, body)?)?);
            let out = if op.once { edits::once(&e, send)? } else { send()? };
            if e.op == "fresh" {
                ops.drift_forget();
            }
            let item = get(&out, "item")?;
            if truthy(item) {
                *made = Some(str_of(at(item, "id")?));
            }
            return Ok(out);
        }
        let (_, query) = self.url()?;
        if parse_qs(&query).contains_key("probe") {
            // 이 기기가 고칠 수 있는지만 묻는다
            return Ok(Value::dict([("ok", Value::Bool(true))]));
        }
        let Some(task_id) = self.task_id()? else { return Err(Refused::bad("id").into()) };
        screen::edit_form(&|p| call("GET", p, Value::Null), task_id, &Value::str(owner))
    }

    fn edit(&mut self) -> R<Reply> {
        let post = self.method == "POST";
        let (mut who, mut made, mut used) = (None, None, None);
        let got = self.edit_try(post, &mut who, &mut made, &mut used);
        // 저장이 API 5xx·시간 초과·연결 실패·화면 안 오류로 끝났다. 입력 거절(Refused, API 4xx)은 세지 않는다
        let stopped = matches!(got, Err(Fail::Stop(_)));
        let (code, out, note) = match got {
            Ok(out) => (200, out, None),
            Err(Fail::Refused(r)) => {
                let code = edits::status(r.code).ok_or_else(|| crash(format!("KeyError: {}", r.code)))?;
                let mut out = Value::dict([("error", Value::str(r.code))]);
                if let (Value::Dict(d), Some(field)) = (&mut out, r.field.filter(|f| !f.is_empty())) {
                    d.insert("field".to_owned(), Value::Str(field));
                }
                (code, out, r.log_note)
            }
            Err(Fail::Stop(Stop::Api(status, body))) => {
                let (code, out) = screen::api_refusal(status, &body, used)?;
                (code, out, None)
            }
            Err(Fail::Stop(other)) => (500, Value::dict([("error", Value::str("internal"))]), Some(exception_name(&other))),
        };
        if post
            && stopped
            && code >= 500
            && let Ok(sd) = self.site.ops.cfg.state_dir()
        {
            crate::save_fails::record(&sd, &date::now_kst().date.iso());
        }
        self.edit_reply(code, out, who, note, made)
    }

    fn edit_reply(&mut self, code: u16, obj: Value, who: Option<String>, note: Option<String>, made: Option<String>) -> R<Reply> {
        let (op, shown) = if self.method == "POST" {
            edits::loggable(&edits::load(self.body()))
        } else {
            let op = if METHODS.contains(&self.method.as_str()) { self.method.to_lowercase() } else { "-".to_owned() };
            (op, self.task_id()?.map_or("-".to_owned(), |n| n.to_string()))
        };
        let error = get(&obj, "error")?;
        let mut why = if truthy(error) { format!(" {}", str_of(error)) } else { String::new() };
        if let Some(note) = note.filter(|n| !n.is_empty()) {
            why += &format!(" {note}");
        }
        let id = made.filter(|m| !m.is_empty()).unwrap_or(shown);
        say!("{} edit {op} id={id} {code} {}{why}", date::now_kst().iso(), who.as_deref().unwrap_or("-"));
        Ok(self.out(code, json_bytes(&obj)?, JSON, Vec::new(), NO_STORE))
    }

    /// 글 칸의 「미리보기」. 보낸 글을 본문 화면과 같은 변환기로 그려 돌려준다. 아무것도 저장하지 않는다.
    /// API 는 `[[이름]]` 이 가리키는 항목을 찾을 때만 읽는다.
    /// 고치기와 같은 머리글·JSON 약속을 지킨다(다른 사이트가 이 맥의 변환기를 쓰지 못하게).
    fn preview(&mut self) -> R<Reply> {
        let (code, out) = if self.header("X-Engram-Edit").as_deref() != Some("1") {
            (403, Value::dict([("error", Value::str("no_edit_header"))]))
        } else if content_type(self.header("Content-Type").as_deref()) != "application/json" {
            (415, Value::dict([("error", Value::str("bad_content_type"))]))
        } else {
            let ops = self.site.ops.clone();
            preview_of(&edits::load(self.body()), &|p| ops.call("GET", p, None))
        };
        Ok(self.out(code, json_bytes(&out)?, JSON, Vec::new(), NO_STORE))
    }

    /// `image()` 의 `try` 안쪽. 문은 `edit_try` 와 같은 차례다: 머리글 → 본문 종류 → 기기 → 소유자. 그 뒤에야 큰 본문을 읽는다.
    fn image_try(&mut self, who: &mut Option<String>) -> E<Value> {
        if self.header("X-Engram-Edit").as_deref() != Some("1") {
            return Err(Refused::new("no_edit_header").into());
        }
        if content_type(self.header("Content-Type").as_deref()) != "application/json" {
            return Err(Refused::new("bad_content_type").into());
        }
        *who = Some(self.device()?);
        let ops = self.site.ops.clone();
        let owner = edits::owner(&ops.cfg.raw)?;
        if self.unread > IMAGE_READ_MAX {
            return Err(Refused::bad("size").into());
        }
        self.room = IMAGE_READ_MAX;
        let asked = self.body().and_then(|b| std::str::from_utf8(b).ok()).and_then(|t| json::loads(t).ok());
        let (mime, hex) = match &asked {
            Some(Value::Dict(d)) => match (d.get("mime"), d.get("hex")) {
                (Some(Value::Str(m)), Some(Value::Str(h))) => (m.clone(), h.clone()),
                _ => return Err(Refused::bad("image").into()),
            },
            _ => return Err(Refused::bad("image").into()),
        };
        if !IMAGE_MIMES.contains(&mime.as_str()) {
            return Err(Refused::bad("mime").into());
        }
        if hex.len() > 2 * IMAGE_BYTES {
            return Err(Refused::bad("size").into());
        }
        if hex.is_empty() || hex.len() % 2 == 1 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(Refused::bad("hex").into());
        }
        let body =
            json::dumps(&Value::dict([("actor", Value::str(owner)), ("mime", Value::Str(mime)), ("hex", Value::Str(hex))]), true, false);
        let made = ops.call("POST", "/image", Some(body.as_bytes()))?;
        let id = str_of(at(&made, "id")?);
        Ok(Value::dict([("ok", Value::Bool(true)), ("id", at(&made, "id")?.clone()), ("url", Value::Str(format!("/img/{id}")))]))
    }

    /// 글 칸에 붙여 넣은 이미지 한 장을 받아 API 에 넣고 `{ok, id, url}` 을 돌려준다. 본문은 `{"mime": 종류, "hex": 16진 글자}`.
    /// 고치기와 같은 문을 지난 기기만 올린다. 로그에는 종류와 크기를 남기지 않고 결과만 남긴다.
    fn image(&mut self) -> R<Reply> {
        let mut who = None;
        let got = self.image_try(&mut who);
        self.upload_reply("image", got, who)
    }

    /// `file()` 의 `try` 안쪽. 문은 `image_try` 와 같은 차례다. 본문은 파일 바이트 그대로(`application/octet-stream`)이고,
    /// 이름은 `X-Engram-Name`(UTF-8 을 퍼센트로 적은 글), 종류는 `X-Engram-Type` 으로 받는다. API 에는 16진 글자로 넘긴다.
    fn file_try(&mut self, who: &mut Option<String>) -> E<Value> {
        if self.header("X-Engram-Edit").as_deref() != Some("1") {
            return Err(Refused::new("no_edit_header").into());
        }
        if content_type(self.header("Content-Type").as_deref()) != "application/octet-stream" {
            return Err(Refused::new("bad_content_type").into());
        }
        *who = Some(self.device()?);
        let ops = self.site.ops.clone();
        let owner = edits::owner(&ops.cfg.raw)?;
        let name = engram_core::url::unquote(&self.header("X-Engram-Name").unwrap_or_default());
        let name = name.rsplit(['/', '\\']).next().unwrap_or("").trim().to_owned();
        if name.is_empty() || name.chars().count() > 200 || name.chars().any(char::is_control) {
            return Err(Refused::bad("name").into());
        }
        if self.unread == 0 {
            return Err(Refused::bad("file").into());
        }
        // 조금 넘는 본문은 읽고 size 로 답한다(그림과 같이 JSON 껍데기만큼 여유를 둔다). 그보다 크면 읽지 않고 끊는다
        self.room = FILE_BYTES + 1024;
        if self.unread > FILE_BYTES {
            return Err(Refused::bad("size").into());
        }
        let Some(bytes) = self.body().map(<[u8]>::to_vec).filter(|b| !b.is_empty()) else {
            return Err(Refused::bad("file").into());
        };
        let mime = self.header("X-Engram-Type").unwrap_or_default();
        let mut hex = String::with_capacity(bytes.len() * 2);
        for b in &bytes {
            hex.push_str(&format!("{b:02x}"));
        }
        let body = json::dumps(
            &Value::dict([("actor", Value::str(owner)), ("name", Value::Str(name)), ("mime", Value::Str(mime)), ("hex", Value::Str(hex))]),
            true,
            false,
        );
        let made = ops.call("POST", "/file", Some(body.as_bytes()))?;
        let id = str_of(at(&made, "id")?);
        Ok(Value::dict([
            ("ok", Value::Bool(true)),
            ("id", at(&made, "id")?.clone()),
            ("name", at(&made, "name")?.clone()),
            ("url", Value::Str(format!("/file/{id}"))),
        ]))
    }

    /// 글 칸에 붙인 일반 파일 하나를 받아 API 에 넣고 `{ok, id, name, url}` 을 돌려준다. 그림과 같은 문을 지난 기기만 올린다.
    fn file(&mut self) -> R<Reply> {
        let mut who = None;
        let got = self.file_try(&mut who);
        self.upload_reply("file", got, who)
    }

    /// 그림·파일 올리기의 답과 로그 한 줄. 로그에는 이름·종류·크기를 남기지 않고 결과만 남긴다.
    fn upload_reply(&mut self, kind: &str, got: E<Value>, who: Option<String>) -> R<Reply> {
        let (code, out, note) = match got {
            Ok(out) => (200, out, None),
            Err(Fail::Refused(r)) => {
                let code = edits::status(r.code).ok_or_else(|| crash(format!("KeyError: {}", r.code)))?;
                let mut out = Value::dict([("error", Value::str(r.code))]);
                if let (Value::Dict(d), Some(field)) = (&mut out, r.field.filter(|f| !f.is_empty())) {
                    d.insert("field".to_owned(), Value::Str(field));
                }
                (code, out, r.log_note)
            }
            Err(Fail::Stop(Stop::Api(status, body))) => {
                let (code, out) = screen::api_refusal(status, &body, None)?;
                (code, out, None)
            }
            Err(Fail::Stop(other)) => (500, Value::dict([("error", Value::str("internal"))]), Some(exception_name(&other))),
        };
        let error = get(&out, "error")?;
        let mut why = if truthy(error) { format!(" {}", str_of(error)) } else { String::new() };
        if let Some(note) = note.filter(|n| !n.is_empty()) {
            why += &format!(" {note}");
        }
        let id = get(&out, "id").map(str_of).unwrap_or_default();
        say!("{} {kind} id={} {code} {}{why}", date::now_kst().iso(), if id.is_empty() { "-" } else { &id }, who.as_deref().unwrap_or("-"));
        Ok(self.out(code, json_bytes(&out)?, JSON, Vec::new(), NO_STORE))
    }

    /// 장부 화면의 동작 하나(`edits::ledger_act`). 문은 `edit_try` 와 같은 차례다: 머리글 → 본문 종류 → 주인 기기 → 소유자.
    /// API 에는 소유자 토큰을 싣는다(장부 쓰기는 owner 범위). 로그에는 동작 이름과 결과만 남긴다(금액·거래처는 남기지 않는다).
    #[cfg(feature = "ledger")]
    fn ledger_try(&mut self, who: &mut Option<String>, op: &mut String) -> E<Value> {
        if self.header("X-Engram-Edit").as_deref() != Some("1") {
            return Err(Refused::new("no_edit_header").into());
        }
        if content_type(self.header("Content-Type").as_deref()) != "application/json" {
            return Err(Refused::new("bad_content_type").into());
        }
        *who = Some(self.device()?);
        let ops = self.site.ops.clone();
        let owner = edits::owner(&ops.cfg.raw)?;
        let raw = edits::load(self.body());
        if let Ok(Value::Str(name)) = get(&raw, "op") {
            *op = name.chars().filter(char::is_ascii_alphanumeric).take(20).collect();
        }
        let call = |path: &str, body: &Value| ops.call_owner("POST", path, Some(json::dumps(body, true, false).as_bytes()));
        let read = |path: &str| ops.call_owner("GET", path, None);
        edits::ledger_act(&raw, &owner, &call, &read)
    }

    /// 노트 공유 링크 칸의 동작(`edits::share_act`). 문은 `ledger_try` 와 같다. 로그에는 동작 이름과 결과만 남긴다(링크 글자는 남기지 않는다).
    fn share_try(&mut self, who: &mut Option<String>, op: &mut String) -> E<Value> {
        if self.header("X-Engram-Edit").as_deref() != Some("1") {
            return Err(Refused::new("no_edit_header").into());
        }
        if content_type(self.header("Content-Type").as_deref()) != "application/json" {
            return Err(Refused::new("bad_content_type").into());
        }
        *who = Some(self.device()?);
        let ops = self.site.ops.clone();
        let owner = edits::owner(&ops.cfg.raw)?;
        let raw = edits::load(self.body());
        if let Ok(Value::Str(name)) = get(&raw, "op") {
            *op = name.chars().filter(char::is_ascii_alphanumeric).take(20).collect();
        }
        let public = edits::public_base(&ops.cfg.raw);
        let call = |path: &str, body: &Value| ops.call_owner("POST", path, Some(json::dumps(body, true, false).as_bytes()));
        let read = |path: &str| ops.call_owner("GET", path, None);
        edits::share_act(&raw, &owner, public.as_deref(), &call, &read)
    }

    /// 틀 화면의 동작(`edits::types_act`). 문은 `share_try` 와 같다. 틀 쓰기(`PUT /type`)는 다른 고치기(`/edit`)와 같은 길로 API 를 부른다.
    fn types_try(&mut self, who: &mut Option<String>, op: &mut String) -> E<Value> {
        if self.header("X-Engram-Edit").as_deref() != Some("1") {
            return Err(Refused::new("no_edit_header").into());
        }
        if content_type(self.header("Content-Type").as_deref()) != "application/json" {
            return Err(Refused::new("bad_content_type").into());
        }
        *who = Some(self.device()?);
        let ops = self.site.ops.clone();
        let owner = edits::owner(&ops.cfg.raw)?;
        let raw = edits::load(self.body());
        if let Ok(Value::Str(name)) = get(&raw, "op") {
            *op = name.chars().filter(char::is_ascii_alphanumeric).take(20).collect();
        }
        if op.as_str() == "view" {
            let post = |body: &Value| ops.call("POST", "/type/view", Some(json::dumps(body, true, false).as_bytes()));
            return edits::type_view_act(&raw, &owner, &post);
        }
        let put = |body: &Value| ops.call("PUT", "/type", Some(json::dumps(body, true, false).as_bytes()));
        let read = || ops.call("GET", "/types", None);
        if op.as_str() == "body" {
            let post = |body: &Value| ops.call("POST", "/type/body", Some(json::dumps(body, true, false).as_bytes()));
            return edits::type_body_act(&raw, &owner, &post, &read);
        }
        edits::types_act(&raw, &owner, &put, &read)
    }

    /// 리베레토 연결의 동작(`edits::libretto_act`). 문은 `share_try` 와 같다. API 에는 소유자 토큰을 싣는다(리베레토는 owner 범위).
    /// 로그에는 동작 이름과 결과만 남긴다(나갈 글은 남기지 않는다).
    fn libretto_try(&mut self, who: &mut Option<String>, op: &mut String) -> E<Value> {
        if self.header("X-Engram-Edit").as_deref() != Some("1") {
            return Err(Refused::new("no_edit_header").into());
        }
        if content_type(self.header("Content-Type").as_deref()) != "application/json" {
            return Err(Refused::new("bad_content_type").into());
        }
        *who = Some(self.device()?);
        let ops = self.site.ops.clone();
        let owner = edits::owner(&ops.cfg.raw)?;
        let raw = edits::load(self.body());
        if let Ok(Value::Str(name)) = get(&raw, "op") {
            *op = name.chars().filter(char::is_ascii_alphanumeric).take(20).collect();
        }
        let call = |path: &str, body: &Value| ops.call_owner("POST", path, Some(json::dumps(body, true, false).as_bytes()));
        edits::libretto_act(&raw, &owner, &call)
    }

    fn libretto_act(&mut self) -> R<Reply> {
        let (mut who, mut op) = (None, "-".to_owned());
        let got = self.libretto_try(&mut who, &mut op);
        self.act_reply(got, "libretto", &op, who.as_deref())
    }

    /// 노트 화면 곁 칸의 리베레토 칸(`{"html": 글}`). 노트 화면이 뜬 뒤 libretto.js 가 읽는다. 주인 기기가 아니거나,
    /// 연결이 꺼졌거나, API 가 답하지 않으면 빈 글이다(칸이 없다). 리베레토 읽기는 owner 범위라 소유자 토큰을 싣는다.
    fn libretto_side(&mut self, query: &str) -> R<Reply> {
        let qs = parse_qs(query);
        let id = qs.get("item").and_then(|v| v.first()).filter(|s| (1..=18).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()));
        let Some(id) = id.cloned() else {
            return Ok(self.out(400, json_bytes(&Value::dict([("error", Value::str("bad_id"))]))?, JSON, Vec::new(), NO_STORE));
        };
        let html = if self.device().is_ok() {
            let ops = self.site.ops.clone();
            screen::libretto_side(&|p| ops.call_owner("GET", p, None), &id).unwrap_or_default()
        } else {
            String::new()
        };
        Ok(self.out(200, json_bytes(&Value::dict([("html", Value::Str(html))]))?, JSON, Vec::new(), NO_STORE))
    }

    fn types_act(&mut self) -> R<Reply> {
        let (mut who, mut op) = (None, "-".to_owned());
        let got = self.types_try(&mut who, &mut op);
        self.act_reply(got, "types", &op, who.as_deref())
    }

    fn share_act(&mut self) -> R<Reply> {
        let (mut who, mut op) = (None, "-".to_owned());
        let got = self.share_try(&mut who, &mut op);
        self.act_reply(got, "share", &op, who.as_deref())
    }

    #[cfg(feature = "ledger")]
    fn ledger_act(&mut self) -> R<Reply> {
        let (mut who, mut op) = (None, "-".to_owned());
        let got = self.ledger_try(&mut who, &mut op);
        self.act_reply(got, "ledger", &op, who.as_deref())
    }

    /// `/ledger/act`·`/share/act` 의 답. 거절은 `edits::STATUS`, API 거절은 `api_refusal` 로 바꾼다. 로그에는 동작 이름과 결과만.
    fn act_reply(&mut self, got: E<Value>, what: &str, op: &str, who: Option<&str>) -> R<Reply> {
        let (code, out, note) = match got {
            Ok(out) => (200, out, None),
            Err(Fail::Refused(r)) => {
                let code = edits::status(r.code).ok_or_else(|| crash(format!("KeyError: {}", r.code)))?;
                let mut out = Value::dict([("error", Value::str(r.code))]);
                if let (Value::Dict(d), Some(field)) = (&mut out, r.field.filter(|f| !f.is_empty())) {
                    d.insert("field".to_owned(), Value::Str(field));
                }
                (code, out, r.log_note)
            }
            Err(Fail::Stop(Stop::Api(status, body))) => {
                let (code, out) = screen::api_refusal(status, &body, None)?;
                (code, out, None)
            }
            Err(Fail::Stop(other)) => (500, Value::dict([("error", Value::str("internal"))]), Some(exception_name(&other))),
        };
        let error = get(&out, "error")?;
        let mut why = if truthy(error) { format!(" {}", str_of(error)) } else { String::new() };
        if let Some(note) = note.filter(|n| !n.is_empty()) {
            why += &format!(" {note}");
        }
        say!("{} {what} {op} {code} {}{why}", date::now_kst().iso(), who.unwrap_or("-"));
        Ok(self.out(code, json_bytes(&out)?, JSON, Vec::new(), NO_STORE))
    }

    /// 해시 주소의 CSS·스크립트(`pages::asset`). 다른 GET 과 같은 문(Host·Origin, tailnet 대역)을 지난 뒤에만 온다.
    /// 해시가 지금 것이면 오래 둔다. 다르면(배포 앞에 받은 페이지가 늦게 묻거나 되돌린 판) 지금 글을 주되 저장하지 않게 해
    /// 그 주소에 다른 글이 남지 않게 한다. 바이트는 실행 파일에 든 글뿐이라 쓰기 권한과 무관하다.
    fn asset(&mut self, path: &str) -> Reply {
        let Some((text, ctype, now)) = crate::pages::asset(path) else {
            return self.out(404, &b"not found"[..], "text/plain", Vec::new(), NO_STORE);
        };
        if !now {
            say!("{} asset old {path}", date::now_kst().iso());
        }
        let head = vec![("Cross-Origin-Resource-Policy", "same-origin".to_owned())];
        self.out(200, Bytes::from_static(text.as_bytes()), ctype, head, if now { IMMUTABLE } else { NO_STORE })
    }

    /// 본문의 `![설명](/img/번호)` 가 가리키는 이미지. 번호의 바이트는 바뀌지 않아 브라우저가 오래 들고 있어도 된다.
    /// 종류는 넷뿐이고(스크립트를 담는 SVG 없음) 다른 사이트의 페이지가 끌어다 쓰지 못하게 한다.
    fn img(&mut self, path: &str) -> R<Reply> {
        let id = &path["/img/".len()..];
        let missing = |a: &mut Asked| Ok(a.out(404, &b"not found"[..], "text/plain", Vec::new(), NO_STORE));
        if id.is_empty() || id.len() > 18 || !id.bytes().all(|b| b.is_ascii_digit()) {
            return missing(self);
        }
        let found = match self.site.ops.call("GET", &format!("/image?id={id}"), None) {
            Ok(found) => found,
            Err(Stop::Api(engram_cli::Status::Code(404), _)) => return missing(self),
            Err(Stop::Api(..)) => return Ok(self.out(502, &b"api"[..], "text/plain", Vec::new(), NO_STORE)),
            Err(other) => return Err(other),
        };
        let mime = s_of(at(&found, "mime")?)?.to_owned();
        let bytes = unhex(s_of(at(&found, "hex")?)?);
        let (Some(bytes), true) = (bytes, IMAGE_MIMES.contains(&mime.as_str())) else {
            return Ok(self.out(502, &b"api"[..], "text/plain", Vec::new(), NO_STORE));
        };
        let head =
            vec![("Content-Security-Policy", media::IMAGE_CSP.to_owned()), ("Cross-Origin-Resource-Policy", "same-origin".to_owned())];
        Ok(self.out(200, bytes, &mime, head, IMMUTABLE))
    }

    /// 본문의 `[이름](/file/번호)` 가 가리키는 파일. 늘 내려받기(attachment)로 주고, 페이지로 열리지 않게 한다:
    /// 종류는 `media::FILE_SHOWN` 에 있는 것만 알리고(나머지는 octet-stream), 스크립트·하위 요청을 모두 막는 CSP 에 sandbox 를 건다.
    /// 번호의 바이트와 이름은 바뀌지 않아 브라우저가 오래 들고 있어도 된다.
    fn download(&mut self, path: &str) -> R<Reply> {
        let id = &path["/file/".len()..];
        let missing = |a: &mut Asked| Ok(a.out(404, &b"not found"[..], "text/plain", Vec::new(), NO_STORE));
        if id.is_empty() || id.len() > 18 || !id.bytes().all(|b| b.is_ascii_digit()) {
            return missing(self);
        }
        // 주인 기기에서는 소유자 토큰을 실어 묻는다. 모듈이 꽂은 파일(장부 영수증)은 그 범위의 토큰이 있어야 API 가 준다
        let ask = format!("/file?id={id}");
        let got = if self.device().is_ok() { self.site.ops.call_owner("GET", &ask, None) } else { self.site.ops.call("GET", &ask, None) };
        let found = match got {
            Ok(found) => found,
            Err(Stop::Api(engram_cli::Status::Code(404), _)) => return missing(self),
            // 주인 기기가 아니거나 소유자 토큰 파일이 없으면 꽂힌 파일은 받지 못한다
            Err(Stop::Api(engram_cli::Status::Code(401 | 403), _)) => {
                return Ok(self.out(403, &b"forbidden"[..], "text/plain", Vec::new(), NO_STORE));
            }
            Err(Stop::Api(..)) => return Ok(self.out(502, &b"api"[..], "text/plain", Vec::new(), NO_STORE)),
            Err(other) => return Err(other),
        };
        let name = s_of(at(&found, "name")?)?.to_owned();
        let mime = s_of(at(&found, "mime")?)?.to_owned();
        let Some(bytes) = unhex(s_of(at(&found, "hex")?)?) else {
            return Ok(self.out(502, &b"api"[..], "text/plain", Vec::new(), NO_STORE));
        };
        let shown = media::file_type(&mime);
        let head = vec![
            ("Content-Disposition", disposition(&name)),
            ("Content-Security-Policy", media::FILE_CSP.to_owned()),
            ("Cross-Origin-Resource-Policy", "same-origin".to_owned()),
        ];
        Ok(self.out(200, bytes, shown, head, IMMUTABLE))
    }

    /// 예약 작업 바꾸기(시스템 > 예약 작업의 단추). 다른 POST 와 같은 문(Host·Origin)을 지난 뒤 고칠 수 있는 기기만 받는다.
    /// 받는 값은 작업 이름과 동작, 시·분 또는 분 간격뿐이고 결과는 정해진 이름(`launchd::SAID`)으로만 돌려준다.
    fn schedule(&mut self) -> Reply {
        if let Err(r) = self.device() {
            say!("{} schedule refused {}", date::now_kst().iso(), r.code);
            return self.out(403, "예약 작업은 주인 기기에서만 바꿀 수 있어요", TEXT, Vec::new(), NO_STORE);
        }
        // 앞문(handle)은 Origin 이 없어도 받는다. 여기서는 브라우저가 붙이는 Origin 이 꼭 있어야 하고(같은 출처인지는 앞문이 봤다),
        // Sec-Fetch-Site 가 있으면 same-origin 이어야 한다. 다른 사이트의 폼이 이 맥의 일정을 바꾸지 못하게 한다
        let site = self.header("Sec-Fetch-Site");
        if self.header("Origin").is_none() || site.is_some_and(|s| s != "same-origin") {
            return self.out(403, "bad origin", TEXT, Vec::new(), NO_STORE);
        }
        if content_type(self.header("Content-Type").as_deref()) != "application/x-www-form-urlencoded" {
            return self.out(415, "form only", TEXT, Vec::new(), NO_STORE);
        }
        let form = parse_qs(&String::from_utf8_lossy(self.body().unwrap_or_default()));
        let one = |k: &str| form.get(k).and_then(|v| v.first()).map_or("", String::as_str).to_owned();
        let got = match &self.site.ops.launchd {
            Some(l) => l.apply(&one("job"), &one("do"), &one("h"), &one("m"), &one("every")),
            None => "no_launchd",
        };
        let clean = |s: String| s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect::<String>();
        say!("{} schedule {} {} {got}", date::now_kst().iso(), clean(one("job")), clean(one("do")));
        self.out(303, Bytes::new(), "text/plain", vec![("Location", format!("/schedule?r={got}"))], NO_STORE)
    }

    fn do_post(&mut self) -> R<Reply> {
        let (path, _) = self.url()?;
        if path == "/edit" {
            return self.edit();
        }
        if path == "/image" {
            return self.image();
        }
        if path == "/file" {
            return self.file();
        }
        if path == "/preview" {
            return self.preview();
        }
        if path == "/schedule" {
            return Ok(self.schedule());
        }
        if path == "/share/act" {
            return self.share_act();
        }
        if path == "/types/act" {
            return self.types_act();
        }
        #[cfg(feature = "ledger")]
        if path == "/ledger/act" && !self.site.ops.modules.screen_off(&path) {
            return self.ledger_act();
        }
        if path == "/libretto/act" && !self.site.ops.modules.screen_off(&path) {
            return self.libretto_act();
        }
        if !self.site.local || self.peer != "127.0.0.1" {
            return Ok(self.out(403, "tailnet 에서는 읽기만 돼요(복원 점검은 이 기기 안에서)", TEXT, Vec::new(), NO_STORE));
        }
        if path != "/restore-check" {
            return Ok(self.out(404, &b"not found"[..], "text/plain", Vec::new(), NO_STORE));
        }
        let r = self.site.ops.start_check()?;
        say!("{} restore-check {r}", date::now_kst().iso());
        Ok(self.out(303, Bytes::new(), "text/plain", vec![("Location", format!("/status?{r}"))], NO_STORE))
    }
}

/// 미리보기가 받는 글자 수. 본문 칸의 `maxlength` 와 같다.
const PREVIEW_MAX: usize = 10_000;

/// 미리보기 한 번에 찾아보는 `[[이름]]` 수. 넘는 이름은 새 노트 링크(`/open?name=`)로 보인다.
/// ponytail: 넘는 경로 링크(`[[폴더/책]]`)는 앞 이름들이 끝 이름(`책`)으로 넣은 열쇠를 빌려 그 노트로 이어질 수 있다(지금 데이터 0건).
/// 고치려면 넘는 이름은 `wiki` 를 거치지 않고 새 노트 링크로 그린다.
const PREVIEW_NAMES: usize = 12;

/// `[[이름]]` 이 갈 곳과 그 항목의 제목. 저장할 때와 같은 규칙(`core.name_find` exact: 제목이나 별칭이 글자까지 같은 것,
/// 없으면 폴더 경로의 마지막 조각)으로 찾아 하나일 때만 잇는다. 찾지 못하거나 API 가 답하지 않으면 새 노트 링크로 보인다.
fn name_href(get: screen::Get<'_>, name: &str) -> Option<(String, String)> {
    let found = get(&format!("/names?{}", py::urlencode(&[("q", name), ("exact", "1"), ("limit", "5")]))).ok()?;
    let [it] = items(&found).ok()? else { return None };
    let page = if matches!(at(it, "kind"), Ok(k) if crate::v::is(k, "project")) { "project" } else { "item" };
    Some((engram_core::nfc(&get_title(it)?), format!("/{page}/{}", crate::v::id_of(it, "id").ok()?)))
}

fn get_title(it: &Value) -> Option<String> {
    match at(it, "title").ok()? {
        Value::Str(t) => Some(t.clone()),
        _ => None,
    }
}

/// 빠른 열기에서 이름이 맞는 태그를 몇 줄까지 보일지.
const GO_TAGS: usize = 5;
/// 빠른 열기의 「최근」 줄 수(기기에 두던 때와 같다).
const GO_RECENT: usize = 12;

/// 빠른 열기의 「최근」 줄 `[{href, title, kind}]`. 서버 설정에 쌓인 번호(`GET /recent`)라 어느 기기에서 열었든 같다.
/// API 가 답하지 않으면 빈 목록이다.
fn recent_rows(get: screen::Get<'_>) -> Vec<Value> {
    let found = get("/recent").ok();
    let rows = found.as_ref().and_then(|f| items(f).ok()).unwrap_or(&[]).iter().filter_map(|it| {
        let (Ok(id), Some(title)) = (crate::v::id_of(it, "id"), get_title(it)) else { return None };
        let kind = at(it, "kind").map_or(String::new(), str_of);
        let page = if kind == "project" { "project" } else { "item" };
        Some(Value::dict([("href", Value::Str(format!("/{page}/{id}"))), ("title", Value::Str(title)), ("kind", Value::Str(kind))]))
    });
    rows.take(GO_RECENT).collect()
}

/// 빠른 열기(go.js)의 줄 `[{href, title, kind, home, line}]`. `home` 은 사는 곳(프로젝트, 없으면 영역), `line` 은 본문 한 줄이다.
/// `#태그` 로 시작하면 `#` 낱말은 태그(여럿이면 모두 붙은 노트만), 나머지는 제목·본문에서 찾을 말이다. 찾을 말이 없으면 이름에
/// 마지막 태그 글자가 든 태그 줄(`kind` tag, 그 태그의 노트 목록으로 간다)이 먼저 온다. API 가 답하지 않은 몫은 빈다.
fn go_rows(get: screen::Get<'_>, q: &str) -> Vec<Value> {
    let text = |it: &Value, k: &str| match at(it, k) {
        Ok(Value::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let row = |href: String, title: String, kind: &str, home: String, line: String| {
        Value::dict([
            ("href", Value::Str(href)),
            ("title", Value::Str(title)),
            ("kind", Value::str(kind)),
            ("home", Value::Str(home)),
            ("line", Value::Str(line)),
        ])
    };
    let mut out = Vec::new();
    let found = if q.starts_with('#') {
        let (tags, words): (Vec<&str>, Vec<&str>) = q.split_whitespace().partition(|w| w.starts_with('#'));
        let tags: Vec<&str> = tags.iter().map(|t| t.trim_start_matches('#')).filter(|t| !t.is_empty()).collect();
        let (Some(last), words) = (tags.last(), words.join(" ")) else { return out };
        if words.is_empty()
            && let Ok(known) = get("/tags")
        {
            let last = last.to_lowercase();
            let named = |t: &&Value| text(t, "tag").to_lowercase().contains(&last) && at(t, "notes").is_ok_and(|n| str_of(n) != "0");
            for t in at(&known, "tags").and_then(items).unwrap_or(&[]).iter().filter(named).take(GO_TAGS) {
                let tag = text(t, "tag");
                let home = format!("노트 {}", at(t, "notes").map_or(String::new(), str_of));
                out.push(row(format!("/notes?{}", py::urlencode(&[("tag", tag.as_str())])), format!("#{tag}"), "tag", home, String::new()));
            }
        }
        let mut pairs = vec![("kind", "note")];
        pairs.extend(tags.iter().map(|t| ("tag", *t)));
        if !words.is_empty() {
            pairs.push(("q", words.as_str()));
        }
        pairs.push(("limit", "10"));
        get(&format!("/items?{}", py::urlencode(&pairs))).ok().and_then(|v| at(&v, "items").ok().cloned())
    } else {
        get(&format!("/names?{}", py::urlencode(&[("q", q), ("limit", "10")]))).ok()
    };
    for it in found.as_ref().and_then(|f| items(f).ok()).unwrap_or(&[]) {
        let (Ok(id), Some(title)) = (crate::v::id_of(it, "id"), get_title(it)) else { continue };
        // 노트 목록(`/items`)의 줄에는 종류가 없다. 모두 노트다
        let kind = Some(text(it, "kind")).filter(|k| !k.is_empty()).unwrap_or_else(|| "note".to_owned());
        let page = if kind == "project" { "project" } else { "item" };
        let home = Some(text(it, "project")).filter(|p| !p.is_empty()).unwrap_or_else(|| text(it, "area_path"));
        out.push(row(format!("/{page}/{id}"), title, &kind, home, text(it, "excerpt")));
    }
    out
}

/// `{"text": 글}` 을 그린 `{"html": …}`. 글이 아니거나 너무 길면 400. `[[#번호]]` 와 하나로 정해지는 `[[이름]]` 은 링크가 된다.
fn preview_of(req: &Value, get: screen::Get<'_>) -> (u16, Value) {
    match req {
        Value::Dict(d) => match d.get("text") {
            Some(Value::Str(t)) if t.chars().count() <= PREVIEW_MAX => {
                let wiki: indexmap::IndexMap<String, String> = mdhtml::wiki_names(t)
                    .into_iter()
                    .take(PREVIEW_NAMES)
                    .filter_map(|name| {
                        // 폴더 경로 링크를 끝 조각으로 찾았으면 끝 이름을 열쇠로 넣어 노트 화면처럼 끝 이름이 보인다
                        // (제목이 이름 그대로일 때만 전체 이름)
                        let (title, href) = name_href(get, &name)?;
                        let key = if title == name { name } else { mdhtml::wiki_leaf(&name).unwrap_or(name) };
                        Some((key, href))
                    })
                    .collect();
                (200, Value::dict([("html", Value::Str(mdhtml::render(t, Some(&wiki), false, false, "")))]))
            }
            _ => (400, Value::dict([("error", Value::str("bad_request"))])),
        },
        _ => (400, Value::dict([("error", Value::str("bad_request"))])),
    }
}

/// `type(ex).__name__`. 글의 앞 조각이 예외 이름이다.
fn exception_name(stop: &Stop) -> String {
    match stop {
        Stop::Input(s) | Stop::Say(s) | Stop::Crash(s) => s.split(':').next().unwrap_or(s).to_owned(),
        Stop::Api(..) => "ApiError".to_owned(),
    }
}

/// `ThreadingHTTPServer` 처럼 요청마다 스레드 하나, 상한 없음. 공용 `spawn_blocking` 풀(512)을 쓰면
/// 본문을 보내지 않는 tailnet 손님들이 풀을 채워 127.0.0.1 화면까지 멈춘다.
/// 손님이 끊겨 이 미래가 버려져도 스레드는 끝까지 돈다.
async fn serve(site: Arc<Site>, peer: String, head: Head, req: Request<Incoming>) -> Result<Response<Full<Bytes>>, &'static str> {
    let rt = Handle::current();
    let raw = head.lock().map(|h| h.clone()).unwrap_or_default();
    let (tx, rx) = tokio::sync::oneshot::channel();
    // 스레드를 못 만들면 그 연결만 닫는다. `thread::spawn` 은 패닉이라 쓰지 않는다
    std::thread::Builder::new()
        .spawn(move || {
            let asked = Asked::new(site, rt, peer, raw, req);
            // 기기 시간대(화면의 「오늘」과 시각). 이 스레드는 이 요청만 맡는다
            crate::zone::set_device(asked.header("cookie").as_deref());
            let _ = tx.send(asked.handle());
        })
        .map_err(|_| "스레드")?;
    match rx.await {
        Ok(Ok(reply)) => reply.response().map_err(|_| "답 머리"),
        Ok(Err(stop)) => {
            say!(
                "{}",
                match &stop {
                    Stop::Input(s) | Stop::Say(s) | Stop::Crash(s) => s.clone(),
                    Stop::Api(status, _) => format!("ApiError: {}", status.text()),
                }
            );
            Err("예외")
        }
        Err(_) => Err("작업이 죽음"),
    }
}

/// `is_tchar`. hyper 가 메서드로 받는 글자다.
fn is_token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// `parse_request` 의 버전 검사. 없으면 틀린 줄이다.
fn version_major(word: &str) -> Option<u64> {
    let (major, minor) = word.strip_prefix("HTTP/")?.split_once('.')?;
    let ok = |n: &str| !n.is_empty() && n.len() <= 10 && n.bytes().all(|b| b.is_ascii_digit());
    (ok(major) && ok(minor)).then(|| major.parse().ok())?
}

/// `parse_request` 가 머리글을 읽기 전에 내는 오류.
fn line_error(words: &[&str]) -> Option<u16> {
    if let [.., _, _, last] = words {
        match version_major(last) {
            None => return Some(400),
            Some(major) if major >= 2 => return Some(505),
            _ => {}
        }
    }
    (!(2..=3).contains(&words.len()) || (words.len() == 2 && words[0] != "GET")).then_some(400)
}

/// hyper 가 읽을 수 있는 요청 줄. hyper 가 안 받는 메서드 글자, 낱말 사이 공백, 버전도 받도록 바꿔 쓴다.
fn plain_line(words: &[&str]) -> Vec<u8> {
    let method = if words[0].bytes().all(is_token) { words[0] } else { ODD_METHOD };
    let version = if matches!(words[2], "HTTP/1.0" | "HTTP/1.1") { words[2] } else { "HTTP/1.0" };
    format!("{method} {} {version}\r\n", words[1]).chars().map(|c| c as u8).collect()
}

/// hyper 에 넘긴 머리 부분 원문. 연결 하나에 요청 하나다.
type Head = Arc<Mutex<Vec<u8>>>;

/// 앞에 다시 읽힐 글자를 붙인 연결. 빈 줄까지 hyper 에 넘긴 글자를 `head` 에 남긴다.
struct Opened {
    front: Vec<u8>,
    at: usize,
    stream: TcpStream,
    head: Head,
    kept: bool,
}

impl Opened {
    fn keep(&mut self, got: &[u8]) {
        if self.kept || got.is_empty() {
            return;
        }
        let Ok(mut head) = self.head.lock() else { return };
        let from = head.len().saturating_sub(2);
        head.extend_from_slice(got);
        let ended = head.get(from..).is_some_and(|t| t.windows(2).any(|w| w == b"\n\n") || t.windows(3).any(|w| w == b"\n\r\n"));
        self.kept = ended || head.len() > HEAD_MAX;
    }
}

impl AsyncRead for Opened {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let me = self.get_mut();
        let before = buf.filled().len();
        let left = me.front.get(me.at..).unwrap_or(&[]);
        let done = if left.is_empty() {
            Pin::new(&mut me.stream).poll_read(cx, buf)
        } else {
            let n = left.len().min(buf.remaining());
            buf.put_slice(left.get(..n).unwrap_or(&[]));
            me.at += n;
            Poll::Ready(Ok(()))
        };
        if let Poll::Ready(Ok(())) = done {
            me.keep(buf.filled().get(before..).unwrap_or(&[]));
        }
        done
    }
}

impl AsyncWrite for Opened {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(cx, data)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }
}

/// 첫 줄이 다 올 때까지 엿본다. 조용한 손님과 그냥 닫는 손님은 `None` 이다.
async fn peek_line(stream: &TcpStream) -> Option<Vec<u8>> {
    let (mut buf, until) = (vec![0; LINE_MAX], Instant::now() + REQUEST_TIMEOUT);
    loop {
        let n = tokio::time::timeout_at(until, stream.peek(&mut buf)).await.ok()?.ok()?;
        if n == 0 {
            return None;
        }
        if let Some(end) = buf.iter().take(n).position(|b| *b == b'\n') {
            buf.truncate(end + 1);
            return Some(buf);
        }
        if n == LINE_MAX {
            return Some(buf);
        }
        if Instant::now() >= until {
            return None;
        }
        tokio::time::sleep(LINE_WAIT).await;
    }
}

/// 소켓에 온 글자를 `n` 바이트까지 버린다. `n` 을 넘어 읽지 않는다.
fn drop_bytes(stream: &TcpStream, mut n: usize) {
    let mut buf = [0; 4096];
    while n > 0 {
        let want = n.min(buf.len());
        match stream.try_read(buf.get_mut(..want).unwrap_or(&mut [])) {
            Ok(got) if got > 0 => n -= got,
            _ => return,
        }
    }
}

/// `send_error`. 읽지 않은 글자를 두고 닫으면 TCP 가 RST 를 보내 답이 사라질 수 있어 온 만큼 비운다.
async fn refuse_line(stream: &TcpStream, code: u16) {
    say!("{} http {code} -", date::now_kst().iso());
    drop_bytes(stream, usize::MAX);
    let reason = if code == 505 { "HTTP Version Not Supported" } else { "Bad Request" };
    let body = format!("{code}\n");
    let raw = format!(
        "HTTP/1.1 {code} {reason}\r\nServer: engram-status/0\r\nConnection: close\r\nContent-Type: {TEXT}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    if stream.writable().await.is_ok() {
        let _ = stream.try_write(raw.as_bytes());
    }
}

/// 요청 줄을 `parse_request` 처럼 먼저 본다. hyper 는 토큰이 아닌 메서드나 낱말 수가 틀린 줄을 스스로 막아 로그를 지나지 않는다.
/// 답을 끝냈거나 닫을 때는 `None`, 아니면 hyper 앞에 붙일 글자다.
async fn opening(stream: &TcpStream) -> Option<Vec<u8>> {
    let line = peek_line(stream).await?;
    if line.last() != Some(&b'\n') {
        return Some(Vec::new()); // 너무 긴 줄은 hyper 가 막는다
    }
    let text = latin1(&line);
    let words = py::split(&text);
    if words.is_empty() {
        drop_bytes(stream, usize::MAX);
        return None;
    }
    if let Some(code) = line_error(&words) {
        refuse_line(stream, code).await;
        return None;
    }
    // ponytail: `GET /x` 꼴 HTTP/0.9 는 머리 없이 답하지 않고 hyper 의 400 으로 남는다. 쓰는 손님이 없다
    if words.len() < 3 {
        return Some(Vec::new());
    }
    let plain = plain_line(&words);
    if plain == line || plain.strip_suffix(b"\r\n").is_some_and(|p| line.strip_suffix(b"\n") == Some(p)) {
        return Some(Vec::new());
    }
    drop_bytes(stream, line.len());
    Some(plain)
}

pub async fn listen(listener: TcpListener, site: Arc<Site>) {
    loop {
        let Ok((stream, peer)) = listener.accept().await else {
            // 파일 수가 바닥나면 잠깐 쉰다. 멈추면 launchd 도 살리지 못한다
            tokio::time::sleep(ACCEPT_WAIT).await;
            continue;
        };
        let (site, peer) = (site.clone(), peer.ip().to_string());
        if !admits(site.tailnet_only, &peer) || (site.serve && peer != "127.0.0.1") {
            continue;
        }
        tokio::spawn(async move {
            let Some(front) = opening(&stream).await else { return };
            let head = Head::default();
            let kept = head.clone();
            let service = hyper::service::service_fn(move |req| serve(site.clone(), peer.clone(), kept.clone(), req));
            // half_close 가 없으면 다 보내고 바로 닫은 손님의 쓰기를 본문을 읽기 전에 잃는다.
            // keep_alive 끄기는 요청 하나에 연결 하나, 대문자는 머리글 이름 바이트다
            let mut conn = hyper::server::conn::http1::Builder::new();
            conn.half_close(true).keep_alive(false).title_case_headers(true).timer(TokioTimer::new()).header_read_timeout(REQUEST_TIMEOUT);
            let _ = conn.serve_connection(TokioIo::new(Opened { front, at: 0, stream, head, kept: false }), service).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 대역의 n 번째 주소. 저장소에 기기 주소처럼 보이는 글자를 두지 않는다.
    fn at(n: u32) -> String {
        std::net::Ipv4Addr::from(0x6440_0000 + n).to_string()
    }

    #[test]
    fn gzip_only_for_text_kinds_and_clients_that_ask() {
        for yes in ["gzip", "gzip, deflate, br", "br;q=1.0, GZIP;q=0.5", "*", "identity, *;q=0.1"] {
            assert!(takes_gzip(Some(yes)), "{yes}");
        }
        for no in ["", "br", "identity", "gzip;q=0", "gzip; q=0.0", "x-gzip"] {
            assert!(!takes_gzip(Some(no)), "{no}");
        }
        assert!(!takes_gzip(None));
        for yes in [HTML, JSON, crate::assets::CSS_TYPE, crate::assets::JS_TYPE, "image/svg+xml", "application/manifest+json"] {
            assert!(compressible(yes), "{yes}");
        }
        for no in [TEXT, CALENDAR, "font/woff2", "image/png", "application/octet-stream", "text/csv"] {
            assert!(!compressible(no), "{no}");
        }
        let text = crate::assets::CSS.as_bytes();
        let packed = gzip(text).unwrap();
        assert!(packed.len() * 3 < text.len(), "{} -> {}", text.len(), packed.len());
        let mut back = Vec::new();
        io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&packed[..]), &mut back).unwrap();
        assert_eq!(back, text);
        // 줄지 않는 글은 그대로 보낸다
        assert!(gzip(b"x").is_none());
    }

    #[test]
    fn preview_renders_text_and_refuses_the_rest() {
        let none = |_: &str| -> R<Value> { Ok(Value::List(Vec::new())) };
        let preview_of = |req: &Value| super::preview_of(req, &none);
        let ok = preview_of(&json::loads_marked(r#"{"text": "- [ ] 가\n- 나"}"#).unwrap());
        assert_eq!(ok.0, 200);
        assert_eq!(
            ok.1,
            Value::dict([("html", Value::str("<ul><li class=\"task\"><input type=\"checkbox\" disabled> 가</li><li>나</li></ul>"))])
        );
        let long = format!(r#"{{"text": "{}"}}"#, "가".repeat(PREVIEW_MAX + 1));
        for bad in [r#"{"text": 3}"#, r#"[]"#, r#"{}"#, long.as_str()] {
            assert_eq!(preview_of(&json::loads_marked(bad).unwrap()).0, 400, "{bad}");
        }
        let edge = format!(r#"{{"text": "{}"}}"#, "가".repeat(PREVIEW_MAX));
        assert_eq!(preview_of(&json::loads_marked(&edge).unwrap()).0, 200);
    }

    #[test]
    fn preview_links_numbers_and_names_that_resolve_to_one_item() {
        let asked = Mutex::new(Vec::new());
        let get = |p: &str| -> R<Value> {
            asked.lock().unwrap().push(p.to_owned());
            assert!(p.starts_with("/names?") && p.ends_with("&exact=1&limit=5"), "{p}");
            let q = parse_qs(p.split_once('?').unwrap().1)["q"][0].clone();
            Ok(json::loads_marked(match q.as_str() {
                "가계부" => r#"[{"id": 7, "kind": "task", "title": "가계부"}]"#,
                "장부" => r#"[{"id": 7, "kind": "task", "title": "가계부"}]"#,
                "자료/책장/책" => r#"[{"id": 4, "kind": "note", "title": "책"}]"#,
                "집" => r#"[{"id": 3, "kind": "project", "title": "집"}]"#,
                "책" => r#"[{"id": 4, "kind": "note", "title": "책"}]"#,
                "가/나" => r#"[{"id": 6, "kind": "note", "title": "가/나"}]"#,
                "둘" => r#"[{"id": 8, "kind": "note", "title": "둘"}, {"id": 9, "kind": "note", "title": "둘"}]"#,
                "고장" => return Err(crash("OSError")),
                _ => "[]",
            })
            .unwrap())
        };
        let req = json::loads_marked(r#"{"text": "[[가계부|장부]] [[집]] [[둘]] [[없음]] [[고장]] [[#5]] [[가계부]] `[[집]]`"}"#).unwrap();
        assert_eq!(
            preview_of(&req, &get).1,
            Value::dict([(
                "html",
                Value::str(
                    "<p><a href=\"/item/7\">장부</a> <a href=\"/project/3\">집</a> <a class=\"wnew\" href=\"/open?name=%EB%91%98\">둘</a> <a class=\"wnew\" href=\"/open?name=%EC%97%86%EC%9D%8C\">없음</a> <a class=\"wnew\" href=\"/open?name=%EA%B3%A0%EC%9E%A5\">고장</a> <a href=\"/item/5\">#5</a> <a href=\"/item/7\">가계부</a> <code>[[집]]</code></p>"
                )
            )])
        );
        assert_eq!(asked.lock().unwrap().len(), 5, "이름마다 한 번만 찾는다");
        let many: String = (0..PREVIEW_NAMES + 5).map(|n| format!("[[이름{n}]] ")).collect();
        // 경로 링크: 끝 조각으로 찾았으면 노트 화면처럼 끝 이름, 이름 그대로 찾았으면 전체 이름
        // 별칭으로 찾은 이름은 적은 이름 그대로 보인다
        let req = json::loads_marked(r#"{"text": "[[자료/책장/책]] [[가/나]] [[장부]]"}"#).unwrap();
        assert_eq!(
            preview_of(&req, &get).1,
            Value::dict([(
                "html",
                Value::str("<p><a href=\"/item/4\">책</a> <a href=\"/item/6\">가/나</a> <a href=\"/item/7\">장부</a></p>")
            )])
        );
        asked.lock().unwrap().clear();
        preview_of(&Value::dict([("text", Value::Str(many))]), &get);
        assert_eq!(asked.lock().unwrap().len(), PREVIEW_NAMES);
    }

    #[test]
    fn served_peer_takes_only_one_tailnet_address_over_https() {
        let ip = at(7);
        let h = |pairs: &[(&'static str, &str)]| {
            let mut m = HeaderMap::new();
            for (k, v) in pairs {
                m.append(*k, v.parse().unwrap());
            }
            m
        };
        let good = [("X-Forwarded-Proto", "https"), ("X-Forwarded-For", ip.as_str())];
        assert_eq!(served_peer(&h(&good)), Some(ip.clone()));
        let (two, spaced) = (format!("{ip}, {}", at(8)), format!(" {ip}"));
        for bad in [
            h(&[("X-Forwarded-For", ip.as_str())]),
            h(&[("X-Forwarded-Proto", "http"), ("X-Forwarded-For", ip.as_str())]),
            h(&[("X-Forwarded-Proto", "https")]),
            h(&[("X-Forwarded-Proto", "https"), ("X-Forwarded-For", two.as_str())]),
            h(&[("X-Forwarded-Proto", "https"), ("X-Forwarded-For", ip.as_str()), ("X-Forwarded-For", ip.as_str())]),
            h(&[("X-Forwarded-Proto", "https"), ("X-Forwarded-For", "127.0.0.1")]),
            h(&[("X-Forwarded-Proto", "https"), ("X-Forwarded-For", "192.168.0.2")]),
            h(&[("X-Forwarded-Proto", "https"), ("X-Forwarded-For", spaced.as_str())]),
            h(&[good[0], good[1], ("Tailscale-Funnel-Request", "?1")]),
            h(&[good[0], good[1], ("Forwarded", "for=x")]),
        ] {
            assert_eq!(served_peer(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn tailnet_side_admits_only_tailnet_peers() {
        let lan = std::net::Ipv4Addr::from(0xC0A8_0005).to_string();
        let got = [(true, at(7)), (true, lan.clone()), (true, "127.0.0.1".to_owned()), (true, "::1".to_owned()), (false, lan)]
            .map(|(only, peer)| admits(only, &peer));
        assert_eq!(got, [true, false, false, false, true]);
    }

    #[test]
    fn raw_header_keeps_trailing_space_like_email_parser() {
        let raw = b"GET /host: x HTTP/1.1\r\nhost: \t127.0.0.1 \r\nHost: second\r\nX-A:1\t\r\n\r\nX-B: body\r\n";
        assert_eq!(raw_header(raw, "Host").as_deref(), Some("127.0.0.1 "));
        assert_eq!(raw_header(raw, "x-a").as_deref(), Some("1\t"));
        assert_eq!(raw_header(raw, "X-B"), None);
        assert_eq!(raw_header(b"GET / HTTP/1.1\nHost: a \n\n", "Host").as_deref(), Some("a "));
    }

    #[test]
    fn content_type_like_email_message() {
        assert_eq!(content_type(None), "text/plain");
        assert_eq!(content_type(Some(" Application/JSON ; charset=utf-8")), "application/json");
        assert_eq!(content_type(Some("application/json;")), "application/json");
        assert_eq!(content_type(Some("application")), "text/plain");
        assert_eq!(content_type(Some("a/b/c")), "text/plain");
        assert_eq!(content_type(Some("")), "text/plain");
    }

    #[test]
    fn unread_like_int() {
        for (value, want) in
            [(None, 0), (Some(""), 0), (Some("12"), 12), (Some(" 12 "), 12), (Some("-5"), 0), (Some("abc"), 0), (Some("1_000"), 1000)]
        {
            assert_eq!(unread_of(value), want, "{value:?}");
        }
        assert_eq!(unread_of(Some("99999999999999999999999")), u64::MAX);
    }

    #[test]
    fn surrogate_answers_are_cut() {
        assert!(json_bytes(&Value::dict([("field", Value::str(LONE.to_string()))])).is_err());
    }

    #[test]
    fn request_line_like_http_server() {
        for (line, want) in [
            ("GET / HTTP/1.1", None),
            ("BREW /x HTTP/1.0", None),
            ("GET /x", None),
            ("POST /x", Some(400)),
            ("GET", Some(400)),
            ("GET /x?a=1 HTTP/1.0 extra", Some(400)),
            ("GET /a b HTTP/1.1", Some(400)),
            ("GET / HTTPS/1.1", Some(400)),
            ("GET / HTTP/1", Some(400)),
            ("GET / HTTP/1.1.1", Some(400)),
            ("GET / HTTP/x.1", Some(400)),
            ("GET / HTTP/12345678901.1", Some(400)),
            ("GET / HTTP/2.0", Some(505)),
        ] {
            assert_eq!(line_error(&py::split(line)), want, "{line}");
        }
        assert_eq!(plain_line(&["PASSWORD=x1", "/edit", "HTTP/1.0"]), b"ODD /edit HTTP/1.0\r\n");
        assert_eq!(plain_line(&["get", "/\u{ff}", "HTTP/1.2"]), b"get /\xff HTTP/1.0\r\n");
    }

    #[test]
    fn exception_names() {
        assert_eq!(exception_name(&crash("KeyError: id")), "KeyError");
        assert_eq!(exception_name(&crash("RecursionError")), "RecursionError");
    }
}
