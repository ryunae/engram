//! 원고 화면 시험의 가짜 API: 프로젝트 목록(`GET /projects?all=1`), 원고 요약(`GET /ms/books`), 차례(`GET /ms/tree`),
//! 글 하나와 그 쪽(`GET /item`), 자료(`GET /ms/library`), 새 글(`POST /ms/add`), 옮기기(`POST /ms/move`), 고치기(`PUT /item`),
//! 잇기와 끊기(`POST /link`, `POST /link/remove`), 스냅샷(`GET /ms/snapshots`, `/ms/snapshot`, `/ms/snapshot/compare`, `POST /ms/snapshot`,
//! `/ms/snapshot/rename`, `/ms/snapshot/restore`). 자료는 지어낸 것이다.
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
/// 자료집 둘(바다 세계는 원고 900 이 이었다)과 그 시트: 인물 둘(하나는 휴지통), 장소, 설정.
pub const SHELF: i64 = 970;
pub const SHELF2: i64 = 975;
pub const SHELF_TITLE: &str = "바다 세계";
pub const MATE: i64 = 971;
pub const ISLE: i64 = 972;
pub const RULE: i64 = 973;
pub const GONE_SHEET: i64 = 974;
/// 처음 있는 연결: 원고 900 에서 자료집 970, 장면 911 에서 인물 971.
pub const SHELF_LINK: i64 = 801;
pub const MATE_LINK: i64 = 802;
/// 새 글 번호.
pub const MADE: i64 = 990;
/// 긴 본문의 쪽 수(다섯 쪽을 넘어 고치지 못한다).
pub const LONG_PARTS: i64 = 7;

pub const SCENE_BODY: &str = "새벽 안개가 부두를 덮었다.\n\n배는 아직 묶여 있었다.";
pub const STORM_BODY: &str = "바람이 먼저 왔다.";
pub const OUT_BODY: &str = "빼 둔 장면의 글.";
pub const EP1_BODY: &str = "첫 회 글.";
pub const EP2_BODY: &str = "둘째 회 글.";

/// 스냅샷: 장면 911 의 둘(이름 있고 지금 글과 다른 것, 이름 없고 지금 글과 같은 것)과 다른 글(폭풍 전야)의 하나.
pub const SNAP_OLD: i64 = 501;
pub const SNAP_SAME: i64 = 502;
pub const SNAP_OTHER: i64 = 503;
pub const SNAP_LABEL: &str = "첫 초고";
pub const SNAP_OLD_BODY: &str = "새벽 안개가 부두를 덮었다.\n\n배는 이미 떠났다.";

type Snaps = Vec<Value>;

fn snap_row(id: i64, item: i64, label: &str, title: &str, body: &str, v: i64, at: &str) -> Value {
    json!({"id": id, "item_id": item, "taken_at": at, "actor": "user", "label": label, "title": title, "body": body,
           "memo": null, "item_version": v})
}

fn start_snaps() -> Snaps {
    vec![
        snap_row(SNAP_OLD, SCENE, SNAP_LABEL, "항구의 아침", SNAP_OLD_BODY, 2, "2026-12-27T21:05:00+09:00"),
        snap_row(SNAP_SAME, SCENE, "", "항구의 아침", SCENE_BODY, 3, "2026-12-28T13:20:00+09:00"),
        snap_row(SNAP_OTHER, STORM, "", "폭풍 전야", STORM_BODY, 3, "2026-12-28T13:25:00+09:00"),
    ]
}

/// 스냅샷 머리(본문 없이 글자 수와 낱말 수를 단다).
fn snap_head(x: &Value) -> Value {
    let body = x["body"].as_str().unwrap_or("").to_owned();
    let mut h = x.clone();
    h.as_object_mut().unwrap().remove("body");
    h["chars"] = json!(body.chars().filter(|c| !c.is_whitespace()).count());
    h["words"] = json!(body.split_whitespace().count());
    h
}

fn take(snaps: &mut Snaps, it: &Value, label: &str) -> Value {
    let id = snaps.iter().filter_map(|x| x["id"].as_i64()).max().unwrap_or(500) + 1;
    let row = snap_row(
        id,
        it["id"].as_i64().unwrap(),
        label,
        it["title"].as_str().unwrap(),
        it["body"].as_str().unwrap(),
        it["version"].as_i64().unwrap(),
        "2026-12-29T03:30:00+09:00",
    );
    snaps.push(row.clone());
    row
}

