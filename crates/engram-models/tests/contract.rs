//! 모델 서버의 HTTP 계약. 대역 엔진으로 모델 없이 돈다.
use anyhow::{Result, bail};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use engram_models::{
    http,
    worker::{Engine, Worker},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

struct Fake;
impl Engine for Fake {
    fn document(&mut self, text: &str) -> Result<Vec<f32>> {
        match text {
            "깨짐" => bail!("계산 실패"),
            "무한" => Ok(vec![f32::INFINITY]),
            _ => Ok(vec![1.0, 2.0]),
        }
    }
    fn query(&mut self, _text: &str) -> Result<Vec<f32>> {
        Ok(vec![3.0, 4.0])
    }
    fn rerank(&mut self, _query: &str, texts: &[String]) -> Result<Vec<f32>> {
        Ok(texts.iter().map(|t| if t == "무한" { f32::NAN } else { 0.5 }).collect())
    }
}

fn app() -> Router {
    http::router(Worker::spawn(|| Ok(Fake)).unwrap())
}

async fn send(method: &str, path: &str, body: &str) -> (StatusCode, Value, String) {
    let req = Request::builder().method(method).uri(path).body(Body::from(body.to_string())).unwrap();
    let res = app().oneshot(req).await.unwrap();
    let status = res.status();
    let kind = res.headers().get("content-type").map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
    let raw = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&raw).unwrap_or(Value::Null), kind)
}

async fn check(method: &str, path: &str, body: &str, status: u16, want: Value) {
    let (s, v, kind) = send(method, path, body).await;
    assert_eq!((s.as_u16(), v), (status, want), "{method} {path} {body}");
    assert_eq!(kind, "application/json");
}

#[tokio::test]
async fn health_and_unknown_paths() {
    let empty = json!({"n": 0, "p50_ms": null, "p95_ms": null});
    check("GET", "/health", "", 200, json!({"ok": true, "embed": true, "rerank": true, "times": {"embed": empty, "rerank": empty}})).await;
    check("GET", "/nope", "", 404, json!({"ok": false})).await;
    check("GET", "/health?x=1", "", 404, json!({"ok": false})).await;
    check("POST", "/nope", "{}", 404, json!({"error": "no_route"})).await;
}

