//! 문 앞 검사. 모든 요청이 지나간다: Host·Origin → 문(이 맥 안 / serve 뒤) → 토큰 → 누구인지(`Caller`).
//! 누가 무엇을 할 수 있는지는 화면이 아니라 여기와 `actions::gate` 가 정한다. 응답에는 보안 머리글을 붙인다.

use std::collections::HashSet;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_SECURITY_POLICY, HOST, ORIGIN, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;

use crate::Web;
use crate::views::refuse;

/// 앞문(`tailscale serve`)이 붙이는 머리글. 이 맥 안 문에 이것이 오면 누가 바깥을 이어 붙인 것이다.
pub const PROXY_HEADERS: [&str; 4] = ["X-Forwarded-For", "Forwarded", "Tailscale-User-Login", "Tailscale-Funnel-Request"];

/// 화면이 받는 이 맥 안 이름.
pub const LOOPBACK_NAMES: [&str; 2] = ["127.0.0.1", "localhost"];

/// 스크립트·글꼴·그림·홈 화면 앱 manifest 는 이 서버 것만. 인라인 스크립트와 인라인 style 속성도 막는다(그래서 화면에 style="…" 이 없다).
pub const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; \
                       connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    /// 127.0.0.1 의 `[web] url`. 이 맥 안에서만 닿는다.
    Local,
    /// 127.0.0.1 의 `[web] serve_port`. `tailscale serve`(HTTPS) 앞문만 손님이다.
    Served,
}

/// 요청한 쪽. 쓰기는 사람 기기와 봇만 한다. 이 맥 안에서 토큰 없이 온 것과 확인하지 못한 기기는 보기만이다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
    /// 이 맥 안 문에서 토큰 없이 온 요청. 보기만이다. 이 맥에서는 봇도 같은 계정으로 돌아 사람과 가를 수 없어서다.
    /// 읽기는 주인 토큰으로 한다(이 맥의 봇은 어차피 그 토큰 파일을 읽을 수 있다).
    Local,
    /// serve 문의 tailnet 기기 가운데 사람 기기로 확인하지 못한 것. 보기만, 읽기는 토큰 없이. `why` 는 까닭 코드
    /// (`unchecked` 는 아직 묻기 전, 그 밖은 `device::whois` 의 코드).
    Device { ip: String, why: &'static str },
    /// 사람 기기(serve 문, `[web] human_devices` 에 있는 StableID). 주인 토큰으로 읽고 쓴다. `device` 는 MagicDNS 이름.
    Human { device: String },
    /// `Authorization: Bearer egt_…`. 토큰을 그대로 API 에 넘기고, 범위는 API 가 본다.
    Bot { token: String },
}

impl Caller {
    pub fn is_bot(&self) -> bool {
        matches!(self, Caller::Bot { .. })
    }

    pub fn can_write(&self) -> bool {
        matches!(self, Caller::Human { .. } | Caller::Bot { .. })
    }

    /// .json 의 `you.as`.
    pub fn code(&self) -> &'static str {
        match self {
            Caller::Local => "local",
            Caller::Device { .. } => "device",
            Caller::Human { .. } => "human",
            Caller::Bot { .. } => "bot",
        }
    }

    /// 보기만인 까닭(쓰기 거절 코드). 쓸 수 있으면 없다.
    pub fn read_only(&self) -> Option<&'static str> {
        match self {
            Caller::Local => Some("local_read_only"),
            Caller::Device { .. } => Some("device_read_only"),
            _ => None,
        }
    }
}

