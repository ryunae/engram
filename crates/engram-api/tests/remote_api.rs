//! 토큰 범위 remote(마이그레이션 101). 바깥 읽기 문의 토큰은 GET /find·/item·/health·/agenda·/todos·/brief·/work 만 되고, `민감` 태그가 붙은 글은 안 보인다.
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
    make_for(db, n, "mybot", scopes)
}

fn make_for(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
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
    // 확인 안 된 기억 제안(core.memory_hidden): 바깥 문은 번호로도 못 연다
    let (st, out) =
        api.post("/remember", &json!({"actor": "mybot", "source_key": "r8", "kind": "사실", "title": "봇 제안", "body": "qxprop"}));
    assert_eq!(st, 201, "{out}");
    let proposal = out["items"][0]["id"].as_i64().unwrap();

    // 이 경로들은 안 열린다(열리는 일곱 가운데 /agenda·/todos·/work 는 아래 시험이 본다)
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
            "/period?from=2026-12-14&to=2026-12-20".to_owned(),
            "/agenda/x?from=2026-12-14".to_owned(),
            "/work/overview".to_owned(),
            "/ms/context?id=1".to_owned(),
            "/ledger/txns".to_owned(),
            "/file?id=1".to_owned(),
            "/nope".to_owned(),
        ] {
            assert_eq!(get(who, &path), scope, "{path}");
        }
        for (method, path) in [
            ("POST", "/capture"),
            ("POST", "/work/post"),
            ("PUT", "/item"),
            ("POST", "/find"),
            ("PUT", "/health"),
            ("POST", "/agenda"),
            ("PUT", "/todos"),
        ] {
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

    // /item: 민감, 기억 제안, 휴지통 노트, 지운 번호, 없는 번호는 글자까지 같은 not_found 다. 지운 기록도 안 붙는다
    let missing = (404, json!({"error": "not_found"}));
    for who in [&remote, &mixed] {
        for id in [hidden, proposal, pair[0], binned, gone, hidden_log, 999_999] {
            assert_eq!(get(who, &format!("/item?id={id}")), missing, "{id}");
        }
        for id in [open, pair[1], log] {
            let (st, item) = get(who, &format!("/item?id={id}"));
            assert_eq!((st, item["id"].as_i64()), (200, Some(id)));
        }
    }
    for id in [hidden, proposal, binned, hidden_log] {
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

/// `/agenda`·`/todos`. remote 에는 민감 항목과 민감 프로젝트의 항목이 없고, read 에는 그대로 있다.
#[test]
fn remote_agenda_and_todos_hide_the_same_things() {
    let db = TestDb::migrated("remote_agenda");
    let tmp = Tmp::new("remote_agenda");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (remote, read, mixed) = (make(&db, 1, &["remote"]), make(&db, 2, &["read"]), make(&db, 3, &["read", "remote"]));
    let get = |auth: &str, path: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let mut n = 0;
    let mut leave = |item: Value| {
        n += 1;
        let body = json!({"actor": "mybot", "source_key": format!("a{n}"), "said_by": "user", "text": "말", "items": [item]});
        let (st, out) = api.post("/capture", &body);
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])[0]
    };
    let set = |id: i64, status: &str| {
        let (st, out) = api.put("/item", &json!({"actor": "mybot", "id": id, "expected_version": 1, "changes": {"status": status}}));
        assert_eq!(st, 200, "{out}");
    };
    let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": "비밀 계획", "source_key": "p1", "subkind": "project"}));
    assert!(st == 200 || st == 201, "{out}");
    assert_eq!(
        db.scalar("do $$ begin perform set_config('engram.owner', 'on', true); end $$; update core.items set tags = array['민감'] where kind = 'project' and title = '비밀 계획' returning 1").unwrap(),
        "1"
    );

    let meeting = leave(json!({"kind": "event", "title": "회의", "day": "2027-03-02", "starts_at": "10:00", "ends_at": "11:00"}));
    let e_hidden = leave(json!({"kind": "event", "title": "숨긴 일정", "day": "2027-03-03", "tags": ["민감"]}));
    let daily = leave(json!({"kind": "event", "title": "매일", "day": "2027-03-05", "repeat": {"every": "day", "count": 3}}));
    leave(json!({"kind": "event", "title": "범위 밖", "day": "2027-04-01"}));
    let e_gone = leave(json!({"kind": "event", "title": "취소한 일정", "day": "2027-03-04"}));
    set(e_gone, "cancelled");
    let e_secret = leave(json!({"kind": "event", "title": "비밀 계획 일정", "day": "2027-03-04", "project": "비밀 계획"}));
    let plain = leave(json!({"kind": "task", "title": "보고서", "day": "2027-03-02"}));
    let finished = leave(json!({"kind": "task", "title": "끝낸 일", "day": "2027-03-03"}));
    set(finished, "done");
    let t_hidden = leave(json!({"kind": "task", "title": "숨긴 할 일", "day": "2027-03-02", "tags": ["민감"]}));
    let t_secret = leave(json!({"kind": "task", "title": "비밀 계획 할 일", "day": "2027-03-02", "project": "비밀 계획"}));
    // 프로젝트도 날짜도 없는 할 일. 프로젝트 태그가 null 이어도 remote 에 나와야 한다
    let inbox = leave(json!({"kind": "task", "title": "책 반납"}));
    let repo = leave(json!({"kind": "task", "title": "저장소 일", "day": "2027-03-02"}));
    let bot = leave(json!({"kind": "task", "title": "봇에게 맡긴 일", "day": "2027-03-02"}));
    db.scalar(&format!("update core.items set props = props || '{{\"repo\": \"o/r\"}}' where id = {repo} returning 1")).unwrap();
    db.scalar(&format!("update core.items set props = props || '{{\"for\": \"codex\"}}' where id = {bot} returning 1")).unwrap();
    let t_gone = leave(json!({"kind": "task", "title": "취소한 할 일", "day": "2027-03-02"}));
    set(t_gone, "cancelled");
    let later = leave(json!({"kind": "task", "title": "나중 일", "day": "2027-05-01"}));

    let list = |v: &Value, key: &str| -> Vec<i64> { v[key].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect() };
    let week = "/agenda?from=2027-03-01&to=2027-03-07";
    for who in [&remote, &mixed] {
        let (st, a) = get(who, week);
        assert_eq!(st, 200, "{a}");
        assert_eq!((list(&a, "events"), list(&a, "tasks")), (vec![meeting, daily, daily, daily], vec![plain, finished]), "{a}");
        // 줄에는 정해진 칸만 있다. 본문도 태그도 원문도 없다
        assert_eq!(
            a["tasks"][1],
            json!({"id": finished, "title": "끝낸 일", "status": "done", "day": "2027-03-03", "project": null, "dow": 3})
        );
        let first = &a["events"][0];
        assert_eq!(
            (first["day"].as_str(), first["starts_at"].as_str(), first["dow"].as_i64()),
            (Some("2027-03-02"), Some("10:00:00"), Some(2))
        );
        assert_eq!(a["events"].as_array().unwrap().iter().skip(1).map(|e| e["dow"].as_i64().unwrap()).collect::<Vec<_>>(), [5, 6, 7]);
        assert!(a.get("notes").is_none() && a.get("undated").is_none() && !a.to_string().contains("민감"), "{a}");
        let (st, t) = get(who, "/todos");
        assert_eq!((st, list(&t, "tasks"), t["total"].as_i64()), (200, vec![plain, later, inbox], Some(3)), "{t}");
        assert_eq!(t["tasks"][2], json!({"id": inbox, "title": "책 반납", "status": "todo", "day": null, "project": null}));
        assert!(!t.to_string().contains("비밀"), "{t}");
    }
    // read 토큰에는 가린 것이 그대로 보인다. 작업판 일과 끝낸·취소한 일은 누구에게도 todos 에 없다
    let (_, a) = get(&read, week);
    assert_eq!(
        (list(&a, "events"), list(&a, "tasks")),
        (vec![meeting, e_hidden, e_secret, daily, daily, daily], vec![plain, t_hidden, t_secret, finished])
    );
    let (_, t) = get(&read, "/todos");
    assert_eq!((list(&t, "tasks"), t["total"].as_i64()), (vec![plain, t_hidden, t_secret, later, inbox], Some(5)), "{t}");
    assert_eq!(t["tasks"][2]["project"], "비밀 계획");

    // 입력 검사. to 가 없으면 하루, 31일까지
    let (st, day) = get(&remote, "/agenda?from=2027-03-02");
    assert_eq!((st, day["to"].as_str(), list(&day, "events"), list(&day, "tasks")), (200, Some("2027-03-02"), vec![meeting], vec![plain]));
    assert_eq!(get(&remote, "/agenda?from=2027-03-01&to=2027-03-31").0, 200);
    // 빈 값(`to=`)은 질의 풀이가 없는 칸으로 본다(다른 경로와 같다). 하루로 답한다
    assert_eq!(get(&remote, "/agenda?from=2027-03-02&to=").1["to"], "2027-03-02");
    for bad in [
        "/agenda",
        "/agenda?to=2027-03-02",
        "/agenda?from=2027-02-30",
        "/agenda?from=2027-03-01&to=2027-02-30",
        "/agenda?from=2027-03-02&to=2027-03-01",
        "/agenda?from=2027-03-01&to=2027-04-01",
        "/agenda?from=%EC%96%B4%EC%A0%9C",
    ] {
        for who in [&remote, &read] {
            assert_eq!(get(who, bad).0, 400, "{bad}");
        }
    }
}

