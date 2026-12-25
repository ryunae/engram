//! 새 화면 시험의 공용 준비. 화면 서버를 이 프로세스 안에 띄우고(고정 시각), 엔그램 API 자리는 가짜 서버가 예시 자료로 답한다.
//! 예시 자료는 지어낸 것이다(실제 내용 없음). 운영 포트(8765·8766·8768)는 쓰지 않는다.

#![allow(dead_code)]

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, LazyLock, Mutex};

use engram_testkit::fake::{Fake, Reply};
use engram_testkit::proc::assert_not_live;
use engram_web::{Clock, Config, Door, Web, app};
use serde_json::{Value, json};

/// 2026-12-28(월) 13:20, 서울.
pub const NOW: &str = "2026-12-28T13:20:00+09:00";
pub const BOT_TOKEN: &str = "egt_0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
pub const OWNER_TOKEN: &str = "egt_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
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
            {"id": 201, "kind": "task", "title": "보고서 초안 보내기", "status": "todo", "day": "2026-12-28", "overdue": false, "blocked": false, "project": "예시 프로젝트"},
            {"id": 202, "kind": "task", "title": "서류 챙기기", "status": "todo", "day": "2026-12-24", "overdue": true, "blocked": false, "project": null},
            {"id": 203, "kind": "task", "title": "견적 답 기다리기", "status": "blocked", "day": "2026-12-28", "overdue": false, "blocked": true, "project": null}
        ],
        "notes": [
            {"id": 301, "kind": "note", "title": "아침 생각", "occurred_at": "2026-12-28T08:30:00+09:00", "created_by": "user"},
            {"id": 304, "kind": "note", "title": "오후에 쓸 노트", "occurred_at": "2026-12-28T15:00:00+09:00", "created_by": "user"}
        ],
        "logs": [
            {"id": 302, "kind": "log", "title": "정리 작업일지", "occurred_at": "2026-12-28T07:00:00+09:00", "created_by": "helper"}
        ],
        "events": [
            {"id": 401, "kind": "event", "title": "팀 회의", "day": "2026-12-28", "starts_at": "2026-12-28T10:00:00+09:00", "ends_at": "2026-12-28T11:00:00+09:00"},
            {"id": 402, "kind": "event", "title": "독서 모임", "day": "2026-12-28", "starts_at": "2026-12-28T19:30:00+09:00", "ends_at": "2026-12-28T21:00:00+09:00"},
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
        "events": [{"id": 411, "kind": "event", "title": "저녁 약속", "day": "2026-12-27", "starts_at": "2026-12-27T19:00:00+09:00", "ends_at": "2026-12-27T21:00:00+09:00"}],
        "changes": [{"type": "event", "actor": "helper", "occurred_at": "2026-12-27T21:40:00+09:00", "item_id": 111, "kind": "task", "title": "장보기"}],
        "changes_total": 1,
        "undated": 7
    })
}

pub fn agenda() -> Value {
    json!({
        "events": [
            {"id": 421, "title": "분기 계획 회의", "day": "2026-12-29", "starts_at": "2026-12-29T14:00:00+09:00", "ends_at": "2026-12-29T15:00:00+09:00", "dow": 2},
            {"id": 422, "title": "새해 첫날", "day": "2027-01-01", "starts_at": null, "ends_at": null, "dow": 5}
        ],
        "tasks": [{"id": 221, "title": "자료 보내기", "status": "todo", "day": "2026-12-30", "project": null, "dow": 3}]
    })
}

pub fn todos() -> Value {
    let mut tasks = vec![
        json!({"id": 201, "title": "보고서 초안 보내기", "status": "todo", "day": "2026-12-28", "project": "예시 프로젝트"}),
        json!({"id": 221, "title": "자료 보내기", "status": "todo", "day": "2026-12-30", "project": null}),
    ];
    for (i, t) in
        ["책장 정리", "사진 고르기", "글 다듬기", "자전거 손보기", "새 취미 찾기", "옛 메일 지우기", "화분 옮기기"].iter().enumerate()
    {
        tasks.push(json!({"id": 231 + i, "title": t, "status": "todo", "day": null, "project": null}));
    }
    json!({"today": "2026-12-28", "total": tasks.len(), "tasks": tasks})
}

pub fn triage() -> Value {
    json!([
        {"id": 502, "version": 1, "title": "", "body": "새 별 '여행' 을 만들고 지난달 노트 12개를 붙이자는 제안입니다.", "tags": ["확인필요"], "occurred_at": "2026-12-27T22:00:00+09:00", "type": null, "props": {}, "by": "claude-code", "areas": []},
        {"id": 501, "version": 1, "title": "주간 회의는 화요일 오전", "body": "주간 회의가 화요일 오전으로 바뀌었다고 들었습니다. 기억으로 남길까요?", "tags": ["확인필요"], "occurred_at": "2026-12-28T12:40:00+09:00", "type": null, "props": {}, "by": "helper", "areas": []}
    ])
}

/// 가짜 API 가 받은 요청(경로, Authorization).
pub type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

pub fn fake_api(status: u16) -> (Fake, Seen) {
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let fake = Fake::start(move |r| {
        log.lock().unwrap().push((r.path.clone(), r.header("Authorization").map(str::to_owned)));
        if status != 200 {
            return Some(Reply::json(status, &json!({"error": if status == 401 { "bad_token" } else { "token_scope" }})));
        }
        let path = r.path.split('?').next().unwrap_or("");
        let v = match path {
            "/day" if r.path.contains("date=2026-12-28") => today(),
            "/day" if r.path.contains("date=2026-12-27") => yesterday(),
            "/agenda" if r.path.contains("from=2026-12-29&to=2027-01-04") => agenda(),
            "/todos" => todos(),
            "/triage" => triage(),
            _ => return Some(Reply::json(404, &json!({"error": "no_route"}))),
        };
        Some(Reply::json(200, &v))
    });
    (fake, seen)
}

/// 새 화면 하나. 이 맥 안 문과 serve 문 둘을 연다.
pub struct Site {
    pub local: u16,
    pub served: u16,
}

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

/// `extra` 는 설정 끝에 덧붙인다(`token_dir` 등).
pub fn site(api_url: &str, extra: &str) -> Site {
    let text = format!(
        "engram_url = \"{api_url}\"\nengram_allowed_hosts = [\"{SERVED_HOST}\"]\nowner_actor = \"user\"\n{extra}\n\
         [web]\ntime_zone = \"Asia/Seoul\"\nold_url = \"https://old.example:8769\"\n\
         [web.bots.helper]\nname = \"정리 봇\"\nbadge = \"tidy\"\n"
    );
    let cfg = Config::from_table(&text.parse::<toml::Table>().unwrap()).unwrap();
    let web = Web::new(cfg, Clock::Fixed(NOW.parse().unwrap()));
    Site { local: listen(web.clone(), Door::Local), served: listen(web, Door::Served) }
}

/// serve 문 앞문(tailscale serve)이 붙이는 머리글.
pub fn served_headers() -> Vec<(&'static str, &'static str)> {
    vec![("Host", "mac.example:8769"), ("X-Forwarded-Proto", "https"), ("X-Forwarded-For", PEER.as_str())]
}
