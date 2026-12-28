//! 기억 화면 시험의 가짜 API: 기억 목록(`GET /memories`), 봇에게 줄 글(`GET /brief?outside=1`), 봇마다 읽은 때(`GET /brief/reads`),
//! 기억 하나(`GET /item`)와 그 쓰기(`PUT /item` 의 태그와 상태, `POST /link` 의 대체 연결). 자료는 지어낸 것이다.
//! 읽기는 주인과 봇 토큰 모두 받고, 쓰기는 주인 토큰만 받는다(DB 의 기억 확인 규칙처럼 봇이면 403 `memory_owner_only`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::{BOT_TOKEN, Calls, OWNER_TOKEN, Seen};

/// 제안 넷: 비슷한 확인한 기억이 있는 것(본문이 길다), 봇이 짐작한 것, 지시처럼 보이는 것, 옛 기억을 대체하는 것.
pub const LIKE: i64 = 801;
pub const GUESSED: i64 = 802;
pub const ORDERLIKE: i64 = 803;
pub const REPLACES: i64 = 804;
/// 확인한 기억 셋: 고정한 것(제안 801 과 비슷함), 대체될 것, 숨긴 프로젝트 전용.
pub const PINNED: i64 = 811;
pub const OLD: i64 = 812;
pub const HIDDEN: i64 = 813;
/// 같은 쪽에 없는 기억(할 일).
pub const NOT_MEMORY: i64 = 111;

const TRIAGE: &str = "확인필요";

fn long_body() -> String {
    let line = "회의 중이거나 이동 중일 때가 많아서 아침 시간에는 긴 설명보다 결론과 다음 할 일만 먼저 받고 싶다고 여러 번 말함. ";
    line.repeat(9).trim_end().to_owned()
}

#[allow(clippy::too_many_arguments)]
fn mem(id: i64, title: &str, body: &str, kind: &str, by: &str, at: &str, proposal: bool, props: Value, areas: &[(i64, &str)]) -> Value {
    let mut tags = vec![json!("지식")];
    if proposal {
        tags.push(json!(TRIAGE));
    }
    let mut p = json!({"종류": kind});
    if let Value::Object(extra) = props {
        p.as_object_mut().unwrap().extend(extra);
    }
    json!({
        "id": id, "version": 3, "kind": "note", "type": "기억", "status": "active", "title": title, "body": body,
        "tags": tags, "props": p, "created_by": by, "occurred_at": at, "hidden": false, "project": null,
        "areas": areas.iter().map(|(i, n)| json!({"id": i, "name": n})).collect::<Vec<_>>(),
        "supersedes": [], "superseded_by": [], "like": []
    })
}

fn start() -> BTreeMap<i64, Value> {
    let home = [(21, "집")];
    let shop = [(22, "가게")];
    let mut like = mem(LIKE, "아침에는 짧게 답하기", &long_body(), "선호", "helper", "2026-12-28T08:10:00+09:00", true, json!({}), &home);
    like["like"] = json!([{"id": PINNED, "title": "답은 짧게", "kind": "선호", "confirmed": true}]);
    let guessed = mem(
        GUESSED,
        "주말에는 산책을 한다",
        "토요일 아침 기록이 산책 이야기라 그렇게 봄",
        "사실",
        "helper",
        "2026-12-27T21:00:00+09:00",
        true,
        json!({"출처": "봇이 짐작함"}),
        &home,
    );
    let order = mem(
        ORDERLIKE,
        "배포 전에는 반드시 확인 받기",
        "운영에 올리기 전에 주인에게 묻는다",
        "절차",
        "otherbot",
        "2026-12-26T10:00:00+09:00",
        true,
        json!({}),
        &shop,
    );
    let mut replaces = mem(
        REPLACES,
        "회의는 수요일",
        "화요일 회의가 수요일로 옮겨짐",
        "결정",
        "helper",
        "2026-12-28T09:00:00+09:00",
        true,
        json!({}),
        &shop,
    );
    replaces["supersedes"] = json!([{"id": OLD, "title": "회의는 화요일"}]);
    let pinned =
        mem(PINNED, "답은 짧게", "길게 쓰지 말고 요점만", "선호", "user", "2026-12-20T09:00:00+09:00", false, json!({"고정": true}), &home);
    let mut old = mem(OLD, "회의는 화요일", "매주 화요일 오전", "결정", "user", "2026-11-02T09:00:00+09:00", false, json!({}), &shop);
    old["superseded_by"] = json!([{"id": REPLACES, "title": "회의는 수요일"}]);
    let mut hidden = mem(
        HIDDEN,
        "가게 앱은 금요일에 올린다",
        "주말 손님 전에 올림",
        "사실",
        "helper",
        "2026-12-10T09:00:00+09:00",
        false,
        json!({"프로젝트 전용": true}),
        &[],
    );
    hidden["hidden"] = json!(true);
    hidden["project"] = json!("가게 앱");
    [like, guessed, order, replaces, pinned, old, hidden].into_iter().map(|m| (m["id"].as_i64().unwrap(), m)).collect()
}

fn is_proposal(m: &Value) -> bool {
    m["tags"].as_array().is_some_and(|t| t.iter().any(|x| x == TRIAGE))
}

