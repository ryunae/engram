//! K0~K15, C1(API 부분). M1~M7(마이그레이션)은 `engram-ops/tests/migrate.rs` 에 있다.

mod common;

use std::collections::BTreeSet;
use std::fs::File;
use std::sync::Mutex;

use common::{ids, s, start_api, strs};
use engram_core::pg::PgFail;
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, http, json};

#[test]
fn run_tests_api() {
    let mut c = Checks::new("run_tests_api");
    let db = TestDb::migrated("s0_api");
    let work = Tmp::new("s0d-api");
    let actors = || ("engram_actors", strs(&["mybot"]));
    let c_ok = common::conf(&work, "ok.toml", &[actors()]);
    let c_host = common::conf(&work, "host.toml", &[actors(), ("primary_host", s("MacBook-Test"))]);
    let log = File::create(work.join("engram-api.log")).unwrap();
    let run = |sql: &str| db.run(sql).unwrap_or_else(|e| panic!("{e:?}: {sql}"));
    let (epoch, host) = (base().epoch(), base().primary_host());

    let api = start_api(&c_ok, &db.name, &[], Some(&log));
    let (st, h) = api.get("/health");
    c.check("K0 health: 쓰기 가능", st == 200 && h["writable"] == true);
    let cap = |key: &str, body: &str| json!({"actor": "mybot", "source_key": key, "said_by": "user", "text": body, "items": [{"kind": "note", "title": key, "body": body}]});
    let (st, b) = api.post("/capture", &cap("k1", "v1"));
    let id = ids(&b["items"])[0];
    c.check_d("K1 새로 남기기 → 201 version 1", st == 201 && b["items"][0]["version"] == 1, format!("{st} {b}"));
    let put = |port: u16, v: i64, body: &str| {
        http::call(port, "PUT", "/item", Some(&json!({"actor": "mybot", "id": id, "expected_version": v, "changes": {"body": body}})))
    };
    let (st, b) = put(api.port, 1, "v2");
    c.check("K3 CAS 맞는 버전 → 200 version 2", st == 200 && b["item"]["version"] == 2);
    let (st, b) = put(api.port, 1, "LOST");
    c.check("K4 옛 버전으로 쓰기 → 409 version_conflict", st == 409 && b["error"] == "version_conflict");
    run("select kb.set_read_only(true);");
    let (s1, b1) = put(api.port, 2, "LOST");
    let (s2, _) = api.post("/capture", &cap("ro", "LOST"));
    let (plain, strict) = (api.get("/health"), api.get("/health?strict=1"));
    run("select kb.set_read_only(false);");
    c.check("K6 읽기 전용 → 423 read_only(수정·생성 둘 다)", s1 == 423 && s2 == 423 && b1["error"] == "read_only");
    let (st, h) = api.get("/health?strict=1");
    c.check_d(
        "K6b 읽기 전용이면 /health 는 200 에 writable false, /health?strict=1 은 같은 본문에 503. 풀면 strict 도 200",
        plain.0 == 200
            && plain.1["ok"] == true
            && plain.1["functions"] == true
            && plain.1["writable"] == false
            && plain.1["write_block_reason"] == "read_only"
            && strict.0 == 503
            && strict.1["ok"] == true
            && strict.1["write_block_reason"] == "read_only"
            && st == 200
            && h["writable"] == true,
        format!("{} {} / {} {} / {st} {h}", plain.0, plain.1, strict.0, strict.1),
    );
    run("update kb.meta set epoch = 2;");
    let (st, b) = put(api.port, 2, "LOST");
    let (_, h) = api.get("/health");
    run(&format!("update kb.meta set epoch = {epoch};"));
    c.check(
        "K7 DB epoch 가 올라감(설정은 옛 epoch) → 403 epoch_mismatch",
        st == 403 && b["error"] == "epoch_mismatch" && h["write_block_reason"] == "epoch_mismatch",
    );
    run("update kb.meta set primary_host = 'MacBook-Test';");
    let (st, b) = put(api.port, 2, "LOST");
    run(&format!("update kb.meta set primary_host = {};", engram_core::pg::lit_str(host)));
    c.check("K8 DB 정본 호스트가 다른 기기 → 403 host_mismatch", st == 403 && b["error"] == "host_mismatch");
    let other = start_api(&c_host, &db.name, &[], Some(&log));
    let (st, b) = put(other.port, 2, "LOST");
    let (_, h) = other.get("/health");
    c.check("K9 설정 primary_host ≠ 내 호스트 → 403 host_mismatch", st == 403 && b["error"] == "host_mismatch" && h["writable"] == false);
    let away = start_api(&c_ok, &db.name, &[("ENGRAM_SELF_HOST", "MacBook-Test")], Some(&log));
    let (st, b) = put(away.port, 2, "LOST");
    c.check("K9b 다른 기기에서 같은 설정으로 띄움 → 403 host_mismatch", st == 403 && b["error"] == "host_mismatch");
    // 경로표의 쓰기 전부. 처리기가 아니라 입구가 막는지 본다. 새 쓰기 경로를 만들면 여기에도 적는다
    let writes = [
        ("PUT", "/item"),
        ("PUT", "/type"),
        ("POST", "/capture"),
        ("POST", "/project"),
        ("POST", "/daily"),
        ("POST", "/routine"),
        ("POST", "/alias"),
        ("POST", "/alias/remove"),
        ("POST", "/tags"),
        ("POST", "/tags/undo"),
        ("POST", "/prefs"),
        ("POST", "/image/sweep"),
        ("POST", "/file/sweep"),
        ("POST", "/link"),
        ("POST", "/link/remove"),
        ("POST", "/parent"),
        ("POST", "/board/spots"),
        ("POST", "/purge"),
        ("POST", "/purge-item"),
        ("POST", "/clear-history"),
        ("POST", "/purge-switch"),
        ("POST", "/work/add"),
        ("POST", "/work/touch"),
        ("POST", "/work/claim"),
        ("POST", "/work/post"),
        ("POST", "/work/done"),
        ("POST", "/work/release"),
        ("POST", "/ms/init"),
        ("POST", "/ms/add"),
        ("POST", "/ms/move"),
        ("POST", "/ms/renumber"),
        ("POST", "/ms/snapshot"),
        ("POST", "/ms/snapshot/rename"),
        ("POST", "/ms/snapshot/restore"),
        ("POST", "/ms/proposal"),
        ("POST", "/ms/proposal/accept"),
        ("POST", "/ms/proposal/reject"),
        ("POST", "/ms/check"),
        ("POST", "/ms/spots"),
    ];
    let leak = json!({"actor": "mybot", "text": "password=x1"});
    let off: Vec<_> = writes
        .iter()
        .map(|(m, p)| (*p, http::call(api.port, m, p, Some(&leak))))
        .filter(|(_, (st, b))| !(*st == 422 && b["error"] == "secret"))
        .collect();
    c.check_d("K9c 쓰기 경로 모두 비밀값이면 422 secret", off.is_empty(), format!("{off:?}"));
    let off: Vec<_> = writes
        .iter()
        .map(|(m, p)| (*p, http::call(away.port, m, p, Some(&leak))))
        .filter(|(_, (st, b))| !(*st == 403 && b["error"] == "host_mismatch"))
        .collect();
    c.check_d("K9d 다른 기기에서는 쓰기 경로 모두 403 host_mismatch", off.is_empty(), format!("{off:?}"));
    let row = db.rows(&format!(
        "select i.version, i.body, (select count(*) from core.item_events e where e.item_id = i.id) as hist, \
         (select count(*) from core.items where body = 'LOST') + (select count(*) from core.documents where text = 'LOST') as lost \
         from core.items i where i.id = {id}"
    ))[0]
        .clone();
    c.check_d(
        "K10 거부된 쓰기는 하나도 안 남음(version 2, 이력 2, LOST 0)",
        row == json!({"version": 2, "body": "v2", "hist": 2, "lost": 0}),
        &row,
    );
    // 옛 노트 표는 경로 없이 남아 있다. 가장 단순한 한 줄을 SQL 로 넣고 이력 표의 규칙만 본다
    run(&format!(
        "insert into kb.folder_authority values ('990. KB Test', 'db'); \
         select notes.create_note({}, {epoch}, '990. KB Test/a.md', '990. KB Test', 'a', 'v1', false, 'test', null);",
        engram_core::pg::lit_str(host)
    ));
    let ok = db.run("update notes.note_versions set body = 'x';") == Err(PgFail::Reject("history_append_only".into()));
    c.check("K11 이력 표는 덧붙이기만(수정 거부)", ok);
    let gone = [("POST", "/notes"), ("PUT", "/notes"), ("GET", "/docs"), ("GET", "/doc?path=a/b.md"), ("GET", "/search?q=x")];
    let off: Vec<_> = gone
        .iter()
        .map(|(m, p)| (*m, *p, http::call(api.port, m, p, (*m != "GET").then_some(&leak))))
        .filter(|(_, _, r)| *r != (404, json!({"error": "no_route"})))
        .collect();
    c.check_d("K15 걷어 낸 옛 경로 다섯 개는 404 no_route", off.is_empty(), format!("{off:?}"));

    // ---- 동시 쓰기 ----
    let counter = json!({"actor": "mybot", "source_key": "counter", "said_by": "user", "text": "counter", "items": [{"kind": "note", "title": "counter"}]});
    let (_, made) = api.post("/capture", &counter);
    let cp = ids(&made["items"])[0];
    let (threads, each) = (8, 25);
    let conflicts = Mutex::new(0);
    let errors = Mutex::new(Vec::<String>::new());
    let t0 = std::time::Instant::now();
    std::thread::scope(|sc| {
        for i in 0..threads {
            let (api, conflicts, errors) = (&api, &conflicts, &errors);
            sc.spawn(move || {
                for j in 0..each {
                    loop {
                        let (s0, d) = api.get(&format!("/item?id={cp}"));
                        if s0 != 200 {
                            errors.lock().unwrap().push(format!("GET {s0}"));
                            return;
                        }
                        let body = format!("{}t{i}-{j}\n", d["body"].as_str().unwrap_or(""));
                        let (st, b) = api.put(
                            "/item",
                            &json!({"actor": "mybot", "id": cp, "expected_version": d["version"], "changes": {"body": body}}),
                        );
                        if st == 200 {
                            break;
                        }
                        if st == 409 && b["error"] == "version_conflict" {
                            *conflicts.lock().unwrap() += 1;
                            continue;
                        }
                        errors.lock().unwrap().push(format!("PUT {st}"));
                        return;
                    }
                }
            });
        }
    });
    let r = db.rows(&format!(
        "select i.version, i.body, (select count(*) from core.item_events e where e.item_id = i.id) as hist, \
         (select max(version) - min(version) + 1 = count(*) from core.item_events e where e.item_id = i.id) as contiguous \
         from core.items i where i.id = {cp}"
    ))[0]
        .clone();
    let tokens: BTreeSet<&str> = r["body"].as_str().unwrap_or("").split_whitespace().collect();
    let want: BTreeSet<String> = (0..threads).flat_map(|i| (0..each).map(move |j| format!("t{i}-{j}"))).collect();
    let errors = errors.into_inner().unwrap();
    let total = threads * each;
    c.check_d(
        format!("C1 동시 쓰기 {threads}×{each}={total}번: 잃은 쓰기 0"),
        errors.is_empty()
            && tokens.iter().map(|t| t.to_string()).collect::<BTreeSet<_>>() == want
            && r["version"] == 1 + total
            && r["hist"] == 1 + total
            && r["contiguous"] == true,
        format!(
            "version {}, 이력 {}, 빠진 토큰 {}, 충돌 재시도 {}번, 오류 {:?}, {:.1}초",
            r["version"],
            r["hist"],
            want.iter().filter(|w| !tokens.contains(w.as_str())).count(),
            conflicts.into_inner().unwrap(),
            errors.iter().collect::<BTreeSet<_>>().into_iter().take(4).collect::<Vec<_>>(),
            t0.elapsed().as_secs_f64()
        ),
    );
}
