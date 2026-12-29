//! 프로젝트 화면 시험의 가짜 API: 목록(`GET /projects?subkinds=project,client,repo`), 별(`GET /stars`, 공용 가짜와 같은 별),
//! 프로젝트 하나(`GET /project?id=`), 변경 기록(`GET /changes`), 항목(`GET /item`), 틀(`GET /types`)과 쓰기(`POST /project`,
//! `PUT /item`, `POST /link`, `POST /link/remove`, `POST /capture`). 프로젝트와 거래처는 지어낸 것이다.
//! 읽기는 주인과 봇 토큰 모두 받고, 쓰기는 주인 토큰과 주인 이름표만 받는다.

use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::{BOT_TOKEN, Calls, OWNER_TOKEN, Seen, stars};

/// 글쓰기(고정한 큰 별)에 붙은 진행 중 프로젝트. 화면 시험이 여는 것.
pub const MAIN: i64 = 5801;
pub const MAIN_NAME: &str = "새 화면 만들기";
/// 아래 별 식단 기록에 붙은, 기록이 오래 없는 것(검토 카드 첫째).
pub const QUIET: &str = "식단 정리";
/// 별 없이 기록이 18일 없는 것(검토 카드 둘째).
pub const QUIET2: &str = "오래된 공부";
pub const PAUSED: &str = "쉬는 일";
pub const ENDED: &str = "끝난 일";
pub const BOOK: &str = "원고 하나";
pub const LATE: &str = "마감 지난 일";
pub const CLIENT: &str = "예시 거래처";
pub const REPO: &str = "예시/저장소";
/// 새로 만들면 받는 번호.
pub const MADE: i64 = 5830;
/// 글쓰기 별에 붙은 연결 번호.
pub const LINK: i64 = 9001;

fn row(id: i64, name: &str, sub: &str, status: &str, stage: &str, last: Option<&str>, path: Option<&str>) -> Value {
    json!({"id": id, "name": name, "subkind": sub, "type": null, "props": {}, "status": status, "stage": stage, "due": null,
           "todo": 0, "blocked": 0, "done": 0, "cancelled": 0, "last_at": last, "area_path": path})
}

/// `GET /projects?subkinds=project,client,repo&all=1&labels=1`(오늘은 2026-12-28).
pub fn project_lists() -> Value {
    let mut main = row(MAIN, MAIN_NAME, "project", "진행중", "진행중", Some("2026-12-27T21:00:00+09:00"), Some("글쓰기"));
    main["todo"] = json!(2);
    main["blocked"] = json!(1);
    main["done"] = json!(1);
    main["due"] = json!("2026-12-31");
    let mut late = row(5807, LATE, "project", "계획중", "계획중", None, Some("요리 연습"));
    late["due"] = json!("2026-12-20");
    let mut book = row(5806, BOOK, "project", "진행중", "진행중", None, Some("글쓰기"));
    book["type"] = json!("원고");
    json!({
        "project": [
            {"id": null, "name": "(없음)", "subkind": "project", "type": null, "props": {}, "status": null, "stage": null, "due": null,
             "todo": 3, "blocked": 0, "done": 0, "cancelled": 0, "last_at": null, "area_path": null},
            main,
            row(5802, QUIET, "project", "진행중", "진행중", Some("2026-12-01T10:00:00+09:00"), Some("요리 연습 \u{203a} 식단 기록")),
            row(5803, QUIET2, "project", "진행중", "진행중", Some("2026-12-10T10:00:00+09:00"), None),
            row(5804, PAUSED, "project", "보류", "보류", None, Some("글쓰기")),
            row(5805, ENDED, "project", "완료", "완료", None, None),
            book,
            late,
        ],
        "client": [row(5811, CLIENT, "client", "진행중", "진행중", None, Some("요리 연습 \u{203a} 식단 기록"))],
        "repo": [row(5821, REPO, "repo", "진행중", "진행중", None, None)]
    })
}

struct Store {
    version: i64,
    name: String,
    status: String,
    due: Value,
    summary: String,
    props: Value,
    /// 바로 붙은 별: (별 번호, 별 이름, 연결 번호).
    areas: Vec<(i64, String, i64)>,
    keys: Vec<(String, Value)>,
    next_link: i64,
}

