//! 바깥 모듈(론도 작업실, PM)에 엔그램이 먼저 묻는 길의 공용 조각. 설정의 주소를 거르고, 토큰 없이 한 번 읽는다.

use std::io::Read;
use std::time::Duration;

use engram_core::url::urlsplit;

/// 주소 하나를 나눈다. 사용자 정보, 물음표, # 이 있거나 보이는 ASCII 가 아니면 None. (scheme, netloc, host, path)
fn split(url: &str) -> Option<(String, String, String, String)> {
    if url.is_empty() || url.len() > 500 || !url.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    let s = urlsplit(url).ok()?;
    let netloc = s.netloc.clone()?;
    let host = s.hostname()?;
    if netloc.contains('@') || s.query.is_some() || s.fragment.is_some() || s.port().is_err() {
        return None;
    }
    Some((s.scheme.clone()?, netloc, host, s.path.clone()))
}

/// 읽을 주소. https 이거나 이 맥 안(127.0.0.1, localhost)의 http 만 쓴다.
pub fn near(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, _, host, _) = split(url)?;
    let ok = scheme == "https" || (scheme == "http" && matches!(host.as_str(), "127.0.0.1" | "localhost"));
    ok.then(|| url.to_owned())
}

/// 링크로 만들어도 되는 화면 주소(`https://호스트:포트`). https 이고 경로가 없을 때만(끝의 `/` 하나는 뗀다) 쓴다.
pub fn door_of(url: &str) -> Option<String> {
    let (scheme, netloc, _, path) = split(url.trim())?;
    (scheme == "https" && (path.is_empty() || path == "/")).then(|| format!("https://{netloc}"))
}

/// 묻는다. (상태, 답 글, 답이 없을 때의 까닭). 토큰과 몸이 없고, 다른 곳으로 옮기라는 답(3xx)과 프록시를 따르지 않는다.
/// 답은 `most` 보다 한 바이트 더 읽어, 넘으면 engram-link 가 너무 크다고 거절한다.
pub fn ask(url: &str, wait: Duration, most: usize) -> (u16, Vec<u8>, &'static str) {
    let agent = ureq::AgentBuilder::new().timeout(wait).redirects(0).try_proxy_from_env(false).build();
    let sent = agent.get(url).set("Accept", "application/json").set("User-Agent", "engram-link").call();
    let resp = match sent {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(t)) => {
            let why = match t.kind() {
                ureq::ErrorKind::Dns => "dns",
                ureq::ErrorKind::ConnectionFailed => "unreachable",
                ureq::ErrorKind::Io => "timeout",
                ureq::ErrorKind::TooManyRedirects => "redirect",
                _ => "transport",
            };
            return (0, Vec::new(), why);
        }
    };
    let status = resp.status();
    let mut body = Vec::new();
    let _ = resp.into_reader().take(most as u64 + 1).read_to_end(&mut body);
    (status, body, "")
}
