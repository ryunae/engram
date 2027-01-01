//! 회계를 따로 도는 서버(registro)로 옮긴 뒤의 문(설정 `[registro]`).
//!
//! 칸이 있으면 회계는 그쪽이 본체다. 이 API 는 받은 내역 넣기(`POST /ledger/inbox`) 하나만 그쪽으로 넘기고, 나머지 장부 길은
//! 모두 410 `ledger_moved` 로 닫는다. 멈춘 옛 장부를 읽고 지금 값으로 아는 일이 없게 읽기도 닫는다.
//! - 넘길 때 누가 넣었는지(`actor`)와 바깥 문으로 왔는지(`door`)를 같이 준다. 그쪽은 이 토큰(relay 범위)에서만 그 둘을 믿는다.
//! - 못 넘기면 503 `ledger_down` 이다. 옛 장부에 대신 넣지 않는다. 같은 줄을 다시 보내도 그쪽이 한 번만 받으니 다시 보내면 된다.
//! - 칸은 있는데 주소나 토큰 파일이 틀려도 마찬가지로 닫힌 채 `ledger_down` 이다(시작할 때 로그에 한 줄).
//! - 칸을 지우고 다시 띄우면 이 DB 의 장부로 돌아온다(옮긴 뒤 되돌리기).

use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use engram_core::json::{self, Value};
use engram_core::url::urlsplit;

use crate::App;
use crate::fail::{D, Fail, R, bad, reject};

const TIMEOUT: Duration = Duration::from_secs(10);
/// 답은 `{received, same}` 이나 거절 한 줄이다.
const ANSWER_MAX: u64 = 64 * 1024;
const INBOX: &str = "/ledger/inbox";

/// 넘길 곳.
#[derive(Debug, PartialEq, Eq)]
struct To {
    /// `http://127.0.0.1:8630`
    url: String,
    token_file: PathBuf,
}

/// 회계를 옮겼는지. 칸이 있기만 하면 옮긴 것이다.
pub fn moved(raw: &toml::Table) -> bool {
    raw.contains_key("registro")
}

/// 옮긴 뒤 닫힌 길인지. 받은 내역 넣기만 열려 있다.
pub fn closed(raw: &toml::Table, method: &str, path: &str) -> bool {
    let ledger = path == "/ledger" || path.starts_with("/ledger/");
    ledger && moved(raw) && !(method == "POST" && path == INBOX)
}

/// 설정을 읽는다. 토큰이 암호 없이 가니 이 기계 안(127.0.0.1, localhost)의 http 주소만 받는다. 경로는 붙이지 않는다.
fn to_of(raw: &toml::Table) -> Option<To> {
    let t = raw.get("registro")?.as_table()?;
    let url = t.get("url")?.as_str()?.trim().trim_end_matches('/');
    let s = urlsplit(url).ok()?;
    let ok = s.scheme.as_deref() == Some("http")
        && matches!(s.hostname().as_deref(), Some("127.0.0.1" | "localhost"))
        && s.netloc.as_deref().is_some_and(|n| !n.contains('@'))
        && s.path.is_empty()
        && s.query.is_none()
        && s.fragment.is_none()
        && s.port().is_ok();
    let token_file = t.get("token_file").and_then(toml::Value::as_str).filter(|p| !p.trim().is_empty()).map(engram_core::expand)?;
    ok.then(|| To { url: url.to_owned(), token_file })
}

/// 시작할 때 로그에 한 줄.
pub fn say_hello(raw: &toml::Table) {
    if moved(raw) {
        match to_of(raw) {
            Some(t) => say!("회계는 {} 로 옮김. 받은 내역 넣기만 넘긴다", t.url),
            None => say!(
                "설정 [registro] 가 틀렸다(url 은 http://127.0.0.1:포트, token_file 은 파일). 장부 길은 닫혀 있고 받은 내역도 못 넘긴다"
            ),
        }
    }
}

/// 토큰은 부를 때마다 읽는다. 바꿔도 다시 띄우지 않는다.
fn token(to: &To) -> Option<String> {
    let t = std::fs::read_to_string(&to.token_file).ok()?;
    let t = t.trim();
    (!t.is_empty() && t.len() <= 200 && t.bytes().all(|b| b.is_ascii_graphic())).then(|| t.to_owned())
}

/// 보낸다. (상태, 답). 답이 없으면 까닭.
fn send(url: &str, token: &str, body: &str) -> Result<(u16, Value), &'static str> {
    let agent = ureq::AgentBuilder::new().timeout(TIMEOUT).redirects(0).try_proxy_from_env(false).build();
    let sent = agent.post(url).set("Content-Type", "application/json").set("Authorization", &format!("Bearer {token}")).send_string(body);
    let resp = match sent {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(t)) => {
            return Err(match t.kind() {
                ureq::ErrorKind::ConnectionFailed => "unreachable",
                ureq::ErrorKind::Io => "timeout",
                _ => "transport",
            });
        }
    };
    let status = resp.status();
    let mut raw = Vec::new();
    resp.into_reader().take(ANSWER_MAX).read_to_end(&mut raw).map_err(|_| "timeout")?;
    json::loads_bytes(&raw).map(|v| (status, v)).map_err(|_| "not_json")
}

