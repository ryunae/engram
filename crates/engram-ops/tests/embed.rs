//! 시험 DB `rt_embed_*` 와 가짜 모델 서버(`Fake`)만 쓴다. 모델 포트 8768 은 쓰지 않는다.
//!
//! 조각 나누기(`chunks`)와 빈 벡터 채우기(`fill`)를 실행 파일로 본다.
//! - `chunks` 는 `engram-embed` 실행 파일로 원문을 넣고 모델 서버가 받은 조각과 넣은 행을 본다.
//! - `fill` 은 Rust 에서 API(`engram`)가 부팅 때 빈 벡터를 채우는 코드다. API 를 시험 DB 와 가짜 모델 서버로 띄워 본다.
//! - `Rerank` 세 시험(`engram.rerank`)은 옮기지 않았다. 까닭은 PR 본문에 적었다.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::proc::{Proc, cargo_bin, free_port};
use engram_testkit::{Tmp, json};

type Calls = Arc<Mutex<Vec<Vec<String>>>>;

/// 가짜 모델 서버. `fail` 이 맞는 글이 하나라도 있으면 500(모델이 못 읽는 글), `bad` 이면 2차원 벡터.
fn models(fail: fn(&str) -> bool, bad: fn(&str) -> bool) -> (Fake, Calls) {
    let calls: Calls = Arc::default();
    let seen = calls.clone();
    let fake = Fake::start(move |r| {
        if r.path == "/health" {
            return Some(Reply::json(200, &json!({"ok": true})));
        }
        let texts: Vec<String> = r.json()["texts"].as_array().unwrap().iter().map(|t| t.as_str().unwrap().to_owned()).collect();
        seen.lock().unwrap().push(texts.clone());
        if texts.iter().any(|t| fail(t)) {
            return Some(Reply::json(500, &json!({"error": "모델이 못 읽는 글"})));
        }
        let vectors: Vec<_> = texts.iter().map(|t| if bad(t) { json!([0.0, 0.0]) } else { json!(vec![0.1; 1024]) }).collect();
        Some(Reply::json(200, &json!({"vectors": vectors})))
    });
    (fake, calls)
}

fn never(_: &str) -> bool {
    false
}

/// 원문을 차례로 넣고 id 를 돌려준다(관리자로 바로 넣는다).
fn add_docs(db: &TestDb, texts: &[String]) -> Vec<i64> {
    texts
        .iter()
        .enumerate()
        .map(|(i, t)| {
            db.admin(&format!(
                "with d as (insert into core.documents (actor, source_key, payload_sha256, said_by, text, occurred_at) \
                 values ('mybot', 'embed-{i}', 'x', 'user', {}, now()) returning id) select id from d",
                lit_str(t)
            ))
            .parse()
            .unwrap()
        })
        .collect()
}

fn n_chunks(text: &str) -> i64 {
    (text.chars().count() as i64 + 1999).div_euclid(2000).max(1)
}

fn rows(db: &TestDb) -> Vec<(i64, i64)> {
    db.rows("select document_id, chunk_no from search.embeddings order by 1, 2")
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["document_id"].as_i64().unwrap(), r["chunk_no"].as_i64().unwrap()))
        .collect()
}

fn every_chunk(ids: &[i64], texts: &[String], pick: &[usize]) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = pick.iter().flat_map(|&i| (0..n_chunks(&texts[i])).map(move |n| (ids[i], n))).collect();
    v.sort();
    v
}

/// 시험 설정. HOME 을 임시 폴더로 바꿔 돌리므로 ~ 로 적힌 암호 파일 자리만 풀어 둔다(파일은 읽지 않는다).
fn cfg(work: &Tmp, models_url: &str, api_port: u16) -> PathBuf {
    let pw = engram_core::expand(base().db()["password_file"].as_str().unwrap());
    std::fs::create_dir_all(work.join("home")).unwrap();
    base().write(
        &work.join("engram.toml"),
        &[
            ("models_url", toml::Value::String(models_url.into())),
            ("engram_url", toml::Value::String(format!("http://127.0.0.1:{api_port}"))),
            ("db.password_file", toml::Value::String(pw.to_string_lossy().into_owned())),
        ],
    )
}

