//! 화면 묶음 「자」(오늘·달력·아이콘·개발·작업판·캔버스·반응형) 시험이 함께 쓰는 것.
//!
//! 가짜 API 와 화면 띄우기(`Site`)와 그 고정 값, 달력·캔버스·작업판·개발 화면 고정 값이다.
//! 끝의 `*_fixture` 는 브라우저 시험(`browser_*.rs`)이 쓰는 값(HTML, CSP, 판 자료)을 Rust 화면으로 만든다.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use engram_testkit::time::Dt;
use engram_testkit::{Tmp, Value, http, json};

use super::{Screen, request, with};

// ---- 가짜 API 와 화면 ----

/// 가짜 API 의 길 → (상태, 본문).
pub type Routes = HashMap<String, (u16, Value)>;

pub fn routes<K: Into<String>>(pairs: impl IntoIterator<Item = (K, Value)>) -> Routes {
    pairs.into_iter().map(|(k, v)| (k.into(), (200, v))).collect()
}

/// `{**r, path: v}`.
pub fn put(mut r: Routes, path: impl Into<String>, v: Value) -> Routes {
    r.insert(path.into(), (200, v));
    r
}

/// `{**r, path: (code, v)}`.
pub fn put_err(mut r: Routes, path: impl Into<String>, code: u16, v: Value) -> Routes {
    r.insert(path.into(), (code, v));
    r
}

/// `/bots` 가 읽는 그날 봇 기록 길.
pub fn bots_api(day: &str) -> String {
    format!("/activity?day={day}&per_actor=1000")
}

/// 봇이 아무것도 남기지 않은 날.
pub fn no_bot_rows() -> Value {
    json!([])
}

/// `{**a, **b}`.
pub fn merge(mut a: Routes, b: Routes) -> Routes {
    a.extend(b);
    a
}

/// `Screen.start` 의 나머지 인자.
pub struct Opts {
    pub api_up: bool,
    pub status: Value,
    pub dev_root: Option<String>,
    /// 글자가 아닌 `dev_root` 를 시험할 때 쓰는 날 값. 있으면 `dev_root` 대신 들어간다.
    pub dev_root_raw: Option<toml::Value>,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts { api_up: true, status: status(), dev_root: None, dev_root_raw: None }
    }
}

/// 가짜 API 와 그것을 읽는 화면. 값이 사라질 때 둘 다 멈춘다.
pub struct Site {
    pub screen: Screen,
    seen: Arc<Mutex<Vec<String>>>,
    _api: Option<Fake>,
    _logs: Tmp,
}

impl Site {
    pub fn start(r: Routes) -> Site {
        Site::with(r, Opts::default())
    }

    /// 없는 길은 400 `bad_request`. `api_up` 이 거짓이면 띄운 API 를 바로 닫아 빈 포트만 준다.
    pub fn with(r: Routes, o: Opts) -> Site {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let api = Fake::start(move |req| {
            log.lock().unwrap().push(req.path.clone());
            let (code, out) = r
                .get(&req.path)
                .cloned()
                .or_else(|| super::combined_projects(&req.path, |p| r.get(p).cloned()))
                .unwrap_or_else(|| (400, json!({"error": "bad_request"})));
            Some(Reply::json(code, &out))
        });
        let url = api.url();
        let api = o.api_up.then_some(api);
        let s = |v: &str| toml::Value::String(v.to_owned());
        let mut st = toml::Table::new();
        st.insert("tiles".into(), toml::Value::Array(Vec::new()));
        if let Some(d) = o.dev_root {
            st.insert("dev_root".into(), s(&d));
        }
        if let Some(raw) = o.dev_root_raw {
            st.insert("dev_root".into(), raw);
        }
        let mut raw = toml::Table::new();
        raw.insert("engram_url".into(), s(&url));
        raw.insert("engram_allowed_hosts".into(), toml::Value::Array(vec![s(MAGICDNS)]));
        raw.insert("status".into(), toml::Value::Table(st));
        let logs = Tmp::new("pages-log");
        let screen = Screen::start(&raw, Some(&o.status.to_string()), &logs.join("stderr"), &[]);
        Site { screen, seen, _api: api, _logs: logs }
    }

    pub fn get(&self, path: &str) -> (u16, String) {
        self.get_with(path, true, "GET", &[])
    }

    /// `(상태, 본문 글)`. `http.client` 가 보내는 머리 그대로다.
    pub fn get_with(&self, path: &str, local: bool, method: &str, headers: &[(&str, &str)]) -> (u16, String) {
        let r = self.send(path, local, method, headers);
        (r.status, r.text())
    }

    pub fn send(&self, path: &str, local: bool, method: &str, headers: &[(&str, &str)]) -> http::Resp {
        let port = self.screen.port(local);
        http::raw(port, &request(port, method, path, None, headers))
    }

    /// 127.0.0.1 쪽 응답 전체.
    pub fn fetch(&self, path: &str) -> http::Resp {
        self.send(path, true, "GET", &[])
    }

    /// `(상태, Location)`.
    pub fn redirect(&self, path: &str, local: bool) -> (u16, String) {
        let r = self.send(path, local, "GET", &[]);
        (r.status, r.header("Location").unwrap_or("").to_owned())
    }

    /// 가짜 API 가 받은 경로들.
    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    pub fn clear_seen(&self) {
        self.seen.lock().unwrap().clear();
    }

    pub fn clock(&self, iso: &str) {
        self.screen.clock(Some(iso));
    }
}

/// 조각이 모두 있고, 처음 나온 자리가 그 순서다.
pub fn assert_in_order(body: &str, parts: &[&str]) {
    let at: Vec<Option<usize>> = parts.iter().map(|p| body.find(p)).collect();
    let missing: Vec<&str> = parts.iter().zip(&at).filter(|(_, i)| i.is_none()).map(|(p, _)| *p).collect();
    assert!(missing.is_empty(), "없음: {missing:?}");
    let at: Vec<usize> = at.into_iter().flatten().collect();
    assert!(at.windows(2).all(|w| w[0] <= w[1]), "순서가 다름: {parts:?} {at:?}");
}

/// `assertIn(part, body)`. 실패해도 긴 본문 대신 찾던 조각만 보인다.
#[track_caller]
pub fn assert_in(body: &str, part: &str) {
    assert!(body.contains(part), "없음: {part}");
}

#[track_caller]
pub fn assert_not_in(body: &str, part: &str) {
    assert!(!body.contains(part), "있으면 안 됨: {part}");
}

/// `re.findall("a(.*?)b", s)`: 앞에서부터 겹치지 않게 잡은 글들. 시험 HTML 은 한 줄이라 `.` 의 줄바꿈 차이는 없다.
pub fn caps<'a>(s: &'a str, a: &str, b: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find(a) {
        let after = &rest[i + a.len()..];
        let Some(j) = after.find(b) else { break };
        out.push(&after[..j]);
        rest = &after[j + b.len()..];
    }
    out
}

