//! 토큰 범위 remote(마이그레이션 101). 바깥 읽기 문의 토큰은 GET /find·/item·/health 만 되고, `민감` 태그가 붙은 글은 안 보인다.
//! 같은 글이 read 토큰으로는 그대로 보이는지도 본다(다른 봇의 읽기는 바뀌지 않는다).

mod common;

use std::time::Duration;

use common::{ids, q, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 원문 토큰을 만들어 DB 에 넣고 `Authorization` 값을 돌려준다.
fn make(db: &TestDb, n: u8, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('mybot', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

fn found(rows: &Value) -> Vec<i64> {
    let mut got: Vec<i64> = rows["rows"].as_array().unwrap().iter().map(|r| r["item_id"].as_i64().unwrap()).collect();
    got.sort_unstable();
    got
}

#[test]
fn remote_scope_reads_only_what_is_not_hidden() {
    let db = TestDb::migrated("remote_api");
    let tmp = Tmp::new("remote_api");
    let actors = ("engram_actors", strs(&["mybot", "user"]));
    let conf = common::conf(&tmp, "engram.toml", &[actors.clone(), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let remote = make(&db, 1, &["remote"]);
    let read = make(&db, 2, &["read"]);
    // engram-token 은 섞어 주지 않지만, DB 에 그렇게 들어가 있어도 remote 로만 다룬다
    let mixed = make(&db, 3, &["read", "remote", "write"]);
    let get = |auth: &str, path: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let leave = |key: &str, text: &str, items: Value| {
        let (st, out) =
            api.post("/capture", &json!({"actor": "mybot", "source_key": key, "said_by": "user", "text": text, "items": items}));
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])
    };

    let open = leave("r1", "qxopen 열린 말", json!([{"kind": "task", "title": "열린 할 일"}]))[0];
    let hidden = leave("r2", "숨길 말", json!([{"kind": "note", "title": "숨긴 노트", "body": "qxhide 비밀 본문", "tags": ["민감"]}]))[0];
    // 한 원문에서 민감 노트와 할 일이 같이 태어났다. 할 일의 발췌는 원문에서 나오므로 할 일 줄도 가린다
    let pair = leave(
        "r3",
        "qxsib 계정 비밀을 적은 원문",
        json!([{"kind": "note", "title": "형제 노트", "body": "qxsib 비밀", "tags": ["민감"]}, {"kind": "task", "title": "형제 할 일"}]),
    );
    let binned = leave("r4", "qxbin 버릴 말", json!([{"kind": "note", "title": "버린 노트", "body": "qxbin"}]))[0];
    let (st, _) = api.put("/item", &json!({"actor": "mybot", "id": binned, "expected_version": 1, "changes": {"status": "cancelled"}}));
    assert_eq!(st, 200);
    let gone = leave("r5", "qxgone 지울 말", json!([{"kind": "note", "title": "지운 노트"}]))[0];
    let doc = db.scalar(&format!("select document_id from core.items where id = {gone}")).unwrap();
    let (st, out) =
        api.post("/purge", &json!({"actor": "user", "document_id": doc.parse::<i64>().unwrap(), "reason": "시험 삭제", "apply": true}));
    assert_eq!(st, 200, "{out}");
    let log = leave("r6", "qxlog 일한 기록", json!([{"kind": "note", "title": "작업 기록", "tags": ["작업일지"]}]))[0];
    let hidden_log = leave("r7", "qxlog 숨길 기록", json!([{"kind": "note", "title": "숨긴 기록", "tags": ["작업일지", "민감"]}]))[0];

    // 열리는 것은 GET 세 경로뿐이다
    let scope = (403, json!({"error": "token_scope"}));
    for who in [&remote, &mixed] {
        for path in [
            "/journal?id=1".to_owned(),
            "/links?id=1".to_owned(),
            format!("/item/versions?id={open}"),
            format!("/item/version?id={open}&v=1"),
            "/items?kind=note".to_owned(),
            "/today".to_owned(),
            "/day?date=2026-12-15".to_owned(),
            "/work/overview".to_owned(),
            "/ms/context?id=1".to_owned(),
            "/ledger/txns".to_owned(),
            "/file?id=1".to_owned(),
            "/nope".to_owned(),
        ] {
            assert_eq!(get(who, &path), scope, "{path}");
        }
        for (method, path) in [("POST", "/capture"), ("POST", "/work/post"), ("PUT", "/item"), ("POST", "/find"), ("PUT", "/health")] {
            let body = json!({"source_key": "x", "said_by": "user", "text": "x", "items": [{"kind": "task", "title": "x"}]});
            assert_eq!(api.call(method, path, Some(&body), &[("Authorization", who)]), scope, "{method} {path}");
        }
    }
    assert_eq!(db.scalar("select count(*) from core.documents where source_key = 'x'").unwrap(), "0");

    // /health: 켜짐·꺼짐만. 호스트 이름과 epoch 는 없다
    let (st, health) = get(&remote, "/health");
    let keys: Vec<&str> = health.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!((st, keys), (200, vec!["ok", "db", "functions", "writable", "write_block_reason", "embed", "rerank"]));
    assert!(get(&read, "/health").1.get("self_host").is_some());

    // /find: 글자 찾기. 민감 노트도, 민감 노트와 원문이 같은 할 일도 없다. read 토큰에는 그대로 보인다
    let find = |auth: &str, word: &str| {
        let (st, out) = get(auth, &format!("/find?q={}", q(word)));
        assert_eq!(st, 200, "{out}");
        found(&out)
    };
    for who in [&remote, &mixed] {
        assert_eq!(find(who, "qxopen"), [open]);
        assert_eq!(find(who, "qxhide"), [0i64; 0]);
        assert_eq!(find(who, "qxsib"), [0i64; 0]);
        assert_eq!(find(who, "qxlog"), [0i64; 0]);
    }
    assert_eq!(find(&read, "qxhide"), [hidden]);
    assert_eq!(find(&read, "qxsib"), pair);
    // 함수의 셋째 인자(가릴 태그)만으로도 민감 노트가 빠진다. 두 인자로 부르던 모양은 그대로다
    let n = |args: &str| db.scalar(&format!("select count(*) from search.find_items({args})")).unwrap();
    assert_eq!(
        (n("'qxhide', 20"), n("'qxhide', 20, array['민감']"), n("'qxsib', 20"), n("'qxsib', 20, array['민감']")),
        ("1".into(), "0".into(), "2".into(), "1".into())
    );

    // /item: 민감, 휴지통 노트, 지운 번호, 없는 번호는 글자까지 같은 not_found 다. 지운 기록도 안 붙는다
    let missing = (404, json!({"error": "not_found"}));
    for who in [&remote, &mixed] {
        for id in [hidden, pair[0], binned, gone, hidden_log, 999_999] {
            assert_eq!(get(who, &format!("/item?id={id}")), missing, "{id}");
        }
        for id in [open, pair[1], log] {
            let (st, item) = get(who, &format!("/item?id={id}"));
            assert_eq!((st, item["id"].as_i64()), (200, Some(id)));
        }
    }
    for id in [hidden, binned, hidden_log] {
        assert_eq!(get(&read, &format!("/item?id={id}")).0, 200, "{id}");
    }
    assert!(get(&read, &format!("/item?id={gone}")).1.get("purged").is_some());
    drop(api);

    // 벡터 찾기. 가짜 모델은 모든 글에 같은 벡터를 준다. 글자로는 아무것도 안 걸리는 말로 찾으면 가까운 글이 다 나온다
    let models = Fake::start(|r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &json!({"ok": true, "embed": true, "rerank": true})));
        }
        let texts = r.json()["texts"].as_array().unwrap().len();
        Some(if r.path == "/embed" {
            let unit = Value::Array((0..1024).map(|i| json!(if i == 0 { 1.0 } else { 0.0 })).collect());
            Reply::json(200, &json!({"vectors": vec![unit; texts]}))
        } else {
            Reply::json(200, &json!({"scores": vec![1.0; texts]}))
        })
    });
    let mconf = common::conf(
        &tmp,
        "models.toml",
        &[actors, ("owner_actor", s("user")), ("models", toml::Value::Boolean(true)), ("models_url", s(&models.url()))],
    );
    let api = start_api(&mconf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")], None);
    let near = |auth: &str| {
        let (st, out) = api.call("GET", "/find?q=qxnothing&limit=50", None, &[("Authorization", auth)]);
        assert_eq!(st, 200, "{out}");
        found(&out)
    };
    // 벡터가 채워질 때까지 기다린다. read 토큰에는 민감 노트와 형제 할 일이 벡터로 나온다
    let seen = common::poll(
        100,
        Duration::from_millis(200),
        || near(&read),
        |got| [hidden, pair[0], pair[1], open].iter().all(|id| got.contains(id)),
    );
    assert!([hidden, pair[0], pair[1], open].iter().all(|id| seen.contains(id)), "{seen:?}");
    for who in [&remote, &mixed] {
        let got = near(who);
        assert!(got.contains(&open), "{got:?}");
        assert!(![hidden, pair[0], pair[1], binned, log, hidden_log].iter().any(|id| got.contains(id)), "{got:?}");
    }
}
