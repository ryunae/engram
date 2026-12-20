//! 서랍(노트 2-2): 프로젝트를 다루는 화면에서 서랍이 빠지는 곳과 드는 곳.
//! 빠지는 곳: 분류의 탭과 목록, 할 일이 사는 곳을 묻는 화면(인박스·할 일·대시보드), 서랍 페이지의 할 일·진행·마감·저장소·캔버스.
//! 드는 곳: 노트가 사는 곳을 고르는 칸(새 노트, 편집기, 노트 목록의 거르기), 노트 나무, 영역 페이지의 「하위」 줄.
//! 가짜 API 를 두고 화면을 띄워 HTTP 로 본다. 서랍 페이지·새 노트·나무는 1440px 와 390px 브라우저에서 가로 넘침이 없는지도 본다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

const DRAWER: i64 = 40;
const LONG: &str = "이름을 아주 길게 지어서 좁은 화면의 줄을 넘치게 할 만한 레시피 서랍";

fn drawer_head(over: Value) -> Value {
    with(
        &json!({"id": DRAWER, "name": LONG, "subkind": "drawer", "type": null, "status": "계획중", "stage": "계획중", "due": null,
                "summary": "", "props": {}, "version": 2, "aliases": [], "children": [],
                "parent": {"id": 20, "name": "집", "subkind": "area"},
                "areas": [{"id": 20, "name": "집", "link_id": null, "via": null, "parent": null}]}),
        over,
    )
}

fn routes() -> Routes {
    let day = now_day();
    let tree = json!({
        "total": 3, "bot": 0, "pinned": 0, "loose": 1,
        "areas": [{"id": 20, "name": "집", "parent_id": null, "n": 2}, {"id": 21, "name": "빈 영역", "parent_id": null, "n": 0}],
        "projects": [{"id": DRAWER, "name": LONG, "subkind": "drawer", "n": 2, "areas": [20]},
                     {"id": 41, "name": "빈 서랍", "subkind": "drawer", "n": 0, "areas": [21]}],
        "types": [], "tags": [], "today": []
    });
    board()
        .set("/projects?subkind=area", json!([sub(20, "집", "area")]))
        .set("/projects?subkind=drawer", json!([sub(DRAWER, LONG, "drawer"), sub(41, "빈 서랍", "drawer")]))
        .set(
            format!("/project?id={DRAWER}"),
            page(
                DRAWER,
                LONG,
                json!({"project": drawer_head(json!({})), "notes": [item(61, "된장국", json!({"kind": "note", "status": "active"}))]}),
            ),
        )
        .set(format!("/changes?id={DRAWER}&limit=20"), json!([]))
        .set(
            "/project?id=20",
            page(
                20,
                "집",
                json!({"project": with(&head(20, "집"), json!({"subkind": "area", "children": [
                    {"id": DRAWER, "name": LONG, "subkind": "drawer", "status": "계획중", "stage": "계획중"},
                    {"id": 2, "name": "가계 부", "subkind": "project", "status": "진행중", "stage": "진행중"}]}))}),
            ),
        )
        .set("/changes?id=20&limit=20", json!([]))
        .set("/items?kind=note&by=user&limit=50", notes())
        .set(format!("/note_tree?day={day}"), tree)
}

fn web() -> Web {
    Web::with(routes(), Opts { owner: Some("user"), ..Opts::default() })
}

