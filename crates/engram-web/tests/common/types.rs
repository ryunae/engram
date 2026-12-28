//! 노트 틀 화면 시험의 가짜 API: 틀 목록(`GET /types`), 틀 쓰기(`PUT /type`, `core.put_type` 처럼 판을 견주고 올린다),
//! 본문 틀(`POST /type/body`). 틀과 칸은 지어낸 것이다. 읽기는 주인과 봇 토큰 모두 받고, 쓰기는 주인 토큰과 주인 이름표만 받는다.

use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::{BOT_TOKEN, Calls, OWNER_TOKEN, Seen};

/// 고칠 수 있는 노트 틀(칸 셋, 본문 틀 있음), 칸 없는 노트 틀, 이름에 빈칸과 점이 있는 틀, 루틴, 프로젝트 틀.
pub const BOOK: &str = "독서 기록";
pub const EMPTY: &str = "회의";
pub const DOTTED: &str = "책.md 메모";
pub const ROUTINE: &str = "루틴";
pub const CLIENT: &str = "고객";
/// 이 틀은 칸을 바꾸면 그 틀을 쓰는 노트와 어긋난다(`type_in_use`).
pub const STRICT: &str = "엄격";

fn start() -> Vec<Value> {
    vec![
        json!({"name": CLIENT, "kind": "project", "subkinds": ["client"], "statuses": [], "version": 2, "body": "",
               "props": [{"name": "담당", "format": "text"}]}),
        json!({"name": EMPTY, "kind": "note", "subkinds": [], "statuses": [], "version": 1, "body": "", "props": []}),
        json!({"name": BOOK, "kind": "note", "subkinds": [], "statuses": [], "version": 3, "body": "# {{title}}\n{{date}}",
               "props": [
                   {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"], "required": true},
                   {"name": "쪽", "format": "number"},
                   {"name": "아무", "format": "select"}]}),
        json!({"name": ROUTINE, "kind": "note", "subkinds": [], "statuses": [], "version": 1, "body": "",
               "props": [{"name": "r1", "label": "물", "format": "check"}]}),
        json!({"name": DOTTED, "kind": "note", "subkinds": [], "statuses": [], "version": 1, "body": "", "props": []}),
        json!({"name": STRICT, "kind": "note", "subkinds": [], "statuses": [], "version": 1, "body": "", "props": []}),
    ]
}

fn refuse(status: u16, error: &str) -> Reply {
    Reply::json(status, &json!({ "error": error }))
}

fn write(st: &mut Vec<Value>, method: &str, path: &str, body: &Value) -> Reply {
    if body["actor"] != "user" {
        return refuse(403, "actor_mismatch");
    }
    let name = body["name"].as_str().unwrap_or("");
    match (method, path) {
        ("PUT", "/type") => {
            if name.is_empty() || body["kind"] != "note" || !body["props"].is_array() {
                return refuse(422, "invalid_type");
            }
            match st.iter_mut().find(|t| t["name"] == name) {
                None if body["expected_version"].is_null() => {
                    st.push(json!({"name": name, "kind": "note", "subkinds": [], "statuses": [], "version": 1, "body": "",
                                   "props": body["props"]}));
                    Reply::json(200, &json!({"name": name, "version": 1}))
                }
                Some(t) if t["version"] == body["expected_version"] => {
                    if name == STRICT {
                        return refuse(409, "type_in_use");
                    }
                    let v = t["version"].as_i64().unwrap_or(0) + 1;
                    t["version"] = json!(v);
                    t["props"] = body["props"].clone();
                    Reply::json(200, &json!({"name": name, "version": v}))
                }
                _ => refuse(409, "version_conflict"),
            }
        }
        ("POST", "/type/body") => match st.iter_mut().find(|t| t["name"] == name) {
            Some(t) => {
                t["body"] = body["body"].clone();
                Reply::json(200, &json!({"ok": true}))
            }
            None => refuse(404, "not_found"),
        },
        _ => refuse(404, "no_route"),
    }
}

/// 틀 가짜 API. 돌려주는 것: 서버, 읽은 경로와 토큰, 받은 쓰기.
pub fn types_api() -> (Fake, Seen, Calls) {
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
            return Some(write(&mut st, &r.method, path, &body));
        }
        match path {
            "/types" => Some(Reply::json(200, &Value::Array(st.clone()))),
            _ => Some(refuse(404, "no_route")),
        }
    });
    (fake, seen, calls)
}
