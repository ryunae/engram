//! 보드 화면 시험(board-1~3)이 함께 쓰는 것. 고정 값과 도우미(`item`, `TODAY`, `FULL`, `STATUS` …), 그리고
//! 화면을 띄워 받는 `Web`(`start`, `get`, `redirect`, `in_order`)이다.
//!
//! 정규식 크레이트를 넣지 않으려고 글 자르기 도우미(`between`, `cut_all`, `strip_tags` …)를 쓴다.

use std::collections::HashMap;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use engram_testkit::time::Dt;
use engram_testkit::{Tmp, Value, http, json};

use super::{Screen, with};

// ---- 오늘·할 일·프로젝트 화면의 고정 값 ----

pub const TS: &str = "2026-10-27T08:00:00+09:00";
pub const INBOX_API: &str = "/project?name=%28%EC%97%86%EC%9D%8C%29";
pub const MAGICDNS: &str = "box.example.ts.net";

/// `datetime.now(KST).date().isoformat()`.
pub fn now_day() -> String {
    Dt::now_kst().fmt("%Y-%m-%d")
}

/// `/tasks` 가 읽는 길: 보는 기기의 오늘(쿠키가 없으면 서울) 하루. API `/today` 는 읽지 않는다.
pub fn today_api() -> String {
    format!("/day?date={}", now_day())
}

/// `date.fromisoformat(s)`.
pub fn day_of(s: &str) -> Dt {
    let n: Vec<i64> = s.split('-').map(|p| p.parse().unwrap()).collect();
    Dt::date(n[0], n[1], n[2])
}

pub fn iso(d: Dt) -> String {
    d.fmt("%Y-%m-%d")
}

/// `date.weekday()`. 월요일이 0.
pub fn weekday(d: Dt) -> i64 {
    (d.0.div_euclid(86400) + 3).rem_euclid(7)
}

/// `item(id, title, kind="task", project="engram", status="todo", day="2026-10-27", **extra)`. 바꿀 칸은 `over` 에 둔다.
pub fn item(id: i64, title: &str, over: Value) -> Value {
    let base = json!({"id": id, "kind": "task", "document_id": 1, "title": title, "body": "", "project": "engram", "tags": [],
        "version": 1, "created_by": "mybot", "received_at": TS, "occurred_at": TS, "status": "todo", "day": "2026-10-27",
        "starts_at": null, "ends_at": null});
    with(&base, over)
}

/// `task(id, title, project, no, **kw)`.
pub fn task(id: i64, title: &str, project: Value, no: i64, over: Value) -> Value {
    item(id, title, with(&json!({"project": project, "no": no, "blocked": false, "overdue": false}), over))
}

pub fn done() -> Value {
    item(14, "완료한 일", json!({"status": "done", "no": 3, "done_at": "2026-10-27T21:05:00+09:00", "done_by": "claude-code"}))
}

pub fn open() -> Vec<Value> {
    vec![
        task(12, "API 붙이기", json!("engram"), 1, json!({})),
        task(13, "막힌 일", json!("engram"), 2, json!({"status": "blocked", "blocked": true})),
        task(7, "가계부 <script>", json!("가계 부"), 4, json!({})),
        task(20, "밀린 일", Value::Null, 5, json!({"day": "2026-10-25", "overdue": true})),
    ]
}

pub fn said() -> Value {
    item(
        42,
        "회고",
        json!({"kind": "note", "status": "active", "said_by": "user", "tags": ["회고"], "created_by": "mybot",
        "body": "오늘 엔그램 관련해서 프로젝트 뒤집었다가 다시 해서 너무 힘들었다."}),
    )
}

pub fn bot_note() -> Value {
    item(43, "봇 메모", json!({"kind": "note", "status": "active", "said_by": "bot"}))
}

pub fn changes() -> Value {
    json!([{"type": "event", "received_at": "2026-10-27T21:05:00+09:00", "occurred_at": TS, "actor": "claude-code",
            "item_id": 14, "kind": "task", "title": "완료한 일", "version": 2, "document_id": null, "changes": {"status": "done"}},
           {"type": "document", "received_at": "2026-10-27T20:58:00+09:00", "occurred_at": TS, "actor": "mybot",
            "document_id": 5, "said_by": "user", "text": "끝냈어"}])
}

pub fn today() -> Value {
    let (o, d) = (open(), done());
    json!({"date": "2026-10-27", "done": [d], "open": o, "tasks": [o[0], o[1], d, o[2], o[3]], "notes": [said(), bot_note()],
           "events": [item(30, "치과", json!({"kind": "event", "status": "active", "starts_at": "15:00:00", "ends_at": null}))],
           "changes": changes(), "changes_total": 57, "undated": 3, "journal": {"done": [d], "said": [said()], "open": o}})
}

pub fn past() -> Value {
    let o = open();
    with(
        &today(),
        json!({"date": "2026-10-26", "done": [], "tasks": o, "notes": [], "events": [], "changes": [], "changes_total": 0,
        "journal": {"done": [], "said": [], "open": o}}),
    )
}

pub fn head(id: i64, name: &str) -> Value {
    json!({"id": id, "name": name, "subkind": "project", "type": null, "status": "진행중", "stage": "진행중", "due": null,
           "summary": "", "props": {}, "version": 1, "aliases": [], "parent": null, "children": []})
}

/// `page(id, name, **tasks)`.
pub fn page(id: i64, name: &str, over: Value) -> Value {
    with(
        &json!({"project": head(id, name), "notes": [], "journal": [], "links": {"out": [], "in": []},
        "todo": [], "blocked": [], "done": [], "cancelled": []}),
        over,
    )
}

/// `listed_row(id, name, **counts)`. `id` 가 없으면 `Value::Null`.
pub fn listed_row(id: impl Into<Value>, name: &str, over: Value) -> Value {
    with(
        &json!({"id": id.into(), "name": name, "subkind": "project", "type": null, "status": "진행중", "stage": "진행중", "due": null,
        "todo": 0, "blocked": 0, "done": 0, "cancelled": 0}),
        over,
    )
}

pub fn no_notes() -> Value {
    json!({"total": 0, "tags": [], "items": []})
}

pub fn empty_inbox() -> Value {
    json!({"project": null, "todo": [], "blocked": [], "done": [], "cancelled": [], "done_total": 0, "cancelled_total": 0})
}

/// `period(lo, hi=None, today=None, **kw)`.
pub fn period(lo: &str, hi: Option<&str>, today: Option<&str>, over: Value) -> Value {
    with(
        &json!({"from": lo, "to": hi.unwrap_or(lo), "today": today.unwrap_or(lo), "tasks": [], "undated": [], "undated_total": 0,
        "events": [], "notes": [], "notes_total": 0, "note_tags": []}),
        over,
    )
}

