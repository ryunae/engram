//! 영역 두 단계 화면(목업 A·B·C·D·F): 큰 영역 페이지의 「작은 영역」 줄과 이름표, 작은 영역 페이지의 큰 영역 고르기,
//! 분류 › 영역 탭의 들여쓰기와 만들기 칸, 영역 칩의 「큰 › 작은」, 저장소 탭의 영역 이름표.
//! 가짜 API 를 두고 화면을 띄워 HTTP 로 본다(`common/board.rs`). 이름은 일반 낱말이다.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

fn area(id: i64, name: &str, parent: Option<i64>) -> Value {
    with(&sub(id, name, "area"), json!({"parent_id": parent}))
}

fn areas() -> Value {
    json!([area(40, "큰 가", None), area(41, "가족", Some(40)), area(42, "큰 나", None), area(43, "작은 다", Some(42))])
}

fn area_head(id: i64, name: &str, parent: Value, children: Value) -> Value {
    with(&head(id, name), json!({"subkind": "area", "parent": parent, "children": children}))
}

fn routes() -> Routes {
    let big = area_head(
        40,
        "큰 가",
        Value::Null,
        json!([{"id": 41, "name": "가족", "subkind": "area", "status": "진행중", "stage": "진행중", "open": 3},
               {"id": 44, "name": "큰 가 프로젝트", "subkind": "project", "status": "진행중", "stage": "진행중"}]),
    );
    let small = area_head(41, "가족", json!({"id": 40, "name": "큰 가", "subkind": "area"}), json!([]));
    board()
        .set("/projects?subkind=area", areas())
        .set("/projects?subkind=area&all=1", areas())
        .set(
            "/projects?subkind=repo",
            json!([with(&sub(11, "저장소 가", "repo"), json!({"area_path": "큰 가 › 가족"})), sub(12, "저장소 나", "repo")]),
        )
        .set(
            "/project?id=40",
            page(
                40,
                "큰 가",
                json!({"project": big,
                       "todo": [item(7, "여행 짐", json!({"project": "가족 여행", "sub_area": "가족"})),
                                item(8, "바로 붙인 일", json!({"project": null, "sub_area": "가족"})),
                                item(9, "큰 가 일", json!({"project": "큰 가 프로젝트"}))]}),
            ),
        )
        .set("/changes?id=40&limit=20", json!([]))
        .set("/project?id=41", page(41, "가족", json!({"project": small})))
        .set("/changes?id=41&limit=20", json!([]))
}

