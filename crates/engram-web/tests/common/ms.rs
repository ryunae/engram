//! 원고 화면 시험의 가짜 API: 프로젝트 목록(`GET /projects?all=1`), 원고 요약(`GET /ms/books`), 차례(`GET /ms/tree`),
//! 글 하나와 그 쪽(`GET /item`), 새 글(`POST /ms/add`), 옮기기(`POST /ms/move`), 고치기(`PUT /item`). 자료는 지어낸 것이다.
//! 읽기는 주인과 봇 토큰 모두 받고, 쓰기는 주인 토큰만 받는다. 받은 쓰기 본문은 `Calls` 에 적는다.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::{BOT_TOKEN, Calls, OWNER_TOKEN, Seen};

/// 장이 있는 원고, 회차로 쓰는 원고, 보관한 원고, 원고가 아닌 프로젝트.
pub const BOOK: i64 = 900;
pub const SERIAL: i64 = 940;
pub const KEPT: i64 = 950;
pub const NOT_BOOK: i64 = 960;
pub const BOOK_TITLE: &str = "바다 건너 편지";
pub const SERIAL_TITLE: &str = "주말 연재";
/// 원고 900 의 글: 장 둘, 장면 넷(하나는 제외, 하나는 긴 본문), 휴지통 장면 하나, 인물 시트와 그 아래 글.
pub const CH1: i64 = 910;
pub const SCENE: i64 = 911;
pub const OUT: i64 = 912;
pub const CH2: i64 = 920;
pub const STORM: i64 = 921;
pub const LONG: i64 = 922;
pub const TRASHED: i64 = 925;
pub const SHEET: i64 = 930;
pub const UNDER_SHEET: i64 = 931;
/// 원고 940 의 회차 둘.
pub const EP1: i64 = 941;
pub const EP2: i64 = 942;
/// 새 글 번호.
pub const MADE: i64 = 990;
/// 긴 본문의 쪽 수(다섯 쪽을 넘어 고치지 못한다).
pub const LONG_PARTS: i64 = 7;

pub const SCENE_BODY: &str = "새벽 안개가 부두를 덮었다.\n\n배는 아직 묶여 있었다.";
pub const STORM_BODY: &str = "바람이 먼저 왔다.";
pub const OUT_BODY: &str = "빼 둔 장면의 글.";
pub const EP1_BODY: &str = "첫 회 글.";
pub const EP2_BODY: &str = "둘째 회 글.";

pub fn long_part(n: i64) -> String {
    format!("긴 장면 {n}쪽 글.\n")
}

#[allow(clippy::too_many_arguments)]
fn row(id: i64, parent: i64, depth: i64, pos: i64, role: &str, title: &str, status: &str, extra: Value) -> Value {
    let mut r = json!({
        "id": id, "parent": parent, "depth": depth, "pos": pos, "title": title, "version": 3, "status": status, "role": role,
        "synopsis": null, "scene_status": null, "label": null, "include": null, "pov": null, "place": null, "episode_no": null,
        "chars_sp": 0, "target_chars": null, "published_at": null, "kids": 0, "counted": status != "cancelled",
        "edited_at": "2026-12-27T21:00:00+09:00", "cast": [], "setting": []
    });
    if let Value::Object(x) = extra {
        r.as_object_mut().unwrap().extend(x);
    }
    r
}

fn rows(book: i64) -> Vec<Value> {
    match book {
        BOOK => vec![
            row(CH1, BOOK, 1, 1, "chapter", "1장 출발", "active", json!({"kids": 2})),
            row(
                SCENE,
                CH1,
                2,
                1,
                "scene",
                "항구의 아침",
                "active",
                json!({"scene_status": "초고", "synopsis": "배가 떠나기 전 마지막 아침", "chars_sp": 1200}),
            ),
            row(OUT, CH1, 2, 2, "scene", "등대지기", "active", json!({"include": "제외", "counted": false, "chars_sp": 300})),
            row(CH2, BOOK, 1, 2, "chapter", "2장 바다", "active", json!({"kids": 2})),
            row(STORM, CH2, 2, 1, "scene", "폭풍 전야", "active", json!({"scene_status": "수정", "chars_sp": 600})),
            row(LONG, CH2, 2, 2, "scene", "긴 장면", "active", json!({"chars_sp": 300})),
            row(TRASHED, BOOK, 1, 3, "scene", "버린 장면", "cancelled", json!({})),
            row(SHEET, BOOK, 1, 4, "character", "선장", "active", json!({"kids": 1, "counted": false})),
            row(UNDER_SHEET, SHEET, 2, 1, "scene", "선장의 지난날", "active", json!({"counted": false})),
        ],
        SERIAL => vec![
            row(EP1, SERIAL, 1, 1, "episode", "떠나는 날", "active", json!({"episode_no": 1, "chars_sp": 400})),
            row(EP2, SERIAL, 1, 2, "episode", "2화 돌아온 편지", "active", json!({"episode_no": 2, "chars_sp": 500})),
        ],
        _ => Vec::new(),
    }
}

fn title_of(book: i64) -> &'static str {
    match book {
        BOOK => BOOK_TITLE,
        SERIAL => SERIAL_TITLE,
        _ => "",
    }
}

/// 글 하나(`GET /item` 모양). 장은 본문이 없다.
fn item(id: i64, title: &str, role: &str, body: &str, parts: i64, props: Value) -> Value {
    let mut p = json!({"role": role});
    if let Value::Object(x) = props {
        p.as_object_mut().unwrap().extend(x);
    }
    json!({
        "id": id, "version": 3, "kind": "note", "type": "원고 글", "status": "active", "title": title, "body": body,
        "body_parts": parts, "props": p, "tags": []
    })
}

