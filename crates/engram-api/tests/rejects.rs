//! 거절 장부(마이그레이션 042). 경로표에 있는 쓰기가 4xx 로 거절될 때만 남고, 본문 값은 남지 않는다.

mod common;

use std::fs::File;
use std::time::{Duration, Instant};

use common::{s, start_api, strs};
use engram_core::pg::PgFail;
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

#[test]
fn rejects() {
    let mut c = Checks::new("rejects");
    let db = TestDb::migrated("rejects");
    let tmp = Tmp::new("rejects");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let run = |sql: &str| db.run(sql).unwrap_or_else(|e| panic!("{e:?}: {sql}"));
    run("insert into ops.rejections (at, actor, method, path, status, reason) \
         values (now() - interval '91 days', 'user', 'PUT', '/item', 409, 'old')");

    let cap = |key: &str, actor: &str, text: &str| json!({"actor": actor, "source_key": key, "said_by": "user", "text": text, "items": [{"kind": "task", "title": "장부 시험"}]});
    let (st, made) = api.post("/capture", &cap("r1", "mybot", "장부 시험"));
    let id = made["items"][0]["id"].as_i64().unwrap_or(0);
    let refused = [
        api.put("/item", &json!({"actor": "mybot", "id": id, "expected_version": 99, "changes": {"status": "done"}})).0,
        api.post("/capture", &cap("r2", "mybot", "password=x1")).0,
        api.post("/capture", &cap("r3", "mallory-the-stranger", "장부 시험")).0,
        api.bytes("POST", "/capture", Some(b"not json"), &[]).0,
    ];
    let quiet = [api.get("/item?id=999999").0, api.post("/no-such-write", &json!({"actor": "mybot"})).0];
    c.check_d(
        "R0 남길 거절 넷(409·422·400·400)과 남기지 않을 것(성공 201, 읽기 404, 없는 경로 404)",
        st == 201 && refused == [409, 422, 400, 400] && quiet == [404, 404],
        format!("{st} {refused:?} {quiet:?}"),
    );

    // 장부는 응답 뒤에 따로 쓴다. 다 찰 때까지 잠깐 기다린다
    let t0 = Instant::now();
    let mut view = Value::Null;
    while t0.elapsed() < Duration::from_secs(10) {
        view = api.get("/rejects").1;
        if view["total"] == 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let recent = view["recent"].as_array().cloned().unwrap_or_default();
    let row = |reason: &str| recent.iter().find(|r| r["reason"] == reason).cloned().unwrap_or(Value::Null);
    c.check_d(
        "R1 쓰기 거절 넷만 남는다. 성공한 쓰기, 읽기 404, 경로표에 없는 경로는 남지 않는다",
        view["total"] == 4 && view["days"] == 7 && recent.len() == 4,
        &view,
    );
    c.check_d(
        "R2 이유·상태·경로가 맞고, 이름표는 설정에 있는 것만 남는다",
        row("version_conflict")["status"] == 409
            && row("version_conflict")["actor"] == "mybot"
            && row("version_conflict")["path"] == "/item"
            && row("version_conflict")["method"] == "PUT"
            && row("secret")["status"] == 422
            && row("secret")["rule"] == "password"
            && row("unknown_actor")["actor"].is_null()
            && row("bad_request")["actor"].is_null()
            && row("bad_request")["path"] == "/capture",
        &view["recent"],
    );
    let stored = db.scalar("select coalesce(string_agg(r::text, ' '), '') from ops.rejections r").unwrap_or_default();
    c.check_d(
        "R3 본문 값(비밀값, 모르는 이름표, 원문 글)은 장부에 없다",
        !stored.contains("password=") && !stored.contains("mallory") && !stored.contains("장부 시험"),
        &stored,
    );
    c.check_d(
        "R4 90일이 지난 줄은 다음 거절을 남길 때 지워진다",
        db.scalar("select count(*) from ops.rejections where reason = 'old'").ok().as_deref() == Some("0"),
        "",
    );
    c.check(
        "R5 장부 줄은 고칠 수 없다(덧붙이기만)",
        db.run("update ops.rejections set reason = 'x'") == Err(PgFail::Reject("history_append_only".into())),
    );
    let by = view["by"].as_array().cloned().unwrap_or_default();
    c.check_d("R6 이유·이름표별 수", by.len() == 4 && by.iter().all(|b| b["n"] == 1), &view["by"]);

    let away = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", "MacBook-Test")], Some(&log));
    let (st, _) = away.put("/item", &json!({"actor": "mybot", "id": id, "expected_version": 99, "changes": {"status": "done"}}));
    std::thread::sleep(Duration::from_secs(1));
    let total = db.scalar("select count(*) from ops.rejections").unwrap_or_default();
    c.check_d("R7 정본이 아닌 기기의 API 는 거절을 DB 에 쓰지 않는다", st == 403 && total == "4", format!("{st} {total}"));

    let (st, b) = api.get("/rejects?days=abc");
    let (st90, b90) = api.get("/rejects?days=1000");
    c.check_d(
        "R8 days 는 숫자만, 1~90 으로 맞춘다",
        st == 400 && b["error"] == "bad_request" && st90 == 200 && b90["days"] == 90,
        format!("{st} {b} {st90}"),
    );
}

/// 8000자(한 쪽)를 넘는 본문을 더 짧은 본문으로 덮는 저장은 whole_body 가 있어야 받는다. 거절은 장부에 남는다.
#[test]
fn long_body_cut() {
    let mut c = Checks::new("long_body_cut");
    let db = TestDb::migrated("long_body_cut");
    let tmp = Tmp::new("long_body_cut");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let note = |key: &str, body: String| {
        let (_, made) = api.post(
            "/capture",
            &json!({"actor": "mybot", "source_key": key, "said_by": "user", "text": "긴 노트", "items": [{"kind": "note", "title": key, "body": body}]}),
        );
        (made["items"][0]["id"].as_i64().unwrap_or(0), made["items"][0]["version"].as_i64().unwrap_or(0))
    };
    let put = |id: i64, v: i64, body: String, whole: Option<bool>| {
        let mut b = json!({"actor": "mybot", "id": id, "expected_version": v, "changes": {"body": body}});
        if let Some(w) = whole {
            b["whole_body"] = json!(w);
        }
        api.put("/item", &b)
    };
    let long = "가".repeat(9000);
    let (id, v) = note("long", long.clone());
    let (st, b) = put(id, v, "가".repeat(8000), None);
    let (st_false, _) = put(id, v, "첫 쪽만".to_owned(), Some(false));
    c.check_d("L1 첫 쪽만 읽고 덮으면 거절", st == 409 && b["error"] == "long_body_cut" && st_false == 409, format!("{st} {b}"));
    let (st, b) = put(id, v, format!("{long} 덧붙임"), None);
    let v2 = b["item"]["version"].as_i64().unwrap_or(0);
    c.check_d("L2 더 길게 고치는 저장은 그대로", st == 200 && v2 > v, format!("{st} {b}"));
    let (st, b) = put(id, v2, "전체를 읽고 줄임".to_owned(), Some(true));
    c.check_d("L3 전체 본문을 읽은 저장(whole_body)은 통과", st == 200 && b["item"]["body"] == "전체를 읽고 줄임", format!("{st}"));
    let (sid, sv) = note("short", "짧은 노트".repeat(10));
    let (st, _) = put(sid, sv, "줄임".to_owned(), None);
    c.check_d("L4 한 쪽 안의 노트는 그대로 줄일 수 있다", st == 200, st);
    let (st, b) = api.put("/item", &json!({"actor": "mybot", "id": sid, "expected_version": sv + 1, "changes": {}, "whole_body": "yes"}));
    c.check_d("L5 whole_body 는 참·거짓만", st == 400, format!("{st} {b}"));

    let t0 = Instant::now();
    let mut n = String::new();
    while t0.elapsed() < Duration::from_secs(10) {
        n = db
            .scalar("select count(*) from ops.rejections where reason = 'long_body_cut' and path = '/item' and actor = 'mybot'")
            .unwrap_or_default();
        if n == "2" {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    c.check_d("L6 거절은 장부에 남는다", n == "2", n);
}

/// 찾기(/find)마다 걸린 시간이 한 줄 남고, /timings 가 하루 p50·p95 로 읽는다. 질의 글은 남지 않는다.
#[test]
fn find_times() {
    let mut c = Checks::new("find_times");
    let db = TestDb::migrated("find_times");
    let tmp = Tmp::new("find_times");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let run = |sql: &str| db.run(sql).unwrap_or_else(|e| panic!("{e:?}: {sql}"));
    run("insert into ops.find_times (at, ms, sql_ms, rank_ms) values (now() - interval '31 days', 1, 1, 0)");
    // 찾기 품질 재기(eval=1)는 남기지 않는다. 먼저 불러 두고 뒤의 세 줄만 세어지는지 본다
    let eval = api.get("/find?q=qxfindtime&eval=1").0;
    let sts: Vec<u16> = (0..3).map(|_| api.get("/find?q=qxfindtime").0).collect();
    let t0 = Instant::now();
    let mut n = String::new();
    while t0.elapsed() < Duration::from_secs(10) {
        n = db.scalar("select count(*) from ops.find_times where at > now() - interval '1 hour'").unwrap_or_default();
        if n == "3" {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(300));
    let settled = db.scalar("select count(*) from ops.find_times where at > now() - interval '1 hour'").unwrap_or_default();
    c.check_d("F0 eval=1 찾기는 시간 기록에 남지 않는다", eval == 200 && settled == "3", format!("{eval} {settled}"));
    let old = db.scalar("select count(*) from ops.find_times where at < now() - interval '30 days'").unwrap_or_default();
    c.check_d("F1 찾기마다 한 줄, 30일 지난 줄은 지운다", sts == [200, 200, 200] && n == "3" && old == "0", format!("{sts:?} {n} {old}"));
    let stored = db.scalar("select coalesce(string_agg(f::text, ' '), '') from ops.find_times f").unwrap_or_default();
    c.check_d("F2 질의 글은 남지 않는다", !stored.contains("qxfindtime"), &stored);
    let (st, d) = api.get("/timings");
    let row = &d["rows"][0];
    c.check_d(
        "F3 하루 한 줄(수, p50, p95, 순위 p50)",
        st == 200
            && d["days"] == 7
            && d["today"] == row["day"]
            && d["rows"].as_array().map(Vec::len) == Some(1)
            && row["n"] == 3
            && row["p95"].as_i64() >= row["p50"].as_i64(),
        &d,
    );
    let (st, _) = api.get("/timings?days=31");
    let (st0, _) = api.get("/timings?days=abc");
    c.check_d("F4 days 는 숫자, 30 까지로 맞춘다", st == 200 && st0 == 400, format!("{st} {st0}"));
}