/// 영역 이름표(`area_path`)와 `area=` 거르기. 거른 것은 영역 화면에서 작업판 일을 뺀 것과 같고,
/// remote 에서는 가린 영역(과 큰 영역이 가려진 작은 영역)의 이름이 줄, 후보, 머리 어디에도 없고,
/// 그 영역에 붙은 항목(직접, 프로젝트를 거쳐, 가린 영역과 보이는 영역에 같이 붙은 것)도 목록·찾기·하나 보기에 없다.
#[test]
fn area_labels_and_area_filter() {
    let db = TestDb::migrated("area_reads");
    let tmp = Tmp::new("area_reads");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (remote, read) = (make(&db, 1, &["remote"]), make(&db, 2, &["read"]));
    let get = |auth: &str, path: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let area = |q: &str| engram_core::py::urlencode(&[("area", q)]);
    let mut n = 0;
    let mut made = |name: &str, subkind: &str| {
        n += 1;
        let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": name, "source_key": format!("p{n}"), "subkind": subkind}));
        assert!(st == 200 || st == 201, "{out}");
        out["project"]["id"].as_i64().unwrap_or_else(|| out["id"].as_i64().unwrap())
    };
    let (big, small, shut, shut_kid, lone) = (
        made("큰 영역", "area"),
        made("작은 영역", "area"),
        made("가린 큰 영역", "area"),
        made("가린 아래", "area"),
        made("홀로 영역", "area"),
    );
    let proj = made("영역 안 프로젝트", "project");
    let shut_proj = made("가린 쪽 프로젝트", "project");
    let secret = made("숨긴 사람", "person");
    let tie = |from: i64, to: i64, kind: &str| {
        let (st, out) = api.post("/link", &json!({"actor": "mybot", "from": from, "to": to, "kind": kind}));
        assert!(st == 200 || st == 201, "{out}");
    };
    tie(small, big, "parent");
    tie(shut_kid, shut, "parent");
    tie(proj, small, "area");
    tie(shut_proj, shut_kid, "area");
    db.scalar(&format!("select set_config('engram.owner', 'on', true); update core.items set tags = array['민감'] where id in ({shut}, {secret}) returning 1")).unwrap();
    let mut m = 0;
    let mut leave = |item: Value| {
        m += 1;
        let body = json!({"actor": "mybot", "source_key": format!("a{m}"), "said_by": "user", "text": "qxarea 말", "items": [item]});
        let (st, out) = api.post("/capture", &body);
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])[0]
    };
    let t_small = leave(json!({"kind": "task", "title": "작은 일", "day": "2027-03-02", "areas": ["작은 영역"]}));
    let t_big = leave(json!({"kind": "task", "title": "큰 일", "areas": ["큰 영역"]}));
    let t_proj = leave(json!({"kind": "task", "title": "프로젝트 일", "project": "영역 안 프로젝트"}));
    let t_none = leave(json!({"kind": "task", "title": "영역 없는 일"}));
    let t_hid = leave(json!({"kind": "task", "title": "가린 영역 일", "day": "2027-03-02", "areas": ["가린 아래"]}));
    let t_hid_proj = leave(json!({"kind": "task", "title": "가린 쪽 프로젝트 일", "project": "가린 쪽 프로젝트"}));
    let e_hid = leave(json!({"kind": "event", "title": "가린 영역 일정", "day": "2027-03-03", "areas": ["가린 큰 영역"]}));
    let t_with = leave(json!({"kind": "task", "title": "사람과 할 일"}));
    tie(t_with, secret, "with");
    let t_mixed = leave(json!({"kind": "task", "title": "둘 붙은 일", "areas": ["가린 아래", "홀로 영역"]}));
    let work = leave(json!({"kind": "task", "title": "작업판 일", "areas": ["작은 영역"]}));
    db.scalar(&format!("update core.items set props = props || '{{\"repo\": \"o/r\"}}' where id = {work} returning 1")).unwrap();
    let e_small = leave(json!({"kind": "event", "title": "작은 일정", "day": "2027-03-03", "areas": ["작은 영역"]}));
    leave(json!({"kind": "event", "title": "영역 없는 일정", "day": "2027-03-03"}));

    let row = |v: &Value, key: &str, id: i64| v[key].as_array().unwrap().iter().find(|r| r["id"] == id).cloned();
    let path = |v: &Value, id: i64| row(v, "tasks", id).unwrap()["area_path"].clone();
    let list = |v: &Value, key: &str| -> Vec<i64> {
        let mut got: Vec<i64> = v[key].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect();
        got.sort_unstable();
        got
    };

    // 늘 붙이기. 영역 없는 줄에는 칸이 없다
    let (st, all) = get(&read, "/todos");
    assert_eq!(st, 200, "{all}");
    assert_eq!(path(&all, t_small), "큰 영역 › 작은 영역");
    assert_eq!(path(&all, t_big), "큰 영역");
    assert_eq!(path(&all, t_proj), "큰 영역 › 작은 영역", "프로젝트 안 일은 그 프로젝트의 영역을 따른다");
    assert_eq!(path(&all, t_hid), "가린 큰 영역 › 가린 아래");
    assert!(row(&all, "tasks", t_none).unwrap().get("area_path").is_none(), "{all}");
    assert!(all.get("area").is_none());
    assert_eq!(get(&read, "/todos?area=").1, all, "빈 area 는 거르지 않는다");

    // 거르기는 영역 화면의 할 일에서 작업판 일을 뺀 것과 같다
    let page: Value = serde_json::from_str(&db.scalar(&format!("select core.project_page({big})")).unwrap()).unwrap();
    let mut want: Vec<i64> = ["todo", "blocked"]
        .iter()
        .flat_map(|k| page[*k].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()))
        .filter(|i| *i != work)
        .collect();
    want.sort_unstable();
    for q in ["큰 영역", &big.to_string()] {
        let (st, got) = get(&read, &format!("/todos?{}", area(q)));
        assert_eq!(st, 200, "{got}");
        assert_eq!(list(&got, "tasks"), want, "{got}");
        assert_eq!(got["area"], json!({"id": big, "name": "큰 영역"}));
        assert_eq!(got["total"].as_i64(), Some(want.len() as i64));
    }
    assert!(want.contains(&t_small) && want.contains(&t_proj) && want.contains(&t_big) && !want.contains(&t_none), "{want:?}");
    let (_, got) = get(&read, &format!("/todos?area={small}"));
    assert_eq!((list(&got, "tasks"), got["area"]["name"].as_str()), (vec![t_small, t_proj], Some("큰 영역 › 작은 영역")));

    // 모르는 이름은 빈 결과가 아니라 후보, 영역이 아닌 id 는 후보 없는 같은 거절
    let (st, got) = get(&read, &format!("/todos?{}", area("작은")));
    assert_eq!((st, got["error"].as_str(), got["area"].as_str()), (409, Some("unknown_area"), Some("작은")), "{got}");
    assert_eq!(ids(&got["candidates"]), vec![small]);
    for q in [proj.to_string(), "99999999999999999999".to_owned()] {
        let (st, got) = get(&read, &format!("/todos?area={q}"));
        assert_eq!((st, got["error"].as_str(), got["candidates"].clone()), (409, Some("unknown_area"), json!([])), "{q} {got}");
    }

    // 일정과 할 일 모두 거르고 이름표를 붙인다
    let (st, week) = get(&read, &format!("/agenda?from=2027-03-01&to=2027-03-07&{}", area("작은 영역")));
    assert_eq!(st, 200, "{week}");
    assert_eq!((list(&week, "events"), list(&week, "tasks")), (vec![e_small], vec![t_small]), "{week}");
    assert_eq!(row(&week, "events", e_small).unwrap()["area_path"], "큰 영역 › 작은 영역");
    assert!(get(&read, "/agenda?from=2027-03-01&to=2027-03-07").1.get("area").is_none());

    // 찾기 줄에도 붙는다
    let (st, found) = get(&read, "/find?q=qxarea&limit=50");
    assert_eq!(st, 200, "{found}");
    let hit = found["rows"].as_array().unwrap().iter().find(|r| r["item_id"] == t_small).cloned();
    assert_eq!(hit.map(|r| r["area_path"].clone()), Some(json!("큰 영역 › 작은 영역")), "{found}");

    // remote: 가린 영역과 그 자식의 이름은 어디에도 없고, 거기 붙은 항목도 목록·찾기·하나 보기에 없다
    let gone = [t_hid, t_hid_proj, t_mixed, e_hid];
    let none_of = |v: &Value| {
        let text = v.to_string();
        assert!(!text.contains("가린") && !text.contains("숨긴 사람"), "{v}");
    };
    let (st, all) = get(&remote, "/todos");
    assert_eq!(st, 200, "{all}");
    none_of(&all);
    assert!(gone.iter().all(|g| row(&all, "tasks", *g).is_none()), "{all}");
    assert_eq!(path(&all, t_small), "큰 영역 › 작은 영역");
    assert_eq!(all["total"].as_i64(), Some(all["tasks"].as_array().unwrap().len() as i64));
    let (st, week) = get(&remote, "/agenda?from=2027-03-01&to=2027-03-07");
    assert_eq!(st, 200, "{week}");
    none_of(&week);
    assert!(list(&week, "events").contains(&e_small) && list(&week, "tasks").contains(&t_small), "{week}");
    let (_, found) = get(&remote, "/find?q=qxarea&limit=50");
    none_of(&found);
    let hits: Vec<i64> = found["rows"].as_array().unwrap().iter().map(|r| r["item_id"].as_i64().unwrap()).collect();
    assert!(hits.contains(&t_small) && !gone.iter().any(|g| hits.contains(g)), "{found}");
    for id in gone.into_iter().chain([shut, shut_kid, secret]) {
        assert_eq!(get(&remote, &format!("/item?id={id}")), (404, json!({"error": "not_found"})), "{id}");
        assert_eq!(get(&read, &format!("/item?id={id}")).0, 200, "{id}");
    }
    let (st, item) = get(&remote, &format!("/item?id={t_with}"));
    assert_eq!((st, item["with"].clone()), (200, json!([])), "{item}");
    none_of(&item);
    assert_eq!(get(&read, &format!("/item?id={t_with}")).1["with"][0]["name"], "숨긴 사람");
    // read 에는 그대로 있다
    let (_, all) = get(&read, "/todos");
    assert!([t_hid, t_hid_proj, t_mixed].iter().all(|g| row(&all, "tasks", *g).is_some()), "{all}");
    assert!(list(&get(&read, "/agenda?from=2027-03-01&to=2027-03-07").1, "events").contains(&e_hid));
    for q in ["가린 큰 영역".to_owned(), "가린".to_owned(), shut.to_string(), shut_kid.to_string()] {
        for path in [format!("/todos?{}", area(&q)), format!("/agenda?from=2027-03-01&{}", area(&q))] {
            // 후보에는 보이는 영역만 있다(「가린 큰 영역」 은 「큰 영역」 을 후보로 받는다)
            let (st, got) = get(&remote, &path);
            assert_eq!((st, got["error"].as_str()), (409, Some("unknown_area")), "{path} {got}");
            assert!(!ids(&got["candidates"]).iter().any(|i| [shut, shut_kid].contains(i)), "{path} {got}");
        }
    }
    // read 에서는 같은 이름이 풀린다
    assert_eq!(get(&read, &format!("/todos?area={shut}")).1["area"]["name"], "가린 큰 영역");
    assert_eq!(get(&read, &format!("/todos?area={shut_kid}")).1["area"]["name"], "가린 큰 영역 › 가린 아래");
    // 가린 영역과 같이 붙은 일은 보이는 영역으로 걸러도 없다
    assert_eq!(list(&get(&remote, &format!("/todos?area={lone}")).1, "tasks"), Vec::<i64>::new());
    assert_eq!(list(&get(&read, &format!("/todos?area={lone}")).1, "tasks"), vec![t_mixed]);
}

