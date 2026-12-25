//! 맥미니 화면 승인(사람/봇 가르기 1번의 둘째 칸). 사람 기기 목록에 없는 기기(봇이 도는 맥미니)도
//! 사람 기기에서 한 번 승인받으면 30일 동안 사람으로 쓴다.
//!
//! 1. 승인받을 화면이 `POST /pair` 로 요청한다. 서버가 숫자 여섯 자리와 비밀 하나를 만들고, 비밀은 그 브라우저의 쿠키(5분)로 준다.
//! 2. 사람 기기(tailscale 로 확인된 기기만, 승인받은 자리 쿠키는 안 된다)에서 그 숫자를 손으로 넣는다(`POST /pair/approve`).
//!    숫자를 누르기만 하는 단추는 두지 않는다. 같은 맥의 봇이 요청을 만들어도 사람이 그 화면의 숫자를 보지 않으면 승인되지 않는다.
//! 3. 승인받을 화면에서 「승인 확인」(`POST /pair/finish`)을 누르면 30일 자리 쿠키를 받는다.
//!
//! 자리 쿠키는 서명한 글(`s1.<만료>.<문>.<무작위>.<서명>`)이다. 서명 열쇠는 `[web] seat_key` 파일이고 없으면 처음 쓸 때 만든다(600).
//! 열쇠 파일을 지우면 모든 자리가 풀린다. 설정이 없으면 이 기능은 꺼진다.
//! 남는 구멍: 같은 맥 계정의 봇은 열쇠 파일이나 브라우저 쿠키를 읽을 수 있다(주인 토큰 파일과 같은 구멍).

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Mutex;

use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::header::{CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use sha2::{Digest, Sha256};

use crate::Web;
use crate::doc::{Block, Doc, SeatBox, Tab, You};
use crate::format::Format;
use crate::guard::{Caller, Door, same_origin_write};
use crate::views::{refuse, render};
use crate::words;

pub const PATH: &str = "/pair";
pub const SEAT_COOKIE: &str = "engram_seat";
const PAIR_COOKIE: &str = "engram_pair";
/// 자리 쿠키의 날 수.
pub const SEAT_DAYS: i64 = 30;
/// 요청이 사는 시간(초).
const PAIR_SECS: i64 = 300;
/// 한꺼번에 들고 있는 요청 수. 넘으면 오래된 것부터 버린다.
const PAIR_MAX: usize = 16;
/// 승인받은 자리의 기기 이름표 머리. 이 이름표로는 다른 기기를 승인하지 못한다.
pub const SEAT_DEVICE: &str = "seat:";

struct Pending {
    code: String,
    secret: String,
    door: Door,
    made: i64,
    approved: bool,
}

pub struct Seats {
    key_path: Option<PathBuf>,
    key: Mutex<Option<[u8; 32]>>,
    pending: Mutex<Vec<Pending>>,
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut b = [0u8; N];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).ok()?;
    Some(b)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// HMAC-SHA256(RFC 2104). 열쇠는 32바이트라 블록(64)보다 짧다.
fn hmac(key: &[u8; 32], msg: &str) -> [u8; 32] {
    let mut k = [0u8; 64];
    k[..32].copy_from_slice(key);
    let (mut ipad, mut opad) = ([0x36u8; 64], [0x5cu8; 64]);
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let inner = Sha256::new().chain_update(ipad).chain_update(msg.as_bytes()).finalize();
    Sha256::new().chain_update(opad).chain_update(inner).finalize().into()
}

/// 길이가 같은 두 글을 걸리는 시간이 같게 견준다.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn door_code(d: Door) -> &'static str {
    match d {
        Door::Local => "l",
        Door::Served => "s",
    }
}

impl Seats {
    pub fn new(key_path: Option<String>) -> Seats {
        Seats { key_path: key_path.map(PathBuf::from), key: Mutex::new(None), pending: Mutex::new(Vec::new()) }
    }

    pub fn on(&self) -> bool {
        self.key_path.is_some()
    }

    /// 서명 열쇠. 파일이 있으면 읽고(64자 16진수), 없으면 만든다. 읽을 수 없으면 None(기능 꺼짐과 같다).
    fn key(&self) -> Option<[u8; 32]> {
        let path = self.key_path.as_ref()?;
        let mut held = self.key.lock().unwrap();
        if let Some(k) = *held {
            return Some(k);
        }
        let read = |p: &PathBuf| -> Option<[u8; 32]> { unhex(std::fs::read_to_string(p).ok()?.trim())?.try_into().ok() };
        let k = match read(path) {
            Some(k) => k,
            None if !path.exists() => {
                let k = random::<32>()?;
                let mut f = std::fs::OpenOptions::new();
                f.write(true).create_new(true);
                std::os::unix::fs::OpenOptionsExt::mode(&mut f, 0o600);
                f.open(path).and_then(|mut f| f.write_all(format!("{}\n", hex(&k)).as_bytes())).ok()?;
                k
            }
            None => return None,
        };
        *held = Some(k);
        Some(k)
    }

