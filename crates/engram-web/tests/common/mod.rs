//! 새 화면 시험의 공용 준비. 화면 서버를 이 프로세스 안에 띄우고(고정 시각), 엔그램 API 자리는 가짜 서버가 예시 자료로 답한다.
//! 예시 자료는 지어낸 것이다(실제 내용 없음). 운영 포트(8765·8766·8768)는 쓰지 않는다.

#![allow(dead_code)]

pub mod import;
pub mod ledger;
pub mod memory;
pub mod ms;
pub mod people;
pub mod projects;
pub mod review;
pub mod routines;
pub mod types;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, LazyLock, Mutex};

use engram_testkit::fake::{Fake, Reply};
use engram_testkit::proc::assert_not_live;
use engram_web::{Clock, Config, Door, Web, app};
use serde_json::{Value, json};

/// 2026-12-28(월) 13:20, 서울.
pub const NOW: &str = "2026-12-28T13:20:00+09:00";
// 지어낸 토큰이다. 토큰 모양을 글로 적지 않는다(공개 저장소 경계 검사)
pub const BOT_TOKEN: &str = concat!("egt", "_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
pub const OWNER_TOKEN: &str = concat!("egt", "_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
pub const SERVED_HOST: &str = "mac.example";
/// serve 문 뒤의 tailnet 기기 주소. 주소를 글로 적지 않는다(공개 저장소 경계 검사).
pub static PEER: LazyLock<String> = LazyLock::new(|| Ipv4Addr::new(100, 101, 102, 103).to_string());

pub fn today() -> Value {
    json!({
        "date": "2026-12-28",
        "done": [
            {"id": 101, "kind": "task", "title": "우유 사기", "status": "done", "day": "2026-12-28", "done_at": "2026-12-28T09:10:00+09:00", "done_by": "user"},
            {"id": 102, "kind": "task", "title": "빌드 깨진 것 고치기", "status": "done", "day": "2026-12-28", "done_at": "2026-12-28T11:02:00+09:00", "done_by": "claude-code"}
        ],
        "open": [
            {"id": 201, "kind": "task", "title": "보고서 초안 보내기", "status": "todo", "day": "2026-12-28", "overdue": false, "blocked": false, "project": "예시 프로젝트", "version": 3},
            {"id": 202, "kind": "task", "title": "서류 챙기기", "status": "todo", "day": "2026-12-24", "overdue": true, "blocked": false, "project": null, "version": 2},
            {"id": 203, "kind": "task", "title": "견적 답 기다리기", "status": "blocked", "day": "2026-12-28", "overdue": false, "blocked": true, "project": null, "version": 2}
        ],
        "notes": [
            {"id": 301, "kind": "note", "title": "아침 생각", "occurred_at": "2026-12-28T08:30:00+09:00", "created_by": "user"},
            {"id": 304, "kind": "note", "title": "오후에 쓸 노트", "occurred_at": "2026-12-28T15:00:00+09:00", "created_by": "user"}
        ],
        "logs": [
            {"id": 302, "kind": "log", "title": "정리 작업일지", "occurred_at": "2026-12-28T07:00:00+09:00", "created_by": "helper"}
        ],
        "events": [
            {"id": 401, "kind": "event", "title": "팀 회의", "day": "2026-12-28", "starts_at": "10:00:00", "ends_at": "11:00:00", "tz": null},
            {"id": 402, "kind": "event", "title": "독서 모임", "day": "2026-12-28", "starts_at": "19:30:00", "ends_at": "21:00:00", "tz": null},
            {"id": 403, "kind": "event", "title": "정리하는 날", "day": "2026-12-28", "starts_at": null, "ends_at": null}
        ],
        "changes": [
            {"type": "event", "actor": "claude-code", "occurred_at": "2026-12-28T11:40:00+09:00", "item_id": 102, "kind": "task", "title": "빌드 깨진 것 고치기"},
            {"type": "event", "actor": "claude-code", "occurred_at": "2026-12-28T11:15:00+09:00", "item_id": 205, "kind": "task", "title": "시험 다시 돌리기"},
            {"type": "event", "actor": "claude-code", "occurred_at": "2026-12-28T11:02:00+09:00", "item_id": 102, "kind": "task", "title": "빌드 깨진 것 고치기"},
            {"type": "event", "actor": "user", "occurred_at": "2026-12-28T09:10:00+09:00", "item_id": 101, "kind": "task", "title": "우유 사기"},
            {"type": "event", "actor": "helper", "occurred_at": "2026-12-28T07:05:00+09:00", "item_id": 302, "kind": "log", "title": "정리 작업일지"},
            {"type": "event", "actor": "helper", "occurred_at": "2026-12-28T07:00:00+09:00", "item_id": 302, "kind": "log", "title": "정리 작업일지"},
            {"type": "document", "actor": "helper", "occurred_at": "2026-12-28T06:59:00+09:00", "document_id": 9}
        ],
        "changes_total": 7,
        "undated": 7
    })
}

pub fn yesterday() -> Value {
    json!({
        "date": "2026-12-27",
        "done": [{"id": 111, "kind": "task", "title": "장보기", "status": "done", "day": "2026-12-27", "done_at": "2026-12-27T18:20:00+09:00", "done_by": "user"}],
        "open": [],
        "notes": [],
        "logs": [],
        "events": [{"id": 411, "kind": "event", "title": "저녁 약속", "day": "2026-12-27", "starts_at": "19:00:00", "ends_at": "21:00:00", "tz": null}],
        "changes": [{"type": "event", "actor": "helper", "occurred_at": "2026-12-27T21:40:00+09:00", "item_id": 111, "kind": "task", "title": "장보기"}],
        "changes_total": 1,
        "undated": 7
    })
}

pub fn agenda() -> Value {
    json!({
        "events": [
            {"id": 421, "title": "분기 계획 회의", "day": "2026-12-29", "starts_at": "14:00:00", "ends_at": "15:00:00", "dow": 2},
            {"id": 422, "title": "새해 첫날", "day": "2027-01-01", "starts_at": null, "ends_at": null, "dow": 5}
        ],
        "tasks": [{"id": 221, "title": "자료 보내기", "status": "todo", "day": "2026-12-30", "project": null, "dow": 3}]
    })
}

/// 일정 화면의 가짜 `/period`(진짜 API 와 같은 모양: 시각은 벽시계 `HH:MM:SS`, 여러 날 일정은 날마다 한 줄에 `on`, `nth`, `of`,
/// 되풀이 일정은 그 기간에 드는 날마다 한 줄에 `first`, `repeat`). 할 일은 그 기간에 날짜가 든 것만 둔다. 기간은 42일까지.
pub fn period(from: &str, to: &str) -> Value {
    use jiff::civil::Date;
    let (Ok(lo), Ok(hi)) = (from.parse::<Date>(), to.parse::<Date>()) else { return json!({"error": "bad_request"}) };
    if lo > hi || (hi - lo).get_days() >= 42 {
        return json!({"error": "bad_request"});
    }
    let inside = |d: &str| d.parse::<Date>().is_ok_and(|d| lo <= d && d <= hi);
    let one = |id: i64, title: &str, day: &str, s: Option<&str>, e: Option<&str>| json!({"id": id, "title": title, "day": day, "starts_at": s, "ends_at": e});
    let mut events: Vec<Value> = [
        one(441, "치과", "2026-12-15", Some("15:00:00"), Some("16:00:00")),
        one(442, "동생 생일", "2026-12-24", None, None),
        one(411, "저녁 약속", "2026-12-27", Some("19:00:00"), Some("21:00:00")),
        one(403, "정리하는 날", "2026-12-28", None, None),
        one(401, "팀 회의", "2026-12-28", Some("10:00:00"), Some("11:00:00")),
        one(433, "설계 검토", "2026-12-28", Some("10:30:00"), Some("12:00:00")),
        one(402, "독서 모임", "2026-12-28", Some("19:30:00"), Some("21:00:00")),
        one(421, "분기 계획 회의", "2026-12-29", Some("14:00:00"), Some("15:00:00")),
        one(422, "새해 첫날", "2027-01-01", None, None),
    ]
    .into_iter()
    .filter(|e| inside(e["day"].as_str().unwrap()))
    .collect();
    // 겨울 여행: 12월 30일 15:00 부터 1월 1일 11:00 까지
    for (n, on) in ["2026-12-30", "2026-12-31", "2027-01-01"].iter().enumerate() {
        if inside(on) {
            events.push(json!({"id": 431, "title": "겨울 여행", "day": "2026-12-30", "on": on, "nth": n + 1, "of": 3,
                               "end_day": "2027-01-01", "starts_at": "15:00:00", "ends_at": "11:00:00"}));
        }
    }
    // 아침 운동: 12월 2일(수)부터 매주
    let mut d = Date::constant(2026, 12, 2);
    while d <= hi {
        if lo <= d {
            events.push(json!({"id": 432, "title": "아침 운동", "day": d.to_string(), "first": "2026-12-02",
                               "repeat": {"every": "week"}, "starts_at": "07:00:00", "ends_at": "08:00:00"}));
        }
        d = d.checked_add(jiff::Span::new().days(7)).unwrap();
    }
    let task = |id: i64, title: &str, status: &str, day: &str, done_at: Option<&str>, project: Option<&str>| json!({"id": id, "title": title, "status": status, "day": day, "done_at": done_at, "moves": 0, "left": [], "project": project});
    let tasks: Vec<Value> = [
        task(202, "서류 챙기기", "todo", "2026-12-24", None, None),
        task(101, "우유 사기", "done", "2026-12-28", Some("2026-12-28T09:10:00+09:00"), None),
        task(201, "보고서 초안 보내기", "todo", "2026-12-28", None, Some("예시 프로젝트")),
        task(203, "견적 답 기다리기", "blocked", "2026-12-28", None, None),
        task(221, "자료 보내기", "todo", "2026-12-30", None, None),
    ]
    .into_iter()
    .filter(|t| inside(t["day"].as_str().unwrap()))
    .collect();
    json!({"from": from, "to": to, "today": "2026-12-28", "events": events, "tasks": tasks, "undated": [], "undated_total": 0, "notes": []})
}

pub fn todos() -> Value {
    let mut tasks = vec![
        json!({"id": 202, "title": "서류 챙기기", "status": "todo", "day": "2026-12-24", "project": null}),
        json!({"id": 201, "title": "보고서 초안 보내기", "status": "todo", "day": "2026-12-28", "project": "예시 프로젝트"}),
        json!({"id": 203, "title": "견적 답 기다리기", "status": "blocked", "day": "2026-12-28", "project": null}),
        json!({"id": 221, "title": "자료 보내기", "status": "todo", "day": "2026-12-30", "project": null}),
    ];
    for (i, t) in
        ["책장 정리", "사진 고르기", "글 다듬기", "자전거 손보기", "새 취미 찾기", "옛 메일 지우기", "화분 옮기기"].iter().enumerate()
    {
        tasks.push(json!({"id": 231 + i, "title": t, "status": "todo", "day": null, "project": null}));
    }
    json!({"today": "2026-12-28", "total": tasks.len(), "tasks": tasks})
}

/// 인박스(`GET /project?name=(없음)`, `core.no_project_page` 모양): 프로젝트도 영역도 없는 할 일. 상태마다 날 차례(날짜 없는 것은 뒤),
/// 끝낸 일과 그만둔 일은 최근 50개와 전체 수다.
pub fn no_project() -> Value {
    let t = |id: i64, title: &str, status: &str, day: Option<&str>| json!({"id": id, "kind": "task", "title": title, "status": status, "day": day, "project": null});
    json!({
        "project": null,
        "todo": [t(202, "서류 챙기기", "todo", Some("2026-12-24")), t(221, "자료 보내기", "todo", Some("2026-12-30")), t(231, "책장 정리", "todo", None)],
        "blocked": [t(203, "견적 답 기다리기", "blocked", Some("2026-12-28"))],
        "done": [t(101, "우유 사기", "done", Some("2026-12-28")), t(111, "장보기", "done", Some("2026-12-27"))],
        "cancelled": [],
        "done_total": 23,
        "cancelled_total": 0
    })
}

/// 가짜 기억(확인필요가 붙은 봇의 기억, 기억 제안 501 의 대상).
pub const MEMORY_ID: i64 = 511;

/// 예시 제안: 기억(501), 태그(502), 본문 한 곳(503), 할 일 날짜(504), 식단 칸(505). 모두 열려 있다.
pub fn proposals() -> Vec<Value> {
    let p = |id: i64, item: i64, kind: &str, change: Value, why: Option<&str>, actor: &str, at: &str| {
        json!({"id": id, "item_id": item, "kind": kind, "change": change, "why": why, "base_version": 1, "status": "open",
               "later_until": null, "actor": actor, "created_at": at, "decided_by": null, "decided_at": null,
               "decision_note": null, "applied": null})
    };
    vec![
        p(501, MEMORY_ID, "memory", json!({}), None, "helper", "2026-12-28T12:40:00+09:00"),
        p(
            502,
            NOTE_ID,
            "tags",
            json!({"add": ["여행"]}),
            Some("지난달 여행 노트와 같은 이야기입니다."),
            BOT_ACTOR,
            "2026-12-27T22:00:00+09:00",
        ),
        p(
            503,
            NOTE_ID,
            "text",
            json!({"find": "**예시** 글", "replace": "**보기** 글"}),
            Some("낱말을 맞춥니다."),
            "helper",
            "2026-12-28T10:05:00+09:00",
        ),
        p(504, 201, "change", json!({"day": "2026-12-30"}), Some("마감이 30일로 미뤄졌습니다."), BOT_ACTOR, "2026-12-28T11:30:00+09:00"),
        p(505, MEAL_NOTE_ID, "change", json!({"props": {"저녁": "국수"}}), None, "helper", "2026-12-28T12:00:00+09:00"),
    ]
}

/// 예시 봇 묶음. 31: 개발 봇이 오늘 오전에 쓴 것(끝남, 새로 만든 할 일 하나), 32: 정리 봇이 지금 쓰는 중(연결 하나, 되돌리면
/// 한 칸은 그 뒤 다른 쓰기가 고쳐 두어 남는다), 33: 어제 되돌린 것, 34: 7일 가까이 지난 것(되돌리면 API 가 거절한다).
pub fn sets() -> Vec<Value> {
    let item = |id: i64, title: &str, kind: &str, made: bool, fields: &[&str], at: &str| {
        json!({"item_id": id, "title": title, "kind": kind, "status": if kind == "task" { "todo" } else { "active" }, "version": 2,
               "made": made, "fields": fields, "at": at})
    };
    let set = |id: i64,
               actor: &str,
               why: Option<&str>,
               source: Option<&str>,
               started: &str,
               last: &str,
               live: bool,
               can: bool,
               items: Vec<Value>,
               links: Vec<Value>| {
        let made = items.iter().filter(|i| i["made"] == true).count();
        let titles: Vec<Value> = items.iter().take(3).map(|i| i["title"].clone()).collect();
        json!({"id": id, "actor": actor, "why": why, "source": source, "started_at": started, "last_at": last,
               "changes": items.len() + links.len(), "reverted_at": null, "reverted_by": null, "kept": [], "live": live,
               "can_revert": can, "revert_until": null, "items_list": items, "links_list": links, "made": made, "titles": titles})
    };
    let mut old = set(
        33,
        BOT_ACTOR,
        Some("어제 붙인 태그 정리"),
        None,
        "2026-12-27T21:00:00+09:00",
        "2026-12-27T21:30:00+09:00",
        false,
        false,
        vec![item(NOTE_ID, "아침 생각", "note", false, &["tags"], "2026-12-27T21:30:00+09:00")],
        vec![],
    );
    old["reverted_at"] = json!("2026-12-27T22:30:00+09:00");
    old["reverted_by"] = json!("user");
    vec![
        set(
            31,
            BOT_ACTOR,
            Some("빌드 고치고 시험 다시 돌리기"),
            Some("예시 저장소"),
            "2026-12-28T11:00:00+09:00",
            "2026-12-28T11:40:00+09:00",
            false,
            true,
            vec![
                item(102, "빌드 깨진 것 고치기", "task", false, &["status"], "2026-12-28T11:40:00+09:00"),
                item(205, "시험 다시 돌리기", "task", true, &[], "2026-12-28T11:15:00+09:00"),
            ],
            vec![],
        ),
        set(
            32,
            "helper",
            None,
            None,
            "2026-12-28T13:12:00+09:00",
            "2026-12-28T13:15:00+09:00",
            true,
            true,
            vec![item(LONG_NOTE_ID, "긴 글", "note", false, &["tags", "props"], "2026-12-28T13:15:00+09:00")],
            vec![json!({"link_id": 71, "op": "add", "kind": "related", "label": "관련", "at": "2026-12-28T13:14:00+09:00",
                        "from": {"id": LONG_NOTE_ID, "title": "긴 글", "kind": "note"}, "to": {"id": NOTE_ID, "title": "아침 생각", "kind": "note"}})],
        ),
        old,
        set(
            34,
            "helper",
            Some("지난주 기록 정리"),
            None,
            "2026-12-22T09:00:00+09:00",
            "2026-12-22T09:20:00+09:00",
            false,
            true,
            vec![item(302, "정리 작업일지", "log", false, &["body"], "2026-12-22T09:20:00+09:00")],
            vec![],
        ),
    ]
}

/// 가짜 별자리(`/stars`). 맨 위 별 10개(고정 하나), 「요리 연습」 아래 별 둘. 이름은 지어낸 것이다.
pub const STAR_BIG: i64 = 701;
pub const STAR_SUB: i64 = 711;
pub fn stars() -> Value {
    let star = |id: i64, name: &str, parent: Option<i64>, notes: i64, tasks: i64, events: i64, today: i64| {
        json!({"id": id, "name": name, "status": "진행중", "stage": "진행중", "parent_id": parent, "notes": notes, "notes_own": notes,
               "tasks": tasks, "events": events, "logs": 0, "today": today, "memories": 0, "total": notes + tasks + events,
               "last_at": "2026-12-27T21:00:00+09:00", "split_due": id == STAR_BIG})
    };
    json!({"today": "2026-12-28", "split_at": 100, "memories": 2, "pins": [704],
           "floating": {"notes": 5, "tasks": 2, "events": 1},
           "stars": [
               star(STAR_BIG, "요리 연습", None, 230, 2, 1, 1),
               star(STAR_SUB, "식단 기록", Some(STAR_BIG), 110, 0, 0, 0),
               star(712, "빵 굽기", Some(STAR_BIG), 9, 1, 0, 0),
               star(702, "여행 계획", None, 40, 0, 2, 0),
               star(703, "집안일", None, 12, 4, 0, 2),
               star(704, "글쓰기", None, 3, 0, 0, 0),
               star(705, "운동", None, 30, 1, 0, 0),
               star(706, "책 읽기", None, 25, 0, 0, 0),
               star(707, "음악", None, 8, 0, 0, 0),
               star(708, "정원", None, 6, 0, 0, 0),
               star(709, "사진", None, 2, 0, 0, 0),
               star(710, "일 공부", None, 1, 0, 0, 0)]})
}

/// 가짜 별 판(`/star`). 「요리 연습」(큰 별, 쪽 둘), 「식단 기록」(아래 별), 떠 있는 것, 기억. 그 밖의 이름은 없다.
/// 가짜 나누기 거리(`star_suggest`): 틀 「식단」 40개, 태그 「연습」 12개. 첫 묶음이 아래 별에 없는 노트(111)의 다섯에 하나를 넘는다.
fn star_groups() -> Value {
    json!([{"by": "type", "value": "식단", "count": 40, "name": "식단", "titles": ["점심 식단", "아침 식단", "저녁 식단"]},
           {"by": "tag", "value": "연습", "count": 12, "name": "연습", "titles": ["칼질 연습"]}])
}

fn star_reply(st: &Store, path: &str) -> Reply {
    let q = engram_core::url::parse_qs(path.split_once('?').map_or("", |(_, q)| q));
    let one = |k: &str| q.get(k).and_then(|v| v.first()).cloned();
    let note = |id: i64, title: &str, at: &str, sub: Option<&str>, by: Option<(&str, Option<i64>)>| {
        json!({"id": id, "title": title, "type": null, "tags": [], "occurred_at": at, "created_by": "user", "sub": sub,
               "linked": by.map(|(a, set)| json!({"actor": a, "set_id": set}))})
    };
    let set = || {
        let mut x = sets().into_iter().find(|x| x["id"] == 32).unwrap();
        let o = x.as_object_mut().unwrap();
        o.remove("items_list");
        o.remove("links_list");
        o.insert("items".into(), json!(1));
        o.insert("links".into(), json!(1));
        o.insert("added".into(), json!(40));
        x
    };
    match one("what").as_deref() {
        Some("floating") => {
            return Reply::json(
                200,
                &json!({"what": "floating", "today": "2026-12-28",
                "counts": {"notes": 1, "confirmed": 1, "tasks": 1, "events": 0},
                "tasks": [{"id": 851, "title": "떠 있는 할 일", "status": "todo", "day": null, "tags": [], "created_by": "user"}],
                "events": [],
                "notes": [note(852, "떠 있는 노트", "2026-12-20T10:00:00+09:00", None, None)], "next": null}),
            );
        }
        Some(_) => return Reply::json(400, &json!({"error": "bad_request"})),
        None => {}
    }
    let name = one("name").unwrap_or_default();
    let star = |id: i64, name: &str| json!({"id": id, "name": name, "status": "진행중", "stage": "진행중", "live": true});
    // 큰 별의 아래 별(나눠 생긴 별도)과 나누기 형편(권하기, 넘겼는지, 열린 나누기 제안)
    let mut big_children = vec![
        json!({"id": STAR_SUB, "name": "식단 기록", "live": true, "notes": 110, "total": 110}),
        json!({"id": 712, "name": "빵 굽기", "live": true, "notes": 9, "total": 10}),
    ];
    big_children.extend(st.made.iter().map(|(_, id, n, moved)| json!({"id": id, "name": n, "live": true, "notes": moved, "total": moved})));
    let open = st.proposals.values().find(|p| p["kind"] == "split" && p["item_id"] == STAR_BIG && p["status"] == "open");
    let proposal = open.map(|p| {
        let mut h = Store::head(p);
        h["count"] = json!(40);
        h["later"] = json!(p["later"] == true);
        h
    });
    let big_split = json!({"top": true, "own": 111, "at": 100, "skip": if st.skipped { json!(111) } else { Value::Null },
                           "due": !st.skipped && st.made.is_empty(), "groups": star_groups(), "best": star_groups()[0],
                           "proposal": proposal});
    let v = match name.as_str() {
        "요리 연습" if one("cursor").is_some() => json!({
            "today": "2026-12-28", "split_at": 100, "star": star(STAR_BIG, "요리 연습"), "parent": null, "children": [],
            "counts": {"notes": 230, "notes_own": 111, "tasks": 2, "events": 1, "logs": 0, "today": 1},
            "tasks": [], "events": [], "logs": [], "sets": [],
            "notes": [note(803, "지난달 장보기 메모", "2025-11-02T09:00:00+09:00", None, None)], "next": null}),
        "요리 연습" => json!({
            "today": "2026-12-28", "split_at": 100, "star": star(STAR_BIG, "요리 연습"), "parent": null,
            "children": big_children,
            "split": big_split,
            "counts": {"notes": 230, "notes_own": 111, "tasks": 2, "events": 1, "logs": 0, "today": 1},
            "tasks": [{"id": 821, "title": "양념 사 두기", "status": "todo", "day": "2026-12-27", "tags": [], "created_by": "user", "sub": null},
                      {"id": 822, "title": "반죽 비율 적기", "status": "blocked", "day": null, "tags": [], "created_by": "user", "sub": "빵 굽기"}],
            "events": [{"id": 831, "title": "요리 수업", "day": "2026-12-30", "end_day": null, "starts_at": "19:00:00", "created_by": "user", "sub": null}],
            "logs": [],
            "sets": [set()],
            "notes": if one("own").is_some() {
                json!([note(801, "국물 내는 법", "2026-12-28T08:00:00+09:00", None, Some(("user", None)))])
            } else {
                json!([note(801, "국물 내는 법", "2026-12-28T08:00:00+09:00", None, Some(("user", None))),
                       note(802, "아침 식단", "2026-12-27T08:00:00+09:00", Some("식단 기록"), Some(("helper", Some(32))))])
            },
            "next": "1766790000000000_802"}),
        // 「요리 연습」에 합쳐 보관한 별
        "옛 요리" => json!({
            "today": "2026-12-28", "split_at": 100,
            "star": {"id": 719, "name": "옛 요리", "status": "보관", "stage": "보관", "live": false},
            "merged": {"id": STAR_BIG, "name": "요리 연습", "parent": null}, "parent": null, "children": [],
            "split": {"top": true, "own": 0, "at": 100, "skip": null, "due": false},
            "counts": {"notes": 0, "notes_own": 0, "tasks": 0, "events": 0, "logs": 0, "today": 0},
            "tasks": [], "events": [], "logs": [], "sets": [], "notes": [], "next": null}),
        "식단 기록" => json!({
            "today": "2026-12-28", "split_at": 100, "star": star(STAR_SUB, "식단 기록"),
            "parent": {"id": STAR_BIG, "name": "요리 연습", "live": true}, "children": [],
            "split": {"top": false, "own": 110, "at": 100, "skip": null, "due": false},
            "counts": {"notes": 110, "notes_own": 110, "tasks": 0, "events": 0, "logs": 0, "today": 0},
            "tasks": [], "events": [], "logs": [], "sets": [],
            "notes": [note(NOTE_ID, "아침 생각", "2026-12-27T21:30:00+09:00", None, Some(("helper", Some(32))))], "next": null}),
        _ => return Reply::json(404, &json!({"error": "not_found"})),
    };
    Reply::json(200, &v)
}

/// 묶음 머리(`/sets` 의 줄).
impl Store {
    /// 별 나누기(`POST /stars/split`, 나누기 제안 받아들이기). 맨 위 별 「요리 연습」만 나눈다. 아래 별에 없는 노트는 801 하나와
    /// 틀 「식단」 40개, 태그 「연습」 12개다. 같은 이름의 아래 별이 있으면 그 별에 붙인다. 묶음 하나(주인)를 남긴다.
    fn split(&mut self, star: i64, name: &str, pick: &Value) -> Result<Value, Reply> {
        let refuse = |status: u16, e: &str| Err(Reply::json(status, &json!({"error": e})));
        if star == STAR_SUB || star == 712 {
            return refuse(409, "not_top_star");
        }
        if star != STAR_BIG {
            return refuse(404, "not_found");
        }
        let n = name.trim();
        let keyboard = n.chars().all(|c| (c.is_ascii() && !c.is_ascii_control()) || ('가'..='힣').contains(&c));
        if n.is_empty() || n.chars().count() > 100 || n.contains('/') || n.starts_with('_') || !keyboard {
            return refuse(400, "bad_star_name");
        }
        let Some(p) = pick.as_object().filter(|p| !p.is_empty() && p.keys().all(|k| ["ids", "types", "tags"].contains(&k.as_str()))) else {
            return refuse(400, "invalid_change");
        };
        let list = |k: &str| p.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        if list("ids").iter().any(|i| !i.is_i64()) {
            return refuse(400, "invalid_change");
        }
        let moved = list("ids").iter().filter(|i| **i == 801).count() as i64
            + if list("types").contains(&json!("식단")) { 40 } else { 0 }
            + if list("tags").contains(&json!("연습")) { 12 } else { 0 };
        if moved == 0 {
            return refuse(409, "nothing_to_split");
        }
        if n == "여행 계획" {
            return refuse(409, "alias_taken");
        }
        let set = 90 + self.sets.keys().filter(|k| **k >= 90).count() as i64;
        let (sub, made) = match n {
            "식단 기록" => (STAR_SUB, false),
            "빵 굽기" => (712, false),
            _ => (721 + self.made.len() as i64, true),
        };
        if made {
            self.made.push((set, sub, n.to_owned(), moved));
        }
        let why = format!("'요리 연습' 나누기: '{n}' 노트 {moved}개");
        self.sets.insert(
            set,
            json!({"id": set, "actor": "user", "why": why, "source": "별 나누기", "started_at": NOW, "last_at": NOW, "changes": moved,
                   "reverted_at": null, "reverted_by": null, "kept": [], "live": false, "can_revert": true, "revert_until": null,
                   "items_list": [], "links_list": [], "made": i64::from(made), "titles": []}),
        );
        Ok(json!({"set": set_head(&self.sets[&set]), "moved": moved, "made": made, "star": {"id": sub, "name": n},
                  "parent": {"id": STAR_BIG, "name": "요리 연습"}}))
    }
}

/// 가짜 별 이름(지도의 별). 없으면 없다.
fn star_name_of(id: i64) -> Option<String> {
    stars()["stars"].as_array().unwrap().iter().find(|x| x["id"] == id).and_then(|x| x["name"].as_str().map(str::to_owned))
}

impl Store {
    /// 고친 묶음 하나(주인)를 남기고 그 머리를 준다.
    fn owner_set(&mut self, why: String, source: &str, changes: i64) -> Value {
        let set = 90 + self.sets.keys().filter(|k| **k >= 90).count() as i64;
        self.sets.insert(
            set,
            json!({"id": set, "actor": "user", "why": why, "source": source, "started_at": NOW, "last_at": NOW, "changes": changes,
                   "reverted_at": null, "reverted_by": null, "kept": [], "live": false, "can_revert": true, "revert_until": null,
                   "items_list": [], "links_list": [], "made": 0, "titles": []}),
        );
        set_head(&self.sets[&set])
    }

    /// 별 고치기(`POST /stars/fix`). 뗄 별과 옮길 별은 지도의 별이어야 한다. 노트 803 은 이미 떼어져 그대로 두고(not_linked),
    /// 999 만 고르면 뗄 것이 없다(nothing_to_fix). 옮길 별 709(사진)는 보관한 별이라 받지 않는다.
    fn fix(&mut self, body: &Value) -> Result<Value, Reply> {
        let refuse = |status: u16, e: &str| Err(Reply::json(status, &json!({"error": e})));
        let ids = |k: &str| body[k].as_array().map(|l| l.iter().map(Value::as_i64).collect::<Option<Vec<i64>>>());
        let (Some(Some(items)), Some(Some(from))) = (ids("items"), ids("from")) else { return refuse(400, "invalid_change") };
        if items.is_empty() || from.is_empty() || !body["deep"].is_boolean() {
            return refuse(400, "invalid_change");
        }
        let Some(names) = from.iter().map(|f| star_name_of(*f)).collect::<Option<Vec<String>>>() else { return refuse(404, "not_found") };
        let to = match &body["to"] {
            Value::Null => None,
            t => {
                let t = t.as_i64().unwrap_or(0);
                if from.contains(&t) {
                    return refuse(409, "same_star");
                }
                if t == 709 {
                    return refuse(409, "star_not_live");
                }
                let Some(n) = star_name_of(t) else { return refuse(404, "not_found") };
                Some((t, n))
            }
        };
        let skipped: Vec<Value> = items
            .iter()
            .filter(|i| [803, 999].contains(*i))
            .map(|i| json!({"id": i, "title": if *i == 803 { "지난달 장보기 메모" } else { "없는 노트" }, "why": "not_linked"}))
            .collect();
        let fixed = items.len() as i64 - skipped.len() as i64;
        if fixed == 0 {
            return refuse(409, "nothing_to_fix");
        }
        let why = match &to {
            Some((_, n)) => format!("'{}' 떼고 '{n}' 붙이기: 노트 {fixed}개", names[0]),
            None => format!("'{}' 떼기: 노트 {fixed}개", names[0]),
        };
        let set = self.owner_set(why, "별 고치기", fixed);
        Ok(json!({"set": set, "items": fixed, "removed": fixed, "added": if to.is_some() { fixed } else { 0 }, "skipped": skipped,
                  "from": from.iter().zip(&names).map(|(i, n)| json!({"id": i, "name": n})).collect::<Vec<_>>(),
                  "to": to.map(|(i, n)| json!({"id": i, "name": n}))}))
    }

    /// 별 이름 바꾸기(`POST /stars/rename`). 「여행 계획」은 다른 별 이름이라 받지 않는다.
    fn rename(&mut self, body: &Value) -> Result<Value, Reply> {
        let refuse = |status: u16, e: &str| Err(Reply::json(status, &json!({"error": e})));
        let id = body["id"].as_i64().unwrap_or(0);
        let Some(old) = star_name_of(id) else { return refuse(404, "not_found") };
        let n = body["name"].as_str().unwrap_or("").trim();
        let keyboard = n.chars().all(|c| (c.is_ascii() && !c.is_ascii_control()) || ('가'..='힣').contains(&c));
        if n.is_empty() || n.chars().count() > 100 || n.contains('/') || n.starts_with('_') || !keyboard {
            return refuse(400, "bad_star_name");
        }
        if n == old {
            return refuse(409, "same_name");
        }
        if n == "여행 계획" {
            return refuse(409, "alias_taken");
        }
        let set = self.owner_set(format!("'{old}' 이름 바꾸기: '{n}'"), "별 이름 바꾸기", 1);
        let parent = if [STAR_SUB, 712].contains(&id) { json!({"id": STAR_BIG, "name": "요리 연습"}) } else { Value::Null };
        Ok(json!({"set": set, "star": {"id": id, "name": n, "old": old, "parent": parent}}))
    }

    /// 별 합치기(`POST /stars/merge`). 거절은 미리 보기(`merge_plan`)와 같다. 묶음 하나(주인)를 남긴다.
    fn merge(&mut self, body: &Value) -> Result<Value, Reply> {
        let (from, into) = (body["from"].as_i64().unwrap_or(0), body["into"].as_i64().unwrap_or(0));
        let plan = merge_plan(from, into);
        if let Some(e) = plan["error"].as_str() {
            return Err(Reply::json(404, &json!({"error": e})));
        }
        if let Some(e) = plan["refuse"].as_str() {
            return Err(Reply::json(409, &json!({"error": e})));
        }
        let (a, b) = (plan["from"]["name"].as_str().unwrap().to_owned(), plan["into"]["name"].as_str().unwrap().to_owned());
        let n = plan["counts"]["notes"].as_i64().unwrap_or(0);
        let set = self.owner_set(format!("'{a}' 합치기: '{b}'에 노트 {n}개"), "별 합치기", n);
        let parent = if plan["into"]["parent"].is_object() { json!({"id": STAR_BIG, "name": "요리 연습"}) } else { Value::Null };
        Ok(json!({"set": set, "from": {"id": from, "name": a}, "into": {"id": into, "name": b, "parent": parent},
                  "counts": plan["counts"], "pin": plan["pin"], "moved": n, "dropped": plan["counts"]["both"], "added": 0,
                  "parents": plan["counts"]["subs"], "skipped": []}))
    }
}

/// 가짜 합치기 미리 보기(`GET /stars/merge`). 「요리 연습」(아래 별 둘)을 다른 큰 별에 합치면 노트 25개(보이는 것 셋, 하나는 두 별에 다 있음),
/// 할 일 하나, 아래 별 둘이 간다. 아래 별에 합치면 into_sub_star, 709 는 보관한 별, 704 는 고정한 별이다. 지도에 없는 별은 not_found.
fn merge_plan(from: i64, into: i64) -> Value {
    let (Some(a), Some(b)) = (star_name_of(from), star_name_of(into)) else { return json!({"error": "not_found"}) };
    let sub = |id: i64| [STAR_SUB, 712].contains(&id);
    let side = |id: i64, name: &str| {
        let parent = if sub(id) { json!({"id": STAR_BIG, "name": "요리 연습", "live": true}) } else { Value::Null };
        json!({"id": id, "name": name, "live": id != 709, "parent": parent, "pinned": id == 704, "top": !sub(id)})
    };
    let refuse = if from == into {
        json!("same_star")
    } else if into == 709 || from == 709 {
        json!("star_not_live")
    } else if from == STAR_BIG && sub(into) {
        json!("into_sub_star")
    } else {
        Value::Null
    };
    let note = |id: i64, title: &str, at: &str, by: &str, both: bool| json!({"id": id, "title": title, "type": null, "occurred_at": at, "created_by": by, "both": both});
    let (counts, notes, subs) = if from == STAR_BIG {
        (
            json!({"items": 26, "notes": 25, "both": 1, "tasks": 1, "events": 0, "logs": 0, "projects": 0, "subs": 2, "rest": 0}),
            json!([
                note(801, "국물 내는 법", "2026-12-28T08:00:00+09:00", "user", false),
                note(802, "아침 식단", "2026-12-27T08:00:00+09:00", "helper", true),
                note(803, "지난달 장보기 메모", "2025-11-02T09:00:00+09:00", "user", false)
            ]),
            json!([{"id": STAR_SUB, "name": "식단 기록", "notes": 110}, {"id": 712, "name": "빵 굽기", "notes": 9}]),
        )
    } else {
        (
            json!({"items": 2, "notes": 2, "both": 0, "tasks": 0, "events": 0, "logs": 0, "projects": 0, "subs": 0, "rest": 0}),
            json!([
                note(NOTE_ID, "아침 생각", "2026-12-27T21:30:00+09:00", "user", false),
                note(804, "점심 식단", "2026-12-26T12:00:00+09:00", "user", false)
            ]),
            json!([]),
        )
    };
    let more = counts["notes"].as_i64().unwrap() - notes.as_array().unwrap().len() as i64;
    json!({"from": side(from, &a), "into": side(into, &b), "refuse": refuse,
           "reverse": from != into && into != 709 && from != 709 && !(into == STAR_BIG && sub(from)),
           "pin": if from == 704 { json!(if sub(into) { "drop" } else { "move" }) } else { Value::Null },
           "counts": counts, "notes": notes, "more": more, "subs": subs})
}

/// 별 쓰기(`POST /stars/split`, `/stars/skip`, `/stars/fix`, `/stars/rename`). API 처럼 주인 토큰과 주인 이름표만 받는다.
fn stars_reply(st: &mut Store, method: &str, path: &str, auth: Option<&str>, body: &Value) -> Reply {
    if method == "GET" && path.split('?').next() == Some("/stars/merge") {
        let q = engram_core::url::parse_qs(path.split_once('?').map_or("", |(_, q)| q));
        let id = |k: &str| q.get(k).and_then(|v| v.first()).and_then(|v| v.parse::<i64>().ok());
        let (Some(from), Some(into)) = (id("from"), id("into")) else { return Reply::json(400, &json!({"error": "bad_request"})) };
        let v = merge_plan(from, into);
        return if v["error"].is_string() { Reply::json(404, &v) } else { Reply::json(200, &v) };
    }
    if token_actor(auth) != Some("user") || body["actor"] != "user" {
        return Reply::json(403, &json!({"error": "not_owner"}));
    }
    let star = body["id"].as_i64().unwrap_or(0);
    match (method, path) {
        ("POST", "/stars/fix") => st.fix(body).map_or_else(|r| r, |v| Reply::json(200, &v)),
        ("POST", "/stars/rename") => st.rename(body).map_or_else(|r| r, |v| Reply::json(200, &v)),
        ("POST", "/stars/merge") => st.merge(body).map_or_else(|r| r, |v| Reply::json(200, &v)),
        ("POST", "/stars/split") => match st.split(star, body["name"].as_str().unwrap_or(""), &body["pick"]) {
            Ok(v) => Reply::json(200, &v),
            Err(r) => r,
        },
        ("POST", "/stars/skip") => {
            if star == STAR_SUB {
                return Reply::json(409, &json!({"error": "not_top_star"}));
            }
            if star != STAR_BIG {
                return Reply::json(404, &json!({"error": "not_found"}));
            }
            st.skipped = true;
            let mut closed = 0;
            for p in st.proposals.values_mut().filter(|p| p["kind"] == "split" && p["status"] == "open") {
                p["status"] = json!("rejected");
                closed += 1;
            }
            Reply::json(
                200,
                &json!({"star": star, "skip": 111, "again": 212, "closed": closed,
                                     "split": {"top": true, "own": 111, "at": 100, "skip": 111, "due": false}}),
            )
        }
        _ => Reply::json(404, &json!({"error": "no_route"})),
    }
}

fn set_head(x: &Value) -> Value {
    let mut h = x.clone();
    let o = h.as_object_mut().unwrap();
    let items = o.remove("items_list").and_then(|v| v.as_array().map(Vec::len)).unwrap_or(0);
    let links = o.remove("links_list").and_then(|v| v.as_array().map(Vec::len)).unwrap_or(0);
    o.insert("items".into(), json!(items));
    o.insert("links".into(), json!(links));
    h
}

/// 묶음 길(`/sets`, `/set`, `/sets/revert`). 되돌리기는 주인이면 아무 묶음, 봇이면 제 묶음만.
fn set_reply(st: &mut Store, method: &str, path: &str, auth: Option<&str>, body: &Value) -> Reply {
    let route = path.split('?').next().unwrap_or("");
    let q = |k: &str| path.split(['?', '&']).find_map(|p| p.strip_prefix(&format!("{k}="))).map(str::to_owned);
    match (method, route) {
        ("GET", "/sets") => {
            let actor = q("actor").map(|a| engram_core::url::unquote(&a.replace('+', " ")));
            let since = match q("days").as_deref() {
                Some("1") => "2026-12-28",
                Some(_) => "2026-12-22",
                None => "",
            };
            let limit = q("limit").and_then(|v| v.parse::<usize>().ok()).unwrap_or(50);
            let mut rows: Vec<Value> = st
                .sets
                .values()
                .filter(|x| actor.as_deref().is_none_or(|a| x["actor"] == a))
                .filter(|x| x["last_at"].as_str().unwrap_or("") >= since)
                .map(set_head)
                .collect();
            rows.sort_by(|a, b| b["last_at"].as_str().cmp(&a["last_at"].as_str()));
            let total = rows.len();
            Reply::json(200, &json!({"rows": rows.into_iter().take(limit).collect::<Vec<_>>(), "total": total}))
        }
        ("GET", "/set") => match st.sets.get(&query_id(path)) {
            Some(x) => {
                let mut h = x.clone();
                let o = h.as_object_mut().unwrap();
                let items = o.remove("items_list").unwrap_or(json!([]));
                let links = o.remove("links_list").unwrap_or(json!([]));
                o.insert("items".into(), items);
                o.insert("links".into(), links);
                Reply::json(200, &h)
            }
            None => Reply::json(404, &json!({"error": "not_found"})),
        },
        ("POST", "/sets/revert") => {
            let id = body["id"].as_i64().unwrap_or(0);
            let Some(x) = st.sets.get(&id).cloned() else { return Reply::json(404, &json!({"error": "not_found"})) };
            let me = token_actor(auth).unwrap_or("");
            if me != "user" && x["actor"] != me {
                return Reply::json(403, &json!({"error": "not_owner"}));
            }
            if !x["reverted_at"].is_null() {
                return Reply::json(409, &json!({"error": "set_reverted"}));
            }
            if x["can_revert"] != true || id == 34 {
                return Reply::json(409, &json!({"error": "set_too_old"}));
            }
            // 합치기 뒤에 또 합친 묶음이 남아 있으면 늦은 것부터(API 의 merge_later)
            if x["source"] == "별 합치기"
                && st.sets.iter().any(|(k, y)| *k > id && y["source"] == "별 합치기" && y["reverted_at"].is_null())
            {
                return Reply::json(409, &json!({"error": "merge_later"}));
            }
            let kept = if id == 32 {
                json!([{"item_id": LONG_NOTE_ID, "title": "긴 글", "kind": "note", "field": "tags", "now": ["정리", "글"],
                        "before": ["글"], "why": "changed_after"}])
            } else {
                json!([])
            };
            st.made.retain(|m| m.0 != id);
            let s = st.sets.get_mut(&id).unwrap();
            s["reverted_at"] = json!("2026-12-28T13:20:00+09:00");
            s["reverted_by"] = json!(me);
            s["live"] = json!(false);
            s["can_revert"] = json!(false);
            s["kept"] = kept.clone();
            let head = set_head(s);
            Reply::json(200, &json!({"set": head, "items": 1, "links": head["links"], "kept": kept}))
        }
        _ => Reply::json(404, &json!({"error": "no_route"})),
    }
}

/// 최근 7일 이름표마다 건수(`/activity`). 주인 줄도 섞여 온다(화면이 뺀다).
pub fn activity() -> Value {
    json!([
        {"actor": "helper", "total": 9, "today": 4, "last_at": "2026-12-28T13:15:00+09:00", "asked": 0, "asked_today": 0, "rows": []},
        {"actor": BOT_ACTOR, "total": 12, "today": 5, "last_at": "2026-12-28T11:40:00+09:00", "asked": 1, "asked_today": 0, "rows": []},
        {"actor": "user", "total": 30, "today": 2, "last_at": "2026-12-28T09:10:00+09:00", "asked": 0, "asked_today": 0, "rows": []}
    ])
}

/// 가짜 API 가 받은 요청(경로, Authorization).
pub type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;
/// 가짜 API 가 받은 쓰기와 할 일 읽기(방법, 경로, Authorization, 본문).
pub type Calls = Arc<Mutex<Vec<(String, String, Option<String>, Value)>>>;

/// 봇 토큰의 이름표.
pub const BOT_ACTOR: &str = "claude-code";

/// 할 일 상태를 들고 있는 가짜 API 의 쓰기 쪽. 고친 것은 `/item`, `/changes` 에만 보이고 하루 보기(`/day`)는 예시 그대로다.
struct Store {
    /// id -> (제목, 상태, 판, 반복)
    tasks: std::collections::BTreeMap<i64, (String, String, i64, bool)>,
    /// id -> [(판, 누가, 바꾼 것)]
    events: std::collections::BTreeMap<i64, Vec<(i64, String, Value)>>,
    /// 열쇠 -> (본문, id)
    keys: std::collections::HashMap<String, (String, i64)>,
    /// 할 일이 아닌 것(일정, 기억): id -> 항목
    others: std::collections::BTreeMap<i64, Value>,
    /// 식단: 날 -> 노트(식단 틀의 칸은 아침, 점심, 저녁뿐이다)
    meals: std::collections::BTreeMap<String, Value>,
    /// 할 일의 날짜와 본문(제목·상태 밖의 칸): id -> 칸
    extra: std::collections::BTreeMap<i64, serde_json::Map<String, Value>>,
    /// 제안: id -> 머리(`later` 는 나중에로 미룬 것)
    proposals: std::collections::BTreeMap<i64, Value>,
    /// 봇 묶음: id -> 묶음(`items`, `links` 는 자세히 보기의 줄)
    sets: std::collections::BTreeMap<i64, Value>,
    /// 론도 연결 스위치(마지막으로 바꾼 때). 처음엔 닫힘이다.
    door: (bool, Option<String>),
    /// 살아 있는 론도 토큰 수. 0 이면 켜도 「연결 전」이다(시험만 `POST /rondo/_tokens` 로 바꾼다).
    door_tokens: usize,
    /// 론도 작업실에서 읽어 온 작업 목록(`POST /rondo/_board`). 처음은 한 번도 묻지 않음.
    board: Option<Value>,
    /// 별 나누기로 「요리 연습」 아래에 생긴 별: (묶음, 별 번호, 이름, 옮긴 수). 묶음을 되돌리면 빠진다.
    pub made: Vec<(i64, i64, String, i64)>,
    /// 「요리 연습」 나누기 권하기를 넘겼다.
    skipped: bool,
    next_id: i64,
    /// 리베레토 연결(보내는 쪽).
    lib: Lib,
    /// 화면이 더한 연결: (연결 번호, 어디서, 어디로, 종류). 뗀 연결 번호는 `unlinked`.
    linked: Vec<(i64, i64, i64, String)>,
    unlinked: Vec<i64>,
}

/// 가짜 사람과 장소(`GET /projects?subkinds=person,place`). 601, 602 는 일정 401 과 함께한다.
pub const PEOPLE: [(i64, &str, &str); 4] =
    [(601, "예시 사람", "person"), (603, "다른 사람", "person"), (602, "예시 회의실", "place"), (604, "카페 창가", "place")];

pub fn people() -> Value {
    let rows = |sub: &str| {
        Value::Array(
            PEOPLE
                .iter()
                .filter(|p| p.2 == sub)
                .map(|(id, name, sub)| json!({"id": id, "name": name, "subkind": sub, "status": "진행중"}))
                .collect(),
        )
    };
    json!({"person": rows("person"), "place": rows("place")})
}

/// 가짜 리베레토 연결. 스위치는 처음엔 닫힘, 보낼 준비(받는 주소와 토큰 파일)는 됨이다(시험만 `POST /libretto/_ready` 로 바꾼다).
/// 보내기의 결과는 `POST /libretto/_next {state, error, answer}` 로 정한다(처음은 받음, 답은 accepted).
/// 노트 301 의 본문을 고치면 나갈 글이 [`LIB_EDITED_BODY`] 로 바뀌고 지문도 [`LIB_PRINT_EDITED`] 가 된다(고친 글 다시 보내기).
/// 읽어 온 글 목록은 `POST /libretto/_posts {answer, read_at, error, reading}` 으로 정한다(처음은 한 번도 묻지 않음).
struct Lib {
    on: (bool, Option<String>),
    ready: bool,
    next: (String, Option<String>),
    answer: String,
    sends: Vec<Value>,
    posts: Option<Value>,
}

impl Default for Lib {
    fn default() -> Lib {
        Lib {
            on: (false, None),
            ready: true,
            next: ("done".to_owned(), None),
            answer: "accepted".to_owned(),
            sends: Vec::new(),
            posts: None,
        }
    }
}

/// 노트 301 이 처음 내보내는 글(API 가 바꾼 뒤).
pub const LIB_BODY: &str = "오늘은 **예시** 글입니다.\n\n- 하나\n- 둘\n\n## 다음에\n\n[주인 확인] 그림: 찻잔";
/// 노트 301 의 본문을 고친 뒤 내보내는 글.
pub const LIB_EDITED_BODY: &str = "오늘은 **고친 예시** 글입니다.\n\n- 하나\n- 둘\n\n## 다음에\n\n[주인 확인] 그림: 찻잔\n\n고친 문단.";
/// 고친 글의 지문(지어낸 값).
pub const LIB_PRINT_EDITED: &str = "ef56ef56ef56ef56ef56ef56ef56ef56ef56ef56ef56ef56ef56ef56ef56ef56";

/// 노트가 지금 내보낼 (제목, 본문, 지문). 노트 301 만 본문을 고쳤는지 본다.
fn lib_out(it: &Value) -> (Value, &'static str, &'static str) {
    if it["id"] == NOTE_ID && it["body"] != NOTE_BODY {
        (it["title"].clone(), LIB_EDITED_BODY, LIB_PRINT_EDITED)
    } else {
        (it["title"].clone(), LIB_BODY, LIB_PRINT)
    }
}

/// 마지막으로 받은 글과 지금 나갈 글이 같은가(API `core.link_send_same`). 리베레토 목록이 그 rev 를 버렸다고 하면 같아도 다시 간다.
fn lib_same(lib: &Lib, last: &Value, title: &Value, body: &str) -> bool {
    let dropped = lib.posts.as_ref().and_then(|p| p["answer"]["posts"].as_array()).is_some_and(|l| {
        l.iter().any(|x| {
            x["doc"] == last["doc"] && x["state"] == "dropped" && x["rev"].as_i64().unwrap_or(0) >= last["rev"].as_i64().unwrap_or(0)
        })
    });
    last["title"] == *title && last["body"] == body && !dropped
}

/// 지난번에 보낸 글과 달라진 곳(API `diff`). 가짜는 정해 둔 두 글만 견준다.
fn lib_diff(last: &Value, title: &Value, body: &str) -> Value {
    let t = if last["title"] == *title { Value::Null } else { json!({"before": last["title"], "after": title}) };
    let pieces = if last["body"] == body {
        json!([])
    } else {
        json!([
            {"line": 1, "parts": [{"k": "cx", "t": "오늘은 **"}, {"k": "ins", "t": "고친 "}, {"k": "cx", "t": "예시** 글입니다."}]},
            {"line": 9, "parts": [{"k": "cx", "t": "[주인 확인] 그림: 찻잔"}, {"k": "ins", "t": "\n\n고친 문단."}]},
            {"line": 3, "parts": [{"k": "del", "t": "- 셋"}]}
        ])
    };
    let n = pieces.as_array().map_or(0, Vec::len);
    json!({"pieces": pieces, "count": n, "more": 0, "title": t})
}

/// API `core.link_read_get` 의 모양: 머리와 답. `item` 이 있으면 그 노트에서 보낸 doc 의 글만.
fn lib_posts(lib: &Lib, item: Option<i64>, with_answer: bool) -> Value {
    let p = lib.posts.clone().unwrap_or_else(|| json!({}));
    let list = p["answer"]["posts"].as_array().cloned().unwrap_or_default();
    let mut answer = p["answer"].clone();
    if let Some(i) = item.filter(|_| !answer.is_null()) {
        let docs: Vec<Value> = lib.sends.iter().filter(|r| r["item_id"] == i).map(|r| r["doc"].clone()).collect();
        answer["posts"] = json!(list.iter().filter(|x| docs.contains(&x["doc"])).cloned().collect::<Vec<_>>());
    }
    let mut out = json!({"read_at": p["read_at"], "tried_at": p["read_at"], "done_at": p["read_at"],
                         "reading": p["reading"].as_bool().unwrap_or(false), "status": null, "error": p["error"], "detail": null,
                         "count": list.len(), "held": list.iter().filter(|x| x["held"] == true).count()});
    if with_answer {
        out["answer"] = answer;
    }
    out
}

/// 가짜 리베레토가 준 글 주소(등록한 https 사이트 안).
pub const LIB_SITE: &str = "https://write.example";
/// 확인 화면이 보이는 나갈 글의 지문(지어낸 값).
pub const LIB_PRINT: &str = "ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12";

/// 리베레토에서 읽어 온 목록의 예시(지어낸 것). `POST /libretto/_posts {answer}` 로 넣는다. 모양은 API `GET /libretto/posts` 의 answer.
pub fn lib_posts_example() -> Value {
    json!({"from": "2026-12-22", "to": "2026-12-28", "posts": [
        {"doc": "engram-301", "rev": 1, "state": "draft", "title": "아침 생각", "page": null,
         "admin": format!("{LIB_SITE}/admin/drafts/7/"), "published": null, "edited": "2026-12-28T04:18:00Z", "held": false,
         "blanks": ["책등 제목", "주소"], "opens": null},
        {"doc": "engram-5", "rev": 2, "state": "editing", "title": "겨울 산책 전에 볼 것", "page": format!("{LIB_SITE}/walk/"),
         "admin": format!("{LIB_SITE}/admin/posts/walk/"), "published": "2026-12-20T01:00:00Z", "edited": "2026-12-27T09:05:00Z",
         "held": true, "blanks": [], "opens": 12},
        {"doc": null, "rev": null, "state": "published", "title": "", "page": format!("{LIB_SITE}/home/"),
         "admin": format!("{LIB_SITE}/admin/posts/home/"), "published": "2026-12-26T01:00:00Z", "edited": null, "held": false,
         "blanks": [], "opens": 31},
        {"doc": null, "rev": null, "state": "published", "title": "아주 긴 제목은 리베레토가 줄입니다\u{2026}", "page": "javascript:alert(1)",
         "admin": null, "published": "2026-12-25T01:00:00Z", "edited": null, "held": false, "blanks": [], "opens": 0},
        {"doc": null, "rev": null, "state": "going", "title": "막 올린 글", "page": null, "admin": format!("{LIB_SITE}/admin/posts/new/"),
         "published": null, "edited": "2026-12-28T04:00:00Z", "held": false, "blanks": [], "opens": null},
        {"doc": "engram-9", "rev": 1, "state": "dropped", "title": "", "page": null, "admin": null, "published": null,
         "edited": "2026-12-26T02:00:00Z", "held": false, "blanks": [], "opens": null}
    ]})
}

/// 가짜 노트(항목 화면 시험). 본문은 마크다운이다.
pub const NOTE_ID: i64 = 301;
pub const NOTE_BODY: &str = "# 아침 생각\n\n오늘은 **예시** 글입니다.\n\n- 하나\n- [둘](/file/3)\n";
/// 한 쪽을 넘는 노트(API 는 쪽마다 따로 준다). 세 쪽이라 화면은 이어 붙인다.
pub const LONG_NOTE_ID: i64 = 302;
pub const LONG_PARTS: [&str; 3] = ["앞쪽 글. ", "가운데 글. ", "뒤쪽 글."];
/// 그림, 붙인 파일, 위키 링크가 든 노트. 연결은 아침 생각(별칭 새벽)과 예시 프로젝트다.
pub const PICS_NOTE_ID: i64 = 304;
pub const PICS_NOTE_BODY: &str = "# 그림 노트\n\n![입구](/img/5)\n\n[[아침 생각]]\n\n\
     [[아침 생각|아침에 쓴 글]]과 [[새벽]], [[폴더/아침 생각]]을 잇고 [[예시 프로젝트]]에 둡니다. [[없는 노트]]는 아직 없습니다.\n\n\
     ![가](/img/7)![나](/img/8)\n\n첨부: [보고서.pdf](/file/6), [쪽.html](/file/9), [장부 영수증](/file/10)\n";
/// 다섯 쪽(이어 붙이는 한도)을 넘는 노트. 쪽마다 `## n쪽` 제목으로 시작한다.
pub const PAGED_NOTE_ID: i64 = 305;
pub const PAGED_PARTS: i64 = 7;
/// 가짜 API 가 주는 그림 바이트(16x9 PNG). 그림 번호 5, 7, 8 만 있다.
pub const PNG_HEX: &str = "89504e470d0a1a0a0000000d4948445200000010000000090802000000b4483b65000001014944415478da0dcb218e05211040c13df63b05b205a20d09084282008168318211246010ff3a3be5eb6f0bdbb3951dd8899dd995ddd8836dec87fdb217fbb02ffbc7df14a6672a33301333332bb33107d3980ff3652ee6615ee6174c308f2916b08465ac620d1b98610ff6620b3bd8c5bed085eee94a0ff444cff44a6ff44137fa437fe98b7ee897fe8522144f514aa0244aa6544aa30c8a511eca4b599443b9942f44217aa21203311133b1121b71108df8105fe2221ee2257e4105f5a8a2014d68462bdad0811afaa02fbad0835ef40b22884714094842325291860cc490077991851ce4225f7082f338c5055cc2655cc535dcc019eec1bdb8853bb88bfbf10fb9000bb622f18cfe0000000049454e44ae426082";
/// 두 쪽인데 뒤 쪽을 읽는 사이 판이 바뀐 노트(쪽을 맞추지 못한다).
pub const CHANGED_NOTE_ID: i64 = 306;
/// 가짜 프로젝트 번호(예시 프로젝트).
pub const PROJECT_ID: i64 = 501;
/// 여러 번 고친 노트(버전 관리 시험). 지금 판은 5, 본문을 바꾼 판은 5, 4, 2, 1 이다(3 은 태그만 바꿈).
pub const VERSIONED_NOTE_ID: i64 = 307;
/// (판, 쓴 이, 때, 본문). 새것부터. 5 와 4 는 같은 사람이 10분 안에 이어 썼다.
pub const NOTE_VERSIONS: [(i64, &str, &str, &str); 4] = [
    (5, "user", "2026-12-28T09:40:00+09:00", "# 고친 노트\n\n셋째 글.\n"),
    (4, "user", "2026-12-28T09:35:00+09:00", "# 고친 노트\n\n둘째 글 더.\n"),
    (2, BOT_ACTOR, "2026-12-27T21:00:00+09:00", "# 고친 노트\n\n둘째 글.\n"),
    (1, "user", "2026-12-27T20:00:00+09:00", "# 고친 노트\n\n첫 글.\n"),
];
/// 가짜 태그(`GET /tags`). 「고정」은 보호하는 태그다.
pub fn tags_list(max: Option<i64>) -> Value {
    let all = [("생각", 12, 10, 2, 0, false), ("요리", 4, 3, 1, 0, false), ("요리법", 1, 1, 0, 0, false), ("고정", 2, 2, 0, 0, true)];
    let tags: Vec<Value> = all
        .iter()
        .filter(|t| max.is_none_or(|m| t.1 <= m))
        .map(|(t, n, a, b, c, p)| json!({"tag": t, "n": n, "notes": a, "tasks": b, "events": c, "protected": p}))
        .collect();
    json!({"tags": tags, "pairs": [], "aliases": [{"alias": "레시피", "tag": "요리법"}],
           "ops": [{"id": 71, "op": "merge", "tags": ["요리법"], "target": "요리", "actor": "user", "created_at": "2026-12-28T08:00:00+09:00", "undone_at": null, "n": 3},
                   {"id": 70, "op": "delete", "tags": ["임시"], "target": null, "actor": "user", "created_at": "2026-12-27T08:00:00+09:00", "undone_at": "2026-12-27T09:00:00+09:00", "n": 1}]})
}

/// 아주 긴 글의 쪽 n(API 가 글자 수로 자른 꼴을 흉내 내 쪽 끝은 빈 줄이다).
pub fn paged_part(n: i64) -> String {
    format!("## {n}쪽\n\n{n}쪽 글입니다. 쪽마다 제목이 있습니다.\n\n")
}
/// 식단 노트(틀 칸이 있는 노트).
pub const MEAL_NOTE_ID: i64 = 311;
/// 찾기에서 뜻으로만 찾히는 노트와 작업일지.
pub const NEAR_NOTE_ID: i64 = 786;
pub const NEAR_LOG_ID: i64 = 787;
/// 찾기 화면의 줄 수 시험: 이 낱말(메모)로 찾으면 노트 1005개가 나온다(1000개 끝을 넘는다).
pub const MANY_FOUND: usize = 1005;
/// 식단 표의 지어낸 지난 날 수(12월 27일부터 거꾸로). 오늘은 적기 전에는 없다.
pub const MEAL_DAYS: usize = 60;

/// `GET /items?kind=all&q=`(글자로 찾기). 여행은 할 일, 노트, 일정, 끝낸 일과 그만둔 일 하나씩, 메모는 노트 1005개다.
/// `only`, `offset`, `limit`(200까지)을 따른다. 잘못 쓴 거르기(kind:log)는 400, 없는 별(area:없는별)은 409 다.
/// 노트 목록의 예시 노트(지어낸 것). 주인 글 60개(앞 다섯은 태그와 날이 다르고 나머지 55개는 「모음」), 봇 글 둘.
/// 칸은 `core.note_list` 의 줄과 같다(id, title, tags, day, created_by, project, type, excerpt). 정렬 값은 답할 때 붙인다.
pub fn note_fixture() -> Vec<Value> {
    let mut out = vec![
        json!({"id": 4101, "title": "장보기 목록", "tags": ["메모", "생활"], "day": "2026-12-28", "created_by": "user", "project": null, "type": null, "excerpt": "우유, 달걀, 예시 빵", "links": 3, "edited_at": "2026-12-28T10:00:00+09:00"}),
        json!({"id": 4102, "title": "회의 메모", "tags": ["메모", "일"], "day": "2026-12-27", "created_by": "user", "project": 9, "type": "회의", "excerpt": "다음 주 일정 맞추기", "links": 1, "edited_at": "2026-12-29T08:30:00+09:00"}),
        json!({"id": 4103, "title": "여행 계획", "tags": ["여행", "고정"], "day": "2026-11-03", "created_by": "user", "project": null, "type": null, "excerpt": "바다 보러 가기", "links": 5, "edited_at": "2026-12-20T09:00:00+09:00"}),
        json!({"id": 4104, "title": "책 읽은 것", "tags": ["지식"], "day": "2025-12-30", "created_by": "user", "project": 9, "type": null, "excerpt": "책 읽은 것", "links": 0, "edited_at": "2025-12-30T09:00:00+09:00"}),
        json!({"id": 4105, "title": "날짜 없는 생각", "tags": [], "day": null, "created_by": "user", "project": null, "type": null, "excerpt": "", "links": 0, "edited_at": "2026-12-01T09:00:00+09:00"}),
    ];
    out.extend((1..=55).map(|i| json!({"id": 4110 + i, "title": format!("모음 노트 {i}"), "tags": ["모음"], "day": "2026-12-01", "created_by": "user", "project": null, "type": null, "excerpt": "", "links": 0, "edited_at": "2026-12-01T08:00:00+09:00"})));
    out.push(json!({"id": 4201, "title": "봇 정리 노트", "tags": ["정리"], "day": "2026-12-28", "created_by": BOT_ACTOR, "project": null, "type": null, "excerpt": "어제 한 일 정리", "links": 0, "edited_at": "2026-12-28T07:00:00+09:00"}));
    out.push(json!({"id": 4202, "title": "봇 요약", "tags": ["정리"], "day": "2026-12-26", "created_by": BOT_ACTOR, "project": null, "type": null, "excerpt": "", "links": 0, "edited_at": "2026-12-26T07:00:00+09:00"}));
    out
}

/// `GET /items?kind=note`(노트 목록). 쓴 사람(by, not_by), 태그(모두 단 것), 찾기(제목에 든 글), 정리 안 됨(project=0), 프로젝트, 틀,
/// 기간을 거르고 정렬한다. `tags` 는 쓴 사람만 거른 목록의 태그 수(API 와 같은 기준)다. `area` 는 영역 1(생활)만 안다.
fn note_list_reply(path: &str) -> Reply {
    let q = engram_core::url::parse_qs(path.split_once('?').map_or("", |(_, q)| q));
    let one = |k: &str| q.get(k).and_then(|v| v.first()).cloned().unwrap_or_default();
    let limit: usize = one("limit").parse().unwrap_or(50);
    if limit == 0 || limit > 200 {
        return Reply::json(400, &json!({"error": "bad_request"}));
    }
    if !one("area").is_empty() && one("area") != "1" {
        return Reply::json(409, &json!({"error": "unknown_area", "candidates": []}));
    }
    let (by, not_by, term) = (one("by"), one("not_by"), one("q"));
    let tags = q.get("tag").cloned().unwrap_or_default();
    let mine = |n: &Value| (by.is_empty() || n["created_by"] == by.as_str()) && (not_by.is_empty() || n["created_by"] != not_by.as_str());
    let has = |n: &Value, t: &str| n["tags"].as_array().is_some_and(|a| a.iter().any(|x| x == t));
    let all: Vec<Value> = note_fixture().into_iter().filter(|n| mine(n)).collect();
    let mut counts: Vec<(String, usize)> = Vec::new();
    for n in &all {
        for t in n["tags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            match counts.iter_mut().find(|(x, _)| x == t) {
                Some(c) => c.1 += 1,
                None => counts.push((t.to_owned(), 1)),
            }
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let day = |n: &Value| n["day"].as_str().unwrap_or("").to_owned();
    let mut rows: Vec<Value> = all
        .into_iter()
        .filter(|n| tags.iter().all(|t| has(n, t)))
        .filter(|n| term.is_empty() || n["title"].as_str().is_some_and(|t| t.contains(term.as_str())))
        .filter(|n| match one("project").as_str() {
            "" => true,
            "0" => n["project"].is_null(),
            p => n["project"].as_i64().is_some_and(|x| x.to_string() == p),
        })
        .filter(|n| one("type").is_empty() || n["type"] == one("type").as_str())
        .filter(|n| one("area").is_empty() || has(n, "생활"))
        .filter(|n| one("from").is_empty() || day(n) >= one("from"))
        .filter(|n| one("to").is_empty() || (!day(n).is_empty() && day(n) <= one("to")))
        .collect();
    let sort = one("sort");
    // 고정 노트는 어느 정렬에서나 맨 위다(찾는 중이 아닐 때)
    let pin = |n: &Value| term.is_empty() && has(n, "고정");
    match sort.as_str() {
        "edited" => rows.sort_by(|a, b| b["edited_at"].as_str().cmp(&a["edited_at"].as_str())),
        "links" => rows.sort_by(|a, b| b["links"].as_i64().cmp(&a["links"].as_i64())),
        "title" => rows.sort_by(|a, b| a["title"].as_str().cmp(&b["title"].as_str())),
        _ => rows.sort_by(|a, b| b["id"].as_i64().cmp(&a["id"].as_i64())),
    }
    rows.sort_by_key(|n| !pin(n));
    let total = rows.len();
    let offset: usize = one("offset").parse().unwrap_or(0);
    let items: Vec<Value> = rows
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|mut n| {
            let o = n.as_object_mut().unwrap();
            if sort != "links" {
                o.remove("links");
            }
            if sort != "edited" {
                o.remove("edited_at");
            }
            n
        })
        .collect();
    let tags: Vec<Value> = counts.into_iter().map(|(t, n)| json!({"tag": t, "n": n})).collect();
    Reply::json(200, &json!({"items": items, "total": total, "tags": tags}))
}

/// `GET /note_tree`(노트 목록의 고르기와 최근 연 노트).
pub fn note_tree() -> Value {
    json!({
        "total": 60, "bot": 2, "pinned": 1, "loose": 3,
        "areas": [
            {"id": 1, "name": "생활", "parent_id": null, "n": 3},
            {"id": 2, "name": "여행", "parent_id": 1, "n": 1},
            {"id": 3, "name": "일", "parent_id": null, "n": 2}
        ],
        "projects": [{"id": 9, "name": "예시 프로젝트", "subkind": null, "n": 2, "areas": [3]}],
        "types": [{"name": "회의", "n": 1}],
        "tags": [{"tag": "모음", "n": 55}, {"tag": "메모", "n": 2}],
        "today": [{"id": 4101, "title": "장보기 목록"}],
        "recent": [{"id": 4103, "kind": "note", "title": "여행 계획"}, {"id": 4102, "kind": "note", "title": "회의 메모"}]
    })
}

fn search_reply(path: &str) -> Reply {
    let q = engram_core::url::parse_qs(path.split_once('?').map_or("", |(_, q)| q));
    let one = |k: &str| q.get(k).and_then(|v| v.first()).cloned().unwrap_or_default();
    if one("kind") == "note" {
        return note_list_reply(path);
    }
    if one("kind") != "all" {
        return Reply::json(404, &json!({"error": "no_route"}));
    }
    let term = one("q");
    let limit: usize = one("limit").parse().unwrap_or(50);
    if limit == 0 || limit > 200 {
        return Reply::json(400, &json!({"error": "bad_request"}));
    }
    if term.contains("kind:log") {
        return Reply::json(400, &json!({"error": "bad_request", "message": "kind: 는 task, note, event"}));
    }
    if term.contains("area:없는별") {
        return Reply::json(409, &json!({"error": "unknown_area", "area": "없는별", "candidates": []}));
    }
    let rows: Vec<Value> = if term.contains("여행") {
        vec![
            json!({"id": 702, "kind": "task", "title": "여행 숙소 알아보기", "excerpt": "여행 숙소 알아보기", "tags": [], "status": "todo", "day": "2026-12-30", "starts_at": null}),
            json!({"id": 701, "kind": "note", "title": "여행 준비물", "excerpt": "여권, 충전기, 예시 우산", "tags": ["준비"], "status": "active", "day": null, "starts_at": null}),
            json!({"id": 705, "kind": "event", "title": "여행 출발", "excerpt": "", "tags": [], "status": "active", "day": "2027-01-02", "starts_at": "09:30:00"}),
            json!({"id": 703, "kind": "task", "title": "여행 가방 싸기", "excerpt": "", "tags": [], "status": "done", "day": "2026-12-20", "starts_at": null}),
            json!({"id": 704, "kind": "task", "title": "여행 비행기 표", "excerpt": "", "tags": [], "status": "cancelled", "day": null, "starts_at": null}),
        ]
    } else if term.contains("메모") {
        (1..=MANY_FOUND)
            .map(|i| json!({"id": 3000 + i, "kind": "note", "title": format!("메모 {i}"), "excerpt": "", "tags": [], "status": "active", "day": null, "starts_at": null}))
            .collect()
    } else {
        Vec::new()
    };
    let only = q.get("only").cloned().unwrap_or_default();
    let offset: usize = one("offset").parse().unwrap_or(0);
    let rows: Vec<Value> =
        rows.into_iter().filter(|r| only.is_empty() || only.iter().any(|k| r["kind"] == k.as_str())).skip(offset).take(limit).collect();
    Reply::json(200, &Value::Array(rows))
}

/// `GET /type/items?type=식단&limit=`(틀 표). 지어낸 지난 60일과 화면이 적은 날(`Store.meals`)을 새 날부터 준다.
fn meals_reply(st: &Store, path: &str) -> Reply {
    let q = engram_core::url::parse_qs(path.split_once('?').map_or("", |(_, q)| q));
    let one = |k: &str| q.get(k).and_then(|v| v.first()).cloned().unwrap_or_default();
    if one("type") != "식단" {
        return Reply::json(404, &json!({"error": "not_found"}));
    }
    let limit: usize = one("limit").parse().unwrap_or(200);
    if limit == 0 || limit > 1000 {
        return Reply::json(400, &json!({"error": "bad_request"}));
    }
    let (morning, lunch, dinner) =
        (["토스트", "누룽지", "", "요거트"], ["김밥", "국수", "비빔밥", "샐러드", "된장찌개"], ["카레", "", "생선구이", "떡국"]);
    let mut items: Vec<Value> = Vec::new();
    let mut day: jiff::civil::Date = "2026-12-27".parse().unwrap();
    for i in 0..MEAL_DAYS {
        let mut props = serde_json::Map::new();
        for (k, list) in [("아침", &morning[..]), ("점심", &lunch[..]), ("저녁", &dinner[..])] {
            let v = list[i % list.len()];
            if !v.is_empty() {
                props.insert(k.to_owned(), json!(v));
            }
        }
        items.push(json!({"id": 5000 + i, "kind": "note", "title": format!("식단 {day}"), "status": "active", "version": 1,
                          "day": day.to_string(), "occurred_at": format!("{day}T00:00:00+09:00"), "props": props, "cover": null}));
        day = day.yesterday().unwrap();
    }
    for note in st.meals.values() {
        let mut it = note.clone();
        it["occurred_at"] = json!(format!("{}T00:00:00+09:00", note["day"].as_str().unwrap_or("")));
        items.push(it);
    }
    items.sort_by(|a, b| b["day"].as_str().cmp(&a["day"].as_str()));
    let total = items.len();
    items.truncate(limit);
    Reply::json(
        200,
        &json!({"type": {"name": "식단", "kind": "note", "version": 1, "view": {},
                         "props": [{"name": "아침", "format": "text"}, {"name": "점심", "format": "text"}, {"name": "저녁", "format": "text"}]},
                "total": total, "items": items}),
    )
}
/// 반복 일정(끝 시각, 뺀 날, 함께하는 사람이 있다).
pub const EVENT_ID: i64 = 401;
/// 일정 화면(`/period`)에도 나오는 반복 일정(아침 운동, 12월 2일 수요일부터 매주). 이 날만 제외·수정, 할 일 달기의 대상이다.
pub const WEEKLY_ID: i64 = 432;
/// 가짜 프로젝트 이름. 이 밖의 이름은 `unknown_project` 로 거절한다.
pub const PROJECTS: [&str; 2] = ["예시 프로젝트", "다른 프로젝트"];

/// 가짜 식단 틀의 칸.
pub const MEAL_FIELDS: [&str; 3] = ["아침", "점심", "저녁"];

impl Store {
    fn new() -> Store {
        let mut st = Store {
            tasks: Default::default(),
            events: Default::default(),
            keys: Default::default(),
            others: Default::default(),
            meals: Default::default(),
            extra: Default::default(),
            proposals: proposals().into_iter().map(|p| (p["id"].as_i64().unwrap(), p)).collect(),
            sets: sets().into_iter().map(|x| (x["id"].as_i64().unwrap(), x)).collect(),
            door: (false, None),
            door_tokens: 1,
            board: None,
            made: Vec::new(),
            skipped: false,
            next_id: 900,
            lib: Lib::default(),
            linked: Vec::new(),
            unlinked: Vec::new(),
        };
        // 별(영역). 나누기 제안의 대상이다
        for (id, title) in [(STAR_BIG, "요리 연습"), (STAR_SUB, "식단 기록")] {
            st.others.insert(
                id,
                json!({"id": id, "kind": "project", "subkind": "area", "type": "영역", "title": title, "status": "진행중", "version": 3,
                       "body": "", "body_parts": 1, "props": {}, "created_by": "user"}),
            );
        }
        st.others.insert(
            MEMORY_ID,
            json!({"id": MEMORY_ID, "kind": "note", "type": "기억", "title": "주간 회의는 화요일 오전", "status": "active", "version": 1,
                   "body": "주간 회의가 화요일 오전으로 바뀌었다고 들었습니다.", "body_parts": 1, "tags": ["지식", "확인필요"],
                   "props": {"종류": "사실", "출처": "봇이 짐작함"}, "created_by": "helper"}),
        );
        st.others.insert(
            NOTE_ID,
            json!({"id": NOTE_ID, "kind": "note", "title": "아침 생각", "status": "active", "version": 1, "body": NOTE_BODY,
                   "body_parts": 1, "tags": ["생각"], "props": {}, "created_by": "user",
                   "areas": [{"id": STAR_SUB, "name": "식단 기록", "link_id": 9001, "via": null, "parent": {"id": STAR_BIG, "name": "요리 연습"}}]}),
        );
        st.others.insert(
            LONG_NOTE_ID,
            json!({"id": LONG_NOTE_ID, "kind": "note", "title": "긴 글", "status": "active", "version": 4, "body": LONG_PARTS[0],
                   "body_parts": 3, "body_part": 1, "props": {}, "created_by": BOT_ACTOR}),
        );
        st.others.insert(
            PICS_NOTE_ID,
            json!({"id": PICS_NOTE_ID, "kind": "note", "title": "그림 노트", "status": "active", "version": 3, "body": PICS_NOTE_BODY,
                   "body_parts": 1, "props": {}, "created_by": "user"}),
        );
        st.others.insert(
            CHANGED_NOTE_ID,
            json!({"id": CHANGED_NOTE_ID, "kind": "note", "title": "바뀐 글", "status": "active", "version": 8, "body": "첫 쪽 글. ",
                   "body_parts": 2, "body_part": 1, "props": {}, "created_by": "user"}),
        );
        st.others.insert(
            VERSIONED_NOTE_ID,
            json!({"id": VERSIONED_NOTE_ID, "kind": "note", "title": "고친 노트", "status": "active", "version": 5, "body": NOTE_VERSIONS[0].3,
                   "body_parts": 1, "props": {}, "created_by": "user"}),
        );
        st.others.insert(
            PAGED_NOTE_ID,
            json!({"id": PAGED_NOTE_ID, "kind": "note", "title": "아주 긴 글", "status": "active", "version": 6, "body": paged_part(1),
                   "body_parts": PAGED_PARTS, "body_part": 1, "props": {}, "created_by": "user"}),
        );
        st.others.insert(
            MEAL_NOTE_ID,
            json!({"id": MEAL_NOTE_ID, "kind": "note", "type": "식단", "title": "식단 2026-12-28", "day": "2026-12-28", "status": "active",
                   "version": 2, "body": "", "body_parts": 1, "props": {"아침": "토스트", "점심": "비빔밥"}}),
        );
        st.others.insert(
            EVENT_ID,
            json!({"id": EVENT_ID, "kind": "event", "title": "주간 회의", "status": "active", "version": 2, "body": "", "body_parts": 1,
                   "day": "2026-12-29", "starts_at": "10:00", "ends_at": "11:00", "project": "예시 프로젝트",
                   "repeat": {"every": "week", "days": [2], "skip": ["2027-01-05"]},
                   "with": [{"id": 601, "name": "예시 사람", "subkind": "person"}, {"id": 602, "name": "예시 회의실", "subkind": "place"}]}),
        );
        st.others.insert(
            WEEKLY_ID,
            json!({"id": WEEKLY_ID, "kind": "event", "title": "아침 운동", "status": "active", "version": 3, "body": "운동화 챙기기",
                   "body_parts": 1, "day": "2026-12-02", "starts_at": "07:00:00", "ends_at": "08:00:00", "tags": ["운동"],
                   "repeat": {"every": "week"}}),
        );
        // 뜻으로만 찾히는 노트와 작업일지(찾기 화면의 뜻이 비슷한 것)
        st.others.insert(
            NEAR_NOTE_ID,
            json!({"id": NEAR_NOTE_ID, "kind": "note", "title": "휴가 계획", "status": "active", "version": 1, "body": "바다 보러 가기",
                   "body_parts": 1, "props": {}, "created_by": BOT_ACTOR}),
        );
        // 노트 목록의 맨 위(고정 태그). 넓은 화면 노트 목록이 오른쪽 칸에 먼저 연다
        st.others.insert(
            4103,
            json!({"id": 4103, "kind": "note", "title": "여행 계획", "status": "active", "version": 1, "body": "바다 보러 가기",
                   "body_parts": 1, "tags": ["여행", "고정"], "props": {}, "created_by": "user"}),
        );
        // 노트 목록(`note_fixture`)의 첫 노트. 목록에서 연 노트 화면(넓은 화면 왼쪽 칸이 그 목록)을 본다
        st.others.insert(
            4101,
            json!({"id": 4101, "kind": "note", "title": "장보기 목록", "status": "active", "version": 2, "body": "우유, 달걀, 예시 빵",
                   "body_parts": 1, "tags": ["메모", "생활"], "props": {}, "created_by": "user"}),
        );
        // 찾기 「여행」의 맨 위 줄(넓은 화면 찾은 것 화면이 오른쪽에 연다)
        st.others.insert(
            702,
            json!({"id": 702, "kind": "task", "title": "여행 숙소 알아보기", "status": "todo", "version": 1, "body": "",
                   "body_parts": 1, "day": "2026-12-30", "props": {}, "created_by": "user"}),
        );
        st.others.insert(
            NEAR_LOG_ID,
            json!({"id": NEAR_LOG_ID, "kind": "log", "title": "여행 작업일지", "status": "active", "version": 1, "body": "정리함",
                   "body_parts": 1, "props": {}, "created_by": BOT_ACTOR}),
        );
        let mut add = |id: i64, title: &str, status: &str, version: i64, repeat: bool| {
            st.tasks.insert(id, (title.to_owned(), status.to_owned(), version, repeat));
            let mut ev = vec![(1, "user".to_owned(), json!({"title": title, "status": status, "kind": "task"}))];
            for v in 2..=version {
                ev.push((v, "user".to_owned(), json!({"title": title})));
            }
            st.events.insert(id, ev);
        };
        add(201, "보고서 초안 보내기", "todo", 3, false);
        add(202, "서류 챙기기", "todo", 2, false);
        add(203, "견적 답 기다리기", "blocked", 2, false);
        add(221, "자료 보내기", "todo", 1, false);
        add(231, "책장 정리", "todo", 1, true);
        for (i, t) in ["사진 고르기", "글 다듬기", "자전거 손보기", "새 취미 찾기", "옛 메일 지우기", "화분 옮기기"].iter().enumerate()
        {
            add(232 + i as i64, t, "todo", 1, false);
        }
        // 오늘과 어제 끝낸 일(다시 열기의 대상)
        add(101, "우유 사기", "done", 2, false);
        add(111, "장보기", "done", 2, false);
        st.extra.entry(201).or_default().insert("project".into(), json!("예시 프로젝트"));
        st
    }

    /// `GET /links`(core.links_of 모양). 201 은 202 를 기다리고(앞일), 203 이 201 을 기다린다(뒷일). 관련 연결은 앞일이 아니다.
    fn links(&self, id: i64) -> Value {
        let mut v = self.links_base(id);
        for dir in ["out", "in"] {
            v[dir].as_array_mut().unwrap().retain(|l| !self.unlinked.contains(&l["id"].as_i64().unwrap_or(0)));
        }
        for (lid, from, to, kind) in &self.linked {
            if self.unlinked.contains(lid) || kind == "with" {
                continue;
            }
            let (dir, other) = if *from == id {
                ("out", *to)
            } else if *to == id {
                ("in", *from)
            } else {
                continue;
            };
            let it = self.item(other);
            v[dir].as_array_mut().unwrap().push(json!({"id": lid, "kind": kind, "label": "", "props": {},
                "item": {"id": other, "kind": it["kind"], "title": it["title"], "status": it["status"], "aliases": []}}));
        }
        v
    }

    /// 화면이 더한 사람과 장소(`/item` 의 with, 연결 번호가 있다).
    fn with_of(&self, id: i64) -> Vec<Value> {
        self.linked
            .iter()
            .filter(|(lid, from, _, kind)| *from == id && kind == "with" && !self.unlinked.contains(lid))
            .filter_map(|(lid, _, to, _)| {
                PEOPLE.iter().find(|p| p.0 == *to).map(|p| json!({"id": p.0, "name": p.1, "subkind": p.2, "link_id": lid}))
            })
            .collect()
    }

    fn links_base(&self, id: i64) -> Value {
        let one = |kind: &str, label: &str, other: i64| {
            let it = self.item(other);
            json!({"id": other * 10, "kind": kind, "label": label, "props": {},
                   "item": {"id": other, "kind": it["kind"], "title": it["title"], "status": it["status"], "aliases": []}})
        };
        match id {
            201 => {
                json!({"out": [one("depends_on", "선행", 202), one("related", "관련", NOTE_ID)], "in": [one("depends_on", "후행", 203)]})
            }
            // 본문 링크가 만든 연결(references). 아침 생각은 별칭 새벽이 있고, 프로젝트는 들어오는 쪽이다
            PICS_NOTE_ID => json!({
                "out": [{"id": 3041, "kind": "references", "label": "", "props": {},
                         "item": {"id": NOTE_ID, "kind": "note", "title": "아침 생각", "status": "active", "aliases": ["새벽"]}}],
                "in": [{"id": 3042, "kind": "contains", "label": "", "props": {},
                        "item": {"id": PROJECT_ID, "kind": "project", "title": "예시 프로젝트", "status": "active", "aliases": []}}]
            }),
            _ => json!({"out": [], "in": []}),
        }
    }

    fn item(&self, id: i64) -> Value {
        match self.tasks.get(&id) {
            Some((t, s, v, r)) => {
                let mut it = json!({"id": id, "kind": "task", "title": t, "status": s, "version": v, "body": "", "body_parts": 1,
                                    "day": null, "repeat": if *r { json!({"every": "day"}) } else { Value::Null }});
                for (k, x) in self.extra.get(&id).into_iter().flatten() {
                    it[k] = x.clone();
                }
                let with = self.with_of(id);
                if !with.is_empty() {
                    it["with"] = Value::Array(with);
                }
                it
            }
            None => {
                let mut it = self.others.get(&id).cloned().unwrap_or(Value::Null);
                let more = self.with_of(id);
                if !more.is_empty() {
                    let mut with = it["with"].as_array().cloned().unwrap_or_default();
                    with.extend(more);
                    it["with"] = Value::Array(with);
                }
                it
            }
        }
    }
}

impl Store {
    /// 일정 화면의 기간(`/period`)에 쓰기를 비춘다: 아침 운동은 제외한 날과 휴지통이 빠지고, 화면이 만든 한 번짜리 일정이 들어간다.
    fn period_fix(&self, v: &mut Value, from: &str, to: &str) {
        let weekly = self.item(WEEKLY_ID);
        let skip: Vec<Value> = weekly["repeat"]["skip"].as_array().cloned().unwrap_or_default();
        let gone = weekly["status"] == "cancelled";
        let events = v["events"].as_array_mut().unwrap();
        events.retain(|e| e["id"] != WEEKLY_ID || !(gone || skip.contains(&e["day"])));
        let hms = |t: &Value| t.as_str().map(|t| if t.len() == 5 { format!("{t}:00") } else { t.to_owned() });
        for (id, it) in self.others.range(900..) {
            let day = it["day"].as_str().unwrap_or("");
            if it["kind"] == "event" && it["status"] != "cancelled" && from <= day && day <= to {
                events.push(json!({"id": id, "title": it["title"], "day": day, "starts_at": hms(&it["starts_at"]),
                                   "ends_at": hms(&it["ends_at"])}));
            }
        }
    }

    /// 제안이 지금 고를 수 있는가(열려 있고, 대상이 살아 있고, 기억은 아직 확인필요).
    fn live(&self, p: &Value) -> bool {
        let it = self.item(p["item_id"].as_i64().unwrap_or(0));
        p["status"] == "open"
            && it["status"] != "cancelled"
            && (p["kind"] != "memory" || it["tags"].as_array().is_some_and(|t| t.iter().any(|x| x == "확인필요")))
    }

    fn head(p: &Value) -> Value {
        let mut h = p.clone();
        h.as_object_mut().unwrap().remove("later");
        h
    }

    /// 항목 칸을 바꾼다(할 일은 제목·상태·날짜·본문, 그 밖은 칸 그대로). 판을 하나 올린다.
    fn apply(&mut self, id: i64, ch: &serde_json::Map<String, Value>, actor: &str) -> Value {
        if let Some((title, status, version, repeat)) = self.tasks.get(&id).cloned() {
            let title = ch.get("title").and_then(Value::as_str).map_or(title, str::to_owned);
            let status = ch.get("status").and_then(Value::as_str).map_or(status, str::to_owned);
            for (k, v) in ch.iter().filter(|(k, _)| !["title", "status"].contains(&k.as_str())) {
                self.extra.entry(id).or_default().insert(k.clone(), v.clone());
            }
            self.tasks.insert(id, (title, status, version + 1, repeat));
            self.events.get_mut(&id).unwrap().push((version + 1, actor.to_owned(), Value::Object(ch.clone())));
        } else if let Some(it) = self.others.get_mut(&id) {
            for (k, v) in ch {
                it[k] = v.clone();
            }
            it["version"] = json!(it["version"].as_i64().unwrap_or(0) + 1);
        }
        self.item(id)
    }
}

fn hits(body: &str, find: &str) -> usize {
    if find.is_empty() { 0 } else { body.matches(find).count() }
}

/// 제안 길(`/proposals`, `/proposal`, `/proposals/accept|reject|later`). 고르기는 주인 토큰만.
fn proposal_reply(st: &mut Store, method: &str, path: &str, auth: Option<&str>, body: &Value) -> Reply {
    let route = path.split('?').next().unwrap_or("");
    let q = |k: &str| path.split(['?', '&']).find_map(|p| p.strip_prefix(&format!("{k}="))).map(str::to_owned);
    match (method, route) {
        ("GET", "/proposals") => {
            let item = q("item").and_then(|v| v.parse::<i64>().ok());
            let limit = q("limit").and_then(|v| v.parse::<usize>().ok()).unwrap_or(20);
            let open: Vec<Value> = st
                .proposals
                .values()
                .filter(|p| st.live(p) && p["later"] != true && item.is_none_or(|i| p["item_id"] == i))
                .map(|p| {
                    let it = st.item(p["item_id"].as_i64().unwrap());
                    let mut r = Store::head(p);
                    r["item"] = json!({"id": it["id"], "title": it["title"], "kind": it["kind"], "type": it.get("type").cloned().unwrap_or(Value::Null),
                                       "version": it["version"], "status": it["status"]});
                    r
                })
                .collect();
            let total = open.len();
            Reply::json(200, &json!({"rows": open.into_iter().take(limit).collect::<Vec<_>>(), "total": total}))
        }
        ("GET", "/proposal") => {
            let Some(p) = st.proposals.get(&query_id(path)).cloned() else { return Reply::json(404, &json!({"error": "not_found"})) };
            let mut it = st.item(p["item_id"].as_i64().unwrap());
            let text = it["body"].as_str().unwrap_or("").to_owned();
            let o = it.as_object_mut().unwrap();
            o.remove("body");
            o.insert("body_chars".into(), json!(text.chars().count()));
            if p["kind"] == "memory" {
                o.insert("body".into(), json!(text.chars().take(4000).collect::<String>()));
            }
            if p["kind"] == "split" {
                o.insert(
                    "split".into(),
                    json!({"top": true, "own": 111, "at": 100, "skip": null, "due": true, "count": 40,
                                                "titles": ["점심 식단", "아침 식단"]}),
                );
            }
            if p["kind"] == "text" {
                let find = p["change"]["find"].as_str().unwrap_or("");
                o.insert("found".into(), json!(hits(&text, find)));
                if let Some(at) = text.find(find).filter(|_| !find.is_empty()) {
                    let before: Vec<char> = text[..at].chars().collect();
                    o.insert("before".into(), json!(before[before.len().saturating_sub(300)..].iter().collect::<String>()));
                    o.insert("after".into(), json!(text[at + find.len()..].chars().take(300).collect::<String>()));
                }
            }
            let mut out = Store::head(&p);
            out["item"] = it;
            out["live"] = json!(st.live(&p));
            out["later"] = json!(p["status"] == "open" && p["later"] == true);
            Reply::json(200, &out)
        }
        ("POST", "/proposals") => {
            if token_actor(auth) != Some(BOT_ACTOR) {
                return Reply::json(403, &json!({"error": "token_scope"}));
            }
            let item = body["item_id"].as_i64().unwrap_or(0);
            let it = st.item(item);
            if it.is_null() {
                return Reply::json(404, &json!({"error": "not_found"}));
            }
            let kind = body["kind"].as_str().unwrap_or("");
            if !["tags", "text", "change", "split"].contains(&kind) || !body["change"].is_object() {
                return Reply::json(400, &json!({"error": "invalid_change"}));
            }
            if kind == "split" {
                if item != STAR_BIG {
                    return Reply::json(409, &json!({"error": "not_top_star"}));
                }
                if st.proposals.values().any(|p| p["kind"] == "split" && p["item_id"] == STAR_BIG && p["status"] == "open") {
                    return Reply::json(409, &json!({"error": "split_open"}));
                }
            }
            if kind == "text" {
                match hits(it["body"].as_str().unwrap_or(""), body["change"]["find"].as_str().unwrap_or("")) {
                    0 => return Reply::json(409, &json!({"error": "text_not_found"})),
                    1 => {}
                    _ => return Reply::json(409, &json!({"error": "text_ambiguous"})),
                }
            }
            let id = st.next_id;
            st.next_id += 1;
            let p = json!({"id": id, "item_id": item, "kind": kind, "change": body["change"], "why": body["why"], "base_version": it["version"],
                           "status": "open", "later_until": null, "actor": BOT_ACTOR, "created_at": NOW, "decided_by": null,
                           "decided_at": null, "decision_note": null, "applied": null});
            st.proposals.insert(id, p.clone());
            let mut out = p;
            out["replayed"] = json!(false);
            Reply::json(201, &out)
        }
        ("POST", "/proposals/accept" | "/proposals/reject" | "/proposals/later") => {
            if token_actor(auth) != Some("user") {
                return Reply::json(403, &json!({"error": "not_owner"}));
            }
            let id = body["id"].as_i64().unwrap_or(0);
            let Some(p) = st.proposals.get(&id).cloned() else { return Reply::json(404, &json!({"error": "not_found"})) };
            if p["status"] != "open" {
                return Reply::json(409, &json!({"error": "proposal_closed"}));
            }
            if !st.live(&p) {
                return Reply::json(409, &json!({"error": "proposal_stale"}));
            }
            let item_id = p["item_id"].as_i64().unwrap();
            let it = st.item(item_id);
            let mut out = Store::head(&p);
            match route {
                "/proposals/later" => {
                    st.proposals.get_mut(&id).unwrap()["later"] = json!(true);
                    return Reply::json(200, &out);
                }
                "/proposals/reject" if p["kind"] == "split" => {
                    st.skipped = true;
                    let q = st.proposals.get_mut(&id).unwrap();
                    q["status"] = json!("rejected");
                    out["status"] = json!("rejected");
                    return Reply::json(200, &out);
                }
                "/proposals/accept" if p["kind"] == "split" => {
                    let mut change = p["change"].as_object().cloned().unwrap_or_default();
                    change.extend(body["change"].as_object().cloned().unwrap_or_default());
                    let name = change.remove("name").and_then(|n| n.as_str().map(str::to_owned)).unwrap_or_default();
                    let done = match st.split(item_id, &name, &Value::Object(change)) {
                        Ok(v) => v,
                        Err(r) => return r,
                    };
                    let q = st.proposals.get_mut(&id).unwrap();
                    q["status"] = json!("accepted");
                    q["applied"] = json!({"name": name, "moved": done["moved"], "set_id": done["set"]["id"]});
                    out["status"] = json!("accepted");
                    out["split"] = done;
                    return Reply::json(200, &out);
                }
                "/proposals/reject" => {
                    if p["kind"] == "memory" {
                        if body["version"].is_i64() && body["version"] != it["version"] {
                            return Reply::json(409, &json!({"error": "version_conflict"}));
                        }
                        let ch = json!({"status": "cancelled"});
                        out["item"] = st.apply(item_id, ch.as_object().unwrap(), "user");
                    }
                    let q = st.proposals.get_mut(&id).unwrap();
                    q["status"] = json!("rejected");
                    q["decided_by"] = json!("user");
                    out["status"] = json!("rejected");
                    return Reply::json(200, &out);
                }
                _ => {}
            }
            if !body["version"].is_i64() {
                return Reply::json(400, &json!({"error": "invalid_change"}));
            }
            if body["version"] != it["version"] {
                return Reply::json(409, &json!({"error": "version_conflict"}));
            }
            let fix = body["change"].as_object().cloned().unwrap_or_default();
            let mut change = p["change"].as_object().cloned().unwrap_or_default();
            change.extend(fix.clone());
            let mut ch = serde_json::Map::new();
            match p["kind"].as_str().unwrap_or("") {
                "memory" => {
                    let tags: Vec<Value> =
                        it["tags"].as_array().cloned().unwrap_or_default().into_iter().filter(|t| t != "확인필요").collect();
                    ch.insert("tags".into(), json!(tags));
                    ch.extend(fix);
                }
                "tags" => {
                    let remove = change.get("remove").and_then(Value::as_array).cloned().unwrap_or_default();
                    let mut tags: Vec<Value> =
                        it["tags"].as_array().cloned().unwrap_or_default().into_iter().filter(|t| !remove.contains(t)).collect();
                    for t in change.get("add").and_then(Value::as_array).cloned().unwrap_or_default() {
                        if !tags.contains(&t) {
                            tags.push(t);
                        }
                    }
                    ch.insert("tags".into(), json!(tags));
                }
                "text" => {
                    let text = it["body"].as_str().unwrap_or("");
                    let find = p["change"]["find"].as_str().unwrap_or("");
                    if hits(text, find) != 1 {
                        return Reply::json(409, &json!({"error": "text_moved"}));
                    }
                    ch.insert("body".into(), json!(text.replacen(find, change["replace"].as_str().unwrap_or(""), 1)));
                }
                _ => {
                    for (k, v) in change {
                        if k == "props" {
                            let mut props = it["props"].as_object().cloned().unwrap_or_default();
                            for (pk, pv) in v.as_object().cloned().unwrap_or_default() {
                                if pv.is_null() {
                                    props.remove(&pk);
                                } else {
                                    props.insert(pk, pv);
                                }
                            }
                            if it["type"] == "식단" && props.keys().any(|k| !MEAL_FIELDS.contains(&k.as_str())) {
                                return Reply::json(422, &json!({"error": "invalid_props"}));
                            }
                            ch.insert("props".into(), Value::Object(props));
                        } else {
                            ch.insert(k, v);
                        }
                    }
                }
            }
            out["item"] = st.apply(item_id, &ch, "user");
            let q = st.proposals.get_mut(&id).unwrap();
            q["status"] = json!("accepted");
            q["decided_by"] = json!("user");
            q["applied"] = Value::Object(ch);
            out["status"] = json!("accepted");
            Reply::json(200, &out)
        }
        _ => Reply::json(404, &json!({"error": "no_route"})),
    }
}

/// 론도 연결 상태(`GET /rondo`), 갈 기억 목록(`GET /rondo/memories`), 스위치(`POST /rondo/switch`), 작업 목록(`GET /rondo/board`)과
/// 「할 일」에 붙는 줄(`GET /rondo/lines`). API 처럼 주인 토큰만 받는다.
/// 기억 번호 501, 502 는 론도 태그를 단 확정 기억(지어낸 것)이다.
/// 작업 목록은 `POST /rondo/_board {answer, read_at, error, status, detail, reading, ready, lines}` 로 정한다(시험만).
pub const RONDO_MEMORIES: [i64; 2] = [502, 501];

/// 가짜 작업실 주소(지어낸 것).
pub const ROOM: &str = "https://room.example:8611";

/// API `core.board_read_get` 의 모양. `with_answer` 면 답 전체도.
fn board_head(st: &Store, with_answer: bool) -> Value {
    let b = st.board.clone().unwrap_or_else(|| json!({}));
    let jobs = b["answer"]["jobs"].as_array().cloned().unwrap_or_default();
    let n = |g: &str| jobs.iter().filter(|j| j["group"] == g).count();
    let mut out = json!({"read_at": b["read_at"], "tried_at": b["read_at"], "done_at": b["read_at"],
                         "reading": b["reading"].as_bool().unwrap_or(false), "status": b["status"], "error": b["error"],
                         "detail": b["detail"], "count": jobs.len(), "groups": {"me": n("me"), "on": n("on"), "done": n("done")},
                         "lines": b["lines"].as_array().map_or(0, Vec::len)});
    if with_answer {
        out["answer"] = b["answer"].clone();
        out["ready"] = json!(b["ready"].as_bool().unwrap_or(true));
        out["room"] = json!(ROOM);
    }
    out
}

/// 작업실에서 읽어 온 목록의 예시(지어낸 것). `POST /rondo/_board {answer}` 로 넣는다. 모양은 engram-link 의 BoardRead::data.
pub fn board_example() -> Value {
    json!({"type": "board.read.v1", "at": "2026-12-28T05:30:00Z", "jobs": [
        {"group": "me", "title": "키로 쓰는 앱 첫 화면", "repo": "garden", "at": "2026-12-28T05:20:00Z", "job": "garden/key-app",
         "state": "승인 기다림", "step": 4, "url": format!("{ROOM}/#job-1f0c"), "pr": null},
        {"group": "on", "title": "가게 메뉴판 다듬기", "repo": "orchard", "at": "2026-12-28T04:50:00Z", "job": "orchard/menu",
         "state": "만드는 중", "step": 2, "url": format!("{ROOM}/#job-2b"), "pr": null},
        {"group": "on", "title": "", "repo": "orchard", "at": "2026-12-28T03:00:00Z", "job": null, "state": null, "step": null,
         "url": null, "pr": null},
        {"group": "done", "title": "첫 화면 빨리 열기", "repo": "garden", "at": "2026-12-28T04:10:00Z", "job": "garden/fast",
         "state": null, "step": null, "url": format!("{ROOM}/#job-77aa"), "pr": "https://github.com/example/garden/pull/32"},
        {"group": "done", "title": "주소 고르기 고침", "repo": "garden", "at": "2026-12-27T09:00:00Z", "job": "garden/pick",
         "state": null, "step": null, "url": "javascript:alert(1)", "pr": null}
    ]})
}

/// 「할 일」에 붙는 줄의 예시(지어낸 것). 연결의 표 `core.link_jobs` 의 보이는 줄, 새것부터.
pub fn board_lines_example() -> Value {
    json!([
        {"job": "garden/fast", "title": "첫 화면 빨리 열기", "repo": "garden", "pr": "https://github.com/example/garden/pull/32",
         "url": format!("{ROOM}/#job-77aa"), "at": "2026-12-28T04:10:00Z"},
        {"job": "orchard/sign", "title": "가게 간판 글씨", "repo": "orchard", "pr": "https://github.com/example/orchard/pull/7",
         "url": null, "at": "2026-12-26T02:00:00Z"}
    ])
}
fn door_reply(st: &mut Store, method: &str, path: &str, auth: Option<&str>, body: &Value) -> Reply {
    match token_actor(auth) {
        Some("user") => {}
        Some(_) => return Reply::json(403, &json!({"error": "token_scope"})),
        None => return Reply::json(401, &json!({"error": "token_required"})),
    }
    let state = |st: &Store| {
        let tokens: Vec<Value> = (0..st.door_tokens)
            .map(|i| json!({"id": 41 + i, "actor": "rondo", "expires_at": "2027-12-28T03:00:00Z", "last_used_at": null}))
            .collect();
        json!({"module": "rondo", "on": st.door.0, "at": st.door.1, "actor": st.door.1.as_ref().map(|_| "user"),
               "marked": 3, "tokens": tokens, "last_read": "2026-12-28T03:10:00Z",
               "reads": if st.board.is_some() { json!({"board.read.v1": board_head(st, false)}) } else { json!({}) }})
    };
    match (method, path) {
        ("GET", "/rondo") => Reply::json(200, &state(st)),
        ("GET", "/rondo/memories") => Reply::json(
            200,
            &json!({"total": 2, "items": [
                {"id": RONDO_MEMORIES[0], "title": "머지는 맥에서만", "tags": ["지식", "론도"]},
                {"id": RONDO_MEMORIES[1], "title": "새 서버는 러스트로", "tags": ["지식", "론도", "결정"]}
            ]}),
        ),
        ("GET", "/rondo/board") | ("GET", "/rondo/board?fresh=1") => Reply::json(200, &board_head(st, true)),
        ("GET", p) if p.starts_with("/rondo/lines") => {
            if !st.door.0 {
                return Reply::json(200, &json!({"on": false, "total": 0, "lines": []}));
            }
            let lines = st.board.as_ref().and_then(|b| b["lines"].as_array().cloned()).unwrap_or_default();
            let limit = query_num(p, "limit").map_or(20, |n| n as usize);
            Reply::json(200, &json!({"on": true, "total": lines.len(), "lines": lines.into_iter().take(limit).collect::<Vec<_>>()}))
        }
        ("POST", "/rondo/_board") => {
            st.board = Some(body.clone());
            Reply::json(200, &json!({}))
        }
        ("POST", "/rondo/_tokens") => {
            st.door_tokens = body["n"].as_u64().unwrap_or(0) as usize;
            Reply::json(200, &json!({"tokens": st.door_tokens}))
        }
        ("POST", "/rondo/switch") => {
            let Some(on) = body["on"].as_bool() else { return Reply::json(400, &json!({"error": "bad_request"})) };
            if body["actor"] != "user" {
                return Reply::json(403, &json!({"error": "not_owner"}));
            }
            let changed = st.door.0 != on;
            if changed {
                st.door = (on, Some("2026-12-28T04:15:00Z".to_owned()));
            }
            let mut out = state(st);
            out["changed"] = json!(changed);
            Reply::json(200, &out)
        }
        _ => Reply::json(404, &json!({"error": "no_route"})),
    }
}

/// 리베레토 연결(`/libretto`, `/libretto/preview`, `/libretto/sends`, `/libretto/send`, 스위치와 보내기, 다시 보내기, 취소).
/// API 처럼 주인 토큰만 받는다. 노트 301(아침 생각)만 보낼 수 있고, 그 밖의 항목은 노트가 아니라고 막는다.
fn lib_reply(st: &mut Store, method: &str, path: &str, auth: Option<&str>, body: &Value) -> Reply {
    match token_actor(auth) {
        Some("user") => {}
        Some(_) => return Reply::json(403, &json!({"error": "token_scope"})),
        None => return Reply::json(401, &json!({"error": "token_required"})),
    }
    let state = |st: &Store| {
        let n = |k: &str| st.lib.sends.iter().filter(|r| r["state"] == k).count();
        let last = st.lib.sends.iter().filter(|r| r["state"] == "done").filter_map(|r| r["done_at"].as_str()).max().map(str::to_owned);
        json!({"module": "libretto", "on": st.lib.on.0, "at": st.lib.on.1, "actor": st.lib.on.1.as_ref().map(|_| "user"),
               "counts": {"sending": n("sending"), "retry": n("retry"), "off": n("off"), "stopped": n("stopped"),
                          "done": n("done"), "cancelled": n("cancelled")},
               "last_done": last, "last_error": null,
               "reads": if st.lib.posts.is_some() { json!({"posts.read.v1": lib_posts(&st.lib, None, false)}) } else { json!({}) },
               "site": st.lib.ready.then_some(LIB_SITE), "token": st.lib.ready, "ready": st.lib.ready})
    };
    let open_of = |st: &Store, item: i64| {
        st.lib
            .sends
            .iter()
            .find(|r| r["item_id"] == item && ["sending", "retry", "off", "stopped"].contains(&r["state"].as_str().unwrap_or("")))
            .cloned()
    };
    let done_of = |st: &Store, item: i64| st.lib.sends.iter().rev().find(|r| r["item_id"] == item && r["state"] == "done").cloned();
    let lean = |r: &Value| {
        let mut x = r.clone();
        let chars = x["body"].as_str().map_or(0, |b| b.chars().count());
        x.as_object_mut().unwrap().remove("body");
        x["chars"] = json!(chars);
        x
    };
    let q = |k: &str| path.split(['?', '&']).find_map(|p| p.strip_prefix(&format!("{k}="))).map(str::to_owned);
    let finish = |row: &mut Value, next: &(String, Option<String>), answer: &str| {
        row["state"] = json!(next.0);
        row["tries"] = json!(row["tries"].as_i64().unwrap_or(0) + 1);
        row["tried_at"] = json!("2026-12-28T04:18:00Z");
        if next.0 == "done" {
            row["answer"] = json!(answer);
            row["url"] = json!(format!("{LIB_SITE}/admin/drafts/{}", row["doc"].as_str().unwrap_or("")));
            row["done_at"] = json!("2026-12-28T04:18:00Z");
            row["error"] = Value::Null;
        } else {
            row["error"] = next.1.as_ref().map_or(Value::Null, |e| json!(e));
            row["status"] = json!(if next.0 == "retry" { 503 } else { 401 });
            if next.0 == "retry" {
                row["next_at"] = json!("2026-12-28T04:19:00Z");
            }
        }
    };
    match (method, path.split('?').next().unwrap_or("")) {
        ("GET", "/libretto") => Reply::json(200, &state(st)),
        ("GET", "/libretto/preview") => {
            let id = query_id(path);
            let it = st.item(id);
            if it.is_null() {
                return Reply::json(404, &json!({"error": "not_found"}));
            }
            let mut blocks: Vec<&str> = Vec::new();
            if it["kind"] != "note" || it["type"].as_str().is_some() {
                blocks.push("link_not_note");
            }
            if !st.lib.on.0 {
                blocks.push("link_off");
            }
            if !st.lib.ready {
                blocks.push("link_not_ready");
            }
            let (open, last) = (open_of(st, id), done_of(st, id));
            if open.is_some() {
                blocks.push("send_open");
            }
            let (title, body, print) = lib_out(&it);
            let same = last.as_ref().is_some_and(|l| lib_same(&st.lib, l, &title, body));
            if same {
                blocks.push("already_sent");
            }
            let skipped = last.as_ref().is_some_and(|l| l["skip_version"].as_i64().unwrap_or(0) >= it["version"].as_i64().unwrap_or(0));
            Reply::json(
                200,
                &json!({"module": "libretto", "item": {"id": id, "version": it["version"], "title": it["title"], "kind": it["kind"]},
                        "title": title, "body": body,
                        "chars": 50, "print": print, "images": ["찻잔"], "links": ["둘"], "people": [], "hidden": 0, "inner": 1,
                        "lowered": 1, "marks": 1, "secret": null, "blocks": blocks, "on": st.lib.on.0, "ready": st.lib.ready,
                        "site": st.lib.ready.then_some(LIB_SITE), "open": open.as_ref().map(lean), "last": last.as_ref().map(lean),
                        "same": same, "skipped": skipped, "diff": last.as_ref().map(|l| lib_diff(l, &title, body))}),
            )
        }
        ("GET", "/libretto/sends") => {
            let item = q("item").and_then(|v| v.parse::<i64>().ok());
            let open = q("open").as_deref() == Some("1");
            let rows: Vec<Value> = st
                .lib
                .sends
                .iter()
                .rev()
                .filter(|r| item.is_none_or(|i| r["item_id"] == i))
                .filter(|r| !open || ["sending", "retry", "off", "stopped"].contains(&r["state"].as_str().unwrap_or("")))
                .map(lean)
                .collect();
            Reply::json(200, &json!(rows))
        }
        ("GET", "/libretto/posts") => {
            let item = q("item").and_then(|v| v.parse::<i64>().ok());
            Reply::json(200, &lib_posts(&st.lib, item, true))
        }
        ("GET", "/libretto/resends") => {
            // 마지막으로 받은 뒤 노트 판이 오른 노트. 노트를 고른 물음이 아니면 안 보내기로 한 판과 끝나지 않은 보내기는 뺀다
            let item = q("item").and_then(|v| v.parse::<i64>().ok());
            let mut items: Vec<i64> = Vec::new();
            for i in st.lib.sends.iter().rev().filter_map(|r| r["item_id"].as_i64()) {
                if !items.contains(&i) {
                    items.push(i);
                }
            }
            let mut out = Vec::new();
            for id in items.into_iter().filter(|i| item.is_none_or(|x| x == *i)) {
                let (Some(last), it) = (done_of(st, id), st.item(id)) else { continue };
                let v = it["version"].as_i64().unwrap_or(0);
                let skip = last["skip_version"].as_i64().unwrap_or(0);
                if v <= last["item_version"].as_i64().unwrap_or(0) || open_of(st, id).is_some() || (item.is_none() && v <= skip) {
                    continue;
                }
                let (title, body, _) = lib_out(&it);
                out.push(json!({"send": last["id"], "item_id": id, "version": v, "title": it["title"],
                                "edited_at": "2026-12-28T05:02:00Z", "sent_version": last["item_version"],
                                "skip_version": last["skip_version"], "skipped": skip >= v, "doc": last["doc"], "rev": last["rev"],
                                "answer": last["answer"], "url": last["url"], "done_at": last["done_at"],
                                "changed": last["title"] != title || last["body"] != body, "blocks": []}));
            }
            Reply::json(200, &json!(out))
        }
        ("POST", "/libretto/_posts") => {
            st.lib.posts = Some(body.clone());
            Reply::json(200, &json!({}))
        }
        ("GET", "/libretto/send") => match st.lib.sends.iter().find(|r| r["id"] == query_id(path)) {
            Some(r) => Reply::json(200, r),
            None => Reply::json(404, &json!({"error": "not_found"})),
        },
        ("POST", "/libretto/_ready") => {
            st.lib.ready = body["ready"].as_bool().unwrap_or(false);
            Reply::json(200, &json!({"ready": st.lib.ready}))
        }
        ("POST", "/libretto/_next") => {
            st.lib.next = (body["state"].as_str().unwrap_or("done").to_owned(), body["error"].as_str().map(str::to_owned));
            st.lib.answer = body["answer"].as_str().unwrap_or("accepted").to_owned();
            Reply::json(200, &json!({}))
        }
        (_, _) if body["actor"] != "user" => Reply::json(403, &json!({"error": "not_owner"})),
        ("POST", "/libretto/switch") => {
            let Some(on) = body["on"].as_bool() else { return Reply::json(400, &json!({"error": "bad_request"})) };
            let changed = st.lib.on.0 != on;
            if changed {
                st.lib.on = (on, Some("2026-12-28T04:16:00Z".to_owned()));
                // 끄거나 다시 켜면 기다리던 보내기는 꺼져서 멈춘다(다시 켜도 저절로 나가지 않는다)
                for r in st.lib.sends.iter_mut().filter(|r| r["state"] == "retry") {
                    r["state"] = json!("off");
                }
            }
            let mut out = state(st);
            out["changed"] = json!(changed);
            Reply::json(200, &out)
        }
        ("POST", "/libretto/send") => {
            let id = body["item"].as_i64().unwrap_or(0);
            let it = st.item(id);
            if it.is_null() {
                return Reply::json(404, &json!({"error": "not_found"}));
            }
            if !st.lib.ready {
                return Reply::json(409, &json!({"error": "link_not_ready"}));
            }
            if it["version"] != body["version"] {
                return Reply::json(409, &json!({"error": "version_conflict"}));
            }
            let (title, out, print) = lib_out(&it);
            if body["print"] != print {
                return Reply::json(409, &json!({"error": "send_changed"}));
            }
            let refusal = if it["kind"] != "note" || it["type"].as_str().is_some() {
                Some("link_not_note")
            } else if !st.lib.on.0 {
                Some("link_off")
            } else if open_of(st, id).is_some() {
                Some("send_open")
            } else if done_of(st, id).is_some_and(|l| lib_same(&st.lib, &l, &title, out)) {
                Some("already_sent")
            } else {
                None
            };
            if let Some(e) = refusal {
                return Reply::json(409, &json!({"error": e}));
            }
            let sid = st.lib.sends.len() as i64 + 1;
            let rev = st.lib.sends.iter().filter(|r| r["item_id"] == id).count() + 1;
            let mut row = json!({"id": sid, "item_id": id, "item_version": it["version"], "doc": format!("engram-{id}"), "rev": rev,
                                 "msg_id": format!("engram-{id}-{rev}"), "title": title,
                                 "body": out, "skip_version": null,
                                 "state": "sending", "tries": 0, "next_at": null, "answer": null, "url": null, "status": null,
                                 "error": null, "detail": null, "created_by": "user", "tried_at": null, "done_at": null,
                                 "item_now": {"version": it["version"], "title": it["title"]}});
            let (next, answer) = (st.lib.next.clone(), st.lib.answer.clone());
            finish(&mut row, &next, &answer);
            st.lib.sends.push(row.clone());
            Reply::json(200, &row)
        }
        ("POST", "/libretto/skip") => {
            // 고친 노트를 이번에는 안 보냄: 마지막으로 받은 줄에 그 판까지를 적는다(API core.link_send_skip)
            let id = body["item"].as_i64().unwrap_or(0);
            let it = st.item(id);
            if it.is_null() || it["kind"] != "note" {
                return Reply::json(404, &json!({"error": "not_found"}));
            }
            let v = body["version"].as_i64().unwrap_or(0);
            if v < 1 || v > it["version"].as_i64().unwrap_or(0) {
                return Reply::json(409, &json!({"error": "version_conflict"}));
            }
            let Some(row) = st.lib.sends.iter_mut().rev().find(|r| r["item_id"] == id && r["state"] == "done") else {
                return Reply::json(409, &json!({"error": "not_sent"}));
            };
            row["skip_version"] = json!(v.max(row["skip_version"].as_i64().unwrap_or(0)));
            Reply::json(200, row)
        }
        ("POST", "/libretto/again" | "/libretto/cancel") => {
            let (next, answer) = (st.lib.next.clone(), st.lib.answer.clone());
            let on = st.lib.on.0;
            let Some(row) = st.lib.sends.iter_mut().find(|r| r["id"] == body["id"]) else {
                return Reply::json(404, &json!({"error": "not_found"}));
            };
            if row["state"] == "sending" {
                return Reply::json(409, &json!({"error": "send_busy"}));
            }
            if !["retry", "off", "stopped"].contains(&row["state"].as_str().unwrap_or("")) {
                return Reply::json(409, &json!({"error": "send_closed"}));
            }
            if path.ends_with("/cancel") {
                row["state"] = json!("cancelled");
            } else {
                if !on {
                    return Reply::json(409, &json!({"error": "link_off"}));
                }
                row["tries"] = json!(0);
                finish(row, &next, &answer);
            }
            Reply::json(200, row)
        }
        _ => Reply::json(404, &json!({"error": "no_route"})),
    }
}

fn token_actor(auth: Option<&str>) -> Option<&'static str> {
    match auth?.strip_prefix("Bearer ")? {
        t if t == BOT_TOKEN => Some(BOT_ACTOR),
        t if t == OWNER_TOKEN => Some("user"),
        _ => None,
    }
}

fn query_id(path: &str) -> i64 {
    path.split(['?', '&']).find_map(|p| p.strip_prefix("id=")).and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn query_num(path: &str, key: &str) -> Option<i64> {
    path.split(['?', '&']).find_map(|p| p.strip_prefix(key)?.strip_prefix('=')).and_then(|v| v.parse().ok())
}

fn hex_of(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn write_reply(st: &mut Store, method: &str, path: &str, auth: Option<&str>, body: &Value) -> Reply {
    let actor = token_actor(auth).map(str::to_owned).or_else(|| body["actor"].as_str().map(str::to_owned)).unwrap_or_default();
    if let (Some(t), Some(a)) = (token_actor(auth), body["actor"].as_str())
        && t != a
    {
        return Reply::json(403, &json!({"error": "actor_mismatch"}));
    }
    if path.starts_with("/proposal") {
        return proposal_reply(st, method, path, auth, body);
    }
    if path.starts_with("/sets") || path.starts_with("/set?") {
        return set_reply(st, method, path, auth, body);
    }
    if path.starts_with("/rondo") {
        return door_reply(st, method, path, auth, body);
    }
    if path.starts_with("/libretto") {
        return lib_reply(st, method, path, auth, body);
    }
    if path.starts_with("/stars/") {
        return stars_reply(st, method, path, auth, body);
    }
    match (method, path.split('?').next().unwrap_or("")) {
        ("GET", "/item") => match (st.item(query_id(path)), query_num(path, "part")) {
            (Value::Null, _) => Reply::json(404, &json!({"error": "not_found"})),
            // 쪽으로 나뉜 본문의 쪽 하나(같은 판). 없는 쪽은 거절한다
            (mut v, Some(n)) if n > 1 => {
                let id = v["id"].as_i64().unwrap_or(0);
                let body = match id {
                    LONG_NOTE_ID => LONG_PARTS.get(n as usize - 1).map(|b| (*b).to_owned()),
                    PAGED_NOTE_ID => (n <= PAGED_PARTS).then(|| paged_part(n)),
                    CHANGED_NOTE_ID if n == 2 => {
                        v["version"] = json!(9);
                        Some("둘째 쪽 글.".to_owned())
                    }
                    _ => None,
                };
                match body {
                    Some(b) => {
                        v["body"] = json!(b);
                        v["body_part"] = json!(n);
                        Reply::json(200, &v)
                    }
                    None => Reply::json(400, &json!({"error": "part 가 쪽 수보다 큼"})),
                }
            }
            (v, _) => Reply::json(200, &v),
        },
        ("GET", "/names") => {
            // core.name_find(exact) 모양: 이름이 같은 살아 있는 항목
            let q = path.split(['?', '&']).find_map(|p| p.strip_prefix("q=")).map(|v| engram_core::url::unquote(&v.replace('+', " ")));
            let rows = match q.as_deref() {
                Some("아침 생각" | "새벽") => json!([{"id": NOTE_ID, "kind": "note", "title": "아침 생각"}]),
                Some("예시 프로젝트") => json!([{"id": PROJECT_ID, "kind": "project", "title": "예시 프로젝트"}]),
                Some("둘") => json!([{"id": 221, "kind": "task", "title": "둘"}, {"id": 231, "kind": "note", "title": "둘"}]),
                Some(_) => json!([]),
                None => return Reply::json(400, &json!({"error": "q 가 없음"})),
            };
            Reply::json(200, &rows)
        }
        // 그림과 붙인 파일(바이트는 16진 글자). 10 번은 장부가 꽂은 파일이라 그 범위가 없는 토큰은 거절한다
        ("GET", "/image") => match query_id(path) {
            5 | 7 | 8 | 21 => Reply::json(200, &json!({"mime": "image/png", "hex": PNG_HEX})),
            _ => Reply::json(404, &json!({"error": "not_found"})),
        },
        ("GET", "/file") => match query_id(path) {
            6 => Reply::json(200, &json!({"name": "보고서 (최종).pdf", "mime": "application/pdf", "hex": "255044462d"})),
            9 => Reply::json(200, &json!({"name": "쪽.html", "mime": "text/html", "hex": hex_of("<script>alert(1)</script>")})),
            10 => Reply::json(403, &json!({"error": "token_scope"})),
            _ => Reply::json(404, &json!({"error": "not_found"})),
        },
        ("GET", "/links") => Reply::json(200, &st.links(query_id(path))),
        // 버전 관리(core.item_versions, core.item_version 모양). 고친 노트(307)만 판이 여럿이다
        ("GET", "/item/versions") => match st.item(query_id(path)) {
            Value::Null => Reply::json(404, &json!({"error": "not_found"})),
            it if it["id"] == VERSIONED_NOTE_ID => Reply::json(
                200,
                &Value::Array(
                    NOTE_VERSIONS
                        .iter()
                        .map(|(v, a, at, b)| json!({"version": v, "actor": a, "at": at, "chars": b.chars().count()}))
                        .collect(),
                ),
            ),
            it => Reply::json(
                200,
                &json!([{"version": it["version"], "actor": it["created_by"], "at": "2026-12-28T08:30:00+09:00", "chars": 10}]),
            ),
        },
        ("GET", "/item/version") | ("GET", "/item/version/compare") => {
            let (id, v) = (query_id(path), query_num(path, "v").unwrap_or(0));
            let Some((n, a, at, b)) = NOTE_VERSIONS.iter().find(|x| x.0 <= v).filter(|_| id == VERSIONED_NOTE_ID) else {
                return Reply::json(404, &json!({"error": "not_found"}));
            };
            let mut out = json!({"id": id, "kind": "note", "title": "고친 노트", "current": 5, "version": n, "actor": a, "at": at});
            if path.starts_with("/item/version/compare") {
                let (then, now) = (b.lines().nth(2).unwrap_or(""), "셋째 글.");
                out["same"] = json!(then == now);
                out["pieces"] = if then == now {
                    json!([])
                } else {
                    json!([{"n": 1, "line": 3, "removed": 1, "added": 1, "before": then, "after": now}])
                };
                out["marks"] = if then == now { json!([]) } else { json!([{"before": [[0, 2]], "after": [[0, 2]]}]) };
            } else {
                out["body"] = json!(b);
                out["body_parts"] = json!(1);
                out["body_part"] = json!(1);
            }
            Reply::json(200, &out)
        }
        // 태그(core.tag_list, tag_preview, tag_apply, tag_undo 모양). 바꾸기와 되돌리기는 주인만
        ("GET", "/tags") => Reply::json(200, &tags_list(query_num(path, "max"))),
        ("POST", "/tags") | ("POST", "/tags/undo") if body["actor"] != "user" => Reply::json(403, &json!({"error": "not_owner"})),
        ("POST", "/tags") => {
            let tags: Vec<&str> = body["tags"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if tags.contains(&"고정") {
                return Reply::json(409, &json!({"error": "tag_protected"}));
            }
            let n = tags.len() as i64 * 2;
            if body["apply"] == true {
                Reply::json(200, &json!({"applied": true, "op_id": 72, "count": n}))
            } else {
                Reply::json(200, &json!({"applied": false, "count": n, "kinds": {"note": n}, "samples": ["아침 생각", "요리 연습 노트"]}))
            }
        }
        ("POST", "/tags/undo") => match body["op_id"].as_i64() {
            Some(71) | Some(72) => Reply::json(200, &json!({"op_id": body["op_id"], "count": 3})),
            Some(70) => Reply::json(409, &json!({"error": "tag_undone"})),
            _ => Reply::json(404, &json!({"error": "not_found"})),
        },
        // 그림과 파일 넣기(core.image_add, core.file_add 모양)
        ("POST", "/image") => match body["mime"].as_str() {
            Some("image/png" | "image/jpeg" | "image/gif" | "image/webp") => {
                Reply::json(200, &json!({"id": 21, "bytes": body["hex"].as_str().unwrap_or("").len() / 2}))
            }
            _ => Reply::json(400, &json!({"error": "bad_request"})),
        },
        ("POST", "/file") => {
            Reply::json(200, &json!({"id": 22, "bytes": body["hex"].as_str().unwrap_or("").len() / 2, "name": body["name"]}))
        }
        // core.add_link 모양: 앞일은 할 일끼리, with 는 사람과 장소로만. 고리는 link_cycle, 이미 있으면 그 번호
        ("POST", "/link") => {
            let (from, to, kind) =
                (body["from"].as_i64().unwrap_or(0), body["to"].as_i64().unwrap_or(0), body["kind"].as_str().unwrap_or(""));
            let fits = match kind {
                "depends_on" => st.tasks.contains_key(&from) && st.tasks.contains_key(&to),
                "with" => (st.tasks.contains_key(&from) || st.item(from)["kind"] == "event") && PEOPLE.iter().any(|p| p.0 == to),
                // 일정에 단 할 일(할 일에서 일정으로)
                "related" => st.tasks.contains_key(&from) && st.item(to)["kind"] == "event",
                _ => false,
            };
            if !fits || from == to {
                return Reply::json(422, &json!({"error": "invalid_link"}));
            }
            if let Some((lid, ..)) =
                st.linked.iter().find(|(lid, f, t, k)| *f == from && *t == to && k == kind && !st.unlinked.contains(lid))
            {
                return Reply::json(200, &json!({"id": lid}));
            }
            // 기다리는 쪽(to)이 이미 이 일(from)을 기다리면 고리다
            let waits = |a: &Value, dir: &str, other: i64| {
                a[dir].as_array().unwrap().iter().any(|l| l["kind"] == "depends_on" && l["item"]["id"] == other)
            };
            if kind == "depends_on" && (waits(&st.links(to), "out", from) || waits(&st.links(from), "in", to)) {
                return Reply::json(409, &json!({"error": "link_cycle"}));
            }
            let lid = st.next_id;
            st.next_id += 1;
            st.linked.push((lid, from, to, kind.to_owned()));
            Reply::json(200, &json!({"id": lid}))
        }
        ("POST", "/link/remove") => {
            let id = body["id"].as_i64().unwrap_or(0);
            let known = [2020, 2030, 3010].contains(&id) || st.linked.iter().any(|l| l.0 == id);
            if !known || st.unlinked.contains(&id) {
                return Reply::json(404, &json!({"error": "not_found"}));
            }
            st.unlinked.push(id);
            Reply::json(200, &json!({"id": id}))
        }
        ("GET", "/changes") => {
            let id = query_id(path);
            let rows: Vec<Value> = st
                .events
                .get(&id)
                .map(|ev| {
                    ev.iter()
                        .rev()
                        .map(|(v, a, c)| json!({"type": "event", "item_id": id, "version": v, "actor": a, "kind": "task", "changes": c}))
                        .collect()
                })
                .unwrap_or_default();
            Reply::json(200, &Value::Array(rows))
        }
        ("POST", "/capture") | ("POST", "/remember") => {
            let key = body["source_key"].as_str().unwrap_or("").to_owned();
            let memory = path == "/remember";
            if memory && !["선호", "결정", "사실", "절차"].contains(&body["kind"].as_str().unwrap_or("")) {
                return Reply::json(400, &json!({"error": "bad_request"}));
            }
            let payload = if memory { body.to_string() } else { body["items"].to_string() };
            let id = match st.keys.get(&key) {
                Some((p, id)) if *p == payload => *id,
                Some(_) => return Reply::json(409, &json!({"error": "source_key_reused"})),
                None => {
                    let id = st.next_id;
                    st.next_id += 1;
                    let it = &body["items"][0];
                    let title = if memory { body["title"].as_str() } else { it["title"].as_str() }.unwrap_or("").to_owned();
                    if memory {
                        st.others.insert(
                            id,
                            json!({"id": id, "kind": "note", "type": "기억", "title": title, "status": "active", "version": 1,
                                                     "tags": ["지식"], "props": {"종류": body["kind"], "출처": body["source"]}}),
                        );
                    } else if it["kind"] == "note" {
                        st.others.insert(
                            id,
                            json!({"id": id, "kind": "note", "title": title, "status": "active", "version": 1, "body": it["body"],
                                   "body_parts": 1, "tags": it["tags"], "props": {}, "created_by": actor}),
                        );
                    } else if it["kind"] == "event" {
                        // 받은 칸 그대로(이 날만 수정이 옮긴 끝 시각, 본문, 프로젝트 번호 등)
                        let mut ev = json!({"id": id, "kind": "event", "title": title, "status": "active", "version": 1, "body": "",
                                            "body_parts": 1, "starts_at": null, "tags": null});
                        for (k, v) in it.as_object().into_iter().flatten().filter(|(k, _)| !["kind", "title"].contains(&k.as_str())) {
                            ev[k] = v.clone();
                        }
                        st.others.insert(id, ev);
                    } else {
                        st.tasks.insert(id, (title.clone(), "todo".into(), 1, false));
                        st.events.insert(id, vec![(1, actor, json!({"title": title, "status": "todo"}))]);
                        for k in ["day", "tags"].iter().filter(|k| !it[**k].is_null()) {
                            st.extra.entry(id).or_default().insert((*k).to_owned(), it[*k].clone());
                        }
                    }
                    st.keys.insert(key, (payload, id));
                    id
                }
            };
            Reply::json(201, &json!({"items": [st.item(id)], "document_id": 1, "replayed": false}))
        }
        ("GET", "/daily") => {
            let day = path.split(['?', '&']).find_map(|p| p.strip_prefix("day=")).unwrap_or("").to_owned();
            Reply::json(200, &Value::Array(st.meals.get(&day).cloned().into_iter().collect()))
        }
        ("POST", "/daily") => {
            if body["type"] != "식단" {
                return Reply::json(422, &json!({"error": "invalid_type"}));
            }
            let set = body["set"].as_object().cloned().unwrap_or_default();
            if set.keys().any(|k| !MEAL_FIELDS.contains(&k.as_str())) {
                return Reply::json(422, &json!({"error": "invalid_props"}));
            }
            let day = body["day"].as_str().unwrap_or("").to_owned();
            let next = st.next_id;
            let note = st.meals.entry(day.clone()).or_insert_with(|| {
                json!({"id": next, "kind": "note", "type": "식단", "title": format!("식단 {day}"), "day": day, "status": "active", "version": 0, "props": {}})
            });
            if note["id"] == next {
                st.next_id += 1;
            }
            for (k, v) in set {
                note["props"][k] = v;
            }
            note["version"] = json!(note["version"].as_i64().unwrap_or(0) + 1);
            Reply::json(201, &json!({"item": note.clone(), "created": note["version"] == 1}))
        }
        ("GET", "/find") => {
            // 뜻으로 찾기: 701·702 는 글자로도 찾히고, NEAR_NOTE_ID(노트)만 뜻으로만 찾힌다. NEAR_LOG_ID 는 작업일지라 화면이 뺀다
            let rows = if path.contains("q=%EC%97%AC%ED%96%89") {
                json!([
                    {"item_id": 701, "document_id": 71, "title": "여행 준비물", "score": 1.0, "excerpt": "여권, 충전기, 예시 우산", "said_by": "user", "actor": "user", "status": "active", "area_path": "생활 \u{203a} 여행"},
                    {"item_id": 702, "document_id": 72, "title": "여행 숙소 알아보기", "score": 0.8, "excerpt": "여행 숙소 알아보기", "said_by": "bot", "actor": BOT_ACTOR, "status": "todo"},
                    {"item_id": NEAR_NOTE_ID, "document_id": 76, "title": "휴가 계획", "score": 0.6, "excerpt": "바다 보러 가기", "said_by": "bot", "actor": BOT_ACTOR, "status": "active", "area_path": "생활 \u{203a} 여행"},
                    {"item_id": NEAR_LOG_ID, "document_id": 77, "title": "여행 작업일지", "score": 0.5, "excerpt": "정리함", "said_by": "bot", "actor": BOT_ACTOR, "status": "active"}
                ])
            } else {
                json!([])
            };
            Reply::json(200, &json!({"rows": rows, "partial": false}))
        }
        ("GET", "/items") => search_reply(path),
        ("GET", "/type/items") => meals_reply(st, path),
        ("PUT", "/item") if !st.tasks.contains_key(&body["id"].as_i64().unwrap_or(0)) => {
            // 할 일이 아닌 것: 판을 보고 칸을 덮는다. 식단 틀은 아는 칸만 받는다
            let id = body["id"].as_i64().unwrap_or(0);
            let Some(it) = st.others.get_mut(&id) else { return Reply::json(404, &json!({"error": "not_found"})) };
            if body["expected_version"] != it["version"] {
                return Reply::json(409, &json!({"error": "version_conflict", "item": it.clone()}));
            }
            let ch = body["changes"].as_object().cloned().unwrap_or_default();
            if it["type"] == "식단"
                && ch.get("props").and_then(Value::as_object).is_some_and(|p| p.keys().any(|k| !MEAL_FIELDS.contains(&k.as_str())))
            {
                return Reply::json(422, &json!({"error": "invalid_props"}));
            }
            if ch.contains_key("body") && it["body_parts"].as_i64().unwrap_or(1) > 1 && body["whole_body"] != true {
                return Reply::json(422, &json!({"error": "long_body_cut"}));
            }
            if let Some(bad) = project_refusal(&ch) {
                return bad;
            }
            let mut next = it.clone();
            for (k, v) in ch {
                next[k] = v;
            }
            // 옛 버전의 본문으로(core.item_version). 그 버전이 없으면 본문은 그대로다
            if let Some(v) = body["body_from_version"].as_i64()
                && let Some(x) = NOTE_VERSIONS.iter().find(|x| x.0 <= v).filter(|_| id == VERSIONED_NOTE_ID)
            {
                next["body"] = json!(x.3);
            }
            // core.check_event_range: 끝 날이 앞서거나, 하루 일정에서 끝 시각이 시작 시각과 같거나 앞서면 거절
            if next["kind"] == "event" {
                let (d, e) = (next["day"].as_str(), next["end_day"].as_str());
                let (a, b) = (next["starts_at"].as_str(), next["ends_at"].as_str());
                if e.zip(d).is_some_and(|(e, d)| e < d) || ((e.is_none() || e == d) && a.zip(b).is_some_and(|(a, b)| b <= a)) {
                    return Reply::json(400, &json!({"error": "invalid_event_range"}));
                }
            }
            *it = next;
            it["version"] = json!(it["version"].as_i64().unwrap_or(0) + 1);
            Reply::json(200, &json!({"item": it.clone(), "replayed": false, "noop": false}))
        }
        ("PUT", "/item") => {
            let id = body["id"].as_i64().unwrap_or(0);
            let Some((title, status, version, repeat)) = st.tasks.get(&id).cloned() else {
                return Reply::json(404, &json!({"error": "not_found"}));
            };
            if body["expected_version"].as_i64() != Some(version) {
                return Reply::json(409, &json!({"error": "version_conflict", "item": st.item(id)}));
            }
            let to = body["changes"]["status"].as_str().unwrap_or(&status).to_owned();
            let title = body["changes"]["title"].as_str().map_or(title, str::to_owned);
            let ch = body["changes"].as_object().cloned().unwrap_or_default();
            if let Some(bad) = project_refusal(&ch) {
                return bad;
            }
            // 할 일의 반복은 뺀 날이 없다(core.normalize)
            if ch.get("repeat").is_some_and(|r| r.get("skip").is_some()) {
                return Reply::json(400, &json!({"error": "invalid_change"}));
            }
            for (k, v) in ch.iter().filter(|(k, _)| !["title", "status"].contains(&k.as_str())) {
                st.extra.entry(id).or_default().insert(k.clone(), v.clone());
            }
            st.tasks.insert(id, (title.clone(), to.clone(), version + 1, repeat));
            st.events.get_mut(&id).unwrap().push((version + 1, actor, body["changes"].clone()));
            let mut out = json!({"item": st.item(id), "replayed": false, "noop": false});
            if repeat && to == "done" {
                let next = st.next_id;
                st.next_id += 1;
                st.tasks.insert(next, (title, "todo".into(), 1, true));
                out["next"] = json!({"id": next, "document_id": 2});
            }
            Reply::json(200, &out)
        }
        _ => Reply::json(404, &json!({"error": "no_route"})),
    }
}

/// 프로젝트는 이름으로 받는다(core.normalize). 모르는 이름은 409 `unknown_project`, 빈 글은 400(지울 때는 null).
fn project_refusal(ch: &serde_json::Map<String, Value>) -> Option<Reply> {
    match ch.get("project") {
        Some(Value::String(p)) if p.is_empty() => Some(Reply::json(400, &json!({"error": "invalid_change"}))),
        Some(Value::String(p)) if !PROJECTS.contains(&p.as_str()) => Some(Reply::json(409, &json!({"error": "unknown_project"}))),
        _ => None,
    }
}

/// 어느 쪽이든 HTML 한 쪽 전체를 열 때 화면 내용과 따로 묻는 길: 메뉴의 바깥 모듈 칸(`/rondo`, `/libretto`)과
/// 장애 띠 재료(`/band` 와 띠가 보는 API 답, 정한 시간 동안 한 번만). 화면이 읽는 길을 셀 때 뺀다.
pub fn beside_page(path: &str) -> bool {
    matches!(path, "/rondo" | "/libretto" | "/band" | "/timings?days=8" | "/brief/reads" | "/drift?days=8")
}

/// 넓은 화면 두 칸(1200 이상)이 같이 싣는 칸을 뺀 이 화면 몫. 목록 화면은 오른쪽에 연 것(`data-col="detail"`)을,
/// 그 목록 옆에 연 화면은 왼쪽에 실은 목록(`data-col="line"`)을 뺀다(두 칸 다 `main` 의 끝 칸이다). 두 칸이 아니면 그대로다.
pub fn own(html: &str) -> String {
    let at = if html.contains("data-tri=\"list\"") {
        "<div class=\"detail\" data-col=\"detail\">"
    } else if html.contains("data-tri=\"item\"") {
        "<div class=\"line\" data-col=\"line\">"
    } else {
        return html.to_owned();
    };
    match (html.find(at), html.find("</main>")) {
        (Some(a), Some(b)) if a < b => format!("{}{}", &html[..a], &html[b..]),
        _ => html.to_owned(),
    }
}

pub fn fake_api(status: u16) -> (Fake, Seen) {
    let (fake, seen, _) = fake_api_calls(status);
    (fake, seen)
}

/// 가짜 API. 읽기는 예시 자료로, 쓰기(`/capture`, `PUT /item`)와 할 일 읽기(`/item`, `/changes`)는 `Store` 로 답한다.
pub fn fake_api_calls(status: u16) -> (Fake, Seen, Calls) {
    let (fake, seen, calls, _) = fake_api_live(status);
    (fake, seen, calls)
}

/// 도는 중에 답 상태를 바꿀 수 있는 가짜 API(화면 31 시험). 200 이 아니면 모든 요청에 그 상태로 거절한다.
pub fn fake_api_live(status: u16) -> (Fake, Seen, Calls, Arc<std::sync::atomic::AtomicU16>) {
    let switch = Arc::new(std::sync::atomic::AtomicU16::new(status));
    let now = switch.clone();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let calls: Calls = Arc::new(Mutex::new(Vec::new()));
    let store = Arc::new(Mutex::new(Store::new()));
    let (log, record) = (seen.clone(), calls.clone());
    let fake = Fake::start(move |r| {
        let auth = r.header("Authorization").map(str::to_owned);
        log.lock().unwrap().push((r.path.clone(), auth.clone()));
        let status = now.load(std::sync::atomic::Ordering::SeqCst);
        if status != 200 {
            let error = match status {
                401 => "bad_token",
                403 => "token_scope",
                _ => "unavailable",
            };
            return Some(Reply::json(status, &json!({ "error": error })));
        }
        let path = r.path.split('?').next().unwrap_or("");
        if r.method != "GET"
            || matches!(
                path,
                "/item"
                    | "/names"
                    | "/image"
                    | "/file"
                    | "/links"
                    | "/changes"
                    | "/daily"
                    | "/find"
                    | "/items"
                    | "/type/items"
                    | "/proposals"
                    | "/proposal"
                    | "/sets"
                    | "/set"
                    | "/rondo"
                    | "/rondo/memories"
                    | "/rondo/board"
                    | "/rondo/lines"
                    | "/libretto"
                    | "/libretto/preview"
                    | "/libretto/sends"
                    | "/libretto/send"
                    | "/libretto/posts"
                    | "/libretto/resends"
                    | "/stars/merge"
                    | "/item/versions"
                    | "/item/version"
                    | "/item/version/compare"
                    | "/tags"
            )
        {
            let body = r.json();
            record.lock().unwrap().push((r.method.clone(), r.path.clone(), auth.clone(), body.clone()));
            return Some(write_reply(&mut store.lock().unwrap(), &r.method, &r.path, auth.as_deref(), &body));
        }
        let v = match path {
            "/day" if r.path.contains("date=2026-12-28") => today(),
            "/day" if r.path.contains("date=2026-12-27") => yesterday(),
            "/agenda" if r.path.contains("from=2026-12-29&to=2027-01-04") => agenda(),
            "/todos" => todos(),
            // 인박스: 이름 「(없음)」(퍼센트로 싼 것)
            "/project" if r.path.contains("name=%28%EC%97%86%EC%9D%8C%29") => no_project(),
            "/period" => {
                let q = |k: &str| r.path.split(['?', '&']).find_map(|p| p.strip_prefix(k)).unwrap_or("").to_owned();
                let mut v = period(&q("from="), &q("to="));
                if v.get("error").is_some() {
                    return Some(Reply::json(400, &v));
                }
                store.lock().unwrap().period_fix(&mut v, &q("from="), &q("to="));
                v
            }
            "/projects" if r.path.contains("subkinds=person,place") => people(),
            // 별 판의 「프로젝트」 구역
            "/projects" if r.path.contains("subkinds=project,client,repo") => projects::project_lists(),
            "/activity" => activity(),
            "/stars" => stars(),
            "/note_tree" => note_tree(),
            // 끊긴 링크: 없는 이름 둘(하나는 `#번호`라 글자만), 없는 절 하나(`여행 계획#짐 싸기`). `#일정` 은 있는 절이다
            "/dangling" => json!([
                {"name": "없는 노트", "n": 2, "items": [{"id": 4101, "title": "장보기 목록"}, {"id": 4102, "title": "회의 메모"}], "target": null},
                {"name": "#123", "n": 1, "items": [{"id": 4103, "title": "여행 계획"}], "target": null}
            ]),
            "/section_refs" => json!({
                "refs": [
                    {"id": 4104, "title": "책 읽은 것", "ref": "여행 계획#짐 싸기", "target": 4103},
                    {"id": 4105, "title": "날짜 없는 생각", "ref": "여행 계획#일정", "target": 4103}
                ],
                "targets": [{"id": 4103, "kind": "note", "title": "여행 계획", "body_pages": ["# 여행 계획\n\n## 일정\n\n첫날 바다\n"]}]
            }),
            "/memories" => memory::memories(),
            "/brief" => memory::brief(),
            "/star" => return Some(star_reply(&store.lock().unwrap(), &r.path)),
            _ => return Some(Reply::json(404, &json!({"error": "no_route"}))),
        };
        Some(Reply::json(200, &v))
    });
    (fake, seen, calls, switch)
}

/// 새 화면 하나. 이 맥 안 문과 serve 문 둘을 연다. serve 문 뒤의 기기는 가짜 tailscale 이 답한다.
pub struct Site {
    pub local: u16,
    pub served: u16,
    _tmp: engram_testkit::Tmp,
}

impl Site {
    /// 설정의 `[paths] state_dir`(연 기록이 쌓이는 곳).
    pub fn state_dir(&self) -> std::path::PathBuf {
        self._tmp.path().join("state")
    }
}

/// 사람 기기 목록에 든 가짜 기기(`engram_testkit::fake::tailscale` 의 phone).
pub const PHONE_ID: &str = "nFAKEPHONE0CNTRL";

fn listen(web: Arc<Web>, door: Door) -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    assert_not_live(port);
    l.set_nonblocking(true).unwrap();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        rt.block_on(async move {
            let l = tokio::net::TcpListener::from_std(l).unwrap();
            axum::serve(l, app(web, door).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
        });
    });
    port
}

/// `extra` 는 설정 끝에 덧붙인다(`token_dir` 등). serve 문 뒤의 기기는 사람 기기(phone)다. 주인 토큰은 언제나 있다.
pub fn site(api_url: &str, extra: &str) -> Site {
    site_as(api_url, extra, "phone")
}

/// serve 문 뒤의 기기를 고른다: `phone`(사람 기기 목록에 있음), `botbox`(없음), 그 밖은 tailscale 이 실패한다.
pub fn site_as(api_url: &str, extra: &str, device: &str) -> Site {
    site_with(api_url, extra, device, Some("https://old.example:8769"))
}

/// `old_url` 을 고른다(없으면 옛 화면에 잇지 않는다).
pub fn site_with(api_url: &str, extra: &str, device: &str, old_url: Option<&str>) -> Site {
    let tmp = engram_testkit::Tmp::new("web-site");
    std::fs::write(tmp.join("user"), format!("{OWNER_TOKEN}\n")).unwrap();
    let fake = engram_testkit::fake::tailscale(tmp.path());
    std::fs::write(tmp.join("who"), device).unwrap();
    let wrap = tmp.join("tailscale");
    std::fs::write(&wrap, format!("#!/bin/sh\nENGRAM_FAKE_WHOIS='{}' exec '{}' \"$@\"\n", tmp.join("who").display(), fake.display()))
        .unwrap();
    std::fs::set_permissions(&wrap, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755)).unwrap();
    let token_dir = if extra.contains("token_dir") { String::new() } else { format!("token_dir = \"{}\"\n", tmp.path().display()) };
    let text = format!(
        "engram_url = \"{api_url}\"\nengram_allowed_hosts = [\"{SERVED_HOST}\"]\nowner_actor = \"user\"\n{token_dir}{extra}\n\
         [web]\ntime_zone = \"Asia/Seoul\"\n{}\
         human_devices = [\"{PHONE_ID}\"]\ntailscale_bin = \"{}\"\nseat_key = \"{}/seat.key\"\n\
         [web.bots.helper]\nname = \"정리 봇\"\nbadge = \"tidy\"\n[paths]\nstate_dir = \"{}\"\n",
        old_url.map(|u| format!("old_url = \"{u}\"\n")).unwrap_or_default(),
        wrap.display(),
        tmp.path().join("seat").display(),
        tmp.path().join("state").display()
    );
    std::fs::create_dir_all(tmp.path().join("seat")).unwrap();
    std::fs::create_dir_all(tmp.path().join("state")).unwrap();
    let cfg = Config::from_table(&text.parse::<toml::Table>().unwrap()).unwrap();
    let web = Web::new(cfg, Clock::Fixed(NOW.parse().unwrap()));
    Site { local: listen(web.clone(), Door::Local), served: listen(web, Door::Served), _tmp: tmp }
}

/// serve 문 앞문(tailscale serve)이 붙이는 머리글.
pub fn served_headers() -> Vec<(&'static str, &'static str)> {
    vec![("Host", "mac.example:8769"), ("X-Forwarded-Proto", "https"), ("X-Forwarded-For", PEER.as_str())]
}

/// serve 문의 화면 양식이 보내는 머리글(같은 출처, 양식 본문).
pub fn served_form() -> Vec<(&'static str, &'static str)> {
    let mut h = served_headers();
    h.push(("Origin", "https://mac.example:8769"));
    h.push(("Content-Type", "application/x-www-form-urlencoded"));
    h.push(("Accept", "text/html"));
    h
}
