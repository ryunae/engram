//! 론도 연결(마이그레이션 118). 론도 토큰(범위 rondo)은 GET /brief·/memories 만 되고, 연결이 열려 있을 때만 답한다.
//! 닫혀 있으면 404 connection_off(론도는 이때 기억 없이 그대로 돈다), 다른 길은 403 token_scope 다.
//! 열려 있으면 태그 「론도」를 단 확인된 기억만 간다(민감 태그, 확인 안 된 제안, 다른 프로젝트 전용은 빠진다).
//! 연결 상태(GET /rondo)와 여닫기(POST /rondo/switch)는 주인만이고, 닫은 바로 다음 부름부터 막힌다.
//! 설정에서 모듈을 빼면 스위치 길이 없고 론도 토큰도 막힌다. 예시 자료는 지어낸 것이다.
#![cfg(feature = "rondo")]

mod common;

use std::time::Duration;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn make(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

/// 시작 안내에 실린 기억 번호(종류 칸을 모두 펴서).
fn memory_ids(brief: &Value) -> Vec<i64> {
    let mut out: Vec<i64> = brief["memories"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|rows| rows.as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()))
        .collect();
    out.sort_unstable();
    out
}

fn conf_with(tmp: &Tmp, name: &str, modules: Option<&[&str]>) -> std::path::PathBuf {
    let mut over = vec![
        ("engram_actors", strs(&["mybot", "user", "rondo"])),
        ("owner_actor", s("user")),
        ("engram_require_token", toml::Value::Boolean(true)),
    ];
    if let Some(m) = modules {
        let mut t = toml::Table::new();
        t.insert("enabled".into(), strs(m));
        over.push(("modules", toml::Value::Table(t)));
    }
    common::conf(tmp, name, &over)
}