    /// 새 요청: (비밀, 숫자 여섯 자리).
    pub fn request(&self, door: Door, now: i64) -> Option<(String, String)> {
        self.key()?;
        let secret = hex(&random::<16>()?);
        let mut list = self.pending.lock().unwrap();
        list.retain(|p| now - p.made < PAIR_SECS);
        let code = loop {
            let r = random::<4>()?;
            let c = format!("{:06}", u32::from_le_bytes(r) % 1_000_000);
            if !list.iter().any(|p| p.code == c) {
                break c;
            }
        };
        if list.len() >= PAIR_MAX
            && let Some(i) = list.iter().position(|p| !p.approved)
        {
            list.remove(i);
        }
        list.push(Pending { code: code.clone(), secret: secret.clone(), door, made: now, approved: false });
        Some((secret, code))
    }

    /// 기다리는 요청 수(사람 기기 화면에 승인 칸을 보일지).
    pub fn waiting(&self, now: i64) -> usize {
        self.pending.lock().unwrap().iter().filter(|p| !p.approved && now - p.made < PAIR_SECS).count()
    }

    /// 이 비밀의 요청이 살아 있으면 그 숫자와 승인 여부.
    pub fn status(&self, secret: &str, now: i64) -> Option<(String, bool)> {
        let list = self.pending.lock().unwrap();
        list.iter().find(|p| same(p.secret.as_bytes(), secret.as_bytes()) && now - p.made < PAIR_SECS).map(|p| (p.code.clone(), p.approved))
    }

    pub fn approve(&self, code: &str, now: i64) -> bool {
        let mut list = self.pending.lock().unwrap();
        match list.iter_mut().find(|p| p.code == code && !p.approved && now - p.made < PAIR_SECS) {
            Some(p) => {
                p.approved = true;
                true
            }
            None => false,
        }
    }

    /// 승인된 요청을 자리 쿠키 값으로 바꾼다(요청은 지운다).
    pub fn finish(&self, secret: &str, door: Door, now: i64) -> Option<String> {
        let mut list = self.pending.lock().unwrap();
        let i = list
            .iter()
            .position(|p| same(p.secret.as_bytes(), secret.as_bytes()) && p.approved && p.door == door && now - p.made < PAIR_SECS)?;
        list.remove(i);
        drop(list);
        self.mint(door, now)
    }

    pub fn mint(&self, door: Door, now: i64) -> Option<String> {
        let key = self.key()?;
        let body = format!("s1.{}.{}.{}", now + SEAT_DAYS * 86_400, door_code(door), hex(&random::<12>()?));
        Some(format!("{body}.{}", hex(&hmac(&key, &body))))
    }

    /// 자리 쿠키가 이 문에서 아직 맞는가.
    pub fn verify(&self, value: &str, door: Door, now: i64) -> bool {
        let Some((body, sig)) = value.rsplit_once('.') else { return false };
        let parts: Vec<&str> = body.split('.').collect();
        let [v, exp, d, nonce] = parts[..] else { return false };
        let (Ok(exp), Some(sig)) = (exp.parse::<i64>(), unhex(sig)) else { return false };
        if v != "s1" || d != door_code(door) || nonce.len() != 24 || exp <= now || exp > now + SEAT_DAYS * 86_400 {
            return false;
        }
        self.key().is_some_and(|k| same(&hmac(&k, body), &sig))
    }
}

/// `Cookie` 머리글에서 한 이름의 값.
pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

fn set_cookie(name: &str, value: &str, secs: i64, door: Door) -> String {
    let secure = if door == Door::Served { "; Secure" } else { "" };
    format!("{name}={value}; Path=/; Max-Age={secs}; HttpOnly; SameSite=Strict{secure}")
}

fn see(to: &str, cookies: &[String]) -> Response {
    let mut b = Response::builder().status(StatusCode::SEE_OTHER).header(LOCATION, to);
    for c in cookies {
        b = b.header(SET_COOKIE, c);
    }
    b.body(Body::empty()).unwrap()
}

