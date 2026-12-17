//! 모델 서버의 HTTP 계약. 127.0.0.1 에서만 듣는다.
//!
//! Host·Origin → 크기 → JSON → 처리 순서다. 같은 기기의 브라우저가 연 다른 사이트는 127.0.0.1 에 닿으므로
//! 본 API(`engram-api` 의 `guard::refuse`)와 같은 규칙으로 막는다. 받는 쪽은 API, `engram-embed`, 배포 확인 curl 뿐이고
//! 셋 다 Origin 을 보내지 않는다.
use crate::worker::Worker;
use anyhow::Result;
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    future::Future,
    sync::{Arc, LazyLock, Mutex},
    time::Instant,
};

/// 본문 상한. 정상 요청 중 가장 큰 것은 리랭크다. 글 60건(키워드 40 + 벡터 20)이 낱말을 못 찾으면 조각을 통째로
/// 넘겨 최대 12만 자이고, `ensure_ascii` 라 한글은 6바이트, 이모지는 12바이트다(한글 약 0.7MB, 전부 이모지면 약 1.4MB).
/// 문서 묶음은 2만 자라 0.3MB 아래다. 넘으면 413 인데, API 채우기는 그것을 "모델이 답했다"로 보고 그 원문을 건너뛰므로
/// 여유 있게 둔다.
pub const BODY_TOP: usize = 4 << 20;

/// `models_url` 은 `http://127.0.0.1:포트` 만 허용된다(API·`engram-embed`). 손으로 치는 curl 을 위해 localhost 도 둔다.
static ALLOWED: LazyLock<HashSet<String>> = LazyLock::new(|| ["127.0.0.1", "localhost"].map(str::to_owned).into());

/// p50·p95 를 낼 때 보는 최근 요청 수. 넘으면 오래된 것부터 버린다.
pub const RECENT: usize = 500;

#[derive(Default)]
struct Lane {
    n: u64,
    recent: VecDeque<u64>,
}

impl Lane {
    fn add(&mut self, ms: u64) {
        self.n += 1;
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(ms);
    }

    fn view(&self) -> Value {
        let mut v: Vec<u64> = self.recent.iter().copied().collect();
        v.sort_unstable();
        // 가장 가까운 순위(nearest rank)
        let at = |p: usize| v.get((v.len() * p).div_ceil(100).saturating_sub(1)).copied();
        json!({"n": self.n, "p50_ms": at(50), "p95_ms": at(95)})
    }
}

/// 서버가 뜬 뒤의 요청 수와 최근 RECENT 건의 걸린 시간. 실패한 요청도 센다(기다린 시간은 같다).
#[derive(Clone, Default)]
struct Times(Arc<Mutex<[Lane; 2]>>);

impl Times {
    async fn time<F: Future>(&self, lane: usize, f: F) -> F::Output {
        let t0 = Instant::now();
        let out = f.await;
        self.0.lock().unwrap_or_else(|e| e.into_inner())[lane].add(t0.elapsed().as_millis() as u64);
        out
    }

    fn view(&self) -> Value {
        let l = self.0.lock().unwrap_or_else(|e| e.into_inner());
        json!({"embed": l[EMBED].view(), "rerank": l[RERANK].view()})
    }
}

const EMBED: usize = 0;
const RERANK: usize = 1;

fn reply(status: StatusCode, body: impl Serialize) -> Response {
    let raw = serde_json::to_vec(&body).expect("숫자와 문자열만 보낸다");
    (status, [(header::CONTENT_TYPE, "application/json")], raw).into_response()
}

fn bad_request() -> Response {
    reply(StatusCode::BAD_REQUEST, json!({"error": "bad_request"}))
}

fn too_large() -> Response {
    reply(StatusCode::PAYLOAD_TOO_LARGE, json!({"error": "too_large"}))
}

/// 머리글은 latin-1 로 읽는다.
fn latin1(raw: &[u8]) -> String {
    raw.iter().map(|&b| b as char).collect()
}

/// 본 API 의 `guard::refuse` 와 같은 규칙이다. Origin 이 있으면 이름과 상관없이 거부하고, 다른 사이트가 보낸
/// 요청(Sec-Fetch-Site)도 거부한다. Host 는 `engram_core::url::refuse_reason` 으로 본다. DNS 리바인딩은 Host 에 걸린다.
pub fn refuse(headers: &HeaderMap) -> Option<&'static str> {
    if headers.contains_key(header::ORIGIN) {
        return Some("bad_origin");
    }
    if headers.get("sec-fetch-site").is_some_and(|v| !matches!(v.as_bytes(), b"none" | b"same-origin")) {
        return Some("bad_origin");
    }
    engram_core::url::refuse_reason(headers.get(header::HOST).map(|h| latin1(h.as_bytes())).as_deref(), None, &ALLOWED)
}