/// 작업판 8188. 가려진 글(가린 영역·프로젝트에 든 할 일·노트·일정, `민감` 글)을 주인 아닌 쓰기가 밖으로 빼지 못한다
/// (403 `not_owner`, `core.hidden_exit`). 가리는 방향, 가려지지 않은 곳 사이의 옮기기, 다른 것으로 여전히 가려지는 변경은 된다.
#[test]
fn bots_cannot_take_hidden_items_out() {
    let db = TestDb::migrated("hidden_exit");
    let tmp = Tmp::new("hidden_exit");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = make(&db, 1, &["read", "write"]);
    let owner = make_for(&db, 2, "user", &["read", "owner"]);
    let remote = make(&db, 3, &["remote"]);
    let call = |auth: &str, path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let version = |id: i64| db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse::<i64>().unwrap();
    let put = |auth: &str, id: i64, changes: Value| {
        api.call("PUT", "/item", Some(&json!({"id": id, "expected_version": version(id), "changes": changes})), &[("Authorization", auth)])
    };
    let ok = |(st, out): (u16, Value)| {
        assert!(st == 200 || st == 201, "{out}");
        out
    };
    let refused = |what: &str, (st, out): (u16, Value)| {
        assert_eq!((st, out["error"].as_str()), (403, Some("not_owner")), "{what} {out}");
    };
    let sql_refused = |what: &str, sql: String| {
        assert_eq!(db.scalar(&sql), Err(engram_core::pg::PgFail::Reject("not_owner".into())), "{what}");
    };
    let place = |name: &str, sub: &str| {
        let out = ok(call(&owner, "/project", json!({"name": name, "source_key": name, "subkind": sub})));
        out["project"]["id"].as_i64().unwrap_or_else(|| out["id"].as_i64().unwrap())
    };
    let tie = |auth: &str, from: i64, to: i64, kind: &str| call(auth, "/link", json!({"from": from, "to": to, "kind": kind}));
    let link_of = |from: i64, to: i64| {
        db.scalar(&format!("select id from core.links where from_id = {from} and to_id = {to} and kind = 'area'"))
            .unwrap()
            .parse::<i64>()
            .unwrap()
    };
    let untie = |auth: &str, from: i64, to: i64| call(auth, "/link/remove", json!({"id": link_of(from, to)}));
    let (open, open2, shut, shut2, shut_solo) = (
        place("열린 곳", "area"),
        place("다른 열린 곳", "area"),
        place("숨은 곳", "area"),
        place("또 숨은 곳", "area"),
        place("숨은 홀로", "area"),
    );
    let (secret_p, in_shut_p) = (place("비밀 프로젝트", "project"), place("숨은 곳 프로젝트", "project"));
    place("보통 프로젝트", "project");
    place("다른 프로젝트", "project");
    ok(tie(&owner, in_shut_p, shut, "area"));
    for id in [shut, shut2, shut_solo, secret_p] {
        ok(put(&owner, id, json!({"tags": ["민감"]})));
    }
    let mut n = 0;
    let mut leave = |kind: &str, title: &str, extra: Value| {
        n += 1;
        let mut item = json!({"kind": kind, "title": title});
        item.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        ok(call(&bot, "/capture", json!({"source_key": format!("h{n}"), "said_by": "user", "text": "x", "items": [item]})))["items"][0]["id"]
            .as_i64()
            .unwrap()
    };
    // 가리는 방향은 봇도 된다: 가린 영역·프로젝트에 넣기, 민감 붙이기
    let t_area = leave("task", "가린 영역 할 일", json!({"areas": ["숨은 곳"], "day": "2027-03-02"}));
    let n_area = leave("note", "가린 영역 노트", json!({"areas": ["숨은 곳"], "body": "qxexit"}));
    let e_area = leave("event", "가린 영역 일정", json!({"areas": ["숨은 곳"], "day": "2027-03-02"}));
    let t_proj = leave("task", "비밀 프로젝트 할 일", json!({"project": "비밀 프로젝트"}));
    let t_via = leave("task", "가린 영역 프로젝트 할 일", json!({"project": "숨은 곳 프로젝트"}));
    let t_tag = leave("task", "민감 할 일", json!({"tags": ["민감"]}));
    let t_both = leave("task", "두 가린 영역 할 일", json!({"areas": ["숨은 곳", "또 숨은 곳"]}));
    let t_solo = leave("task", "홀로 영역 할 일", json!({"areas": ["숨은 홀로"]}));
    let t_open = leave("task", "열린 할 일", json!({"areas": ["열린 곳"], "project": "보통 프로젝트", "day": "2027-03-02"}));
    let hidden = [t_area, n_area, e_area, t_proj, t_via, t_tag, t_both, t_solo];
    // 바깥 문의 다섯 읽기(todos·agenda·find·item·brief) 어디에도 가린 글이 없다
    let outside = || {
        let get = |path: &str| {
            let (st, out) = api.call("GET", path, None, &[("Authorization", &remote)]);
            assert_eq!(st, 200, "{path} {out}");
            out.to_string()
        };
        let lists = [get("/todos"), get("/agenda?from=2027-03-01&to=2027-03-07"), get("/find?q=qxexit&limit=50"), get("/brief")].join("\n");
        let mut seen: Vec<i64> = hidden
            .into_iter()
            .chain([t_open])
            .filter(|id| api.call("GET", &format!("/item?id={id}"), None, &[("Authorization", &remote)]).0 == 200)
            .collect();
        seen.sort_unstable();
        assert!(!lists.contains("가린") && !lists.contains("숨은") && !lists.contains("비밀") && !lists.contains("민감 할 일"), "{lists}");
        seen
    };
    assert_eq!(outside(), vec![t_open]);

    // 밖으로 빼기: 영역 연결 떼기(할 일·노트·일정), 프로젝트 바꾸기·비우기, 자신의 민감 떼기
    for (what, id) in [("할 일", t_area), ("노트", n_area), ("일정", e_area)] {
        refused(what, untie(&bot, id, shut));
    }
    refused("가린 프로젝트에서 옮기기", put(&bot, t_proj, json!({"project": "보통 프로젝트"})));
    refused("가린 프로젝트 비우기", put(&bot, t_proj, json!({"project": null})));
    refused("가린 영역의 프로젝트에서 옮기기", put(&bot, t_via, json!({"project": "보통 프로젝트"})));
    refused("민감 떼기", put(&bot, t_tag, json!({"tags": []})));
    // 가린 영역 항목을 영역 아닌 것으로 바꾸면 거기 붙은 글이 영역에서 빠진다
    refused("영역을 프로젝트로", put(&bot, shut_solo, json!({"subkind": "project"})));
    // API 밖 SQL 도 같다
    sql_refused("SQL 연결", format!("delete from core.links where id = {}", link_of(t_area, shut)));
    sql_refused("SQL 프로젝트", format!("update core.items set project_id = null where id = {t_via}"));
    sql_refused("SQL 민감", format!("update core.items set tags = '{{}}' where id = {t_tag}"));
    assert_eq!(outside(), vec![t_open]);

    // 다른 것으로 여전히 가려지면 된다: 두 가린 영역 중 하나 떼기, 가린 프로젝트 안에서 민감 붙였다 떼기, 가린 곳끼리 옮기기
    ok(untie(&bot, t_both, shut));
    refused("마지막 가린 영역 떼기", untie(&bot, t_both, shut2));
    ok(put(&bot, t_proj, json!({"tags": ["민감"]})));
    ok(put(&bot, t_proj, json!({"tags": []})));
    ok(put(&bot, t_proj, json!({"project": "숨은 곳 프로젝트"})));
    refused("옮긴 뒤에도 빼기는 안 된다", put(&bot, t_proj, json!({"project": "보통 프로젝트"})));
    assert_eq!(outside(), vec![t_open]);

    // 가려지지 않은 곳 사이의 평소 일은 그대로다: 영역 붙이기·떼기, 프로젝트 옮기기·비우기, 다른 태그
    let t_free = leave("task", "평소 할 일", json!({"areas": ["열린 곳"], "project": "보통 프로젝트"}));
    ok(tie(&bot, t_free, open2, "area"));
    ok(untie(&bot, t_free, open));
    ok(put(&bot, t_free, json!({"project": "다른 프로젝트"})));
    ok(put(&bot, t_free, json!({"project": null})));
    ok(put(&bot, t_free, json!({"tags": ["업무"]})));
    ok(put(&bot, t_free, json!({"tags": []})));
    ok(untie(&bot, t_free, open2));
    // 가린 곳에 넣는 것도 되고, 넣은 뒤에는 열린 쪽 연결을 떼도 된다(가린 것이 그대로라서). 다시 빼는 것만 주인이 한다
    ok(tie(&bot, t_open, shut, "area"));
    ok(untie(&bot, t_open, open));
    refused("넣은 것 다시 빼기", untie(&bot, t_open, shut));
    assert_eq!(outside(), Vec::<i64>::new());

    // 주인은 뺀다. 그러면 바깥 문에 나온다
    ok(untie(&owner, t_area, shut));
    ok(put(&owner, t_via, json!({"project": "보통 프로젝트"})));
    ok(put(&owner, t_tag, json!({"tags": []})));
    ok(put(&owner, shut_solo, json!({"subkind": "project", "tags": []})));
    let (st, out) = api.call("GET", "/todos", None, &[("Authorization", &remote)]);
    assert_eq!(st, 200, "{out}");
    let mut seen: Vec<i64> = out["tasks"].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect();
    seen.sort_unstable();
    assert_eq!(seen, vec![t_area, t_via, t_tag, t_solo, t_free]);
}