pub fn project() -> Value {
    page(
        2,
        "가계 부",
        json!({"todo": [item(7, "가계부", json!({"project": "가계 부"})), item(8, "영수증", json!({"project": "가계 부", "day": null}))],
        "done": [item(9, "끝", json!({"project": "가계 부", "status": "done"}))]}),
    )
}

pub fn status() -> Value {
    json!({"overall": "정상", "postgres": true, "engram": "up", "engram_writable": true, "alert": false, "halted": false,
           "notice": false, "backup_at": "2026-10-27T21:00:00+09:00", "backup_stale": false, "drive_at": null,
           "restore_check": {"ok": true, "finished_at_kst": "2026-10-27T03:00:00+09:00"}, "restore_running": false})
}

/// 가짜 API 의 길. `{**BOARD, path: v}` 는 `board().set(path, v)`, `(404, {...})` 는 `fail`.
#[derive(Clone, Default)]
pub struct Routes(pub HashMap<String, (u16, Value)>);

impl Routes {
    pub fn set(mut self, path: impl Into<String>, v: Value) -> Routes {
        self.0.insert(path.into(), (200, v));
        self
    }

    pub fn fail(mut self, path: impl Into<String>, code: u16, v: Value) -> Routes {
        self.0.insert(path.into(), (code, v));
        self
    }

    /// 그 길의 본문.
    pub fn body(&self, path: &str) -> Value {
        self.0[path].1.clone()
    }
}

pub fn full() -> Routes {
    let now = now_day();
    let rows = json!([
        listed_row(1, "engram", json!({"todo": 1, "blocked": 1, "done": 1})),
        listed_row(2, "가계 부", json!({"todo": 2, "done": 1}))
    ]);
    let mut r = Routes::default()
        .set(today_api(), today())
        .set("/day?date=2026-10-27", today())
        .set("/day?date=2026-10-26", past())
        .set("/days", json!([now, "2026-10-26"]))
        .set("/projects", rows.clone())
        .set("/projects?all=1", rows)
        .set("/project?id=2", project())
        .set("/changes?id=2&limit=20", json!([]))
        .set("/resolve?name=%EA%B0%80%EA%B3%84+%EB%B6%80", head(2, "가계 부"))
        .set("/items?kind=note&limit=5", no_notes())
        .set("/triage?limit=20", json!([]))
        .set("/activity?days=7&per_actor=3", json!([]))
        .set(format!("/period?from={now}&to={now}"), period(&now, None, None, json!({})))
        .set(INBOX_API, empty_inbox());
    for k in ["client", "repo", "area"] {
        r = r.set(format!("/projects?subkind={k}"), json!([]));
    }
    for d in ["2026-10-26", "2026-10-27"] {
        r = r.set(format!("/period?from={d}&to={d}"), period(d, None, Some(&now), json!({})));
    }
    r
}

// ---- 보드 화면의 고정 값과 도우미 ----

pub const NO_PROJECT: &str = "%28%EC%97%86%EC%9D%8C%29";
pub const RETRO: &str = "%ED%9A%8C%EA%B3%A0";
pub const TRIAGE: &str = "%ED%99%95%EC%9D%B8%ED%95%84%EC%9A%94";

/// `sub(id, name, subkind, **counts)`.
pub fn sub(id: i64, name: &str, subkind: &str) -> Value {
    with(&listed_row(id, name, json!({})), json!({"subkind": subkind}))
}

pub fn event(id: i64, title: &str, starts_at: &str) -> Value {
    item(id, title, json!({"kind": "event", "status": "active", "starts_at": starts_at, "ends_at": null}))
}

pub fn note_row(id: i64, title: &str, tags: Value, excerpt: &str) -> Value {
    json!({"id": id, "title": title, "excerpt": excerpt, "tags": tags, "day": "2026-10-27",
           "occurred_at": "2026-10-27T08:00:00+09:00", "created_by": "mybot", "project": null})
}

pub fn notes() -> Value {
    json!({"total": 1, "tags": [{"tag": "회고", "n": 4, "last_day": "2026-10-26", "last_day_n": 3},
                                {"tag": "지식", "n": 1, "last_day": "2026-10-27", "last_day_n": 1},
                                {"tag": "확인필요", "n": 1, "last_day": "2026-10-25", "last_day_n": 1}],
           "items": [note_row(42, "회고", json!(["회고"]), "오늘 엔그램 관련해서"), note_row(44, "작업일지 한 줄", json!(["작업일지"]), "")]})
}

pub fn no_links() -> Value {
    json!({"out": [], "in": []})
}

pub fn doc_change(id: i64, actor: &str, at: &str) -> Value {
    json!({"type": "document", "received_at": at, "occurred_at": at, "actor": actor, "document_id": id, "said_by": "bot",
           "text": format!("{actor} 원문")})
}

/// `bot_group(actor, at, total=1, today=1, rows=None)`.
pub fn bot_group(actor: &str, at: &str, total: i64, today: i64, rows: Option<Value>) -> Value {
    json!({"actor": actor, "total": total, "today": today, "last_at": at, "rows": rows.unwrap_or_else(|| json!([doc_change(1, actor, at)]))})
}

pub fn purged() -> Value {
    json!({"type": "purge", "received_at": "2026-10-29T08:33:00+09:00", "occurred_at": "2026-10-29T08:33:00+09:00", "actor": "mybot",
           "said_by": "bot", "purged_by": "user", "document_id": 57, "items": 1, "reason": "잘못 넣음", "purge_id": 3})
}

pub fn done_change() -> Value {
    json!({"type": "event", "received_at": "2026-10-29T08:20:00+09:00", "occurred_at": "2026-10-29T08:20:00+09:00",
           "actor": "mybot", "item_id": 7, "kind": "task", "title": "가계부", "version": 2, "document_id": null,
           "changes": {"status": "done"}})
}

/// `/bots` 가 읽는 그날 봇 기록 길.
pub fn bots_api(day: &str) -> String {
    format!("/activity?day={day}&per_actor=1000")
}

/// 그날의 답. 묶음 꼴이 `/activity` 와 같아서 그대로 쓴다.
pub fn day_feed(groups: &Value) -> Value {
    groups.clone()
}

pub fn mybot() -> Value {
    bot_group(
        "mybot",
        "2026-10-29T08:33:00+09:00",
        3,
        3,
        Some(json!([purged(), done_change(), doc_change(55, "mybot", "2026-10-29T08:10:00+09:00")])),
    )
}

pub fn bots() -> Value {
    let mut out = vec![mybot()];
    out.extend((1..=21).rev().map(|n| bot_group(&format!("bot-{n:02}"), &format!("2026-10-28T{n:02}:00:00+09:00"), 1, 0, None)));
    Value::Array(out)
}