fn now_secs(web: &Web) -> i64 {
    web.clock.now().as_second()
}

/// 다른 기기를 승인할 수 있는가: tailscale 로 확인된 사람 기기만(승인받은 자리는 안 된다).
pub fn can_approve(who: &Caller) -> bool {
    matches!(who, Caller::Human { device } if !device.starts_with(SEAT_DEVICE))
}

/// 승인받을 수 있는 사람인가(봇도, 이미 사람인 기기도 아니다).
fn may_ask(who: &Caller) -> bool {
    matches!(who, Caller::Local | Caller::Device { .. })
}

async fn page(State(web): State<std::sync::Arc<Web>>, Extension(who): Extension<Caller>, req: Request) -> Response {
    let (fmt, _, _) = Format::pick(req.uri().path(), req.headers());
    let now = now_secs(&web);
    let say = req.uri().query().and_then(|q| q.strip_prefix("say=")).filter(|c| *c == "pair_waiting");
    let state = if !web.seats.on() {
        SeatBox::Off { why: "seat_off" }
    } else if can_approve(&who) {
        SeatBox::Approve { waiting: web.seats.waiting(now) }
    } else if !may_ask(&who) {
        SeatBox::Off { why: if who.is_bot() { "bot_no_seat" } else { "seat_already" } }
    } else {
        match cookie(req.headers(), PAIR_COOKIE).and_then(|s| web.seats.status(s, now)) {
            Some((code, approved)) => SeatBox::Waiting { code, approved, again: say.is_some() },
            None => SeatBox::Start,
        }
    };
    let mut d = Doc::page(PATH, words::SEAT_TITLE, Tab::Now, You::of(&who));
    d.blocks.push(Block::Seat(state));
    render(&web, &d, fmt)
}

async fn start(
    State(web): State<std::sync::Arc<Web>>,
    Extension(who): Extension<Caller>,
    Extension(door): Extension<Door>,
    req: Request,
) -> Response {
    if !may_ask(&who) {
        return refuse(&web, req.uri().path(), req.headers(), 403, if who.is_bot() { "bot_no_seat" } else { "seat_already" });
    }
    if !same_origin_write(req.headers(), door) {
        return refuse(&web, req.uri().path(), req.headers(), 403, "bad_origin");
    }
    match web.seats.request(door, now_secs(&web)) {
        Some((secret, _)) => see(PATH, &[set_cookie(PAIR_COOKIE, &secret, PAIR_SECS, door)]),
        None => refuse(&web, req.uri().path(), req.headers(), 503, "seat_off"),
    }
}

async fn finish(
    State(web): State<std::sync::Arc<Web>>,
    Extension(who): Extension<Caller>,
    Extension(door): Extension<Door>,
    req: Request,
) -> Response {
    if !may_ask(&who) {
        return refuse(&web, req.uri().path(), req.headers(), 403, if who.is_bot() { "bot_no_seat" } else { "seat_already" });
    }
    if !same_origin_write(req.headers(), door) {
        return refuse(&web, req.uri().path(), req.headers(), 403, "bad_origin");
    }
    let now = now_secs(&web);
    // 요청이 없거나 끝났으면 처음부터
    let Some(secret) = cookie(req.headers(), PAIR_COOKIE).filter(|s| web.seats.status(s, now).is_some()) else { return see(PATH, &[]) };
    match web.seats.finish(secret, door, now) {
        Some(seat) => {
            see("/now?did=seated", &[set_cookie(SEAT_COOKIE, &seat, SEAT_DAYS * 86_400, door), set_cookie(PAIR_COOKIE, "", 0, door)])
        }
        None => see(&format!("{PATH}?say=pair_waiting"), &[]),
    }
}