/// `egt_` 와 16진 소문자 64자. 모양이 틀리면 API 에 묻지 않고 401 이다.
pub fn well_formed(token: &str) -> bool {
    token.strip_prefix("egt_").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

pub enum Bearer {
    None,
    Bad,
    Token(String),
}

pub fn bearer(headers: &HeaderMap) -> Bearer {
    let mut all = headers.get_all(AUTHORIZATION).iter();
    let Some(v) = all.next() else { return Bearer::None };
    if all.next().is_some() {
        return Bearer::Bad;
    }
    match v.to_str().ok().and_then(|s| s.strip_prefix("Bearer ")) {
        Some(t) if well_formed(t) => Bearer::Token(t.to_owned()),
        _ => Bearer::Bad,
    }
}

/// 100.64.0.0/10.
pub fn in_tailnet(ip: &std::net::Ipv4Addr) -> bool {
    u32::from(*ip) & 0xFFC0_0000 == 0x6440_0000
}

/// `tailscale serve` 가 넘긴 사람 기기 주소. 앞문은 받은 `X-Forwarded-For` 를 버리고 연결한 주소 하나로 새로 적는다.
/// 그래서 값이 꼭 하나, tailnet 대역의 IPv4 하나여야 한다. 인터넷 손님(Funnel)과 HTTPS 가 아닌 요청은 받지 않는다.
pub fn served_peer(headers: &HeaderMap) -> Option<String> {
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
    let addr = ip.parse::<std::net::Ipv4Addr>().ok()?;
    (in_tailnet(&addr) && addr.to_string() == ip).then(|| ip.to_owned())
}

fn one_header(headers: &HeaderMap, name: HeaderName) -> Result<Option<&str>, ()> {
    let mut all = headers.get_all(name).iter();
    let Some(v) = all.next() else { return Ok(None) };
    if all.next().is_some() {
        return Err(());
    }
    v.to_str().map(Some).map_err(|_| ())
}

/// 문 하나가 받는 Host 이름.
pub fn names(web: &Web, door: Door) -> HashSet<String> {
    match door {
        Door::Local => LOOPBACK_NAMES.iter().map(|s| (*s).to_owned()).collect(),
        Door::Served => web.cfg.allowed.clone(),
    }
}

/// 누구인지 정한다. 거절이면 (코드, 까닭)이다.
pub fn caller(headers: &HeaderMap, door: Door, names: &HashSet<String>) -> Result<Caller, (u16, &'static str)> {
    let host = one_header(headers, HOST).map_err(|_| (400, "bad_host"))?;
    let origin = one_header(headers, ORIGIN).map_err(|_| (403, "bad_origin"))?;
    // Host 가 없으면 HTTP/1.1 이 아니다. 화면은 받지 않는다
    if host.is_none() {
        return Err((400, "bad_host"));
    }
    if let Some(why) = engram_core::url::refuse_reason(host, origin, names) {
        return Err((403, why));
    }
    let device = match door {
        Door::Local => {
            if PROXY_HEADERS.iter().any(|h| headers.contains_key(*h)) {
                return Err((403, "proxied_local"));
            }
            None
        }
        Door::Served => Some(served_peer(headers).ok_or((403, "not_served"))?),
    };
    match bearer(headers) {
        Bearer::Bad => Err((401, "bad_token")),
        Bearer::Token(token) => Ok(Caller::Bot { token }),
        Bearer::None => Ok(match device {
            None => Caller::Local,
            Some(ip) => Caller::Device { ip, why: "unchecked" },
        }),
    }
}

/// 사람이 하는 쓰기(POST·DELETE)는 이 화면이 낸 양식에서 와야 한다. 브라우저는 그때 Origin 을 붙이고, 그 값은 이 문의 주소와
/// 글자까지 같아야 한다(포트까지. 같은 맥의 다른 포트에서 꾸민 양식을 막는다). Origin 을 붙이지 않는 옛 브라우저도
/// `Sec-Fetch-Site: same-origin` 은 붙인다. 둘 다 없으면 다른 곳에서 꾸민 요청으로 본다.
pub fn same_origin_write(headers: &HeaderMap, door: Door) -> bool {
    let scheme = match door {
        Door::Local => "http",
        Door::Served => "https",
    };
    match (one_header(headers, ORIGIN), one_header(headers, HOST)) {
        (Ok(Some(origin)), Ok(Some(host))) => origin.eq_ignore_ascii_case(&format!("{scheme}://{host}")),
        (Ok(None), _) => headers.get("Sec-Fetch-Site").is_some_and(|v| v == "same-origin"),
        _ => false,
    }
}

pub fn secure_headers(headers: &mut HeaderMap) {
    let set = |h: &mut HeaderMap, k: HeaderName, v: &'static str| {
        h.insert(k, HeaderValue::from_static(v));
    };
    // 그림·파일처럼 처리기가 더 좁은 CSP 를 단 답은 그대로 둔다
    if !headers.contains_key(CONTENT_SECURITY_POLICY) {
        set(headers, CONTENT_SECURITY_POLICY, CSP);
    }
    set(headers, X_CONTENT_TYPE_OPTIONS, "nosniff");
    // no-referrer 면 브라우저가 같은 곳에서 낸 양식·htmx POST 에도 `Origin: null` 을 붙여 쓰기가 모두 거절된다.
    // same-origin 은 같은 곳에만 Referer·Origin 을 그대로 보내고 다른 곳으로는 아무것도 보내지 않는다
    set(headers, REFERRER_POLICY, "same-origin");
    set(headers, X_FRAME_OPTIONS, "DENY");
    set(headers, HeaderName::from_static("cross-origin-resource-policy"), "same-origin");
    set(headers, HeaderName::from_static("cross-origin-opener-policy"), "same-origin");
    if !headers.contains_key(CACHE_CONTROL) {
        set(headers, CACHE_CONTROL, "no-store");
    }
}

