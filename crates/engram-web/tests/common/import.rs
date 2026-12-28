//! 노트 파일 가져오기 시험의 가짜 API: 접수(`POST /capture`)만 받는다. 같은 열쇠에 같은 글이면 새로 만들지 않고(`replayed`, 200),
//! 휴지통에 보낸 노트는 그 상태로 돌려준다. 본문에 `비밀표시` 가 있으면 422 `secret`, `API멈춤` 이 있으면 503 으로 거절한다.
//! 쓰기는 주인 토큰과 주인 이름표만 받는다. 글은 모두 지어낸 것이다.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::{Calls, OWNER_TOKEN};

#[derive(Default)]
pub struct Store {
    pub items: Vec<Value>,
    keys: HashMap<String, (String, usize)>,
}

pub type Shared = Arc<Mutex<Store>>;

/// 만든 노트 하나를 휴지통에 보낸다(제목으로 찾는다).
pub fn trash(store: &Shared, title: &str) {
    let mut st = store.lock().unwrap();
    let it = st.items.iter_mut().find(|i| i["title"] == title).unwrap_or_else(|| panic!("{title} 없음"));
    it["status"] = json!("cancelled");
}

fn refuse(status: u16, error: &str) -> Reply {
    Reply::json(status, &json!({ "error": error }))
}

fn capture(st: &mut Store, body: &Value) -> Reply {
    if body["actor"] != "user" || body["said_by"] != "user" {
        return refuse(403, "actor_mismatch");
    }
    let it = &body["items"][0];
    let text = it["body"].as_str().unwrap_or("");
    if text.contains("비밀표시") {
        return refuse(422, "secret");
    }
    if text.contains("API멈춤") {
        return refuse(503, "unavailable");
    }
    let key = body["source_key"].as_str().unwrap_or("").to_owned();
    let payload = body["items"].to_string();
    if let Some((p, at)) = st.keys.get(&key) {
        if *p != payload {
            return refuse(409, "source_key_reused");
        }
        return Reply::json(200, &json!({"document_id": at + 1, "replayed": true, "items": [st.items[*at]]}));
    }
    let id = 5000 + st.items.len();
    st.items.push(json!({"id": id, "kind": "note", "title": it["title"], "status": "active", "version": 1,
                         "body": it["body"], "tags": it["tags"]}));
    let at = st.items.len() - 1;
    st.keys.insert(key, (payload, at));
    Reply::json(201, &json!({"document_id": at + 1, "replayed": false, "items": [st.items[at]]}))
}

/// 가져오기 가짜 API. 돌려주는 것: 서버, 받은 쓰기, 만든 노트.
pub fn import_api() -> (Fake, Calls, Shared) {
    let calls: Calls = Arc::new(Mutex::new(Vec::new()));
    let store: Shared = Arc::new(Mutex::new(Store::default()));
    let (record, st) = (calls.clone(), store.clone());
    let fake = Fake::start(move |r| {
        let auth = r.header("Authorization").map(str::to_owned);
        let path = r.path.split('?').next().unwrap_or("").to_owned();
        if r.method == "GET" {
            return Some(refuse(404, "no_route"));
        }
        if auth.as_deref() != Some(&format!("Bearer {OWNER_TOKEN}")[..]) {
            return Some(refuse(403, "token_scope"));
        }
        let body = r.json();
        record.lock().unwrap().push((r.method.clone(), r.path.clone(), auth.clone(), body.clone()));
        match (r.method.as_str(), path.as_str()) {
            ("POST", "/capture") => Some(capture(&mut st.lock().unwrap(), &body)),
            _ => Some(refuse(404, "no_route")),
        }
    });
    (fake, calls, store)
}

/// 양식 본문(multipart, 경계 `B`): 파일 여럿(칸 `files`, 이름, 형식, 바이트)과 글 칸 `tags`.
pub const B: &str = "----import0b0undary";

pub fn multipart(files: &[(&str, &str, &[u8])], tags: &str) -> Vec<u8> {
    let mut b = Vec::new();
    for (name, mime, data) in files {
        b.extend_from_slice(
            format!("--{B}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n")
                .as_bytes(),
        );
        b.extend_from_slice(data);
        b.extend_from_slice(b"\r\n");
    }
    b.extend_from_slice(format!("--{B}\r\nContent-Disposition: form-data; name=\"tags\"\r\n\r\n{tags}\r\n--{B}--\r\n").as_bytes());
    b
}