/// `re.sub("a.*?b", "", s, flags=re.S)`.
pub fn cut(s: &str, a: &str, b: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(a) {
        let Some(j) = rest[i + a.len()..].find(b) else { break };
        out.push_str(&rest[..i]);
        rest = &rest[i + a.len() + j + b.len()..];
    }
    out + rest
}

/// `pages.icon(name)`. 기대값을 만든다(실행 파일에 묻지 않는다).
pub fn icon(name: &str) -> String {
    format!(r##"<svg class="i" aria-hidden="true"><use href="#i-{name}"/></svg>"##)
}

// ---- 오늘 화면 고정 값(test_statuspage_today) ----

pub const TS: &str = "2026-10-27T08:00:00+09:00";
pub const EVIL: &str = "evil.example";
pub const MAGICDNS: &str = "box.example.ts.net";
pub const INBOX_API: &str = "/project?name=%28%EC%97%86%EC%9D%8C%29";
pub const PAGES: [&str; 4] = ["/", "/tasks", "/project/2", "/status"];
pub const EDITOR_FORM: &str = r#"<form class="editor">"#;
pub const TICK_DONE: &str = r#"<button type="button" class="tick" data-op="done" aria-pressed="false" aria-label="완료"></button>"#;
pub const TICK_REOPEN: &str = r#"<button type="button" class="tick" data-op="reopen" aria-pressed="true" aria-label="다시 열기"></button>"#;

/// `datetime.now(KST).date().isoformat()`.
pub fn now_day() -> String {
    Dt::now_kst().fmt("%Y-%m-%d")
}

/// `/tasks` 가 읽는 길: 보는 기기의 오늘(쿠키가 없으면 서울) 하루. API `/today` 는 읽지 않는다.
pub fn today_api() -> String {
    format!("/day?date={}", now_day())
}

/// tailnet 대역의 한 주소(`ip_network("100.64.0.0/10")[1]`). 주소를 글로 적지 않는다(공개 저장소 경계 검사).
pub fn tailnet_ip() -> String {
    std::net::Ipv4Addr::from(u32::from(std::net::Ipv4Addr::new(100, 64, 0, 0)) + 1).to_string()
}

/// 프로젝트 페이지의 할 일 추가 칸.
pub fn project_add() -> String {
    format!(
        r#"<form class="add fields" data-day="" data-today="{}" data-names="[&quot;engram&quot;, &quot;가계 부&quot;]" data-pid="2" data-pname="가계 부">"#,
        now_day()
    )
}

/// `item(id, title, kind="task", project="engram", status="todo", day="2026-10-27", **extra)`. `over` 가 바꾸거나 덧붙인다.
pub fn item(id: i64, title: &str, over: Value) -> Value {
    let base = json!({"id": id, "kind": "task", "document_id": 1, "title": title, "body": "", "project": "engram", "tags": [],
        "version": 1, "created_by": "mybot", "received_at": TS, "occurred_at": TS, "status": "todo",
        "day": "2026-10-27", "starts_at": null, "ends_at": null});
    with(&base, over)
}

/// `task(id, title, project, no, **kw)`.
pub fn task(id: i64, title: &str, project: Value, no: i64, kw: Value) -> Value {
    with(&item(id, title, json!({"project": project, "no": no, "blocked": false, "overdue": false})), kw)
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
    let (d, o) = (done(), open());
    json!({"date": "2026-10-27", "done": [d], "open": o, "tasks": [o[0], o[1], d, o[2], o[3]],
           "notes": [said(), bot_note()],
           "events": [item(30, "치과", json!({"kind": "event", "status": "active", "starts_at": "15:00:00", "ends_at": null}))],
           "changes": changes(), "changes_total": 57, "undated": 3,
           "journal": {"done": [d], "said": [said()], "open": o}})
}

pub fn past() -> Value {
    with(
        &today(),
        json!({"date": "2026-10-26", "done": [], "tasks": open(), "notes": [], "events": [], "changes": [],
        "changes_total": 0, "journal": {"done": [], "said": [], "open": open()}}),
    )
}

pub fn head(id: i64, name: &str) -> Value {
    json!({"id": id, "name": name, "subkind": "project", "type": null, "status": "진행중", "stage": "진행중", "due": null,
           "summary": "", "props": {}, "version": 1, "aliases": [], "parent": null, "children": []})
}

/// `page(id, name, **tasks)`.
pub fn page(id: i64, name: &str, tasks: Value) -> Value {
    let base = json!({"project": head(id, name), "notes": [], "journal": [], "links": {"out": [], "in": []},
                      "todo": [], "blocked": [], "done": [], "cancelled": []});
    with(&base, tasks)
}

/// `listed_row(id, name, **counts)`.
pub fn listed_row(id: Value, name: &str, counts: Value) -> Value {
    let base = json!({"id": id, "name": name, "subkind": "project", "type": null, "status": "진행중", "stage": "진행중", "due": null,
                      "todo": 0, "blocked": 0, "done": 0, "cancelled": 0});
    with(&base, counts)
}

pub fn no_notes() -> Value {
    json!({"total": 0, "tags": [], "items": []})
}

pub fn empty_inbox() -> Value {
    json!({"project": null, "todo": [], "blocked": [], "done": [], "cancelled": [], "done_total": 0, "cancelled_total": 0})
}

/// `period(lo, hi=None, today=None)`. 덧붙일 것은 `with` 로.
pub fn period(lo: &str, hi: Option<&str>, today: Option<&str>) -> Value {
    json!({"from": lo, "to": hi.unwrap_or(lo), "today": today.unwrap_or(lo), "tasks": [], "undated": [], "undated_total": 0, "events": [],
           "notes": [], "notes_total": 0, "note_tags": []})
}

pub fn now_period() -> String {
    let d = now_day();
    format!("/period?from={d}&to={d}")
}

pub fn project() -> Value {
    page(
        2,
        "가계 부",
        json!({
        "todo": [item(7, "가계부", json!({"project": "가계 부"})), item(8, "영수증", json!({"project": "가계 부", "day": null}))],
        "done": [item(9, "끝", json!({"project": "가계 부", "status": "done"}))]}),
    )
}

fn subkinds() -> Routes {
    routes(["client", "repo", "area"].map(|k| (format!("/projects?subkind={k}"), json!([]))))
}

pub fn full() -> Routes {
    let nd = now_day();
    let rows = json!([
        listed_row(json!(1), "engram", json!({"todo": 1, "blocked": 1, "done": 1})),
        listed_row(json!(2), "가계 부", json!({"todo": 2, "done": 1}))
    ]);
    let r = routes([
        (today_api(), today()),
        ("/day?date=2026-10-27".to_owned(), today()),
        ("/day?date=2026-10-26".to_owned(), past()),
        ("/days".to_owned(), json!([nd, "2026-10-26"])),
        ("/projects".to_owned(), rows.clone()),
        ("/projects?all=1".to_owned(), rows),
        ("/project?id=2".to_owned(), project()),
        ("/changes?id=2&limit=20".to_owned(), json!([])),
        ("/resolve?name=%EA%B0%80%EA%B3%84+%EB%B6%80".to_owned(), head(2, "가계 부")),
        ("/items?kind=note&limit=5&who=mine".to_owned(), no_notes()),
        ("/triage?limit=20".to_owned(), json!([])),
        ("/activity?days=7&per_actor=3".to_owned(), json!([])),
        (now_period(), period(&nd, None, None)),
        (INBOX_API.to_owned(), empty_inbox()),
    ]);
    let days = routes(["2026-10-26", "2026-10-27"].map(|d| (format!("/period?from={d}&to={d}"), period(d, None, Some(&nd)))));
    merge(merge(r, subkinds()), days)
}

pub fn empty_day() -> Value {
    json!({"date": "2026-10-27", "done": [], "open": [], "tasks": [], "notes": [], "events": [], "changes": [],
           "changes_total": 0, "undated": 0, "journal": {"done": [], "said": [], "open": []}})
}

pub fn empty() -> Routes {
    let nd = now_day();
    let r = routes([
        (today_api(), empty_day()),
        ("/day?date=2026-10-26".to_owned(), with(&empty_day(), json!({"date": "2026-10-26"}))),
        ("/days".to_owned(), json!([])),
        ("/projects".to_owned(), json!([])),
        ("/projects?all=1".to_owned(), json!([])),
        ("/project?id=1".to_owned(), page(1, "engram", json!({}))),
        ("/changes?id=1&limit=20".to_owned(), json!([])),
        ("/items?kind=note&limit=5&who=mine".to_owned(), no_notes()),
        ("/triage?limit=20".to_owned(), json!([])),
        ("/activity?days=7&per_actor=3".to_owned(), json!([])),
        (now_period(), period(&nd, None, None)),
        (INBOX_API.to_owned(), empty_inbox()),
        ("/period?from=2026-10-26&to=2026-10-26".to_owned(), period("2026-10-26", None, Some(&nd))),
    ]);
    merge(r, subkinds())
}

pub fn status() -> Value {
    json!({"overall": "정상", "postgres": true, "engram": "up", "engram_writable": true, "alert": false, "halted": false,
           "notice": false, "backup_at": "2026-10-27T21:00:00+09:00", "backup_stale": false, "drive_at": null,
           "restore_check": {"ok": true, "finished_at_kst": "2026-10-27T03:00:00+09:00"}, "restore_running": false})
}

// ---- 달력 고정 값(test_statuspage_calendar) ----

pub const CAL_NOW: &str = "2026-11-02T12:00:00+09:00";
pub const NOV: &str = "/period?from=2026-10-26&to=2026-12-06";
pub const DEC: &str = "/period?from=2026-11-30&to=2027-01-10";
pub const JAN: &str = "/period?from=2026-12-28&to=2027-02-07";
pub const DOCS: [&str; 4] = ["/events", "/events?m=2026-12", "/events?m=2026-11&d=2026-11-05", "/events?m=2026-11&d=2026-11-05&e=3"];

pub fn ev(id: i64, title: &str, day: &str, starts_at: Option<&str>, ends_at: Option<&str>) -> Value {
    json!({"id": id, "title": title, "day": day, "starts_at": starts_at, "ends_at": ends_at})
}

pub fn events() -> Vec<Value> {
    vec![
        ev(1, "주간 회의", "2026-11-02", Some("10:00:00"), Some("11:00:00")),
        ev(7, "병원 예약", "2026-11-03", Some("14:00:00"), None),
        ev(2, "휴가", "2026-11-05", None, None),
        ev(3, "치과", "2026-11-05", Some("09:00:00"), None),
        ev(4, "점심 약속", "2026-11-05", Some("12:30:00"), Some("13:30:00")),
        ev(5, "저녁 모임", "2026-11-05", Some("18:00:00"), None),
        ev(6, "지난달 끝 일정", "2026-10-28", Some("15:00:00"), None),
    ]
}

fn new_year() -> Vec<Value> {
    vec![ev(9, "새해 일정", "2027-01-03", None, None)]
}

fn span(lo: &str, hi: &str) -> Value {
    let mut all = events();
    all.push(ev(8, "연말 약속", "2026-12-20", Some("19:00:00"), None));
    all.extend(new_year());
    let inside: Vec<Value> = all.into_iter().filter(|e| (lo..=hi).contains(&e["day"].as_str().unwrap())).collect();
    with(&period(lo, Some(hi), None), json!({"events": inside}))
}

pub fn calendar_routes() -> Routes {
    let r = routes([
        (NOV.to_owned(), with(&period("2026-10-26", Some("2026-12-06"), None), json!({"events": events()}))),
        (DEC.to_owned(), period("2026-11-30", Some("2027-01-10"), None)),
        (JAN.to_owned(), with(&period("2026-12-28", Some("2027-02-07"), None), json!({"events": new_year()}))),
        ("/period?from=2026-12-01&to=2027-01-11".to_owned(), period("2026-12-01", Some("2027-01-11"), None)),
        ("/period?from=2026-12-24&to=2027-02-03".to_owned(), period("2026-12-24", Some("2027-02-03"), None)),
    ]);
    let spans = [
        ("2026-11-02", "2026-12-13"),
        ("2026-11-05", "2026-12-16"),
        ("2026-11-29", "2027-01-09"),
        ("2027-01-01", "2027-02-11"),
        ("2027-02-01", "2027-03-14"),
    ];
    merge(r, routes(spans.map(|(lo, hi)| (format!("/period?from={lo}&to={hi}"), span(lo, hi)))))
}

// ---- 주간 보기와 달력에서 바로 고치기 고정 값 ----

/// 11월 첫 주(11/2~11/8)의 주간 보기와 그 앞뒤 주, 일정 3 을 펼친 화면(달·주). 일정 3 은 /item 으로 판(4)까지 읽힌다.
pub const WEEK_DOCS: [&str; 5] = [
    "/events?w=2026-11-02",
    "/events?w=2026-10-26",
    "/events?w=2026-11-09",
    "/events?w=2026-11-02&d=2026-11-05&e=3",
    "/events?m=2026-11&d=2026-11-05&e=3",
];

/// 달력 일정에 12:00~13:00 「겹치는 회의」(점심 약속 12:30~13:30 과 겹친다)를 더한 것.
pub fn week_events() -> Vec<Value> {
    let mut all = events();
    all.push(ev(10, "겹치는 회의", "2026-11-05", Some("12:00:00"), Some("13:00:00")));
    all
}

/// /item 이 주는 일정 하나(달력에서 바로 고칠 때 읽는다).
pub fn event_item(id: i64, title: &str, day: &str, starts_at: Option<&str>, over: Value) -> Value {
    with(
        &json!({"id": id, "kind": "event", "title": title, "day": day, "end_day": null, "starts_at": starts_at, "ends_at": null,
                "status": "active", "version": 4, "body": "", "body_part": 1, "body_parts": 1, "tags": [], "repeat": null}),
        over,
    )
}

pub fn week_routes() -> Routes {
    let inside = |lo: &str, hi: &str| -> Value {
        let rows: Vec<Value> = week_events().into_iter().filter(|e| (lo..=hi).contains(&e["day"].as_str().unwrap())).collect();
        with(&period(lo, Some(hi), None), json!({"events": rows}))
    };
    let spans = [
        ("2026-11-02", "2026-11-08"),
        ("2026-10-26", "2026-11-01"),
        ("2026-11-09", "2026-11-15"),
        ("2026-10-26", "2026-12-06"),
        ("2026-11-02", "2026-12-13"),
        ("2026-11-05", "2026-12-16"),
        ("2026-11-09", "2026-12-20"),
        ("2026-11-04", "2026-11-06"),
        ("2026-11-04", "2026-12-15"),
        ("2026-11-01", "2026-11-03"),
        ("2026-11-07", "2026-11-09"),
        ("2026-11-07", "2026-12-18"),
    ];
    let mut r = merge(calendar_routes(), routes(spans.map(|(lo, hi)| (format!("/period?from={lo}&to={hi}"), inside(lo, hi)))));
    r.extend(routes([
        ("/item?id=3", event_item(3, "치과", "2026-11-05", Some("09:00:00"), json!({}))),
        ("/links?id=3", json!({"out": [], "in": []})),
    ]));
    r
}

/// 달력 시계(`CAL_NOW`)로 그린 `WEEK_DOCS` 의 `{경로: HTML}`.
pub fn week_fixture() -> Value {
    let site = Site::start(week_routes());
    site.clock(CAL_NOW);
    let mut out = serde_json::Map::new();
    for path in WEEK_DOCS {
        let (code, body) = site.get(path);
        assert_eq!(code, 200, "{path}");
        out.insert(path.to_owned(), Value::String(body));
    }
    Value::Object(out)
}

// ---- 캔버스 고정 값(test_canvas_page) ----

pub const CANVAS_LOGS: &str = "/items?kind=note&tag=%EC%9E%91%EC%97%85%EC%9D%BC%EC%A7%80&limit=200";
pub const FOUND_API: &str = "/items?kind=all&q=%EC%B0%BE%EC%9D%84&limit=30";

/// `root(id, name, subkind="project", stage="진행중", open=0, notes=0, done=0, more=0, parent=None)`.
pub fn root(id: i64, name: &str, over: Value) -> Value {
    with(
        &json!({"id": id, "name": name, "subkind": "project", "stage": "진행중", "due": null, "open": 0, "notes": 0, "done": 0, "more": 0, "parent": null}),
        over,
    )
}

pub fn kid(id: i64, name: &str, link: i64, over: Value) -> Value {
    with(&root(id, name, over), json!({"parent_link": link}))
}

/// `card(id, kind, title, project_id, status="todo", tags=(), version=1, day=None)`.
pub fn card(id: i64, kind: &str, title: &str, project_id: i64, over: Value) -> Value {
    with(
        &json!({"id": id, "kind": kind, "title": title, "status": "todo", "day": null, "tags": [], "version": 1, "project_id": project_id}),
        over,
    )
}

pub fn place(id: Value, name: &str, subkind: Value, over: Value) -> Value {
    with(&json!({"id": id, "name": name, "subkind": subkind, "stage": "진행중", "todo": 0, "blocked": 0, "done": 0, "cancelled": 0}), over)
}

pub fn project_board() -> Value {
    json!({"root": root(10, "시험 스튜디오", json!({"open": 2, "notes": 1, "done": 1, "parent": {"id": 20, "name": "큰 영역"}})),
           "children": [],
           "cards": [card(21, "task", "남은 할 일", 10, json!({"version": 3, "day": "2026-11-09"})), card(25, "task", "두 번째 남은 일", 10, json!({})),
                     card(22, "note", "오류 안내 </script><b>", 10, json!({"tags": ["작업일지"], "status": "active"})),
                     card(20, "task", "끝낸 오류", 10, json!({"status": "done"}))],
           "links": [{"id": 1, "from": 22, "to": 20, "kind": "mention", "label": "본문 언급"}, {"id": 2, "from": 25, "to": 21, "kind": "related", "label": "관련"},
                     {"id": 3, "from": 25, "to": 22, "kind": "source", "label": "출처"}]})
}

/// 흐름 보기의 「연관된 완료」 시험 판. 61 이 62(판에 있는 끝낸 일)와 99(작업판 밖의 오래된 끝낸 일)를 본문에서 언급한다.
pub fn kin_board() -> Value {
    json!({"root": root(32, "관계 판", json!({})), "children": [],
           "cards": [card(61, "task", "이어 하는 일", 32, json!({})), card(99, "task", "오래전 끝낸 일", 32, json!({"status": "done"}))],
           "links": [{"id": 5, "from": 61, "to": 62, "kind": "mention", "label": "본문 언급"}, {"id": 6, "from": 61, "to": 99, "kind": "mention", "label": "본문 언급"},
                     {"id": 7, "from": 61, "to": 60, "kind": "related", "label": "관련"}]})
}

/// 화이트보드 시험 판(30): 위 생각 공간 + 줄. 31 은 움직이는 거래처, 32 는 조용한 거래처.
/// 302 는 사람이 놓은 할 일, 303 은 판 밖에서 들어온 할 일, 304 는 8일 전에 끝낸 일, 305 는 어제 끝낸 일, 306 은 손주(39)의 일.
pub fn whiteboard_board() -> Value {
    let ago = |days: i64| Dt::now_kst().days(-days).fmt("%Y-%m-%dT%H:%M:%S+09:00");
    json!({"root": root(30, "화이트 영역", json!({"subkind": "area"})), "spots": {"c302": [300, 60]},
           // 판에서 그은 선이 접힌 카드(304)로 간다
           "links": [{"id": 1, "from": 302, "to": 304, "kind": "related", "label": "관련", "props": {"via": "canvas"}}],
           "children": [with(&kid(31, "바쁜 거래처", 9, json!({"open": 3})), json!({"active": true})),
                        with(&kid(32, "조용한 거래처", 10, json!({"notes": 1})), json!({"active": false}))],
           // 308 은 판 밖에서 방금 들어온 할 일. 서버는 날짜 없는 새 일을 앞에 줄 수 있다
           "cards": [card(308, "task", "방금 들어온 일", 31, json!({})), card(301, "note", "생각 메모", 30, json!({"tags": ["메모"], "status": "active"})),
                     card(302, "task", "놓은 할 일", 31, json!({})), card(303, "task", "새 할 일", 31, json!({})),
                     card(304, "task", "오래 끝낸 일", 31, json!({"status": "done", "done_at": ago(8)})),
                     card(305, "task", "방금 끝낸 일", 31, json!({"status": "done", "done_at": ago(1)})),
                     card(306, "task", "손주 일", 31, json!({"lives": 39, "lives_name": "손주 거래처"})),
                     card(307, "note", "조용한 메모", 32, json!({"tags": ["메모"], "status": "active"}))]})
}

pub fn facing_board() -> Value {
    let note = |id, t| card(id, "note", t, 14, json!({"tags": ["메모"], "status": "active"}));
    json!({"root": root(14, "마주 보기", json!({"open": 3, "notes": 3})), "children": [],
           "cards": [card(141, "task", "첫째 일", 14, json!({})), card(142, "task", "둘째 일", 14, json!({})), card(143, "task", "셋째 일", 14, json!({})),
                     note(144, "첫째 노트"), note(145, "둘째 노트"), note(146, "셋째 노트")],
           "links": []})
}

pub const LONG: &str = "이름이 아주 길어서 구역 제목 줄을 넘치는 경우의 프로젝트";

pub fn area_board() -> Value {
    json!({"root": root(20, "큰 영역", json!({"subkind": "area", "open": 1})),
           "children": [kid(30, "첫째 프로젝트", 7, json!({"open": 2, "more": 1, "due": "2026-12-31"})), kid(31, LONG, 8, json!({"notes": 1}))],
           "cards": [with(&card(40, "task", "영역에 붙은 일", 20, json!({})), json!({"lives": null, "area_link": 9})),
                     card(41, "task", "첫째의 일", 30, json!({"status": "blocked"})), card(42, "task", "첫째의 다른 일", 30, json!({"day": "2020-01-01"})),
                     card(43, "note", "둘째의 노트", 31, json!({"tags": ["메모"], "status": "active"}))],
           "links": []})
}

/// `random.Random(seed)`: MT19937. `sample` 이 같은 씨앗에서 같은 연결을 고르게 한다.
struct Mt {
    s: [u32; 624],
    i: usize,
}

impl Mt {
    /// 정수 씨앗은 `init_by_array([seed])` 다.
    fn new(seed: u32) -> Mt {
        let mut mt = [0u32; 624];
        mt[0] = 19_650_218;
        for i in 1..624 {
            mt[i] = 1_812_433_253u32.wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        let mut i = 1;
        for _ in 0..624 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_664_525)).wrapping_add(seed);
            i += 1;
            if i >= 624 {
                mt[0] = mt[623];
                i = 1;
            }
        }
        for _ in 0..623 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_566_083_941)).wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                mt[0] = mt[623];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
        Mt { s: mt, i: 624 }
    }

    fn next(&mut self) -> u32 {
        if self.i >= 624 {
            for k in 0..624 {
                let y = (self.s[k] & 0x8000_0000) | (self.s[(k + 1) % 624] & 0x7fff_ffff);
                self.s[k] = self.s[(k + 397) % 624] ^ (y >> 1) ^ if y & 1 == 1 { 0x9908_b0df } else { 0 };
            }
            self.i = 0;
        }
        let mut y = self.s[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// `_randbelow(n)`: `getrandbits(n.bit_length())` 를 n 아래가 나올 때까지.
    fn below(&mut self, n: usize) -> usize {
        let k = usize::BITS - n.leading_zeros();
        loop {
            let r = (self.next() >> (32 - k)) as usize;
            if r < n {
                return r;
            }
        }
    }

    /// `sample(population, k)`.
    fn sample<T: Clone>(&mut self, pop: &[T], k: usize) -> Vec<T> {
        let n = pop.len();
        let mut setsize = 21;
        if k > 5 {
            let mut p = 1;
            while p < k * 3 {
                p *= 4;
            }
            setsize += p; // 4 ** ceil(log(k * 3, 4))
        }
        if n <= setsize {
            let mut pool = pop.to_vec();
            return (0..k)
                .map(|i| {
                    let j = self.below(n - i);
                    let got = pool[j].clone();
                    pool[j] = pool[n - i - 1].clone();
                    got
                })
                .collect();
        }
        let mut picked = std::collections::HashSet::new();
        (0..k)
            .map(|_| {
                let mut j = self.below(n);
                while !picked.insert(j) {
                    j = self.below(n);
                }
                pop[j].clone()
            })
            .collect()
    }
}

/// `tangled(id, seed, kids, each, links)`: 구역 여러 개에 연결을 뿌린 판. 씨앗이 같으면 같은 판이다.
pub fn tangled(id: i64, seed: u32, kids: i64, each: i64, links: usize) -> Value {
    let homes: Vec<i64> = (id..=id + kids).collect();
    let cards: Vec<Value> = (0..homes.len() as i64 * each)
        .map(|k| card(id * 100 + k, "task", &format!("일 {k}"), homes[(k as usize) % homes.len()], json!({})))
        .collect();
    let ends: Vec<i64> = cards.iter().map(|c| c["id"].as_i64().unwrap()).chain(homes[1..].iter().copied()).collect();
    let all: Vec<(i64, i64)> = ends.iter().flat_map(|&a| ends.iter().filter(move |&&b| a < b).map(move |&b| (a, b))).collect();
    let pairs = Mt::new(seed).sample(&all, links);
    json!({"root": root(id, &format!("엉킨 판 {seed}"), json!({"open": each})),
           "children": homes[1..].iter().map(|&h| kid(h, &format!("묶인 곳 {h}"), 900 + h, json!({"open": each}))).collect::<Vec<_>>(),
           "cards": cards,
           "links": pairs.iter().enumerate().map(|(k, (a, b))| json!({"id": k + 1, "from": a, "to": b, "kind": "related", "label": "관련", "props": {"via": "canvas"}})).collect::<Vec<_>>()})
}

pub fn tangles() -> Vec<(i64, Value)> {
    vec![(12, tangled(12, 1, 3, 4, 12)), (120, tangled(120, 2, 5, 6, 30)), (200, tangled(200, 3, 8, 14, 60))]
}

pub fn found() -> Value {
    json!([{"id": 80, "kind": "task", "title": "찾은 일", "day": null, "status": "todo", "tags": [], "excerpt": ""}])
}

pub fn canvas_item() -> Value {
    json!({"id": 22, "kind": "note", "title": "오류 안내", "body": "본문 첫 줄\n둘째 줄", "version": 4, "tags": ["작업일지"], "project_id": 10,
           "project": "시험 스튜디오", "status": "active", "day": "2026-11-03", "body_parts": 1})
}

/// 캔버스 시험의 `ROUTES`.
pub fn canvas_routes() -> Routes {
    let pl = |id: Value, name, sub: Value, over| place(id, name, sub, over);
    let active = json!([
        pl(json!(10), "시험 스튜디오", json!("project"), json!({"todo": 2, "done": 1})),
        pl(json!(11), "빈 프로젝트", json!("project"), json!({"stage": "계획중"})),
        pl(Value::Null, "인박스", Value::Null, json!({}))
    ]);
    let mut all = active.as_array().unwrap().clone();
    all.push(pl(json!(70), "지난 강의", json!("project"), json!({"stage": "보관"})));
    let inbox = json!({"project": null, "todo": [{"id": 50, "kind": "task", "title": "인박스 할 일", "day": "2026-11-09", "version": 2},
                                                {"id": 51, "kind": "task", "title": "두 번째 할 일", "day": null, "version": 1}],
                       "blocked": [], "done": [], "cancelled": [], "done_total": 36, "cancelled_total": 17});
    let logs = json!({"tags": [], "total": 2, "items": [{"id": 60, "title": "안 붙은 작업일지", "day": "2026-11-02", "tags": ["작업일지"], "project": null},
                                                         {"id": 61, "title": "붙은 작업일지", "day": "2026-11-02", "tags": ["작업일지"], "project": "시험 스튜디오"}]});
    let r = routes([
        ("/board?id=10".to_owned(), project_board()),
        ("/board?id=20".to_owned(), area_board()),
        ("/board?id=14".to_owned(), facing_board()),
        (INBOX_API.to_owned(), inbox),
        (CANVAS_LOGS.to_owned(), logs),
        ("/projects".to_owned(), active),
        (
            "/projects?subkind=client".to_owned(),
            json!([
                pl(json!(74), "거래처 나", json!("client"), json!({})),
                pl(json!(71), "거래처 가", json!("client"), json!({"todo": 1}))
            ]),
        ),
        ("/projects?subkind=repo".to_owned(), json!([pl(json!(72), "엔진 저장소", json!("repo"), json!({}))])),
        ("/projects?subkind=area".to_owned(), json!([pl(json!(20), "큰 영역", json!("area"), json!({"todo": 1}))])),
        ("/projects?all=1".to_owned(), Value::Array(all)),
        ("/projects?subkind=client&all=1".to_owned(), json!([pl(json!(71), "거래처 가", json!("client"), json!({}))])),
        ("/projects?subkind=repo&all=1".to_owned(), json!([pl(json!(72), "엔진 저장소", json!("repo"), json!({}))])),
        ("/projects?subkind=area&all=1".to_owned(), json!([pl(json!(20), "큰 영역", json!("area"), json!({}))])),
        (FOUND_API.to_owned(), found()),
        ("/item?id=22".to_owned(), canvas_item()),
    ]);
    let r = merge(r, routes(tangles().into_iter().map(|(k, v)| (format!("/board?id={k}"), v))));
    let r = put(r, "/board?id=30", whiteboard_board());
    put_err(r, "/board?id=999", 404, json!({"error": "not_found"}))
}

/// 캔버스 페이지에 실린 자료(`<script type="application/json" id="cvdata">`).
/// 개발 보드 페이지에 실린 자료(`dbdata`).
pub fn dev_boot(body: &str) -> Value {
    let raw = caps(body, r#"<script type="application/json" id="dbdata">"#, "</script>");
    serde_json::from_str(raw.first().expect("dbdata 가 없음")).unwrap()
}

pub fn boot(body: &str) -> Value {
    let raw = caps(body, r#"<script type="application/json" id="cvdata">"#, "</script>");
    serde_json::from_str(raw.first().expect("cvdata 가 없음")).unwrap()
}

// ---- 작업판 고정 값(test_work_page) ----

/// `row(id, title, stage="ready", deps=(), status=None, **kw)`. `deps`, `status` 도 `over` 로.
pub fn row(id: i64, title: &str, stage: &str, over: Value) -> Value {
    let status = if ["done", "cancelled", "blocked"].contains(&stage) { stage } else { "todo" };
    let base = json!({"id": id, "title": title, "status": status, "stage": stage, "version": 2, "day": null,
        "project_id": 10, "project": "시험 스튜디오", "assignee": null, "session": null, "until": null, "live": false,
        "props": {}, "deps": [], "waiting": [], "last_note": null});
    with(&base, over)
}

/// 지금부터 95분 뒤(UTC). `(datetime.now(timezone.utc) + timedelta(minutes=95)).isoformat()`.
pub fn soon() -> String {
    Dt(Dt::now_kst().0 - 9 * 3600 + 95 * 60).fmt("%Y-%m-%dT%H:%M:%S+00:00")
}

pub fn chain() -> Value {
    json!({"items": [row(1, "앞 일", "done", json!({"assignee": "mybot"})), row(2, "가운데 일", "doing", json!({"deps": [1], "assignee": "mybot", "live": true})),
                     row(3, "뒷 일", "waiting", json!({"deps": [2], "waiting": [2]})), row(4, "선후 없는 일", "ready", json!({}))], "outside": [], "more": 0})
}

/// `BOARDS`: `/work?id=<열쇠>` 의 답.
pub fn boards() -> Vec<(&'static str, Value)> {
    let soon = soon();
    let cycle = json!({"items": [row(5, "서로 먼저 가", "ready", json!({"deps": [6]})), row(6, "서로 먼저 나", "ready", json!({"deps": [5]}))], "outside": [], "more": 0});
    let outside = json!({"items": [row(7, "밖을 기다리는 일", "waiting", json!({"deps": [8, 9], "waiting": [8]}))],
                         "outside": [{"id": 8, "title": "다른 프로젝트의 일", "status": "todo"}, {"id": 9, "title": "끝난 밖의 일", "status": "done"}], "more": 0});
    let shown = json!({"items": [row(11, "진행 일", "doing", json!({"assignee": "codex", "live": true, "until": soon})),
                                 row(12, "만료 일", "expired", json!({"deps": [11], "assignee": "mybot", "until": "2026-01-01T00:00:00+09:00"})),
                                 row(13, "검토 일", "review", json!({"deps": [12], "assignee": "mybot", "props": {"pr": "https://example.test/pull/7"}})),
                                 row(14, "지정 일", "ready", json!({"deps": [13], "props": {"for": "devbot"}}))], "outside": [], "more": 12});
    let lone = json!({"items": [row(21, "혼자 일", "ready", json!({})), row(22, "끝난 일", "done", json!({}))], "outside": [], "more": 0});
    let many: Vec<Value> = (0..300)
        .map(|i| row(1000 + i, &format!("많은 일 {i}"), "ready", json!({"deps": if i % 3 != 0 { vec![1000 + i - 1] } else { vec![] }})))
        .collect();
    let many = json!({"items": many, "outside": [], "more": 40});
    // 흐름 칸 시험: A(41) ← B(42) ← C(43), D(44) ← E(45), F(46) 홀로, 판 밖 X(48) ← G(47)
    let flow = json!({"items": [row(41, "A", "done", json!({})), row(42, "B", "doing", json!({"deps": [41], "assignee": "codex", "live": true, "until": soon})),
                                row(43, "C", "waiting", json!({"deps": [42], "waiting": [42]})), row(44, "D", "ready", json!({})),
                                row(45, "E", "waiting", json!({"deps": [44], "waiting": [44]})), row(46, "F", "ready", json!({})),
                                row(47, "G", "waiting", json!({"deps": [48], "waiting": [48]}))],
                      "outside": [{"id": 48, "title": "X", "status": "todo"}], "more": 0});
    // 영역 판: 주인(10)과 하위 프로젝트 둘(40 가, 41 나)
    let lanes = json!({"items": [row(51, "주인 일", "doing", json!({"live": true, "until": soon, "assignee": "codex"})),
                                 row(52, "가 일", "waiting", json!({"deps": [51], "waiting": [51], "project_id": 40, "project": "가"})),
                                 row(53, "나 일", "doing", json!({"live": true, "until": soon, "assignee": "codex", "project_id": 41, "project": "나"}))],
                       "outside": [], "more": 0});
    // 연관된 완료: 61 의 선행 60, 본문 언급으로 이은 끝낸 일 62(판에 있음)와 99(판 밖)
    let kin = json!({"items": [row(61, "이어 하는 일", "waiting", json!({"deps": [63], "waiting": [63]})), row(63, "앞선 일", "ready", json!({"deps": [60, 70]})),
                               row(60, "맨 앞 끝낸 일", "done", json!({})), row(62, "언급한 끝낸 일", "done", json!({}))],
                     "outside": [{"id": 70, "title": "다른 프로젝트 끝낸 일", "status": "done"}], "more": 0});
    vec![
        ("10", chain()),
        ("14", cycle),
        ("20", outside),
        ("11", shown),
        ("12", lone),
        ("120", many),
        ("30", flow),
        ("31", lanes),
        ("32", kin),
    ]
}

/// 작업판 시험의 `WORK_ROUTES`.
pub fn work_routes() -> Routes {
    let r = put(canvas_routes(), bots_api(&now_day()), no_bot_rows());
    let b10 = r["/board?id=10"].1.clone();
    let r = merge(r, routes(boards().into_iter().map(|(k, v)| (format!("/work?id={k}"), v))));
    let r = put(put(r, "/board?id=11", b10.clone()), "/board?id=12", b10.clone());
    let r = put(put(r, "/board?id=30", b10.clone()), "/board?id=31", b10);
    put(r, "/board?id=32", kin_board())
}

/// `/work/now` 의 답(`NOW`).
pub fn work_now() -> Value {
    let soon = soon();
    json!({"now": [row(31, "돌고 있는 일", "doing", json!({"assignee": "codex", "live": true, "until": soon, "project": "큰 일"}))],
           "check": [row(32, "막힌 일", "blocked", json!({"assignee": "mybot", "props": {"blocked_on": "키가 없다"}})),
                     row(33, "검토 일", "review", json!({"assignee": "mybot", "props": {"pr": "https://example.test/pull/9"}})),
                     row(34, "만료 일", "expired", json!({"assignee": "codex"})), row(35, "증거 없는 일", "done", json!({"assignee": "mybot"}))]})
}

// ---- 개발 화면 고정 값(test_dev_page) ----

/// `test_devscan.git(repo, *args, when)`.
pub fn git(repo: &Path, args: &[&str], when: &str) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .envs([("GIT_AUTHOR_DATE", when), ("GIT_COMMITTER_DATE", when), ("GIT_AUTHOR_NAME", "t"), ("GIT_AUTHOR_EMAIL", "t@example.test")])
        .envs([("GIT_COMMITTER_NAME", "t"), ("GIT_COMMITTER_EMAIL", "t@example.test"), ("GIT_CONFIG_GLOBAL", "/dev/null")])
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// `test_devscan.commit(repo, name, when, under)`.
pub fn commit(repo: &Path, name: &str, when: &str, under: &str) {
    let path = repo.join(under).join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, name).unwrap();
    git(repo, &["add", "."], when);
    git(repo, &["commit", "-m", &format!("{name} 커밋")], when);
}

/// `say(repo, subject, when)`: 제목이 `subject` 인 커밋 하나.
pub fn say(repo: &Path, subject: &str, when: &str) {
    let path = repo.join(format!("f{}", std::fs::read_dir(repo).unwrap().count()));
    std::fs::write(path, subject).unwrap();
    git(repo, &["add", "."], when);
    git(repo, &["commit", "-m", subject], when);
}

/// 개발 시험의 시각: 지금(KST), 40일 전, 10일 전. `isoformat(timespec="seconds")`.
pub fn dev_at(days_ago: i64) -> String {
    Dt::now_kst().days(-days_ago).fmt("%Y-%m-%dT%H:%M:%S+09:00")
}

/// 저장소를 만드는 임시 폴더(`dev_root`).
pub struct Repos(pub Tmp);

impl Repos {
    pub fn new() -> Repos {
        Repos(Tmp::new("dev-root"))
    }

    pub fn root(&self) -> &Path {
        self.0.path()
    }

    /// `repo(name, n=1, when=NOW, remote=None)`. 저장소 경로 글.
    pub fn repo(&self, name: &str, n: usize, when: &str, remote: Option<&str>) -> String {
        let path = self.root().join(name);
        std::fs::create_dir(&path).unwrap();
        git(&path, &["init", "-q", "-b", "main"], when);
        for k in 0..n {
            commit(&path, &format!("c{k}"), when, "");
        }
        if let Some(r) = remote {
            git(&path, &["remote", "add", "origin", &format!("https://github.com/{r}.git")], when);
        }
        path.to_string_lossy().into_owned()
    }

    /// `site` 에 길을 더한 것(보드 `/work/board?repo=…`, `/rejects`, 실패 답 등).
    pub fn site_plus(&self, lanes: Vec<Value>, tasks: Vec<Value>, work: Option<Value>, extra: Routes) -> Site {
        let mut r = merge(routes([("/work/overview", json!({"lanes": lanes, "tasks": tasks, "logs": []}))]), extra);
        if let Some(w) = work {
            r = put(r, "/work/now", w);
        }
        Site::with(r, Opts { dev_root: Some(self.root().to_string_lossy().into_owned()), ..Opts::default() })
    }

    /// `view(lanes, tasks, logs, work, dev_root)` 의 화면. `work` 가 `None` 이면 `/work/now` 가 없다.
    pub fn site(&self, lanes: Vec<Value>, tasks: Vec<Value>, logs: Vec<Value>, work: Option<Value>, dev_root: bool) -> Site {
        let mut r = routes([("/work/overview", json!({"lanes": lanes, "tasks": tasks, "logs": logs}))]);
        if let Some(w) = work {
            r = put(r, "/work/now", w);
        }
        let dev_root = dev_root.then(|| self.root().to_string_lossy().into_owned());
        Site::with(r, Opts { dev_root, ..Opts::default() })
    }
}

/// `lane(id, path, status="진행중", title=None, subkind="repo")`.
pub fn lane(id: i64, path: Option<&str>, status: &str, title: Option<&str>) -> Value {
    let title = title.map_or_else(|| Path::new(path.unwrap()).file_name().unwrap().to_string_lossy().into_owned(), str::to_owned);
    json!({"id": id, "title": title, "subkind": "repo", "status": status, "dev_path": path})
}

// ---- 브라우저 시험(`browser_*.rs`)이 쓸 고정 값 ----

fn page_set(r: &http::Resp) -> Value {
    json!({"html": r.text(), "policy": r.header("Content-Security-Policy").unwrap_or("")})
}

/// `test_statuspage_calendar.CalendarBrowser`: 달력 시계(`CAL_NOW`)로 그린 `DOCS` 의 `{경로: HTML}`(pages.json).
pub fn calendar_fixture() -> Value {
    let site = Site::start(calendar_routes());
    site.clock(CAL_NOW);
    let mut out = serde_json::Map::new();
    for path in DOCS {
        let (code, body) = site.get(path);
        assert_eq!(code, 200, "{path}");
        out.insert(path.to_owned(), Value::String(body));
    }
    Value::Object(out)
}

/// `test_work_page.StepPage.test_real_browser`: `{"pages": {열쇠: {"html", "policy"}}, "data": {열쇠: canvas.json}}`(page.json).
pub fn work_fixture() -> Value {
    let keys: Vec<&str> = boards().into_iter().map(|b| b.0).collect();
    let mut sets = serde_json::Map::new();
    let site = Site::start(work_routes());
    for k in &keys {
        sets.insert((*k).to_owned(), page_set(&site.fetch(&format!("/canvas/{k}"))));
    }
    let site = Site::start(merge(work_routes(), routes([("/work/now", work_now()), ("/activity?days=7&per_actor=30", json!([]))])));
    sets.insert("bots".into(), page_set(&site.fetch("/bots")));
    let site = Site::start(put(work_routes(), "/work?repo=o%2Fn", chain()));
    sets.insert("repo".into(), page_set(&site.fetch("/canvas/10?repo=o%2Fn")));
    let mut data = serde_json::Map::new();
    for k in &keys {
        data.insert((*k).to_owned(), site.fetch(&format!("/canvas.json?id={k}")).json());
    }
    data.insert("repo".into(), site.fetch("/canvas.json?id=10&repo=o%2Fn").json());
    json!({"pages": sets, "data": data})
}

/// `test_canvas_page.CanvasBrowser`: `{"pages": {경로: {"html", "policy"}}, "boards": {열쇠: 판}}`(page.json).
pub fn canvas_fixture() -> Value {
    let mut boards = vec![
        ("10".to_owned(), project_board()),
        ("20".to_owned(), area_board()),
        ("14".to_owned(), facing_board()),
        ("30".to_owned(), whiteboard_board()),
    ];
    boards.extend(tangles().into_iter().map(|(k, v)| (k.to_string(), v)));
    let site = Site::start(canvas_routes());
    let pages: serde_json::Map<String, Value> =
        boards.iter().map(|(k, _)| (format!("/canvas/{k}"), page_set(&site.fetch(&format!("/canvas/{k}"))))).collect();
    json!({"pages": pages, "boards": boards.into_iter().collect::<serde_json::Map<_, _>>()})
}

// ---- 개발 보드 고정 값(browser_dev_board) ----

/// 지금(KST)에서 `minutes` 분 전. `+09:00` 붙은 ISO 시각.
pub fn kst_ago(minutes: i64) -> String {
    Dt(Dt::now_kst().0 - minutes * 60).fmt("%Y-%m-%dT%H:%M:%S+09:00")
}

/// 저장소 o/a 의 보드. 진행·만료·검토·막힘이 하나씩, ready 둘(105 는 107 의 앞 일), 기다림 하나, 끝남 셋.
pub fn dev_board_sample() -> Value {
    let soon = soon();
    let items = json!([
        row(101, "진행 일", "doing", json!({"assignee": "codex", "live": true, "until": soon})),
        row(102, "만료 일", "expired", json!({"assignee": "mybot", "until": "2026-01-01T00:00:00+09:00"})),
        row(103, "검토 일", "review", json!({"assignee": "mybot", "props": {"pr": "https://example.test/pull/3"}})),
        row(104, "막힌 일", "blocked", json!({"props": {"blocked_on": "키가 없다"}})),
        row(105, "앞 일", "ready", json!({})),
        row(106, "<script>일</script>", "ready", json!({})),
        row(107, "뒷 일", "waiting", json!({"deps": [105], "waiting": [105]})),
        row(108, "끝낸 일 하나", "done", json!({})),
        row(109, "끝낸 일 둘", "done", json!({})),
        row(110, "끝낸 일 셋", "done", json!({}))
    ]);
    let logs = json!([
        {"task": 101, "at": kst_ago(10), "text": "진행 중인 글", "by": "codex"},
        {"task": 103, "at": kst_ago(120), "text": "PR 올림", "by": "mybot"},
        {"task": 104, "at": kst_ago(1500), "text": "<script>막힘</script>", "by": "mybot"}
    ]);
    json!({"items": items, "outside": [], "more": 0, "logs": logs,
           "counts": {"todo": 3, "doing": 2, "review": 1, "blocked": 1, "done": 3}})
}

/// `{"pages": {저장소: {html, policy}}, "data": {저장소: dev.json}}`. o/a 는 위 보드와 git 폴더, o/b 는 작업판 일 없는 빈 보드.
pub fn dev_board_fixture() -> Value {
    let repos = Repos::new();
    repos.repo("a", 2, &dev_at(1), Some("o/a"));
    let tasks: Vec<Value> = (101..=107).map(|id| row(id, "일", "ready", json!({"project_id": 99, "props": {"repo": "o/a"}}))).collect();
    let check = |id: i64| row(id, "확인할 일", "review", json!({"props": {"repo": "o/c", "pr": "https://example.test/pull/1"}}));
    let work = json!({"now": [], "check": [check(201), check(202)]});
    let empty =
        json!({"items": [], "outside": [], "more": 0, "logs": [], "counts": {"todo": 0, "doing": 0, "review": 0, "blocked": 0, "done": 0}});
    let mut tasks = tasks;
    tasks.push(row(301, "일", "ready", json!({"project_id": 99, "props": {"repo": "o/b"}})));
    let site = repos.site_plus(
        Vec::new(),
        tasks,
        Some(work),
        routes([("/work/board?repo=o%2Fa", dev_board_sample()), ("/work/board?repo=o%2Fb", empty)]),
    );
    let mut pages = serde_json::Map::new();
    let mut data = serde_json::Map::new();
    for r in ["o/a", "o/b"] {
        pages.insert(r.to_owned(), page_set(&site.fetch(&format!("/dev?repo={r}"))));
        data.insert(r.to_owned(), site.fetch(&format!("/dev.json?repo={r}")).json());
    }
    json!({"pages": pages, "data": data})
}
