//! PM 연결(마이그레이션 130). PM 토큰(범위 pm)은 GET /pm/projects·/pm/project·/pm/timeline 과 POST /pm/record 만 되고, 연결이 열려 있을 때만 답한다.
//! 처음엔 닫혀 있고(404 connection_off), 다른 길은 403 token_scope 다. 가린 프로젝트와 할 일은 없는 것처럼 빠진다.
//! 확정한 점검은 작업일지 한 줄로 남고 같은 열쇠는 한 번만 든다. 답의 모양은 `engram-link` 의 `contract/pm/` 예시와 견준다.
//! 예시 자료는 지어낸 것이다.
#![cfg(feature = "pm")]

mod common;

use std::sync::{Arc, Mutex};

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

fn conf_with(tmp: &Tmp, name: &str, modules: Option<&[&str]>) -> std::path::PathBuf {
    let mut over = vec![
        ("engram_actors", strs(&["mybot", "user", "pm"])),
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

fn example(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../engram-link/contract/pm").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap_or_else(|| panic!("객체가 아님 {v}")).keys().cloned().collect();
    k.sort();
    k
}

fn titles(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap()).collect()
}

#[test]
fn pm_reads_narrowly_and_leaves_one_line_while_the_owner_keeps_it_open() {
    let db = TestDb::migrated("pm_api");
    let tmp = Tmp::new("pm_api");
    let conf = conf_with(&tmp, "engram.toml", None);
    let host = base().primary_host().to_owned();
    let env = [("ENGRAM_SELF_HOST", host.as_str())];
    let api = start_api(&conf, &db.name, &env, None);
    let pm = make(&db, 1, "pm", &["pm"]);
    let owner = make(&db, 2, "user", &["read", "owner"]);
    let writer = make(&db, 3, "mybot", &["read", "write"]);
    // 잘못 섞어 만든 토큰도 pm 으로만 다룬다
    let mixed = make(&db, 4, "mybot", &["read", "write", "pm"]);
    let call =
        |method: &str, path: &str, body: Option<Value>, auth: &str| api.call(method, path, body.as_ref(), &[("Authorization", auth)]);
    let told = |(st, out): (u16, Value)| (st, out["error"].as_str().unwrap_or("").to_owned());
    let day = |n: i64| db.scalar(&format!("select (now() at time zone core.tz())::date + ({n})")).unwrap();

    let project = |name: &str, subkind: &str| {
        let (st, out) = call("POST", "/project", Some(json!({"name": name, "source_key": name, "subkind": subkind})), &owner);
        assert!(st == 200 || st == 201, "{out}");
        db.scalar(&format!("select id from core.items where title = '{name}' and kind = 'project'")).unwrap().parse::<i64>().unwrap()
    };
    let (garden, quiet, secret, area) =
        (project("정원 앱", "project"), project("빈 프로젝트", "project"), project("가린 프로젝트", "project"), project("집", "area"));
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); update core.items set tags = tags || array['민감'] where id = {secret} returning 1"
    ))
    .unwrap();
    let mut n = 0;
    let mut add = |auth: &str, said_by: &str, it: Value| {
        n += 1;
        let mut body = json!({"source_key": format!("t{n}"), "said_by": said_by, "text": "qxbody", "items": [it]});
        if n == 2 {
            // 둘째 것(오래전에 끝낸 일)만 20일 전에 남긴 것이다
            body["occurred_at"] = json!(format!("{}T12:00:00+09:00", day(-20)));
        }
        let (st, out) = call("POST", "/capture", Some(body), auth);
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let mut task = |title: &str, project: i64, status: &str, day: Option<String>, tags: &[&str]| {
        add(
            &owner,
            "user",
            json!({"kind": "task", "title": title, "body": "qxbody", "project_id": project, "status": status, "day": day, "tags": tags}),
        )
    };
    task("끝낸 일", garden, "done", None, &[]);
    task("오래전에 끝낸 일", garden, "done", None, &[]);
    task("막힌 일", garden, "blocked", None, &[]);
    task("지난 일", garden, "todo", Some(day(-2)), &[]);
    task("내일 할 일", garden, "todo", Some(day(1)), &[]);
    task("먼 일", garden, "todo", Some(day(30)), &[]);
    task("가린 일", garden, "todo", Some(day(-1)), &["민감"]);
    task("가린 프로젝트의 일", secret, "todo", None, &[]);
    add(&owner, "user", json!({"kind": "log", "title": "사람이 쓴 일지", "project_id": garden}));
    add(&writer, "bot", json!({"kind": "log", "title": "봇이 쓴 일지", "project_id": garden}));

    let record = |auth: &str, over: Value| {
        let mut body = json!({"source_key": "check:7:v1", "project": garden, "kind": "check", "at": "2026-12-01T17:30:00+09:00",
                              "title": "주간 점검 | 주의 | 지도 열쇠를 기다림"});
        body.as_object_mut().unwrap().extend(over.as_object().unwrap().clone());
        call("POST", "/pm/record", Some(body), auth)
    };
    let one = format!("/pm/project?id={garden}");

    // 처음엔 닫힘. 기록은 주인도 못 남긴다. 다른 길은 열고 닫음과 상관없이 403
    for (out, who) in [
        (call("GET", "/pm/projects", None, &pm), "목록"),
        (call("GET", &one, None, &pm), "하나"),
        (call("GET", "/pm/timeline", None, &pm), "기간"),
        (record(&pm, json!({})), "기록"),
        (record(&owner, json!({})), "주인의 기록"),
        (call("GET", "/pm/projects", None, &mixed), "섞인 토큰"),
    ] {
        assert_eq!(told(out), (404, "connection_off".into()), "{who}");
    }
    let narrow = |auth: &str| {
        for (method, path) in [
            ("GET", "/health"),
            ("GET", "/projects"),
            ("GET", &*format!("/project?id={garden}")),
            ("GET", &*format!("/item?id={garden}")),
            ("GET", "/brief"),
            ("GET", "/pm"),
            ("GET", "/pm/waiting"),
            ("POST", "/pm/switch"),
            ("POST", "/capture"),
            ("PUT", "/item"),
        ] {
            let body = (method != "GET").then(|| json!({"on": true}));
            assert_eq!(told(call(method, path, body, auth)), (403, "token_scope".into()), "{method} {path}");
        }
    };
    narrow(&pm);
    narrow(&mixed);
    for (method, path) in [("GET", "/pm/projects"), ("POST", "/pm/record"), ("GET", "/pm"), ("GET", "/pm/waiting")] {
        let body = (method != "GET").then(|| json!({}));
        assert_eq!(told(call(method, path, body.clone(), &writer)), (403, "token_scope".into()), "{path}");
        assert_eq!(told(api.call(method, path, body.as_ref(), &[])), (401, "token_required".into()), "{path}");
    }

    // 상태와 미리 보기는 닫혀 있어도 주인이 본다. 가린 것은 주인에게도 PM 이 볼 그대로다
    let (st, x) = call("GET", "/pm", None, &owner);
    assert_eq!((st, x["module"].as_str(), x["on"].as_bool(), x["projects"].as_i64()), (200, Some("pm"), Some(false), Some(2)), "{x}");
    assert_eq!(x["tokens"].as_array().unwrap().iter().map(|t| t["actor"].as_str().unwrap()).collect::<Vec<_>>(), ["pm", "mybot"]);
    let (st, seen) = call("GET", "/pm/projects", None, &owner);
    assert_eq!(st, 200, "{seen}");

    let switch = |auth: &str, on: bool| call("POST", "/pm/switch", Some(json!({ "on": on })), auth);
    assert_eq!(switch(&writer, true).0, 403);
    let (st, out) = switch(&owner, true);
    assert_eq!((st, out["on"].as_bool(), out["changed"].as_bool()), (200, Some(true), Some(true)), "{out}");
    narrow(&pm);

    // 목록: 프로젝트 틀만, 가린 것은 세지도 않는다
    let (st, all) = call("GET", "/pm/projects", None, &pm);
    assert_eq!(st, 200, "{all}");
    assert_eq!(all["projects"], seen["projects"]);
    let rows = all["projects"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| r["id"].as_i64().unwrap()).collect::<Vec<_>>(), [quiet, garden], "이름 차례 {all}");
    let g = &rows[1];
    for (k, want) in [("todo", 3), ("blocked", 1), ("overdue", 1), ("done_week", 1)] {
        assert_eq!(g[k], want, "{k} {g}");
    }
    assert_eq!((g["stage"].as_str(), g["next_due"].as_str()), (Some("계획중"), Some(day(1).as_str())), "{g}");
    assert!(g["last_at"].is_string() && rows[0]["next_due"].is_null(), "{all}");
    let want = example("projects.json");
    assert_eq!((keys(&all), keys(g)), (keys(&want), keys(&want["projects"][0])), "약속과 칸이 같아야 한다");

    // 하나: 번호, 제목, 날짜만
    let (st, p) = call("GET", &one, None, &pm);
    assert_eq!(st, 200, "{p}");
    assert_eq!((&p["project"], p["days"].as_i64()), (g, Some(7)), "{p}");
    assert_eq!(titles(&p["done"]), ["끝낸 일"]);
    assert_eq!((p["done"][0]["by"].as_str(), p["done"][0]["day"].as_str()), (Some("user"), Some(day(0).as_str())), "{p}");
    assert_eq!(titles(&p["blocked"]), ["막힌 일"]);
    assert_eq!(titles(&p["overdue"]), ["지난 일"]);
    assert_eq!(titles(&p["next"]), ["내일 할 일"]);
    assert_eq!(titles(&p["logs"]), ["사람이 쓴 일지"], "봇의 일지는 뺀다 {p}");
    let want = example("project.json");
    assert_eq!(keys(&p), keys(&want));
    for k in ["done", "blocked", "overdue", "next", "logs"] {
        assert_eq!(keys(&p[k][0]), keys(&want[k][0]), "{k}");
    }
    let text = format!("{all}{p}");
    assert!(!text.contains("qxbody") && !text.contains("가린") && !text.contains("민감"), "{text}");
    let (st, p) = call("GET", &format!("{one}&days=31"), None, &pm);
    assert_eq!((st, p["done"].as_array().unwrap().len()), (200, 2), "{p}");
    for id in [secret, area, 999_999] {
        assert_eq!(told(call("GET", &format!("/pm/project?id={id}"), None, &pm)), (404, "not_found".into()), "{id}");
        assert_eq!(told(record(&pm, json!({"project": id, "source_key": "no"}))), (404, "not_found".into()), "{id}");
    }
    // 기간: 남은 일은 그 날짜에, 끝난 일은 끝난 날에. 두 끝 날을 다 넣는다
    let span = |a: i64, b: i64| format!("/pm/timeline?from={}&to={}", day(a), day(b));
    let (st, t) = call("GET", &span(-2, 1), None, &pm);
    assert!(st == 200 && t["projects"].as_array().is_some_and(|p| p.len() == 2), "{st} {t}");
    let (empty, lane) = (&t["projects"][0], &t["projects"][1]);
    assert_eq!((&empty["id"], empty["tasks"].as_array().unwrap().len()), (&json!(quiet), 0), "목록과 같은 차례 {t}");
    assert_eq!(titles(&lane["tasks"]), ["지난 일", "끝낸 일", "내일 할 일"]);
    assert_eq!((&lane["undated"], &lane["more"], &lane["tasks"][1]["status"]), (&json!(1), &json!(0), &json!("done")), "{t}");
    assert!(!t.to_string().contains("qxbody") && !t.to_string().contains("가린"), "{t}");
    let want = example("timeline.json");
    assert_eq!((keys(&t), keys(lane)), (keys(&want), keys(&want["projects"][0])));
    assert_eq!(keys(&lane["tasks"][0]), keys(&want["projects"][0]["tasks"][0]));
    assert_eq!(titles(&call("GET", &span(-1, 0), None, &pm).1["projects"][1]["tasks"]), ["끝낸 일"]);
    assert_eq!(call("GET", &span(0, 365), None, &pm).0, 200);
    for path in [span(1, 0), span(0, 366), "/pm/timeline".into(), format!("/pm/timeline?from={}&to=2027-02-30", day(0))] {
        assert_eq!(call("GET", &path, None, &pm).0, 400, "{path}");
    }
    for path in ["/pm/project", "/pm/project?id=x", &*format!("{one}&days=x")] {
        assert_eq!(call("GET", path, None, &pm).0, 400, "{path}");
    }

    // 기록: 한 줄, 같은 열쇠는 한 번만, 다른 내용이면 409. 사람이 마지막으로 손댄 때는 그대로다
    let (st, made) = record(&pm, json!({}));
    assert_eq!((st, made["replayed"].as_bool()), (201, Some(false)), "{made}");
    let (st, again) = record(&pm, json!({}));
    assert_eq!((st, &again["id"], again["replayed"].as_bool()), (200, &made["id"], Some(true)), "{again}");
    assert_eq!(told(record(&pm, json!({"title": "다른 내용"}))), (409, "source_key_reused".into()));
    let (st, picked) =
        record(&pm, json!({"source_key": "decision:3:v1", "kind": "decision", "title": "결정 | 열쇠 없는 지도", "body": "까닭"}));
    assert_eq!(st, 201, "{picked}");
    let (st, out) = record(&pm, json!({"source_key": "bad", "kind": "risk"}));
    assert!(st == 400 && out.to_string().contains("kind"), "{out}");
    let (st, it) = call("GET", &format!("/item?id={}", made["id"]), None, &owner);
    assert_eq!(st, 200, "{it}");
    let line = db
        .scalar(&format!(
            "select concat_ws('/', i.kind, i.project_id, array_to_string(i.tags, ','), i.created_by, d.said_by, d.source_key, \
             i.occurred_at at time zone 'UTC') from core.items i join core.documents d on d.id = i.document_id where i.id = {}",
            made["id"]
        ))
        .unwrap();
    assert_eq!(line, format!("log/{garden}/점검/pm/bot/check:7:v1/2026-12-01 08:30:00"));
    assert_eq!(db.scalar(&format!("select tags::text from core.items where id = {}", picked["id"])).unwrap(), "{결정기록}");
    let (_, after) = call("GET", "/pm/projects", None, &pm);
    assert_eq!(after["projects"][1], *g, "기록이 프로젝트 줄을 바꾸지 않는다");

    // 닫으면 바로 다음 부름부터 막힌다
    assert_eq!(switch(&owner, false).0, 200);
    assert_eq!(told(call("GET", "/pm/projects", None, &pm)), (404, "connection_off".into()));
    assert_eq!(told(record(&pm, json!({"source_key": "late"}))), (404, "connection_off".into()));

    // 열어 둔 채로 설정에서 빼면 길이 없다
    assert_eq!(switch(&owner, true).0, 200);
    drop(api);
    let conf = conf_with(&tmp, "without.toml", Some(&["work"]));
    let api = start_api(&conf, &db.name, &env, None);
    for auth in [&pm, &owner] {
        let (st, out) = api.call("GET", "/pm/projects", None, &[("Authorization", auth)]);
        assert_eq!((st, out["error"].as_str()), (404, Some("no_route")), "{out}");
    }
}

