//! 보드 화면 시험의 셋째 묶음(board-3), 편집기(`Editor`). 가짜 API 를 두고 화면(실행 파일)을
//! 띄워 HTTP 로 보거나, 화면 함수를 `--calls` 로 부른다.
//!
//! 가짜 DOM 하네스(`common/editor_dom.js`)로 화면 스크립트를 돌리는 시험은 `board_editor_dom.rs`, `board_editor_dom_2.rs` 에서
//! Chrome 으로 돈다. 한 시험 안에 하네스가 아닌 확인이 섞여 있으면 그 확인만 여기 있고, 하네스 쪽은 그 파일들의 `<이름>_scene` 이다.
//!
//! `SAY`(`common/board3.rs`), `STAGES`, `MORE_CLOSE` 는 `--calls` 로 오지 않아 기대값으로 적어 두었다.

mod common;

use common::board::*;
use common::board3::*;
use common::{Calls, Fail, escape, inlined, split_own, with};
use engram_testkit::{Value, json};

const NAMES: [&str; 5] = ["engram", "가계 부", "거래처 가", "저장소 가", "저장소 나"];
const AREAS: [&str; 2] = ["아버지", "개인 건강"];
/// 고치는 칸이 있는 항목 화면의 큰 제목. 누르면 정보 칸의 숨은 제목 줄이 열린다.
const TITLE_H1: &str = r#"<h1 class="ttl" tabindex="0" role="button" aria-label="제목 수정">"#;
const ADD_TASK: &str = "할 일 추가 | 내일 +프로젝트";
const TASK_CLASSES: [&str; 5] = ["open", "done", "carried", "future", "dropped"];
const STAGES: [&str; 5] = ["계획중", "진행중", "완료", "보류", "보관"];
const MORE_CLOSE: &str = concat!(
    r#"document.addEventListener("click",e=>{const m=document.querySelector("details.more[open]");if(m&&!m.contains(e.target))m.open=false});"#,
    r#"document.addEventListener("keydown",e=>{const m=e.key==="Escape"&&document.querySelector("details.more[open]");if(m)m.open=false});"#
);

/// `json.dumps(list(v), ensure_ascii=False)`. 사이는 `", "` 다.
fn py_list(v: &[&str]) -> String {
    format!("[{}]", v.iter().map(|s| json!(s).to_string()).collect::<Vec<_>>().join(", "))
}

/// `add_form(day, label, today=None)`. 이름과 영역은 기본(`NAMES`, `AREAS`)이다.
fn add_form(day: &str, label: &str) -> String {
    let today = if day.is_empty() { now_day() } else { day.to_owned() };
    let known = format!(r#" data-names="{}" data-areas="{}""#, escape(&py_list(&NAMES)), escape(&py_list(&AREAS)));
    format!(
        r#"<form class="add fields" data-day="{day}" data-today="{today}"{known}><input type="text" name="title" maxlength="200" placeholder="{label}" aria-label="{label}"><p class="hints"></p><p class="parse" role="status"></p><p class="said" role="status"></p></form>"#
    )
}

/// `html.unescape`. 화면이 쓰는 다섯 가지만.
fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&#x27;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// `\w`.
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `re.search(rf"{a}[^>]*>", s)[0]`. 여는 꼬리표 하나.
fn tag<'a>(s: &'a str, a: &str) -> &'a str {
    let i = s.find(a).unwrap_or_else(|| panic!("없음: {a}"));
    &s[i..i + s[i..].find('>').unwrap() + 1]
}

/// `re.search(rf"{a}[^>]*>.*?{b}", s, re.S)[0]`.
fn whole<'a>(s: &'a str, a: &str, b: &str) -> &'a str {
    let i = s.find(a).unwrap_or_else(|| panic!("없음: {a}"));
    let j = i + s[i..].find('>').unwrap();
    &s[i..j + s[j..].find(b).unwrap() + b.len()]
}

/// `re.search(r"<style>(.*)</style>", body, re.S)[1]`. 처음 여는 꼬리표부터 마지막 닫는 꼬리표까지.
/// 페이지가 해시 주소로 싣는 CSS 를 그 자리에 넣은 뒤(`inlined`) 자른다.
fn css_of(body: &str) -> String {
    let body = inlined(body);
    let s = &body[body.find("<style>").unwrap() + "<style>".len()..];
    s[..s.rfind("</style>").unwrap()].to_owned()
}

/// `re.search(r"<script>(.*?)</script>", body, re.S)[1]`.
fn script_of(body: &str) -> String {
    between(&inlined(body), "<script>", "</script>").unwrap().to_owned()
}

