//! 엔그램 API 를 부른다. 새 화면은 DB 에 붙지 않고 API 만 쓴다. 누가 부르는지에 따라 토큰이 다르다:
//! 주인(이 맥 안 문)은 주인 토큰, 봇은 받은 토큰 그대로, 기기는 토큰 없이(핵심 읽기는 토큰 없이 된다).

use std::time::Duration;

use engram_cli::{Status, Stop};
use engram_core::json::Value;

use crate::guard::Caller;

pub const TIMEOUT: Duration = Duration::from_secs(10);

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
    /// GET 하나. 막히는 부름이라 따로 돌린다.
    pub async fn get(&self, bearer: Option<String>, path: String) -> Result<Value, ApiFail> {
        let url = self.url.clone();
        tokio::task::spawn_blocking(move || engram_cli::http::call_with(&url, "GET", &path, None, TIMEOUT, bearer))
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
        Caller::Owner => owner_token(),
        Caller::Device { .. } => None,
        Caller::Bot { token } => Some(token.clone()),
    }
}