fn snap_read(st: &BTreeMap<i64, Value>, snaps: &Snaps, path: &str, id: i64, with_body: bool) -> Reply {
    match path {
        "/ms/snapshots" => {
            if !st.contains_key(&id) {
                return refuse(404, "not_found");
            }
            let mut all: Vec<Value> = snaps.iter().filter(|x| x["item_id"] == id).map(snap_head).collect();
            all.reverse();
            Reply::json(200, &json!(all))
        }
        "/ms/snapshot" => match snaps.iter().find(|x| x["id"] == id) {
            Some(x) if with_body => {
                let mut h = snap_head(x);
                h["body"] = x["body"].clone();
                h["body_parts"] = json!(1);
                Reply::json(200, &h)
            }
            _ => refuse(404, "not_found"),
        },
        _ => {
            let Some(x) = snaps.iter().find(|x| x["id"] == id) else { return refuse(404, "not_found") };
            let it = &st[&x["item_id"].as_i64().unwrap()];
            let same = x["body"] == it["body"];
            let mut from = x.clone();
            from.as_object_mut().unwrap().remove("body");
            let pieces = if same { json!([]) } else { json!([{"line": 1, "before": x["body"], "after": it["body"]}]) };
            let marks = if same { json!([]) } else { json!([null]) };
            Reply::json(
                200,
                &json!({"from": from, "to": {"item_id": it["id"], "title": it["title"], "item_version": it["version"]},
                        "same": same, "pieces": pieces, "marks": marks}),
            )
        }
    }
}

fn snap_write(st: &mut BTreeMap<i64, Value>, snaps: &mut Snaps, path: &str, body: &Value) -> Reply {
    if body["actor"] != "user" {
        return refuse(403, "actor_mismatch");
    }
    let id = body["id"].as_i64().unwrap_or(0);
    match path {
        "/ms/snapshot" => {
            let Some(it) = st.get(&id) else { return refuse(404, "not_found") };
            let row = take(snaps, it, body["label"].as_str().unwrap_or(""));
            Reply::json(200, &snap_head(&row))
        }
        "/ms/snapshot/rename" => {
            let label = body["label"].as_str().unwrap_or("");
            if label.chars().count() > 200 {
                return refuse(422, "invalid_change");
            }
            let Some(x) = snaps.iter_mut().find(|x| x["id"] == id) else { return refuse(404, "not_found") };
            x["label"] = json!(label);
            Reply::json(200, &snap_head(x))
        }
        _ => {
            let Some(old) = snaps.iter().find(|x| x["id"] == id).cloned() else { return refuse(404, "not_found") };
            let it = st.get_mut(&old["item_id"].as_i64().unwrap()).unwrap();
            if body["expected_version"] != it["version"] {
                return refuse(409, "version_conflict");
            }
            if it["body"] == old["body"] {
                return Reply::json(200, &json!({"item": it, "noop": true, "snapshot": null}));
            }
            let before = take(snaps, it, &format!("스냅샷 #{id} 되돌리기 전"));
            it["body"] = old["body"].clone();
            it["version"] = json!(it["version"].as_i64().unwrap() + 1);
            Reply::json(200, &json!({"item": it, "snapshot": snap_head(&before)}))
        }
    }
}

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
        SHELF => vec![
            row(MATE, SHELF, 1, 1, "character", "항해사", "active", json!({"counted": false, "chars_sp": 40})),
            row(ISLE, SHELF, 1, 2, "place", "등대섬", "active", json!({"counted": false})),
            row(RULE, SHELF, 1, 3, "lore", "바다 규칙", "active", json!({"counted": false, "chars_sp": 20})),
            row(GONE_SHEET, SHELF, 1, 4, "character", "버린 시트", "cancelled", json!({"counted": false})),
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
        SHELF => SHELF_TITLE,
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
        item(SHEET, "선장", "character", "말수가 적다.", 1, json!({})),
        item(MATE, "항해사", "character", "늘 웃는다.\n키가 크다.", 1, json!({})),
        item(ISLE, "등대섬", "place", "", 1, json!({})),
        item(RULE, "바다 규칙", "lore", "밤에는 배를 띄우지 않는다.", 1, json!({})),
        item(TRASHED, "버린 장면", "scene", "버린 글.", 1, json!({})),
    ];
    let mut all: BTreeMap<i64, Value> = all.into_iter().map(|i| (i["id"].as_i64().unwrap(), i)).collect();
    all.get_mut(&TRASHED).unwrap()["status"] = json!("cancelled");
    all
}

