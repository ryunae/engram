//! 엔그램 API 를 부른다. 새 화면은 DB 에 붙지 않고 API 만 쓴다. 누가 부르는지에 따라 토큰이 다르다:
//! 사람 기기와 이 맥 안 문은 주인 토큰, 봇은 받은 토큰 그대로, 확인하지 못한 기기는 토큰 없이(핵심 읽기는 토큰 없이 된다).

use std::time::Duration;

use engram_cli::{Status, Stop};
use engram_core::json::Value;

use crate::guard::Caller;

pub const TIMEOUT: Duration = Duration::from_secs(10);
/// 파일을 싣는 쓰기(영수증)의 기다림. 10MB 는 16진 글자로 20MB 라 옛 화면처럼 넉넉히 둔다.
pub const FILE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq)]
pub enum ApiFail {
    /// API 가 답한 거절(상태 코드와 본문의 error).
    Refused(u16, String),
    Down,
    Timeout,
    Broken,
}

impl ApiFail {
    /// 화면이 낼 (상태 코드, 까닭).
    pub fn status(&self) -> (u16, &'static str) {
        match self {
            ApiFail::Refused(401, _) => (401, "bad_token"),
            ApiFail::Refused(403, e) if e == "token_scope" => (403, "token_scope"),
            ApiFail::Refused(403, _) => (403, "api_refused"),
            ApiFail::Refused(_, _) => (502, "api_refused"),
            ApiFail::Down => (503, "api_down"),
            ApiFail::Timeout => (504, "api_timeout"),
            ApiFail::Broken => (502, "api_broken"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Api {
    pub url: String,
}

impl Api {
    /// GET 하나.
    pub async fn get(&self, bearer: Option<String>, path: String) -> Result<Value, ApiFail> {
        self.call(bearer, "GET", path, None, TIMEOUT).await
    }

    /// 본문(JSON)이 있는 쓰기 하나(POST, PUT).
    pub async fn send(&self, bearer: Option<String>, method: &'static str, path: &str, body: &Value) -> Result<Value, ApiFail> {
        let raw = engram_core::json::dumps(body, false, false).into_bytes();
        self.call(bearer, method, path.to_owned(), Some(raw), TIMEOUT).await
    }

    /// 파일을 싣는 쓰기(POST). 기다림만 [`FILE_TIMEOUT`] 으로 길다.
    pub async fn send_file(&self, bearer: Option<String>, path: &str, body: &Value) -> Result<Value, ApiFail> {
        let raw = engram_core::json::dumps(body, false, false).into_bytes();
        self.call(bearer, "POST", path.to_owned(), Some(raw), FILE_TIMEOUT).await
    }

    /// 막히는 부름이라 따로 돌린다.
    async fn call(
        &self,
        bearer: Option<String>,
        method: &'static str,
        path: String,
        body: Option<Vec<u8>>,
        wait: Duration,
    ) -> Result<Value, ApiFail> {
        let url = self.url.clone();
        tokio::task::spawn_blocking(move || engram_cli::http::call_with(&url, method, &path, body.as_deref(), wait, bearer))
            .await
            .map_err(|_| ApiFail::Broken)?
            .map_err(|stop| match stop {
                Stop::Api(Status::Code(code), body) => {
                    let why = match &body {
                        Value::Dict(m) => match m.get("error") {
                            Some(Value::Str(s)) => s.clone(),
                            _ => String::new(),
                        },
                        _ => String::new(),
                    };
                    ApiFail::Refused(code, why)
                }
                Stop::Api(Status::Timeout, _) => ApiFail::Timeout,
                Stop::Api(Status::Unreachable, _) => ApiFail::Down,
                _ => ApiFail::Broken,
            })
    }
}

/// 부르는 쪽의 토큰.
pub fn bearer(caller: &Caller, owner_token: impl FnOnce() -> Option<String>) -> Option<String> {
    match caller {
        Caller::Local | Caller::Human { .. } => owner_token(),
        Caller::Device { .. } => None,
        Caller::Bot { token } => Some(token.clone()),
    }
}
