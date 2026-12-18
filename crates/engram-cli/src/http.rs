//! `engram.cli.call`. 시스템 프록시를 타지 않는다. engram_url 은 이 맥 안이다.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use engram_core::json::{LoadError, Value, loads_bytes};
use engram_core::py;

use crate::commands::dict;
use crate::{Status, Stop};

fn timed_out(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut at = Some(e);
    while let Some(err) = at {
        if let Some(io) = err.downcast_ref::<io::Error>()
            && matches!(io.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock)
        {
            return true;
        }
        at = err.source();
    }
    false
}

fn gone(timeout: bool) -> Stop {
    Stop::Api(if timeout { Status::Timeout } else { Status::Unreachable }, Value::Dict(Default::default()))
}

/// `이름:` 으로 시작해야 URL 이다.
fn has_scheme(url: &str) -> bool {
    url.find(':').is_some_and(|i| i > 0 && !url[..i].contains('/'))
}

/// 설정 `token_dir`(main 이 넣는다). 환경 변수 토큰이 없을 때 쓰기 본문의 `actor` 이름의 파일을 이 폴더에서 읽는다.
/// 작업판 훅처럼 실행 환경에 변수를 넣을 자리가 없는 도구(Cursor, Grok Build)를 위한 길이다.
pub static TOKEN_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 봇 토큰(`egt_…`). 환경 변수 `ENGRAM_TOKEN`, 없으면 `ENGRAM_TOKEN_FILE` 이 가리키는 파일의 첫 줄,
/// 그것도 없으면 `TOKEN_DIR/<본문 actor>` 의 첫 줄. 다 없으면 보내지 않는다.
/// API 는 토큰이 없으면 지금처럼 본문 actor 를 받는다(설정 `engram_require_token` 을 켜기 전까지).
pub fn token(body: Option<&[u8]>) -> Option<String> {
    let body = body.and_then(|b| loads_bytes(b).ok());
    token_as(body.as_ref().and_then(file_name))
}

/// [`token`] 과 같되 `TOKEN_DIR` 에서 읽을 이름표를 부르는 쪽이 준다. 읽기(`brief --actor`)에도 토큰을 싣는 길이다.
pub fn token_as(actor: Option<&str>) -> Option<String> {
    let from_env = std::env::var("ENGRAM_TOKEN").ok().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    from_env
        .or_else(|| first_line(Path::new(&std::env::var_os("ENGRAM_TOKEN_FILE").filter(|p| !p.is_empty())?)))
        .or_else(|| first_line(&TOKEN_DIR.get()?.join(actor.filter(|a| safe_name(a))?)))
}

/// 본문 `actor` 가 파일 이름으로 쓸 만하면 그 이름.
fn file_name(body: &Value) -> Option<&str> {
    let Value::Dict(d) = body else { return None };
    let Some(Value::Str(a)) = d.get("actor") else { return None };
    safe_name(a).then_some(a.as_str())
}

/// 경로를 벗어나는 이름은 받지 않는다.
fn safe_name(a: &str) -> bool {
    !a.is_empty() && !a.starts_with('.') && !a.contains(['/', '\\', '\0'])
}

fn first_line(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().next().map(|l| l.trim().to_owned()).filter(|t| !t.is_empty())
}

pub fn call(url: &str, method: &str, path: &str, body: Option<&[u8]>, timeout: Duration) -> Result<Value, Stop> {
    call_with(url, method, path, body, timeout, token(body))
}

/// [`call`] 과 같되 보낼 토큰을 부르는 쪽이 정한다(`None` 이면 보내지 않는다). 상태 화면이 장부를 읽을 때 소유자 토큰을 고른다.
pub fn call_with(
    url: &str,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    timeout: Duration,
    bearer: Option<String>,
) -> Result<Value, Stop> {
    let full = format!("{}{path}", url.trim_end_matches('/'));
    if !has_scheme(&full) {
        return Err(Stop::Crash(format!("ValueError: unknown url type: {}", py::repr(&Value::str(&full)))));
    }
    let agent =
        ureq::AgentBuilder::new().timeout_connect(timeout).timeout_read(timeout).timeout_write(timeout).user_agent("engram-cli").build();
    let mut req = agent.request(method, &full).set("Content-Type", "application/json; charset=utf-8").set("Connection", "close");
    if let Some(t) = bearer {
        req = req.set("Authorization", &format!("Bearer {t}"));
    }
    let sent = match body {
        Some(b) => req.send_bytes(b),
        None => req.call(),
    };
    let resp = match sent {
        Ok(r) | Err(ureq::Error::Status(_, r)) => r,
        // urllib 은 돌고 도는 주소를 HTTPError 로 끝낸다. 답을 받은 것이라 닿지 않음(5)이 아니다
        Err(ureq::Error::Transport(t)) if t.kind() == ureq::ErrorKind::TooManyRedirects => return Err(Stop::Crash(t.to_string())),
        Err(ureq::Error::Transport(t)) => return Err(gone(timed_out(&t))),
    };
    let status = resp.status();
    let mut raw = Vec::new();
    // 오류 답의 본문을 읽다 끊기면 잡지 않은 예외로 죽는 자리다
    resp.into_reader()
        .read_to_end(&mut raw)
        .map_err(|e| if (200..300).contains(&status) { gone(timed_out(&e)) } else { Stop::Crash(e.to_string()) })?;
    let code = Status::Code(status);
    match loads_bytes(&raw) {
        Ok(out) if status >= 300 => Err(Stop::Api(code, out)),
        Ok(out) => Ok(out),
        Err(LoadError::Invalid) => Err(Stop::Api(code, Value::Dict(dict([("error", Value::str("not_json"))])))),
        Err(LoadError::TooDeep) => Err(Stop::Crash("RecursionError".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_file_name_from_actor() {
        let body = |a: &str| Value::dict([("actor", Value::str(a))]);
        assert_eq!(file_name(&body("grokbot(기록봇)")), Some("grokbot(기록봇)"));
        assert_eq!(file_name(&body("cursor")), Some("cursor"));
        for bad in ["", "../user", "a/b", ".hidden", "a\\b"] {
            assert_eq!(file_name(&body(bad)), None, "{bad}");
        }
        assert_eq!(file_name(&Value::dict([("log", Value::str("x"))])), None);
    }
}
