//! 보드 편집기 시험(board-3, `Editor`)의 고정 값. `inbox_view`, 편집기의 가짜 API 경로(`routes`, `task_page_routes`),
//! 그리고 가짜 DOM 하네스 시험의 입력(`scene_input`)이다.
//!
//! `scene_input` 은 `editor_dom::scene_with` 가 쓴다. `SAY` 는 `board_editor.rs` 와 `board_editor_dom*.rs` 가 함께 쓴다.

use engram_testkit::{Value, json};

use super::board::*;
use super::with;

/// `inbox_view(today)`.
pub fn inbox_view(today: &str) -> Value {
    let later = |n: i64| iso(day_of(today).days(n));
    let task = |id: i64, title: &str, day: Value, status: &str| item(id, title, json!({"project": null, "status": status, "day": day}));
    let done: Vec<Value> = (102..152).map(|n| task(n, &format!("끝낸 인박스 {n}"), Value::Null, "done")).collect();
    json!({"project": null,
           "todo": [task(6, "다음 주 인박스", json!(later(7)), "todo"), task(5, "오늘 인박스", json!(today), "todo"),
                    task(3, "날짜 없는 인박스", Value::Null, "todo")],
           "blocked": [task(4, "막힌 인박스", json!(later(3)), "blocked")],
           "done": done, "done_total": 1300,
           "cancelled": [task(9, "버린 인박스", json!(later(-1)), "cancelled")], "cancelled_total": 1})
}

/// `pages.SAY`.`bad_time` 은 사전에 두 번 적혀 뒤 값이 이긴다.
pub const SAY: [(&str, &str); 43] = [
    ("version_conflict", "다른 곳에서 먼저 바뀌었어요. 확인하고 다시 해 주세요."),
    ("kept_text", "다른 곳에서 먼저 바뀌었어요. 수정한 내용은 입력칸에 남겨 두었어요. 확인하고 다시 저장해 주세요."),
    ("not_found", "선택한 항목이 지워졌어요. 새로 고침해서 확인해 주세요."),
    ("secret", "비밀번호나 API 키처럼 보이는 내용이라 저장하지 않았어요."),
    ("unknown_project", "그 프로젝트를 찾지 못했어요. 다시 선택해 주세요."),
    ("view_only", "이 기기에서는 보기만 돼요."),
    ("purge_closed", "삭제 기능이 꺼져 있어요. 터미널에서 삭제 스위치를 켜 주세요."),
    ("not_owner", "소유자만 지울 수 있어요."),
    ("tag_protected", "화면이 쓰는 태그라 바꾸거나 지울 수 없어요."),
    ("tag_same", "같은 이름으로는 합칠 수 없어요."),
    ("tag_no_scope", "추가할 곳을 선택하거나 검색해 주세요."),
    ("tag_undone", "이미 되돌린 작업이에요."),
    ("purge_changed", "안의 항목이 바뀌었어요. 다시 눌러서 확인해 주세요."),
    ("bad_time", "끝 시각은 시작 시각보다 늦어야 해요."),
    ("bad_range", "끝 날짜는 시작 날짜와 같거나 뒤여야 해요."),
    ("bad_repeat", "반복 규칙을 이해하지 못했어요. '매주 월수', '매달 | 10번', '매일 | 12/31까지'처럼 써 주세요."),
    ("invalid_event_range", "끝 날짜는 시작 날짜와 같거나 뒤여야 하고, 하루 일정이면 끝 시각이 시작 시각보다 늦어야 해요."),
    ("edit_off", "수정 기능이 꺼져 있어요. 설정을 확인해 주세요."),
    ("bad_request", "제목이나 날짜가 맞지 않아요. 수정해서 다시 해 주세요."),
    ("source_key_reused", "앞서 보낸 내용이 이미 저장됐을 수 있어 다시 저장하지 않았어요. 확인한 뒤 다시 보내면 새로 저장해요."),
    ("bad_day", "날짜를 끝까지 입력하거나 날짜 없음을 눌러 주세요."),
    ("unknown_routine", "그 루틴을 찾지 못했어요. 새로 고침해서 확인해 주세요."),
    ("routine_exists", "같은 이름의 루틴이 이미 있어요. 다른 이름을 써 주세요."),
    ("bad_routine", "이름을 입력하고 요일을 하나 이상 선택해 주세요."),
    ("none_picked", "옮길 일을 하나 이상 선택해 주세요."),
    ("no_title", "날짜와 +프로젝트 말고 할 일 제목도 입력해 주세요."),
    ("no_such_project", "프로젝트가 없어요. +이름을 지우면 프로젝트 없이 추가해요."),
    ("pick_project", "프로젝트가 없어요. 아래 후보를 누르면 그 프로젝트에 추가해요."),
    ("unknown_area", "그 영역이 없어요. 새로 고침해서 확인해 주세요."),
    ("no_stage", "이 프로젝트의 양식에는 그 단계의 상태가 없어요. 봇이나 engram-cli project set 으로 바꿔 주세요."),
    ("invalid_status", "이 프로젝트의 양식에는 그 상태가 없어요. 봇이나 engram-cli project set 으로 바꿔 주세요."),
    ("not_a_project", "프로젝트가 아니에요. 새로 고침해서 확인해 주세요."),
    ("not_loggable", "할 일이나 프로젝트에만 작업일지를 남길 수 있어요."),
    ("no_ev_title", "날짜와 시각 말고 일정 이름도 입력해 주세요."),
    ("no_note_title", "@영역 말고 메모 내용도 입력해 주세요."),
    ("alias_taken", "같은 이름이나 별칭의 프로젝트가 이미 있어요. 다른 이름을 써 주세요."),
    ("unsaved", "수정한 내용이 있어요. 저장하거나 닫기를 눌러 주세요."),
    ("saved", "저장했어요."),
    ("long_body", "본문이 길어 화면에서는 수정할 수 없어요. 봇이나 CLI로 수정해 주세요."),
    ("not_a_note", "노트나 일정이 아니에요. 새로 고침해서 확인해 주세요."),
    ("api_timeout", "저장됐을 수 있어요. 새로 고침해서 확인해 주세요."),
    ("internal", "저장됐을 수 있어요. 새로 고침해서 확인해 주세요."),
    ("", "Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요."),
];

