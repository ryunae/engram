//! 숨긴 기억은 글자 찾기와 같이, 모델이 붙은 `/find` 와 화면 찾기 `GET /items?kind=all&q=` 에도 나오지 않는다.

mod common;

use std::time::Duration;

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

fn ids_of(rows: &Value) -> Vec<i64> {
    rows.as_array().unwrap().iter().map(|r| r["item_id"].as_i64().or_else(|| r["id"].as_i64()).unwrap()).collect()
}

#[test]
fn hidden_memories_stay_out_of_vector_find_and_item_search() {
    let db = TestDb::migrated("hidden_find");
    let tmp = Tmp::new("hidden_find");
    let models = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &json!({"ok": true, "embed": true, "rerank": true})));
        }
        let texts = r.json()["texts"].as_array().unwrap().clone();
        let mut one = vec![0.0; 1024];
        one[0] = 1.0;
        Some(if r.path == "/embed" {
            Reply::json(200, &json!({"vectors": vec![one; texts.len()]}))
        } else {
            Reply::json(200, &json!({"scores": vec![1.0; texts.len()]}))
        })
    });
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[
            ("engram_actors", strs(&["mybot", "user"])),
            ("owner_actor", s("user")),
            ("models", toml::Value::Boolean(true)),
            ("models_url", s(&models.url())),
        ],
    );
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 2, "user", &["read", "owner"]);
    let remember = |auth: &str, key: &str, title: &str| {
        let body = json!({"source_key": key, "kind": "선호", "title": title, "body": format!("{title} 본문")});
        let (st, out) = api.call("POST", "/remember", Some(&body), &[("Authorization", auth)]);
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let plain = remember(&owner, "h1", "확인된 기억 qxhid");
    let proposal = remember(&bot, "h2", "확인 안 된 제안 qxhid");
    let filled = || db.scalar("select count(distinct item_id) from search.note_embeddings").unwrap();
    assert_eq!(common::poll(150, Duration::from_millis(200), filled, |n| n == "2"), "2");

    let find = |q: &str| {
        let (st, out) = api.call("GET", &format!("/find?q={q}&limit=50"), None, &[("Authorization", &bot)]);
        assert_eq!(st, 200, "{out}");
        ids_of(&out["rows"])
    };
    let items = |q: &str| {
        let (st, out) = api.call("GET", &format!("/items?kind=all&q={q}&limit=50"), None, &[("Authorization", &bot)]);
        assert_eq!(st, 200, "{out}");
        ids_of(&out)
    };

    let keyed = find("qxhid");
    assert!(keyed.contains(&plain), "{keyed:?}");
    assert!(!keyed.contains(&proposal), "{keyed:?}");

    // 글자가 안 맞아도 벡터가 같으면 숨기지 않은 기억은 나온다
    let near = find("qxnothing");
    assert!(near.contains(&plain), "{near:?}");
    assert!(!near.contains(&proposal), "{near:?}");

    let screen = items("qxhid");
    assert!(screen.contains(&plain), "{screen:?}");
    assert!(!screen.contains(&proposal), "{screen:?}");
}