/// `[{**g, "rows": g["rows"][:n]} for g in groups]`.
pub fn first_rows(groups: &Value, n: usize) -> Value {
    let cut = |g: &Value| with(g, json!({"rows": g["rows"].as_array().unwrap().iter().take(n).cloned().collect::<Vec<_>>()}));
    Value::Array(groups.as_array().unwrap().iter().map(cut).collect())
}

/// `[{"from": f, "to": t} for f, t in left]`.
pub fn left(pairs: &[(&str, &str)]) -> Value {
    Value::Array(pairs.iter().map(|(f, t)| json!({"from": f, "to": t})).collect())
}

/// `ptask(id, title, day, status="todo", done_at=None, moves=0, left=())`.
pub fn ptask(id: i64, title: &str, day: &str, over: Value) -> Value {
    with(&json!({"id": id, "title": title, "status": "todo", "day": day, "done_at": null, "moves": 0, "left": []}), over)
}

/// `starts_at` 이 없으면 `Value::Null`.
pub fn pevent(id: i64, title: &str, day: &str, starts_at: impl Into<Value>) -> Value {
    json!({"id": id, "title": title, "day": day, "starts_at": starts_at.into(), "ends_at": null})
}

pub fn pnote(id: i64, title: &str, tags: Value, day: &str) -> Value {
    json!({"id": id, "title": title, "tags": tags, "day": day})
}

pub const DAY27: &str = "2026-10-27";
pub const P27_PATH: &str = "/period?from=2026-10-27&to=2026-10-27";

pub fn tasks27() -> Vec<Value> {
    vec![
        ptask(12, "API 붙이기", DAY27, json!({})),
        ptask(13, "막힌 일", DAY27, json!({"status": "blocked"})),
        ptask(7, "가계부 <script>", DAY27, json!({})),
        ptask(20, "밀린 일", "2026-10-25", json!({})),
        ptask(14, "완료한 일", DAY27, json!({"status": "done", "done_at": "2026-10-27T21:05:00+09:00"})),
    ]
}

pub fn undated() -> Value {
    Value::Array([25, 26, 27].map(|n| json!({"id": n, "title": format!("날짜 없는 일 {n}"), "status": "todo"})).to_vec())
}

pub fn p27() -> Value {
    period(
        DAY27,
        None,
        None,
        json!({"tasks": tasks27(), "undated": undated(), "undated_total": 3,
        "events": [pevent(30, "치과", DAY27, "15:00:00"), pevent(31, "저녁", DAY27, "18:00:00")],
        "notes": [pnote(42, "회고", json!(["회고"]), DAY27), pnote(44, "작업일지 한 줄", json!(["작업일지"]), DAY27)], "notes_total": 2,
        "note_tags": [{"tag": "회고", "n": 1}, {"tag": "작업일지", "n": 1}]}),
    )
}

pub const AT: &str = "2026-10-29";
pub const DAY_PATH: &str = "/period?from=2026-10-29&to=2026-10-29";
pub const WEEK_PATH: &str = "/period?from=2026-10-26&to=2026-11-01";
pub const MONTH_PATH: &str = "/period?from=2026-10-01&to=2026-10-31";

pub fn view_tasks() -> Vec<Value> {
    vec![
        ptask(1, "세 번 민 일", AT, json!({"moves": 3})),
        ptask(2, "두 번 민 일", AT, json!({"moves": 2})),
        ptask(3, "어제 둔 일", "2026-10-28", json!({})),
        ptask(4, "한 번 민 일", AT, json!({"moves": 1})),
        ptask(5, "오늘 할 일", AT, json!({})),
        ptask(6, "다음 달로 민 일", "2026-11-05", json!({"moves": 1, "left": left(&[(AT, "2026-11-05")])})),
        ptask(8, "내일로 민 일", "2026-10-30", json!({"moves": 1, "left": left(&[(AT, "2026-10-30")])})),
        ptask(7, "완료한 일", AT, json!({"status": "done", "done_at": "2026-10-29T08:33:00+09:00"})),
    ]
}

pub fn view_undated() -> Value {
    json!([{"id": 9, "title": "날짜 없는 일", "status": "todo"}])
}

pub fn p29() -> Value {
    period(
        AT,
        None,
        None,
        json!({"tasks": view_tasks(), "undated": view_undated(), "undated_total": 1,
        "events": [pevent(30, "종일 휴가", AT, Value::Null), pevent(31, "치과", AT, "15:00:00")],
        "notes": [pnote(40, "아침 회고", json!(["회고"]), AT), pnote(41, "회의 메모", json!(["확인필요", "메모"]), AT)], "notes_total": 2,
        "note_tags": [{"tag": "메모", "n": 1}, {"tag": "확인필요", "n": 1}, {"tag": "회고", "n": 1}]}),
    )
}

pub fn bulk_day() -> Value {
    period(
        AT,
        None,
        None,
        json!({"tasks": [
        ptask(31, "지난 일 가", "2026-10-28", json!({"moves": 2})), ptask(36, "지난 일 마", "2026-10-24", json!({})),
        ptask(32, "지난 일 나", "2026-10-25", json!({})), ptask(33, "지난 일 다", "2026-10-26", json!({})),
        ptask(34, "지난 일 라", "2026-10-27", json!({})), ptask(35, "오늘 할 일", AT, json!({"moves": 1}))]}),
    )
}

pub const A_LEFT: [(&str, &str); 3] = [("2026-10-26", "2026-10-27"), ("2026-10-27", "2026-10-28"), ("2026-10-28", AT)];

pub fn p_week() -> Value {
    period(
        "2026-10-26",
        Some("2026-11-01"),
        Some(AT),
        json!({"undated": view_undated(), "undated_total": 1,
        "tasks": [ptask(1, "세 번 민 일", AT, json!({"moves": 3, "left": left(&A_LEFT)})),
                  ptask(10, "화요일 완료한 일", DAY27, json!({"status": "done", "done_at": "2026-10-27T10:00:00+09:00"})),
                  ptask(11, "금요일 할 일", "2026-10-30", json!({}))],
        "events": [pevent(32, "월요일 회의", "2026-10-26", "09:30:00"), pevent(31, "치과", AT, "15:00:00")],
        "notes": [pnote(43, "수요일 메모", json!(["메모"]), "2026-10-28")], "notes_total": 1, "note_tags": [{"tag": "메모", "n": 1}]}),
    )
}

pub fn p_month() -> Value {
    period(
        "2026-10-01",
        Some("2026-10-31"),
        Some(AT),
        json!({"undated": view_undated(), "undated_total": 1,
        "tasks": [ptask(1, "세 번 민 일", AT, json!({"moves": 3, "left": left(&A_LEFT)})),
                  ptask(6, "다음 달로 민 일", "2026-11-05", json!({"moves": 1, "left": left(&[(AT, "2026-11-05")])})),
                  ptask(10, "화요일 완료한 일", DAY27, json!({"status": "done", "done_at": "2026-10-27T10:00:00+09:00"}))],
        "events": [pevent(33, "개천절", "2026-10-03", Value::Null), pevent(30, "종일 휴가", AT, Value::Null), pevent(31, "치과", AT, "15:00:00")],
        "notes": [], "notes_total": 9, "note_tags": [{"tag": "메모", "n": 5}, {"tag": "회고", "n": 3}, {"tag": "확인필요", "n": 1}]}),
    )
}