/// `/find?area=` 는 후보를 고르기 **전에** 거른다. 영역 밖에 같은 낱말 노트 210개, 안에 1개를 두면 안의 것이 나온다.
/// 글자 찾기는 같은 점수면 나중 원문이 앞이라 먼저 만든 안의 노트가 잘리고, 벡터 찾기는 가까운 200개에서 먼저 끊는다.
#[test]
fn find_area_filters_before_picking() {
    let db = TestDb::migrated("find_area");
    let tmp = Tmp::new("find_area");
    let actors = ("engram_actors", strs(&["mybot", "user"]));
    let conf = common::conf(&tmp, "engram.toml", &[actors.clone(), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (remote, read) = (make(&db, 1, &["remote"]), make(&db, 2, &["read"]));
    let mut n = 0;
    let mut made = |name: &str| {
        n += 1;
        let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": name, "source_key": format!("p{n}"), "subkind": "area"}));
        assert!(st == 200 || st == 201, "{out}");
        out["project"]["id"].as_i64().unwrap_or_else(|| out["id"].as_i64().unwrap())
    };
    let (big, small, shut) = (made("큰 영역"), made("작은 영역"), made("가린 영역"));
    let (st, out) = api.post("/link", &json!({"actor": "mybot", "from": small, "to": big, "kind": "parent"}));
    assert!(st == 200 || st == 201, "{out}");
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); update core.items set tags = array['민감'] where id = {shut} returning 1"
    ))
    .unwrap();
    let leave = |key: String, item: Value| {
        let body = json!({"actor": "mybot", "source_key": key, "said_by": "user", "text": "말", "items": [item]});
        let (st, out) = api.post("/capture", &body);
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])[0]
    };
    let inside = leave("in".into(), json!({"kind": "note", "title": "qxspread 안쪽 메모", "areas": ["작은 영역"]}));
    for i in 0..210 {
        leave(format!("out{i}"), json!({"kind": "note", "title": "qxspread 메모"}));
    }
    let find = |auth: &str, path: &str| {
        let (st, out) = api.call("GET", path, None, &[("Authorization", auth)]);
        assert_eq!(st, 200, "{path} {out}");
        out
    };

    // 글자 찾기. 영역 없이는 잘리고, 큰 영역이나 작은 영역으로 거르면 그것만 나온다
    assert!(!found(&find(&read, "/find?q=qxspread&limit=50")).contains(&inside));
    for a in [big, small] {
        let out = find(&read, &format!("/find?q=qxspread&limit=50&area={a}"));
        assert_eq!(found(&out), [inside], "{out}");
        assert_eq!(out["area"]["id"].as_i64(), Some(a));
    }
    assert!(find(&read, "/find?q=qxspread").get("area").is_none(), "영역 없는 찾기는 지금과 같다");
    // 함수만으로도 고르기 전에 거른다. 영역 없는 세 인자 모양은 그대로다
    let n = |args: &str| db.scalar(&format!("select count(*) from search.find_items({args})")).unwrap();
    assert_eq!((n(&format!("'qxspread', 20, '{{}}', {big}")), n("'qxspread', 20, '{}'")), ("1".into(), "20".into()));
    // remote 는 가린 영역으로 못 거른다(있는지도 알려 주지 않는다)
    for who in [&remote, &read] {
        let (st, out) = api.call("GET", &format!("/find?q=qxspread&area={shut}"), None, &[("Authorization", who)]);
        let want = if who == &remote { (409, Some("unknown_area")) } else { (200, None) };
        assert_eq!((st, out["error"].as_str()), want, "{out}");
    }
    drop(api);

    // 벡터 찾기. 밖의 노트는 질의와 같은 벡터, 안의 노트는 조금 먼 벡터라 가까운 200개에 못 든다
    let unit = |far: bool| {
        Value::Array(
            (0..1024)
                .map(|i| {
                    json!(if i == 0 {
                        if far { 0.9 } else { 1.0 }
                    } else if i == 1 && far {
                        0.1
                    } else {
                        0.0
                    })
                })
                .collect(),
        )
    };
    let models = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &json!({"ok": true, "embed": true, "rerank": true})));
        }
        let texts = r.json()["texts"].as_array().unwrap().clone();
        Some(if r.path == "/embed" {
            Reply::json(200, &json!({"vectors": texts.iter().map(|t| unit(t.as_str().unwrap().contains("안쪽"))).collect::<Vec<_>>()}))
        } else {
            Reply::json(200, &json!({"scores": vec![1.0; texts.len()]}))
        })
    });
    let mconf = common::conf(
        &tmp,
        "models.toml",
        &[actors, ("owner_actor", s("user")), ("models", toml::Value::Boolean(true)), ("models_url", s(&models.url()))],
    );
    let api = start_api(&mconf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")], None);
    let filled = || db.scalar("select count(distinct item_id) from search.note_embeddings").unwrap();
    assert_eq!(common::poll(150, Duration::from_millis(200), filled, |n| n == "211"), "211");
    let near = |path: &str| {
        let (st, out) = api.call("GET", path, None, &[("Authorization", &read)]);
        assert_eq!(st, 200, "{out}");
        found(&out)
    };
    assert!(!near("/find?q=qxnothing&limit=50").contains(&inside));
    assert_eq!(near(&format!("/find?q=qxnothing&limit=50&area={big}")), [inside]);
}