/// API 를 띄워 부팅 때 빈 벡터 채우기가 끝날 때까지 기다린다. 표준 오류 글을 돌려준다.
fn fill_by_api(db: &TestDb, models_url: &str) -> String {
    let work = Tmp::new("embed-api");
    let port = free_port();
    let cfg = cfg(&work, models_url, port);
    let log = work.join("api.err");
    let mut api = Proc::spawn(
        Command::new(cargo_bin("engram-api", "engram"))
            .args(["--config", &cfg.to_string_lossy(), "--db", &db.name, "--port", &port.to_string()])
            .env("HOME", work.join("home"))
            .env("ENGRAM_MODELS", "1") // --db 로 띄운 API 는 이 값이 있어야 모델 서버를 붙인다
            .env("ENGRAM_SELF_HOST", base().primary_host())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap()),
    );
    let end = Instant::now() + Duration::from_secs(120);
    loop {
        let err = std::fs::read_to_string(&log).unwrap_or_default();
        if err.contains("빈 벡터 채움") || err.contains("빈 벡터 채우기 멈춤") {
            drop(api);
            return err;
        }
        assert!(api.exited().is_none(), "API 가 먼저 끝남: {err}");
        assert!(Instant::now() < end, "빈 벡터 채우기가 끝나지 않음: {err}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn held_back(err: &str) -> Vec<i64> {
    err.lines().filter_map(|l| l.strip_prefix("임베딩 보류 document=")).map(|n| n.parse().unwrap()).collect()
}

#[test]
fn test_chunks_count() {
    let cases: [(String, i64); 7] = [
        (String::new(), 1),
        ("가".into(), 1),
        ("가".repeat(2000), 1),
        ("가".repeat(2001), 2),
        ("😀".repeat(2001), 2),
        ("a😀".repeat(3000), 3),
        ("가".repeat(10000), 5),
    ];
    let texts: Vec<String> = cases.iter().map(|c| c.0.clone()).collect();
    let db = TestDb::migrated("embed_chunks");
    let ids = add_docs(&db, &texts);
    let (fake, calls) = models(never, never);
    let work = Tmp::new("embed-cli");
    let cfg = cfg(&work, &fake.url(), free_port());
    let o = Command::new(env!("CARGO_BIN_EXE_engram-embed"))
        .args(["--config", &cfg.to_string_lossy(), "--db", &db.name])
        .env("HOME", work.join("home"))
        .output()
        .unwrap();
    assert!(o.status.success(), "engram-embed 실패: {}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "임베딩 7개\n");
    let sent: Vec<String> = calls.lock().unwrap().concat();
    let need: BTreeMap<i64, i64> = db
        .rows("select id, greatest(1, ceil(length(text) / 2000.0))::int as need from core.documents")
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["id"].as_i64().unwrap(), r["need"].as_i64().unwrap()))
        .collect();
    let stored = rows(&db);
    let mut at = 0;
    for (i, (text, want)) in cases.iter().enumerate() {
        let parts = &sent[at..at + *want as usize];
        at += *want as usize;
        let made = stored.iter().filter(|r| r.0 == ids[i]).count() as i64;
        assert_eq!((made, need[&ids[i]]), (*want, *want), "{}", text.chars().count());
        assert_eq!(parts.concat(), *text);
        assert!(parts.iter().all(|p| p.chars().count() <= 2000));
    }
    assert_eq!(at, sent.len(), "보낸 조각 수");
    assert_eq!(sent[0], "", "빈 글도 조각 하나");
}