#[test]
fn rondo_reads_only_marked_memories_while_the_owner_keeps_it_open() {
    let db = TestDb::migrated("rondo_api");
    let tmp = Tmp::new("rondo_api");
    let conf = conf_with(&tmp, "engram.toml", None);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let rondo = make(&db, 1, "rondo", &["rondo"]);
    let owner = make(&db, 2, "user", &["read", "owner"]);
    let read = make(&db, 3, "mybot", &["read"]);
    let writer = make(&db, 4, "mybot", &["read", "write"]);
    let call =
        |method: &str, path: &str, body: Option<Value>, auth: &str| api.call(method, path, body.as_ref(), &[("Authorization", auth)]);

    let (st, out) = call("POST", "/project", Some(json!({"name": "론도 저장소", "source_key": "p1", "subkind": "project"})), &owner);
    assert!(st == 200 || st == 201, "{out}");
    let mut n = 0;
    let mut remember = |auth: &str, title: &str, extra: Value| {
        n += 1;
        let mut body = json!({"source_key": format!("m{n}"), "kind": "사실", "title": title, "body": format!("{title} 본문 qxrondo")});
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let (st, out) = call("POST", "/remember", Some(body), auth);
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let marked = remember(&owner, "론도에 줄 기억", json!({}));
    let secret = remember(&owner, "론도 민감 기억", json!({}));
    let plain = remember(&owner, "태그 없는 기억", json!({}));
    let own = remember(&owner, "저장소 전용 기억", json!({"only_project": true, "project": "론도 저장소"}));
    let asked = remember(&writer, "봇이 짐작한 기억", json!({}));
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); \
         update core.items set tags = tags || array['론도'] where id in ({marked}, {secret}, {own}, {asked}); \
         update core.items set tags = tags || array['민감'] where id = {secret} returning 1"
    ))
    .unwrap();
    let _ = plain;

    // 처음엔 닫힘: 론도의 두 길은 404 connection_off, 다른 길과 쓰기는 403
    for path in ["/brief", "/brief?repo=ryunae/example", "/memories"] {
        let (st, out) = call("GET", path, None, &rondo);
        assert_eq!((st, out["error"].as_str()), (404, Some("connection_off")), "{path} {out}");
    }
    for (method, path) in [
        ("GET", "/health"),
        ("GET", "/find?q=qxrondo"),
        ("GET", &*format!("/item?id={marked}")),
        ("GET", "/rondo"),
        ("GET", "/rondo/memories"),
    ] {
        let (st, out) = call(method, path, None, &rondo);
        assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{path} {out}");
    }
    for (path, body) in [("/rondo/switch", json!({"on": true})), ("/capture", json!({"text": "qx", "source_key": "x1"}))] {
        let (st, out) = call("POST", path, Some(body), &rondo);
        assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{path} {out}");
    }

    // 상태는 주인만. 갈 기억 수와 살아 있는 론도 토큰이 보인다
    let state = |auth: &str| {
        let (st, out) = call("GET", "/rondo", None, auth);
        assert_eq!(st, 200, "{out}");
        out
    };
    let x = state(&owner);
    assert_eq!((x["module"].as_str(), x["on"].as_bool(), x["at"].is_null()), (Some("rondo"), Some(false), true), "{x}");
    assert_eq!(x["marked"], 2, "론도 태그, 확인됨, 민감 아님: 줄 기억과 저장소 전용 기억 {x}");
    assert_eq!(x["tokens"].as_array().unwrap().iter().map(|t| t["actor"].as_str().unwrap()).collect::<Vec<_>>(), ["rondo"]);
    assert!(x["last_read"].is_null(), "{x}");
    let (st, _) = call("GET", "/rondo", None, &read);
    assert_eq!(st, 403);
    // 갈 기억 목록도 주인만. 닫혀 있어도 무엇이 갈지 보인다(론도 토큰의 /memories 와 같은 목록)
    let (st, own_list) = call("GET", "/rondo/memories", None, &owner);
    assert_eq!((st, own_list["total"].as_i64()), (200, Some(2)), "{own_list}");
    let (st, _) = call("GET", "/rondo/memories", None, &read);
    assert_eq!(st, 403);
    let (st, out) = api.call("GET", "/rondo", None, &[]);
    assert_eq!((st, out["error"].as_str()), (401, Some("token_required")), "{out}");

    // 여닫기도 주인만. 값은 참·거짓
    let switch = |auth: &str, on: Value| call("POST", "/rondo/switch", Some(json!({ "on": on })), auth);
    let (st, out) = switch(&writer, json!(true));
    assert_eq!(st, 403, "{out}");
    let (st, out) = switch(&owner, json!("yes"));
    assert_eq!(st, 400, "{out}");
    let (st, out) = switch(&owner, json!(true));
    assert_eq!(
        (st, out["on"].as_bool(), out["changed"].as_bool(), out["actor"].as_str()),
        (200, Some(true), Some(true), Some("user")),
        "{out}"
    );
    let (st, out) = switch(&owner, json!(true));
    assert_eq!((st, out["changed"].as_bool()), (200, Some(false)), "같은 값은 줄을 더하지 않는다 {out}");
    assert_eq!(db.scalar("select count(*) from core.module_switches").unwrap(), "1");

    // 열림: 시작 안내는 론도 태그 기억만, 영역·규칙·결정·내 제안 칸 없이
    let (st, b) = call("GET", "/brief", None, &rondo);
    assert_eq!(st, 200, "{b}");
    assert_eq!(b["who"], json!({"actor": "rondo", "scopes": ["rondo"]}));
    assert_eq!(memory_ids(&b), [marked], "{b}");
    assert_eq!(b["elsewhere"], 1, "저장소 전용 기억은 그 프로젝트일 때만 {b}");
    for k in ["areas", "rules", "decisions", "mine", "mine_old"] {
        assert!(b.get(k).is_none(), "{k} 칸이 없어야 한다 {b}");
    }
    assert!(b["today"].as_str().is_some_and(|d| d.len() == 10), "{b}");
    let text = b.to_string();
    assert!(!text.contains("민감") && !text.contains("짐작") && !text.contains("태그 없는"), "{text}");
    // 그 프로젝트로 부르면 전용 기억도 실린다
    let (st, b) = call("GET", &format!("/brief?project={}", common::q("론도 저장소")), None, &rondo);
    assert_eq!(st, 200, "{b}");
    assert_eq!(memory_ids(&b), [marked, own], "{b}");
    // 이 답이 모듈 연결의 약속 context.read.v1 이다. 칸을 빼거나 바꾸면 론도가 읽지 못한다
    let context = engram_link::ContextRead::read(&b).unwrap();
    assert_eq!(context.project.as_deref(), Some("론도 저장소"));
    let mut ids: Vec<u64> = context.memories.iter().map(|m| m.id).collect();
    ids.sort_unstable();
    assert_eq!(ids, [marked, own].map(i64::unsigned_abs), "{b}");
    // 기억 목록은 번호·제목·태그만
    let (st, m) = call("GET", "/memories", None, &rondo);
    assert_eq!(st, 200, "{m}");
    assert_eq!(m["total"], 2);
    let items = m["items"].as_array().unwrap();
    assert_eq!(items.iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>(), [own, marked]);
    assert!(items.iter().all(|r| r.as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>() == ["id", "tags", "title"]), "{m}");
    assert!(!m.to_string().contains("qxrondo"), "본문은 없다 {m}");
    assert_eq!(own_list, m, "주인이 보는 목록과 론도가 읽는 목록이 같다");
    // 다른 봇의 읽기는 그대로다(read 토큰의 기억 목록은 주인 화면 목록)
    let (st, all) = call("GET", "/memories", None, &read);
    assert_eq!(st, 200);
    assert!(all.to_string().contains("태그 없는 기억"), "{all}");
    // 읽어 간 때가 남는다(시작 안내만 센다)
    let seen = common::poll(50, Duration::from_millis(100), || state(&owner), |x| !x["last_read"].is_null());
    assert!(!seen["last_read"].is_null(), "{seen}");

    // 닫으면 바로 다음 부름부터 막힌다
    let (st, out) = switch(&owner, json!(false));
    assert_eq!((st, out["on"].as_bool(), out["changed"].as_bool()), (200, Some(false), Some(true)), "{out}");
    for path in ["/brief", "/memories"] {
        let (st, out) = call("GET", path, None, &rondo);
        assert_eq!((st, out["error"].as_str()), (404, Some("connection_off")), "{path} {out}");
    }
    let x = state(&owner);
    assert_eq!((x["on"].as_bool(), x["last_open"].is_null()), (Some(false), false), "{x}");

    // 다시 열어 둔 채로 설정에서 모듈을 빼면: 스위치 길이 없고 론도 토큰은 막힌다
    let (st, _) = switch(&owner, json!(true));
    assert_eq!(st, 200);
    drop(api);
    let conf = conf_with(&tmp, "without.toml", Some(&["work"]));
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (st, out) = api.call("GET", "/rondo", None, &[("Authorization", &owner)]);
    assert_eq!((st, out["error"].as_str()), (404, Some("no_route")), "{out}");
    let (st, out) = api.call("POST", "/rondo/switch", Some(&json!({"on": false})), &[("Authorization", &owner)]);
    assert_eq!((st, out["error"].as_str()), (404, Some("no_route")), "{out}");
    let (st, out) = api.call("GET", "/brief", None, &[("Authorization", &rondo)]);
    assert_eq!((st, out["error"].as_str()), (404, Some("connection_off")), "{out}");
    // 다른 토큰의 시작 안내는 그대로다
    let (st, _) = api.call("GET", "/brief", None, &[("Authorization", &read)]);
    assert_eq!(st, 200);
}