#[tokio::test]
async fn bad_requests() {
    check("POST", "/embed", "{", 400, json!({"error": "bad_request"})).await;
    check("POST", "/nope", "{", 400, json!({"error": "bad_request"})).await;
    check("POST", "/embed", "[]", 400, json!({"error": "bad_request"})).await;
    check("POST", "/embed", r#"{"texts": "글"}"#, 400, json!({"error": "bad_request"})).await;
    check("POST", "/embed", r#"{"texts": [1]}"#, 400, json!({"error": "bad_request"})).await;
    check("POST", "/embed", "", 400, json!({"error": "bad_request"})).await;
    check("POST", "/rerank", r#"{"texts": []}"#, 400, json!({"error": "bad_request"})).await;
    check("POST", "/rerank", r#"{"query": 1, "texts": []}"#, 400, json!({"error": "bad_request"})).await;
}

#[tokio::test]
async fn embed_and_rerank() {
    check("POST", "/embed", r#"{"texts": []}"#, 200, json!({"vectors": []})).await;
    check("POST", "/rerank", r#"{"query": "q", "texts": []}"#, 200, json!({"scores": []})).await;
    check("POST", "/embed", r#"{"kind": "query", "texts": ["q"]}"#, 200, json!({"vectors": [[3.0, 4.0]]})).await;
    check("POST", "/embed", r#"{"kind": "document", "texts": ["d"]}"#, 200, json!({"vectors": [[1.0, 2.0]]})).await;
    check("POST", "/embed", r#"{"kind": "other", "texts": ["d", "e"]}"#, 200, json!({"vectors": [[1.0, 2.0], [1.0, 2.0]]})).await;
    check("POST", "/rerank", r#"{"query": "q", "texts": ["a", "b"]}"#, 200, json!({"scores": [0.5, 0.5]})).await;
}

#[tokio::test]
async fn model_failure_is_500() {
    check("POST", "/embed", r#"{"texts": ["깨짐"]}"#, 500, json!({"error": "model_failed"})).await;
    check("POST", "/embed", r#"{"texts": ["무한"]}"#, 500, json!({"error": "model_failed"})).await;
    check("POST", "/rerank", r#"{"query": "q", "texts": ["무한"]}"#, 500, json!({"error": "model_failed"})).await;
}

#[tokio::test]
async fn health_keys_keep_python_order() {
    let req = Request::builder().uri("/health").body(Body::empty()).unwrap();
    let raw = app().oneshot(req).await.unwrap().into_body().collect().await.unwrap().to_bytes();
    let empty = r#"{"n":0,"p50_ms":null,"p95_ms":null}"#;
    assert_eq!(
        std::str::from_utf8(&raw).unwrap(),
        format!(r#"{{"ok":true,"embed":true,"rerank":true,"times":{{"embed":{empty},"rerank":{empty}}}}}"#)
    );
}

/// /health 의 times 는 임베드(문서·질의)와 리랭크 요청을 따로 센다. 실패한 요청도 센다.
#[tokio::test]
async fn health_counts_embed_and_rerank() {
    let app = app();
    let call = |method: &str, path: &str, body: &str| {
        let req = Request::builder().method(method).uri(path).body(Body::from(body.to_string())).unwrap();
        let app = app.clone();
        async move { serde_json::from_slice::<Value>(&app.oneshot(req).await.unwrap().into_body().collect().await.unwrap().to_bytes()).unwrap() }
    };
    call("POST", "/embed", r#"{"texts": ["a"]}"#).await;
    call("POST", "/embed", r#"{"kind": "query", "texts": ["a"]}"#).await;
    call("POST", "/embed", r#"{"texts": ["깨짐"]}"#).await;
    call("POST", "/rerank", r#"{"query": "q", "texts": ["a"]}"#).await;
    call("POST", "/rerank", r#"{"texts": []}"#).await;
    let times = call("GET", "/health", "").await["times"].clone();
    assert_eq!((times["embed"]["n"].clone(), times["rerank"]["n"].clone()), (json!(3), json!(1)), "{times}");
    assert!(times["embed"]["p50_ms"].is_u64() && times["rerank"]["p95_ms"].is_u64(), "{times}");
}

async fn send_with(headers: &[(&str, &str)], method: &str, path: &str, body: Vec<u8>) -> (u16, Value) {
    let mut req = Request::builder().method(method).uri(path);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = app().oneshot(req.body(Body::from(body)).unwrap()).await.unwrap();
    let status = res.status().as_u16();
    let raw = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&raw).unwrap_or(Value::Null))
}

/// 본 API 의 `guard::refuse` 와 같은 규칙. 다른 사이트의 브라우저 요청과 DNS 리바인딩(낯선 Host)을 막는다.
#[tokio::test]
async fn browsers_and_foreign_hosts_are_refused() {
    let embed = br#"{"texts": ["d"]}"#.to_vec();
    let refused = |reason: &str| (403, json!({ "error": reason }));
    for (headers, want) in [
        (vec![("origin", "http://127.0.0.1:8768")], refused("bad_origin")),
        (vec![("origin", "null")], refused("bad_origin")),
        (vec![("sec-fetch-site", "cross-site")], refused("bad_origin")),
        (vec![("sec-fetch-site", "same-site")], refused("bad_origin")),
        (vec![("host", "evil.example:8768")], refused("bad_host")),
        (vec![("host", "127.0.0.1.nip.io")], refused("bad_host")),
        (vec![("host", "127.0.0.1:8768")], (200, json!({"vectors": [[1.0, 2.0]]}))),
        (vec![("host", "localhost:8768")], (200, json!({"vectors": [[1.0, 2.0]]}))),
        (vec![("host", "127.0.0.1:8768"), ("sec-fetch-site", "none")], (200, json!({"vectors": [[1.0, 2.0]]}))),
    ] {
        assert_eq!(send_with(&headers, "POST", "/embed", embed.clone()).await, want, "{headers:?}");
    }
    // 배포 확인 curl 처럼 Host 만 있는 GET 은 그대로, Origin 이 붙으면 health 도 막는다
    assert_eq!(send_with(&[("host", "127.0.0.1:8768")], "GET", "/health", vec![]).await.0, 200);
    assert_eq!(send_with(&[("origin", "http://evil.example")], "GET", "/health", vec![]).await, refused("bad_origin"));
}

/// 상한 바로 아래는 받고, 넘으면 Content-Length 가 있든 없든 413 이다.
#[tokio::test]
async fn body_over_limit_is_413() {
    let wrap = |n: usize| format!(r#"{{"texts": ["{}"]}}"#, "a".repeat(n)).into_bytes();
    let overhead = wrap(0).len();
    let fits = wrap(http::BODY_TOP - overhead);
    assert_eq!(fits.len(), http::BODY_TOP);
    assert_eq!(send_with(&[], "POST", "/embed", fits).await, (200, json!({"vectors": [[1.0, 2.0]]})));
    let over = wrap(http::BODY_TOP - overhead + 1);
    let n = over.len().to_string();
    assert_eq!(send_with(&[("content-length", &n)], "POST", "/embed", over.clone()).await, (413, json!({"error": "too_large"})));
    assert_eq!(send_with(&[], "POST", "/embed", over.clone()).await, (413, json!({"error": "too_large"})));
    // 머리에는 작다고 적고 실제로는 큰 본문
    assert_eq!(send_with(&[("content-length", "10")], "POST", "/rerank", over).await, (413, json!({"error": "too_large"})));
}

#[derive(Clone, Default)]
struct Slow(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl Slow {
    fn done(&self) -> usize {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}
impl Engine for Slow {
    fn document(&mut self, _text: &str) -> Result<Vec<f32>> {
        Ok(vec![1.0])
    }
    fn query(&mut self, _text: &str) -> Result<Vec<f32>> {
        Ok(vec![1.0])
    }
    /// 묶음 한 번에 30ms, 센 값은 끝낸 글 수다.
    fn rerank(&mut self, _query: &str, texts: &[String]) -> Result<Vec<f32>> {
        std::thread::sleep(std::time::Duration::from_millis(30));
        self.0.fetch_add(texts.len(), std::sync::atomic::Ordering::SeqCst);
        Ok(vec![0.5; texts.len()])
    }
}

fn raw_request(path: &str, body: &str) -> Vec<u8> {
    format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len())
        .into_bytes()
}

/// 실제 TCP 로 띄운다(빈 포트, 운영 포트 아님). 검색 쪽이 시간이 다 돼 끊으면 hyper 가 처리기를 버리고,
/// 작업 스레드는 남은 리랭크를 하지 않는다. 다음 요청은 그대로 받는다.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn client_disconnect_stops_the_job() {
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let slow = Slow::default();
    let engine = slow.clone();
    let router = http::router(Worker::spawn(move || Ok(engine)).unwrap());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let texts = serde_json::to_string(&vec!["글"; 480]).unwrap();
    let mut client = tokio::net::TcpStream::connect(addr).await.unwrap();
    client.write_all(&raw_request("/rerank", &format!(r#"{{"query": "q", "texts": {texts}}}"#))).await.unwrap();
    let start = std::time::Instant::now();
    while slow.done() < 16 {
        assert!(start.elapsed() < Duration::from_secs(5), "리랭크가 시작하지 않았다");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    drop(client);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let stopped = slow.done();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(slow.done(), stopped, "끊긴 뒤에도 리랭크가 이어졌다");
    assert!(stopped < 480, "{stopped}");

    let mut next = tokio::net::TcpStream::connect(addr).await.unwrap();
    next.write_all(&raw_request("/rerank", r#"{"query": "q", "texts": ["글"]}"#)).await.unwrap();
    let mut buf = vec![0; 256];
    let n = next.read(&mut buf).await.unwrap();
    assert!(buf[..n].starts_with(b"HTTP/1.1 200"), "{}", String::from_utf8_lossy(&buf[..n]));
}
