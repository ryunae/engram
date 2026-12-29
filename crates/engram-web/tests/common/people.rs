//! 사람과 장소 화면 시험의 가짜 API: 목록(`GET /projects?subkinds=person,place,client,project&all=1`), 사람 하나
//! (`GET /project?id=`), 변경 기록(`GET /changes`), 틀(`GET /types`)과 쓰기(`POST /project`, `PUT /item`, `POST /capture`).
//! 사람, 장소, 거래처는 지어낸 것이다. 읽기는 주인과 봇 토큰 모두 받고, 쓰기는 주인 토큰과 주인 이름표만 받는다.

use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::projects::{CLIENT, MAIN, MAIN_NAME};
use super::{BOT_TOKEN, Calls, OWNER_TOKEN, Seen};

/// 거래처에 속한, 어제 이어진 사람(화면 시험이 여는 것).
pub const PERSON: i64 = 5901;
pub const PERSON_NAME: &str = "박서연";
/// 프로젝트에 속한, 막힌 일이 있는 사람.
pub const SECOND: &str = "김지훈";
/// 이은 적 없는 사람.
pub const NEVER: &str = "이도윤";
/// 보관한 사람.
pub const KEPT: i64 = 5904;
pub const KEPT_NAME: &str = "정민재";
pub const PLACE: i64 = 5911;
pub const PLACE_NAME: &str = "동네 카페";
/// 끝난 거래처(소속 고르기에 없다).
pub const OLD_CLIENT: &str = "끝난 거래처";
/// 새로 만들면 받는 번호.
pub const MADE: i64 = 5930;
pub const MEMO: &str = "원장. 화요일 오전 통화가 편함";

fn row(id: i64, name: &str, sub: &str, status: &str, stage: &str, last: Option<&str>, props: Value) -> Value {
    json!({"id": id, "name": name, "subkind": sub, "type": null, "props": props, "status": status, "stage": stage, "due": null,
           "todo": 0, "blocked": 0, "done": 0, "cancelled": 0, "last_at": last})
}

struct Store {
    version: i64,
    name: String,
    status: String,
    props: Value,
    keys: Vec<String>,
}

fn start() -> Store {
    Store {
        version: 3,
        name: PERSON_NAME.to_owned(),
        status: "활성".to_owned(),
        props: json!({"소속": 5811, "메모": MEMO, "별명": "서연"}),
        keys: Vec::new(),
    }
}

/// `GET /projects?subkinds=person,place,client,project&all=1`(오늘은 2026-12-28).
fn lists(st: &Store) -> Value {
    let mut first = row(PERSON, &st.name, "person", &st.status, "진행중", Some("2026-12-27T21:00:00+09:00"), st.props.clone());
    first["type"] = json!("사람");
    first["todo"] = json!(1);
    if st.status == "보관" {
        first["stage"] = json!("보관");
    }
    let mut second = row(5902, SECOND, "person", "활성", "진행중", Some("2026-12-20T10:00:00+09:00"), json!({"소속": MAIN}));
    second["blocked"] = json!(1);
    json!({
        "person": [
            first,
            second,
            row(5903, NEVER, "person", "활성", "진행중", None, json!({})),
            row(KEPT, KEPT_NAME, "person", "보관", "보관", Some("2026-11-01T10:00:00+09:00"), json!({"소속": 5811})),
        ],
        "place": [row(PLACE, PLACE_NAME, "place", "활성", "진행중", Some("2026-12-26T10:00:00+09:00"), json!({"메모": "창가 자리"}))],
        "client": [
            row(5811, CLIENT, "client", "진행중", "진행중", None, json!({})),
            row(5812, OLD_CLIENT, "client", "완료", "완료", None, json!({})),
        ],
        "project": [
            {"id": null, "name": "(없음)", "subkind": "project", "type": null, "props": {}, "status": null, "stage": null, "due": null,
             "todo": 3, "blocked": 0, "done": 0, "cancelled": 0, "last_at": null},
            row(MAIN, MAIN_NAME, "project", "진행중", "진행중", None, json!({})),
        ]
    })
}