pub const WORD: &str = "%EC%B0%BE%EA%B8%B0%ED%91%9C%EC%A7%80";

pub fn found() -> Vec<Value> {
    vec![
        json!({"id": 70, "kind": "task", "title": "찾기표지 할 일", "excerpt": "", "tags": [], "status": "todo", "day": AT, "starts_at": null}),
        json!({"id": 71, "kind": "task", "title": "찾기표지 완료한 일", "excerpt": "", "tags": [], "status": "done", "day": AT, "starts_at": null}),
        json!({"id": 72, "kind": "event", "title": "찾기표지 일정", "excerpt": "", "tags": [], "status": "active", "day": AT, "starts_at": "11:00:00"}),
        json!({"id": 73, "kind": "note", "title": "찾기표지 노트", "excerpt": "찾기표지 가 든 둘째 줄", "tags": ["메모"], "status": "active",
               "day": AT, "starts_at": null}),
    ]
}

/// `CAL_NOW_LO`. 이달 1일이 든 주의 월요일.
pub fn cal_now_lo() -> Dt {
    let (y, m, _) = day_of(&now_day()).ymd();
    let first = Dt::date(y, m, 1);
    first.days(-weekday(first))
}

pub fn cal_now() -> String {
    let lo = cal_now_lo();
    format!("/period?from={}&to={}", iso(lo), iso(lo.days(41)))
}

pub fn cal_ahead() -> String {
    let now = now_day();
    format!("/period?from={now}&to={}", iso(day_of(&now).days(41)))
}

pub fn view_pages() -> [String; 3] {
    ["/?view=week&at=2026-10-27".into(), "/?view=month&at=2026-10-27".into(), format!("/search?q={WORD}")]
}

pub fn board() -> Routes {
    let lo = cal_now_lo();
    let now = now_day();
    let mut projects = full().body("/projects").as_array().unwrap().clone();
    projects.push(with(&listed_row(Value::Null, "(없음)", json!({"todo": 1})), json!({"subkind": null})));
    full()
        .set(today_api(), with(&today(), json!({"events": [event(30, "치과", "15:00:00"), event(31, "저녁", "18:00:00")]})))
        .set(cal_now(), period(&iso(lo), Some(&iso(lo.days(41))), None, json!({})))
        .set(cal_ahead(), period(&now, None, None, json!({})))
        .set("/projects", Value::Array(projects))
        .set("/projects?subkind=client", json!([sub(10, "거래처 가", "client")]))
        .set("/projects?subkind=repo", json!([sub(11, "저장소 가", "repo"), sub(12, "저장소 나", "repo")]))
        .set("/projects?subkind=area", json!([]))
        .set(
            format!("/project?name={NO_PROJECT}"),
            with(&empty_inbox(), json!({"todo": [item(5, "소속 없는 일", json!({"project": null}))]})),
        )
        .set("/items?kind=note&limit=5", notes())
        .set("/items?kind=note&limit=50", notes())
        .set("/triage?limit=20", json!([said()]))
        .set("/item?id=42", with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1})))
        .set("/links?id=42", no_links())
        .set("/activity?days=7&per_actor=30", bots())
        .set(bots_api(&now_day()), day_feed(&bots()))
        .set("/activity?days=7&per_actor=3", first_rows(&bots(), 3))
        .set(P27_PATH, p27())
        .set(DAY_PATH, p29())
        .set(WEEK_PATH, p_week())
        .set(MONTH_PATH, p_month())
        .set(format!("/items?kind=all&q={WORD}&limit=51"), Value::Array(found()))
}

pub const PAGES: [&str; 9] = ["/", "/inbox", "/tasks", "/events", "/notes", "/projects", "/bots", "/project/2", "/status"];

/// `pages.NAV_ICONS`. 기대값을 만드는 데만 쓴다.
const NAV_ICONS: [(&str, &str); 14] = [
    ("/", "layout-dashboard"),
    ("/inbox", "inbox"),
    ("/tasks", "list-todo"),
    ("/events", "calendar"),
    ("/notes", "file-text"),
    ("/retro", "notebook-pen"),
    ("/tags", "tag"),
    ("/write", "book-open"),
    ("/projects", "folder"),
    ("/canvas", "layout-grid"),
    ("/dev", "git-branch"),
    ("/routines", "repeat"),
    ("/bots", "bot"),
    ("/status", "activity"),
];