fn strings(v: Option<&Value>) -> Option<Vec<String>> {
    v?.as_array()?.iter().map(|x| x.as_str().map(str::to_owned)).collect()
}

/// 클라이언트가 끊으면 axum 이 이 future 를 버리고, 그러면 작업 스레드가 남은 글을 건너뛴다(`worker`).
async fn answer<T: Serialize>(key: &str, job: impl Future<Output = Result<T>>, finite: impl FnOnce(&T) -> bool) -> Response {
    match job.await {
        Ok(v) if finite(&v) => reply(StatusCode::OK, json!({ key: serde_json::to_value(v).expect("유한한 값만 온다") })),
        Err(e) => {
            eprintln!("모델 실패: {e:#}");
            reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error": "model_failed"}))
        }
        _ => reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error": "model_failed"})),
    }
}

/// Content-Length 를 먼저 보고, 없거나 거짓이어도 `BODY_TOP` 을 넘게는 읽지 않는다. 넘으면 `None` 이다.
async fn read(headers: &HeaderMap, body: Body) -> Option<Vec<u8>> {
    let declared = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    if declared.is_some_and(|n| n > BODY_TOP as u64) {
        return None;
    }
    to_bytes(body, BODY_TOP).await.ok().map(|b| b.to_vec())
}

async fn post(worker: Worker, times: &Times, path: &str, raw: &[u8]) -> Response {
    let body: Value = if raw.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(raw) {
            Ok(v) => v,
            Err(_) => return bad_request(),
        }
    };
    if path != "/embed" && path != "/rerank" {
        return if body.is_object() { reply(StatusCode::NOT_FOUND, json!({"error": "no_route"})) } else { bad_request() };
    }
    let Some(texts) = strings(body.get("texts")) else { return bad_request() };
    if path == "/rerank" {
        let Some(query) = body.get("query").and_then(Value::as_str).map(str::to_owned) else { return bad_request() };
        return times.time(RERANK, answer("scores", worker.rerank(query, texts), |v: &Vec<f32>| v.iter().all(|x| x.is_finite()))).await;
    }
    let vectors = |v: &Vec<Vec<f32>>| v.iter().flatten().all(|x| x.is_finite());
    if body.get("kind").and_then(Value::as_str) == Some("query") {
        times.time(EMBED, answer("vectors", worker.query(texts), vectors)).await
    } else {
        times.time(EMBED, answer("vectors", worker.documents(texts), vectors)).await
    }
}

async fn handle(State((worker, times)): State<(Worker, Times)>, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    if let Some(reason) = refuse(&parts.headers) {
        return reply(StatusCode::FORBIDDEN, json!({"error": reason}));
    }
    let path = parts.uri.path_and_query().map_or("/", |p| p.as_str());
    match parts.method {
        Method::GET if path == "/health" => {
            reply(StatusCode::OK, json!({"ok": true, "embed": true, "rerank": true, "times": times.view()}))
        }
        Method::GET => reply(StatusCode::NOT_FOUND, json!({"ok": false})),
        Method::POST => match read(&parts.headers, body).await {
            Some(raw) => post(worker, &times, path, &raw).await,
            None => too_large(),
        },
        _ => StatusCode::NOT_IMPLEMENTED.into_response(),
    }
}

/// 크기는 `read` 가 `BODY_TOP` 으로 직접 본다. axum 기본 상한(2MB)과 겹치지 않게 끈다.
pub fn router(worker: Worker) -> Router {
    Router::new().fallback(handle).layer(DefaultBodyLimit::disable()).with_state((worker, Times::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lane_keeps_recent_and_counts_all() {
        let mut l = Lane::default();
        assert_eq!(l.view(), json!({"n": 0, "p50_ms": null, "p95_ms": null}));
        for ms in 1..=100 {
            l.add(ms);
        }
        assert_eq!(l.view(), json!({"n": 100, "p50_ms": 50, "p95_ms": 95}));
        for _ in 0..RECENT {
            l.add(7);
        }
        assert_eq!(l.view(), json!({"n": 100 + RECENT as u64, "p50_ms": 7, "p95_ms": 7}), "옛 값은 밀려난다");
    }
}