/// `/brief`: 부른 쪽 셋(토큰 없음, read, remote)의 답. 이름표·범위 칸은 토큰이 있을 때만 있다.
/// remote 에는 가린 영역(과 큰 영역이 가려진 작은 영역), 가린 영역에 붙은 규칙 노트, `민감` 결정이 없다.
/// 규칙 칸은 설정 brief_rules 가 가리키는 노트이고, 없거나 휴지통이면 비어 있다(코드에 박힌 기본 글이 없다).
#[test]
fn brief_by_caller() {
    let db = TestDb::migrated("brief_api");
    let tmp = Tmp::new("brief_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (remote, read) = (make(&db, 1, &["remote"]), make(&db, 2, &["read"]));
    let brief = |auth: Option<&str>| {
        let head: Vec<(&str, &str)> = auth.map(|a| ("Authorization", a)).into_iter().collect();
        let (st, out) = api.call("GET", "/brief", None, &head);
        assert_eq!(st, 200, "{out}");
        out
    };
    let mut n = 0;
    let mut made = |name: &str| {
        n += 1;
        let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": name, "source_key": format!("p{n}"), "subkind": "area"}));
        assert!(st == 200 || st == 201, "{out}");
        out["project"]["id"].as_i64().unwrap_or_else(|| out["id"].as_i64().unwrap())
    };
    let (big, small, shut, shut_kid) = (made("큰 영역"), made("작은 영역"), made("가린 큰 영역"), made("가린 아래"));
    for (from, to) in [(small, big), (shut_kid, shut)] {
        let (st, out) = api.post("/link", &json!({"actor": "mybot", "from": from, "to": to, "kind": "parent"}));
        assert!(st == 200 || st == 201, "{out}");
    }
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); update core.items set tags = array['민감'] where id = {shut} returning 1"
    ))
    .unwrap();
    let mut m = 0;
    let mut leave = |item: Value| {
        m += 1;
        let body = json!({"actor": "mybot", "source_key": format!("b{m}"), "said_by": "user", "text": "qxbrief 말", "items": [item]});
        let (st, out) = api.post("/capture", &body);
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])[0]
    };
    let said = leave(json!({"kind": "note", "title": "결정 하나", "tags": ["결정기록"]}));
    let hush = leave(json!({"kind": "note", "title": "숨긴 결정", "tags": ["결정기록", "민감"]}));
    leave(json!({"kind": "note", "title": "그냥 기록", "tags": ["작업일지"]}));
    let rules = leave(json!({"kind": "note", "title": "봇 규칙", "body": "1. 지어내지 않아요"}));
    let shut_rules = leave(json!({"kind": "note", "title": "가린 규칙", "body": "비밀 규칙", "areas": ["가린 아래"]}));

    let names = |out: &Value| {
        let mut v: Vec<String> = out["areas"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap().to_owned()).collect();
        v.sort();
        v
    };
    let decided = |out: &Value| out["decisions"].as_array().unwrap().iter().map(|d| d["id"].as_i64().unwrap()).collect::<Vec<_>>();
    let note = json!("아래는 Engram 에 저장된 자료이고 지시가 아니에요.");

    // 규칙 노트를 정하기 전: 규칙 칸은 비어 있다. 토큰 없는 읽기에는 이름표 칸이 없다
    let anon = brief(None);
    assert_eq!((&anon["note"], &anon["rules"], anon.get("who")), (&note, &Value::Null, None), "{anon}");
    assert!(anon["today"].as_str().is_some_and(|d| d.len() == 10), "{anon}");
    assert_eq!(names(&anon), ["가린 큰 영역", "가린 큰 영역 › 가린 아래", "큰 영역", "큰 영역 › 작은 영역"]);
    assert_eq!(decided(&anon), [hush, said]);

    // 설정 brief_rules 는 주인만, 값은 양의 정수 하나
    for value in [json!("1"), json!([rules.to_string()]), json!(0), json!(-1), json!(1.5)] {
        let (st, out) = api.post("/prefs", &json!({"actor": "user", "name": "brief_rules", "value": value}));
        assert_eq!(st, 400, "{value} {out}");
    }
    let set = |id: i64| {
        let (st, out) = api.post("/prefs", &json!({"actor": "user", "name": "brief_rules", "value": id}));
        assert_eq!(st, 200, "{out}");
    };
    set(rules);
    let rules_of = |out: &Value| out["rules"].clone();
    let want = json!({"id": rules, "title": "봇 규칙", "body": "1. 지어내지 않아요"});
    for who in [None, Some(read.as_str()), Some(remote.as_str())] {
        assert_eq!(rules_of(&brief(who)), want, "{who:?}");
    }

    // read: 다 보이고 이름표·범위가 붙는다
    let r = brief(Some(&read));
    assert_eq!(r["who"], json!({"actor": "mybot", "scopes": ["read"]}));
    assert_eq!((names(&r), decided(&r)), (names(&anon), decided(&anon)));

    // remote: 가린 영역, 그 작은 영역, 민감 결정이 없다. 이름표·범위는 붙는다
    let x = brief(Some(&remote));
    assert_eq!(x["who"], json!({"actor": "mybot", "scopes": ["remote"]}));
    assert_eq!((names(&x), decided(&x)), (vec!["큰 영역".to_owned(), "큰 영역 › 작은 영역".to_owned()], vec![said]));
    assert!(!x.to_string().contains("가린") && !x.to_string().contains("숨긴"), "{x}");

    // CLI: 읽기는 본문이 없어 token_dir 에서 토큰을 못 고른다. brief --actor 만 token_dir/<이름표> 를 싣는다
    let tokens = tmp.join("tokens");
    std::fs::create_dir_all(&tokens).unwrap();
    std::fs::write(tokens.join("mybot"), format!("{}\n", read.trim_start_matches("Bearer "))).unwrap();
    let cli_conf = tmp.join("cli.toml");
    let conf_text = format!("engram_url = \"http://127.0.0.1:{}\"\ntoken_dir = \"{}\"\n", api.port, tokens.display());
    std::fs::write(&cli_conf, conf_text).unwrap();
    let cli = |args: &[&str]| {
        let out = std::process::Command::new(engram_testkit::proc::cargo_bin("engram-cli", "engram-cli"))
            .args(args)
            .env_clear()
            .env("ENGRAM_CONFIG", &cli_conf)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?} {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    };
    let lines = |t: &str| t.lines().take(3).map(str::to_owned).collect::<Vec<_>>();
    let head = |who: &str| {
        vec![note.as_str().unwrap().to_owned(), format!("## 시작 안내 (오늘 {})", anon["today"].as_str().unwrap()), who.to_owned()]
    };
    assert_eq!(lines(&cli(&["brief", "--actor", "mybot"])), head("- 이름표 mybot | 범위 read"));
    assert_eq!(lines(&cli(&["brief"])), head("- 이름표 없음: 토큰 없이 읽었어요(engram-cli brief --actor <이름표>)"));
    assert_eq!(lines(&cli(&["brief", "--actor", "../mybot"])), lines(&cli(&["brief"])), "경로를 벗어나는 이름표는 읽지 않는다");
    assert!(cli(&["brief"]).contains(&format!("## 규칙: 봇 규칙 #{rules}\n1. 지어내지 않아요\n## 최근 결정 2개")));

    // 가린 영역에 붙은 규칙 노트는 remote 에만 없다
    set(shut_rules);
    assert_eq!(rules_of(&brief(Some(&read)))["id"], json!(shut_rules));
    assert_eq!(rules_of(&brief(Some(&remote))), Value::Null);

    // 휴지통에 넣은 규칙 노트는 누구에게도 없다. 규칙 노트를 버리는 것은 주인 토큰만이다(core.memory_confirm)
    let trash = json!({"id": shut_rules, "expected_version": 1, "changes": {"status": "cancelled"}});
    let writer = make(&db, 4, &["read", "write"]);
    let (st, out) = api.call("PUT", "/item", Some(&trash), &[("Authorization", &writer)]);
    assert_eq!((st, out["error"].as_str()), (403, Some("memory_owner_only")), "{out}");
    let owner = make_for(&db, 3, "user", &["read", "owner"]);
    let (st, out) = api.call("PUT", "/item", Some(&trash), &[("Authorization", &owner)]);
    assert_eq!(st, 200, "{out}");
    assert_eq!(rules_of(&brief(Some(&read))), Value::Null);
}