/// 가짜 PM. 정한 답을 되풀이하고 받은 머리를 모아 둔다.
fn fake_pm(answer: Arc<Mutex<(u16, String)>>, got: Arc<Mutex<Vec<String>>>) -> u16 {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
            got.lock().unwrap().push(lines.take_while(|l| !l.is_empty()).collect::<Vec<_>>().join("\n").to_lowercase());
            let (code, text) = answer.lock().unwrap().clone();
            let _ = write!(stream, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
        }
    });
    port
}

/// 확정할 점검 수: 열려 있을 때만 PM 에 한 번 묻고(토큰 없이), 못 읽으면 수 없이 까닭만 답한다. 설정이 없으면 묻지 않는다.
#[test]
fn waiting_checks_are_asked_only_while_open() {
    let db = TestDb::migrated("pm_waiting");
    let tmp = Tmp::new("pm_waiting");
    let (answer, got) = (Arc::new(Mutex::new((200, example("waiting.json").to_string()))), Arc::new(Mutex::new(Vec::new())));
    let port = fake_pm(answer.clone(), got.clone());
    let mut t = toml::Table::new();
    t.insert("waiting".into(), s(&format!("http://127.0.0.1:{port}/waiting.json")));
    t.insert("room".into(), s("https://room.example:8620/"));
    let over = [
        ("engram_actors", strs(&["mybot", "user", "pm"])),
        ("owner_actor", s("user")),
        ("engram_require_token", toml::Value::Boolean(true)),
        ("pm", toml::Value::Table(t)),
    ];
    let host = base().primary_host().to_owned();
    let env = [("ENGRAM_SELF_HOST", host.as_str())];
    let api = start_api(&common::conf(&tmp, "engram.toml", &over), &db.name, &env, None);
    let owner = make(&db, 2, "user", &["read", "owner"]);
    let get = |api: &common::Api| {
        let (st, v) = api.call("GET", "/pm/waiting", None, &[("Authorization", &owner)]);
        assert_eq!(st, 200, "{v}");
        v
    };
    let room = "https://room.example:8620";
    assert_eq!(get(&api), json!({"on": false, "ready": true, "count": null, "error": null, "room": room}));
    assert!(got.lock().unwrap().is_empty(), "닫혀 있으면 묻지 않는다");

    let (st, _) = api.call("POST", "/pm/switch", Some(&json!({"on": true})), &[("Authorization", &owner)]);
    assert_eq!(st, 200);
    assert_eq!(get(&api), json!({"on": true, "ready": true, "count": 3, "error": null, "room": room}));
    let head = got.lock().unwrap().pop().unwrap();
    assert!(head.starts_with("get /waiting.json ") && !head.contains("authorization"), "{head}");
    for (code, text, why) in [(503, "{}", "status_503"), (200, "<html>", "bad_json"), (200, "{}", "bad_data")] {
        *answer.lock().unwrap() = (code, text.to_owned());
        let v = get(&api);
        assert_eq!((&v["count"], v["error"].as_str()), (&Value::Null, Some(why)), "{v}");
    }
    drop(api);
    let api = start_api(&conf_with(&tmp, "without.toml", None), &db.name, &env, None);
    assert_eq!(get(&api), json!({"on": true, "ready": false, "count": null, "error": null, "room": null}));
}