/// 서랍 페이지: 종류와 노트는 있고, 서랍이 못 받는 것을 권하는 칸(할 일, 진행 줄, 마감, 저장소, 캔버스)은 없다. 상태 칸은 남는다(보관하는 길).
#[test]
fn drawer_page_has_notes_and_no_task_things() {
    let w = web();
    let main = w.main(&format!("/project/{DRAWER}"));
    in_order(&main, &[r#"<span class="m">종류</span> 서랍"#, r#"name="status""#, r#"<section class="card note">"#, "된장국"]);
    for gone in [r#"<section class="card task">"#, "할 일 추가", "pprog", r#"name="due""#, r#"name="repos""#, "캔버스로 보기"] {
        hasnt(&main, gone);
    }
    // 프로젝트 페이지는 그대로다
    let plain = w.main("/project/2");
    for kept in [r#"<section class="card task">"#, r#"name="due""#, r#"name="repos""#, "캔버스로 보기"] {
        has(&plain, kept);
    }
    // 영역 페이지의 「하위」 줄: 서랍은 상태 대신 종류를 적는다
    let area = w.main("/project/20");
    has(&area, r#"<span class="m">서랍</span>"#);
    has(&area, r#"<span class="m">진행중</span>"#);
    hasnt(&area, r#"<span class="m">계획중</span>"#);
}

/// 노트가 사는 곳을 고르는 화면만 서랍을 묻고, 고르는 칸에 「서랍」 묶음이 선다. 할 일이 사는 곳을 묻는 화면은 서랍을 묻지 않는다.
#[test]
fn only_note_homes_ask_for_drawers() {
    let w = web();
    let asked = |path: &str| {
        w.clear();
        let body = w.body(path);
        let seen: Vec<String> = w.seen().into_iter().filter(|p| p.starts_with("/projects")).collect();
        (body, seen)
    };
    let group = format!(r#"<optgroup label="서랍"><option value="{DRAWER}">{LONG}</option><option value="41">빈 서랍</option></optgroup>"#);
    let (new, seen) = asked("/notes/new");
    has(&new, &group);
    assert!(seen.iter().any(|p| p.contains("drawer")), "새 노트는 서랍을 묻는다: {seen:?}");
    let (list, seen) = asked("/notes");
    has(&list, format!(r#"<option value="{DRAWER}">{LONG}</option>"#));
    assert!(seen.iter().any(|p| p.contains("drawer")), "노트 목록의 거르기는 서랍을 묻는다: {seen:?}");
    // 나무: 서랍은 붙은 영역 밑에 서고, 빈 서랍과 그것만 둔 영역도 선다
    in_order(&list, &["/notes?area=20", &format!("/notes?project={DRAWER}"), "/notes?area=21", "/notes?project=41", "빈 서랍"]);

    for path in ["/", "/inbox", "/tasks", "/projects", "/projects?kind=drawer", "/project/2"] {
        let (body, seen) = asked(path);
        assert!(!seen.is_empty() && !seen.iter().any(|p| p.contains("drawer")), "{path} 는 서랍을 묻지 않는다: {seen:?}");
        hasnt(&body, LONG);
        hasnt(main_of(&body), "서랍");
    }
}

/// 1440px 와 390px: 서랍 페이지, 새 노트의 사는 곳 고르기, 나무의 서랍 줄. 긴 이름에도 가로 넘침이 없다.
#[test]
fn drawer_screens_fit_wide_and_phone() {
    const OVER: &str = "document.documentElement.scrollWidth - innerWidth";
    let w = web();
    let pages = [format!("/project/{DRAWER}"), "/notes/new".to_owned(), "/notes".to_owned()];
    let bodies: Vec<String> = pages.iter().map(|p| w.body(p)).collect();
    let mut c = Checks::new("drawer_pages.rs");
    let mut b = common::browser();
    for (width, phone) in [(1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match pages.iter().position(|x| x == r.pathname()) {
            Some(n) => Answer::html(&bodies[n], ""),
            None => Answer::Abort,
        });
        let mut a = Asserts::default();

        p.goto(&format!("https://engram.test/project/{DRAWER}"));
        p.wait_shown("main h1.ttl");
        a.eq(p.eval(OVER), json!(0), "서랍 페이지 넘침 없음");
        a.eq(
            p.eval("[!!document.querySelector('section.card.task'), !!document.querySelector('form.add'), !!document.querySelector('section.card.note')]"),
            json!([false, false, true]),
            "서랍 페이지에는 할 일 칸이 없고 노트 칸이 있다",
        );
        a.ok(p.visible("main h1.ttl") && p.rect("main h1.ttl").w <= f64::from(width), "긴 이름의 제목이 화면 안에");

        p.goto("https://engram.test/notes/new");
        p.wait_for("document.querySelector('select[name=project_id]')");
        a.eq(p.eval(OVER), json!(0), "새 노트 넘침 없음");
        a.eq(
            p.eval("[...document.querySelectorAll('select[name=project_id] optgroup')].map(g => [g.label, g.children.length])"),
            json!([["프로젝트", 2], ["거래처", 1], ["저장소", 2], ["서랍", 2]]),
            "사는 곳 고르기에 서랍 묶음",
        );

        p.goto("https://engram.test/notes");
        p.wait_shown("main .ndense");
        if phone {
            p.tap("main > .nup");
            p.wait_for("document.body.classList.contains('nt1') && document.querySelector('main > details.ntree').open");
        }
        p.eval("for (const d of document.querySelectorAll('.ntr details')) d.open = true");
        p.wait_animations();
        a.eq(
            p.eval(
                r#"(() => { const xs = [...document.querySelectorAll(".ntr a.tl[href*='project=4']")];
                   return { names: xs.map(x => x.querySelector('.c').textContent),
                            inside: xs.every(x => { const r = x.getBoundingClientRect(); return r.width > 0 && r.left >= 0 && r.right <= innerWidth + 1; }),
                            over: document.documentElement.scrollWidth - innerWidth }; })()"#,
            ),
            json!({"names": ["2", "0"], "inside": true, "over": 0}),
            "나무의 서랍 줄(노트 2개, 빈 서랍)이 화면 안에",
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{width}: 서랍 화면"));
    }
}
