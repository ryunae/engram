//! 보내는 쪽: 봉투 짓기와, 답을 보고 다음에 할 일.

use std::time::Duration;

use serde_json::json;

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
    /// 받았다(보관과 되풀이도). 목록에서 뺀다.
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