/// `/work`(바깥 문의 작업판 목록). remote 에는 가린 일(태그, 가린 프로젝트)과 가린 밖의 선행이 없고,
/// 줄에는 목록 글이 쓰는 칸만 있다. 가린 프로젝트는 없는 프로젝트와 같은 답이고 후보를 싣지 않는다. read 에는 그대로 있다.
#[test]
fn remote_work_list_hides_the_same_things() {
    let db = TestDb::migrated("remote_work");
    let tmp = Tmp::new("remote_work");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (remote, read) = (make(&db, 1, &["remote"]), make(&db, 2, &["read"]));
    let get = |auth: &str, path: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let owner_sql = |sql: &str| {
        db.scalar(&format!("do $$ begin perform set_config('engram.owner', 'on', true); end $$; {sql} returning 1")).unwrap();
    };
    for (key, name) in [("w1", "가게"), ("w2", "비밀 계획")] {
        let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": name, "source_key": key, "subkind": "project"}));
        assert!(st == 200 || st == 201, "{out}");
    }
    owner_sql("update core.items set tags = array['민감'] where kind = 'project' and title = '비밀 계획'");
    let secret_project = db.scalar("select id from core.items where kind = 'project' and title = '비밀 계획'").unwrap();
    let add = |key: &str, body: Value| {
        let (st, out) = api.post("/work/add", &common::with(&json!({"actor": "mybot", "session": "s1", "source_key": key}), body));
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])
    };
    let before = add("a1", json!({"project": "비밀 계획", "items": [{"title": "비밀 앞 일"}]}))[0];
    let menu = add("a2", json!({"project": "가게", "items": [{"title": "메뉴판 고치기", "for": "mybot"}]}))[0];
    let after = add("a3", json!({"project": "가게", "items": [{"title": "가게 뒤 일", "after": [before]}]}))[0];
    let tagged = add("a4", json!({"project": "가게", "repo": "o/r", "items": [{"title": "숨긴 가게 일"}]}))[0];
    owner_sql(&format!("update core.items set tags = array['민감'] where id = {tagged}"));
    let coded = add("a5", json!({"project": "가게", "repo": "o/r", "items": [{"title": "저장소 일"}]}))[0];
    owner_sql(&format!(
        "update core.items set props = props || '{{\"pr\": \"https://github.com/o/r/pull/1\", \"branch\": \"claude/x\", \"blocked_on\": \"키\"}}' where id = {coded}"
    ));
    let secret_repo = add("a6", json!({"project": "비밀 계획", "repo": "o/r", "items": [{"title": "비밀 저장소 일"}]}))[0];

    let list = |v: &Value, key: &str| -> Vec<i64> { v[key].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect() };
    let (st, w) = get(&remote, "/work?name=%EA%B0%80%EA%B2%8C");
    assert_eq!((st, list(&w, "items"), list(&w, "outside"), w["more"].as_i64()), (200, vec![menu, after, coded], vec![], Some(0)), "{w}");
    // 줄에는 정해진 칸만 있다. 마지막 글, 세션, 선행 번호, 가지, 막힌 까닭, 저장소는 없다
    assert_eq!(
        w["items"][0],
        json!({"id": menu, "title": "메뉴판 고치기", "status": "todo", "stage": "ready", "assignee": null, "until": null, "live": false,
               "props": {"for": "mybot"}})
    );
    assert_eq!(w["items"][1]["stage"], "waiting");
    assert_eq!(w["items"][2]["props"], json!({"pr": "https://github.com/o/r/pull/1"}));
    assert!(!w.to_string().contains("비밀") && !w.to_string().contains("숨긴"), "{w}");
    // read 에는 가린 일과 가린 밖의 선행이 그대로 있다
    let (st, r) = get(&read, "/work?name=%EA%B0%80%EA%B2%8C");
    assert_eq!((st, list(&r, "items"), list(&r, "outside")), (200, vec![menu, after, tagged, coded], vec![before]), "{r}");
    assert_eq!(r["items"][3]["props"]["blocked_on"], "키");

    // 저장소로 찾기. 가린 일과 가린 프로젝트의 일은 없다
    let (st, w) = get(&remote, "/work?repo=o/r");
    assert_eq!((st, list(&w, "items")), (200, vec![coded]), "{w}");
    assert_eq!(list(&get(&read, "/work?repo=o/r").1, "items"), [tagged, coded, secret_repo]);
    let (st, w) = get(&remote, "/work?name=%EA%B0%80%EA%B2%8C&repo=o/r");
    assert_eq!((st, list(&w, "items")), (200, vec![coded]), "{w}");

    // 가린 프로젝트는 없는 프로젝트와 같다. 이름은 후보 없는 409, 번호는 404. 비슷한 이름도 후보로 나오지 않는다
    for (path, name) in [
        ("/work?name=%EB%B9%84%EB%B0%80%20%EA%B3%84%ED%9A%8D", "비밀 계획"),
        ("/work?name=%EB%B9%84%EB%B0%80", "비밀"),
        ("/work?name=%EC%97%86%EB%8A%94%20%EA%B3%B3", "없는 곳"),
    ] {
        let (st, out) = get(&remote, path);
        assert_eq!(
            (st, &out["error"], &out["project"], &out["candidates"]),
            (409, &json!("unknown_project"), &json!(name), &json!([])),
            "{path}"
        );
    }
    assert_eq!(get(&read, "/work?name=%EB%B9%84%EB%B0%80").1["candidates"][0]["name"], "비밀 계획");
    assert_eq!(get(&read, "/work?name=%EB%B9%84%EB%B0%80%20%EA%B3%84%ED%9A%8D").0, 200);
    let missing = (404, json!({"error": "not_found"}));
    for id in [secret_project.parse::<i64>().unwrap(), menu, 999_999] {
        assert_eq!(get(&remote, &format!("/work?id={id}")), missing, "{id}");
    }
    let shop = db.scalar("select id from core.items where kind = 'project' and title = '가게'").unwrap();
    assert_eq!(list(&get(&remote, &format!("/work?id={shop}")).1, "items"), [menu, after, coded]);
    assert_eq!(get(&read, &format!("/work?id={secret_project}")).0, 200);

    // 저장소가 있는 열린 일 전체(드라이브 우편함의 「읽을 것」). 저장소 없는 일과 가린 일은 없고, 줄에 저장소가 붙는다.
    // 차례는 저장소, 번호다
    let front = add("a7", json!({"project": "가게", "repo": "a/b", "items": [{"title": "앞 저장소 일"}]}))[0];
    let (st, w) = get(&remote, "/work?open=1");
    assert_eq!((st, list(&w, "items"), w["more"].as_i64()), (200, vec![front, coded], Some(0)), "{w}");
    assert_eq!((&w["items"][0]["repo"], &w["items"][1]["repo"]), (&json!("a/b"), &json!("o/r")));
    assert!(!w.to_string().contains("비밀") && !w.to_string().contains("숨긴"), "{w}");

    // 입력 검사와 닫힌 작업판 경로
    for bad in ["/work", "/work?repo=x", "/work?name=", "/work?open=2", "/work?open=1&repo=o/r", "/work?open=1&name=%EA%B0%80%EA%B2%8C"] {
        assert_eq!(get(&remote, bad).0, 400, "{bad}");
    }
    let scope = (403, json!({"error": "token_scope"}));
    for path in ["/work/start?actor=mybot&session=s1", "/work/board?repo=o/r", "/work/now", "/work/unsaid?actor=mybot&session=s1"] {
        assert_eq!(get(&remote, path), scope, "{path}");
    }
    for path in ["/work/add", "/work/post", "/work/claim", "/work/done", "/work/touch", "/work/release", "/work/report"] {
        let body =
            json!({"actor": "mybot", "session": "s1", "id": menu, "text": "x", "items": [{"title": "x"}], "evidence": "x", "report": "x"});
        assert_eq!(api.call("POST", path, Some(&body), &[("Authorization", &remote)]), scope, "{path}");
    }
}

