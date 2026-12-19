//! 비슷한 기억(core.memory_like)의 뜻 찾기. 새 기억의 노트 벡터가 있으면 글자 조각이 하나도 안 겹쳐도 가까운 기억이 나온다.
//! 모델 서버가 늦으면 기다리지 않고 글자로만 찾는다. 모델 없이 도는 예전 순서는 `remember_api` 가 본다.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn token(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

#[test]
fn similar_memories_come_by_meaning_and_never_wait_for_a_slow_model() {
    let db = TestDb::migrated("memory_like_api");
    let tmp = Tmp::new("memory_like_api");
    let slow = Arc::new(AtomicBool::new(false));
    let wait = slow.clone();
    // 가짜 모델: 어두운 화면 이야기는 한 축, 나머지는 다른 축(서로 거리 1)
    let models = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &json!({"ok": true, "embed": true, "rerank": true})));
        }
        if wait.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(8));
        }
        let vectors: Vec<Value> = r.json()["texts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                let dark = ["어두운", "검은"].iter().any(|w| t.as_str().unwrap().contains(w));
                Value::Array((0..1024).map(|i| json!(if i == usize::from(!dark) { 1.0 } else { 0.0 })).collect())
            })
            .collect();
        Some(Reply::json(200, &json!({"vectors": vectors})))
    });
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[
            ("engram_actors", strs(&["mybot", "otherbot", "user"])),
            ("owner_actor", s("user")),
            ("models", toml::Value::Boolean(true)),
            ("models_url", s(&models.url())),
        ],
    );
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let other = token(&db, 2, "otherbot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remember = |auth: &str, key: &str, title: &str| {
        let body = json!({"source_key": key, "kind": "선호", "title": title});
        let (st, out) = api.call("POST", "/remember", Some(&body), &[("Authorization", auth)]);
        assert_eq!(st, 201, "{out}");
        out
    };
    let id = |out: &Value| out["items"][0]["id"].as_i64().unwrap();
    let similar = |out: &Value| out["similar"].as_array().unwrap().iter().map(|m| m["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let vectors = |ids: &[i64]| {
        let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        db.scalar(&format!("select count(distinct item_id) from search.note_embeddings where item_id in ({list})")).unwrap()
    };

    let dark = id(&remember(&owner, "m1", "화면은 어두운 색으로"));
    let coffee = id(&remember(&owner, "m2", "커피는 라떼"));
    let binned = id(&remember(&owner, "m3", "어두운 글꼴은 싫다"));
    let gone = json!({"id": binned, "expected_version": 1, "changes": {"status": "cancelled"}});
    assert_eq!(api.call("PUT", "/item", Some(&gone), &[("Authorization", &owner)]).0, 200);
    // 모델이 붙은 뒤에 남긴 것은 그 요청 안에서, 붙기 전에 남긴 것은 붙을 때 채워진다
    let filled = common::poll(100, Duration::from_millis(200), || vectors(&[dark, coffee, binned]), |n| n == "3");
    assert_eq!(filled, "3");

    // 남의 제안은 뜻으로 가까워도 안 나온다. 남긴 봇 자신에게는 나온다
    let theirs = remember(&other, "o1", "밤에는 검은 테마");
    assert_eq!(similar(&theirs), [dark], "{theirs}");
    // 글자 조각이 하나도 안 겹치는 말: 뜻으로 가까운 확인된 기억만. 먼 기억, 휴지통, 남의 제안, 자기 자신은 없다
    let mine = remember(&bot, "b1", "눈이 편한 검은 배경");
    assert_eq!(similar(&mine), [dark], "{mine}");
    assert_eq!(vectors(&[id(&mine)]), "1", "새 기억의 벡터는 답하기 전에 만든다");
    let again = remember(&other, "o2", "검은 배경이 좋다");
    assert_eq!(similar(&again), [id(&theirs), dark], "자기 제안은 나온다: {again}");
    // 글자와 뜻 둘 다 맞은 기억(같은 점수면 새것 먼저)이 글자만 맞은 기억보다 위다
    let both = remember(&bot, "b2", "커피 마실 때도 검은 화면은");
    assert_eq!(similar(&both), [id(&mine), dark, coffee], "{both}");

    // 모델이 늦으면 상한(3초)에서 놓고 글자로 찾아 답한다
    slow.store(true, Ordering::SeqCst);
    let t0 = Instant::now();
    let late = remember(&bot, "b3", "어두운 색 화면");
    assert!(t0.elapsed() < Duration::from_secs(6), "{:?}", t0.elapsed());
    assert!(similar(&late).contains(&dark), "{late}");
    assert_eq!(vectors(&[id(&late)]), "0");
}