/// `pages.icon(name)`. 기대값을 만든다.
pub fn icon(name: &str) -> String {
    format!(r##"<svg class="i" aria-hidden="true"><use href="#i-{name}"/></svg>"##)
}

/// `pages.nav_icon(href)`. 표에 없는 길은 `puzzle` 이다.
pub fn nav_icon(href: &str) -> String {
    icon(NAV_ICONS.iter().find(|n| n.0 == href).map_or("puzzle", |n| n.1))
}

pub fn nav_top() -> String {
    format!(
        r#"<nav><a class="brand" href="/"><img src="/logo.png" alt="" width="20" height="20">Engram</a><form class="nfind" method="get" action="/search" role="search"><input type="search" name="q" maxlength="200" placeholder="검색 /" aria-label="검색"></form><a href="/" class="on" aria-current="page">{}대시보드</a>"#,
        nav_icon("/")
    )
}

pub const PHONE_NAV: &str = "body.board nav{flex-wrap:nowrap;overflow-x:auto;align-items:center}";

/// 머리 이전·다음 단추(`pages.arrow_a` 와 같은 모양).
pub fn arr(href: &str, text: &str) -> String {
    match text.strip_prefix("< ") {
        Some(name) => {
            format!(r#"<a class="arr" href="{href}" aria-label="{name}">{}<span class="lbl">{name}</span></a>"#, icon("chevron-left"))
        }
        None => {
            let name = text.strip_suffix(" >").unwrap();
            format!(r#"<a class="arr" href="{href}" aria-label="{name}"><span class="lbl">{name}</span>{}</a>"#, icon("chevron-right"))
        }
    }
}

pub fn main_of(body: &str) -> String {
    body.split(r#"<main id="main">"#)
        .nth(1)
        .unwrap_or_else(|| panic!("<main> 이 없음: {}", &body[..body.len().min(300)]))
        .split("</main>")
        .next()
        .unwrap()
        .to_owned()
}

/// `hour(h)`. 오늘 h 시(KST). 날은 그대로 두고 시계 글자만 정한다.
pub fn hour(h: i64) -> String {
    format!("{}T{h:02}:00:00+09:00", now_day())
}

/// `re.sub(r"<[^>]+>", "", html)`.
pub fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        match rest[i + 1..].find('>') {
            Some(j) if j > 0 => rest = &rest[i + 1 + j + 1..],
            _ => {
                out.push('<');
                rest = &rest[i + 1..];
            }
        }
    }
    out + rest
}

/// `re.search(rf'<section class="card {kind}">(.*?)</section>', main, re.S)`. 없으면 빈 글.
pub fn card_of(main: &str, kind: &str) -> String {
    between(main, &format!(r#"<section class="card {kind}">"#), "</section>").unwrap_or("").to_owned()
}

/// 주간 날 카드. `{"10/29": 본문}`.
pub fn day_cards(main: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for (at, _) in main.match_indices(r#"<section class="card day"#) {
        if let Some((day, body)) = day_card(&main[at..]) {
            out.insert(day, body);
        }
    }
    out
}

/// `<section class="card day[^"]*"><h2><a href="[^"]*">. <span class="c">(\d+/\d+)[^<]*</span></a>(?:<span class="tally">[^<]*</span>)?</h2>(.*?)</section>`.
fn day_card(s: &str) -> Option<(String, String)> {
    let s = &s[r#"<section class="card day"#.len()..];
    let s = s[s.find('"')?..].strip_prefix(r#""><h2><a href=""#)?;
    let s = s[s.find('"')?..].strip_prefix(r#"">"#)?;
    let mut chars = s.chars();
    if chars.next()? == '\n' {
        return None;
    }
    let s = chars.as_str().strip_prefix(r#" <span class="c">"#)?;
    let (a, rest) = s.split_at(s.find(|c: char| !c.is_ascii_digit())?);
    let rest = rest.strip_prefix('/')?;
    let (b, rest) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len()));
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let rest = rest[rest.find('<')?..].strip_prefix("</span></a>")?;
    let rest = match rest.strip_prefix(r#"<span class="tally">"#) {
        Some(t) => t[t.find('<')?..].strip_prefix("</span>")?,
        None => rest,
    };
    let rest = rest.strip_prefix("</h2>")?;
    Some((format!("{a}/{b}"), rest[..rest.find("</section>")?].to_owned()))
}

pub fn tile(cls: &str, href: &str, name: &str, big: impl Display, line: &str) -> String {
    format!(r#"<a class="{cls}" href="{href}"><span class="sub">{name}</span><b class="big">{big}</b><span class="sub">{line}</span></a>"#)
}

pub fn tiles_of(main: &str) -> String {
    main.split(r#"<div class="tiles">"#).nth(1).unwrap().split("</div>").next().unwrap().to_owned()
}

/// `view_data(got, view="day", projects=None, notes=None, activity=None)`. 바꿀 칸은 `over` 에 둔다.
pub fn view_data(got: &Value, over: Value) -> Value {
    let projects = json!({"project": [listed_row(1, "engram", json!({"todo": 1, "blocked": 1, "done": 1})),
                                      listed_row(2, "가계 부", json!({"todo": 2, "done": 1}))],
                          "client": [sub(10, "거래처 가", "client")], "repo": [sub(11, "저장소 가", "repo"), sub(12, "저장소 나", "repo")]});
    with(
        &json!({"period": got, "view": "day", "lo": got["from"], "hi": got["to"], "projects": projects, "notes": notes(), "activity": bots()}),
        over,
    )
}

// ---- 줄 모양(1043~1072줄) ----

pub const BOX: &str = r#"<input type="checkbox" disabled>"#;

/// `li(cls, glyph, title_html, badge="<span></span>", lead="", id=None)`.
pub fn li(cls: &str, glyph: &str, title_html: &str, badge: &str, lead: &str, id: Option<i64>) -> String {
    let mut attr = if cls.is_empty() { String::new() } else { format!(r#" class="{cls}""#) };
    if let Some(id) = id {
        attr.push_str(&format!(r#" data-id="{id}" tabindex="0""#));
    }
    format!(r#"<li{attr}><span class="g">{glyph}</span><span>{lead}{title_html}</span>{badge}</li>"#)
}

pub const NO_BADGE: &str = "<span></span>";

/// 대시보드 「봇이 한 일」 한 줄: 한 일(흐린 글자, 삭제만 딱지), 제목(`title` 은 그려진 글), 오른쪽 흐린 봇과 시각.
pub fn bot_li(act: &str, title: &str, who: &str, hm: &str) -> String {
    // 한 일은 흐린 글자이고 삭제만 딱지다(UI 규칙 6)
    let del = if act == "삭제" { " del" } else { "" };
    format!(
        r#"<li class="wrow one"><span class="act{del}">{act}</span><span class="wt">{title}</span><span class="wmeta"><span>{who}</span><span>{hm}</span></span></li>"#
    )
}

/// 링크가 없는 봇 줄 제목. 한 줄로 잘리므로 전체 글을 `title` 에 둔다.
pub fn bot_text(text: &str) -> String {
    format!(r#"<span title="{text}">{text}</span>"#)
}

pub fn task_li(cls: &str, glyph: &str, id: i64, title: &str, badge: &str) -> String {
    li(cls, glyph, title, badge, "", Some(id))
}

/// `tick_li(cls, id, title, badge="<span></span>")`. 밀린 일에 「밀림」 칩은 없다(기호와 날짜만).
pub fn tick_li(cls: &str, id: i64, title: &str, badge: &str) -> String {
    let (op, label, pressed) = match cls {
        "done" => ("reopen", "다시 열기", "true"),
        "dropped" => ("reopen", "다시 열기", "false"),
        _ => ("done", "완료", "false"),
    };
    let btn = format!(r#"<button type="button" class="tick" data-op="{op}" aria-pressed="{pressed}" aria-label="{label}"></button>"#);
    format!(r#"<li class="{cls}" data-id="{id}" tabindex="0">{btn}<span>{title}</span>{badge}</li>"#)
}

// ---- 루틴 고정 값(4292~4366줄). 월간 시험이 쓴다 ----

pub const R_MONTH: &str = "/routines?from=2026-10-01&to=2026-10-31";

pub fn routine(key: &str, label: &str, cells: Value, state: &str) -> Value {
    json!({"key": key, "label": label, "days": if state == "active" { json!([1, 3, 5]) } else { json!([]) }, "state": state,
           "since": "2026-09-01", "cells": cells})
}

pub fn routines(lo: &str, hi: &str, rows: Vec<Value>) -> Value {
    json!({"today": AT, "from": lo, "to": hi, "version": 4, "routines": rows})
}

/// `by_day(days, marks, rest)`. 날마다 `mark(일)`.
pub fn by_day(days: i64, mark: impl Fn(i64) -> &'static str) -> Value {
    Value::Array((1..=days).map(|d| json!(mark(d))).collect())
}

pub fn piano_oct() -> Value {
    by_day(31, |d| match d {
        5 | 12 | 19 | 26 => "done",
        2 | 7 | 9 | 14 | 16 | 21 | 23 | 28 => "missed",
        30 => "due",
        _ => "free",
    })
}

pub fn old_walk() -> Value {
    by_day(31, |d| match d {
        1..20 if d % 3 == 0 => "missed",
        1..20 => "done",
        _ => "none",
    })
}

pub fn new_walk() -> Value {
    by_day(31, |d| match d {
        21 | 22 => "done",
        23..29 => "missed",
        29..32 => "due",
        _ => "none",
    })
}

pub fn month_routines() -> Value {
    routines(
        "2026-10-01",
        "2026-10-31",
        vec![
            routine("r1", "피아노", piano_oct(), "active"),
            routine("r2", "산책", old_walk(), "ended"),
            routine("r3", "줄넘기", Value::Array(vec![json!("none"); 31]), "paused"),
            routine("r4", "산책", new_walk(), "active"),
        ],
    )
}

/// `habit_tables(main)`. 표마다 줄마다 칸 `(class, 글)`.
pub fn habit_tables(main: &str) -> Vec<Vec<Vec<(String, String)>>> {
    let tables = between_all(main, r#"<table class="habits">"#, "</table>");
    tables.iter().map(|t| between_all(t, "<tr>", "</tr>").iter().filter(|r| !r.contains('\n')).map(|r| cells(r)).collect()).collect()
}

/// `<t[hd](?: class="([^"]*)")?(?: title="[^"]*")?>(.*?)</t[hd]>`.
fn cells(row: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = row;
    while let Some(i) = rest.find("<t") {
        rest = &rest[i + 2..];
        let Some(r) = rest.strip_prefix('h').or_else(|| rest.strip_prefix('d')) else { continue };
        let (cls, r) = match r.strip_prefix(r#" class=""#) {
            Some(c) => match c.find('"') {
                Some(e) => (c[..e].to_owned(), &c[e + 1..]),
                None => continue,
            },
            None => (String::new(), r),
        };
        let r = match r.strip_prefix(r#" title=""#) {
            Some(t) => match t.find('"') {
                Some(e) => &t[e + 1..],
                None => continue,
            },
            None => r,
        };
        let Some(r) = r.strip_prefix('>') else { continue };
        let end = [r.find("</th>"), r.find("</td>")].into_iter().flatten().min();
        let Some(end) = end else { continue };
        out.push((cls, r[..end].to_owned()));
        rest = &r[end + 5..];
    }
    out
}

// ---- 글 자르기(`re` 자리) ----

/// `re.search(f"{a}(.*?){b}", s, re.S)[1]`.
pub fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    let j = s[i..].find(b)?;
    Some(&s[i..i + j])
}

/// `re.findall(f"{a}(.*?){b}", s, re.S)`.
pub fn between_all<'a>(s: &'a str, a: &str, b: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find(a) {
        let from = &rest[i + a.len()..];
        let Some(j) = from.find(b) else { break };
        out.push(&from[..j]);
        rest = &from[j + b.len()..];
    }
    out
}

/// `re.sub(f"{a}.*?{b}", "", s, flags=re.S)`. `a` 바로 뒤 글자가 `next` 를 지켜야 지운다.
pub fn cut_all_if(s: &str, a: &str, b: &str, next: impl Fn(Option<char>) -> bool) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(a) {
        let after = &rest[i + a.len()..];
        match after.find(b) {
            Some(j) if next(after.chars().next()) => {
                out.push_str(&rest[..i]);
                rest = &after[j + b.len()..];
            }
            _ => {
                out.push_str(&rest[..i + a.len()]);
                rest = after;
            }
        }
    }
    out + rest
}

pub fn cut_all(s: &str, a: &str, b: &str) -> String {
    cut_all_if(s, a, b, |_| true)
}

/// `[s[m.end():] 의 첫 따옴표까지 for m in re.finditer(prefix + '([^"]*)"', s)]`.
pub fn attr_all<'a>(s: &'a str, prefix: &str) -> Vec<&'a str> {
    between_all(s, prefix, "\"")
}

// ---- 화면 띄우기(`Screen.start`) ----

/// `Screen.start` 의 이름 인자. `status` 기본은 `STATUS`.
pub struct Opts {
    pub status: Value,
    pub tiles: Vec<Value>,
    pub owner: Option<&'static str>,
    pub log: Option<PathBuf>,
    /// `[status] hide_retro_titles`. None 이면 적지 않는다.
    pub hide_retro: Option<Value>,
    /// `auth.token_list()` 의 답(`ENGRAM_TEST_TOKENS`). None 이면 토큰이 없는 것으로 본다.
    pub tokens: Option<Value>,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts { status: status(), tiles: Vec::new(), owner: None, log: None, hide_retro: None, tokens: None }
    }
}

/// 가짜 API(본 길을 `seen` 에 남긴다)와 그 API 를 보는 화면.
pub struct Web {
    pub api: String,
    seen: Arc<Mutex<Vec<String>>>,
    pub screen: Screen,
    _fake: Fake,
    _dir: Tmp,
}

pub fn to_toml(v: &Value) -> Option<toml::Value> {
    Some(match v {
        Value::Null => return None,
        Value::Bool(b) => toml::Value::Boolean(*b),
        Value::Number(n) => n.as_i64().map_or_else(|| toml::Value::Float(n.as_f64().unwrap()), toml::Value::Integer),
        Value::String(s) => toml::Value::String(s.clone()),
        Value::Array(x) => toml::Value::Array(x.iter().filter_map(to_toml).collect()),
        Value::Object(d) => toml::Value::Table(d.iter().filter_map(|(k, x)| Some((k.clone(), to_toml(x)?))).collect()),
    })
}

impl Web {
    pub fn start(routes: Routes) -> Web {
        Web::with(routes, Opts::default())
    }

    pub fn with(routes: Routes, o: Opts) -> Web {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let got = seen.clone();
        let fake = Fake::start(move |req| {
            got.lock().unwrap().push(req.path.clone());
            let (code, v) = routes
                .0
                .get(&req.path)
                .cloned()
                .or_else(|| super::combined_projects(&req.path, |p| routes.0.get(p).cloned()))
                .unwrap_or((400, json!({"error": "bad_request"})));
            Some(Reply::json(code, &v))
        });
        let api = fake.url();
        let raw = json!({"engram_url": api, "engram_allowed_hosts": [MAGICDNS], "status": {"tiles": o.tiles, "hide_retro_titles": o.hide_retro}, "owner_actor": o.owner});
        let Some(toml::Value::Table(raw)) = to_toml(&raw) else { unreachable!() };
        let dir = Tmp::new("board");
        let log = o.log.unwrap_or_else(|| dir.join("stderr"));
        let tokens = dir.join("tokens.json");
        let env: Vec<(&str, &Path)> = match &o.tokens {
            Some(list) => {
                std::fs::write(&tokens, list.to_string()).unwrap();
                vec![("ENGRAM_TEST_TOKENS", tokens.as_path())]
            }
            None => Vec::new(),
        };
        let screen = Screen::start(&raw, Some(&o.status.to_string()), &log, &env);
        Web { api, seen, screen, _fake: fake, _dir: dir }
    }

    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    pub fn clear(&self) {
        self.seen.lock().unwrap().clear();
    }

    pub fn port(&self, local: bool) -> u16 {
        self.screen.port(local)
    }

    /// 날것 응답. `get`, `redirect` 가 이것을 쓴다.
    pub fn send(&self, path: &str, local: bool, method: &str, headers: &[(&str, &str)]) -> http::Resp {
        let port = self.port(local);
        http::raw(port, &super::request(port, method, path, None, headers))
    }

    /// `self.get(path)`. 127.0.0.1 쪽.
    pub fn get(&self, path: &str) -> (u16, String) {
        self.get_on(path, true)
    }

    pub fn get_on(&self, path: &str, local: bool) -> (u16, String) {
        let r = self.send(path, local, "GET", &[]);
        (r.status, String::from_utf8(r.body).unwrap())
    }

    pub fn body(&self, path: &str) -> String {
        self.get(path).1
    }

    /// `body` 에 해시 주소의 CSS·스크립트를 그 자리에 넣은 글(`inlined`). 페이지가 싣는 CSS·스크립트 글을 보는 시험이 쓴다.
    pub fn page(&self, path: &str) -> String {
        super::inlined(&self.body(path))
    }

    /// `main_of(self.get(path)[1])`.
    pub fn main(&self, path: &str) -> String {
        main_of(&self.body(path))
    }

    pub fn redirect(&self, path: &str, local: bool) -> (u16, String) {
        let r = self.send(path, local, "GET", &[]);
        (r.status, r.header("Location").unwrap_or("").to_owned())
    }

    pub fn clock(&self, iso: Option<&str>) {
        self.screen.clock(iso);
    }

    /// 연 기록 파일(`state_dir/opens.tsv`).
    pub fn opens(&self) -> PathBuf {
        self.screen.work.join("state").join("opens.tsv")
    }

    /// 노트 목록 하루 한 줄(`state_dir/notes-days.tsv`). 없으면 빈 글.
    pub fn notes_days(&self) -> String {
        std::fs::read_to_string(self.screen.work.join("state").join("notes-days.tsv")).unwrap_or_default()
    }

    /// 대시보드 하루 한 줄(`state_dir/board-days.tsv`). 없으면 빈 글.
    pub fn board_days(&self) -> String {
        std::fs::read_to_string(self.screen.work.join("state").join("board-days.tsv")).unwrap_or_default()
    }
}

/// `assert_in_order(body, *parts)`. 조각마다 처음 나온 자리가 있고 그 순서가 차례대로다.
#[track_caller]
pub fn in_order(body: &str, parts: &[&str]) {
    let at: Vec<Option<usize>> = parts.iter().map(|p| body.find(p)).collect();
    let missing: Vec<&&str> = parts.iter().zip(&at).filter(|(_, i)| i.is_none()).map(|(p, _)| p).collect();
    assert!(missing.is_empty(), "없는 조각 {missing:?}\n본문: {body}");
    let at: Vec<usize> = at.into_iter().flatten().collect();
    let mut sorted = at.clone();
    sorted.sort_unstable();
    assert_eq!(at, sorted, "순서가 다름 {parts:?}\n본문: {body}");
}

/// 실패 글에 붙일 본문 앞부분.
fn clip(s: &str) -> &str {
    &s[..s.char_indices().nth(20_000).map_or(s.len(), |c| c.0)]
}

/// `assertIn(n, h)`.
#[track_caller]
pub fn has(h: impl AsRef<str>, n: impl AsRef<str>) {
    let (h, n) = (h.as_ref(), n.as_ref());
    assert!(h.contains(n), "없음: {n}\n본문: {}", clip(h));
}

/// `assertNotIn(n, h)`.
#[track_caller]
pub fn hasnt(h: impl AsRef<str>, n: impl AsRef<str>) {
    let (h, n) = (h.as_ref(), n.as_ref());
    assert!(!h.contains(n), "있으면 안 됨: {n}\n본문: {}", clip(h));
}

/// `pages.tile(t, *pages.<f>(d))`. `f` 는 `pages.task_tile` 같은 `--calls` 이름이다.
pub fn shown_tile(c: &mut super::Calls, t: Value, f: &str, d: Value) -> String {
    let r = c.ok(f, json!([d]));
    c.ok("pages.tile", json!([t, r[0], r[1], r[2]])).as_str().unwrap().to_owned()
}

// ---- 파 browser 로 넘긴 시험의 입력. node 에 넘기던 글을 만든다 ----

/// `Markdown.test_task_box_keeps_refresh` 가 node 에 넘기던 하네스. 표준 입력의 스크립트를 돌려 1분 새로 고침 횟수를 찍는다.
pub const BOX_HARNESS: &str = r#"
const src = require("fs").readFileSync(0, "utf8");
const box = {type: "checkbox", value: "on", defaultValue: "", disabled: true, matches: () => false, querySelectorAll: () => []};
let tick = null, gets = 0;
globalThis.document = {hidden: false, addEventListener: () => {}, querySelectorAll: () => [box], querySelector: () => null};
globalThis.addEventListener = () => {};
globalThis.location = {href: "/?at=2026-10-29", pathname: "/"};
globalThis.getSelection = () => "";
globalThis.fetch = async u => { if (!String(u).startsWith("/seen")) gets++; return {ok: false}; };
globalThis.setInterval = (f, ms) => { if (ms === 60000) tick = f; };
Date.now = () => 65000;
eval(src);
(async () => { await tick(); console.log(String(gets)); })();
"#;

/// `Markdown.test_task_box_keeps_refresh` 의 입력. 회고 본문에 체크 상자가 든 일간 대시보드의 스크립트
/// (프로젝트 화면은 노트 본문을 그리지 않는다). 기대: node 가 `0` 으로 끝나고 `1` 을 찍는다.
pub fn box_script() -> String {
    let retro = json!({"id": 81, "title": "회고", "body": "- [ ] 할 일", "tags": ["회고"], "day": AT, "body_cut": false});
    let record = json!({"notes": [retro], "changes": [], "changes_total": 0});
    let w = Web::start(board().set(format!("/day?date={AT}"), record));
    let body = w.body(&format!("/?at={AT}"));
    has(
        main_of(&body),
        format!(r#"<details id="retro-81"><summary>본문</summary><div class="md"><ul><li class="task">{BOX} 할 일</li></ul></div>"#),
    );
    between(&super::inlined(&body), "<script>", "</script>").unwrap().to_owned()
}

/// `Views.test_refresh_waits_for_typing_not_focus` 가 node 에 넘기던 하네스.
pub const REFRESH_HARNESS: &str = r#"
const src = require("fs").readFileSync(0, "utf8");
const on = {}, box = {value: "", defaultValue: "", matches: () => true, querySelectorAll: () => []};
let now = 0, tick = null, gets = 0, sel = "";
const listen = (t, f) => (on[t] ||= []).push(f);
const press = () => (on.keydown || []).forEach(f => f({type: "keydown"}));
const poke = t => (on[t] || []).forEach(f => f({type: t}));
globalThis.document = {hidden: false, activeElement: box, addEventListener: listen,
  querySelectorAll: () => [box], querySelector: () => null};
globalThis.addEventListener = listen;
globalThis.location = {href: "/?view=week", pathname: "/"};
globalThis.getSelection = () => sel;
globalThis.matchMedia = () => ({matches: false});
globalThis.fetch = async u => { if (!String(u).startsWith("/seen")) gets++; return {ok: false}; };
globalThis.setInterval = (f, ms) => { if (ms === 60000) tick = f; };
Date.now = () => now;
eval(src);
const after = async (ms, set) => { now += ms; const before = gets; set && set(); await tick(); return gets - before; };
(async () => {
  const out = {};
  press(); box.value = "찾기표지";
  out.typed = await after(65000);
  press(); box.value = "";
  out.just_emptied = await after(1000);
  out.emptied = await after(64000);
  document.hidden = true;
  out.hidden = await after(65000);
  document.hidden = false; sel = "고른 글";
  out.selected = await after(65000);
  sel = ""; poke("pointerdown");
  out.touched = await after(1000);
  out.touch_over = await after(64000);
  poke("scroll");
  out.scrolled = await after(1000);
  box.matches = () => false; box.value = "보내지 않은 글";
  out.unfocused_text = await after(65000);
  console.log(JSON.stringify(out));
})();
"#;

/// 아무도 건드리지 않는 화면의 새로 고침 횟수를 세는 하네스. 시계를 1분씩 돌리며 `tick` 을 부르고, `setTimeout` 으로 미룬 일은 모아 두었다가 돌린다.
/// 기대: `{"fresh": 4, "idle": 2, "quiet": 0, "wake": [[5100], 1], "back": 3, "hidden": 0, "shown": [[1000], 1]}`.
pub const IDLE_HARNESS: &str = r#"
const src = require("fs").readFileSync(0, "utf8");
const on = {}, box = {value: "", defaultValue: "", matches: () => false, querySelectorAll: () => []}, timers = [];
let now = 0, tick = null, gets = 0;
const listen = (t, f) => (on[t] ||= []).push(f);
const poke = t => (on[t] || []).forEach(f => f({type: t}));
globalThis.document = {hidden: false, activeElement: box, addEventListener: listen,
  querySelectorAll: () => [box], querySelector: () => null};
globalThis.addEventListener = listen;
globalThis.location = {href: "/?view=week", pathname: "/"};
globalThis.getSelection = () => "";
globalThis.matchMedia = () => ({matches: false});
globalThis.fetch = async u => { if (!String(u).startsWith("/seen")) gets++; return {ok: false}; };
globalThis.setInterval = (f, ms) => { if (ms === 60000) tick = f; };
globalThis.setTimeout = (f, ms) => { timers.push([f, ms]); return timers.length; };
Date.now = () => now;
eval(src);
timers.length = 0;
const minutes = async n => { const before = gets; for (let i = 0; i < n; i++) { now += 60000; await tick(); } return gets - before; };
const fire = async () => { const before = gets, ms = timers.map(t => t[1]); for (const [f] of timers.splice(0)) await f(); return [ms, gets - before]; };
(async () => {
  const out = {};
  out.fresh = await minutes(4);
  out.idle = await minutes(10);
  out.quiet = await minutes(3);
  poke("pointerdown"); now += 5100;
  out.wake = await fire();
  out.back = await minutes(3);
  document.hidden = true;
  out.hidden = await minutes(7);
  document.hidden = false; poke("visibilitychange"); now += 1000;
  out.shown = await fire();
  console.log(JSON.stringify(out));
})();
"#;

/// `Views.test_refresh_waits_for_typing_not_focus` 의 입력. 주간 보기의 스크립트. 기대: node 가 `0` 으로 끝나고
/// `{"typed": 0, "just_emptied": 0, "emptied": 1, "hidden": 0, "selected": 0, "touched": 0, "touch_over": 1, "scrolled": 0, "unfocused_text": 0}` 을 찍는다.
pub fn refresh_script() -> String {
    let w = Web::start(board());
    between(&super::inlined(&w.body(&format!("/?view=week&at={AT}"))), "<script>", "</script>").unwrap().to_owned()
}

/// 6쪽짜리 긴 노트(9, 이어 붙여 보이지 않는다)와 2쪽짜리 노트(8, 이어 붙여 보인다). 절 주소가 쪽을 찾아가는 시험이 쓴다.
pub fn long_note_routes() -> Routes {
    let page = |n: i64, parts: i64, body: &str| {
        with(
            &item(9, "긴 강의안", json!({"kind": "note", "status": "active"})),
            json!({"project_id": null, "body": body, "body_parts": parts, "body_part": n, "version": 1}),
        )
    };
    // 쪽은 줄 끝에서 끝난다(이으면 한 글). 화면은 쪽 경계를 줄 머리로 옮겨 보이므로 줄 가운데서 끊긴 견본은 다른 글이 된다.
    // 쪽 끝은 제목이 아니라 글 줄이다(제목만 쪽 끝에 남지 않게 화면이 제목 앞으로 경계를 옮긴다)
    let bodies = ["# 긴 강의안\n[[#뒤 절]]\n## 앞 절\n## 같음\n본문\n", "## 같음\n", "가\n", "## 뒤 절\n", "나\n", "## 끝\n## 🧼 씻기"];
    let mut r = board().set("/links?id=9", no_links()).set("/item?id=9", page(1, 6, bodies[0]));
    for (k, b) in bodies.iter().enumerate() {
        r = r.set(format!("/item?id=9&part={}", k + 1), page(k as i64 + 1, 6, b));
    }
    r.set(
        "/item?id=8",
        with(&said(), json!({"id": 8, "project_id": null, "body": "## 하나\n## 같음\n", "body_parts": 2, "body_part": 1, "version": 1})),
    )
    .set(
        "/item?id=8&part=2",
        with(&said(), json!({"id": 8, "project_id": null, "body": "## 같음", "body_parts": 2, "body_part": 2, "version": 1})),
    )
}
