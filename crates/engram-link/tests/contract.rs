//! `contract/` 의 예시를 그대로 돌린다. 다른 저장소도 같은 파일로 시험한다. 파일의 `message` 가 보내는 글 그대로다.

use std::path::{Path, PathBuf};

use engram_link::*;
use serde_json::{Value, json};

fn read(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn contract(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("contract").join(name)
}

fn cases(folder: &str) -> Vec<(String, Value)> {
    let files = std::fs::read_dir(contract(folder)).unwrap().map(|f| f.unwrap().path());
    let out: Vec<_> = files.map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), read(&p))).collect();
    assert!(!out.is_empty());
    out
}

fn refused(r: &Refusal) -> Value {
    json!({"error": r.code.name(), "field": r.field})
}

fn work() -> Value {
    read(&contract("receive/work-result.json"))["message"].take()
}

fn got(message: &Value) -> Result<Received, Refusal> {
    receive(message.to_string().as_bytes(), "/rondo", &[Kind::WorkResult])
}

#[test]
fn receive_cases() {
    let mut seen = Vec::new();
    for (name, case) in cases("receive") {
        let source = case["source"].as_str().unwrap();
        let allow: Vec<Kind> = case["allow"].as_array().unwrap().iter().map(|k| Kind::of(k.as_str().unwrap()).unwrap()).collect();
        let message = &case["message"];
        let out = receive(message.to_string().as_bytes(), source, &allow);
        let told = match &out {
            Ok(Received { what: What::Known { extra, .. }, .. }) => json!({"state": "accepted", "extra": extra}),
            Ok(_) => json!({"state": "parked"}),
            Err(r) => refused(r),
        };
        assert_eq!(told, case["expect"], "{name} {out:?}");
        match out {
            // 받은 것을 다시 지으면 모르는 칸 말고는 같은 글이다
            Ok(Received { source, id, kind, time, what: What::Known { body, extra }, .. }) => {
                assert_eq!(kind, body.kind().name());
                let again: Value = serde_json::from_str(&Message { source, id, time, body }.write().unwrap()).unwrap();
                assert_eq!(again == *message, extra.is_empty(), "{name}");
                seen.push(kind);
            }
            Ok(r) => assert_eq!((r.kind.as_str(), r.id.as_str()), (message["type"].as_str().unwrap(), message["id"].as_str().unwrap())),
            Err(r) => {
                assert_eq!(next(r.code.status(), r.code.name()), Next::Stop, "거절은 다시 보내도 거절이다 {name}");
                assert_eq!(r.answer(), json!({"error": r.code.name(), "field": r.field, "detail": r.detail}));
                assert!(!r.detail.is_empty());
                seen.push(r.code.name().to_owned());
            }
        }
    }
    // 종류나 거절을 더하고 예시를 빠뜨리면 여기서 걸린다. 아래 셋은 예시 파일로 적을 수 없어 따로 시험한다
    let kinds = Kind::ALL.iter().filter(|k| k.way() == Way::Message).map(|k| k.name());
    let codes = Code::ALL.iter().filter(|c| !matches!(c, Code::TooLarge | Code::BadJson | Code::IdReused)).map(|c| c.name());
    for want in kinds.chain(codes) {
        assert!(seen.iter().any(|s| s == want), "예시가 없음: {want}");
    }
}

#[test]
fn again_cases() {
    for (name, case) in cases("again") {
        let (first, second) = (got(&case["first"]).unwrap(), got(&case["second"]).unwrap());
        assert_eq!((&first.source, &first.id), (&second.source, &second.id), "{name}");
        let told = repeat(&first.print, &second).map_or_else(|r| refused(&r), |()| json!({"state": "same"}));
        assert_eq!(told, case["expect"], "{name}");
    }
}

#[test]
fn next_cases() {
    for row in read(&contract("next.json")).as_array().unwrap() {
        let want = match row["next"].as_str().unwrap() {
            "done" => Next::Done,
            "retry" => Next::Retry,
            "off" => Next::Off,
            "stop" => Next::Stop,
            other => panic!("{other}"),
        };
        let status = u16::try_from(row["status"].as_u64().unwrap()).unwrap();
        assert_eq!(next(status, row["error"].as_str().unwrap()), want, "{row}");
    }
    let hours = WAITS.iter().map(|d| d.as_secs()).sum::<u64>() / 3600;
    assert_eq!(hours, 75);
}

