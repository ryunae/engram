//! 리베레토 화면 시험(`libretto_pages.rs`, `browser_libretto.rs`)이 같이 쓰는 가짜 API 답과 화면 띄우기.

use std::path::Path;
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use engram_testkit::{Tmp, Value, json};

use super::Screen;
use super::board::{MAGICDNS, Routes, status, to_toml};
use super::board3::task_page_routes;

pub const EDIT: [(&str, &str); 2] = [("X-Engram-Edit", "1"), ("Content-Type", "application/json")];
pub const PRINT: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

pub fn state(on: bool) -> Value {
    json!({"on": on, "at": "2026-12-28T05:00:00+00:00", "actor": "user", "counts": {"sending": 0, "retry": 1, "off": 0, "stopped": 1, "done": 2, "cancelled": 0},
           "last_done": "2026-12-28T05:00:00+00:00", "last_error": null, "module": "libretto", "site": "https://lib.example", "token": true, "ready": true})
}

pub fn stopped() -> Value {
    json!({"id": 9, "item_id": 44, "item_version": 2, "state": "stopped", "title": "멈춘 노트", "body": "멈춘 본문", "tries": 3, "error": "bad_token",
           "status": 401, "detail": "", "tried_at": "2026-12-28T06:00:00+00:00", "item_now": {"version": 2, "title": "멈춘 노트"}})
}

pub fn done_row() -> Value {
    json!({"id": 7, "item_id": 43, "item_version": 3, "state": "done", "answer": "accepted", "title": "보낸 노트", "body": "보낸 본문", "doc": "d7",
           "url": "https://lib.example/admin/d7", "done_at": "2026-12-28T05:00:00+00:00", "item_now": {"version": 4, "title": "보낸 노트"}})
}

pub fn posts() -> Value {
    json!({"read_at": "2026-12-29T01:30:00+00:00", "reading": false, "error": null,
           "answer": {"from": "2026-12-22", "to": "2026-12-28", "posts": [
               {"doc": "d7", "rev": 1, "state": "published", "title": "보낸 노트", "page": "https://lib.example/p/d7", "admin": "https://lib.example/admin/d7",
                "published": "2026-12-28T06:00:00+00:00", "edited": null, "held": false, "blanks": [], "opens": 12},
               {"doc": null, "rev": 1, "state": "draft", "title": "리베레토에서 쓰는 글", "page": null, "admin": "https://lib.example/admin/x",
                "published": null, "edited": "2026-12-28T07:00:00+00:00", "held": false, "blanks": ["요약"], "opens": null}]}})
}

pub fn preview(id: i64, last: Value) -> Value {
    let resend = !last.is_null();
    json!({"item": {"id": id, "version": 4, "title": "보낼 노트", "kind": "note"}, "title": "보낼 노트", "body": "첫 줄\n고친 줄", "chars": 9, "print": PRINT,
           "images": [], "links": [], "people": [], "hidden": 0, "inner": 0, "lowered": 0, "marks": 0, "secret": false, "blocks": [], "on": true, "ready": true,
           "site": "https://lib.example", "open": null, "last": last, "same": false, "skipped": false,
           "diff": if resend { json!({"title": null, "pieces": [{"line": 2, "parts": [{"k": "del", "t": "옛 줄"}, {"k": "ins", "t": "고친 줄"}]}], "count": 1, "more": 0}) } else { Value::Null }})
}

pub fn routes() -> Routes {
    task_page_routes(json!({}))
        .set("/libretto", state(true))
        .set("/libretto/sends?open=1&limit=51", json!([stopped()]))
        .set("/libretto/sends?limit=100", json!([stopped(), done_row()]))
        .set("/libretto/posts?fresh=1", posts())
        .set("/libretto/resends?limit=51", json!([{"item_id": 43, "send": 7, "title": "보낸 노트", "doc": "d7", "edited_at": "2026-12-29T00:00:00+00:00", "changed": true, "skipped": false, "blocks": []}]))
        .set("/libretto/preview?id=42", preview(42, Value::Null))
        .set("/libretto/preview?id=43", preview(43, done_row()))
        .set("/libretto/posts?item=43", json!({"answer": {"posts": [posts()["answer"]["posts"][0].clone()]}}))
        .set("/libretto/send?id=9", stopped())
        .set("/libretto/send?id=7", done_row())
        .set("/libretto/resends?item=43", json!([{"item_id": 43, "send": 7, "changed": true, "skipped": false}]))
        .fail("/libretto/send?id=77", 404, json!({"error": "not_found"}))
        .set("/libretto/sends?item=42&limit=5", json!([]))
        .set("/libretto/resends?item=42", json!([]))
}

/// 가짜 API 와 화면. 설정에 주인 이름과 행위자 목록을 넣고(동작 손잡이가 주인 이름으로 보낸다) `more` 를 덧붙인다(예: `modules`).
/// 받은 POST 의 (길, 본문)을 남긴다.
pub struct Owned {
    pub screen: Screen,
    pub posts: Arc<Mutex<Vec<(String, Value)>>>,
    _fake: Fake,
    _dir: Tmp,
}

pub fn owned(more: Value) -> Owned {
    let posts = Arc::new(Mutex::new(Vec::new()));
    let got = posts.clone();
    let r = routes();
    let fake = Fake::start(move |req| {
        if req.method == "POST" {
            let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
            got.lock().unwrap().push((req.path.clone(), body));
            return Some(match req.path.as_str() {
                "/libretto/switch" => Reply::json(200, &json!({"module": "libretto", "on": false, "changed": true})),
                "/libretto/send" => Reply::json(409, &json!({"error": "send_changed"})),
                _ => Reply::json(400, &json!({"error": "bad_request"})),
            });
        }
        let (code, v) = r.0.get(&req.path).cloned().unwrap_or((400, json!({"error": "bad_request"})));
        Some(Reply::json(code, &v))
    });
    let mut raw = json!({"engram_url": fake.url(), "engram_allowed_hosts": [MAGICDNS], "status": {"tiles": []}, "owner_actor": "user", "engram_actors": ["user"]});
    for (k, v) in more.as_object().unwrap() {
        raw[k] = v.clone();
    }
    let Some(toml::Value::Table(raw)) = to_toml(&raw) else { unreachable!() };
    let dir = Tmp::new("libretto");
    let log = dir.join("stderr");
    let screen = Screen::start(&raw, Some(&status().to_string()), Path::new(&log), &[]);
    Owned { screen, posts, _fake: fake, _dir: dir }
}

impl Owned {
    /// 127.0.0.1 쪽(주인 기기)의 `(상태, 본문 글)`.
    pub fn get(&self, path: &str) -> (u16, String) {
        let (code, v) = super::send(self.screen.port(true), "GET", path, None, &[]);
        (code, v.as_str().map_or_else(|| v.to_string(), str::to_owned))
    }
}
