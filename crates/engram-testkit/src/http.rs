//! 작은 HTTP 손님. 서버가 응답마다 연결을 닫으므로 끝까지 읽는다. 날것 바이트도 보낼 수 있다.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::Value;

use crate::proc::assert_not_live;

#[derive(Debug)]
pub struct Resp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Resp {
    /// 본문 JSON. 비었으면 `{}`.
    pub fn json(&self) -> Value {
        if self.body.is_empty() {
            return Value::Object(Default::default());
        }
        serde_json::from_slice(&self.body).unwrap_or_else(|e| panic!("JSON 이 아님({e}): {}", self.text()))
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// 머리글 값. 이름은 대소문자를 가리지 않는다.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map(|h| h.1.as_str())
    }
}

/// 요청 바이트를 그대로 보내고 응답을 읽는다.
pub fn raw(port: u16, request: &[u8]) -> Resp {
    try_raw(port, request, Duration::from_secs(60)).unwrap_or_else(|e| panic!("{e}"))
}

/// `raw` 와 같고 실패를 돌려준다. 닿지 않거나, `timeout` 안에 아무 답이 없거나, 응답 머리가 없으면 오류다.
pub fn try_raw(port: u16, request: &[u8], timeout: Duration) -> std::io::Result<Resp> {
    assert_not_live(port);
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(timeout))?;
    s.write_all(request)?;
    let mut buf = Vec::new();
    if let Err(e) = s.read_to_end(&mut buf)
        && buf.is_empty()
    {
        return Err(e);
    }
    parse(&buf).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, format!("응답 머리가 없음: {:?}", String::from_utf8_lossy(&buf)))
    })
}

fn parse(buf: &[u8]) -> Option<Resp> {
    let end = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buf[..end]);
    let mut lines = head.split("\r\n");
    let status = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|c| c.parse().ok())?;
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.to_owned(), v.trim().to_owned())).collect();
    Some(Resp { status, headers, body: buf[end + 4..].to_vec() })
}

/// `urllib` 처럼 보낸다. 본문이 있으면 `Content-Type: application/json` 이 기본이다.
pub fn request(port: u16, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> Resp {
    raw(port, &encode(port, method, path, body, headers))
}

/// `request` 와 같고 실패를 돌려준다(`try_raw`).
pub fn try_request(
    port: u16,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    headers: &[(&str, &str)],
    timeout: Duration,
) -> std::io::Result<Resp> {
    try_raw(port, &encode(port, method, path, body, headers), timeout)
}

/// `request` 가 보내는 바이트.
pub fn encode(port: u16, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> Vec<u8> {
    let mut req = format!("{method} {path} HTTP/1.1\r\n");
    let has = |n: &str| headers.iter().any(|h| h.0.eq_ignore_ascii_case(n));
    if !has("Host") {
        req.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    if !has("Content-Type") {
        req.push_str("Content-Type: application/json\r\n");
    }
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("Connection: close\r\n");
    if let Some(b) = body {
        req.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");
    let mut bytes = req.into_bytes();
    bytes.extend_from_slice(body.unwrap_or_default());
    bytes
}

/// 요청을 보내고 `(상태, JSON)` 을 받는다.
pub fn call(port: u16, method: &str, path: &str, body: Option<&Value>) -> (u16, Value) {
    let b = body.map(|v| v.to_string().into_bytes());
    let r = request(port, method, path, b.as_deref(), &[]);
    (r.status, r.json())
}
