//! 사람, 장소(088) 화면: /projects 의 사람, 장소 탭과 옆 메뉴 「사람」, 사람, 장소 페이지, 모든 프로젝트 페이지의 「언급된 글」.
//! 가짜 API 를 두고 화면을 띄워 HTTP 로 본다(`common/board.rs`).

mod common;

use common::board::*;
use common::with;
use engram_testkit::{Value, json};

fn who_row(id: i64, name: &str, subkind: &str, over: Value) -> Value {
    with(&sub(id, name, subkind), with(&json!({"type": if subkind == "person" { "사람" } else { "장소" }, "status": "활성"}), over))
}

fn mention(id: i64, item: i64, title: &str, kind: &str) -> Value {
    json!({"id": id, "kind": "mention", "props": {}, "label": "본문 언급",
           "item": {"id": item, "kind": kind, "title": title, "status": if kind == "task" { "todo" } else { "active" }}})
}

fn people() -> common::board::Routes {
    let person = |id, name, over| who_row(id, name, "person", over);
    board()
        .set(
            "/projects?subkind=person",
            json!([
                person(20, "김원장", json!({"todo": 2, "blocked": 1, "props": {"소속": 10}, "last_at": "2026-10-20T10:00:00+09:00"})),
                person(21, "박실장", json!({"last_at": "2026-10-26T10:00:00+09:00"})),
                person(22, "이대리", json!({}))
            ]),
        )
        .set(
            "/projects?subkind=person&all=1",
            json!([person(23, "옛 담당", json!({"status": "보관", "stage": "보관"})), person(20, "김원장", json!({}))]),
        )
        .set("/projects?subkind=place", json!([who_row(30, "A치과 회의실", "place", json!({}))]))
        .set(
            "/project?id=20",
            page(
                20,
                "김원장",
                json!({"project": {"id": 20, "name": "김원장", "subkind": "person", "type": "사람", "status": "활성", "stage": "진행중",
                                   "due": null, "summary": "", "props": {"소속": 10, "메모": "화요일 오전에 통화"}, "version": 3,
                                   "aliases": [], "parent": null, "children": []},
                       "todo": [item(7, "견적 보내기", json!({"project": "가계 부"}))],
                       "links": {"out": [], "in": [mention(51, 61, "12/3 월간 미팅", "note"), mention(52, 62, "통화 메모", "note"),
                                                   {"id": 53, "kind": "related", "props": {}, "label": "관련",
                                                    "item": {"id": 63, "kind": "note", "title": "관련 글", "status": "active"}}]}}),
            ),
        )
        .set("/changes?id=20&limit=20", json!([]))
        .set(
            "/project?id=30",
            page(
                30,
                "A치과 회의실",
                json!({"project": {"id": 30, "name": "A치과 회의실", "subkind": "place", "type": "장소", "status": "보관", "stage": "보관",
                                   "due": null, "summary": "", "props": {}, "version": 1, "aliases": [], "parent": null, "children": []},
                       "events": [event(70, "월간 미팅", "15:00:00")],
                       "todo": [item(8, "의자 정리", json!({"project": null}))]}),
            ),
        )
        .set("/changes?id=30&limit=20", json!([]))
        .set("/project?id=2", with(&project(), json!({"links": {"out": [], "in": [mention(54, 64, "가계부 정리 노트", "note")]}})))
}

