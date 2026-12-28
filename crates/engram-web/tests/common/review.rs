//! 주간 리뷰 화면 시험의 가짜 API: 기간(`GET /period?from=&to=`, 그 주의 할 일과 끝낸 때, 이번 주면 밀린 일까지)과
//! 회고 노트(`GET /items?kind=note&tag=회고`). 할 일과 노트는 지어낸 것이다. 읽기는 주인과 봇 토큰 모두 받는다.
//! 시험의 오늘은 2026-12-28(월)이라 이번 주는 12월 28일 ~ 1월 3일, 지난주는 12월 21일 ~ 27일이다.

use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::{BOT_TOKEN, OWNER_TOKEN, Seen};

pub const THIS_FROM: &str = "2026-12-28";
pub const THIS_TO: &str = "2027-01-03";
pub const LAST_FROM: &str = "2026-12-21";
pub const LAST_TO: &str = "2026-12-27";

fn task(id: i64, title: &str, status: &str, day: &str, done_at: Option<&str>, project: Option<&str>) -> Value {
    json!({"id": id, "title": title, "status": status, "day": day, "done_at": done_at, "moves": 0, "left": [], "project": project})
}

/// 그 주의 할 일. 이번 주: 오늘 끝낸 일(401), 지난주에 끝냈지만 날이 이번 주인 일(402, 끝낸 일에 들지 않는다),
/// 밀린 일 둘(403 지난주 날, 405 막힘), 앞날의 할 일(404). 지난주: 402 와 끝낸 때가 없는 옛 답(406, 할 일의 날로 센다).
fn period(from: &str) -> Value {
    let tasks = match from {
        THIS_FROM => vec![
            task(401, "보고서 마무리", "done", "2026-12-28", Some("2026-12-28T10:00:00+09:00"), Some("출판")),
            task(402, "장보기", "done", "2026-12-29", Some("2026-12-27T21:00:00+09:00"), None),
            task(403, "세금 서류", "todo", "2026-12-22", None, None),
            task(404, "전화하기", "todo", "2026-12-30", None, None),
            task(405, "막힌 일", "blocked", "2026-12-26", None, None),
        ],
        LAST_FROM => vec![
            task(406, "옛 일", "done", "2026-12-23", None, None),
            task(402, "장보기", "done", "2026-12-29", Some("2026-12-27T21:00:00+09:00"), None),
            task(403, "세금 서류", "todo", "2026-12-22", None, None),
        ],
        _ => Vec::new(),
    };
    json!({"from": from, "today": THIS_FROM, "tasks": tasks, "undated": [], "events": [], "notes": []})
}

/// 회고 노트: 지난주 회고(501), 이번 주에 제목 없이 쓴 회고(502), 지난달 회고(503, 어느 주에도 들지 않는다).
fn retro() -> Value {
    json!({"items": [
        {"id": 501, "kind": "note", "title": "넷째 주 회고", "day": "2026-12-27", "tags": ["회고"]},
        {"id": 502, "kind": "note", "title": "", "day": "2026-12-28", "tags": ["회고"]},
        {"id": 503, "kind": "note", "title": "지난달 회고", "day": "2026-11-30", "tags": ["회고"]}
    ]})
}

/// 주간 리뷰 가짜 API. 돌려주는 것: 서버, 읽은 경로와 토큰.
pub fn review_api() -> (Fake, Seen) {
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let fake = Fake::start(move |r| {
        let auth = r.header("Authorization").map(str::to_owned);
        log.lock().unwrap().push((r.path.clone(), auth.clone()));
        let ok = [OWNER_TOKEN, BOT_TOKEN].iter().any(|t| auth.as_deref() == Some(&format!("Bearer {t}")[..]));
        if !ok {
            return Some(Reply::json(401, &json!({"error": "bad_token"})));
        }
        if r.method != "GET" {
            return Some(Reply::json(404, &json!({"error": "no_route"})));
        }
        let (path, query) = r.path.split_once('?').unwrap_or((r.path.as_str(), ""));
        let arg = |k: &str| query.split('&').find_map(|p| p.strip_prefix(&format!("{k}="))).unwrap_or("").to_owned();
        Some(match path {
            "/period" => Reply::json(200, &period(&arg("from"))),
            "/items" if arg("kind") == "note" && arg("tag") == "%ED%9A%8C%EA%B3%A0" => Reply::json(200, &retro()),
            _ => Reply::json(404, &json!({"error": "no_route"})),
        })
    });
    (fake, seen)
}