pub fn say(code: &str) -> &'static str {
    SAY.iter().find(|s| s.0 == code).unwrap().1
}

pub fn edit_task() -> Value {
    json!({"id": 12, "version": 3, "title": "API 붙이기", "day": "2026-10-27", "status": "todo", "project_id": 1, "project": "engram"})
}

pub fn edit_projects() -> Value {
    json!([{"id": 1, "name": "engram", "subkind": "project"}, {"id": 2, "name": "가계 부", "subkind": "project"},
           {"id": 10, "name": "거래처 가", "subkind": "client"}])
}

pub fn areas() -> Value {
    json!([sub(13, "아버지", "area"), sub(14, "개인 건강", "area")])
}

/// `Editor.routes()`.
pub fn editor_routes() -> Routes {
    board()
        .set(INBOX_API, inbox_view(&now_day()))
        .set("/project?id=2", with(&project(), json!({"cancelled": [item(15, "버린 일", json!({"status": "cancelled"}))]})))
        .set("/projects?subkind=area", areas())
}

/// `Editor.task_page_routes(**extra)`. 바꿀 칸은 `over` 에 둔다.
pub fn task_page_routes(over: Value) -> Routes {
    let task = with(
        &item(12, "API 붙이기", json!({"project": "engram"})),
        json!({"project_id": 1, "body": "엔드포인트 정리", "tags": ["급함"],
        "version": 4, "body_parts": 1, "body_part": 1}),
    );
    editor_routes()
        .set("/item?id=12", with(&task, over))
        .set("/links?id=12", no_links())
        .set("/journal?id=12", json!([]))
        .set("/projects?subkind=area", json!([]))
}

/// `Editor.scene(path, scenario, routes, boot, **data)` 가 node `engram/tests/editor_dom.js` 의 표준 입력에 넘기던 JSON.
/// 화면을 띄워 `path` 를 받고, `data`(`{"이름": 값}`)를 `const 이름=값;` 으로 시나리오 앞에 붙인다. `boot` 는 없으면 `Value::Null`.
pub fn scene_input(path: &str, routes: Routes, scenario: &str, boot: Value, data: Value) -> String {
    let page = super::inlined(&Web::start(routes).body(path)); // 하네스는 페이지 글의 <script> 를 돌린다
    let mut values = format!("const page={};", json!(page));
    for (k, v) in data.as_object().unwrap() {
        values += &format!("const {k}={v};");
    }
    json!({"page": page, "scenario": values + scenario, "boot": boot}).to_string()
}