/// 그쪽 답을 이 API 의 답으로. 보낸 줄이 틀렸거나(400) 그쪽이 읽기 전용이면(423) 그대로 알리고, 토큰과 설정 탓은 부른 봇이
/// 고칠 수 없으니 `ledger_down` 으로 묶고 로그에만 적는다.
fn judge(status: u16, answer: Value) -> R {
    let Value::Dict(mut d) = answer else { return Err(down("not_json")) };
    if status == 200 {
        let pick = |d: &mut D, k: &str| d.shift_remove(k).filter(|v| matches!(v, Value::Int(_)));
        let (received, same) = (pick(&mut d, "received"), pick(&mut d, "same"));
        return match (received, same) {
            (Some(r), Some(s)) => Ok(Value::dict([("received", r), ("same", s)])),
            _ => Err(down("bad_answer")),
        };
    }
    let text = |k: &str| match d.get(k) {
        Some(Value::Str(s)) => s.clone(),
        _ => String::new(),
    };
    match (status, text("error").as_str()) {
        (400, "bad_request") => Err(bad(text("detail").chars().take(200).collect::<String>())),
        (400, "invalid_change") => Err(reject("invalid_change")),
        (423, "read_only") => Err(reject("read_only")),
        (_, code) => {
            let clean = !code.is_empty() && code.len() <= 64 && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
            Err(down(if clean { code } else { "refused" }))
        }
    }
}

fn down(why: &str) -> Fail {
    say!("회계로 못 넘김 {why}");
    reject("ledger_down")
}

impl App {
    /// 받은 내역을 그쪽으로 넘긴다. `p` 는 actor 를 뺀 본문이고 door 는 이 API 가 정한 값이다.
    pub async fn inbox_relay(&self, actor: &str, mut p: D) -> R {
        let Some(to) = to_of(&self.raw) else { return Err(down("bad_config")) };
        let Some(token) = token(&to) else { return Err(down("no_token")) };
        p.insert("actor".to_owned(), Value::str(actor));
        let body = json::dumps(&Value::Dict(p), false, false);
        let url = format!("{}{INBOX}", to.url);
        match tokio::task::spawn_blocking(move || send(&url, &token, &body)).await {
            Ok(Ok((status, answer))) => judge(status, answer),
            Ok(Err(why)) => Err(down(why)),
            Err(_) => Err(down("crash")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conf(text: &str) -> toml::Table {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn settings() {
        let good = conf("[registro]\nurl = \"http://127.0.0.1:8630/\"\ntoken_file = \"/x/relay\"\n");
        assert_eq!(to_of(&good), Some(To { url: "http://127.0.0.1:8630".into(), token_file: "/x/relay".into() }));
        assert!(moved(&good) && !moved(&conf("")));
        // 틀린 칸도 옮긴 것으로 본다. 옛 장부에 쓰지 않는다
        for url in ["https://ledger.example", "http://ledger.example:8630", "http://127.0.0.1:8630/x", "http://127.0.0.1:8630?a=1", ""] {
            let c = conf(&format!("[registro]\nurl = \"{url}\"\ntoken_file = \"/x/relay\"\n"));
            assert!(moved(&c) && to_of(&c).is_none(), "{url}");
        }
        assert!(to_of(&conf("[registro]\nurl = \"http://127.0.0.1:8630\"\n")).is_none());
    }

    #[test]
    fn only_the_inbox_put_stays_open() {
        let on = conf("[registro]\n");
        for (m, p) in [("GET", "/ledger/txns"), ("GET", "/ledger/inbox"), ("POST", "/ledger/draft"), ("POST", "/ledger/inbox/accept")] {
            assert!(closed(&on, m, p), "{m} {p}");
            assert!(!closed(&conf(""), m, p), "{m} {p}");
        }
        assert!(!closed(&on, "POST", "/ledger/inbox"));
        assert!(!closed(&on, "GET", "/ledgers") && !closed(&on, "GET", "/items"));
    }

    #[test]
    fn answers() {
        let v = |s: &str| json::loads(s).unwrap();
        let code = |r: R| match r {
            Err(Fail::Reject(c, _)) => c,
            Err(Fail::Bad(d)) => format!("bad: {d}"),
            other => panic!("{other:?}"),
        };
        assert_eq!(judge(200, v(r#"{"received": 2, "same": 1, "x": "y"}"#)).unwrap(), v(r#"{"received": 2, "same": 1}"#));
        assert_eq!(code(judge(200, v(r#"{"ok": true}"#))), "ledger_down");
        assert_eq!(code(judge(400, v(r#"{"error": "bad_request", "detail": "items 는 1~200줄"}"#))), "bad: items 는 1~200줄");
        assert_eq!(code(judge(400, v(r#"{"error": "invalid_change"}"#))), "invalid_change");
        assert_eq!(code(judge(423, v(r#"{"error": "read_only"}"#))), "read_only");
        for (st, body) in
            [(401, r#"{"error": "bad_token"}"#), (403, r#"{"error": "bad_host"}"#), (404, "[]"), (503, r#"{"error": "db_error"}"#)]
        {
            assert_eq!(code(judge(st, v(body))), "ledger_down", "{st}");
        }
    }
}