fn start() -> Store {
    Store {
        version: 5,
        name: MAIN_NAME.to_owned(),
        status: "진행중".to_owned(),
        due: json!("2026-12-31"),
        summary: "옛 화면 기능을 새 화면으로 옮긴다".to_owned(),
        props: json!({"저장소": [REPO]}),
        areas: vec![(704, "글쓰기".to_owned(), LINK)],
        keys: Vec::new(),
        next_link: 9100,
    }
}

fn refuse(status: u16, error: &str) -> Reply {
    Reply::json(status, &json!({ "error": error }))
}

fn star_name(id: i64) -> Option<(String, Option<String>)> {
    let all = stars();
    let list = all["stars"].as_array().unwrap();
    let x = list.iter().find(|x| x["id"] == id)?;
    let parent = x["parent_id"].as_i64().and_then(|p| list.iter().find(|y| y["id"] == p)).map(|p| p["name"].as_str().unwrap().to_owned());
    Some((x["name"].as_str().unwrap().to_owned(), parent))
}

/// `GET /project?id=5801`(`core.project_page`). 요약은 API 처럼 300자에서 자른다.
fn page(st: &Store) -> Value {
    let areas: Vec<Value> = st
        .areas
        .iter()
        .map(|(id, name, link)| {
            let parent = star_name(*id).and_then(|x| x.1).map(|p| json!({"id": 701, "name": p}));
            json!({"id": id, "name": name, "link_id": link, "via": null, "parent": parent})
        })
        .collect();
    let task = |id: i64, title: &str, status: &str, day: Option<&str>| json!({"id": id, "kind": "task", "title": title, "status": status, "day": day, "version": 2, "project": MAIN_NAME});
    json!({
        "project": {"id": MAIN, "name": st.name, "subkind": "project", "type": null, "status": st.status,
                    "stage": if st.status == "보류" { "보류" } else { "진행중" }, "due": st.due, "summary": st.summary,
                    "props": st.props, "version": st.version, "areas": areas, "aliases": ["새 화면"],
                    "parent": null, "children": [{"id": 5809, "name": "하위 일", "subkind": "project", "status": "계획중", "stage": "계획중"}]},
        "notes": [{"id": 4201, "kind": "note", "title": "설계 메모", "type": null, "occurred_at": "2026-12-27T10:00:00+09:00", "created_by": "user"}],
        "journal": [{"id": 4301, "kind": "log", "title": "첫 작업", "type": null, "occurred_at": "2026-12-26T10:00:00+09:00", "created_by": "user"}],
        "events": [
            {"id": 4401, "kind": "event", "title": "검토 회의", "day": "2026-12-30", "starts_at": "15:00:00", "status": "active"},
            {"id": 4402, "kind": "event", "title": "지난 회의", "day": "2026-12-01", "starts_at": null, "status": "active"}
        ],
        "links": {"out": [], "in": [
            {"kind": "mention", "item": {"id": 4501, "kind": "note", "title": "언급한 노트", "status": "active"}},
            {"kind": "mention", "item": {"id": 4502, "kind": "note", "title": "지운 노트", "status": "cancelled"}}
        ]},
        "todo": [task(4601, "목록 화면", "todo", Some("2026-12-29")), task(4602, "화면 그림", "todo", None)],
        "blocked": [task(4603, "답 기다리기", "blocked", None)],
        "done": [task(4604, "시안", "done", None)],
        "cancelled": []
    })
}

fn person() -> Value {
    json!({"project": {"id": 901, "name": "예시 사람", "subkind": "person", "type": "사람", "status": "활성", "areas": [], "children": []},
           "notes": [], "journal": [], "events": [], "links": {"out": [], "in": []}, "todo": [], "blocked": [], "done": [], "cancelled": []})
}

