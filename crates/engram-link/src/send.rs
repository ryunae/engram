//! 보내는 쪽: 봉투 짓기와, 답을 보고 다음에 할 일.

use std::time::Duration;

use serde_json::{Value, json};

use crate::kinds::is_https;
use crate::{Body, Refusal, receive};

pub struct Message {
    /// 내 연결의 이름(`/engram`)
    pub source: String,
    /// 다시 보낼 때도 그대로 쓰는 번호. 내용이 바뀌면 새 번호다.
    pub id: String,
    /// 일이 일어난 때(보낸 때가 아니다)
    pub time: String,
    pub body: Body,
}

impl Message {
    /// 보낼 글. 받는 쪽과 같은 검사를 지나므로 거절될 것은 보내기 전에 안다.
    pub fn write(&self) -> Result<String, Refusal> {
        let kind = self.body.kind();
        let out = json!({
            "specversion": "1.0",
            "source": self.source,
            "id": self.id,
            "type": kind.name(),
            "time": self.time,
            "data": self.body.data(),
        })
        .to_string();
        receive(out.as_bytes(), &self.source, &[kind]).map(|_| out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// 받았다(보관, 되풀이, 곁에 둔 것도). 목록에서 뺀다.
    Done,
    /// [`WAITS`] 만큼 기다렸다가 같은 `id` 로 다시 보낸다.
    Retry,
    /// 연결이 꺼졌다. 실패로 세지 않고, 켜질 때까지 보내지 않는다.
    Off,
    /// 다시 보내도 같은 답이다. 멈추고 까닭을 화면에 남긴다.
    Stop,
}

/// 답의 상태와 `error` 칸으로 정한다. 답이 없으면(연결 실패, 시간 넘김) `status` 는 0 이다.
/// 401 과 403 은 멈춘다. 토큰이나 허락을 사람이 고쳐야 한다. 423 은 엔그램이 정비로 잠깐 읽기 전용인 때다.
pub fn next(status: u16, error: &str) -> Next {
    match (status, error) {
        (200..=299, _) => Next::Done,
        (404, "connection_off") => Next::Off,
        (0 | 408 | 423 | 425 | 429 | 500..=599, _) => Next::Retry,
        _ => Next::Stop,
    }
}

/// 2xx 답의 `state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Accepted,
    Same,
    Old,
    Held,
    Parked,
}

impl State {
    pub const ALL: [State; 5] = [State::Accepted, State::Same, State::Old, State::Held, State::Parked];

    pub fn name(self) -> &'static str {
        match self {
            State::Accepted => "accepted",
            State::Same => "same",
            State::Old => "old",
            State::Held => "held",
            State::Parked => "parked",
        }
    }
}

/// 2xx 답에서 화면에 쓸 것. 다시 보낼지는 [`next`] 가 상태 숫자로 정하니, 읽지 못한 칸은 실패가 아니라 비운 칸이다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// 모르는 값이면 비었다. 받는 쪽이 먼저 새 판이 된 것이다.
    pub state: Option<State>,
    /// 사람이 이어서 할 화면의 주소
    pub url: Option<String>,
}

impl Answer {
    /// `site` 는 등록해 둔 그 연결의 주소(`https://example.com`, 끝에 `/` 없이)다. 바깥에서 온 주소를 링크로 그리므로
    /// `site` 안의 것만 남긴다([`inside`]).
    pub fn read(body: &[u8], site: &str) -> Answer {
        let body: Value = serde_json::from_slice(body).unwrap_or_default();
        let state = body["state"].as_str().and_then(|name| State::ALL.into_iter().find(|s| s.name() == name));
        Answer { state, url: body["url"].as_str().filter(|u| inside(site, u)).map(str::to_owned) }
    }
}

/// 바깥에서 온 주소가 등록해 둔 연결의 주소(`site`, 끝에 `/` 없이) 안의 https 주소인가. 링크로 그려도 되는 것만 참이다.
/// `/` 까지 견주어 `https://example.com@evil` 이나 `https://example.com.evil` 이 지나지 못한다.
pub(crate) fn inside(site: &str, url: &str) -> bool {
    is_https(site)
        && url.strip_prefix(site).is_some_and(|rest| rest.starts_with('/'))
        && url.len() <= 500
        && url.bytes().all(|b| b.is_ascii_graphic())
}

/// 실패한 뒤 다음 보내기까지. 모두 열 번, 75시간 남짓이고 그래도 안 되면 멈춘다.
/// [Standard Webhooks](https://github.com/standard-webhooks/standard-webhooks/blob/main/spec/standard-webhooks.md) 의 예와 같다.
pub const WAITS: [Duration; 9] = {
    const HOUR: u64 = 3600;
    [
        Duration::from_secs(5),
        Duration::from_secs(300),
        Duration::from_secs(1800),
        Duration::from_secs(2 * HOUR),
        Duration::from_secs(5 * HOUR),
        Duration::from_secs(10 * HOUR),
        Duration::from_secs(14 * HOUR),
        Duration::from_secs(20 * HOUR),
        Duration::from_secs(24 * HOUR),
    ]
};
