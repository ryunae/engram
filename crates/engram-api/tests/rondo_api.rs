//! 론도 연결(마이그레이션 118). 론도 토큰(범위 rondo)은 GET /brief·/memories 만 되고, 연결이 열려 있을 때만 답한다.
//! 닫혀 있으면 404 connection_off(론도는 이때 기억 없이 그대로 돈다), 다른 길은 403 token_scope 다.
//! 열려 있으면 태그 「론도」를 단 확인된 기억만 간다(민감 태그, 확인 안 된 제안, 다른 프로젝트 전용은 빠진다).
//! 연결 상태(GET /rondo)와 여닫기(POST /rondo/switch)는 주인만이고, 닫은 바로 다음 부름부터 막힌다.
//! 설정에서 모듈을 빼면 스위치 길이 없고 론도 토큰도 막힌다. 예시 자료는 지어낸 것이다.
#![cfg(feature = "rondo")]

mod common;

use std::time::Duration;

use common::{Core, poll, s, start_api, strs};
use engram_core::pg::lit_str;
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

type Answers = std::sync::Arc<std::sync::Mutex<(std::collections::VecDeque<(u16, String)>, (u16, String))>>;

/// 가짜 론도 작업실. `GET /api/board` 에 넣어 둔 답을 차례로 하고, 다 쓰면 마지막 답을 되풀이한다(처음은 503).
struct Room {
    port: u16,
    answers: Answers,
    got: std::sync::Arc<std::sync::Mutex<Vec<(String, String, String)>>>,
}

impl Room {
    fn start() -> Room {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let answers: Answers = std::sync::Arc::new(std::sync::Mutex::new((Default::default(), (503, "{}".into()))));
        let got: std::sync::Arc<std::sync::Mutex<Vec<(String, String, String)>>> = Default::default();
        let (a, g) = (answers.clone(), got.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    continue;
                }
                let mut auth = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if line.to_ascii_lowercase().starts_with("authorization:") {
                        auth = line.trim().to_owned();
                    }
                }
                let mut parts = first.split_whitespace();
                let (method, path) = (parts.next().unwrap_or("").to_owned(), parts.next().unwrap_or("").to_owned());
                g.lock().unwrap().push((method, path, auth));
                let (status, text) = {
                    let mut q = a.lock().unwrap();
                    if let Some(next) = q.0.pop_front() {
                        q.1 = next;
                    }
                    q.1.clone()
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
            }
        });
        Room { port, answers, got }
    }

    fn answer(&self, status: u16, body: &str) {
        self.answers.lock().unwrap().0.push_back((status, body.to_owned()));
    }

    fn reads(&self) -> usize {
        self.got.lock().unwrap().len()
    }
}

/// 작업 목록 답(board.read.v1). 일마다 (묶음, 제목, job, at, pr).
/// 작업 목록의 일 하나: (묶음, 제목, job, at, pr).
type Job<'a> = (&'a str, &'a str, Option<&'a str>, &'a str, Option<&'a str>);