fn projects() -> Value {
    json!([
        {"id": KEPT, "name": "보관한 이야기", "type": "원고", "stage": "보관"},
        {"id": BOOK, "name": BOOK_TITLE, "type": "원고", "stage": "진행"},
        {"id": NOT_BOOK, "name": "가게 일", "type": "프로젝트", "stage": "진행"},
        {"id": SERIAL, "name": SERIAL_TITLE, "type": "원고", "stage": null},
        {"id": SHELF, "name": SHELF_TITLE, "type": "자료집", "stage": null},
        {"id": SHELF2, "name": "도시 자료", "type": "자료집", "stage": null},
        {"id": null, "name": "프로젝트 없음", "type": null, "stage": null}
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

/// 연결: (번호, 어디서, 어디로, 종류).
pub type Links = Vec<(i64, i64, i64, String)>;

fn start_links() -> Links {
    vec![(SHELF_LINK, BOOK, SHELF, "bookmark".into()), (MATE_LINK, SCENE, MATE, "cast".into())]
}

/// 그 그릇의 시트(`manuscript.sheets` 모양). `from` 이 있으면 그 글에서 건 연결을 붙인다.
fn sheets(st: &BTreeMap<i64, Value>, links: &Links, root: i64, from: Option<i64>) -> Value {
    let list: Vec<Value> = rows(root)
        .into_iter()
        .filter(|r| ["character", "place", "item", "lore"].contains(&r["role"].as_str().unwrap_or("")) && r["status"] != "cancelled")
        .map(|r| {
            let id = r["id"].as_i64().unwrap();
            let body = st.get(&id).and_then(|i| i["body"].as_str()).unwrap_or("").to_owned();
            let linked = from
                .and_then(|f| {
                    links.iter().find(|(_, a, b, k)| *a == f && *b == id && ["cast", "setting", "bookmark"].contains(&k.as_str()))
                })
                .map_or(Value::Null, |(l, _, _, k)| json!({"link": l, "kind": k}));
            json!({"id": id, "title": r["title"], "version": 3, "role": r["role"], "summary": body.lines().next().unwrap_or(""),
                   "chars": body.chars().count(), "linked": linked})
        })
        .collect();
    json!(list)
}

/// `GET /ms/library`: 원고 900 과 그 글, 연재 940, 자료집 970.
fn library(st: &BTreeMap<i64, Value>, links: &Links, at: i64) -> Reply {
    let in_book = |b: i64| b == at || rows(b).iter().any(|r| r["id"].as_i64() == Some(at));
    let root = [BOOK, SERIAL, SHELF].into_iter().find(|b| in_book(*b));
    let Some(root) = root else { return refuse(404, "not_found") };
    let from = (at != root).then_some(at);
    let kind = if root == SHELF { "자료집" } else { "원고" };
    let libraries: Vec<Value> = if root == SHELF {
        Vec::new()
    } else {
        links
            .iter()
            .filter(|(_, a, b, k)| *a == root && k == "bookmark" && [SHELF, SHELF2].contains(b))
            .map(|(l, _, b, _)| {
                let title = if *b == SHELF { SHELF_TITLE } else { "도시 자료" };
                json!({"id": b, "title": title, "version": 2, "link": l, "books": [{"id": SERIAL, "title": SERIAL_TITLE}],
                       "sheets": sheets(st, links, *b, from)})
            })
            .collect()
    };
    let local = if root == SHELF { json!([]) } else { sheets(st, links, root, from) };
    Reply::json(
        200,
        &json!({"id": at, "book": {"id": root, "title": title_of(root), "type": kind}, "libraries": libraries, "local": local}),
    )
}

fn write(st: &mut BTreeMap<i64, Value>, links: &mut Links, snaps: &mut Snaps, method: &str, path: &str, body: &Value) -> Reply {
    match (method, path) {
        ("POST", "/ms/snapshot" | "/ms/snapshot/rename" | "/ms/snapshot/restore") => snap_write(st, snaps, path, body),
        ("POST", "/link") => {
            let (from, to) = (body["from"].as_i64().unwrap_or(0), body["to"].as_i64().unwrap_or(0));
            if body["actor"] != "user" || from == 0 || to == 0 {
                return refuse(422, "invalid_change");
            }
            let id = links.iter().map(|l| l.0).max().unwrap_or(800) + 1;
            links.push((id, from, to, body["kind"].as_str().unwrap_or("").to_owned()));
            Reply::json(200, &json!({"id": id}))
        }
        ("POST", "/link/remove") => {
            let id = body["id"].as_i64().unwrap_or(0);
            let Some(i) = links.iter().position(|l| l.0 == id) else { return refuse(404, "not_found") };
            links.remove(i);
            Reply::json(200, &json!({"id": id}))
        }
        ("POST", "/ms/add") => {
            let parent = body["parent"].as_i64().unwrap_or(0);
            let known = [BOOK, SERIAL, SHELF].contains(&parent) || st.contains_key(&parent);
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
    let links = Arc::new(Mutex::new(start_links()));
    let snaps = Arc::new(Mutex::new(start_snaps()));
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
        let mut ln = links.lock().unwrap();
        let mut sn = snaps.lock().unwrap();
        if r.method != "GET" {
            if !owner {
                return Some(refuse(403, "token_scope"));
            }
            let body = r.json();
            record.lock().unwrap().push((r.method.clone(), r.path.clone(), auth.clone(), body.clone()));
            return Some(write(&mut st, &mut ln, &mut sn, &r.method, path, &body));
        }
        let id = |k: &str| query(&r.path, k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let v = match path {
            "/projects" if query(&r.path, "all") == Some("1") => projects(),
            "/ms/books" => books(),
            "/ms/tree" => return Some(tree(id("id"))),
            "/ms/library" => return Some(library(&st, &ln, id("id"))),
            "/ms/snapshots" | "/ms/snapshot/compare" => return Some(snap_read(&st, &sn, path, id("id"), false)),
            "/ms/snapshot" => return Some(snap_read(&st, &sn, path, id("id"), id("part") == 1)),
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