fn start() -> BTreeMap<i64, Value> {
    let all = vec![
        item(CH1, "1장 출발", "chapter", "", 1, json!({})),
        item(SCENE, "항구의 아침", "scene", SCENE_BODY, 1, json!({"synopsis": "배가 떠나기 전 마지막 아침", "scene_status": "초고"})),
        item(OUT, "등대지기", "scene", OUT_BODY, 1, json!({"include": "제외"})),
        item(CH2, "2장 바다", "chapter", "", 1, json!({})),
        item(STORM, "폭풍 전야", "scene", STORM_BODY, 1, json!({"scene_status": "수정", "pov": "선장"})),
        item(LONG, "긴 장면", "scene", &long_part(1), LONG_PARTS, json!({})),
        item(EP1, "떠나는 날", "episode", EP1_BODY, 1, json!({"episode_no": 1})),
        item(EP2, "2화 돌아온 편지", "episode", EP2_BODY, 1, json!({"episode_no": 2})),
    ];
    all.into_iter().map(|i| (i["id"].as_i64().unwrap(), i)).collect()
}

fn projects() -> Value {
    json!([
        {"id": KEPT, "name": "보관한 이야기", "type": "원고", "stage": "보관"},
        {"id": BOOK, "name": BOOK_TITLE, "type": "원고", "stage": "진행"},
        {"id": NOT_BOOK, "name": "가게 일", "type": "프로젝트", "stage": "진행"},
        {"id": SERIAL, "name": SERIAL_TITLE, "type": "원고", "stage": null}
    ])
}

/// 원고 요약(고친 차례): 연재, 바다, 보관.
fn books() -> Value {
    json!({"items": [
        {"id": SERIAL, "name": SERIAL_TITLE, "episodes": 2, "episodes_full": 2, "total_chars_sp": 900, "by_status": {},
         "edited_at": "2026-12-28T09:00:00+09:00", "edited": 1},
        {"id": BOOK, "name": BOOK_TITLE, "episodes": 0, "episodes_full": 0, "total_chars_sp": 2100, "by_status": {},
         "edited_at": "2026-12-27T21:00:00+09:00", "edited": 2},
        {"id": KEPT, "name": "보관한 이야기", "episodes": 0, "episodes_full": 0, "total_chars_sp": 0, "by_status": {},
         "edited_at": "2026-11-02T10:00:00+09:00", "edited": 0}
    ]})
}

fn query<'a>(path: &'a str, k: &str) -> Option<&'a str> {
    path.split(['?', '&']).find_map(|p| p.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
}

fn refuse(status: u16, error: &str) -> Reply {
    Reply::json(status, &json!({ "error": error }))
}

fn tree(book: i64) -> Reply {
    if book == NOT_BOOK {
        return refuse(400, "not_manuscript");
    }
    let title = title_of(book);
    if title.is_empty() {
        return refuse(404, "not_found");
    }
    Reply::json(200, &json!({"root": {"id": book, "title": title, "version": 4}, "items": rows(book)}))
}

fn write(st: &mut BTreeMap<i64, Value>, method: &str, path: &str, body: &Value) -> Reply {
    match (method, path) {
        ("POST", "/ms/add") => {
            let parent = body["parent"].as_i64().unwrap_or(0);
            let known = [BOOK, SERIAL].contains(&parent) || st.contains_key(&parent);
            if !known || body["title"].as_str().unwrap_or("").is_empty() || body["actor"] != "user" {
                return refuse(422, "invalid_change");
            }
            Reply::json(200, &json!({"item": {"id": MADE, "title": body["title"]}, "replayed": false, "parent": parent}))
        }
        ("POST", "/ms/move") => {
            let (id, before) = (body["id"].as_i64().unwrap_or(0), body["before"].as_i64());
            if before == Some(id) || body.get("parent").is_none() {
                return refuse(422, "invalid_change");
            }
            Reply::json(200, &json!({"ok": true}))
        }
        ("PUT", "/item") => {
            let id = body["id"].as_i64().unwrap_or(0);
            let Some(it) = st.get_mut(&id) else { return refuse(404, "not_found") };
            if body["expected_version"] != it["version"] {
                return refuse(409, "version_conflict");
            }
            if body["actor"] != "user" {
                return refuse(403, "actor_mismatch");
            }
            if let Value::Object(ch) = &body["changes"] {
                for (k, v) in ch {
                    it[k.as_str()] = v.clone();
                }
            }
            it["version"] = json!(it["version"].as_i64().unwrap_or(0) + 1);
            Reply::json(200, &json!({"item": it}))
        }
        _ => refuse(404, "no_route"),
    }
}

/// 원고 가짜 API. 돌려주는 것: 서버, 읽은 경로와 토큰, 받은 쓰기.
pub fn ms_api() -> (Fake, Seen, Calls) {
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
        let id = |k: &str| query(&r.path, k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let v = match path {
            "/projects" if query(&r.path, "all") == Some("1") => projects(),
            "/ms/books" => books(),
            "/ms/tree" => return Some(tree(id("id"))),
            "/item" => {
                let Some(it) = st.get(&id("id")) else { return Some(refuse(404, "not_found")) };
                match id("part") {
                    0 | 1 => it.clone(),
                    n if n <= it["body_parts"].as_i64().unwrap_or(1) => {
                        json!({"id": it["id"], "version": it["version"], "body": long_part(n), "body_parts": it["body_parts"]})
                    }
                    _ => return Some(refuse(404, "not_found")),
                }
            }
            _ => return Some(refuse(404, "no_route")),
        };
        Some(Reply::json(200, &v))
    });
    (fake, seen, calls)
}