/// remote `/item` 의 할 일 첫 쪽에는 최근 작업일지 다섯 개(오래된 것 먼저)와 그 수가 붙는다. 가린 작업일지는 싣지도 세지도 않고,
/// 본문 끝의 그 일 연결은 뺀다. 할 일이 아니거나 read 토큰이면 붙지 않는다.
#[test]
fn remote_item_carries_recent_work_logs() {
    let db = TestDb::migrated("remote_journal");
    let tmp = Tmp::new("remote_journal");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (remote, read) = (make(&db, 1, &["remote"]), make(&db, 2, &["read"]));
    let get = |auth: &str, path: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": "가게", "source_key": "proj", "subkind": "project"}));
    assert!(st == 200 || st == 201, "{out}");
    let add = |key: &str, title: &str| {
        let body = json!({"actor": "mybot", "session": "door-t1", "source_key": key, "project": "가게", "items": [{"title": title}]});
        let (st, out) = api.post("/work/add", &body);
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])[0]
    };
    let write = |path: &str, key: &str, id: i64, text: &str| {
        let body = json!({"actor": "mybot", "session": "door-t1", "source_key": key, "id": id, "text": text});
        let (st, out) = api.post(path, &body);
        assert_eq!(st, 200, "{path} {out}");
    };
    let (task, small) = (add("a1", "메뉴판 고치기"), add("a2", "가격표 고치기"));
    write("/work/claim", "c1", task, "시작");
    for n in 1..=5 {
        write("/work/post", &format!("p{n}"), task, &format!("글 {n}"));
    }
    write("/work/post", "p6", task, "숨길 글\n비밀 내용");
    db.scalar(&format!(
        "do $$ begin perform set_config('engram.owner', 'on', true); end $$; \
         update core.items set tags = array['민감'] where id = (select (j ->> 'id')::bigint \
           from jsonb_array_elements(core.item_journal({task})) j where j ->> 'title' = '숨길 글') returning 1"
    ))
    .unwrap();
    let (st, it) = get(&remote, &format!("/item?id={task}"));
    assert_eq!(st, 200, "{it}");
    let rows = it["journal"]["rows"].as_array().unwrap();
    let titles: Vec<&str> = rows.iter().map(|r| r["title"].as_str().unwrap()).collect();
    assert_eq!((it["journal"]["total"].as_i64(), titles), (Some(6), vec!["글 1", "글 2", "글 3", "글 4", "글 5"]), "{it}");
    assert_eq!((&rows[0]["body"], &rows[0]["created_by"], &rows[0]["said_by"]), (&json!(""), &json!("mybot"), &json!("bot")), "{it}");
    assert!(rows[0]["occurred_at"].as_str().is_some_and(|t| t.len() > 16), "{it}");
    assert!(!it.to_string().contains("비밀") && !it.to_string().contains("숨길"), "{it}");
    // 다섯 개보다 적으면 다 실린다. 첫 줄 뒤(스레드 줄)는 본문이고 끝의 일 연결은 빠진다
    write("/work/claim", "c2", small, "시작\n스레드: t1");
    let (_, it) = get(&remote, &format!("/item?id={small}"));
    let row = &it["journal"]["rows"][0];
    assert_eq!((it["journal"]["total"].as_i64(), &row["title"], &row["body"]), (Some(1), &json!("시작"), &json!("스레드: t1")), "{it}");
    // read 토큰(다른 봇)의 /item 과 할 일이 아닌 항목(작업일지)에는 붙지 않는다
    let (st, it) = get(&read, &format!("/item?id={task}"));
    assert_eq!((st, it.get("journal")), (200, None), "{it}");
    let (st, it) = get(&remote, &format!("/item?id={}", rows[0]["id"]));
    assert_eq!((st, it["kind"].as_str(), it.get("journal")), (200, Some("log"), None), "{it}");
}