#[test]
fn answer_cases() {
    let rows = read(&contract("answer.json"));
    let rows = rows.as_array().unwrap();
    for row in rows {
        let a = Answer::read(row["body"].to_string().as_bytes(), row["site"].as_str().unwrap());
        assert_eq!(json!({"state": a.state.map(State::name), "url": a.url}), json!({"state": row["state"], "url": row["url"]}), "{row}");
    }
    for s in State::ALL {
        assert!(rows.iter().any(|r| r["state"] == s.name()), "예시가 없음: {}", s.name());
    }
    // 주소 앞에 이름을 붙인 것. 경계 검사가 이메일로 보는 모양이라 예시 파일에 두지 않고 여기서 잇는다
    let named = json!({"state": "accepted", "url": (["https://example.com", "evil.example/"].join("@"))});
    assert_eq!(Answer::read(named.to_string().as_bytes(), "https://example.com").url, None);
    // 답이 JSON 이 아니거나 연결의 주소가 비었어도 넘어지지 않고 링크만 없다
    assert_eq!(Answer::read(b"ok", "https://example.com"), Answer { state: None, url: None });
    assert_eq!(Answer::read(br#"{"state":"held","url":"//evil.example"}"#, "").url, None);
}

#[test]
fn context_answer() {
    let mut answer = read(&contract("context-read.json"));
    let c = ContextRead::read(&answer).unwrap();
    assert_eq!((c.today.as_str(), c.project.as_deref()), ("2026-12-26", Some("엔그램")));
    let rows: Vec<_> = c.memories.iter().map(|m| (m.kind.as_str(), m.id, m.title.as_str(), m.body.as_str())).collect();
    assert_eq!(rows, [("결정", 4, "러스트로", "파이썬을\n되살리지 않는다"), ("선호", 5, "쉬운 말", "보고는 짧게")]);
    // 저장소를 못 찾으면 project 칸이 없다
    answer.as_object_mut().unwrap().remove("project");
    assert_eq!(ContextRead::read(&answer).unwrap().project, None);
    answer["memories"]["결정"][0]["body"].take();
    assert_eq!(ContextRead::read(&answer), Err("memories.body"));
    assert!(ContextRead::read(&json!({"error": "connection_off"})).is_err());
}

#[test]
fn sizes() {
    let code = |raw: &[u8]| receive(raw, "/rondo", &[Kind::WorkResult]).map_err(|r| r.code);
    assert_eq!(code(&vec![b' '; MAX + 1]), Err(Code::TooLarge));
    for raw in [&b""[..], b"{", b"\xff", b"{} {}", "[".repeat(100_000).as_bytes()] {
        assert_eq!(code(raw), Err(Code::BadJson));
    }
    assert_eq!(code(b"[]"), Err(Code::BadEnvelope));

    let mut parked = work();
    parked["type"] = json!("photo.add.v1");
    parked["data"] = json!("");
    let room = KEEP_MAX - parked.to_string().len();
    parked["data"] = json!("a".repeat(room));
    assert_eq!(got(&parked).unwrap().what, What::Parked);
    parked["data"] = json!("a".repeat(room + 1));
    assert_eq!(got(&parked).unwrap_err().code, Code::TooLarge);

    // 가장 긴 한글 초안은 \uXXXX 로 풀어 보내도 든다
    let draft = |n| Message {
        source: "/engram".into(),
        id: "1".into(),
        time: "2026-12-27T14:00:00Z".into(),
        body: Body::DraftPut(DraftPut { doc: "engram-1".into(), rev: 1, title: "가".into(), body: "가".repeat(n) }),
    };
    let raw = draft(40_000).write().unwrap().replace('가', "\\uac00");
    assert!(raw.len() > 240_000);
    receive(raw.as_bytes(), "/engram", &[Kind::DraftPut]).unwrap();
    assert_eq!(draft(40_001).write().unwrap_err().field, "data.body");
}

#[test]
fn hidden_line_breaks_and_nul() {
    for bad in ["가\u{0}", "가\u{2028}나", "가\r나", " 가", "가\t나", ""] {
        let mut m = work();
        m["data"]["title"] = json!(bad);
        assert_eq!(got(&m).unwrap_err().field, "data.title", "{bad:?}");
    }
}

#[test]
fn extra_names_are_cut() {
    let mut m = work();
    for i in 0..50 {
        m["data"][format!("{i:02}{}", "x".repeat(500))] = json!(1);
    }
    let What::Known { extra, .. } = got(&m).unwrap().what else { panic!() };
    assert_eq!(extra.len(), 20);
    assert!(extra.iter().all(|n| n.len() == "data.".len() + 60));
}

#[test]
fn posts_read_cases() {
    let mut states = Vec::new();
    for (name, case) in cases("posts-read") {
        let raw = case["answer"].to_string();
        let told = match PostsRead::read(raw.as_bytes(), case["site"].as_str().unwrap()) {
            Ok(p) => {
                states.extend(p.posts.iter().map(|x| x.state));
                // 다시 적은 것을 또 읽어도 같다(저장한 것을 화면이 다시 읽는다)
                let again = PostsRead::read(p.data().to_string().as_bytes(), case["site"].as_str().unwrap()).unwrap();
                assert_eq!(again, p, "{name}");
                p.data()
            }
            Err(r) => {
                assert!(!r.detail.is_empty(), "{name}");
                refused(&r)
            }
        };
        assert_eq!(told, case["expect"], "{name}");
    }
    for s in PostState::ALL {
        assert!(states.contains(&s), "예시가 없음: {}", s.name());
        assert_eq!(PostState::of(s.name()), Some(s));
    }
    assert_eq!(Kind::of("posts.read.v1").map(Kind::way), Some(Way::Read));
}

#[test]
fn posts_read_sizes() {
    let site = "https://example.com";
    let code = |raw: &[u8]| PostsRead::read(raw, site).map(|p| p.posts.len()).map_err(|r| (r.code, r.field));
    assert_eq!(code(&vec![b' '; POSTS_MAX + 1]), Err((Code::TooLarge, String::new())));
    for raw in [&b""[..], b"{", b"<html>503</html>", "[".repeat(100_000).as_bytes()] {
        assert_eq!(code(raw).unwrap_err().0, Code::BadJson);
    }
    let many = |n: usize| {
        let posts: Vec<Value> = (0..n).map(|i| json!({"doc": format!("engram-{i}"), "rev": 1, "state": "draft", "title": ""})).collect();
        json!({"from": "2026-12-26", "to": "2026-12-28", "posts": posts}).to_string()
    };
    let most = many(POSTS_MOST);
    assert!(most.len() < POSTS_MAX);
    assert_eq!(code(most.as_bytes()), Ok(POSTS_MOST));
    assert_eq!(code(many(POSTS_MOST + 1).as_bytes()), Err((Code::BadData, "posts".into())));
    // 주소 앞에 이름을 붙인 것. 경계 검사가 이메일로 보는 모양이라 예시 파일에 두지 않고 여기서 잇는다
    let named = ["https://example.com", "evil.example/"].join("@");
    let one = json!({"from": "2026-12-26", "to": "2026-12-28", "posts": [{"state": "published", "title": "글", "page": named}]});
    assert_eq!(PostsRead::read(one.to_string().as_bytes(), site).unwrap().posts[0].page, None);
    // 칸 이름은 20개, 이름마다 40자까지
    let blanks = |n: usize, len: usize| {
        let one = json!({"from": "2026-12-26", "to": "2026-12-28",
                         "posts": [{"state": "draft", "title": "글", "blanks": vec!["가".repeat(len); n]}]});
        code(one.to_string().as_bytes())
    };
    assert_eq!(blanks(20, 40), Ok(1));
    assert_eq!(blanks(21, 1), Err((Code::BadData, "posts.0.blanks".into())));
    assert_eq!(blanks(1, 41), Err((Code::BadData, "posts.0.blanks".into())));
}

#[test]
fn board_read_cases() {
    let mut groups = Vec::new();
    for (name, case) in cases("board-read") {
        let raw = case["answer"].to_string();
        let room = case["room"].as_str().unwrap();
        let told = match BoardRead::read(raw.as_bytes(), room) {
            Ok(b) => {
                groups.extend(b.jobs.iter().map(|j| j.group));
                // 다시 적은 것을 또 읽어도 같다(저장한 것을 화면이 다시 읽는다)
                let again = BoardRead::read(b.data().to_string().as_bytes(), room).unwrap();
                assert_eq!(again, b, "{name}");
                b.data()
            }
            Err(r) => {
                assert!(!r.detail.is_empty(), "{name}");
                refused(&r)
            }
        };
        assert_eq!(told, case["expect"], "{name}");
    }
    for g in JobGroup::ALL {
        assert!(groups.contains(&g), "예시가 없음: {}", g.name());
        assert_eq!(JobGroup::of(g.name()), Some(g));
    }
    assert_eq!(Kind::of(BOARD_TYPE).map(Kind::way), Some(Way::Read));
}

#[test]
fn board_read_sizes() {
    let room = "https://room.example";
    let code = |raw: &[u8]| BoardRead::read(raw, room).map(|b| b.jobs.len()).map_err(|r| (r.code, r.field));
    assert_eq!(code(&vec![b' '; BOARD_MAX + 1]), Err((Code::TooLarge, String::new())));
    for raw in [&b""[..], b"{", b"<html>503</html>", "[".repeat(100_000).as_bytes()] {
        assert_eq!(code(raw).unwrap_err().0, Code::BadJson);
    }
    // 300개, 칸마다 상한을 다 채워도 256KB 안에 든다
    let many = |n: usize| {
        let jobs: Vec<Value> = (0..n)
            .map(|i| {
                json!({"group": "done", "title": "가".repeat(80), "repo": "r".repeat(100), "at": "2026-12-28T17:29:40+09:00",
                       "job": format!("garden/job-{i}"), "url": format!("{room}/#job-{i}"),
                       "pr": format!("https://github.com/example/garden/pull/{}", i + 1)})
            })
            .collect();
        json!({"type": BOARD_TYPE, "at": "2026-12-28T17:30:09+09:00", "jobs": jobs}).to_string()
    };
    let most = many(JOBS_MOST);
    assert!(most.len() < BOARD_MAX, "{}", most.len());
    assert_eq!(code(most.as_bytes()), Ok(JOBS_MOST));
    assert_eq!(code(many(JOBS_MOST + 1).as_bytes()), Err((Code::BadData, "jobs".into())));
    // 주소 앞에 이름을 붙인 것. 경계 검사가 이메일로 보는 모양이라 예시 파일에 두지 않고 여기서 잇는다
    let named = ["https://room.example", "evil.example/#job-1"].join("@");
    let one = json!({"type": BOARD_TYPE, "at": "2026-12-28T17:30:09+09:00",
                     "jobs": [{"group": "me", "title": "글", "repo": "garden", "at": "2026-12-28T17:29:40+09:00", "url": named}]});
    assert_eq!(BoardRead::read(one.to_string().as_bytes(), room).unwrap().jobs[0].url, None);
}

/// PM 이 남기는 글. 예시마다 읽히거나 그 칸에서 거절된다. 읽은 것을 다시 적으면 같은 것이다.
#[test]
fn pm_record_cases() {
    for (name, case) in cases("pm/record") {
        let got = PmRecord::read(case["message"].to_string().as_bytes());
        let told = got.as_ref().map_or_else(refused, |_| json!({"state": "read"}));
        assert_eq!(told, case["expect"], "{name} {got:?}");
        if let Ok(r) = got {
            assert_eq!(PmRecord::read(r.data().to_string().as_bytes()), Ok(r), "{name}");
        }
    }
    let code = |raw: &str| PmRecord::read(raw.as_bytes()).unwrap_err().code;
    assert_eq!((code("{"), code("[]"), code(&" ".repeat(RECORD_MAX + 1))), (Code::BadJson, Code::BadData, Code::TooLarge));
}

#[test]
fn pm_waiting_is_one_number() {
    let read = |raw: &str| PmWaiting::read(raw.as_bytes()).map(|w| w.0).map_err(|r| r.code);
    assert_eq!(read(include_str!("../contract/pm/waiting.json")), Ok(3));
    assert_eq!(read(r#"{"waiting": 0, "new": true}"#), Ok(0));
    for raw in ["{}", "[]", r#"{"waiting": -1}"#, r#"{"waiting": "3"}"#, r#"{"waiting": 1.5}"#] {
        assert_eq!(read(raw), Err(Code::BadData), "{raw}");
    }
    assert_eq!((read("<html>"), read(&" ".repeat(WAITING_MAX + 1))), (Err(Code::BadJson), Err(Code::TooLarge)));
}