#[derive(Clone)]
pub struct Gate {
    pub web: Arc<Web>,
    pub door: Door,
    pub names: Arc<HashSet<String>>,
}

/// 모든 요청의 첫 자리. 통과하면 `Caller` 를 요청에 넣는다. serve 문의 기기는 여기서 사람 기기인지 묻는다.
pub async fn check(State(gate): State<Gate>, mut req: Request, next: Next) -> Response {
    let mut resp = match caller(req.headers(), gate.door, &gate.names) {
        Ok(who) => {
            let who = match who {
                Caller::Device { ip, .. } => match gate.web.devices.human(&ip).await {
                    Ok(device) => Caller::Human { device },
                    Err(why) => Caller::Device { ip, why },
                },
                other => other,
            };
            // 사람 기기에서 승인받은 자리(맥미니 화면). 토큰 없는 보기만 부름에만 본다
            let who = match who {
                Caller::Local | Caller::Device { .. }
                    if crate::seat::cookie(req.headers(), crate::seat::SEAT_COOKIE)
                        .is_some_and(|c| gate.web.seats.verify(c, gate.door, gate.web.clock.now().as_second())) =>
                {
                    let at = if gate.door == Door::Local { "local" } else { "served" };
                    Caller::Human { device: format!("{}{at}", crate::seat::SEAT_DEVICE) }
                }
                other => other,
            };
            req.extensions_mut().insert(who);
            req.extensions_mut().insert(gate.door);
            next.run(req).await
        }
        Err((code, why)) => refuse(&gate.web, req.uri().path(), req.headers(), code, why),
    };
    secure_headers(resp.headers_mut());
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut m = HeaderMap::new();
        for (k, v) in pairs {
            m.append(HeaderName::from_static(k), HeaderValue::from_str(v).unwrap());
        }
        m
    }

    fn local() -> HashSet<String> {
        LOOPBACK_NAMES.iter().map(|s| (*s).to_owned()).collect()
    }

    /// tailnet 대역의 한 주소. 주소를 글로 적지 않는다(공개 저장소 경계 검사).
    fn tailnet(last: u8) -> String {
        std::net::Ipv4Addr::new(100, 64, 0, last).to_string()
    }

    // 지어낸 토큰이다. 토큰 모양을 글로 적지 않는다(공개 저장소 경계 검사)
    const TOKEN: &str = concat!("egt", "_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");

    #[test]
    fn local_door_owner_bot_and_refusals() {
        let n = local();
        assert_eq!(caller(&h(&[("host", "127.0.0.1:8772")]), Door::Local, &n), Ok(Caller::Local));
        let bot = format!("Bearer {TOKEN}");
        assert_eq!(
            caller(&h(&[("host", "localhost:8772"), ("authorization", &bot)]), Door::Local, &n),
            Ok(Caller::Bot { token: TOKEN.into() })
        );
        assert_eq!(caller(&h(&[("host", "evil.example")]), Door::Local, &n), Err((403, "bad_host")));
        assert_eq!(caller(&h(&[("host", "127.0.0.1"), ("origin", "https://evil.example")]), Door::Local, &n), Err((403, "bad_origin")));
        assert_eq!(caller(&h(&[]), Door::Local, &n), Err((400, "bad_host")));
        let peer = tailnet(9);
        assert_eq!(caller(&h(&[("host", "127.0.0.1"), ("x-forwarded-for", &peer)]), Door::Local, &n), Err((403, "proxied_local")));
        for bad in ["Bearer egt_short", "Basic abc", "Bearer EGT_0123", &format!("Bearer {}", TOKEN.to_uppercase())] {
            assert_eq!(caller(&h(&[("host", "127.0.0.1"), ("authorization", bad)]), Door::Local, &n), Err((401, "bad_token")), "{bad}");
        }
        let two = h(&[("host", "127.0.0.1"), ("authorization", &bot), ("authorization", &bot)]);
        assert_eq!(caller(&two, Door::Local, &n), Err((401, "bad_token")));
    }

    #[test]
    fn served_door_takes_one_tailnet_peer_over_https() {
        let n: HashSet<String> = ["mac.example".to_owned()].into();
        let peer = tailnet(3);
        let ok = [("host", "mac.example:8769"), ("x-forwarded-proto", "https"), ("x-forwarded-for", peer.as_str())];
        assert_eq!(caller(&h(&ok), Door::Served, &n), Ok(Caller::Device { ip: peer.clone(), why: "unchecked" }));
        assert_eq!(caller(&h(&[("host", "127.0.0.1"), ok[1], ok[2]]), Door::Served, &n), Err((403, "bad_host")));
        assert_eq!(caller(&h(&[ok[0], ok[2]]), Door::Served, &n), Err((403, "not_served")));
        assert_eq!(caller(&h(&[ok[0], ok[1], ("x-forwarded-for", "192.168.0.2")]), Door::Served, &n), Err((403, "not_served")));
        assert_eq!(
            caller(&h(&[ok[0], ok[1], ("x-forwarded-for", &format!("{}, {}", tailnet(1), tailnet(2)))]), Door::Served, &n),
            Err((403, "not_served"))
        );
        assert_eq!(caller(&h(&[ok[0], ok[1], ok[2], ("tailscale-funnel-request", "?1")]), Door::Served, &n), Err((403, "not_served")));
    }

    #[test]
    fn writes_need_a_page_origin() {
        let local = [("host", "127.0.0.1:8772")];
        assert!(same_origin_write(&h(&[local[0], ("origin", "http://127.0.0.1:8772")]), Door::Local));
        assert!(!same_origin_write(&h(&[local[0], ("origin", "http://127.0.0.1:8766")]), Door::Local));
        assert!(!same_origin_write(&h(&[local[0], ("origin", "https://127.0.0.1:8772")]), Door::Local));
        assert!(same_origin_write(&h(&[("host", "mac.example:8769"), ("origin", "https://mac.example:8769")]), Door::Served));
        assert!(same_origin_write(&h(&[local[0], ("sec-fetch-site", "same-origin")]), Door::Local));
        assert!(!same_origin_write(&h(&[local[0], ("sec-fetch-site", "cross-site")]), Door::Local));
        assert!(!same_origin_write(&h(&local), Door::Local));
    }
}
