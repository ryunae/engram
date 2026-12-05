//! D-250. 원문 호출자. 시험 DB `rt_via_*` 만 쓴다.
//!
//! 쓰기 본문의 via 가 칸을 채우고, 틀린 값은 400 으로 거절 장부에 남는다.
//! 051 전 행은 null 이고, 원문은 여전히 고치거나 지울 수 없다.

mod common;

use std::fs::File;
use std::time::{Duration, Instant};

use common::{s, start_api, strs, version};
use engram_core::pg::PgFail;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Tmp, Value, json};

const ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
const ACTORS: &[&str] = &["mybot", "user", "grokbot", "grokbot(개발봇)"];

fn note(key: &str, actor: &str) -> Value {
    json!({"actor": actor, "source_key": key, "said_by": "user", "text": key, "items": [{"kind": "note", "title": key}]})
}

fn with_via(body: Value, via: Value) -> Value {
    common::with(&body, json!({"via": via}))
}

fn gw(source: &str, behalf: Option<&str>) -> Value {
    let mut via = json!({"gateway": "engram-gw", "agent_id": ID, "id_source": source});
    if let Some(who) = behalf {
        via["on_behalf_of"] = json!(who);
    }
    via
}

fn doc(db: &TestDb, id: i64) -> Value {
    db.rows(&format!("select via, via_agent_id, via_id_source, on_behalf_of from core.documents where id = {id}"))
        .as_array()
        .and_then(|a| a.first())
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn documents_via() {
    let mut c = Checks::new("documents_via");
    let db = TestDb::migrated("via");
    let tmp = Tmp::new("via");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(ACTORS)), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = engram_testkit::db::base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));

    let (st, made) = api.post("/capture", &note("direct-1", "mybot"));
    let id = made["items"][0]["id"].as_i64().unwrap_or(0);
    let doc_id = made["document_id"].as_i64().unwrap_or(0);
    let (got_st, got) = api.get(&format!("/item?id={id}"));
    let row = doc(&db, doc_id);
    c.check_d(
        "V1 via 없는 쓰기는 direct 이고 나머지 칸은 비며, 항목 읽기에 그대로 나온다",
        st == 201
            && got_st == 200
            && row["via"] == "direct"
            && row["via_agent_id"].is_null()
            && row["via_id_source"].is_null()
            && row["on_behalf_of"].is_null()
            && got["via"] == "direct"
            && got["via_agent_id"].is_null()
            && got["via_id_source"].is_null()
            && got["on_behalf_of"].is_null(),
        format!("{st} {got_st} {row} {}", got["via"]),
    );

    let (st, made) = api.post("/capture", &with_via(note("gw-1", "mybot"), gw("env", Some("user"))));
    let gid = made["items"][0]["id"].as_i64().unwrap_or(0);
    let grow = doc(&db, made["document_id"].as_i64().unwrap_or(0));
    let (gst, gitem) = api.get(&format!("/item?id={gid}"));
    c.check_d(
        "V2 올바른 via 는 gateway 칸을 채우고 항목 읽기에 나온다",
        st == 201
            && gst == 200
            && grow["via"] == "gateway"
            && grow["via_agent_id"] == ID
            && grow["via_id_source"] == "env"
            && grow["on_behalf_of"] == "user"
            && gitem["via"] == "gateway"
            && gitem["via_agent_id"] == ID
            && gitem["via_id_source"] == "env"
            && gitem["on_behalf_of"] == "user",
        format!("{st} {grow} {}", gitem["via"]),
    );

    let ver = gitem["version"].as_i64().unwrap_or(0);
    let (st, _) = api.put(
        "/item",
        &with_via(
            json!({"actor": "mybot", "id": gid, "expected_version": ver, "changes": {"title": "고침"}, "source_key": "gw-up", "text": "고친 말"}),
            gw("declared", None),
        ),
    );
    let updated = db.rows("select via, via_agent_id, via_id_source from core.documents where source_key = 'gw-up'");
    let (still_st, still) = api.get(&format!("/item?id={gid}"));
    c.check_d(
        "V3 고치기 원문에는 그 호출자가 남고, 항목 읽기는 처음 원문을 보여 준다",
        st == 200
            && updated[0]["via"] == "gateway"
            && updated[0]["via_id_source"] == "declared"
            && still_st == 200
            && still["via"] == "gateway"
            && still["via_id_source"] == "env",
        format!("{st} {updated} {}", still["via_id_source"]),
    );

    let before = db.scalar("select count(*) from core.documents").unwrap_or_default();
    let cases = [
        ("미등록", with_via(note("bad-who", "mybot"), gw("env", Some("stranger"))), "bad_via"),
        ("자기 자신", with_via(note("bad-self", "mybot"), gw("env", Some("mybot"))), "bad_via"),
        (
            "대문자 uuid",
            with_via(note("bad-uuid", "mybot"), json!({"agent_id": "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE", "id_source": "env"})),
            "bad_via",
        ),
        ("via null", with_via(note("bad-null", "mybot"), Value::Null), "bad_via"),
        ("없는 이름표", note("nope", "mallory"), "unknown_actor"),
        ("via 가 있어도 없는 이름표", with_via(note("nope-via", "mallory"), gw("env", Some("user"))), "unknown_actor"),
    ];
    let got: Vec<_> = cases
        .iter()
        .map(|(name, body, code)| {
            let (st, resp) = api.post("/capture", body);
            (name, st, resp["error"].as_str().unwrap_or("").to_owned(), *code)
        })
        .collect();
    let after = db.scalar("select count(*) from core.documents").unwrap_or_default();
    c.check_d(
        "V4 미등록·자기 자신·틀린 uuid·null 은 bad_via, 없는 이름표는 via 보다 먼저 unknown_actor, 원문은 안 늘어난다",
        got.iter().all(|(_, st, err, code)| *st == 400 && err == *code) && before == after,
        format!("{got:?} {before}->{after}"),
    );

    let req = common::conf(
        &tmp,
        "require.toml",
        &[("engram_actors", strs(ACTORS)), ("owner_actor", s("user")), ("engram_require_via", toml::Value::Boolean(true))],
    );
    let strict = start_api(&req, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let (need_st, need) = strict.post("/capture", &note("need-1", "grokbot(개발봇)"));
    let (null_st, null_body) = strict.post("/capture", &with_via(note("null-req", "grokbot(개발봇)"), Value::Null));
    let (alien_st, alien) = strict.post("/capture", &note("alien", "grokbot(없는봇)"));
    let (plain_st, plain) = strict.post("/capture", &note("plain-1", "grokbot"));
    let (ok_st, _) = strict.post("/capture", &with_via(note("need-ok", "grokbot(개발봇)"), gw("declared", Some("user"))));
    c.check_d(
        "V5 require_via 가 켜지면 grokbot(이름) 만 via 가 필요하고, null 은 bad_via, 없는 별칭은 unknown_actor, 보통 이름표는 direct 다",
        need_st == 400
            && need["error"] == "via_required"
            && null_st == 400
            && null_body["error"] == "bad_via"
            && alien_st == 400
            && alien["error"] == "unknown_actor"
            && plain_st == 201
            && doc(&db, plain["document_id"].as_i64().unwrap_or(0))["via"] == "direct"
            && ok_st == 201,
        format!("{need_st} {need} {null_st} {alien_st} {plain_st} {ok_st}"),
    );

    let t0 = Instant::now();
    let mut view = Value::Null;
    while t0.elapsed() < Duration::from_secs(10) {
        view = api.get("/rejects").1;
        let n = view["total"].as_i64().unwrap_or(0);
        if n >= 5 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let recent = view["recent"].as_array().cloned().unwrap_or_default();
    let has = |reason: &str| recent.iter().any(|r| r["reason"] == reason && r["status"] == 400);
    c.check_d("V6 bad_via 와 unknown_actor 가 거절 장부에 400 으로 남는다", has("bad_via") && has("unknown_actor"), &view["recent"]);
    let t1 = Instant::now();
    let mut strict_view = Value::Null;
    while t1.elapsed() < Duration::from_secs(10) {
        strict_view = strict.get("/rejects").1;
        let recent = strict_view["recent"].as_array().cloned().unwrap_or_default();
        if recent.iter().any(|r| r["reason"] == "via_required") {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let strict_recent = strict_view["recent"].as_array().cloned().unwrap_or_default();
    c.check_d(
        "V7 via_required 도 거절 장부에 400 으로 남는다",
        strict_recent.iter().any(|r| r["reason"] == "via_required" && r["status"] == 400 && r["actor"] == "grokbot(개발봇)"),
        &strict_view["recent"],
    );

    c.check(
        "V8 원문은 여전히 고치거나 지울 수 없다",
        db.run("update core.documents set via = 'direct'") == Err(PgFail::Reject("history_append_only".into()))
            && db.run("delete from core.documents") == Err(PgFail::Reject("history_append_only".into())),
    );
}

#[test]
fn old_documents_stay_null() {
    let mut c = Checks::new("documents_via old");
    let db = TestDb::empty("via_old");
    let up50 = common::migrate_upto(&db, 50);
    c.check_d("O1 050 까지 올린다", up50.status.success() && version(&db) == "50", String::from_utf8_lossy(&up50.stderr).to_string());
    let core = common::Core::new(&db);
    let made = core.capture(&json!([{"kind": "note", "title": "옛 글"}]), "old-via");
    let doc_id = made["document_id"].as_i64().unwrap_or(0);
    let up51 = common::migrate_upto(&db, 51);
    let row = doc(&db, doc_id);
    c.check_d(
        "O2 051 은 옛 행을 채우지 않는다",
        up51.status.success()
            && version(&db) == "51"
            && doc_id > 0
            && row["via"].is_null()
            && row["via_agent_id"].is_null()
            && row["via_id_source"].is_null()
            && row["on_behalf_of"].is_null(),
        format!("{} {row}", version(&db)),
    );
    let again = core.capture(&json!([{"kind": "note", "title": "새 글"}]), "new-direct");
    let fresh = doc(&db, again["document_id"].as_i64().unwrap_or(0));
    c.check_d(
        "O3 051 뒤 세션 값 없는 쓰기는 direct 다",
        fresh["via"] == "direct" && fresh["via_agent_id"].is_null() && doc(&db, doc_id)["via"].is_null(),
        format!("{fresh}"),
    );
}