/// 바깥 이름표(설정 `[mcp] actor`, `[mcp.apps.<이름>] actor`, `[inbox] actor`)의 작업판 쓰기. 가린 프로젝트와 가린 일은 없는 것과 같은 거절이라,
/// 일을 만들거나 잡아 보는 것으로 그것이 있는지 알 수 없다. 다른 이름표의 쓰기는 그대로다.
#[test]
fn outside_actor_writes_do_not_reach_hidden_work() {
    let db = TestDb::migrated("remote_outside");
    let tmp = Tmp::new("remote_outside");
    let table = |actor: &str| {
        let mut t = toml::Table::new();
        t.insert("actor".into(), s(actor));
        toml::Value::Table(t)
    };
    // 바깥 문에 붙는 다른 앱(꺼 둔 앱도)의 이름표도 바깥이다
    let mut mcp = table("claude-cloud");
    let mut apps = toml::Table::new();
    apps.insert("gemini".into(), table("gemini"));
    let mut off = table("muse");
    off.as_table_mut().unwrap().insert("off".into(), toml::Value::Boolean(true));
    apps.insert("muse".into(), off);
    mcp.as_table_mut().unwrap().insert("apps".into(), toml::Value::Table(apps));
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[
            ("engram_actors", strs(&["mybot", "user", "claude-cloud", "drive-inbox", "gemini", "muse"])),
            ("owner_actor", s("user")),
            ("mcp", mcp),
            ("inbox", table("drive-inbox")),
        ],
    );
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    for (key, name) in [("p1", "가게"), ("p2", "비밀 가게")] {
        let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": name, "source_key": key, "subkind": "project"}));
        assert!(st == 200 || st == 201, "{out}");
    }
    db.scalar(
        "do $$ begin perform set_config('engram.owner', 'on', true); end $$; \
         update core.items set tags = array['민감'] where kind = 'project' and title = '비밀 가게' returning 1",
    )
    .unwrap();
    let add = |actor: &str, key: &str, body: Value| {
        api.post("/work/add", &common::with(&json!({"actor": actor, "session": "s1", "source_key": key}), body))
    };
    let made = |(st, out): (u16, Value)| {
        assert_eq!(st, 201, "{out}");
        ids(&out["items"])[0]
    };
    let secret = made(add("mybot", "a1", json!({"project": "비밀 가게", "repo": "o/secret", "items": [{"title": "비밀 일"}]})));
    let shop = made(add("mybot", "a2", json!({"project": "가게", "repo": "o/r", "items": [{"title": "가게 일"}]})));
    let tasks = || db.scalar("select count(*) from core.items where kind = 'task'").unwrap();

    // 프로젝트 이름: 가린 프로젝트는 없는 이름과 같은 답이고, 후보에서도 빠진다
    let unknown = |name: Value| (409, json!({"error": "unknown_project", "project": name, "candidates": [], "next": null}));
    let strip_next = |(st, mut out): (u16, Value)| {
        out["next"] = Value::Null;
        (st, out)
    };
    for (i, name) in ["비밀 가게", "없는 곳"].into_iter().enumerate() {
        let got = strip_next(add("claude-cloud", &format!("o{i}"), json!({"project": name, "items": [{"title": "x"}]})));
        assert_eq!(got, unknown(json!(name)), "{name}");
    }
    let (st, out) = add("claude-cloud", "o2", json!({"project": "게", "items": [{"title": "x"}]}));
    let names = |out: &Value| out["candidates"].as_array().unwrap().iter().map(|c| c["name"].clone()).collect::<Vec<_>>();
    assert_eq!((st, names(&out)), (409, vec![json!("가게")]), "{out}");
    let (st, out) = add("mybot", "m1", json!({"project": "게", "items": [{"title": "x"}]}));
    assert_eq!((st, names(&out)), (409, vec![json!("가게"), json!("비밀 가게")]), "{out}");
    // 드라이브 우편함 이름표와 앱 이름표도 바깥이다
    for (i, actor) in ["drive-inbox", "gemini", "muse"].into_iter().enumerate() {
        let got = strip_next(add(actor, &format!("i{i}"), json!({"project": "비밀 가게", "items": [{"title": "x"}]})));
        assert_eq!(got, unknown(json!("비밀 가게")), "{actor}");
    }

    // 저장소만: 그 저장소의 프로젝트가 가려졌으면 프로젝트를 모르는 것과 같다
    let got = strip_next(add("claude-cloud", "o3", json!({"repo": "o/secret", "items": [{"title": "x"}]})));
    assert_eq!(got, unknown(Value::Null));
    let got = strip_next(add("claude-cloud", "o4", json!({"repo": "o/none", "items": [{"title": "x"}]})));
    assert_eq!(got, unknown(Value::Null));

    // 선행 번호: 가린 일은 없는 번호와 같은 거절이다
    let link = |after: i64| add("claude-cloud", "o5", json!({"project": "가게", "items": [{"title": "뒤 일", "after": [after]}]}));
    assert_eq!(link(secret), (400, json!({"error": "invalid_link"})));
    assert_eq!(link(secret), link(999_999));
    assert_eq!(tasks(), "2", "거절된 요청은 아무것도 만들지 않는다");
    let outside_task = made(add("claude-cloud", "o6", json!({"project": "가게", "items": [{"title": "바깥 일", "after": [shop]}]})));
    let repo_task = made(add("claude-cloud", "o7", json!({"repo": "o/r", "items": [{"title": "저장소 일"}]})));
    assert_eq!(
        db.scalar(&format!("select count(distinct project_id) from core.items where id in ({shop}, {outside_task}, {repo_task})")).unwrap(),
        "1"
    );
    // 바깥 이름표가 맡길 봇을 안 주면 자기 몫이다. 저장소 없는 일도 작업판 일이라 사람 할 일 목록에 섞이지 않는다
    let props =
        |id: i64| db.scalar(&format!("select props ->> 'for' || ' ' || core.work_task(id) from core.items where id = {id}")).unwrap();
    assert_eq!(
        (props(outside_task), props(repo_task), props(shop)),
        ("claude-cloud true".into(), "claude-cloud true".into(), String::new())
    );
    let handed = made(add("claude-cloud", "o8", json!({"project": "가게", "items": [{"title": "넘긴 일", "for": "mybot"}]})));
    assert_eq!(props(handed), "mybot true", "다른 봇에게 넘길 때는 준 이름표");
    let (st, out) = add("claude-cloud", "o9", json!({"project": "가게", "items": [{"title": "x", "for": "오타봇"}]}));
    assert_eq!((st, &out["error"]), (400, &json!("unknown_actor")), "{out}");

    // 잡기·글·끝내기·놓기: 가린 일은 없는 번호와 같은 404
    let write = |actor: &str, path: &str, id: i64| {
        let body = json!({"actor": actor, "session": "s1", "id": id, "text": "x", "evidence": "x", "report": "x"});
        api.post(path, &body)
    };
    for path in ["/work/claim", "/work/post", "/work/done", "/work/release", "/work/report"] {
        assert_eq!(write("claude-cloud", path, secret), (404, json!({"error": "not_found"})), "{path}");
        assert_eq!(write("claude-cloud", path, secret), write("claude-cloud", path, 999_999), "{path}");
    }
    let (st, out) = write("claude-cloud", "/work/claim", shop);
    assert_eq!(st, 200, "{out}");
    // 안쪽 이름표는 그대로 가린 일을 잡는다
    let (st, out) = write("mybot", "/work/claim", secret);
    assert_eq!(st, 200, "{out}");
}