fn area() -> Value {
    json!({"project": {"id": 711, "name": "식단 기록", "subkind": "area", "type": null, "status": "진행중",
                       "parent": {"id": 701, "name": "요리 연습", "subkind": "area"}, "areas": [], "children": []},
           "notes": [], "journal": [], "events": [], "links": {"out": [], "in": []}, "todo": [], "blocked": [], "done": [], "cancelled": []})
}

fn write(st: &mut Store, method: &str, path: &str, b: &Value) -> Reply {
    match (method, path) {
        ("POST", "/project") => {
            let name = b["name"].as_str().unwrap_or("");
            let key = b["source_key"].as_str().unwrap_or("").to_owned();
            if !key.starts_with("web:") || b["subkind"].as_str().is_none() {
                return refuse(400, "bad_request");
            }
            if name == MAIN_NAME || name == "글쓰기" {
                return Reply::json(409, &json!({"error": "alias_taken", "name": name, "candidates": []}));
            }
            let replayed = st.keys.iter().any(|(k, _)| *k == key);
            if !replayed {
                st.keys.push((key, b.clone()));
            }
            Reply::json(
                200,
                &json!({"document_id": 77, "replayed": replayed, "project": {"id": MADE, "name": name, "subkind": b["subkind"]}}),
            )
        }
        ("PUT", "/item") => {
            if b["id"] != json!(MAIN) {
                return refuse(404, "not_found");
            }
            if b["expected_version"] != json!(st.version) {
                return refuse(409, "version_conflict");
            }
            let c = &b["changes"];
            if let Some(t) = c["title"].as_str() {
                if t == "글쓰기" {
                    return refuse(409, "alias_taken");
                }
                st.name = t.to_owned();
            }
            if let Some(x) = c["status"].as_str() {
                st.status = x.to_owned();
            }
            if c.get("day").is_some() {
                st.due = c["day"].clone();
            }
            if let Some(x) = c["body"].as_str() {
                st.summary = x.to_owned();
            }
            if c.get("props").is_some() {
                st.props = c["props"].clone();
            }
            st.version += 1;
            Reply::json(200, &json!({"item": {"id": MAIN, "version": st.version}}))
        }
        ("POST", "/link") => {
            let to = b["to"].as_i64().unwrap_or(0);
            let Some((name, _)) = star_name(to) else { return refuse(422, "invalid_change") };
            if b["kind"] != "area" || b["from"] != json!(MAIN) {
                return refuse(400, "bad_request");
            }
            st.next_link += 1;
            st.areas.push((to, name, st.next_link));
            Reply::json(200, &json!({"id": st.next_link}))
        }
        ("POST", "/link/remove") => {
            let id = b["id"].as_i64().unwrap_or(0);
            let Some(i) = st.areas.iter().position(|a| a.2 == id) else { return refuse(404, "not_found") };
            st.areas.remove(i);
            Reply::json(200, &json!({"ok": true}))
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

/// 프로젝트 가짜 API. 돌려주는 것: 서버, 읽은 경로와 토큰, 받은 쓰기.
pub fn projects_api() -> (Fake, Seen, Calls) {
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
            "/projects" if q.contains("subkinds=project,client,repo") => project_lists(),
            "/stars" => stars(),
            "/project" if q.starts_with("id=5801") => page(&st),
            "/project" if q.starts_with("id=901") => person(),
            "/project" if q.starts_with("id=711") => area(),
            "/project" => return Some(refuse(404, "not_found")),
            "/changes" if q.starts_with("id=5801") => json!([
                {"occurred_at": "2026-12-27T21:00:00+09:00", "actor": "user", "version": 5, "changes": {"status": "진행중", "day": "2026-12-31"}},
                {"occurred_at": "2026-12-20T09:00:00+09:00", "actor": "user", "version": 1, "changes": {"title": MAIN_NAME}}
            ]),
            "/changes" => json!([]),
            "/item" if q.starts_with("id=5801") => json!({"id": MAIN, "kind": "project", "title": st.name, "status": st.status,
                                                         "body": st.summary, "body_parts": 1, "props": st.props, "version": st.version}),
            "/types" => json!([]),
            _ => return Some(refuse(404, "no_route")),
        };
        Some(Reply::json(200, &v))
    });
    (fake, seen, calls)
}
