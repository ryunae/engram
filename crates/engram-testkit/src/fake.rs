//! 가짜 HTTP 서버.
//! 연결마다 스레드 하나, 응답 하나, 그리고 닫는다. 값이 사라질 때 멈춘다.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Req {
    pub method: String,
    /// 물음표 뒤까지 포함한 날것 경로.
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Req {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map(|h| h.1.as_str())
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json(status: u16, v: &Value) -> Reply {
        Reply { status, headers: vec![("Content-Type".into(), "application/json".into())], body: v.to_string().into_bytes() }
    }

    pub fn bytes(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Reply {
        Reply { status, headers: vec![("Content-Type".into(), content_type.into())], body: body.into() }
    }
}

/// 처리기가 `None` 을 돌려주면 답 없이 연결을 끊는다.
pub type Handler = dyn Fn(&Req) -> Option<Reply> + Send + Sync;

pub struct Fake {
    pub port: u16,
    stop: Arc<AtomicBool>,
    accept: Option<JoinHandle<()>>,
}

impl Fake {
    pub fn start(handler: impl Fn(&Req) -> Option<Reply> + Send + Sync + 'static) -> Fake {
        Self::on(TcpListener::bind("127.0.0.1:0").unwrap(), handler)
    }

    /// 정해 둔 포트에 띄운다(늦게 뜨는 모델 서버 흉내 등).
    pub fn on_port(port: u16, handler: impl Fn(&Req) -> Option<Reply> + Send + Sync + 'static) -> Fake {
        Self::on(TcpListener::bind(("127.0.0.1", port)).unwrap(), handler)
    }

    fn on(listener: TcpListener, handler: impl Fn(&Req) -> Option<Reply> + Send + Sync + 'static) -> Fake {
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let handler: Arc<Handler> = Arc::new(handler);
        let flag = stop.clone();
        let accept = std::thread::spawn(move || {
            for conn in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(conn) = conn else { continue };
                let h = handler.clone();
                std::thread::spawn(move || serve(conn, &*h));
            }
        });
        Fake { port, stop, accept: Some(accept) }
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

fn serve(mut conn: TcpStream, handler: &Handler) {
    let Some(req) = read_req(&mut conn) else { return };
    let Some(reply) = handler(&req) else { return };
    let mut head = format!("HTTP/1.0 {} X\r\n", reply.status);
    for (k, v) in &reply.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", reply.body.len()));
    let _ = conn.write_all(head.as_bytes());
    let _ = conn.write_all(&reply.body);
}

fn read_req(conn: &mut TcpStream) -> Option<Req> {
    // 소켓을 복제하지 않는다. 시험 150개가 함께 돌아 파일 번호가 모자라면 복제가 실패해 답 없이 끊겼다
    let mut r = BufReader::new(&*conn);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next()?.to_owned(), parts.next()?.to_owned());
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        r.read_line(&mut h).ok()?;
        let h = h.trim_end_matches(['\r', '\n']);
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    let len = headers.iter().find(|h| h.0.eq_ignore_ascii_case("content-length")).and_then(|h| h.1.parse().ok()).unwrap_or(0);
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    Some(Req { method, path, headers, body })
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

/// 가짜 tailscale 셸 스크립트. `whois --json <ip>` 만 받는다.
/// `ENGRAM_FAKE_WHOIS` 파일에 적힌 기기(phone, botbox, garbled)로 답하고, 그 옆 `whois-calls` 에 물은 주소를 한 줄씩 남긴다.
pub fn tailscale(dir: &Path) -> PathBuf {
    let path = dir.join("fake-tailscale");
    std::fs::write(
        &path,
        r#"#!/bin/sh
[ "$1" = whois ] && [ "$2" = --json ] && [ $# -eq 3 ] || exit 2
[ -n "${ENGRAM_FAKE_WHOIS+x}" ] || exit 1
printf '%s\n' "$3" >> "$(dirname "$ENGRAM_FAKE_WHOIS")/whois-calls" || exit 1
who=$(cat "$ENGRAM_FAKE_WHOIS") || exit 1
case "$who" in
  garbled) printf '{"Node": "\377"}\n'; exit 0;;
  phone) id=nFAKEPHONE0CNTRL; name=phone.example.ts.net.;;
  botbox) id=nFAKEBOTBOX0CNTRL; name=botbox.example.ts.net.;;
  *) exit 1;;
esac
printf '{"Node": {"StableID": "%s", "Name": "%s", "ComputedName": "%s", "Hostinfo": {"Hostname": "localhost"}}, "UserProfile": {"LoginName": "user@example.com", "DisplayName": "user"}}\n' "$id" "$name" "${name%%.*}"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}
