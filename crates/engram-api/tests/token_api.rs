//! 봇 토큰(마이그레이션 077). 토큰이 오면 actor 와 범위를 토큰으로 정하고, 없으면 지금처럼 받는다.

mod common;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 원문 토큰을 만들어 DB 에 넣는다. `(원문, id)`.
fn make(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> (String, String) {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    let id = db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    (raw, id)
}

fn cap(key: &str, actor: Option<&str>) -> Value {
    let mut v = json!({"source_key": key, "said_by": "user", "text": "토큰 시험", "items": [{"kind": "task", "title": "토큰 시험"}]});
    if let Some(a) = actor {
        v["actor"] = json!(a);
    }
    v
}

#[test]
fn tokens_decide_the_actor() {
    let db = TestDb::migrated("token_api");
    let tmp = Tmp::new("token_api");
    let actors = strs(&["mybot", "claude-code", "user"]);
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", actors.clone()), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (work, _) = make(&db, 1, "claude-code", &["read", "work"]);
    let (write, write_id) = make(&db, 2, "claude-code", &["read", "write"]);
    let auth = |t: &str| format!("Bearer {t}");

    // 토큰 없이는 지금과 같다
    assert_eq!(api.post("/capture", &cap("t0", Some("mybot"))).0, 201);
    // 토큰이 있으면 본문 actor 가 없어도 토큰의 actor 로 쓴다
    let (st, _) = api.call("POST", "/capture", Some(&cap("t1", None)), &[("Authorization", &auth(&write))]);
    assert_eq!(st, 201);
    assert_eq!(db.scalar("select actor from core.documents where source_key = 't1'").unwrap(), "claude-code");
    // 다른 이름표를 적으면 거절
    let (st, body) = api.call("POST", "/capture", Some(&cap("t2", Some("user"))), &[("Authorization", &auth(&write))]);
    assert_eq!((st, body["error"].as_str()), (403, Some("actor_mismatch")));
    // 범위 밖
    let (st, body) = api.call("POST", "/capture", Some(&cap("t3", None)), &[("Authorization", &auth(&work))]);
    assert_eq!((st, body["error"].as_str()), (403, Some("token_scope")));
    assert_eq!(api.call("GET", "/work/overview", None, &[("Authorization", &auth(&work))]).0, 200);
    // 모양이 틀리거나 모르는 토큰
    let unknown = format!("egt_{}", hex(&[9; 32]));
    for bad in ["Bearer nope", "Basic eA==", &auth(&unknown)] {
        let (st, body) = api.call("GET", "/work/overview", None, &[("Authorization", bad)]);
        assert_eq!((st, body["error"].as_str()), (401, Some("bad_token")), "{bad}");
    }
    // 끊으면 다음 요청부터 거절
    assert_eq!(db.scalar(&format!("select auth.token_revoke({write_id})")).unwrap(), "t");
    let (st, _) = api.call("POST", "/capture", Some(&cap("t4", None)), &[("Authorization", &auth(&write))]);
    assert_eq!(st, 401);
    // 쓴 때가 남는다
    assert_eq!(db.scalar("select count(*) from auth.tokens where last_used_at is not null").unwrap(), "2");
    drop(api);

    // 강제를 켜면 토큰 없는 쓰기만 막는다
    let strict = common::conf(
        &tmp,
        "strict.toml",
        &[("engram_actors", actors), ("owner_actor", s("user")), ("engram_require_token", toml::Value::Boolean(true))],
    );
    let api = start_api(&strict, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (st, body) = api.post("/capture", &cap("t5", Some("mybot")));
    assert_eq!((st, body["error"].as_str()), (401, Some("token_required")));
    assert_eq!(api.get("/work/overview").0, 200);
    // 토큰은 지나가고 본문 검사에서 걸린다(items 없음 400). 토큰 거절(401·403)이 아니다
    let (st, body) = api.call("POST", "/work/add", Some(&json!({"session": "s1"})), &[("Authorization", &auth(&work))]);
    assert_eq!(st, 400, "{body}");
    // 원고 제안·지적은 work 로 지나간다(본문이 없어 400). 수락·지적 표시·새 글은 write 라 403
    for path in ["/ms/proposal", "/ms/findings"] {
        let (st, body) = api.call("POST", path, Some(&json!({})), &[("Authorization", &auth(&work))]);
        assert_eq!(st, 400, "{path} {body}");
    }
    for path in ["/ms/proposal/accept", "/ms/finding/set", "/ms/add"] {
        let (st, body) = api.call("POST", path, Some(&json!({})), &[("Authorization", &auth(&work))]);
        assert_eq!((st, body["error"].as_str()), (403, Some("token_scope")), "{path}");
    }
}

#[test]
fn owner_scope_only_for_the_owner() {
    let db = TestDb::migrated("token_owner");
    let sha = hex(&Sha256::digest(b"x"));
    let new = |actor: &str, scopes: &str| {
        db.scalar(&format!("select auth.token_new('{actor}', array[{scopes}]::text[], 30, '', '{sha}', 'user')"))
    };
    assert!(new("claude-code", "'read','owner'").is_err());
    assert!(new("user", "'read'").is_err());
    assert!(new("user", "'read','owner'").is_ok());
    // 081: ledger 범위는 봇에게도 줄 수 있다(장부 초안·가져오기). 모르는 범위는 표가 거절한다
    let sha2 = hex(&Sha256::digest(b"z"));
    assert!(db.scalar(&format!("select auth.token_new('mybot', array['ledger']::text[], 30, '', '{sha2}', 'user')")).is_ok());
    let sha3 = hex(&Sha256::digest(b"w"));
    assert!(db.scalar(&format!("select auth.token_new('mybot', array['books']::text[], 30, '', '{sha3}', 'user')")).is_err());
    assert!(
        db.scalar(&format!("select auth.token_new('mybot', array['read']::text[], 0, '', '{}', 'user')", hex(&Sha256::digest(b"y"))))
            .is_err()
    );
}

/// read·work 토큰 봇은 지금 있는 GET 경로를 모두 지나간다(토큰 거절 401·403 이 없다).
/// 장부 범위(ledger)만 가진 토큰은 코어 읽기를 못 한다.
#[test]
fn bot_read_work_reads_everything_it_did() {
    let db = TestDb::migrated("token_reads");
    let tmp = Tmp::new("token_reads");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["grokbot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (bot, _) = make(&db, 3, "grokbot", &["read", "work"]);
    let (books, _) = make(&db, 4, "grokbot", &["ledger"]);
    let auth = |t: &str| format!("Bearer {t}");
    for path in GET_PATHS {
        let (st, body) = api.call("GET", path, None, &[("Authorization", &auth(&bot))]);
        assert!(st != 401 && st != 403, "{path} {st} {body}");
    }
    let (st, body) = api.call("GET", "/items", None, &[("Authorization", &auth(&books))]);
    assert_eq!((st, body["error"].as_str()), (403, Some("token_scope")));
}

/// `engram-api` 의 `token::GET_PATHS` 와 같은 목록(경로표의 GET 경로와 /health·/find·/brief).
const GET_PATHS: &[&str] = &[
    "/health",
    "/find",
    "/brief",
    "/item",
    "/item/versions",
    "/item/version",
    "/item/version/compare",
    "/items",
    "/today",
    "/day",
    "/period",
    "/agenda",
    "/todos",
    "/projects",
    "/project",
    "/days",
    "/triage",
    "/stars",
    "/star",
    "/memories",
    "/brief/reads",
    "/resolve",
    "/links",
    "/names",
    "/unlinked",
    "/dangling",
    "/section_refs",
    "/highlights",
    "/journal",
    "/changes",
    "/activity",
    "/trend",
    "/progress",
    "/types",
    "/daily",
    "/routines",
    "/board",
    "/tags",
    "/note_tree",
    "/prefs",
    "/recent",
    "/image",
    "/file",
    "/rejects",
    "/work",
    "/work/start",
    "/work/now",
    "/work/overview",
    "/work/board",
    "/work/unsaid",
    "/ms/children",
    "/ms/scene",
    "/ms/words",
    "/ms/tree",
    "/ms/books",
    "/ms/daily",
    "/ms/library",
    "/ms/find",
    "/ms/find-exact",
    "/ms/context",
    "/ms/snapshots",
    "/ms/snapshot",
    "/ms/snapshot/compare",
    "/ms/proposals",
    "/ms/proposal",
    "/ms/findings",
    "/ms/spots",
    "/agent/assign",
    "/agent/models",
    "/agent/runs",
    "/agent/spend",
    "/agent/reports",
    "/agent/jobs",
];