fn board(jobs: &[Job<'_>]) -> String {
    let jobs: Vec<Value> = jobs
        .iter()
        .enumerate()
        .map(|(i, (group, title, job, at, pr))| {
            let mut j = json!({"group": group, "title": title, "repo": "garden", "at": at,
                               "url": format!("https://room.example:8611/#job-{i}"), "state": "승인 기다림", "step": 4});
            if let Some(n) = job {
                j["job"] = json!(n);
            }
            if let Some(p) = pr {
                j["pr"] = json!(p);
            }
            j
        })
        .collect();
    json!({"type": "board.read.v1", "at": "2026-12-28T17:30:09+09:00", "jobs": jobs}).to_string()
}

/// 론도 작업실의 작업 목록 읽기(board.read.v1, 마이그레이션 124). 스위치가 켜졌을 때만 토큰 없이 읽고, 끝난 일은 켠 뒤에 끝난
/// 것만 「할 일」의 줄이 된다. 못 읽으면 상태 코드와 실패만 적고 마지막 목록과 줄을 둔다. 모두 주인만이고 봇 길에는 안 나온다.
#[test]
fn board_is_read_only_while_on_and_jobs_done_after_turning_on_become_lines() {
    let db = TestDb::migrated("rondo_board");
    let tmp = Tmp::new("rondo_board");
    let room = Room::start();
    let mut rondo = toml::Table::new();
    rondo.insert("board".into(), s(&format!("http://127.0.0.1:{}/api/board", room.port)));
    rondo.insert("room".into(), s("https://room.example:8611"));
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[
            ("engram_actors", strs(&["mybot", "user"])),
            ("owner_actor", s("user")),
            ("engram_require_token", toml::Value::Boolean(true)),
            ("rondo", toml::Value::Table(rondo)),
        ],
    );
    let host = base().primary_host().to_owned();
    let log_path = tmp.join("api.log");
    let log = std::fs::File::create(&log_path).unwrap();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_LINK_EVERY", "1")], Some(&log));
    let owner = make(&db, 1, "user", &["read", "owner"]);
    let bot = make(&db, 2, "mybot", &["read", "write"]);
    let call =
        |method: &str, path: &str, body: Option<Value>, auth: &str| api.call(method, path, body.as_ref(), &[("Authorization", auth)]);
    let get = |path: &str| {
        let (st, out) = call("GET", path, None, &owner);
        assert_eq!(st, 200, "{path} {out}");
        out
    };
    // 지금에서 몇 초 떨어진 때(RFC 3339)
    let at = |secs: i64| {
        db.scalar(&format!("select to_char((now() + make_interval(secs => {secs})) at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')"))
            .unwrap()
    };
    let titles = |out: &Value| out["lines"].as_array().unwrap().iter().map(|l| l["title"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let pr = |n: u32| format!("https://github.com/example/garden/pull/{n}");

    // 주인만 읽는다. 닫혀 있으면 묻지 않는다(fresh=1 이어도). 줄도 내지 않는다
    for path in ["/rondo/board", "/rondo/lines"] {
        let (st, out) = call("GET", path, None, &bot);
        assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{path} {out}");
    }
    let b = get("/rondo/board?fresh=1");
    assert_eq!(
        (b["read_at"].is_null(), b["answer"].is_null(), b["ready"].as_bool(), b["room"].as_str(), b["on"].as_bool()),
        (true, true, Some(true), Some("https://room.example:8611"), Some(false)),
        "{b}"
    );
    let l = get("/rondo/lines?fresh=1");
    assert_eq!((l["on"].as_bool(), l["lines"].as_array().map(Vec::len)), (Some(false), Some(0)), "{l}");
    assert_eq!(call("GET", "/rondo/lines?days=0", None, &owner).0, 400);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(room.reads(), 0, "닫힌 동안은 묻지 않는다");

    // 켜면 바로 읽는다. 켜기 전에 끝난 일은 본 것으로만 적고 「할 일」에 붙지 않는다(작업실처럼 이미 끝난 일이 35개여도)
    let before = at(-3600);
    let older: Vec<(String, String, String)> =
        (0..32).map(|i| (format!("켜기 전 끝낸 일 {i}"), format!("garden/before-{i}"), pr(100 + i))).collect();
    let pr30 = pr(30);
    let mut first: Vec<Job<'_>> = vec![
        ("me", "키로 쓰는 AI qxboard", Some("garden/key-ai"), &before, None),
        ("on", "첫 화면 다듬기", None, &before, None),
        ("done", "켜기 전에 끝낸 일", Some("garden/old"), &before, Some(&pr30)),
        ("done", "PR 없이 끝낸 일", Some("garden/old-nopr"), &before, None),
        ("done", "이름 없는 끝낸 일", None, &before, None),
    ];
    first.extend(older.iter().map(|(t, j, p)| ("done", t.as_str(), Some(j.as_str()), before.as_str(), Some(p.as_str()))));
    room.answer(200, &board(&first));
    let (st, out) = call("POST", "/rondo/switch", Some(json!({"on": true, "actor": "user"})), &owner);
    assert_eq!((st, out["on"].as_bool()), (200, Some(true)), "{out}");
    // 켤 때 바로 읽는다(스위치 답이 기다리거나, 같은 때 깬 고리가 먼저 읽는다. 어느 쪽이든 한 번)
    let b = poll(20, Duration::from_millis(250), || get("/rondo/board"), |v| !v["read_at"].is_null());
    assert_eq!(room.reads(), 1, "켤 때 바로 한 번 읽는다");
    let got = room.got.lock().unwrap()[0].clone();
    assert_eq!((got.0.as_str(), got.1.as_str(), got.2.as_str()), ("GET", "/api/board", ""), "토큰 없이 GET");
    assert_eq!((b["count"].as_i64(), b["error"].is_null(), b["status"].as_i64()), (Some(37), true, Some(200)), "{b}");
    assert_eq!(b["groups"], json!({"me": 1, "on": 1, "done": 35}));
    assert_eq!(b["on"].as_bool(), Some(true), "켠 뒤에는 on 이 참 {b}");
    let jobs = b["answer"]["jobs"].as_array().unwrap();
    assert_eq!(jobs[0]["url"].as_str(), Some("https://room.example:8611/#job-0"), "작업실 주소 안의 링크는 남는다");
    assert!(jobs[1]["job"].is_null() && jobs[1]["pr"].is_null(), "{b}");
    let l = get("/rondo/lines");
    assert_eq!(
        (l["on"].as_bool(), l["total"].as_i64(), titles(&l).len()),
        (Some(true), Some(0), 0),
        "처음 켜면 이미 끝난 일은 붙지 않는다 {l}"
    );
    assert_eq!(db.scalar("select count(*) filter (where not shown) || '/' || count(*) from core.link_jobs").unwrap(), "34/34");
    let x = get("/rondo");
    assert_eq!((x["reads"]["board.read.v1"]["count"].as_i64(), x["reads"]["board.read.v1"]["lines"].as_i64()), (Some(37), Some(0)), "{x}");

    // 1분 안에 다시 열면 묻지 않는다
    let _ = get("/rondo/lines?fresh=1");
    let _ = get("/rondo/board?fresh=1");
    assert_eq!(room.reads(), 1);

    // 켠 뒤: 켜기 전에 끝난 일을 이어 새 PR 로 끝내면 붙고, 새로 끝난 일도 붙는다. PR 이 그대로인 일은 그대로다
    let after = at(60);
    let later = at(120);
    room.answer(
        200,
        &board(&[
            ("done", "새로 끝낸 일", Some("garden/fresh"), &later, None),
            ("done", "켜기 전 일을 이어 끝냄", Some("garden/old"), &after, Some(&pr(41))),
            ("done", "PR 없이 끝낸 일 다시", Some("garden/old-nopr"), &after, None),
        ]),
    );
    db.scalar("update core.link_reads set tried_at = now() - interval '2 minutes' returning 1").unwrap();
    let l = get("/rondo/lines?fresh=1");
    assert_eq!(room.reads(), 2);
    assert_eq!(titles(&l), ["새로 끝낸 일", "켜기 전 일을 이어 끝냄"], "새것부터 {l}");
    assert_eq!((l["lines"][1]["pr"].as_str(), l["lines"][1]["repo"].as_str()), (Some(pr(41).as_str()), Some("garden")), "{l}");
    assert!(l["lines"][0]["pr"].is_null());

    // 같은 일에 PR 이 생기면 그 줄을 고친다(일 하나에 한 줄). 목록에서 빠진 일의 줄은 그대로다
    room.answer(200, &board(&[("done", "새로 끝낸 일 마무리", Some("garden/fresh"), &later, Some(&pr(42)))]));
    db.scalar("update core.link_reads set tried_at = now() - interval '2 minutes' returning 1").unwrap();
    let l = get("/rondo/lines?fresh=1");
    assert_eq!(titles(&l), ["새로 끝낸 일 마무리", "켜기 전 일을 이어 끝냄"], "{l}");
    assert_eq!(l["lines"][0]["pr"].as_str(), Some(pr(42).as_str()));
    let l = get("/rondo/lines?limit=1");
    assert_eq!((titles(&l).len(), l["total"].as_i64()), (1, Some(2)), "{l}");

    // 못 읽으면 상태 코드와 실패만 적고 마지막 목록과 줄을 둔다: 맥이 폴더를 막음(503), 받는 이름이 다름(403), 틀린 답, 너무 큰 답
    let kept = get("/rondo/board");
    let wrong = board(&[("done", &"가".repeat(81), Some("garden/long"), &later, None)]);
    let huge = format!(r#"{{"type":"board.read.v1","at":"2026-12-28T17:30:09+09:00","jobs":[],"pad":"{}"}}"#, "x".repeat(256 * 1024));
    let fails: [(u16, &str, &str, &str); 4] = [
        (503, "<html>막힘</html>", "status_503", ""),
        (403, r#"{"error":"bad_host"}"#, "bad_host", ""),
        (200, &wrong, "bad_data", "jobs.0.title"),
        (200, &huge, "too_large", ""),
    ];
    for (status, body, code, field) in fails {
        room.answer(status, body);
        db.scalar("update core.link_reads set tried_at = now() - interval '2 minutes' returning 1").unwrap();
        let _ = get("/rondo/board?fresh=1");
        let out = poll(20, Duration::from_millis(250), || get("/rondo/board"), |v| v["reading"] == false);
        assert_eq!((out["error"].as_str(), out["status"].as_i64()), (Some(code), Some(i64::from(status))), "{code} {out}");
        assert!(out["detail"].as_str().unwrap_or("").starts_with(field), "{code} {out}");
        assert_eq!((&out["answer"], &out["read_at"]), (&kept["answer"], &kept["read_at"]), "마지막 목록을 둔다 {code}");
        assert_eq!(titles(&get("/rondo/lines")).len(), 2, "줄도 그대로 {code}");
    }

    // 껐다가 다시 켜면: 끈 동안은 묻지 않고, 끈 동안 끝난 일은 붙지 않고, 전에 보이던 줄은 그대로다
    let (st, _) = call("POST", "/rondo/switch", Some(json!({"on": false, "actor": "user"})), &owner);
    assert_eq!(st, 200);
    db.scalar("update core.link_reads set tried_at = now() - interval '2 hours' returning 1").unwrap();
    let n = room.reads();
    let l = get("/rondo/lines?fresh=1");
    let _ = get("/rondo/board?fresh=1");
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!((room.reads(), l["on"].as_bool(), titles(&l).len()), (n, Some(false), 0), "끄면 묻지 않고 줄도 안 낸다 {l}");
    let while_off = at(-1);
    std::thread::sleep(Duration::from_millis(1100));
    room.answer(
        200,
        &board(&[
            ("done", "끈 동안 끝낸 일", Some("garden/while-off"), &while_off, Some(&pr(50))),
            ("done", "새로 끝낸 일 마무리", Some("garden/fresh"), &later, Some(&pr(42))),
        ]),
    );
    // 한 시간 고리가 켜자마자 먼저 묻지 않게 묻기 시작한 때를 몇 초 앞으로 둔다(켤 때 바로 읽기는 1초만 본다)
    db.scalar("update core.link_reads set tried_at = now() - interval '5 seconds' returning 1").unwrap();
    let (st, _) = call("POST", "/rondo/switch", Some(json!({"on": true, "actor": "user"})), &owner);
    assert_eq!((st, room.reads()), (200, n + 1), "다시 켤 때 바로 읽는다");
    assert_eq!(db.scalar("select shown::text from core.link_jobs where job = 'garden/while-off'").unwrap(), "false");
    let l = get("/rondo/lines");
    assert_eq!(titles(&l), ["새로 끝낸 일 마무리", "켜기 전 일을 이어 끝냄"], "{l}");

    // 읽는 사이 스위치가 바뀌었으면(at 이 다름) 답을 버린다
    let core = Core::new(&db);
    let stale = core.scalar(&format!(
        "select core.board_read_done({}, {}, 'rondo', 'board.read.v1', {}::jsonb, 200, null, null, now() - interval '1 day') ->> 'dropped'",
        lit_str(&core.host),
        core.epoch,
        lit_str(&board(&[("done", "버릴 답", Some("garden/stale"), &later, Some(&pr(60)))]))
    ));
    assert_eq!(stale, "true");
    assert_eq!(db.scalar("select count(*) from core.link_jobs where job = 'garden/stale'").unwrap(), "0");

    // 제목은 연결의 표에만 있다: 봇의 찾기, 할 일, 일정에 안 나온다
    let days = db.scalar("select (current_date - 15)::text || '&to=' || (current_date + 15)::text").unwrap();
    for path in ["/find?q=qxboard".to_owned(), "/todos".to_owned(), format!("/agenda?from={days}")] {
        let (st, out) = call("GET", &path, None, &bot);
        assert!(st == 200 && !out.to_string().contains("qxboard") && !out.to_string().contains("끝낸 일"), "{path} {st} {out}");
    }
    let log = std::fs::read_to_string(&log_path).unwrap();
    assert!(log.contains("론도 작업 목록 못 읽음 503 status_503") && log.contains("론도 작업 목록 못 읽음 403 bad_host"), "{log}");
}