fn template_of(body: &str) -> &str {
    between(body, r#"<template id="editor">"#, "</template>").unwrap()
}

fn nav_of(body: &str) -> &str {
    between(body, "<nav>", "</nav>").unwrap()
}

/// 화면 CSS(`pages.CSS`).
fn page_css() -> String {
    Calls::new().ok("pages.const", json!(["CSS"])).as_str().unwrap().to_owned()
}

/// `re.findall(r'<form class="add fields"[^>]*>.*?</form>', main)`.
fn adds(main: &str) -> Vec<String> {
    between_all(main, r#"<form class="add fields""#, "</form>").iter().map(|s| format!(r#"<form class="add fields"{s}</form>"#)).collect()
}

/// `task_rows(main)`. `<li class="(open|done|…)"[^>]*>.*?</li>`.
fn task_rows(main: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for (i, _) in main.match_indices(r#"<li class=""#) {
        let rest = &main[i + r#"<li class=""#.len()..];
        if TASK_CLASSES.iter().any(|c| rest.strip_prefix(c).is_some_and(|r| r.starts_with('"'))) {
            out.push(&main[i..i + main[i..].find("</li>").unwrap() + "</li>".len()]);
        }
    }
    out
}

/// `re.match(r'^<li class="\w+" data-id="\d+" tabindex="0">', row)`.
fn row_head_ok(row: &str) -> bool {
    let Some(r) = row.strip_prefix(r#"<li class=""#) else { return false };
    let n = r.find(|c: char| !word(c)).unwrap_or(r.len());
    let Some(r) = r[n..].strip_prefix(r#"" data-id=""#).filter(|_| n > 0) else { return false };
    let d = r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len());
    d > 0 && r[d..].starts_with(r#"" tabindex="0">"#)
}

/// `re.findall(r"<button[^>]*>([^<]+)</button>", s)`.
fn button_texts(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for (i, _) in s.match_indices("<button") {
        let r = &s[i..];
        let Some(j) = r.find('>') else { continue };
        let r = &r[j + 1..];
        let k = r.find('<').unwrap_or(r.len());
        if k > 0 && r[k..].starts_with("</button>") {
            out.push(&r[..k]);
        }
    }
    out
}

/// `re.findall(r'data-iop="(\w+)">([^<]+)<', s)`.
fn iops(s: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    for (i, _) in s.match_indices(r#"data-iop=""#) {
        let r = &s[i + r#"data-iop=""#.len()..];
        let n = r.find(|c: char| !word(c)).unwrap_or(r.len());
        let Some(r) = r[n..].strip_prefix(r#"">"#).filter(|_| n > 0) else { continue };
        let k = r.find('<').unwrap_or(r.len());
        if k > 0 && k < r.len() {
            out.push((&s[i + r#"data-iop=""#.len()..][..n], &r[..k]));
        }
    }
    out
}

/// `re.findall(r'<optgroup label="([^"]+)"', s)`.
fn optgroups(s: &str) -> Vec<&str> {
    attr_all(s, r#"<optgroup label=""#).into_iter().filter(|l| !l.is_empty()).collect()
}

/// `re.findall(rf"{key}([^;}}]+)", css)` 를 모은 것.
fn css_values<'a>(css: &'a str, key: &str) -> std::collections::BTreeSet<&'a str> {
    let mut out = std::collections::BTreeSet::new();
    for (i, _) in css.match_indices(key) {
        let r = &css[i + key.len()..];
        let n = r.find([';', '}']).unwrap_or(r.len());
        if n > 0 {
            out.insert(&r[..n]);
        }
    }
    out
}

fn strs(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect()
}

fn text(v: Value) -> String {
    v.as_str().unwrap().to_owned()
}

// ======== Editor ========

#[test]
fn editor_test_editor_names_the_project_box() {
    let w = Web::start(editor_routes());
    let body = w.body("/tasks");
    let tpl = template_of(&body);
    // `<label[^>]*><span class="m">프로젝트</span><select name="project_id"`
    let tail = r#"><span class="m">프로젝트</span><select name="project_id""#;
    let ok = tpl.match_indices(tail).any(|(i, _)| tpl[..i].rfind("<label").is_some_and(|l| !tpl[l..i].contains('>')));
    assert!(ok, "{tpl}");
}

#[test]
fn editor_test_task_rows_carry_id() {
    let w = Web::start(editor_routes());
    let editable = [
        "/tasks".into(),
        "/inbox".into(),
        "/project/2".into(),
        format!("/?at={AT}"),
        format!("/?view=week&at={AT}"),
        format!("/?view=month&at={AT}"),
    ];
    for path in &editable {
        let main = w.main(path);
        let rows = task_rows(&main);
        assert!(!rows.is_empty(), "{path}");
        for row in rows {
            assert!(row_head_ok(row), "{path}: {row}");
            assert!(!row.contains("<a "), "{path}: {row}");
        }
    }
    let found = w.main(&format!("/search?q={WORD}"));
    has(&found, r#"<a href="/item/70">찾기표지 할 일</a>"#);
    hasnt(&found, "data-id");
}

#[test]
fn editor_test_editor_template() {
    let w = Web::start(editor_routes());
    let body = w.body("/tasks");
    assert_eq!(body.matches(r#"<template id="editor">"#).count(), 1);
    let tpl = template_of(&body);
    hasnt(main_of(&body), "<template");
    let form = tpl.split_once(r#"<form class="editor">"#).unwrap().1;
    let form = &form[..form.rfind("</form>").unwrap()];
    has(form, r#"<input type="text" name="title" maxlength="200""#);
    has(form, r#"<input type="date" name="day""#);
    has(form, r#"<button type="button" data-op="undate">날짜 없음</button>"#);
    let select = whole(form, r#"<select name="project_id""#, "</select>");
    let select = &select[select.find('>').unwrap() + 1..select.len() - "</select>".len()];
    assert!(select.starts_with(r#"<option value="">인박스</option>"#), "{select}");
    assert_eq!(optgroups(select), ["프로젝트", "거래처", "저장소"]);
    assert_eq!(button_texts(form), ["날짜 없음", "완료", "할 일 취소", "다시 열기", "저장", "닫기"]);
    has(form, format!(">자세히{}</a>", icon("chevron-right")));
    has(form, r#"<p class="said" role="status"></p>"#);
    has(form, r#"<button class="save pri">저장</button>"#);
    let css = css_of(&body);
    for rule in ["font-size:var(--fs-input)", "min-height:var(--ctl-l)"] {
        has(&css, rule);
    }
}

#[test]
fn editor_test_add_fields_where() {
    let w = Web::start(editor_routes());
    let at = format!("/?at={AT}");
    assert_eq!(adds(&w.main(&at)), [add_form(AT, ADD_TASK)]);
    let board = w.main(&at);
    hasnt(&board, "card inbox");
    hasnt(card_of(&board, "task"), add_form(AT, ADD_TASK));
    has(between(&board, r#"<div class="qadd""#, r#"<form class="evadd fields""#).unwrap(), add_form(AT, ADD_TASK));
    for path in [format!("/?view=week&at={AT}"), format!("/?view=month&at={AT}")] {
        assert!(adds(&w.main(&path)).is_empty(), "{path}");
    }
    assert_eq!(adds(&w.main("/project/2")).len(), 1); // 프로젝트 페이지는 그 프로젝트로 가는 더하기 칸 하나
    let add_inbox = add_form("", "인박스에 추가 | 우유 사기");
    assert_eq!(adds(&w.main("/inbox")), std::slice::from_ref(&add_inbox));
    in_order(&w.main("/inbox"), &["<h1>인박스</h1>", &add_inbox, r#"<ul class="log">"#]);
    let add_today = add_form("2026-10-27", ADD_TASK); // 기준 날은 API 가 준 오늘이다
    assert_eq!(adds(&w.main("/tasks")), std::slice::from_ref(&add_today));
    in_order(&w.main("/tasks"), &["<h1>할 일</h1>", &add_today, "<h3>밀린 일"]);
}

#[test]
fn editor_test_every_add_box_knows_the_areas() {
    let w = Web::start(editor_routes());
    for path in ["/inbox".into(), "/tasks".into(), format!("/?at={AT}"), "/project/2".into()] {
        let main = w.main(&path);
        let form = tag(&main, r#"<form class="add fields""#);
        assert!(form.contains("data-areas="), "{path}: {form}");
        assert!(unescape(form).contains("아버지"), "{path}: {form}");
    }
}

#[test]
fn editor_test_project_select_leaves_areas_out() {
    let mut c = Calls::new();
    let choices = json!([{"id": 1, "name": "engram", "subkind": "project"}, {"id": 13, "name": "아버지", "subkind": "area"}]);
    let mut select = |it: Value| text(c.ok("pages.project_select", json!([it, choices])));
    let plain = select(json!({"project_id": null, "project": null, "areas": []}));
    has(&plain, ">engram</option>");
    hasnt(&plain, "아버지");
    has(&plain, ">인박스</option>");
    let tagged = select(json!({"project_id": null, "project": null, "areas": [{"id": 13, "link_id": 9}]}));
    has(&tagged, ">프로젝트 없음</option>");
    hasnt(&tagged, "인박스");
    let inside = select(json!({"project_id": 1, "project": "engram", "areas": [{"id": 13, "link_id": null, "via": "engram"}]}));
    has(&inside, ">인박스</option>");
    let old = select(json!({"project_id": 13, "project": "아버지", "areas": []}));
    has(&old, r#"<option value="13" selected>아버지</option>"#);
}

#[test]
fn editor_test_task_with_only_an_area_sits_under_it() {
    let task = with(&item(5, "보험 확인", json!({"project": null})), json!({"area": "아버지", "overdue": false, "blocked": false}));
    let got = text(Calls::new().ok("pages.task_groups", json!([{"tasks": [task], "undated": 0}, null])));
    has(&got, r#"<h3>오늘 <span class="c">1</span></h3>"#);
    has(&got, r#"<span class="pj">아버지</span>"#);
    hasnt(&got, "인박스");
}

#[test]
fn editor_test_item_page_area_buttons() {
    let areas_of_task =
        json!([{"id": 13, "name": "아버지", "link_id": 9, "via": null}, {"id": 15, "name": "건강", "link_id": null, "via": "engram"}]);
    let w = Web::start(task_page_routes(json!({"areas": areas_of_task})).set("/projects?subkind=area", areas()));
    let main = w.main("/item/12");
    let b = whole(&main, r#"<div class="areas" data-id="12""#, "</div>");
    has(b, r#"<button type="button" class="area" data-area="13" data-link="9" aria-pressed="true">아버지</button>"#);
    has(b, r#"<button type="button" class="area" data-area="14" aria-pressed="false">개인 건강</button>"#);
    has(b, r#"data-area="15" aria-pressed="true" disabled title="engram 프로젝트에서 이어받음">건강</button>"#);
}

#[test]
fn editor_test_project_page_area_buttons() {
    let w = Web::start(editor_routes());
    has(w.main("/project/2"), r#"<div class="areas" data-id="2">"#);
}

#[test]
fn editor_test_area_page_gathers() {
    let p = project();
    let page = with(
        &p,
        json!({"project": with(&p["project"], json!({"subkind": "area", "areas": []})),
        "todo": [item(5, "보험료", json!({"project": "자동차 보험"}))], "events": [with(&event(30, "병원", "15:00:00"), json!({"day": "2026-11-05"}))]}),
    );
    let w = Web::start(editor_routes().set("/project?id=2", page));
    let body = w.main("/project/2");
    has(&body, "자동차 보험");
    has(&body, "병원");
    hasnt(&body, r#"class="areas""#);
    has(&body, r#"placeholder="이 영역에 할 일 추가 | 내일 초안""#);
}

#[test]
fn editor_test_names_come_most_recent_first() {
    let (old, new) = ("2026-09-01T00:00:00+09:00", "2026-11-05T10:00:00+09:00");
    let rows = json!({"project": [with(&listed_row(1, "오래된 일", json!({})), json!({"last_at": old})),
                                  with(&listed_row(2, "기록 없는 일", json!({})), json!({"last_at": null})),
                                  listed_row(Value::Null, "(없음)", json!({}))],
                      "client": [with(&sub(3, "새 거래처", "client"), json!({"last_at": new}))],
                      "repo": [with(&sub(4, "같은 날 저장소", "repo"), json!({"last_at": old}))]});
    let got = Calls::new().ok("pages.project_names", json!([rows]));
    assert_eq!(strs(&got), ["새 거래처", "오래된 일", "같은 날 저장소", "기록 없는 일"]);
}

#[test]
fn editor_test_open_question_holds_the_refresh() {
    has(text(Calls::new().ok("pages.const", json!(["REFRESH"]))), ".wipe.asking");
}

#[test]
fn editor_test_purge_ops_go_to_the_owner_paths() {
    let mut c = Calls::new();
    let mut api = |raw: Value| {
        let e = c.ok("edits.parse", json!([raw]));
        c.ok("edits.to_api", json!([e, "user"]))
    };
    assert_eq!(
        api(json!({"op": "purge", "id": 5, "contents": true, "inside": 3, "apply": true})),
        json!(["POST", "/purge-item", {"actor": "user", "id": 5, "reason": "화면에서 지움", "contents": true, "inside": 3, "apply": true}])
    );
    assert_eq!(
        api(json!({"op": "clear", "id": 5})),
        json!(["POST", "/clear-history", {"actor": "user", "id": 5, "reason": "화면에서 지움", "apply": false}])
    );
    for bad in [json!({"op": "purge"}), json!({"op": "purge", "id": 5, "apply": "yes"}), json!({"op": "clear", "id": 5, "contents": true})]
    {
        let got = c.call("edits.parse", json!([bad]));
        assert!(matches!(got, Err(Fail::Refused(_))), "{bad}: {got:?}");
    }
}

#[test]
fn editor_test_note_page_edits_only_itself() {
    let w = Web::start(board());
    let body = w.page("/item/42");
    has(&body, r#"<form class="iedit doc fields" data-id="42" data-version="1">"#);
    has(&body, "X-Engram-Edit");
    hasnt(&body, "setInterval(");
    hasnt(&body, r#"<form class="add fields""#);
    hasnt(&body, r#"<form class="log fields""#);
    for path in ["/tasks", "/", "/status"] {
        assert!(w.body(path).contains(r#"<template id="editor">"#), "{path}");
    }
}

#[test]
fn editor_test_request_id_not_random_uuid() {
    let w = Web::start(board());
    let body = w.body("/");
    let script = script_of(&body);
    has(&script, "crypto.getRandomValues");
    hasnt(&script, "randomUUID");
}

#[test]
fn editor_test_reason_texts_are_plain_korean() {
    let w = Web::start(board());
    let body = w.body("/tasks");
    let script = script_of(&body);
    // 스크립트에 박힌 SAY 를 읽어 시험의 SAY 와 같은 코드가 있는지 본다
    let shown: Value = serde_json::from_str(between(&script, "const SAY=", ",INBOX=").unwrap()).unwrap();
    let shown = shown.as_object().unwrap();
    for code in ["version_conflict", "secret", "unknown_project", "view_only", "api_timeout", "internal", "source_key_reused", ""] {
        assert!(SAY.iter().any(|s| s.0 == code) && shown.contains_key(code), "{code}");
    }
    let plain = |t: &str| t.len() > 1 && t.ends_with('.') && !t.contains([':', '—', '–']);
    let snake = |t: &str| {
        let c: Vec<char> = t.chars().collect();
        (1..c.len().saturating_sub(1)).any(|i| c[i] == '_' && c[i - 1].is_ascii_lowercase() && c[i + 1].is_ascii_lowercase())
    };
    for (code, t) in SAY {
        has(&script, json!(t).to_string());
        assert!(plain(t) && !snake(t), "{code}: {t}");
    }
    for (code, t) in shown {
        let t = t.as_str().unwrap();
        assert!(plain(t) && !snake(t), "{code}: {t}");
    }
    let pinned = [
        ("version_conflict", "다른 곳에서 먼저 바뀌었어요. 확인하고 다시 해 주세요."),
        ("kept_text", "다른 곳에서 먼저 바뀌었어요. 수정한 내용은 입력칸에 남겨 두었어요. 확인하고 다시 저장해 주세요."),
        ("not_found", "선택한 항목이 지워졌어요. 새로고침해 주세요."),
        ("secret", "비밀번호나 API 키처럼 보이는 내용이라 저장하지 않았어요."),
        ("unknown_project", "그 프로젝트를 찾지 못했어요. 다시 선택해 주세요."),
        ("view_only", "이 기기에서는 보기만 돼요."),
        ("api_timeout", "저장됐을 수 있어요. 새로고침해서 확인해 주세요."),
        ("", "Engram에 연결할 수 없어요. 잠시 뒤 다시 해 주세요."),
    ];
    for (code, t) in pinned {
        assert_eq!((say(code), shown[code].as_str().unwrap()), (t, t), "{code}");
    }
}

/// node 를 부르던 아래쪽(편집기의 「만든 날」 줄 자리)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_editor_shows_when_made() {
    let mut c = Calls::new();
    c.clock(Some("2026-11-03T12:00:00+09:00"));
    let it = with(
        &edit_task(),
        json!({"project_id": null, "kind": "task", "occurred_at": "2026-10-20T23:30:00+00:00", "created_by": "mybot",
        "said_by": "user"}),
    );
    let mut form = |row: Value| {
        let w = Web::start(editor_routes().set("/item?id=12", row));
        c.ok("statuspage.edit_form", json!([w.api, 12, "me"]))
    };
    let got = form(it.clone());
    assert_eq!(got["made"], "10/21 만든 날 | 13일 전 | 나 | mybot이 넣음");
    let mut keys: Vec<&str> = got.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["area_box", "made", "projects", "task"]);
    assert_eq!(form(with(&it, json!({"created_by": "me"})))["made"], "10/21 만든 날 | 13일 전 | 나");
    let today = with(&it, json!({"occurred_at": "2026-11-03T08:00:00+09:00", "said_by": "bot"}));
    assert_eq!(form(today)["made"], "11/3 만든 날 | 오늘 | mybot");
}

/// node 를 부르던 앞쪽(노트 칸에서 태그를 골라 보내기)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_note_box_picks_tags_and_sends() {
    let mut c = Calls::new();
    let mut form = |tag: Value| text(c.ok("pages.note_form", json!([tag])));
    has(form(json!("회고")), r#"<button type="button" class="nt" data-tag="회고" aria-pressed="true">#회고</button>"#);
    has(form(json!("손님")), r#"<button type="button" class="nt" data-tag="메모" aria-pressed="true">#메모</button>"#);
    // 새 노트의 태그 칩은 아래 목록 거르기 칩과 다르게 이름표를 달고 # 를 붙인다
    has(form(Value::Null), r#"<span class="nts"><span class="m">새 노트 태그</span><button"#);
    // 노트에만 파일 가져오기(.md·.txt 여러 개). 회고 칸에는 없다
    has(form(Value::Null), r#"<button type="button" class="nimp">파일 가져오기</button><input type="file" class="nimp" multiple"#);
    hasnt(form(json!("회고")), "nimp");
}

/// node 를 부르던 앞쪽(새 프로젝트 칸과 프로젝트 칸 고치기)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_project_boxes_create_and_edit() {
    let mut c = Calls::new();
    let head = project()["project"].clone();
    let statuses = c.ok("pages.statuses_of", json!([head, []]));
    let plain = text(c.ok("pages.pedit_form", json!([with(&head, json!({"status": "진행중"})), statuses])));
    // re.findall(r"<option[^>]*>([^<]*)</option>", plain)
    let options: Vec<&str> = plain
        .match_indices("<option")
        .filter_map(|(i, _)| {
            let r = &plain[i..];
            let r = &r[r.find('>')? + 1..];
            let k = r.find('<')?;
            r[k..].starts_with("</option>").then(|| &r[..k])
        })
        .collect();
    assert_eq!(options, STAGES);
}

/// node 를 부르던 앞쪽(노트·일정 칸 고치기와 취소)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_note_and_event_pages_edit_and_toss() {
    let w = Web::start(
        editor_routes()
            .set("/item?id=42", with(&said(), json!({"status": "cancelled", "project_id": null, "body_parts": 1, "body_part": 1})))
            .set("/links?id=42", no_links()),
    );
    has(w.body("/item/42"), r#"<button type="button" data-iop="restore">복원</button>"#);
    let long =
        text(Calls::new().ok("pages.iedit_form", json!([with(&said(), json!({"project_id": null, "body_parts": 3, "body_part": 1}))])));
    hasnt(&long, r#"name="body""#);
    has(&long, say("long_body"));
}

/// node 를 부르던 앞쪽(읽기 보기에서 본문 칸 열기)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_note_body_opens_from_the_reading_view() {
    // 체크 칸은 이름이 없어 바뀐 칸으로 세지 않는다
    assert_eq!(text(Calls::new().ok("mdhtml.render", json!(["- [x] 칸"]))).matches("checkbox").count(), 1);
}

#[test]
fn editor_test_task_page_edits_itself() {
    let w = Web::start(task_page_routes(json!({})));
    let body = w.main("/item/12");
    let bar = whole(&body, r#"<div class="iacts""#, "</div>");
    assert!(bar.starts_with(r#"<div class="iacts" data-id="12" data-version="4" data-kind="task">"#), "{bar}");
    assert_eq!(iops(bar), [("done", "완료"), ("drop", "할 일 취소")]);
    let form = whole(&body, r#"<form class="iedit fields""#, "</form>");
    assert!(form.starts_with(r#"<form class="iedit fields" data-id="12" data-version="4" data-op="set">"#), "{form}");
    let names: Vec<&str> = attr_all(form, r#"name=""#).into_iter().filter(|n| !n.is_empty() && n.chars().all(word)).collect();
    // 본문은 정보 표 밖 「본문」 카드에 선다(2026-12-17). 칸은 이름으로 찾으므로(edit.js 의 fields) 차례는 상관없다
    // 반복 칸은 값이 없으면 끝의 「+ 반복」 칩이다(끝내면 다음 회차가 생기는 반복 할 일)
    assert_eq!(names, ["title", "day", "project_id", "tag_list", "repeat", "body"]);
    has(
        form,
        r#"<label>반복 <button type="button" class="val empty">없음</button><input type="text" name="repeat" maxlength="60" value="""#,
    );
    let select = between(form, r#"<select name="project_id" hidden>"#, "</select>").unwrap();
    assert_eq!(optgroups(select), ["프로젝트", "거래처", "저장소"]);
    // re.findall(r'<option value="(\d*)"( selected)?>', select)[:2]
    let options: Vec<(&str, &str)> = select
        .match_indices(r#"<option value=""#)
        .filter_map(|(i, _)| {
            let r = &select[i + r#"<option value=""#.len()..];
            let d = r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len());
            let rest = r[d..].strip_prefix('"')?;
            let sel = if rest.starts_with(" selected>") { " selected" } else { "" };
            rest[sel.len()..].starts_with('>').then(|| (&r[..d], sel))
        })
        .take(2)
        .collect();
    assert_eq!(options, [("", ""), ("1", " selected")]);
    in_order(
        &body,
        &[
            &format!("{TITLE_H1}API 붙이기</h1>"),
            bar,
            r#"<form class="iedit fields""#,
            "<h2>본문 ",
            r#"<div class="val md" tabindex="0" role="button" aria-label="본문 수정">"#,
            r#"<textarea id="ibody-12" name="body""#,
            "</form>",
            "작업일지",
        ],
    );
    has(&body, r#"<label class="ttl" hidden>제목 "#); // 정보 칸의 제목 줄은 숨겨 둔다(큰 제목이 대신 눌린다)
    hasnt(&body, r#"<details id="iedit""#);
    // 본문 카드는 하나뿐이고, 본문이 표의 한 줄(label)로 들어가지 않는다
    assert_eq!(body.matches("<h2>본문").count(), 1, "{body}");
    hasnt(&body, r#"<label for="ibody-12">"#);
    // 값 없는 줄은 끝의 칩 줄에 모인다. 빈 본문도 그 줄의 칩이다
    let bare = Web::start(task_page_routes(json!({"body": "", "tags": [], "day": null}))).main("/item/12");
    let adds = whole(&bare, r#"<div class="adds">"#, "</div>");
    in_order(
        adds,
        &["<label>날짜 ", r#"<label for="ibody-12">본문 <button type="button" class="val empty">없음</button>"#, "<label>태그 "],
    );
    hasnt(&bare, "<h2>본문");
    // 값이 다 있는 할 일의 칩 줄에는 반복만 남고, 반복 할 일은 칩 줄이 없다
    let only = whole(&body, r#"<div class="adds">"#, "</div>");
    assert_eq!(only.matches("<label").count(), 1, "{only}");
    has(only, "<label>반복 ");
    let weekly = Web::start(task_page_routes(json!({"repeat": {"every": "week", "days": [1]}}))).main("/item/12");
    has(
        &weekly,
        r#"<label>반복 <button type="button" class="val">매주 월</button><input type="text" name="repeat" maxlength="60" value="매주 월" "#,
    );
    hasnt(&weekly, r#"<div class="adds">"#);
    // 완료한 일은 다시 열기·취소, 버린 일은 다시 열기만. 판을 모르면 단추도 칸도 그리지 않는다
    for (status, want) in [("done", vec![("reopen", "다시 열기"), ("drop", "할 일 취소")]), ("cancelled", vec![("reopen", "다시 열기")])]
    {
        let w = Web::start(task_page_routes(json!({"status": status})));
        assert_eq!(iops(&w.body("/item/12")), want, "{status}");
    }
    let w = Web::start(task_page_routes(json!({"version": null})));
    hasnt(w.body("/item/12"), r#"class="iacts""#);
    hasnt(w.body("/item/12"), r#"class="iedit fields""#);
    // 지금 든 프로젝트가 열린 목록에 없으면(보류 등) 끝에 골라 둔 채로 붙인다
    let stray = text(Calls::new().ok("pages.project_select", json!([{"project_id": 99, "project": "보류한 일"}, edit_projects()])));
    assert!(stray.ends_with(r#"<option value="99" selected>보류한 일</option></select>"#), "{stray}");
}

/// node 를 부르던 가운데(날짜 칸 비우기 단추를 눌러 보내기)는 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_date_fields_clear_and_phone_form() {
    // 마감과 할 일 날짜 곁의 「비우기」. 휴대폰 날짜 고르개에 비우는 단추가 없을 때가 있다
    let mut c = Calls::new();
    let head = with(&project()["project"], json!({"status": "진행중"}));
    has(
        text(c.ok("pages.pedit_form", json!([head, []]))),
        r#"<label>마감 <button type="button" class="val empty">없음</button><span class="dayf" hidden><input type="date" name="due" value=""><button type="button" class="clear">비우기</button></span></label>"#,
    );
    // 프로젝트의 「저장소」 칸: 적힌 저장소를 쉼표로 이어 보이고, 없으면 「+ 저장소」 칩이다
    has(
        text(c.ok("pages.pedit_form", json!([with(&head, json!({"props": {"저장소": ["o/a", "o/b"]}})), []]))),
        r#"<label>저장소 <button type="button" class="val">o/a, o/b</button><input type="text" name="repos" maxlength="500" placeholder="owner/name, 쉼표로 여러 개" value="o/a, o/b" hidden></label>"#,
    );
    let event = with(
        &item(60, "원장님 미팅", json!({"kind": "event", "status": "active", "day": AT})),
        json!({"project_id": null, "body_parts": 1, "body_part": 1}),
    );
    // 일정 날짜는 지울 수 없다. 비우기는 여러 날 일정의 끝 날짜에만 있다
    let form = text(c.ok("pages.iedit_form", json!([event])));
    has(&form, r#"<input type="date" name="day" value="2026-10-29" hidden>"#.replace("2026-10-29", AT));
    has(
        &form,
        r#"<label>끝 날짜 <button type="button" class="val empty">없음</button><span class="dayf" hidden><input type="date" name="end_day" value=""><button type="button" class="clear">비우기</button></span></label>"#,
    );
    assert_eq!(form.matches("비우기").count(), 1);
    // 반복 칸(055)은 일정에만 있고 한 줄 글로 고친다. 뺀 날이 있으면 날마다 되살리는 단추가 붙는다
    has(
        &form,
        r#"<label>반복 <button type="button" class="val empty">없음</button><input type="text" name="repeat" maxlength="60" value="" placeholder="매주 월수 | 12/31까지" hidden></label>"#,
    );
    assert!(!form.contains("data-occ"));
    let weekly = with(&event, json!({"repeat": {"every": "week", "days": [1, 3], "skip": ["2026-11-04"]}}));
    let form = text(c.ok("pages.iedit_form", json!([weekly])));
    has(
        &form,
        r#"<label>반복 <button type="button" class="val">매주 월수</button><input type="text" name="repeat" maxlength="60" value="매주 월수" "#,
    );
    has(
        &form,
        r#"<div class="occ"><span class="m">제외한 날</span> <button type="button" data-occ="unskip" data-id="60" data-day="2026-11-04">11/4(수) 복원</button><p class="occsaid" role="status"></p></div>"#,
    );
    // 막힌 일만 「막힘 종류」를 고른다. 값은 작업 칸 kind 다
    let stuck = |props: Value| {
        with(
            &item(61, "막힌 일", json!({"status": "blocked", "props": props})),
            json!({"project_id": null, "body_parts": 1, "body_part": 1}),
        )
    };
    has(
        text(c.ok("pages.iedit_form", json!([stuck(json!({"blocked_on": "규칙 둘", "kind": "decision"}))]))),
        r#"<label>막힘 종류 <button type="button" class="val">결정 대기</button><select name="wkind" hidden><option value="">막힘</option><option value="hold">보류</option><option value="decision" selected>결정 대기</option></select></label>"#,
    );
    has(
        text(c.ok("pages.iedit_form", json!([stuck(json!({}))]))),
        r#"<button type="button" class="val">막힘</button><select name="wkind" hidden><option value="" selected>막힘</option>"#,
    );
    let open = with(
        &item(62, "남은 일", json!({"status": "todo", "props": {"kind": "hold"}})),
        json!({"project_id": null, "body_parts": 1, "body_part": 1}),
    );
    hasnt(text(c.ok("pages.iedit_form", json!([open]))), "wkind");
    let w = Web::start(task_page_routes(json!({})));
    let body = w.body("/item/12");
    // iOS 가 칸을 눌러도 확대하지 않게. 노트 본문의 읽는 모양도 쓰는 칸과 같은 크기로 맞춘다
    has(css_of(&body), "@media (pointer:coarse){main :is(input,select,textarea,.doc .val.md,.card>.val.md){font-size:16px!important}}");
}

#[test]
fn editor_test_design_tokens() {
    // 글자 크기·모서리는 :root 토큰만 쓴다. 숫자를 새로 쓰면 이 시험이 잡는다
    let css = page_css();
    let fs: Vec<String> = ["xs", "s", "m", "l", "xl", "read", "input"].iter().map(|k| format!("var(--fs-{k})")).collect();
    let sizes: Vec<&str> = css_values(&css, "font-size:").into_iter().filter(|s| !fs.iter().any(|f| f == s)).collect();
    // 본문 속 제목(.md h3~h6)만 em 이다. 본문 크기가 자리마다 달라 그 위에 얹는다(1em, 1.3em, 1.15em)
    // 탭이 많은 모듈의 탭 줄(.seg.even)은 폰 폭에 맞춰 xs 와 s 사이에서 줄어든다
    assert_eq!(sizes, [".6em", "1.15em", "1.3em", "16px!important", "1em", "clamp(var(--fs-xs),3.4vw,var(--fs-s))"]);
    let r: Vec<String> = ["xs", "s", "m", "l", "pill"].iter().map(|k| format!("var(--r-{k})")).collect();
    let radii: Vec<&str> = css_values(&css, "border-radius:").into_iter().filter(|s| !r.iter().any(|f| f == s)).collect();
    assert_eq!(radii, ["0", "50%", "inherit"]);
    for k in ["--fs-xs:12px", "--fs-xl:24px", "--r-m:8px", "--sp-1:4px", "--sp-5:24px"] {
        has(&css, k);
    }
    // 따로 꾸미지 않은 단추(시스템의 「복원 점검」)도 테두리 단추다
    has(
        &css,
        "button{font:inherit;font-size:var(--fs-s);font-weight:500;min-height:var(--ctl);padding:0 var(--sp-3);border:1px solid var(--line-1);border-radius:var(--r-m);",
    );
    // 주 단추 색을 칠하는 규칙의 고르개. 공용 `button.pri` 하나로 칠하고, 루틴의 저장만 제 규칙(바뀐 때만 칠함)이 있어 따로 적는다
    let rule = "{background:var(--action);border-color:var(--action);color:var(--on-action);font-weight:500}";
    let primary: Vec<&str> = css.match_indices(rule).map(|(at, _)| &css[css[..at].rfind(['{', '}']).map_or(0, |i| i + 1)..at]).collect();
    assert_eq!(primary, ["button.pri", "form.routine .save,.card.picking .bulk .dest button:first-child"]);
}

/// 지우는 단추는 맨 아래 한 줄에 모은다(2026-11-09). 노트·일정의 「삭제」가 제목 밑에 혼자, 「기록 지우기」「완전 삭제」가
/// 다음 줄에 있었다. 할 일의 「완료」「취소」는 자주 누르는 주 단추라 제목 밑에 그대로 둔다.
/// 노트는 문서형 한 칼럼이 되면서(2026-11-22) 지우는 단추를 제목 옆 「⋯」 메뉴에 모은다.
#[test]
fn editor_test_toss_buttons_sit_at_the_bottom() {
    let w = Web::start(task_page_routes(json!({})));
    let note = w.main("/item/42");
    in_order(
        &note,
        &[
            &format!(r#"<div class="dochead">{TITLE_H1}회고</h1>"#),
            r##"<details class="dmenu"><summary aria-label="더보기" title="더보기"><svg class="i" aria-hidden="true"><use href="#i-ellipsis"/></svg></summary><div class="menu"><a class="olds" href="/item/42?old=0">버전 관리</a><button type="button" class="print">인쇄</button><button type="button" class="shr">공유</button><p class="gets"><span>파일로 받기</span><a href="/item/42/export?format=docx">워드</a><a href="/item/42/export?format=pdf">PDF</a><a href="/item/42/export?format=epub">EPUB</a><a href="/item/42/export?format=txt">txt</a><a href="/item/42/export?format=md">md</a></p><span class="h">지우기</span><div class="iacts""##,
            r#"<button type="button" data-iop="drop">삭제<small>목록에서 숨김 | 복원 가능</small></button>"#,
            r#"<div class="wipe""#,
            r#"<button type="button" data-wipe="clear">기록 지우기<small>변경 기록만 지움 | 노트는 남음</small></button>"#,
            r#"<button type="button" class="bad" data-wipe="purge">완전 삭제<small>되돌릴 수 없음 | 제목 입력 필요</small></button>"#,
            r#"<div class="sheet doc">"#,
        ],
    );
    hasnt(&note, r#"class="tail""#);
    hasnt(note.split(r#"<div class="sheet doc">"#).nth(1).unwrap(), r#"class="iacts""#);
    let task = w.main("/item/12");
    in_order(
        &task,
        &[
            &format!("{TITLE_H1}API 붙이기</h1>"),
            r#"<div class="iacts""#,
            r#"<div class="sheet">"#,
            r#"<div class="tail"><div class="wipe""#,
        ],
    );
}

/// 노트 한 건은 카드 없이 한 칼럼이다(2026-11-22). 속성은 제목 아래 접힌 한 줄, 본문·연결이 그 아래로 잇는다.
/// 빈 본문은 빈 본문 안내 대신 쓰는 칸이 바로 열려 있다.
#[test]
fn editor_test_note_page_is_one_column() {
    let w = Web::start(task_page_routes(json!({})));
    let note = w.main("/item/42");
    in_order(
        &note,
        &[
            r#"<div class="sheet doc"><form class="iedit doc fields""#,
            r#"<label class="ttl" hidden>"#,
            r#"</label><p class="said" role="status"></p><div class="docbody"><div class="val md" tabindex="0" role="button" aria-label="본문 수정">"#,
            r#"<textarea name="body" rows="16" maxlength="40000" placeholder="여기에 쓰기 시작 | [[ 로 연결 | / 로 명령" hidden>"#,
            // 속성, 목차, 연결은 본문 뒤 곁 칸에 모인다(넓은 화면은 오른쪽 칸, 좁으면 CSS 가 속성을 본문 위로 올린다)
            r#"<aside class="rail" id="rail" aria-label="노트 정보"><details class="props"><summary><span class="m">"#,
            // 태그 칩은 그 태그의 노트 목록으로 가는 링크다
            r#"<a class="tag" href="/notes?tag=%ED%9A%8C%EA%B3%A0">회고</a>"#,
            r#"</summary><div class="pbox">"#,
            "<label>태그 ",
            r#"<h2>연결 <span class="c">"#,
            "</aside></form>",
        ],
    );
    hasnt(&note, "<h2>정보");
    hasnt(&note, "<h2>본문");
    let w = Web::start(
        task_page_routes(json!({}))
            .set("/item?id=42", with(&said(), json!({"project_id": null, "body": "", "body_parts": 1, "body_part": 1}))),
    );
    let empty = w.main("/item/42");
    has(&empty, r#"<div class="val md empty" hidden tabindex="0" role="button" aria-label="본문 수정">눌러서 쓰기 시작</div>"#);
    has(&empty, r#"placeholder="여기에 쓰기 시작 | [[ 로 연결 | / 로 명령">"#);
    hasnt(&empty, "본문이 없어요");
    // 할 일 화면은 그대로 정보 카드다
    has(w.main("/item/12"), "<h2>정보");
}

/// 노트 목차, 백링크 문맥, 링크 없는 언급(2026-12-08). 맨 바깥 제목이 셋 이상이면 본문 위에 접힌 "목차", 제목에는 id 가 붙어
/// 목차와 `[[#절]]` 이 그리로 간다. 들어오는 연결은 상대 본문에서 이 노트를 부른 줄(ctx)을 표기를 떼고 한 줄 붙인다.
#[test]
fn editor_test_note_toc_and_backlink_context() {
    let body = "# 하나\n\n글\n\n## 둘 **굵게**\n\n### 셋\n\n[[#하나]]";
    let links = json!({"out": [], "in": [{"id": 9, "kind": "mention", "label": "언급됨", "props": {}, "ctx": [{"text": "- 회의에서 [[회고#하나|이것]] 을 **정함**", "hits": [[7, 19]]}], "ctx_count": 1,
                                          "item": {"id": 7, "kind": "note", "title": "부른 노트", "status": "active", "aliases": []}}]});
    let w = Web::start(
        task_page_routes(json!({}))
            .set("/item?id=42", with(&said(), json!({"project_id": null, "body": body, "body_parts": 1, "body_part": 1})))
            .set("/links?id=42", links),
    );
    let note = w.main("/item/42");
    in_order(
        &note,
        &[
            r#"</label><p class="said" role="status"></p><div class="docbody">"#,
            r#"<h3 data-l="0" id="하나">하나</h3>"#,
            r#"<h4 data-l="4" id="둘-굵게">둘 <strong>굵게</strong></h4>"#,
            r##"<p data-l="8"><a href="#하나">하나</a></p>"##,
            r##"<details class="toc"><summary><svg class="i" aria-hidden="true"><use href="#i-list"/></svg>목차<span class="m">3</span></summary><ol><li class="t1"><a href="#하나">하나</a></li><li class="t2"><a href="#둘-굵게">둘 굵게</a></li><li class="t3"><a href="#셋">셋</a></li></ol></details>"##,
            r#"<a href="/item/7">부른 노트</a> <span class="m">메모</span><span class="ctx">회의에서 <mark>이것</mark> 을 정함</span></li>"#,
            r#"<details class="umen" data-id="42"><summary>링크 없는 언급</summary><ul class="wait" aria-label="불러오는 중">"#,
            r#"</ul><ul></ul><p class="said" role="status"></p></details>"#,
        ],
    );
    // 링크 없는 언급은 노트의 연결 카드에만 있다(할 일에는 없음)
    hasnt(w.main("/item/12"), r#"class="umen""#);
    // 제목이 둘뿐이면 목차가 없다
    let w = Web::start(
        task_page_routes(json!({}))
            .set("/item?id=42", with(&said(), json!({"project_id": null, "body": "# 가\n\n## 나", "body_parts": 1, "body_part": 1}))),
    );
    hasnt(w.main("/item/42"), r#"class="toc""#);
}

/// 작업일지(log)는 노트처럼 문서 모양으로 고친다(2026-12-07, 091 뒤). 제목, 본문, 태그, 삭제, 옛 판은 되고
/// 고정과 공유는 노트만이다. 지우기 안내는 작업일지라고 적는다.
#[test]
fn editor_test_log_page_edits_like_a_note() {
    let log = with(
        &said(),
        json!({"kind": "log", "tags": ["작업일지"], "project_id": null, "body": "버튼 고침", "body_parts": 1, "body_part": 1}),
    );
    let page = Web::start(task_page_routes(json!({})).set("/item?id=42", log)).main("/item/42");
    in_order(
        &page,
        &[
            r#"<div class="dochead"><h1 class="ttl" tabindex="0" role="button" aria-label="제목 수정">"#,
            r#"<a class="olds" href="/item/42?old=0">버전 관리</a><button type="button" class="print">인쇄</button><span class="h">지우기</span>"#,
            r#"data-kind="log"><button type="button" data-iop="drop">삭제"#,
            r#"<div class="wipe" data-id="42" data-kind="log"><button type="button" data-wipe="clear">기록 지우기<small>변경 기록만 지움 | 작업일지는 남음</small>"#,
            r#"<div class="sheet doc"><form class="iedit doc fields""#,
            r#"<textarea name="body" rows="16" maxlength="40000""#,
            "<label>태그 ",
        ],
    );
    hasnt(&page, r#"class="shr""#);
    hasnt(&page, r#"class="share"#);
    hasnt(&page, r#"data-iop="pin""#);
}

/// 노트 본문 첫 줄 「# 제목」이 제목과 같으면 읽기 모양에서는 빼고(쓰는 칸에는 남김), 다르면 그대로 보인다(2026-12-07).
#[test]
fn editor_test_note_title_line_shows_once() {
    let page = |title: &str, body: &str| {
        let note = with(&said(), json!({"title": title, "project_id": null, "body": body, "body_parts": 1, "body_part": 1}));
        Web::start(task_page_routes(json!({})).set("/item?id=42", note)).main("/item/42")
    };
    let same = page("회의 메모", "# 회의 메모\n\n- [ ] 하나");
    has(&same, r#"<h1 class="ttl" tabindex="0" role="button" aria-label="제목 수정">회의 메모</h1>"#);
    hasnt(&same, "<h3");
    has(&same, r#"data-line="2""#); // 줄을 비우기만 해서 할 일 상자의 원문 줄 번호는 그대로
    has(&same, "# 회의 메모\n"); // 쓰는 칸에는 첫 줄이 남는다
    let only = page("회의 메모", "# 회의 메모");
    has(&only, r#"<div class="val md empty" hidden"#);
    let differ = page("다른 제목", "# 회의 메모\n본문");
    has(&differ, "<h3");
}

#[test]
fn editor_test_item_pages_mark_their_menu() {
    // 할 일·노트·일정 한 건 페이지는 그 종류의 메뉴(옆줄과 폰 아래 탭)를 지금 자리로 보인다
    let w = Web::start(task_page_routes(json!({})));
    for (path, href) in [("/item/12", "/tasks"), ("/item/42", "/retro")] {
        let body = w.body(path);
        // re.findall(r'<a href="([^"]*)" class="on" aria-current="page">', nav)
        let nav = nav_of(&body);
        let on: Vec<&str> = nav
            .match_indices(r#"<a href=""#)
            .filter_map(|(i, _)| {
                let r = &nav[i + r#"<a href=""#.len()..];
                let h = r.find('"')?;
                r[h..].starts_with(r#"" class="on" aria-current="page">"#).then(|| &r[..h])
            })
            .collect();
        assert_eq!(on, [href, href], "{path}");
    }
}

/// node 를 부르던 앞쪽(보내는 동안 aria-busy)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_busy_forms_and_phone_rules() {
    let css = page_css();
    has(&css, r#"[aria-busy="true"]{opacity:.55;cursor:progress;transition:opacity .15s .25s}"#);
    let phone = css.split_once("@media (max-width:767px){").unwrap().1;
    for rule in [
        ".arr .lbl{display:none}",
        ".arr:has(.lbl){font-size:var(--fs-l)}",
        "body.board main{padding-top:calc(1em + env(safe-area-inset-top, 0px))}",
    ] {
        has(phone, rule);
    }
    // 「더보기」는 바깥을 누르거나 Esc 로 닫힌다
    let w = Web::start(board());
    for path in ["/", "/tasks", "/notes"] {
        assert!(script_of(&w.body(path)).contains(MORE_CLOSE), "{path}");
    }
    has(script_of(&w.body("/nope")), MORE_CLOSE); // 없는 페이지도 탭 막대를 쓴다
}

#[test]
fn editor_test_list_pages_say_title_once() {
    // 페이지 제목과 같은 말의 카드 제목은 없다. 수는 머리 줄에(page_head), 카드는 제목 줄 없이
    let w = Web::start(editor_routes());
    for (path, title, kind) in [("/tasks", "할 일", "task"), ("/inbox", "인박스", "inbox"), ("/notes", "노트", "note")] {
        let main = w.main(path);
        // ^<div class="head"><h1>{title}</h1> <span class="c">[^<]+</span></div>
        let head = main
            .strip_prefix(&format!(r#"<div class="head"><h1>{title}</h1> <span class="c">"#))
            .unwrap_or_else(|| panic!("{path}: {main}"));
        let n = head.find('<').unwrap_or(head.len());
        assert!(n > 0 && head[n..].starts_with("</span></div>"), "{path}: {main}");
        hasnt(&main, format!("<h2>{title} <span"));
        has(&main, format!(r#"<section class="card {kind}">"#));
    }
    // 「봇이 한 일」은 하루 화면이 됐다(2026-11-14). 머리 줄은 전날 화살표와 날짜이고, 제목과 같은 말의 카드 제목은 여전히 없다
    let bots = w.main("/bots");
    assert!(bots.starts_with(r#"<div class="head"><a class="arr" href="/bots?day="#) && bots.contains("</a><h1>"), "{bots}");
    hasnt(&bots, "<h2>봇이 한 일 <span");
    has(&bots, r#"<section class="card bot">"#);
    // 「분류」는 넷을 아우르는 이름이라(2026-11-09) 머리 줄 수가 고른 탭의 수와 겹치고 전체 수처럼 읽혔다. 수는 탭에만 둔다
    let kinds = w.main("/projects");
    assert!(kinds.starts_with(r#"<div class="head"><h1>분류</h1></div>"#), "{kinds}");
    hasnt(&kinds, "<h2>분류 <span");
    has(&kinds, r#"<section class="card project">"#);
    let status = w.main("/status");
    // 메뉴 이름과 같은 제목, 카드는 「상태」. 제목 옆은 전체 상태 알약(2026-12-07)
    assert!(status.starts_with(r#"<div class="head"><h1>시스템</h1></div>"#), "{status}");
    has(&status, r#"<h2>상태 <span class="c"></span></h2>"#);
    // 목록 줄: 카드 안 링크는 마우스를 올릴 때만 밑줄, 그냥 목록도 점 없이 칸 줄(둘 다 노트 본문 .md 안은 빼고), 기호 없는 줄은 기호 칸을 접는다
    let css = page_css();
    for rule in [
        ".card a:not(:where(.md *)){color:inherit;text-decoration:none;text-underline-offset:3px} @media (hover:hover){.card a:not(:where(.md *)):hover{text-decoration:underline}}",
        ":is(.card,.card details)>ul:not([class],:where(.md *)){list-style:none;margin:0;padding:0}",
        ":is(.sheet,.grid.daily) ul.log>li:has(>span:first-child:empty){grid-template-columns:0 minmax(0,1fr) auto}",
    ] {
        has(&css, rule.replace("} @media", "}@media"));
    }
}

#[test]
fn editor_test_phone_tabs_carry_every_link() {
    // 폰 아래 탭 막대: 대시보드·할 일·일정·노트와 「더보기」. 위 메뉴의 링크가 모두 둘 중 한 곳에 있다
    let w = Web::start(board());
    let four = ["/", "/tasks", "/events", "/notes"];
    for path in PAGES {
        let body = w.body(path);
        let nav = nav_of(&body);
        // re.findall(r'<a href="([^"]*)" class="[^"]*"(?: aria-current="page")?>', 탭 앞)
        let up = nav.split(r#"<div class="nfoot""#).next().unwrap();
        let top: Vec<&str> = up
            .match_indices(r#"<a href=""#)
            .filter_map(|(i, _)| {
                let r = &up[i + r#"<a href=""#.len()..];
                let h = r.find('"')?;
                let rest = r[h..].strip_prefix(r#"" class=""#)?;
                let rest = &rest[rest.find('"')? + 1..];
                let rest = rest.strip_prefix(r#" aria-current="page""#).unwrap_or(rest);
                rest.starts_with('>').then(|| &r[..h])
            })
            .collect();
        let bar = between(nav, r#"<div class="tabs" role="navigation" aria-label="아래 메뉴">"#, r#"<details class="more"#).unwrap();
        let more = between(nav, r#"<div class="menu">"#, "</div>").unwrap();
        let main = attr_all(bar, r#"<a href=""#);
        assert_eq!(main, four, "{path}");
        let all: Vec<&str> = main.into_iter().chain(attr_all(more, r#"<a href=""#)).collect();
        // 「더보기」 안은 인박스·기억·원고가 먼저고 나머지는 위 메뉴 순서다
        let first = ["/inbox", "/memory", "/write"];
        let rest: Vec<&str> = top.into_iter().filter(|h| !four.contains(h)).collect();
        let want: Vec<&str> = four
            .into_iter()
            .chain(rest.iter().copied().filter(|h| first.contains(h)))
            .chain(rest.iter().copied().filter(|h| !first.contains(h)))
            .collect();
        assert_eq!(all, want, "{path}");
    }
    let body = w.body("/tasks");
    let tasks = nav_of(&body).split_once(r#"<div class="tabs""#).unwrap().1;
    has(
        tasks,
        format!(
            r#"<a href="/tasks" class="on" aria-current="page">{}할 일</a><a href="/events">{}일정</a>"#,
            nav_icon("/tasks"),
            nav_icon("/events")
        ),
    );
    let body = w.body("/status");
    let status = nav_of(&body).split_once(r#"<div class="tabs""#).unwrap().1;
    has(status, format!(r#"<details class="more on"><summary>{}더보기</summary>"#, icon("ellipsis"))); // 지금 페이지가 「더보기」 안이면 「더보기」가 진하다
    has(status, format!(r#"<a href="/status" class="on" aria-current="page">{}시스템</a>"#, nav_icon("/status")));
    let css = page_css();
    let (wide, phone) = split_own(&css, "@media (max-width:767px){");
    has(wide, ".tabs{display:none}");
    for rule in [
        "body.board .tabs{display:grid;grid-auto-flow:column;grid-auto-columns:minmax(0,1fr);position:fixed;",
        "padding-bottom:env(safe-area-inset-bottom, 0px)",
        "body.board #undo{bottom:calc(52px + 1em",
        // 지금 탭은 진한 글자. 흐린 탭 기본 규칙(body.board .tabs>a)보다 세게 써야 색이 묻히지 않는다
        "body.board .tabs>a.on,body.board .tabs .more.on>summary{color:var(--text-1);font-weight:500}",
    ] {
        has(phone, rule);
    }
}

/// node 를 부르던 뒤쪽(이 프로젝트로 할 일 더하기)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_project_page_adds_to_itself() {
    let w = Web::start(editor_routes());
    let body = w.main("/project/2");
    let card = card_of(&body, "task");
    let b = tag(&card, r#"<form class="add fields""#);
    assert!(b.ends_with(r#" data-pid="2" data-pname="가계 부">"#), "{b}");
    has(&body, r#"placeholder="이 프로젝트에 할 일 추가 | 내일 초안""#);
}

#[test]
fn editor_test_project_info_hides_empty_rows() {
    let w = Web::start(editor_routes());
    let info = card_of(&w.main("/project/2"), "project");
    // re.findall(r'<p><span class="m">([^<]+)</span>', info)
    let shown: Vec<&str> =
        between_all(&info, r#"<p><span class="m">"#, "</span>").into_iter().filter(|s| !s.is_empty() && !s.contains('<')).collect();
    assert_eq!(shown, ["종류"]);
}

#[test]
fn editor_test_bulk_bar_only_on_today_with_two_carried() {
    let w = Web::start(editor_routes().set(DAY_PATH, bulk_day()));
    let bar = concat!(
        r#"<div class="bulk"><button type="button" class="pick" aria-pressed="false">밀린 일 5개 선택해서 옮기기</button><span class="dest">"#,
        r#"<button type="button" data-to="2026-10-29" data-said="오늘로 옮겼어요">오늘로</button>"#,
        r#"<button type="button" data-to="2026-10-30" data-said="내일(10/30)로 옮겼어요">내일로</button>"#,
        r#"<button type="button" data-to="2026-11-02" data-said="다음 주 월요일(11/2)로 옮겼어요">다음 주 월요일로</button>"#,
        r#"<button type="button" data-to="" data-said="날짜 없음으로 바꿨어요">날짜 없음</button>"#,
        r#"<button type="button" data-to="drop" data-said="취소했어요">할 일 취소</button></span></div>"#
    );
    let at = format!("/?at={AT}");
    in_order(&card_of(&w.main(&at), "task"), &[bar, r#"<ul class="log">"#]);
    let w = Web::start(editor_routes().set(DAY_PATH, with(&bulk_day(), json!({"today": "2026-10-30"}))));
    hasnt(w.body(&at), r#"class="bulk""#);
    let w = Web::start(editor_routes());
    hasnt(w.body(&at), r#"class="bulk""#);
    for path in [format!("/?at={DAY27}"), format!("/?view=week&at={AT}"), format!("/?view=month&at={AT}"), "/tasks".into(), "/inbox".into()]
    {
        assert!(!w.body(&path).contains(r#"class="bulk""#), "{path}");
    }
    // 묶음 줄 단추는 기본 단추 모양을 그대로 쓴다(2026-11-26). 고르는 단추만 밀린 일 색이다
    has(css_of(&w.body("/")), ".bulk .pick{color:var(--c-carry);border-color:currentColor}");
    hasnt(css_of(&w.body("/")), ".bulk button{");
}

/// 오늘 할 일 카드는 밀린 일을 앞 5개만 펴 두고 나머지는 「밀린 일 N개 더보기」 스위치 뒤에 둔다(2026-12-30).
/// 차례는 많이 미룬 것, 오래된 것 먼저다. 접은 줄도 HTML 에는 남아 옮기기로 고르면 다 보인다(CSS).
#[test]
fn editor_test_late_rows_fold_after_five() {
    let late = |id: i64, day: &str, moves: i64| ptask(id, &format!("밀린 일 {id}"), day, json!({"moves": moves}));
    let day = period(
        AT,
        None,
        None,
        json!({"tasks": [late(41, "2026-10-28", 0), late(42, "2026-10-21", 0), late(43, "2026-10-27", 2), late(44, "2026-10-22", 0),
                         late(45, "2026-10-26", 0), late(46, "2026-10-23", 0), late(47, "2026-10-25", 0), ptask(48, "오늘 할 일", AT, json!({}))]}),
    );
    let w = Web::start(editor_routes().set(DAY_PATH, day));
    let card = card_of(&w.main(&format!("/?at={AT}")), "task");
    let ids = |class: &str| -> Vec<String> {
        between_all(&card, &format!(r#"<li class="{class}" data-id=""#), r#"""#).into_iter().map(str::to_owned).collect()
    };
    assert_eq!(ids("carried"), ["43", "42", "44", "46", "47"], "미룸 수가 많은 것, 날짜가 이른 것부터 다섯 개를 편다");
    assert_eq!(ids("tuck carried"), ["45", "41"]);
    assert_eq!(ids("open"), ["48"], "오늘 할 일은 접지 않는다");
    in_order(
        &card,
        &[
            "밀린 일 7개 선택해서 옮기기",
            r#"<ul class="log">"#,
            r#"<details id="late-more" class="moresw"><summary>밀린 일 2개 더보기</summary></details>"#,
        ],
    );
    let css = css_of(&w.body("/"));
    has(&css, ".card.task:not(.picking):has(details#late-more:not([open])) li.tuck{display:none}");
    has(css, ".card.picking details#late-more{display:none}");
    // 다섯 개 이하이거나 다른 날에는 접지 않는다
    let w = Web::start(editor_routes().set(DAY_PATH, bulk_day()));
    hasnt(card_of(&w.main(&format!("/?at={AT}")), "task"), "late-more");
    hasnt(w.body(&format!("/?view=week&at={AT}")), r#"class="tuck"#);
}

/// node 를 부르던 뒤쪽(고치면 저장 단추가 켜짐)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_routine_page_titles_once_and_lights_save_when_changed() {
    let setting = |key: &str, label: &str, days: Value, since: &str, state: &str| json!({"key": key, "label": label, "days": days, "state": state, "since": since, "cells": ["none"]});
    let settings = json!({"today": AT, "from": AT, "to": AT, "version": 7,
        "routines": [setting("r1", "피아노", json!([1, 5]), "2026-10-15", "active"), setting("r2", "산책", json!([1, 2, 3, 4, 5, 6, 7]), "2026-09-14", "active"),
                     setting("r3", "줄넘기", json!([]), "2026-10-22", "paused"), setting("r4", "걷기", json!([]), "2026-10-20", "ended")]});
    let w = Web::start(editor_routes().set("/routines", settings));
    let main = w.main("/routines");
    has(&main, r#"<div class="head"><h1>루틴</h1> <span class="c">"#);
    hasnt(&main, "<h2>루틴");
    has(&main, "<h2>새 루틴");
    has(page_css(), "form.routine:not(.dirty):not(.new) .save{");
}

/// node 를 부르던 뒤쪽(닫힌 줄에서 다시 열기)은 `board_editor_dom*.rs` 의 `<이름>_scene` 이다.
#[test]
fn editor_test_reopen_offered_on_closed_rows() {
    let w = Web::start(editor_routes());
    has(
        css_of(&w.body("/inbox")),
        ".editor.shut [data-op=done],.editor.shut [data-op=drop],.editor:not(.shut) [data-op=reopen]{display:none}",
    );
}

#[test]
fn editor_test_full_link_is_a_finger_target() {
    let w = Web::start(board());
    let body = w.body("/tasks");
    has(between(&css_of(&body), ".editor .full{", "}").unwrap(), "min-height:var(--ctl)");
}

#[test]
fn test_tick_shows_its_label_on_hover() {
    // 체크 단추는 기호뿐이라 마우스를 올리면 aria-label(완료·다시 열기·고르기)을 말풍선으로 보인다.
    // 글자를 attr() 로 읽으니 edit.js 가 이름을 바꾸면 말풍선도 따라간다.
    let css = page_css();
    assert!(css.contains("button.tick{position:relative}"), "자리 기준");
    assert!(css.contains(r#"@media (hover:hover){button.tick:hover::after{content:attr(aria-label);"#), "말풍선");
}

#[test]
fn test_calendar_out_chips_are_dim() {
    // 달력의 지난달·다음달 칸 일정 칩은 이번 달 칩과 구별되게 흐린 글자와 옅은 바탕으로 둔다(opacity 는 대비 검사에 걸린다).
    let css = page_css();
    assert!(css.contains(".cell.out .ev{color:var(--text-2);background:var(--fill-1)}"));
}

/// 링크 미리보기(2026-12-08). 본문의 다른 노트 링크에 마우스를 올리면 `/peek?id=` 로 그 노트의 제목, 종류, 본문 앞부분을 읽는다.
/// 앞부분은 마크다운 블록 경계에서 자르고(3블록 또는 600자까지), 없거나 지운 항목은 짧은 안내다.
#[test]
fn editor_test_link_peek() {
    let long = (1..=5).map(|n| format!("{n}번 문단 {}", "가".repeat(310))).collect::<Vec<_>>().join("\n\n");
    let w = Web::start(
        board()
            .set(
                "/item?id=7",
                item(
                    7,
                    "<b>미리</b> 노트",
                    json!({"kind": "note", "status": "active", "body_parts": 1,
                     "body": "# 머리\n\n첫 문단 [[이어진 글]] <script>x</script>\n\n```\n코드\n\n안\n```\n\n넷째 블록은 안 보임"}),
                ),
            )
            .set(
                "/links?id=7",
                json!({"out": [{"id": 1, "kind": "mention", "label": "언급", "props": {},
                                "item": {"id": 8, "kind": "note", "title": "이어진 글", "status": "active", "aliases": []}}], "in": []}),
            )
            .set("/item?id=9", item(9, "긴 노트", json!({"kind": "note", "status": "active", "body_parts": 1, "body": long})))
            .set("/links?id=9", no_links())
            .set("/item?id=10", item(10, "지운 노트", json!({"kind": "note", "status": "cancelled", "body_parts": 1, "body": "비밀 본문"})))
            .set("/links?id=10", no_links())
            .set(
                "/item?id=12",
                item(12, "취소한 일", json!({"kind": "task", "status": "cancelled", "body_parts": 1, "body": "취소한 일 본문"})),
            )
            .set("/links?id=12", no_links())
            .set(
                "/item?id=13",
                item(13, "지운 일정", json!({"kind": "event", "status": "cancelled", "body_parts": 1, "body": "일정 메모"})),
            )
            .set("/links?id=13", no_links())
            .fail("/item?id=11", 404, json!({"error": "not_found"}))
            .fail("/links?id=11", 404, json!({"error": "not_found"})),
    );
    let peek = |id: &str| {
        let (code, body) = w.get(&format!("/peek?id={id}"));
        (code, serde_json::from_str::<Value>(&body).unwrap_or(Value::Null)["html"].as_str().unwrap_or("").to_owned())
    };
    let (code, html) = peek("7");
    assert_eq!(code, 200, "{html}");
    in_order(
        &html,
        &[
            r#"<div class="peekh"><a href="/item/7">&lt;b&gt;미리&lt;/b&gt; 노트</a><span class="m">메모</span></div><div class="md">"#,
            "머리</h",
            r#"첫 문단 <a href="/item/8">이어진 글</a> &lt;script&gt;x&lt;/script&gt;"#,
            "코드\n\n안",
            r#"<p class="m peekmore"><a href="/item/7">이어서 읽기</a></p>"#,
        ],
    );
    assert!(!html.contains("넷째 블록"), "{html}");
    let (_, html) = peek("9");
    assert!(html.contains("1번 문단") && html.contains("2번 문단") && !html.contains("3번 문단") && html.contains("이어서 읽기"), "{html}");
    let (code, html) = peek("10");
    assert_eq!((code, html.as_str()), (200, r#"<p class="m">지운 항목이에요</p>"#));
    // 취소한 할 일은 휴지통이 아니라 본문을 보이고, 지운 일정은 노트처럼 짧은 안내다
    let (_, html) = peek("12");
    assert!(html.contains("취소한 일 본문") && html.contains(r#"<span class="m">할 일</span>"#), "{html}");
    assert_eq!(peek("13"), (200, r#"<p class="m">지운 항목이에요</p>"#.to_owned()));
    let (code, html) = peek("11");
    assert_eq!((code, html.as_str()), (200, r#"<p class="m">없는 항목이에요</p>"#));
    for bad in ["", "abc", "0x1", "1234567890123456789"] {
        assert_eq!(w.get(&format!("/peek?id={bad}")).0, 400, "{bad}");
    }
}