/// 사람 기기에서 숫자를 넣어 승인한다. 승인받은 자리(쿠키)로는 다른 기기를 승인하지 못한다.
async fn approve(
    State(web): State<std::sync::Arc<Web>>,
    Extension(who): Extension<Caller>,
    Extension(door): Extension<Door>,
    req: Request,
) -> Response {
    let (path, headers) = (req.uri().path().to_owned(), req.headers().clone());
    let json = Format::pick(&path, &headers).0 == Format::Json;
    if !can_approve(&who) {
        return refuse(&web, &path, &headers, 403, if who.is_bot() { "human_only" } else { "seat_approve_device" });
    }
    if !same_origin_write(&headers, door) {
        return refuse(&web, &path, &headers, 403, "bad_origin");
    }
    let raw = to_bytes(req.into_body(), 4096).await.unwrap_or_default();
    let text = String::from_utf8_lossy(&raw);
    let code: String = engram_core::url::parse_qs(&text)
        .get("code")
        .and_then(|v| v.first())
        .map(|c| c.chars().filter(char::is_ascii_digit).collect())
        .unwrap_or_default();
    let ok = code.len() == 6 && web.seats.approve(&code, now_secs(&web));
    if json {
        let body = if ok { r#"{"ok": true, "did": "paired"}"# } else { r#"{"error": "pair_unknown"}"# };
        return Response::builder()
            .status(if ok { 200 } else { 404 })
            .header(CONTENT_TYPE, Format::Json.content_type())
            .body(Body::from(format!("{body}\n")))
            .unwrap();
    }
    see(if ok { "/now?did=paired" } else { "/now?say=pair_unknown" }, &[])
}

pub fn routes() -> Router<std::sync::Arc<Web>> {
    Router::new()
        .route(PATH, get(page).post(start))
        .route("/pair.md", get(page))
        .route("/pair.json", get(page))
        .route("/pair/finish", post(finish))
        .route("/pair/approve", post(approve))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seats() -> (Seats, PathBuf) {
        let dir = std::env::temp_dir().join(format!("web-seat-{}-{}", std::process::id(), hex(&random::<4>().unwrap())));
        std::fs::create_dir_all(&dir).unwrap();
        let key = dir.join("seat.key");
        (Seats::new(Some(key.display().to_string())), key)
    }

    #[test]
    fn hmac_matches_rfc4231_case_2_shape() {
        // 열쇠 길이가 다르니 값 대신 성질을 본다: 같은 글은 같은 서명, 한 글자만 달라도 다른 서명
        let k = [7u8; 32];
        assert_eq!(hmac(&k, "a"), hmac(&k, "a"));
        assert_ne!(hmac(&k, "a"), hmac(&k, "b"));
        assert_ne!(hmac(&k, "a"), hmac(&[8u8; 32], "a"));
    }

    #[test]
    fn request_approve_finish_and_verify() {
        let (s, key) = seats();
        let t = 1_800_000_000;
        let (secret, code) = s.request(Door::Local, t).unwrap();
        assert_eq!(code.len(), 6);
        assert!(std::fs::read_to_string(&key).unwrap().trim().len() == 64, "열쇠 파일을 만든다");
        let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&key).unwrap().permissions());
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(s.waiting(t), 1);
        assert_eq!(s.finish(&secret, Door::Local, t + 1), None, "승인 전에는 자리를 주지 않는다");
        assert!(!s.approve("000000x", t));
        assert!(s.approve(&code, t + 10));
        assert!(!s.approve(&code, t + 11), "한 번만");
        assert_eq!(s.finish(&secret, Door::Served, t + 12), None, "다른 문에서는 받지 못한다");
        let seat = s.finish(&secret, Door::Local, t + 12).unwrap();
        assert_eq!(s.finish(&secret, Door::Local, t + 13), None, "요청은 한 번 쓰면 없어진다");
        assert!(s.verify(&seat, Door::Local, t + 100));
        assert!(!s.verify(&seat, Door::Served, t + 100), "문이 다르면 안 된다");
        assert!(!s.verify(&seat, Door::Local, t + 12 + SEAT_DAYS * 86_400), "30일 뒤에는 안 된다");
        let mut bad = seat.clone();
        bad.replace_range(3..4, if &seat[3..4] == "9" { "8" } else { "9" });
        assert!(!s.verify(&bad, Door::Local, t + 100), "만료를 고치면 서명이 안 맞는다");
        assert!(!s.verify("s1.x", Door::Local, t));
        // 열쇠 파일을 지우면(다시 띄운 뒤) 모든 자리가 풀린다
        std::fs::remove_file(&key).unwrap();
        let fresh = Seats::new(Some(key.display().to_string()));
        assert!(!fresh.verify(&seat, Door::Local, t + 100));
        // 요청은 5분이 지나면 없어진다
        let (_, c2) = s.request(Door::Local, t).unwrap();
        assert!(!s.approve(&c2, t + PAIR_SECS));
        assert!(!Seats::new(None).on());
    }

    #[test]
    fn cookie_reads_one_name() {
        let mut h = HeaderMap::new();
        h.append(COOKIE, "a=1; engram_seat=s1.x; b=2".parse().unwrap());
        assert_eq!(cookie(&h, "engram_seat"), Some("s1.x"));
        assert_eq!(cookie(&h, "c"), None);
    }
}