fn refuse(status: u16, error: &str) -> Reply {
    Reply::json(status, &json!({ "error": error }))
}

fn task(id: i64, title: &str, status: &str, day: Option<&str>, project: Option<&str>) -> Value {
    json!({"id": id, "kind": "task", "title": title, "status": status, "day": day, "version": 2, "project": project})
}

/// `GET /project?id=5901`(`core.project_page`, with 로 이어진 것).
fn person(st: &Store) -> Value {
    json!({
        "project": {"id": PERSON, "name": st.name, "subkind": "person", "type": "사람", "status": st.status,
                    "stage": if st.status == "보관" { "보관" } else { "진행중" }, "due": null, "summary": "", "props": st.props,
                    "version": st.version, "areas": [], "aliases": [], "parent": null, "children": []},
        "notes": [{"id": 4804, "kind": "note", "title": "통화 메모", "type": null, "occurred_at": "2026-12-27T10:00:00+09:00", "created_by": "user"}],
        "journal": [],
        "events": [
            {"id": 4803, "kind": "event", "title": "월간 미팅", "day": "2027-01-06", "starts_at": "10:00:00", "status": "active"},
            {"id": 4806, "kind": "event", "title": "지난 미팅", "day": "2026-12-02", "starts_at": null, "status": "active"}
        ],
        "links": {"out": [], "in": [
            {"kind": "mention", "item": {"id": 4805, "kind": "note", "title": "언급한 노트", "status": "active"}}
        ]},
        "todo": [task(4801, "1월 포스팅", "todo", Some("2026-12-31"), Some(CLIENT))],
        "blocked": [],
        "done": [task(4802, "12월 보고", "done", None, Some(CLIENT))],
        "cancelled": []
    })
}

fn bare(id: i64, name: &str, sub: &str, status: &str, stage: &str, events: Value) -> Value {
    json!({"project": {"id": id, "name": name, "subkind": sub, "type": if sub == "place" { "장소" } else { "사람" },
                       "status": status, "stage": stage, "props": {}, "version": 1, "areas": [], "aliases": [], "children": []},
           "notes": [], "journal": [], "events": events, "links": {"out": [], "in": []},
           "todo": [task(4812, "자리 예약", "todo", None, None)], "blocked": [], "done": [], "cancelled": []})
}

fn write(st: &mut Store, method: &str, path: &str, b: &Value) -> Reply {
    match (method, path) {
        ("POST", "/project") => {
            let name = b["name"].as_str().unwrap_or("");
            let key = b["source_key"].as_str().unwrap_or("").to_owned();
            if !key.starts_with("web:") || !matches!(b["subkind"].as_str(), Some("person" | "place")) {
                return refuse(400, "bad_request");
            }
            if name == PERSON_NAME || name == MAIN_NAME {
                return Reply::json(409, &json!({"error": "alias_taken", "name": name, "candidates": []}));
            }
            let replayed = st.keys.contains(&key);
            if !replayed {
                st.keys.push(key);
            }
            Reply::json(
                200,
                &json!({"document_id": 77, "replayed": replayed, "project": {"id": MADE, "name": name, "subkind": b["subkind"]}}),
            )
        }
        ("PUT", "/item") => {
            let id = b["id"].as_i64().unwrap_or(0);
            if id == KEPT {
                return Reply::json(200, &json!({"item": {"id": KEPT, "version": 2}}));
            }
            if id != PERSON {
                return refuse(404, "not_found");
            }
            if b["expected_version"] != json!(st.version) {
                return refuse(409, "version_conflict");
            }
            let c = &b["changes"];
            if let Some(t) = c["title"].as_str() {
                if t == MAIN_NAME {
                    return refuse(409, "alias_taken");
                }
                st.name = t.to_owned();
            }
            if let Some(x) = c["status"].as_str() {
                st.status = x.to_owned();
            }
            if c.get("props").is_some() {
                if c["props"]["소속"] == json!(4242) {
                    return refuse(422, "invalid_props");
                }
                st.props = c["props"].clone();
            }
            st.version += 1;
            Reply::json(200, &json!({"item": {"id": PERSON, "version": st.version}}))
        }
        ("POST", "/capture") => {
            let it = &b["items"][0];
            if !b["source_key"].as_str().unwrap_or("").starts_with("web:") || b["said_by"] != "user" {
                return refuse(400, "bad_request");
            }
            Reply::json(
                200,
                &json!({"document_id": 78, "replayed": false,
                        "items": [{"id": 4700, "kind": it["kind"], "title": it["title"], "status": "todo", "version": 1}]}),
            )
        }
        _ => refuse(404, "no_route"),
    }
}