#[test]
fn test_fill_batches_by_chars() {
    let texts = ["가".repeat(5000), "나".repeat(9000), "다".repeat(25000), "라".repeat(7000), "마".repeat(6000), "바".repeat(100)];
    let db = TestDb::migrated("embed_batch");
    let ids = add_docs(&db, &texts);
    let (fake, calls) = models(never, never);
    let err = fill_by_api(&db, &fake.url());
    let calls = calls.lock().unwrap().clone();
    let owner = |t: &String| texts.iter().position(|d| d.chars().next() == t.chars().next()).unwrap() + 1;
    let groups: Vec<Vec<usize>> = calls
        .iter()
        .map(|call| {
            let mut g: Vec<usize> = call.iter().map(owner).collect();
            g.sort();
            g.dedup();
            g
        })
        .collect();
    assert!(err.contains("빈 벡터 채움 6 건너뜀 0") && held_back(&err).is_empty(), "{err}");
    assert_eq!(groups, [vec![1, 2], vec![3], vec![3], vec![4, 5, 6]]);
    let sizes: Vec<usize> = calls.iter().map(|c| c.iter().map(|t| t.chars().count()).sum()).collect();
    assert!(sizes.iter().all(|n| *n <= 20000), "{sizes:?}");
    assert_eq!(rows(&db), every_chunk(&ids, &texts, &[0, 1, 2, 3, 4, 5]));
}

#[test]
fn test_fill_retries_one_by_one() {
    let texts = ["가".repeat(100), "독".repeat(100), "다".repeat(100), "벡".repeat(100), "라".repeat(30000)];
    let db = TestDb::migrated("embed_retry");
    let ids = add_docs(&db, &texts);
    let (fake, calls) = models(|t| t.contains('독'), |t| t.contains('벡'));
    let err = fill_by_api(&db, &fake.url());
    assert!(err.contains("빈 벡터 채움 3 건너뜀 2"), "{err}");
    assert_eq!(held_back(&err), [ids[1], ids[3]]);
    let lens: Vec<usize> = calls.lock().unwrap().iter().take(5).map(Vec::len).collect();
    assert_eq!(lens, [4, 1, 1, 1, 1]);
    assert_eq!(rows(&db), every_chunk(&ids, &texts, &[0, 2, 4]));
}

/// `/health` 에 한 번 답하고 듣기를 닫는다. 그 뒤 연결은 거절된다.
fn health_once() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        drop(l);
        let mut buf = [0u8; 4096];
        let _ = s.read(&mut buf);
        let body = br#"{"ok": true}"#;
        let _ = write!(s, "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len());
        let _ = s.write_all(body);
    });
    port
}

#[test]
fn test_fill_stops_when_model_server_is_gone() {
    let texts = ["가".repeat(100), "나".repeat(100), "다".repeat(30000)];
    // 거절: 부팅 때 /health 만 답하고 사라진 모델 서버
    let db = TestDb::migrated("embed_gone");
    add_docs(&db, &texts);
    let refused = health_once();
    let err = fill_by_api(&db, &format!("http://127.0.0.1:{refused}"));
    assert!(err.contains("임베딩 보류 빈 벡터 채우기 멈춤") && held_back(&err).is_empty(), "{err}");
    assert!(rows(&db).is_empty(), "{refused}");
    // 답 없음: 연결을 받고 답 없이 끊는 모델 서버. 시간 초과 대신이다(문서 임베딩 시간 한도는 120초)
    let db = TestDb::migrated("embed_silent");
    add_docs(&db, &texts);
    let calls = Arc::new(Mutex::new(0));
    let n = calls.clone();
    let silent = Fake::start(move |r| {
        if r.path == "/health" {
            return Some(Reply::json(200, &json!({"ok": true})));
        }
        *n.lock().unwrap() += 1;
        None
    });
    let err = fill_by_api(&db, &silent.url());
    assert!(err.contains("임베딩 보류 빈 벡터 채우기 멈춤") && held_back(&err).is_empty(), "{err}");
    assert_eq!((*calls.lock().unwrap(), rows(&db)), (1, vec![]), "{}", silent.port);
}

#[test]
fn test_fill_stops_when_db_refuses() {
    let db = TestDb::migrated("embed_refuse");
    add_docs(&db, &["가".into(), "나".into()]);
    db.admin("update kb.meta set read_only = true");
    let (fake, calls) = models(never, never);
    let err = fill_by_api(&db, &fake.url());
    assert!(err.contains("임베딩 보류 빈 벡터 채우기 멈춤"), "{err}");
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert!(rows(&db).is_empty());
}