/// 사람 탭: 최근에 이어진 사람이 위, 소속 이름, 열린 일 수, 마지막 날. 보관한 사람은 접힌 줄에 「다시 활성」으로 있다.
/// 옆 메뉴 「사람」(/people)도 같은 화면이고 그 메뉴가 켜진다.
#[test]
fn people_test_person_tab_lists_recent_first() {
    let w = Web::start(people());
    let main = w.main("/projects?kind=person");
    in_order(
        &main,
        &[
            r#"<a href="/projects?kind=person" class="on">사람 3</a>"#,
            r#"<a href="/projects?kind=place">장소 1</a>"#,
            r#"<form class="pnew fields" data-kind="person">"#,
            r#"<button class="pri">사람 만들기</button>"#,
            r#"<ul class="lrows">"#,
            r#"<a class="lr" href="/project/21" rel="noreferrer"><span class="lt">박실장</span><small>10/26</small>"#,
            r#"<a class="lr" href="/project/20" rel="noreferrer"><span class="lt">김원장</span><small>거래처 가 | 열린 일 3 | 10/20</small>"#,
            r#"<a class="lr" href="/project/22" rel="noreferrer"><span class="lt">이대리</span><svg"#,
            r#"<details id="ended"><summary>보관 1</summary>"#,
            r#"<a href="/project/23">옛 담당</a>"#,
            r#"<button type="button" data-rv="resume">다시 활성</button>"#,
        ],
    );
    hasnt(&main, "card review");
    let (code, body) = w.get("/people");
    assert_eq!(code, 200);
    let nav = body.split_once("<nav").unwrap().1.split_once("</nav>").unwrap().0;
    has(nav, r#"<a href="/people" class="on" aria-current="page">"#);
    in_order(nav, &[r#"href="/projects""#, r#"href="/people""#, r#"href="/canvas""#]);
    has(main_of(&body), r#"<a href="/projects?kind=person" class="on">사람 3</a>"#);
}

/// 사람 페이지: 활성이면 제목 옆 알약이 없고(보관만 단다), 소속 고르기 칸, 틀 칸 메모를 고치는 칸. 할 일 추가 칸은 프로젝트로 묶지 않고 이 사람에 잇는다.
/// 영역, 캔버스, 작업일지 칸이 없다. 언급한 글은 「언급된 글」에 따로 모이고 「연결」에는 남은 연결만 있다.
#[test]
fn people_test_person_page() {
    let w = Web::start(people());
    let main = w.main("/project/20");
    in_order(
        &main,
        &[
            r#"<h1 class="ttl" tabindex="0" role="button" aria-label="이름 수정">김원장</h1><div class="sheet">"#,
            r#"<select name="org" hidden><option value="">(없음)</option><option value="10" selected>거래처 가</option>"#,
            r#"<label>메모 "#,
            r#"<textarea name="memo" rows="3" maxlength="2000" hidden>화요일 오전에 통화</textarea>"#,
            r#"data-wname="김원장""#,
            r#"placeholder="이 사람과 관련된 할 일 추가 | 내일 전화""#,
            "견적 보내기",
            r#"<section class="card note"><h2>언급된 글 <span class="c">2</span>"#,
            "통화 메모",
            "12/3 월간 미팅",
            r#"<h2>연결 <span class="c">1</span>"#,
            "관련 글",
        ],
    );
    for gone in ["/canvas/20", "최근 작업일지", r#"class="areas""#, r#"data-pid="20""#, "<label>요약", "(진행중)"] {
        hasnt(&main, gone);
    }
}

/// 장소 페이지는 일정이 할 일보다 위다. 보관한 장소의 알약은 흐리다.
#[test]
fn people_test_place_page_puts_events_first() {
    let w = Web::start(people());
    let main = w.main("/project/30");
    in_order(&main, &[r#"<span class="hpill m">장소 | 보관</span>"#, "월간 미팅", "이 장소와 관련된 할 일 추가 | 내일 전화", "의자 정리"]);
    hasnt(&main, "<select name=\"org\"");
}

/// 프로젝트 페이지도 「언급된 글」 칸을 같은 부품으로 갖는다. 사람 고르기, 알약은 없다.
#[test]
fn people_test_project_page_has_said_card() {
    let w = Web::start(people());
    let main = w.main("/project/2");
    in_order(&main, &[r#"<h2>언급된 글 <span class="c">1</span>"#, "가계부 정리 노트"]);
    hasnt(&main, r#"<h2>연결 <span"#); // 빈 칸은 그리지 않는다
    has(&main, "/canvas/2");
    hasnt(&main, "hpill");
    hasnt(&main, "data-wname");
}

/// 사람 페이지의 할 일 추가 칸은 프로젝트 번호 없이 그 사람 이름을 with 로 보낸다. 친 @ 이름과 겹치면 한 번만 보낸다.
#[test]
fn people_test_person_page_add_box_links_the_person() {
    let out = common::editor_dom::scene_with(
        "/project/20",
        people(),
        r#"
            answer(c => c.url === "/edit" ? [200, {ok: true, item: {id: 90, project: null}}] : c.url === "/here" ? [200, page] : [404, {}]);
            const form = document.querySelector("form.add"), i = form.querySelector("input");
            await type(i, "견적 다시 보내기");
            await submit(form);
            await type(i, "@김원장 통화");
            await submit(form);
            return calls.filter(c => c.url === "/edit").map(c => { const {request_id, ...b} = c.body; return b; });"#,
        Value::Null,
        json!({}),
    );
    assert_eq!(
        out,
        json!([{"op": "add", "title": "견적 다시 보내기", "with": ["김원장"], "text": "견적 다시 보내기"},
               {"op": "add", "title": "김원장 통화", "with": ["김원장"], "text": "@김원장 통화"}])
    );
}