/// 목업 A: 큰 영역 머리에 「작은 영역」 줄(이름과 남은 일 수). 「하위」에는 자식 영역이 없다. 할 일 이름표는 「작은 › 프로젝트」.
/// 자식을 가진 큰 영역에는 큰 영역 고르는 칸이 없다(골라도 DB 가 거절한다).
#[test]
fn area_test_big_area_page() {
    let w = Web::start(routes());
    let main = w.main("/project/40");
    has(&main, r#"<p><span class="m">작은 영역</span> <a href="/project/41">가족</a> <span class="m">남은 일 3</span></p>"#);
    has(&main, r#"<p><span class="m">하위</span> <a href="/project/44">큰 가 프로젝트</a> <span class="m">진행중</span></p>"#);
    has(&main, r#"<span class="badge sub">10/27 | 가족 &gt; 가족 여행</span>"#);
    has(&main, r#"<span class="badge sub">10/27 | 가족</span>"#);
    has(&main, r#"<span class="badge">10/27 | 큰 가 프로젝트</span>"#);
    for gone in ["select class=\"adopt\"", "<span class=\"m\">큰 영역</span>", "<span class=\"m\">상위 프로젝트</span>"] {
        hasnt(&main, gone);
    }
}

/// 목업 B: 작은 영역 머리의 「큰 영역」 줄. 고르는 칸 하나(이름이 두 번 서지 않게 링크는 없다), 모양은 양식 칸(`fields`). 후보는 「큰 영역 없음」과 부모 없는 다른 영역뿐이다
/// (자기와 남의 작은 영역은 빠진다). 「상위 프로젝트」 줄은 없다.
#[test]
fn area_test_small_area_page() {
    let w = Web::start(routes());
    let main = w.main("/project/41");
    has(
        &main,
        concat!(
            r#"<p><span class="m">큰 영역</span> <span class="upick fields" data-id="41">"#,
            r#"<select class="adopt" aria-label="큰 영역"><option value="">큰 영역 없음</option><option value="40" selected>큰 가</option>"#,
            r#"<option value="42">큰 나</option></select> <span class="said" role="status"></span></span></p>"#
        ),
    );
    hasnt(&main, "상위 프로젝트");
    hasnt(&main, r#"<option value="43""#);
}

/// 프로젝트 페이지는 그대로다: 고르는 칸, 작은 영역 줄, 긴 이름표가 없다. 「상위 프로젝트」 줄은 지금처럼 프로젝트에 선다.
#[test]
fn area_test_project_page_stays() {
    let up = with(&head(2, "가계 부"), json!({"parent": {"id": 1, "name": "engram", "subkind": "project"}}));
    let w = Web::start(routes().set("/project?id=2", with(&project(), json!({"project": up}))));
    let main = w.main("/project/2");
    has(&main, r#"<p><span class="m">상위 프로젝트</span> <a href="/project/1">engram</a></p>"#);
    for gone in ["upick", "badge sub", "작은 영역</span>", "큰 영역</span>"] {
        hasnt(&main, gone);
    }
}

/// 목업 D: 영역 칩은 큰 영역 순으로 서고, 큰 영역과 그 작은 영역은 맞붙은 한 묶음(.agrp)이다.
/// 작은 영역 칩은 제 이름만 보이고 읽어 주는 이름은 「큰 > 작은」이다.
#[test]
fn area_test_chips_join_big_and_small() {
    let w = Web::start(routes());
    let main = w.main("/project/2");
    in_order(
        &main,
        &[
            r#"data-area="40" aria-pressed="false">큰 가</button>"#,
            r#"data-area="41" aria-pressed="false" aria-label="큰 가 &gt; 가족">가족</button></span>"#,
            r#"<span class="agrp"><button type="button" class="area" data-area="42" aria-pressed="false">큰 나</button>"#,
            r#"data-area="43" aria-pressed="false" aria-label="큰 나 &gt; 작은 다">작은 다</button></span>"#,
        ],
    );
}

/// 할 일 한 장의 칩도 같다. 할 일 화면은 프로젝트 고르기 목록으로 칩을 그리니 그 목록이 큰 영역(parent_id)을 실어야 한다.
/// 작은 영역 하나에 붙은 일: 큰 영역 순으로 묶이고, 고른 작은 영역도 제 이름만 보인다. 고치기 칸(/edit?id=)이 받는 이름은 「큰 > 작은」 그대로다.
#[test]
fn area_test_task_chips_know_big_area() {
    let task = with(
        &item(42, "짐 싸기", json!({"project": null})),
        json!({"project_id": null, "body_parts": 1, "body_part": 1, "areas": [{"id": 41, "name": "가족", "link_id": 5, "parent": {"id": 40, "name": "큰 가"}}]}),
    );
    let w = Web::start(routes().set("/item?id=42", task).set("/journal?id=42", json!([])));
    let body = w.body("/item/42");
    in_order(
        &body,
        &[
            r#"data-area="40" aria-pressed="false">큰 가</button>"#,
            r#"data-area="41" data-link="5" aria-pressed="true" aria-label="큰 가 &gt; 가족">가족</button></span>"#,
            r#"<span class="agrp"><button type="button" class="area" data-area="42" aria-pressed="false">큰 나</button>"#,
            r#"data-area="43" aria-pressed="false" aria-label="큰 나 &gt; 작은 다">작은 다</button></span>"#,
        ],
    );
}

/// 목업 C: 영역 탭 만들기 줄에 큰 영역 고르는 칸(기본 「큰 영역 없음」, 후보는 맨 위 영역). 목록은 큰 영역 밑에 작은 영역을 들여 세운다.
#[test]
fn area_test_area_tab() {
    let w = Web::start(routes());
    let main = w.main("/projects?kind=area");
    has(
        &main,
        concat!(
            r#"<form class="pnew fields" data-kind="area"><input type="text" name="pname" maxlength="200" placeholder="새 영역 이름" aria-label="새 영역 이름">"#,
            r#"<select name="parent" aria-label="큰 영역"><option value="">큰 영역 없음</option><option value="40">큰 가</option><option value="42">큰 나</option></select>"#,
            r#"<button class="pri">영역 만들기</button>"#
        ),
    );
    in_order(
        &main,
        &[
            r#"<li data-move="p:40"><a class="lr" href="/project/40" rel="noreferrer"><span class="lt">큰 가</span>"#,
            r#"<li data-move="p:41" class="sub"><a class="lr" href="/project/41" rel="noreferrer"><span class="lt">가족</span>"#,
            r#"<li data-move="p:42"><a class="lr" href="/project/42" rel="noreferrer"><span class="lt">큰 나</span>"#,
            r#"<li data-move="p:43" class="sub"><a class="lr" href="/project/43" rel="noreferrer"><span class="lt">작은 다</span>"#,
        ],
    );
    // 다른 탭의 만들기 줄에는 고르는 칸이 없다
    hasnt(w.main("/projects?kind=client"), r#"name="parent""#);
}

/// 목업 F(다): 저장소 탭은 이름 옆에 영역 이름표를 단다. 다른 탭은 이름표를 묻지 않는다.
#[test]
fn area_test_repo_tab_shows_area() {
    let w = Web::start(routes());
    let main = w.main("/projects?kind=repo");
    has(&main, r#"<span class="lt">저장소 가 <small class="worg">큰 가 &gt; 가족</small></span>"#);
    has(&main, r#"<span class="lt">저장소 나</span>"#);
    w.main("/projects?kind=area");
    let asked = w.seen();
    assert_eq!(asked.iter().filter(|p| p.contains("labels=1")).count(), 1, "{asked:?}");
}

/// 브라우저에서: 작은 영역 페이지의 고르는 칸은 바꾸면 바로 `adopt` 를 보낸다(「큰 영역 없음」은 parent null).
/// DB 가 거절하면 그 자리에 까닭을 보이고 값을 되돌린다. 영역 탭 만들기 줄은 고른 큰 영역을 parent 로 보낸다.
#[test]
fn area_test_browser_pick_and_make() {
    let w = Web::start(routes());
    let (small, tab) = (w.body("/project/41"), w.body("/projects?kind=area"));
    let sent: Rc<RefCell<Vec<Value>>> = Rc::default();
    let got = sent.clone();
    let mut b = common::browser();
    let mut c = Checks::new("area_pages.rs");
    let mut p = b.page(View::new(1280, 900), move |r: &Req| match r.pathname() {
        "/project/41" | "/project/45" if r.navigation => Answer::html(&small, ""),
        "/projects" if r.navigation => Answer::html(&tab, ""),
        "/edit" if r.method == "POST" => {
            let body = r.json();
            got.borrow_mut().push(body.clone());
            // 첫 고르기는 DB 가 거절한 답(화면이 API 거절을 그대로 넘긴 모양)
            match (body["op"].as_str(), got.borrow().len()) {
                (Some("adopt"), 1) => Answer::json(400, &json!({"error": "invalid_link"})),
                (Some("adopt"), _) => Answer::json(200, &json!({"ok": true, "link": null})),
                _ => Answer::json(200, &json!({"ok": true, "item": {"id": 45}})),
            }
        }
        _ => Answer::Abort,
    });
    let pick = |v: &str| {
        format!(
            "(() => {{ const s = document.querySelector('select.adopt'); s.value = '{v}'; s.dispatchEvent(new Event('change', {{bubbles: true}})); return true; }})()"
        )
    };
    p.goto("http://engram.test/project/41");
    p.wait_shown("select.adopt");
    let mut a = Asserts::default();
    p.eval(&pick("42"));
    p.wait_for("document.querySelector('.upick .said').textContent !== ''");
    a.ok(p.text(".upick .said").contains("두 단계"), "거절되면 그 자리에 까닭이 보인다");
    a.eq(json!(p.value("select.adopt")), json!("40"), "거절되면 고른 값이 되돌아간다");
    p.eval(&pick(""));
    p.wait_for("document.querySelector('.upick').getAttribute('aria-busy') === 'false'");
    a.eq(
        Value::Array(sent.borrow().clone()),
        json!([{"op": "adopt", "id": 41, "parent": 42}, {"op": "adopt", "id": 41, "parent": null}]),
        "고르면 adopt, 「큰 영역 없음」은 parent null",
    );
    a.check(&mut c, "작은 영역 페이지의 큰 영역 고르기");

    let mut a = Asserts::default();
    p.goto("http://engram.test/projects?kind=area");
    p.wait_shown("form.pnew select[name=parent]");
    p.fill("form.pnew input[name=pname]", "새 작은");
    p.eval("(() => { document.querySelector('form.pnew select[name=parent]').value = '40'; return true; })()");
    p.click("form.pnew button.pri");
    p.wait_for("location.pathname === '/project/45'");
    let made = sent.borrow().last().cloned().unwrap_or_default();
    a.eq(
        json!([made["op"].clone(), made["pname"].clone(), made["subkind"].clone(), made["parent"].clone()]),
        json!(["pnew", "새 작은", "area", 40]),
        "만들기 줄이 parent 를 보낸다",
    );
    a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
    a.check(&mut c, "영역 탭에서 작은 영역 만들기");
}

/// 폰 폭: 큰 영역 페이지의 긴 이름표는 제목 아래 줄로 내려가고 줄이 화면 밖으로 나가지 않는다. 작은 영역 페이지의 고르는 칸도 화면 안이다.
#[test]
fn area_test_browser_phone_fits() {
    let long = item(
        7,
        "아주 긴 제목의 할 일 하나를 폰에서 보아요",
        json!({"project": "이름이 꽤 긴 프로젝트 하나", "sub_area": "이름이 긴 작은 영역"}),
    );
    let w = Web::start(routes().set("/project?id=40", with(&routes().body("/project?id=40"), json!({"todo": [long]}))));
    let (big, small) = (w.body("/project/40"), w.body("/project/41"));
    let mut b = common::browser();
    let mut c = Checks::new("area_pages.rs");
    let mut p = b.page(View::new(390, 844).phone(), move |r: &Req| match r.pathname() {
        "/project/40" if r.navigation => Answer::html(&big, ""),
        "/project/41" if r.navigation => Answer::html(&small, ""),
        _ => Answer::Abort,
    });
    let fits = "(() => { const W = document.documentElement.clientWidth; return [...document.querySelectorAll(SEL)].every(e => { const r = e.getBoundingClientRect(); return r.left >= 0 && r.right <= W + 0.5; }); })()";
    p.goto("http://engram.test/project/40");
    p.wait_shown("main .badge.sub");
    let mut a = Asserts::default();
    let below = "(() => { const b = document.querySelector('main .badge.sub'), t = b.previousElementSibling; return b.getBoundingClientRect().top >= t.getBoundingClientRect().bottom - 1; })()";
    a.eq(p.eval(below), json!(true), "긴 이름표는 제목 아래 줄이다");
    a.eq(p.eval(&fits.replace("SEL", "'main ul.log>li, main .badge.sub, main .kv p'")), json!(true), "줄이 화면 안이다");
    p.goto("http://engram.test/project/41");
    p.wait_shown("select.adopt");
    a.eq(p.eval(&fits.replace("SEL", "'main .kv p, select.adopt'")), json!(true), "고르는 칸이 화면 안이다");
    a.check(&mut c, "폰 폭의 영역 페이지");
}