/// `core.memory_list` 모양(살아 있는 기억만, 제안 먼저 새것부터, 그다음 확인한 기억 새것부터).
fn list(st: &BTreeMap<i64, Value>) -> Value {
    let mut live: Vec<&Value> = st.values().filter(|m| m["status"] == "active").collect();
    live.sort_by(|a, b| (!is_proposal(a), b["occurred_at"].as_str()).cmp(&(!is_proposal(b), a["occurred_at"].as_str())));
    let items: Vec<Value> = live
        .iter()
        .map(|m| {
            json!({
                "id": m["id"], "version": m["version"], "title": m["title"], "body": m["body"], "tags": m["tags"], "props": m["props"],
                "by": m["created_by"], "occurred_at": m["occurred_at"], "confirmed": !is_proposal(m), "areas": m["areas"],
                "project": m["project"], "hidden": m["hidden"], "supersedes": m["supersedes"], "superseded_by": m["superseded_by"],
                "like": m["like"]
            })
        })
        .collect();
    json!({"total": items.len(), "items": items})
}

/// 처음 자료 그대로의 기억 목록(공용 가짜 API 가 쓴다).
pub fn memories() -> Value {
    list(&start())
}

/// `GET /brief?outside=1` (화면이 부른 토큰의 이름표 줄은 화면이 뺀다).
pub fn brief() -> Value {
    json!({
        "note": "엔그램 시작 안내", "today": "2026-12-28", "who": {"actor": "user", "scopes": ["read", "work"]},
        "areas": [{"id": 21, "name": "집"}, {"id": 22, "name": "가게"}],
        "rules": {"id": 700, "title": "봇 규칙", "body": "모르면 묻는다"},
        "decisions": [],
        "memories": {"선호": [{"id": PINNED, "title": "답은 짧게", "by": "user", "day": "2026-12-20", "body": "길게 쓰지 말고 요점만"}]},
        "cut": 0
    })
}

/// `GET /brief/reads`: 오늘 읽은 봇, 토큰이 있는데 오래 안 읽은 봇, 토큰 없이 읽은 봇.
pub fn reads() -> Value {
    json!({
        "rows": [
            {"actor": "helper", "last_at": "2026-12-28T07:30:00+09:00", "today": 2, "week": 9, "token": true},
            {"actor": "otherbot", "last_at": "2026-12-12T07:30:00+09:00", "today": 0, "week": 0, "token": true},
            {"actor": "oldbot", "last_at": "2026-12-27T07:30:00+09:00", "today": 0, "week": 3, "token": false}
        ],
        "stale": ["otherbot"]
    })
}

fn query_id(path: &str) -> i64 {
    path.split(['?', '&']).find_map(|p| p.strip_prefix("id=")).and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn refuse(status: u16, error: &str) -> Reply {
    Reply::json(status, &json!({ "error": error }))
}

fn write(st: &mut BTreeMap<i64, Value>, method: &str, path: &str, owner: bool, body: &Value) -> Reply {
    match (method, path) {
        ("PUT", "/item") => {
            let id = body["id"].as_i64().unwrap_or(0);
            let Some(m) = st.get_mut(&id) else { return refuse(404, "not_found") };
            if !owner {
                return refuse(403, "memory_owner_only");
            }
            if body["expected_version"] != m["version"] {
                return refuse(409, "version_conflict");
            }
            if body["actor"] != "user" {
                return refuse(403, "actor_mismatch");
            }
            let ch = &body["changes"];
            if let Some(t) = ch.get("tags") {
                m["tags"] = t.clone();
            }
            if let Some(s) = ch.get("status") {
                m["status"] = s.clone();
            }
            m["version"] = json!(m["version"].as_i64().unwrap_or(0) + 1);
            Reply::json(200, &json!({"item": m}))
        }
        ("POST", "/link") => {
            if !owner {
                return refuse(403, "memory_owner_only");
            }
            let (from, to) = (body["from"].as_i64().unwrap_or(0), body["to"].as_i64().unwrap_or(0));
            if body["kind"] != "supersedes" || !st.contains_key(&from) || !st.contains_key(&to) {
                return refuse(422, "invalid_link");
            }
            let (ft, tt) = (st[&from]["title"].clone(), st[&to]["title"].clone());
            st.get_mut(&from).unwrap()["supersedes"].as_array_mut().unwrap().push(json!({"id": to, "title": tt}));
            st.get_mut(&to).unwrap()["superseded_by"].as_array_mut().unwrap().push(json!({"id": from, "title": ft}));
            Reply::json(200, &json!({"from": from, "to": to, "kind": "supersedes"}))
        }
        _ => refuse(404, "no_route"),
    }
}

/// 기억 화면 가짜 API. 받은 쓰기 본문은 `Calls` 에 적는다.
pub fn memory_api() -> (Fake, Seen, Calls) {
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
            let body = r.json();
            record.lock().unwrap().push((r.method.clone(), r.path.clone(), auth.clone(), body.clone()));
            return Some(write(&mut st, &r.method, path, owner, &body));
        }
        let v = match path {
            "/memories" => list(&st),
            "/brief" => brief(),
            "/brief/reads" => reads(),
            // 넓은 화면의 곁 지도(공용 가짜 API 와 같은 별)
            "/stars" => super::stars(),
            "/item" if query_id(&r.path) == NOT_MEMORY => {
                json!({"id": NOT_MEMORY, "version": 1, "kind": "task", "status": "active", "title": "장보기", "tags": []})
            }
            "/item" => match st.get(&query_id(&r.path)) {
                Some(m) => m.clone(),
                None => return Some(refuse(404, "not_found")),
            },
            _ => return Some(refuse(404, "no_route")),
        };
        Some(Reply::json(200, &v))
    });
    (fake, seen, calls)
}