/// 사람과 장소 가짜 API. 돌려주는 것: 서버, 읽은 경로와 토큰, 받은 쓰기.
pub fn people_api() -> (Fake, Seen, Calls) {
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let calls: Calls = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::new(Mutex::new(start()));
    let (log, record) = (seen.clone(), calls.clone());
    let fake = Fake::start(move |r| {
        let auth = r.header("Authorization").map(str::to_owned);
        log.lock().unwrap().push((r.path.clone(), auth.clone()));
        let owner = auth.as_deref() == Some(&format!("Bearer {OWNER_TOKEN}")[..]);
        let bot = auth.as_deref() == Some(&format!("Bearer {BOT_TOKEN}")[..]);
        if !owner && !bot {
            return Some(refuse(401, "bad_token"));
        }
        let path = r.path.split('?').next().unwrap_or("");
        let mut st = store.lock().unwrap();
        if r.method != "GET" {
            if !owner {
                return Some(refuse(403, "token_scope"));
            }
            let body = r.json();
            record.lock().unwrap().push((r.method.clone(), r.path.clone(), auth.clone(), body.clone()));
            if body["actor"] != "user" {
                return Some(refuse(403, "actor_mismatch"));
            }
            return Some(write(&mut st, &r.method, path, &body));
        }
        let q = r.path.split_once('?').map_or("", |(_, q)| q).to_owned();
        let v = match path {
            "/projects" if q.contains("subkinds=person,place,client,project") => lists(&st),
            "/project" if q.starts_with("id=5901") => person(&st),
            "/project" if q.starts_with("id=5904") => bare(KEPT, KEPT_NAME, "person", "보관", "보관", json!([])),
            "/project" if q.starts_with("id=5911") => bare(
                PLACE,
                PLACE_NAME,
                "place",
                "활성",
                "진행중",
                json!([{"id": 4811, "kind": "event", "title": "모임", "day": "2026-12-30", "starts_at": "19:00:00", "status": "active"}]),
            ),
            "/project" if q.starts_with("id=5801") => {
                json!({"project": {"id": MAIN, "name": MAIN_NAME, "subkind": "project", "status": "진행중"}})
            }
            "/project" => return Some(refuse(404, "not_found")),
            "/changes" if q.starts_with("id=5901") => json!([
                {"occurred_at": "2026-12-27T21:00:00+09:00", "actor": "user", "version": 3, "changes": {"props": {"메모": MEMO}}},
                {"occurred_at": "2026-12-27T20:00:00+09:00", "actor": "user", "item_id": 4801, "kind": "task", "title": "1월 포스팅", "version": 1, "changes": {}},
                {"occurred_at": "2026-12-20T09:00:00+09:00", "actor": "user", "version": 1, "changes": {"title": PERSON_NAME}}
            ]),
            "/changes" => json!([]),
            "/types" => json!([
                {"name": "사람", "statuses": [{"value": "활성", "stage": "진행중"}, {"value": "보관", "stage": "보관"}]},
                {"name": "장소", "statuses": [{"value": "활성", "stage": "진행중"}, {"value": "보관", "stage": "보관"}]}
            ]),
            _ => return Some(refuse(404, "no_route")),
        };
        Some(Reply::json(200, &v))
    });
    (fake, seen, calls)
}
