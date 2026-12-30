//! 원고 화면(/write)을 Chrome 으로 연다. 넓은 화면(1280)은 차례 | 가운데 | AI 세 칸에 카드 격자와 본문 칸,
//! 좁은 화면(390)은 가운데가 먼저이고 차례와 AI 칸은 서랍이다. 카드를 끌면 `ms-move`, 새 글은 `ms-add`,
//! 칸 고치기는 `ms-set`, AI 칸의 글은 `ms-propose` 로 나간다. 끄는 동안과 고치는 동안에는 1분 새로 고침이 쉰다.
//! 제안의 「비교」는 가운데에 지금 글과 제안을 나란히(좁으면 위아래로) 펴고, 고른 조각만 `ms-accept` 로, 거절은 `ms-reject` 로 나간다.
//! 본문을 바로 덮는 `ms-set` 은 나가지 않는다. 판이 다르면 넣지 않고 지금 글과 까닭을 다시 보여 준다.
//! 장 카드 위에 끌어 놓거나 「옮기기」 창에서 고르면 그 안으로 `ms-move`(parent 가 그 그릇)가 나가고, 그릇에는 아래 글까지의 합계가 보인다.
//! 차례 맨 아래의 「원고 삭제」는 `ms-purge`, 휴지통의 글(아래에 글이 없는 것)의 「완전 삭제」는 `purge` 로 나가고 둘 다 제목을 먼저 묻는다.
//! 「휴지통 비우기」와 아래에 글이 있는 휴지통 글의 「완전 삭제」는 `ms-empty` 로 나간다(비우기는 글 수를 묻는다).
//! 회차(역할 `episode`)는 차례와 카드에 「N화」와 공백 포함 글자 수가 보이고, 본문 아래의 글자 수와 목표 막대는 쓰는 동안 바로 바뀐다.

mod common;

use std::cell::{Cell, RefCell};

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

const CHAPTER: &str = "http://engram.test/write/100?at=111";
const SCENE: &str = "http://engram.test/write/100?at=201";
const BODY: &str = "form.iedit textarea[name=body]";
const TEXT: &str = "http://engram.test/write/100?at=201&view=text";
const COMPARE: &str = "http://engram.test/write/100?at=201&view=text&compare=31";
/// 저장하지 않은 채 다른 화면으로 가도 「떠날까요」를 묻지 않게 한다(browser_draft.rs 와 같다).
const NO_ASK: &str = "addEventListener('beforeunload', e => e.stopImmediatePropagation(), true)";

fn row(id: i64, pos: i64, title: &str, role: &str, kids: i64, over: Value) -> Value {
    common::with(
        &json!({"id": id, "link": id + 1000, "n": pos, "pos": pos, "title": title, "version": 3, "status": "active", "role": role,
                "synopsis": null, "label": null, "scene_status": null, "include": null, "words": 120, "target": null, "kids": kids}),
        over,
    )
}

fn level(id: i64, kind: &str, title: &str, rows: Vec<Value>) -> Value {
    json!({"parent": {"id": id, "kind": kind, "title": title, "version": 3}, "items": rows})
}

fn scene(id: i64, title: &str, role: &str, parent: Value, over: Value) -> Value {
    let props = common::with(&json!({"role": role}), over);
    json!({
        "item": {"id": id, "kind": "note", "type": "원고 글", "title": title, "body": "눈이 내렸다.\n\n지수는 문을 열었다.", "body_part": 1, "body_parts": 1,
                 "version": 3, "status": "active", "tags": ["겨울"], "props": props},
        "count": {"id": id, "words": 5, "chars": 17, "total_words": 5, "total_chars": 17, "docs": 1, "target": 800},
        "parent": parent,
        "prev": null,
        "next": {"id": 202, "title": "둘째 장면", "synopsis": "지수가 역으로 간다"},
        "sheets": [{"link": 9, "kind": "cast", "id": 121, "title": "지수", "role": "character", "body": "스물아홉. 왼손잡이."}],
        "bookmarks": [],
        "snapshots": 0,
        "open_proposals": [31],
    })
}

/// 그릇의 합계(`/ms/words`). 화면은 원고와, 아래에 글이 든 줄마다 읽는다.
fn words(id: i64, total_words: i64, total_sp: i64) -> Value {
    json!({"id": id, "words": 0, "chars": 0, "total_words": total_words, "total_chars": total_sp - 9, "docs": 3, "target": null,
           "chars_sp": 0, "total_chars_sp": total_sp, "target_chars": null})
}

/// 제안 한 줄(`/ms/proposals` 의 줄).
fn proposal(id: i64, over: Value) -> Value {
    common::with(
        &json!({"id": id, "item_id": 201, "field": "body", "base_version": 3, "note": "문장 다듬기", "status": "open", "actor": "claude-code",
            "created_at": TS, "decided_by": null, "decided_at": null, "decision_note": null, "snapshot_id": null,
            "before_chars": 17, "proposed_chars": 24, "stale": false}),
        over,
    )
}

/// 제안 하나와 조각(`/ms/proposal?full=1`). 지금 글의 첫 줄을 고치고 끝에 한 문단을 잇는다.
fn compared(id: i64, over: Value) -> Value {
    common::with(
        &proposal(
            id,
            json!({"before_text": "눈이 내렸다.\n\n지수는 문을 열었다.", "proposed_text": "밤새 눈이 내렸다.\n\n지수는 문을 열었다.\n\n밖은 조용했다.", "applied_text": null,
            "pieces": [{"n": 1, "line": 1, "removed": 1, "added": 1, "before": "눈이 내렸다.", "after": "밤새 눈이 내렸다."},
                       {"n": 2, "line": 4, "removed": 0, "added": 2, "before": "", "after": "\n밖은 조용했다."}]}),
        ),
        over,
    )
}

/// 비교 화면의 자료. 31 은 열린 제안, 33 은 그 뒤 글이 바뀐 제안, 34 는 이미 넣은 제안, 35 는 긴 글의 가운데 한 줄을 고친 제안,
/// 36 은 다른 글(202)의 제안이다.
fn compare_routes() -> Routes {
    let stale = json!({"stale": true, "base_version": 2});
    let put = json!({"status": "accepted", "decided_by": "user", "decided_at": TS, "snapshot_id": 7});
    let long: Vec<String> = (1..=21).map(|n| format!("{n}번째 문단")).collect();
    routes()
        .set("/ms/proposals?id=201", json!([proposal(34, put.clone()), proposal(33, stale.clone()), proposal(31, json!({}))]))
        .set("/ms/proposal?id=31&full=1", compared(31, json!({})))
        .set("/ms/proposal?id=33&full=1", compared(33, stale))
        .set("/ms/proposal?id=34&full=1", compared(34, put))
        .set(
            "/ms/proposal?id=35&full=1",
            compared(
                35,
                json!({"before_text": long.join("\n"), "proposed_text": "", "note": null,
                    "pieces": [{"n": 1, "line": 11, "removed": 1, "added": 1, "before": "11번째 문단", "after": "고친 문단"}]}),
            ),
        )
        .set("/ms/proposal?id=36&full=1", compared(36, json!({"item_id": 202})))
}

fn routes() -> Routes {
    let proposal = proposal(31, json!({}));
    // 「민서 시점」은 스크리브너에서 가져온 라벨이라 색이 틀의 colors 에 있다. 색 같지 않은 값은 칠하지 않는다
    let types = json!([{"name": "원고 글", "kind": "note", "props": [
        {"name": "label", "format": "select", "options": ["빨강", "주황", "노랑", "초록", "파랑", "보라", "민서 시점", "깨진 색"],
         "colors": {"민서 시점": "#123456", "깨진 색": "red;x"}},
        {"name": "scene_status", "format": "select", "options": ["구상", "초고", "수정", "완성"]},
        {"name": "include", "format": "select", "options": ["포함", "제외"]}]}]);
    board()
        .set("/item?id=100", json!({"id": 100, "kind": "project", "type": "원고", "title": "겨울 원고", "version": 1}))
        .set("/item?id=5", json!({"id": 5, "kind": "project", "type": null, "title": "다른 프로젝트", "version": 1}))
        .set("/ms/children?id=5", level(5, "project", "다른 프로젝트", vec![]))
        .set("/ms/words?id=100", words(100, 2460, 12345))
        .set("/ms/words?id=110", words(110, 2400, 12000))
        .set("/ms/words?id=120", words(120, 60, 345))
        .set("/ms/words?id=111", words(111, 1600, 8000))
        .set("/ms/words?id=112", words(112, 800, 4000))
        .set(
            "/ms/children?id=100",
            level(
                100,
                "project",
                "겨울 원고",
                vec![row(110, 1, "초고", "folder", 2, json!({})), row(120, 2, "자료", "folder", 1, json!({"include": "제외"}))],
            ),
        )
        .set("/ms/children?id=110", level(110, "note", "초고", vec![row(111, 1, "1장", "chapter", 4, json!({})), row(112, 2, "2장", "chapter", 2, json!({}))]))
        .set("/ms/children?id=120", level(120, "note", "자료", vec![row(121, 1, "지수", "character", 0, json!({}))]))
        .set(
            "/ms/children?id=111",
            level(
                111,
                "note",
                "1장",
                vec![
                    row(201, 1, "첫 장면", "scene", 0, json!({"label": "빨강", "scene_status": "초고", "synopsis": "눈 오는 아침, 지수가 집을 나선다", "target": 800})),
                    row(202, 2, "둘째 장면", "scene", 0, json!({"synopsis": "지수가 역으로 간다", "label": "민서 시점"})),
                    row(203, 3, "셋째 장면", "scene", 0, json!({"label": "깨진 색"})),
                    row(204, 4, "버린 장면", "scene", 0, json!({"status": "cancelled"})),
                ],
            ),
        )
        .set("/ms/children?id=201", level(201, "note", "첫 장면", vec![]))
        .set("/ms/scene?id=110", scene(110, "초고", "folder", json!({"id": 100, "kind": "project", "title": "겨울 원고", "pos": 1}), json!({})))
        .set("/ms/scene?id=111", scene(111, "1장", "chapter", json!({"id": 110, "kind": "note", "title": "초고", "pos": 1}), json!({})))
        .set(
            "/ms/scene?id=201",
            scene(
                201,
                "첫 장면",
                "scene",
                json!({"id": 111, "kind": "note", "title": "1장", "pos": 1}),
                json!({"label": "빨강", "scene_status": "초고", "synopsis": "눈 오는 아침, 지수가 집을 나선다", "pov": "지수", "target_words": 800}),
            ),
        )
        .set("/ms/proposals?id=201", json!([proposal]))
        .set("/ms/proposals?id=111", json!([]))
        .set("/ms/proposals?id=110", json!([]))
        .set("/types", types)
}

/// `/edit` 의 답. `version` 은 고친 뒤의 판이다.
fn answer(got: &Value, version: i64) -> Value {
    match got["op"].as_str().unwrap_or("") {
        "ms-set" => {
            let mut item =
                json!({"id": got["id"], "version": version, "title": "첫 장면", "body": "눈이 내렸다.", "tags": [], "props": {}});
            for (k, v) in got.as_object().unwrap() {
                if k == "title" || k == "body" {
                    item[k] = v.clone();
                }
            }
            json!({"ok": true, "item": item})
        }
        "ms-add" => json!({"ok": true, "item": {"id": 205, "version": 1}}),
        "ms-propose" => json!({"ok": true, "proposal": {"id": 32}}),
        _ => json!({"ok": true}),
    }
}

fn sizes(p: &mut Page<'_>, sel: &str) -> Vec<f64> {
    let v =
        p.eval(&format!("[...document.querySelectorAll({sel:?})].filter(e => e.offsetParent).map(e => e.getBoundingClientRect().height)"));
    v.as_array().unwrap().iter().map(|h| h.as_f64().unwrap()).collect()
}

fn style(p: &mut Page<'_>, sel: &str, prop: &str) -> String {
    p.eval(&format!("getComputedStyle(document.querySelector({sel:?}))[{prop:?}]")).as_str().unwrap_or("").to_owned()
}

/// 가로 넘침이 없다.
fn fits(p: &mut Page<'_>) -> bool {
    p.eval("document.documentElement.scrollWidth <= innerWidth + 1").as_bool().unwrap_or(false)
}

/// 그 점에서 맨 위에 있는 것이 `sel` 안인가.
fn on_top(p: &mut Page<'_>, sel: &str, x: f64, y: f64) -> bool {
    p.eval(&format!("!!document.querySelector({sel:?})?.contains(document.elementFromPoint({x}, {y}))")).as_bool().unwrap_or(false)
}

/// 비교 화면의 칸 이름 줄.
fn heads(p: &mut Page<'_>) -> Value {
    p.eval("[...document.querySelectorAll('.ccols b')].map(b => b.textContent).join('|')")
}

/// 1분 새로 고침이 쉬는가. 방금 누른 것(5초) 때문이 아니라 화면 상태 때문인지 보려고 누른 시각을 지운다.
fn resting(p: &mut Page<'_>) -> bool {
    p.eval("key = 0; !!busy()").as_bool().unwrap_or(false)
}

fn ops(sent: &RefCell<Vec<Value>>, op: &str) -> Vec<Value> {
    sent.borrow().iter().filter(|s| s["op"] == op).cloned().collect()
}

#[test]
fn wide_has_three_panes_cards_and_editor() {
    let w = Web::start(routes());
    let (sent, version): (RefCell<Vec<Value>>, Cell<i64>) = (RefCell::new(Vec::new()), Cell::new(3));
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        // 가짜 API 의 글은 늘 판 3 이다. 고친 뒤에 다시 받은 페이지가 올라간 판을 싣게 바꿔 준다
        "/write/100" => Answer::html(&w.body(r.path()).replace(r#"data-version="3""#, &format!(r#"data-version="{}""#, version.get())), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            if got["op"] == "ms-set" {
                version.set(version.get() + 1);
            }
            Answer::json(200, &answer(&got, version.get()))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(CHAPTER);
    p.wait_shown(".wcards .wcard");
    p.eval("localStorage.clear()");

    // 세 칸과 카드 격자
    let mut a = Asserts::default();
    let (bind, mid, ai) = (p.rect(".wbind"), p.rect(".wmid"), p.rect(".wai"));
    a.ok(bind.x + bind.w <= mid.x && mid.x + mid.w <= ai.x, format!("차례 | 가운데 | AI 순서다 {} {} {}", bind.x, mid.x, ai.x));
    a.ok(!p.visible(".wbar > button"), "넓은 화면에는 서랍 단추가 없다");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    let cols = p.eval("getComputedStyle(document.querySelector('.wcards')).gridTemplateColumns.split(' ').length");
    a.ok(cols.as_i64().unwrap_or(0) > 1, format!("카드는 격자다: {cols}칸"));
    a.eq(p.count(".wcards .wcard"), 3, "취소한 글은 카드로 나오지 않는다");
    a.eq(p.text(".wbind a.on .t"), "1장".to_owned(), "차례에 고른 글이 켜져 있다");
    a.eq(json!([p.count(".wbind section"), p.count(".wbind details")]), json!([2, 2]), "초고, 자료 구역과 접힌 휴지통, 더보기");
    a.eq(p.eval("document.querySelector('.wbind .trash').open"), json!(false), "휴지통은 접혀 있다");
    p.click(".wbind .trash > summary");
    a.eq(style(&mut p, ".wbind section", "borderTopWidth"), "1px".to_owned(), "구역 사이는 가는 선이다");
    a.eq(p.text(".wbind .trash a .t"), "버린 장면".to_owned(), "취소한 글은 휴지통에 있다");
    a.eq(p.text(".seg a.on"), "카드".to_owned(), "장은 카드가 먼저다");
    let card_dot =
        |ms: &str| format!("getComputedStyle(document.querySelector(\".wcard[data-ms='{ms}']>a>b\"), '::before').backgroundColor");
    a.eq(p.eval(&card_dot("201")), json!("rgb(217, 70, 59)"), "라벨 색이 카드 이름 앞 점에 보인다");
    let dot = "getComputedStyle(document.querySelector(\".wbind a[href='/write/100?at=202']\"), '::before').backgroundColor";
    let tinted = |p: &mut Page<'_>| json!([p.eval(&card_dot("202")), p.eval(dot)]);
    a.eq(tinted(&mut p), json!(["rgb(18, 52, 86)", "rgb(18, 52, 86)"]), "틀에 둔 라벨 색이 카드와 차례 점에 보인다");
    a.eq(p.count("[data-wl]"), 2, "색 같지 않은 값(깨진 색)은 data-wl 로 내지 않는다");
    p.eval("document.querySelector('.wcard[data-ms=\"202\"]').style.removeProperty('--wl'); reload()");
    p.wait_for("document.querySelector('.wcard[data-ms=\"202\"]').style.getPropertyValue('--wl') === '#123456'");
    a.eq(tinted(&mut p), json!(["rgb(18, 52, 86)", "rgb(18, 52, 86)"]), "새로 고침 뒤에도 다시 칠한다");
    a.check(&mut c, "넓은 화면: 세 칸, 카드 격자, 차례 구역");

    // 누르는 곳의 모양: 올리면 옅게, 누르면 더 짙게
    let mut a = Asserts::default();
    let rest = style(&mut p, ".wcard[data-ms='201']", "backgroundColor");
    let first = p.rect(".wcard[data-ms='201']").center();
    p.mouse_move(first.0, first.1, 2);
    let hover = style(&mut p, ".wcard[data-ms='201']", "backgroundColor");
    a.ok(hover != rest, format!("카드에 올리면 바탕이 바뀐다 {rest} -> {hover}"));
    p.mouse_down();
    let held = style(&mut p, ".wcard[data-ms='201']", "backgroundColor");
    a.ok(held != hover, format!("카드를 누르면 바탕이 더 짙어진다 {hover} -> {held}"));
    let rules = p.eval(
        "[...document.styleSheets].flatMap(s => [...s.cssRules]).map(r => r.selectorText || '').filter(s => s.includes(':active')).join(' | ')",
    );
    let rules = rules.as_str().unwrap_or("").to_owned();
    for sel in [".wcard:active", ".wbind a:active", "details.wp > summary:active", "button:active"] {
        a.ok(rules.contains(sel), format!("{sel} 누름 모양이 있다"));
    }

    // 끌어서 맨 뒤로. 끄는 동안 새로 고침이 쉰다
    let last = p.rect(".wcard[data-ms='203']");
    p.mouse_move(last.x + last.w * 0.8, last.y + last.h / 2.0, 8);
    a.ok(p.count(".wcard.dragging") == 1, "끄는 동안 표시가 붙는다");
    a.ok(resting(&mut p), "끄는 동안 새로 고침이 쉰다");
    let order = p.eval("[...document.querySelectorAll('.wcard')].map(c => c.dataset.ms).join()");
    a.eq(order, json!("202,203,201"), "끄는 대로 자리가 바뀐다");
    p.mouse_up();
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 201, "parent": 111}), "맨 뒤로 옮기면 before 가 없다");
    p.wait_for("!document.querySelector('.dragging')");
    a.eq(p.eval("location.href"), json!(CHAPTER), "끈 뒤에 카드 링크로 넘어가지 않는다");
    a.check(&mut c, "카드: 누름 모양, 끌어서 맨 뒤로");

    // 다른 카드 앞으로
    let mut a = Asserts::default();
    p.wait_for("[...document.querySelectorAll('.wcard')].map(c => c.dataset.ms).join() === '201,202,203'");
    sent.borrow_mut().clear();
    // 옮긴 뒤 새로 읽은 화면이 온 것은 표시(data-old)가 사라진 것으로 안다
    p.eval("document.querySelector('.wcards').dataset.old = 1");
    let (from, to) = (p.rect(".wcard[data-ms='203']").center(), p.rect(".wcard[data-ms='201']"));
    p.mouse_move(from.0, from.1, 2);
    p.mouse_down();
    p.mouse_move(to.x + to.w * 0.2, to.y + to.h / 2.0, 8);
    p.mouse_up();
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 203, "parent": 111, "before": 201}), "앞에 놓으면 그 카드 앞이다");

    // 새 글. 새로 읽은 화면이 온 뒤에 쓴다(쓰는 도중에 화면이 바뀌지 않게)
    p.wait_for("!document.querySelector('.dragging') && !document.querySelector('.wcards').dataset.old");
    p.click("form.wadd [name=title]");
    p.type_text("넷째 장면");
    a.ok(resting(&mut p), "새 글을 쓰는 동안 새로 고침이 쉰다");
    p.press("Enter");
    p.until("ms-add", |_| !ops(&sent, "ms-add").is_empty());
    let add = ops(&sent, "ms-add")[0].clone();
    a.eq(json!([add["parent"], add["title"], add["role"]]), json!([111, "넷째 장면", "scene"]), "장 아래 새 글은 장면이다");
    a.eq(add["request_id"].as_str().map(str::len), Some(32), "다시 보내도 한 번만 들어가게 요청 번호를 붙인다");
    p.wait_for("document.querySelector('form.wadd [name=title]').value === ''");
    a.check(&mut c, "카드: 다른 카드 앞으로, 새 글 더하기");

    // 장면은 본문이 먼저다. 칸을 벗어나면 저장한다
    let mut a = Asserts::default();
    sent.borrow_mut().clear();
    p.goto(SCENE);
    p.wait_shown(".wmid .val.md");
    a.eq(p.text(".seg a.on"), "본문".to_owned(), "장면은 본문이 먼저다");
    a.eq(p.attr(".seg a:not(.on)", "href"), Some("/write/100?at=111&view=cards".to_owned()), "'카드'는 이 장면이 든 장의 카드 판이다");
    a.eq(p.attr(".wmid form.iedit", "data-op"), Some("ms-set".to_owned()), "칸은 ms-set 으로 저장한다");
    a.ok(p.text(".wcount").contains("17자") && p.text(".wcount").contains("목표 800"), format!("글자 수와 목표: {}", p.text(".wcount")));
    a.ok(p.visible(".wai") && !p.visible(".winfo"), "패널은 처음에 AI 칸이고 정보 칸은 단추로 고른다");
    p.click(".wmid .val.md");
    p.wait_shown(BODY);
    a.ok(resting(&mut p), "고치는 동안 새로 고침이 쉰다");
    p.eval(&format!("(() => {{ const t = document.querySelector({BODY:?}); t.setSelectionRange(t.value.length, t.value.length); }})()"));
    p.type_text(" 밖은 추웠다.");
    p.wait_for("localStorage.getItem('engram:draft:cell:201:body') !== null");
    p.blur(BODY);
    p.until("본문 저장", |_| !ops(&sent, "ms-set").is_empty());
    let set = ops(&sent, "ms-set")[0].clone();
    a.eq(json!([set["id"], set["version"]]), json!([201, 3]), "읽은 판으로 보낸다");
    a.eq(set["body"].clone(), json!("눈이 내렸다.\n\n지수는 문을 열었다. 밖은 추웠다."), "본문 전체를 보낸다");
    p.wait_for("localStorage.getItem('engram:draft:cell:201:body') === null");
    p.wait_shown(".wmid .val.md");

    // 패널 정보 칸의 고르는 칸
    sent.borrow_mut().clear();
    p.click(".wai button[data-wside=info]");
    p.wait_shown(".winfo");
    a.ok(!p.visible(".wai"), "정보 칸이 AI 칸 자리에 온다");
    p.eval("document.querySelector('.winfo select[name=label]').previousElementSibling.click()");
    p.wait_shown(".winfo select[name=label]");
    p.eval("(s => { s.value = '파랑'; s.dispatchEvent(new Event('change', {bubbles: true})); })(document.querySelector('.winfo select[name=label]'))");
    p.until("라벨 저장", |_| !ops(&sent, "ms-set").is_empty());
    let set = ops(&sent, "ms-set")[0].clone();
    a.eq(json!([set["label"], set["version"]]), json!(["파랑", 4]), "라벨은 올라간 판으로 저장한다");
    a.eq(set.as_object().map(|o| o.len()), Some(4), "고친 칸 하나만 보낸다");

    // 줄거리는 카드에 보이는 그 줄이라 본문 위에 있고, 정보 칸에는 없다
    sent.borrow_mut().clear();
    p.wait_for("!document.querySelector('.val[hidden]')");
    a.eq(p.text(".wmid .wsyn .val"), "눈 오는 아침, 지수가 집을 나선다".to_owned(), "본문 위에 줄거리가 보인다");
    a.eq(p.count(".winfo [name=synopsis]"), 0, "정보 칸에는 줄거리가 없다");
    p.click(".wmid .wsyn .val");
    p.wait_shown(".wmid .wsyn textarea");
    p.eval("document.querySelector('.wmid .wsyn textarea').value = '눈길을 나선다'");
    p.blur(".wmid .wsyn textarea");
    p.until("줄거리 저장", |_| !ops(&sent, "ms-set").is_empty());
    let set = ops(&sent, "ms-set")[0].clone();
    a.eq(json!([set["synopsis"], set["version"]]), json!(["눈길을 나선다", 5]), "줄거리는 본문 위에서 고쳐 저장한다");
    a.check(&mut c, "본문: 벗어나면 저장, 쓰던 글 보관, 정보 칸, 본문 위 줄거리");

    // AI 칸: 문맥 요약, 일 고르기, 제안 올리기
    let mut a = Asserts::default();
    sent.borrow_mut().clear();
    p.wait_for("!document.querySelector('.val[hidden]')");
    p.click(".winfo button[data-wside=ai]");
    p.wait_shown(".wai");
    a.eq(
        p.eval("[...document.querySelectorAll('.wai > :is(h3, details), .wai > .wlive > h3')].map(e => e.matches('h3') ? 'h3' : e.className + (e.open ? ' open' : ''))"),
        json!(["h3", "wreq", "wup"]),
        "받은 제안이 먼저고 요청하는 법과 직접 올리기는 접혀 있다",
    );
    p.eval("for (const d of document.querySelectorAll('.wai details')) d.open = true");
    let ctx = p.text(".wctx");
    for part in ["첫 장면", "17자", "둘째 장면 - 지수가 역으로 간다", "시점 지수", "인물 지수"] {
        a.ok(ctx.contains(part), format!("문맥 요약에 '{part}': {ctx}"));
    }
    a.eq(p.count(".wjobs button"), 4, "이어 쓰기, 다듬기, 장면 요약, 일관성 검사");
    a.ok(p.text(".wcmd:not([hidden])").contains("engram-cli ms propose 201 --version"), "봇에게 줄 명령을 보여 준다");
    p.click(".wjobs button[data-ai=synopsis]");
    a.ok(p.text(".wcmd:not([hidden])").contains("--field synopsis"), "장면 요약은 줄거리 칸을 제안한다");
    a.eq(p.count(".wprops details.wp"), 1, "제안 한 줄");
    a.ok(p.text(".wprops details.wp summary").contains("대기"), "제안 상태가 보인다");
    a.eq(p.attr(".wprops a.wgo", "href"), Some("/write/100?at=201&view=text&compare=31".to_owned()), "'비교'는 그 제안의 비교 화면을 연다");
    a.eq(p.count(".wprops button"), 0, "제안 줄에는 본문을 바로 바꾸는 단추가 없다");
    p.click("form.wprop [name=text]");
    p.type_text("지수가 눈길을 나선다.");
    p.click("form.wprop button[type=submit]");
    p.until("ms-propose", |_| !ops(&sent, "ms-propose").is_empty());
    a.eq(
        ops(&sent, "ms-propose")[0].clone(),
        json!({"op": "ms-propose", "id": 201, "version": 6, "text": "지수가 눈길을 나선다.", "field": "synopsis", "note": "장면 요약"}),
        "붙여 넣은 글이 제안으로 간다",
    );
    a.eq(ops(&sent, "ms-set").len(), 0, "제안은 본문을 바꾸지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "AI 칸: 문맥 요약, 제안 올리기, 제안 목록");
}

#[test]
fn narrow_has_drawers_and_one_column() {
    let w = Web::start(routes());
    let (sent, version): (RefCell<Vec<Value>>, Cell<i64>) = (RefCell::new(Vec::new()), Cell::new(3));
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        // 가짜 API 의 글은 늘 판 3 이다. 고친 뒤에 다시 받은 페이지가 올라간 판을 싣게 바꿔 준다
        "/write/100" => Answer::html(&w.body(r.path()).replace(r#"data-version="3""#, &format!(r#"data-version="{}""#, version.get())), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            if got["op"] == "ms-set" {
                version.set(version.get() + 1);
            }
            Answer::json(200, &answer(&got, version.get()))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(CHAPTER);
    p.wait_shown(".wcards .wcard");

    // 가운데가 먼저, 카드는 한 줄
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.ok(p.visible(".wmid") && !p.visible(".wbind") && !p.visible(".wai"), "가운데만 보인다");
    let cols = p.eval("getComputedStyle(document.querySelector('.wcards')).gridTemplateColumns.split(' ').length");
    a.eq(cols, json!(1), "카드는 한 줄이다");
    a.eq(style(&mut p, ".wmid", "fontSize"), "16px".to_owned(), "글자는 16px 이다");
    a.eq(style(&mut p, "form.wadd [name=title]", "fontSize"), "16px".to_owned(), "칸의 글자도 16px 이다");
    // 새 글 칸은 제목과 종류, 추가 단추가 늘 보인다. 제목보다 종류를 먼저 고를 수 있다(아이패드에서 접힌 칸은 종류를 못 골랐다, 2026-11-28)
    a.ok(
        p.visible("form.wadd [name=title]")
            && p.visible("form.wadd select[name=role]")
            && p.visible("form.wadd button")
            && !p.visible("form.wadd textarea"),
        "새 글 칸은 줄거리만 접혀 있다",
    );
    let role = p.rect("form.wadd select[name=role]");
    p.eval("document.querySelector('form.wadd [name=title]').focus()");
    a.ok(p.visible("form.wadd textarea"), "제목을 누르면 줄거리 칸이 펴진다");
    a.eq(p.rect("form.wadd select[name=role]").y, role.y, "줄거리 칸이 펴져도 종류 칸은 제자리다");
    for sel in [".wbar > button", ".wcard .grip", "form.wadd button", "form.wadd input"] {
        let hs = sizes(&mut p, sel);
        a.ok(!hs.is_empty() && hs.iter().all(|h| *h >= 44.0), format!("{sel} 은 44px 이상이다 {hs:?}"));
    }
    p.eval("document.activeElement.blur()");

    // 손잡이를 끌어 맨 아래로
    let (grip, last) = (p.rect(".wcard[data-ms='201'] .grip").center(), p.rect(".wcard[data-ms='203']"));
    let touch = |p: &mut Page<'_>, kind: &str, at: Option<(f64, f64)>| {
        let points = at.map_or(json!([]), |(x, y)| json!([{"x": x, "y": y}]));
        p.call("Input.dispatchTouchEvent", json!({"type": kind, "touchPoints": points}));
    };
    touch(&mut p, "touchStart", Some(grip));
    for step in 1..=6 {
        let k = f64::from(step) / 6.0;
        touch(&mut p, "touchMove", Some((grip.0, grip.1 + (last.y + last.h * 0.9 - grip.1) * k)));
    }
    a.ok(p.count(".wcard.dragging") == 1 && resting(&mut p), "손가락으로 끄는 동안 새로 고침이 쉰다");
    // 떼기 전에 잠깐 멈춘다. 움직이던 채로 떼면 리눅스 Chromium 이 튕김으로 보고 바로 뒤의 누름(차례 단추)을 버린다
    p.idle(150);
    touch(&mut p, "touchEnd", None);
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 201, "parent": 111}), "한 줄 카드도 끌어 옮긴다");
    a.check(&mut c, "좁은 화면: 가운데 먼저, 한 줄 카드, 손잡이로 끌기");

    // 차례 서랍
    let mut a = Asserts::default();
    p.wait_for("!document.querySelector('.dragging')");
    p.tap(".wbar button[data-wopen=bind]");
    p.wait_shown(".wbind");
    let (r, wide) = (p.rect(".wbind"), p.eval("innerWidth").as_f64().unwrap_or(0.0));
    a.ok(r.x == 0.0 && r.w < wide && r.h >= 700.0, format!("차례는 왼쪽 서랍이다 {} {} {}", r.x, r.w, r.h));
    a.eq(style(&mut p, ".wbind", "position"), "fixed".to_owned(), "서랍은 화면 위에 뜬다");
    a.ok(on_top(&mut p, ".wbind", 100.0, 300.0), "서랍이 가림막 위에 있다");
    a.eq(p.text(".wbind a.on .t"), "1장".to_owned(), "서랍에서도 고른 글이 켜져 있다");
    a.eq(style(&mut p, ".wbind", "fontSize"), "16px".to_owned(), "서랍의 글자는 16px 이다");
    let hs = sizes(&mut p, ".wbind a, .wbind .wclose");
    a.ok(hs.len() >= 6 && hs.iter().all(|h| *h >= 44.0), format!("차례 줄은 44px 이상이다 {hs:?}"));
    a.ok(fits(&mut p), "서랍을 열어도 가로로 넘치지 않는다");
    a.ok(!resting(&mut p), "서랍만 열어 둔 것은 새로 고침을 막지 않는다");
    // 새로 고침이 main 을 갈아 끼워도 서랍은 열린 채다
    p.eval("document.querySelector('.write').dataset.old = '1'; reload()");
    p.wait_for("!document.querySelector('.write').dataset.old");
    a.ok(p.visible(".wbind"), "새로 고친 뒤에도 서랍이 열려 있다");
    let shut = p.rect(".wbind .wclose").center();
    a.ok(on_top(&mut p, ".wbind .wclose", shut.0, shut.1), "닫기 단추가 눌린다");
    p.tap(".wbind .wclose");
    p.wait_for("!document.body.dataset.wopen");
    a.ok(!p.visible(".wbind"), "닫기를 누르면 닫힌다");
    // 서랍 밖(가림막)을 눌러도 닫힌다
    p.tap(".wbar button[data-wopen=bind]");
    p.wait_shown(".wbind");
    touch(&mut p, "touchStart", Some((370.0, 300.0)));
    touch(&mut p, "touchEnd", None);
    p.wait_for("!document.body.dataset.wopen");
    a.check(&mut c, "좁은 화면: 차례 서랍");

    // AI 칸은 아래에서 올라온다. 휴대폰에서도 문맥과 제안을 보고 올린다
    let mut a = Asserts::default();
    sent.borrow_mut().clear();
    p.goto(SCENE);
    p.wait_shown(".wmid .val.md");
    a.ok(fits(&mut p), "본문 화면도 가로로 넘치지 않는다");
    a.eq(style(&mut p, ".wmid .val.md", "fontSize"), "16px".to_owned(), "본문 글자는 16px 이다");
    p.tap(".wbar button[data-wopen=ai]");
    p.wait_shown(".wai");
    let (r, tall) = (p.rect(".wai"), p.eval("innerHeight").as_f64().unwrap_or(0.0));
    a.ok(
        r.x == 0.0 && (r.w - wide).abs() < 1.0 && (r.y + r.h - tall).abs() < 1.0,
        format!("AI 칸은 아래 서랍이다 {} {} {}", r.x, r.w, r.y + r.h),
    );
    a.ok(on_top(&mut p, ".wai", 195.0, tall - 20.0), "AI 칸이 아래 탭 막대와 가림막 위에 있다");
    a.eq(p.eval("document.activeElement.matches('.wai .wclose')"), json!(true), "서랍을 열면 초점이 서랍 안으로 간다");
    p.eval("for (const d of document.querySelectorAll('.wai details')) d.open = true");
    a.ok(p.text(".wctx").contains("둘째 장면"), "문맥 요약이 보인다");
    a.eq(p.count(".wprops details.wp"), 1, "제안 목록이 보인다");
    let hs = sizes(&mut p, ".wjobs button, .wai details > summary, .wai .wclose, form.wprop button, form.wprop textarea, form.wprop input");
    a.ok(hs.len() >= 9 && hs.iter().all(|h| *h >= 44.0), format!("AI 칸의 누르는 곳은 44px 이상이다 {hs:?}"));
    a.eq(style(&mut p, "form.wprop [name=text]", "fontSize"), "16px".to_owned(), "붙여 넣는 칸의 글자는 16px 이다");
    p.tap("form.wprop [name=text]");
    p.type_text("눈이 내렸다. 지수는 문을 열고 나섰다.");
    p.tap("form.wprop button[type=submit]");
    p.until("ms-propose", |_| !ops(&sent, "ms-propose").is_empty());
    let sent_one = ops(&sent, "ms-propose")[0].clone();
    a.eq(json!([sent_one["field"], sent_one["note"], sent_one["version"]]), json!(["body", "이어 쓰기", 3]), "휴대폰에서도 제안을 올린다");
    p.press("Escape");
    p.wait_for("!document.body.dataset.wopen");
    a.eq(p.eval("document.activeElement.matches('.wbar button[data-wopen=ai]')"), json!(true), "닫으면 초점이 연 단추로 돌아간다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "좁은 화면: AI 서랍에서 문맥을 보고 제안을 올린다");
}

/// 비교 화면: 가운데에 지금 글과 제안이 나란히 서고, 고른 조각만 넣는다. 판이 다르면 넣지 않고 지금 글을 다시 보여 준다.
#[test]
fn compare_picks_pieces_and_stops_on_conflict() {
    let w = Web::start(compare_routes());
    let (sent, conflict): (RefCell<Vec<Value>>, Cell<bool>) = (RefCell::new(Vec::new()), Cell::new(false));
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        // 넣기가 판 충돌로 거절된 뒤에는 API 가 그 제안을 「그 뒤 글이 바뀜」으로 돌려준다(가짜 API 에서는 33 번이 그 모양이다)
        "/write/100" if conflict.get() => Answer::html(&w.body(&r.path().replace("compare=31", "compare=33")), ""),
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            if got["op"] == "ms-accept" && conflict.get() {
                Answer::json(409, &json!({"error": "version_conflict", "item": {"id": 201, "version": 4}}))
            } else {
                Answer::json(200, &json!({"ok": true}))
            }
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto(TEXT);
    p.wait_shown(".wprops a.wgo");

    // AI 칸의 「비교」가 가운데에 비교 화면을 편다
    let mut a = Asserts::default();
    a.eq(p.count(".wprops a.wgo"), 3, "제안마다 여는 단추가 있다");
    // 접힌 줄 안의 글이라 보이는 글(innerText)이 아니라 담긴 글을 읽는다
    let inside =
        |p: &mut Page<'_>, sel: &str| p.eval(&format!("document.querySelector({sel:?}).textContent")).as_str().unwrap_or("").to_owned();
    a.eq(inside(&mut p, ".wp[data-status=open] a.wgo"), "비교".to_owned(), "열린 제안은 '비교'다");
    a.eq(inside(&mut p, ".wp[data-status=accepted] a.wgo"), "보기".to_owned(), "닫힌 제안은 '보기'다");
    let put = inside(&mut p, ".wp[data-status=accepted]");
    a.ok(put.contains("반영한 사람 user") && put.contains("스냅샷 #7"), format!("넣은 제안에는 넣은 사람과 스냅샷이 보인다: {put}"));
    // 상태 글자는 사용자가 정할 열린 제안에만 단다(UI 규칙 6)
    let open = p.count(".wp[data-status=open]");
    a.ok(open > 0 && p.count(".wp[data-status=open] summary .badge") == open, "열린 제안 줄마다 「대기」가 붙는다");
    a.eq(p.count(".wp[data-status=accepted] summary .badge"), 0, "닫힌 제안 줄에는 상태 글자가 없다");
    p.eval("document.querySelector('.wprops a.wgo[href$=\"compare=31\"]').click()");
    p.wait_shown(".wcmp");
    a.eq(p.eval("location.href"), json!(COMPARE), "비교 주소로 간다");
    a.eq(p.count(".wmid form.iedit"), 0, "비교하는 동안 본문 칸은 없다");
    a.eq(heads(&mut p), json!("지금 글|제안"), "왼쪽이 지금 글, 오른쪽이 제안이다");
    let (old, new) = (p.rect(".cpiece .cold"), p.rect(".cpiece .cnew"));
    a.ok(old.x + old.w <= new.x && (old.y - new.y).abs() < 1.0, format!("조각은 나란히 선다 {} {} {}", old.x, old.w, new.x));
    a.eq(p.count(".cpiece"), 2, "바뀐 조각 둘");
    a.eq(p.count(".cpiece input:checked"), 2, "처음에는 모두 고른 채다");
    a.eq(p.text(".cpiece .cold"), "눈이 내렸다.".to_owned(), "왼쪽은 지금 글의 그 줄이다");
    a.eq(p.text(".cpiece .cnew"), "밤새 눈이 내렸다.".to_owned(), "오른쪽은 제안의 그 줄이다");
    a.ok(p.text(".csame").contains("지수는 문을 열었다."), "같은 글도 같이 보인다");
    a.ok(style(&mut p, ".cold", "backgroundColor") != style(&mut p, ".cnew", "backgroundColor"), "빠지는 글과 들어오는 글의 바탕이 다르다");
    a.ok(p.text(".wcmp").contains("제안한 사람 claude-code"), "누가 제안했는지 보인다");
    a.eq(p.text("button.cin"), "모두 반영".to_owned(), "다 골랐으면 '모두 반영'다");
    a.eq(p.attr(".wp[open] a.wgo", "aria-current"), Some("true".to_owned()), "AI 칸에 보고 있는 제안이 켜져 있다");
    a.ok(resting(&mut p), "비교하는 동안 새로 고침이 쉰다");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.check(&mut c, "비교: 가운데에 지금 글과 제안이 나란히, 조각마다 고르는 칸");

    // 조각 고르기와 누름 모양
    let mut a = Asserts::default();
    let rest = style(&mut p, "label.cpick", "backgroundColor");
    p.hover("label.cpick");
    a.ok(style(&mut p, "label.cpick", "backgroundColor") != rest, "조각 줄에 올리면 바탕이 바뀐다");
    p.click(".cpiece input[data-n='1']");
    a.eq(p.text("button.cin"), "선택한 1곳 반영".to_owned(), "고른 수가 단추에 보인다");
    a.eq(style(&mut p, ".cpiece:has(input[data-n='1']) .cnew", "opacity"), "0.5".to_owned(), "고르지 않은 조각의 제안은 흐리다");
    p.click(".cpiece input[data-n='2']");
    a.eq(p.attr("button.cin", "disabled"), Some(String::new()), "고른 조각이 없으면 넣지 못한다");
    p.click(".cpiece input[data-n='2']");

    // 판이 다르면 넣지 않는다
    conflict.set(true);
    p.click("button.cin");
    p.wait_shown(".cwarn");
    a.eq(
        ops(&sent, "ms-accept"),
        vec![json!({"op": "ms-accept", "id": 201, "proposal": 31, "version": 3, "pieces": [2]})],
        "고른 조각 번호와 읽은 판을 보낸다",
    );
    a.ok(
        p.text(".cwarn").contains("반영하지 않아요") && p.text(".cwarn").contains("본문은 그대로"),
        format!("까닭을 알린다: {}", p.text(".cwarn")),
    );
    a.ok(p.text(".wcmp .said").contains("반영하지 않았어요"), "방금 넣기가 안 된 것을 알린다");
    a.eq(p.text(".cpiece.whole .cold"), "눈이 내렸다.\n\n지수는 문을 열었다.".to_owned(), "지금 글을 다시 보여 준다");
    a.eq(p.count("button.cin") + p.count(".cpiece input"), 0, "넣기와 고르는 칸이 없다");
    a.eq(p.count("button.crej"), 1, "거절은 할 수 있다");
    a.eq(p.eval("location.href"), json!(COMPARE), "비교 화면에 머문다");
    a.ok(!resting(&mut p), "넣을 수 없는 제안은 새로 고침을 막지 않는다");
    a.check(&mut c, "비교: 조각 고르기, 판이 다르면 넣지 않고 지금 글과 까닭을 보인다");

    // 넣기와 거절. 끝나면 본문으로 돌아간다
    let mut a = Asserts::default();
    conflict.set(false);
    sent.borrow_mut().clear();
    p.goto(COMPARE);
    p.wait_shown("button.cin");
    p.click("button.cin");
    p.wait_for(&format!("location.href === {TEXT:?} && !!document.querySelector('.wmid form.iedit')"));
    a.eq(
        ops(&sent, "ms-accept"),
        vec![json!({"op": "ms-accept", "id": 201, "proposal": 31, "version": 3, "pieces": [1, 2]})],
        "모두 반영는 조각을 다 보낸다",
    );
    p.goto(COMPARE);
    p.wait_shown("button.crej");
    p.click("button.crej");
    p.wait_for(&format!("location.href === {TEXT:?}"));
    a.eq(ops(&sent, "ms-reject"), vec![json!({"op": "ms-reject", "id": 201, "proposal": 31})], "거절은 제안만 닫는다");
    a.eq(ops(&sent, "ms-set").len(), 0, "넣기도 거절도 본문을 바로 고치는 길(ms-set)로 가지 않는다");

    // 닫힌 제안은 읽기만 한다
    p.goto("http://engram.test/write/100?at=201&view=text&compare=34");
    p.wait_shown(".wcmp.was");
    a.eq(p.count(".wcmp button") + p.count(".wcmp input"), 0, "닫힌 제안에는 단추도 고르는 칸도 없다");
    a.eq(p.count("h1 .badge"), 0, "닫힌 제안 머리에는 상태 글자가 없다");
    a.ok(
        p.text(".wcmp").contains("반영한 사람 user") && p.text(".wcmp").contains("스냅샷 #7"),
        "누가 넣었고 넣기 전 글이 어디 있는지 보인다",
    );
    a.eq(heads(&mut p), json!("제안 때의 글|제안"), "왼쪽은 제안 때의 글이다");
    a.ok(!resting(&mut p), "읽기만 하는 비교는 새로 고침을 막지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "비교: 넣기와 거절은 수락, 거절 길로만 가고, 닫힌 제안은 읽기만 한다");
}

/// 휴대폰에서도 제안을 비교해 넣는다. 지금 글 아래에 제안이 쌓이고 같은 글은 한 번만 보인다.
#[test]
fn compare_stacks_on_phone() {
    let w = Web::start(compare_routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto(TEXT);
    p.wait_shown(".wmid .val.md");

    // AI 서랍의 「비교」로 연다
    let mut a = Asserts::default();
    p.tap(".wbar button[data-wopen=ai]");
    p.wait_shown(".wai");
    p.tap(".wprops li:last-child summary");
    p.wait_shown(".wprops a.wgo[href$='compare=31']");
    p.tap(".wprops a.wgo[href$='compare=31']");
    p.wait_shown(".wcmp");
    a.eq(p.eval("location.href"), json!(COMPARE), "비교 주소로 간다");
    a.ok(!p.visible(".wai"), "비교가 열리면 서랍은 닫혀 있다");
    let hs = sizes(&mut p, ".wcmp a.wgo");
    a.ok(hs.len() == 1 && hs[0] >= 44.0, format!("'닫기'는 44px 이상이다 {hs:?}"));
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.ok(!p.visible(".ccols"), "칸 이름 줄은 없다");
    let (old, new) = (p.rect(".cpiece .cold"), p.rect(".cpiece .cnew"));
    a.ok(
        old.y + old.h <= new.y + 1.0 && (old.x - new.x).abs() < 1.0,
        format!("지금 글 아래에 제안이 쌓인다 {} {} {}", old.y, old.h, new.y),
    );
    let label = |p: &mut Page<'_>, sel: &str| p.eval(&format!("getComputedStyle(document.querySelector({sel:?}), '::before').content"));
    a.eq(json!([label(&mut p, ".cold"), label(&mut p, ".cnew")]), json!(["\"지금 글\"", "\"제안\""]), "쌓인 칸마다 이름이 붙는다");
    a.eq(
        p.eval("[...document.querySelectorAll('.csame > :last-child')].filter(e => e.offsetParent).length"),
        json!(0),
        "같은 글은 한 번만 보인다",
    );
    a.eq(style(&mut p, ".ctext", "fontSize"), "16px".to_owned(), "글자는 16px 이다");
    let hs = sizes(&mut p, ".wcmp label.cpick, .wcmp button, .wcmp a.wgo");
    a.ok(hs.len() == 5 && hs.iter().all(|h| *h >= 44.0), format!("누르는 곳은 44px 이상이다 {hs:?}"));
    a.ok(resting(&mut p), "비교하는 동안 새로 고침이 쉰다");
    a.check(&mut c, "좁은 화면 비교: 서랍에서 열고, 위아래로 쌓인다");

    // 조각 줄을 눌러 빼고 넣는다
    let mut a = Asserts::default();
    p.tap(".cpiece:has(input[data-n='1']) label.cpick");
    p.wait_for("document.querySelector('button.cin').textContent === '선택한 1곳 반영'");
    // 보기 전환이 제 줄을 가지면서 단추가 아래 메뉴 줄 밑으로 내려갔다. 밀어 올려서 누른다
    p.eval("document.querySelector('button.cin').scrollIntoView({block: 'center'})");
    p.tap("button.cin");
    p.wait_for(&format!("location.href === {TEXT:?}"));
    a.eq(
        ops(&sent, "ms-accept"),
        vec![json!({"op": "ms-accept", "id": 201, "proposal": 31, "version": 3, "pieces": [2]})],
        "휴대폰에서도 고른 조각만 넣는다",
    );
    a.eq(ops(&sent, "ms-set").len(), 0, "본문을 바로 고치는 길로 가지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "좁은 화면 비교: 조각 줄을 눌러 고르고 넣는다");
}

/// 비교는 그 글의 제안만 편다. 긴 글의 같은 곳은 조각 곁의 두 줄씩만 보이고 가운데는 접힌다.
#[test]
fn compare_is_for_this_scene() {
    let w = Web::start(compare_routes());
    assert_eq!(w.get("/write/100?at=201&compare=36").0, 404, "다른 글의 제안");
    assert_eq!(w.get("/write/100?at=201&compare=99").0, 404, "없는 제안");
    assert_eq!(w.get("/write/100?at=201&compare=3x").0, 404, "숫자가 아닌 제안 id");
    assert_eq!(w.get("/write/100?compare=31").0, 404, "원고 자체에는 비교가 없다");
    let (code, body) = w.get("/write/100?at=201&compare=35");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(
        &main,
        r#"<section class="wcmp comparing" data-id="201" data-version="3" data-proposal="35" data-back="/write/100?at=201&amp;view=text""#,
    );
    assert_eq!(main.matches(r#"<details class="cskip"><summary>같은 글 8줄</summary>"#).count(), 2, "조각 앞뒤의 긴 같은 글은 접힌다");
    has(
        &main,
        r#"<div class="ctext">9번째 문단
10번째 문단</div>"#,
    );
    has(
        &main,
        r#"<label class="cpick"><input type="checkbox" data-n="1" checked><b>변경 1</b> <span class="m">11번째 줄 | 1줄을 1줄로</span></label><div class="ctext cold">11번째 문단</div><div class="ctext cnew">고친 문단</div>"#,
    );
    assert!(!main.contains("form class=\"iedit"), "비교하는 동안 본문 칸은 없다");
    // 그 뒤 글이 바뀐 제안: 넣기 없이 지금 글과 제안을 통째로 보인다
    let main = main_of(&w.get("/write/100?at=201&compare=33").1);
    has(&main, r#"<section class="wcmp" data-id="201""#);
    has(&main, "제안은 버전 2, 지금은 버전 3");
    assert!(!main.contains("class=\"cin\"") && !main.contains("type=\"checkbox\""), "넣지 못한다");
    has(&main, r#"<button type="button" class="crej">거절</button>"#);
}

/// 연재 그릇(130)과 회차 넷. 301 은 1화(목표는 원고의 기본값 5,000자), 302 는 2화(자기 목표 3,000자를 넘겼다),
/// 303 은 번호를 아직 안 적은 회차, 304 는 회차 사이에 낀 장면이다. 글자 수와 목표는 062 의 `/ms/children`·`/ms/scene` 이 준다.
fn episode_routes() -> Routes {
    let mut one =
        scene(301, "눈 오는 날", "episode", json!({"id": 130, "kind": "note", "title": "연재", "pos": 1}), json!({"episode_no": 1}));
    one["count"] = json!({"id": 301, "words": 5, "chars": 15, "total_words": 5, "total_chars": 15, "docs": 1, "target": null,
                          "chars_sp": 18, "total_chars_sp": 18, "target_chars": 5000});
    one["open_proposals"] = json!([]);
    routes()
        .set(
            "/ms/children?id=100",
            level(
                100,
                "project",
                "겨울 원고",
                vec![
                    row(110, 1, "초고", "folder", 2, json!({})),
                    row(120, 2, "자료", "folder", 1, json!({"include": "제외"})),
                    row(130, 3, "연재", "folder", 4, json!({})),
                ],
            ),
        )
        .set(
            "/ms/children?id=130",
            level(
                130,
                "note",
                "연재",
                vec![
                    row(301, 1, "눈 오는 날", "episode", 0, json!({"episode_no": 1, "chars_sp": 4812, "target_chars": 5000})),
                    row(302, 2, "역에서", "episode", 0, json!({"episode_no": 2, "chars_sp": 5120, "target_chars": 3000, "label": "파랑"})),
                    row(303, 3, "번호 없는 화", "episode", 0, json!({"episode_no": null, "chars_sp": 0, "target_chars": 5000})),
                    row(304, 4, "메모", "scene", 0, json!({"episode_no": null, "chars_sp": 40, "target_chars": null})),
                ],
            ),
        )
        .set("/ms/children?id=301", level(301, "note", "눈 오는 날", vec![]))
        .set("/ms/words?id=130", words(130, 900, 9972))
        .set(
            "/ms/scene?id=130",
            scene(130, "연재", "folder", json!({"id": 100, "kind": "project", "title": "겨울 원고", "pos": 3}), json!({})),
        )
        .set("/ms/scene?id=301", one)
        .set("/ms/proposals?id=130", json!([]))
        .set("/ms/proposals?id=301", json!([]))
}

const SERIAL: &str = "http://engram.test/write/100?at=130";
const EPISODE: &str = "http://engram.test/write/100?at=301";

/// 회차: 차례와 카드에 「N화」와 공백 포함 글자 수, 새 글은 회차가 먼저이고 다음 번호가 붙는다.
/// 본문 아래에는 「공백 포함 N자 / 목표 M자」와 막대가 있고 쓰는 동안 바로 바뀐다. 회차 번호·목표 글자·발행일은 정보 칸에서 `ms-set` 으로 고친다.
#[test]
fn episodes_show_number_and_count() {
    let w = Web::start(episode_routes());
    let (sent, version): (RefCell<Vec<Value>>, Cell<i64>) = (RefCell::new(Vec::new()), Cell::new(3));
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()).replace(r#"data-version="3""#, &format!(r#"data-version="{}""#, version.get())), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            if got["op"] == "ms-set" {
                version.set(version.get() + 1);
            }
            Answer::json(200, &answer(&got, version.get()))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(SERIAL);
    p.wait_shown(".wcards .wcard");
    p.eval("localStorage.clear()");

    let mut a = Asserts::default();
    let foot = |p: &mut Page<'_>, id: i64| p.text(&format!(".wcard[data-ms='{id}'] .m"));
    a.eq(p.text(".wcard[data-ms='301'] .ep"), "1화".to_owned(), "카드에 회차 번호가 보인다");
    let bars = p.eval("['301','302','303'].map(i=>document.querySelector(`.wcard[data-ms='${i}']`).dataset.g).join()");
    a.eq(bars, json!("9,10,0"), "목표가 있는 회차 카드는 채운 만큼(열 칸)을 적는다");
    a.eq(foot(&mut p, 301), "4,812자 / 5,000자".to_owned(), "회차 카드는 공백 포함 글자 수와 목표다");
    a.eq(foot(&mut p, 302), "5,120자 / 3,000자".to_owned(), "자기 목표가 있는 회차");
    a.ok(p.text(".wcard[data-ms='303'] .top").contains("회차"), "번호가 없는 회차는 종류 이름이 보인다");
    a.eq(p.count(".wcard[data-ms='303'] .ep"), 0, "번호가 없으면 'N화'가 없다");
    a.eq(foot(&mut p, 304), "단어 120".to_owned(), "장면 카드는 그대로 낱말 수다");
    let bind = ".wbind a[href='/write/100?at=301']";
    a.eq(
        json!([p.text(&format!("{bind} .ep")), p.text(&format!("{bind} .t")), p.text(&format!("{bind} .wn"))]),
        json!(["1화", "눈 오는 날", "4,812"]),
        "차례 줄",
    );
    a.eq(p.count(".wbind a[href='/write/100?at=304'] .wn"), 0, "차례의 장면에는 글자 수가 없다");
    a.eq(p.eval("document.querySelector('form.wadd [name=role]').value"), json!("episode"), "회차가 든 그릇의 새 글은 회차가 먼저다");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    p.click("form.wadd [name=title]");
    p.type_text("셋째 화");
    p.press("Enter");
    p.until("ms-add", |_| !ops(&sent, "ms-add").is_empty());
    let add = ops(&sent, "ms-add")[0].clone();
    a.eq(
        json!([add["parent"], add["title"], add["role"], add["episode_no"]]),
        json!([130, "셋째 화", "episode", "3"]),
        "새 회차는 보이는 가장 큰 번호의 다음 번호로 간다",
    );
    p.wait_for("document.querySelector('form.wadd [name=title]').value === ''");
    a.check(&mut c, "회차: 카드와 차례의 N화, 글자 수, 새 회차 번호");

    let mut a = Asserts::default();
    sent.borrow_mut().clear();
    p.goto(EPISODE);
    p.wait_shown(".wmid .val.md");
    let tally = p.text(".wcount");
    for part in ["공백 포함 18자 / 목표 5,000자", "공백 빼고 15자", "단어 5"] {
        a.ok(tally.contains(part), format!("글자 수 줄에 '{part}': {tally}"));
    }
    let meter = |p: &mut Page<'_>| p.eval("(m => [m.max, m.value, m.classList.contains('full')])(document.querySelector('.wprog'))");
    a.eq(meter(&mut p), json!([5000, 18, false]), "목표 대비 막대");
    a.ok(p.rect(".wprog").h <= 6.0 && p.rect(".wprog").w > 100.0, "막대는 가늘고 길다");
    p.click(".wmid .val.md");
    p.wait_shown(BODY);
    p.eval(&format!("(() => {{ const t = document.querySelector({BODY:?}); t.setSelectionRange(t.value.length, t.value.length); }})()"));
    p.type_text(" 밖은 추웠다.\n");
    a.eq(json!([p.text(".wsp"), p.text(".wns")]), json!(["26", "21"]), "쓰는 동안 글자 수가 바로 바뀐다(줄바꿈은 세지 않는다)");
    a.eq(meter(&mut p), json!([5000, 26, false]), "막대도 따라 바뀐다");
    p.eval(&format!(
        "(t => {{ t.value = '가 '.repeat(2500); t.dispatchEvent(new Event('input', {{bubbles: true}})); }})(document.querySelector({BODY:?}))"
    ));
    a.eq(json!([p.text(".wsp"), meter(&mut p)]), json!(["5,000", [5000, 5000, true]]), "목표를 채우면 막대 색이 바뀐다");
    p.blur(BODY);
    p.until("본문 저장", |_| !ops(&sent, "ms-set").is_empty());
    p.wait_shown(".wmid .val.md");

    // 정보 칸의 회차 칸
    sent.borrow_mut().clear();
    a.ok(p.text(".weye").contains("1화"), "제목 위 줄에 회차 번호가 보인다");
    p.click(".wai button[data-wside=info]");
    p.wait_shown(".winfo");
    let field = |p: &mut Page<'_>, name: &str, k: &str| p.eval(&format!("document.querySelector('.winfo input[name={name}]').{k}"));
    a.eq(
        json!([field(&mut p, "episode_no", "value"), field(&mut p, "target_chars", "value"), field(&mut p, "target_chars", "placeholder")]),
        json!(["1", "", "공백 포함 5000"]),
        "회차 번호와, 비워 둔 목표 글자에는 원고의 기본값이 흐리게 보인다",
    );
    a.eq(p.count(".winfo input[name=published_at]"), 1, "발행일 칸이 있다");
    p.eval("document.querySelector('.winfo input[name=episode_no]').previousElementSibling.click()");
    p.wait_shown(".winfo input[name=episode_no]");
    p.eval("(i => { i.focus(); i.setSelectionRange(i.value.length, i.value.length); })(document.querySelector('.winfo input[name=episode_no]'))");
    p.type_text("2");
    p.blur(".winfo input[name=episode_no]");
    p.until("회차 번호 저장", |_| !ops(&sent, "ms-set").is_empty());
    let set = ops(&sent, "ms-set")[0].clone();
    a.eq(json!([set["episode_no"], set.as_object().map(|o| o.len())]), json!(["12", 4]), "회차 번호 한 칸만 ms-set 으로 간다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "회차 본문: 공백 포함 글자 수와 목표, 쓰는 동안 세기, 정보 칸");
}

/// 폰에서도 회차의 글자 수 줄과 막대가 화면 안에 든다. 장면에는 회차 칸이 없다.
#[test]
fn episode_fits_phone() {
    let w = Web::start(episode_routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(EPISODE);
    p.wait_shown(".wmid .val.md");
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    let (line, bar) = (p.rect(".wcount"), p.rect(".wprog"));
    a.ok(
        line.x >= 0.0 && line.x + line.w <= 390.0 && bar.x + bar.w <= 390.0 && bar.w > 100.0,
        format!("글자 수 줄과 막대가 화면 안이다 {} {}", line.w, bar.w),
    );
    p.goto(SERIAL);
    p.wait_shown(".wcards .wcard");
    a.ok(fits(&mut p), "회차 카드 판도 넘치지 않는다");
    a.eq(p.text(".wcard[data-ms='302'] .ep"), "2화".to_owned(), "폰 카드에도 회차 번호가 보인다");
    p.goto(SCENE);
    p.wait_shown(".wmid .val.md");
    a.eq(p.count(".winfo input[name=episode_no], .wprog"), 0, "장면에는 회차 칸과 막대가 없다");
    a.check(&mut c, "회차: 폰 화면");
}

/// 하루 목표와 오늘 쓴 양(072). 원고 화면 머리에 「오늘 N / 목표자」, 글의 글자 수 줄에 「오늘 +N자 · 하루 목표 …」가 있고 쓰는 동안 바로 바뀐다.
/// 하루 목표는 차례 「더보기」에서 바꾸고 그 칸만 `ms-goal` 로 간다. `/ms/daily` 가 없는 옛 API 에서는 이 줄과 칸이 없다.
#[test]
fn daily_shows_today_and_goal() {
    let daily = json!({"id": 100, "target": 3000, "today": 1500, "days": [{"day": "2026-11-27", "chars": 1500}], "notes": {"301": 240}});
    let w = Web::start(episode_routes().set("/ms/daily?id=100&days=1", daily));
    let old = Web::start(episode_routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/write/old" => Answer::html(&old.body("/write/100?at=301"), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            Answer::json(
                200,
                &if got["op"] == "ms-goal" { json!({"ok": true, "item": {"id": 100, "version": 2}}) } else { answer(&got, 4) },
            )
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto("http://engram.test/write/100");
    p.wait_shown(".wsum");
    p.eval("localStorage.clear()");
    let mut a = Asserts::default();
    a.ok(p.text(".wsum").ends_with("오늘 1,500 / 3,000자"), format!("원고 머리에 오늘 쓴 양과 목표: {}", p.text(".wsum")));
    p.goto(SERIAL);
    p.wait_shown(".wcards .wcard");
    a.ok(!p.text(".wsum").contains("오늘"), "그릇의 합계 줄에는 없다(원고 전체의 값이다)");

    p.goto(EPISODE);
    p.wait_shown(".wmid .val.md");
    let tally = p.text(".wcount");
    a.ok(tally.contains("오늘 +240자 | 하루 목표 1,500 / 3,000자"), format!("글자 수 줄: {tally}"));
    p.click(".wmid .val.md");
    p.wait_shown(BODY);
    p.eval(&format!("(() => {{ const t = document.querySelector({BODY:?}); t.setSelectionRange(t.value.length, t.value.length); }})()"));
    p.type_text(" 밖은 추웠다.\n");
    a.eq(json!([p.text(".wsp"), p.text(".wday"), p.text(".wdall")]), json!(["26", "+248", "1,508"]), "쓰는 동안 오늘 쓴 양도 같이 바뀐다");
    p.eval(&format!(
        "(t => {{ t.value = ''; t.dispatchEvent(new Event('input', {{bubbles: true}})); }})(document.querySelector({BODY:?}))"
    ));
    a.eq(json!([p.text(".wday"), p.text(".wdall")]), json!(["+222", "1,482"]), "지우면 줄어든다");
    p.eval(&format!(
        "(t => {{ t.value = '눈'; t.dispatchEvent(new Event('input', {{bubbles: true}})); }})(document.querySelector({BODY:?}))"
    ));
    p.blur(BODY);
    p.until("본문 저장", |_| !ops(&sent, "ms-set").is_empty());
    p.wait_shown(".wmid .val.md");

    // 하루 목표 바꾸기
    p.click(".wbind details.wmore > summary");
    p.wait_shown(".wgoal button.val");
    a.eq(p.text(".wgoal button.val"), "3000".to_owned(), "지금 목표가 보인다");
    p.click(".wgoal button.val");
    p.wait_shown(".wgoal input[name=daily_target]");
    p.eval("(i => { i.focus(); i.select(); })(document.querySelector('.wgoal input[name=daily_target]'))");
    p.type_text("2000");
    p.blur(".wgoal input[name=daily_target]");
    p.until("목표 저장", |_| !ops(&sent, "ms-goal").is_empty());
    a.eq(
        ops(&sent, "ms-goal")[0].clone(),
        json!({"op": "ms-goal", "id": 100, "version": 1, "daily_target": "2000"}),
        "하루 목표 한 칸만 원고의 버전과 함께 간다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");

    p.goto("http://engram.test/write/old");
    p.wait_shown(".wmid .val.md");
    a.eq(p.count(".wday, .wdall, .wgoal"), 0, "옛 API 에서는 오늘 쓴 양과 목표 칸이 없다");
    a.ok(p.text(".wcount").contains("공백 포함 18자"), "글자 수 줄은 그대로다");
    a.check(&mut c, "하루 목표: 오늘 쓴 양, 쓰는 동안 세기, 목표 바꾸기, 옛 API");
}

/// 지적 한 줄(`/ms/findings` 의 줄).
fn finding(id: i64, kind: &str, quote: &str, over: Value) -> Value {
    common::with(
        &json!({"id": id, "item_id": 201, "base_version": 3, "kind": kind, "quote": quote, "against": null, "against_title": null, "note": null,
            "status": "open", "actor": "claude-code", "created_at": TS, "decided_by": null, "decided_at": null, "found": true}),
        over,
    )
}

fn finding_routes() -> Routes {
    // 긴 글의 끝 문장을 가리키는 지적이 있다. 누르면 그 문장이 보이는 곳까지 화면이 내려간다
    let long = format!("눈이 내렸다.\n\n{}지수는 오른손으로 문을 열었다.", "한 줄이 지나갔다.\n\n".repeat(80));
    let mut far = scene(201, "첫 장면", "scene", json!({"id": 111, "kind": "note", "title": "1장", "pos": 1}), json!({}));
    far["item"]["body"] = json!(long);
    routes().set("/ms/scene?id=201", far).set(
        "/ms/findings?id=201",
        json!([
            finding(42, "voice", "눈이 내렸다.", json!({})),
            finding(
                41,
                "setting",
                "지수는 오른손으로 문을 열었다.",
                json!({"against": 121, "against_title": "지수", "note": "시트에는 왼손잡이다"})
            ),
            finding(43, "time", "해가 <졌다>.", json!({"found": false})),
            finding(44, "thread", "한 줄이 지나갔다.", json!({"status": "skipped", "decided_by": "user", "decided_at": TS})),
        ]),
    )
}

/// 지적(073): AI 칸에 열린 지적이 본문 차례로 보이고, 문장을 누르면 본문 칸이 열려 그 문장이 선택된다. 본문에 없는 문장은 누를 수 없다.
/// 「고침」「넘김」「다시 열기」는 `ms-finding` 으로 표시만 보낸다. 일관성 검사는 제안이 아니라 지적으로 올리게 안내하고 직접 올리기 칸을 가린다.
#[test]
fn findings_select_sentence_and_mark() {
    let w = Web::start(finding_routes());
    let old = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/write/old" => Answer::html(&old.body("/write/100?at=201"), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            Answer::json(200, &json!({"ok": true, "finding": {"id": got["finding"], "status": got["mark"]}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(SCENE);
    p.wait_shown(".wmid .val.md");
    p.eval("localStorage.clear()");
    let mut a = Asserts::default();
    a.eq(
        p.eval("[...document.querySelectorAll('.wai > :is(h3, details), .wai > .wlive > h3')].map(e => e.matches('h3') ? e.textContent : e.className)"),
        json!(["제안 1", "지적 3", "wreq", "wup"]),
        "제안 아래에 지적이 열린 수와 함께 온다",
    );
    a.eq(
        p.eval("[...document.querySelectorAll('.wfinds > ul > .wfind')].map(e => e.dataset.finding + ' ' + e.querySelector('.badge').textContent)"),
        json!(["42 말투", "41 설정 충돌", "43 시간 어긋남"]),
        "열린 지적이 받은 차례로 종류와 함께 보인다",
    );
    let row = p.text(".wfind[data-finding='41']");
    a.ok(row.contains("시트에는 왼손잡이다") && row.contains("'지수'와 어긋남"), format!("까닭과 어긋난 글: {row}"));
    a.eq(p.count(".wfind[data-finding='43'] button.wfq"), 0, "본문에 없는 문장은 누를 수 없다");
    a.ok(
        p.text(".wfind[data-finding='43']").contains("해가 <졌다>.") && p.text(".wfind[data-finding='43'] .wlost") == "글이 바뀌었어요",
        "글이 바뀐 지적",
    );
    a.ok(p.eval("document.querySelector('.wfdone').open") == json!(false), "닫은 지적은 접혀 있다");
    a.eq(p.text(".wfdone > summary"), "닫은 지적 1".to_owned(), "닫은 수");

    // 문장을 누르면 본문 칸이 열리고 그 문장이 선택된다. 긴 글의 끝이라 화면도 내려간다
    p.click(".wfind[data-finding='41'] button.wfq");
    p.wait_shown(BODY);
    p.wait_for(&format!("(t => t.selectionEnd > t.selectionStart)(document.querySelector({BODY:?}))"));
    a.eq(
        p.eval(&format!("(t => t.value.slice(t.selectionStart, t.selectionEnd))(document.querySelector({BODY:?}))")),
        json!("지수는 오른손으로 문을 열었다."),
        "그 문장이 선택된다",
    );
    a.ok(p.eval(&format!("document.activeElement === document.querySelector({BODY:?})")) == json!(true), "초점이 본문 칸에 있다");
    p.wait_for("scrollY > 500");
    a.eq(ops(&sent, "ms-set").len(), 0, "선택만으로 본문이 저장되지 않는다");
    // 연 채로 다른 지적을 눌러도 그 문장으로 간다
    p.click(".wfind[data-finding='42'] button.wfq");
    p.wait_for(&format!("(t => t.selectionStart === 0 && t.selectionEnd === 7)(document.querySelector({BODY:?}))"));
    p.wait_for("scrollY < 300");

    // 표시: 고침, 넘김, 다시 열기
    p.click(".wfind[data-finding='42'] button[data-fmark=fixed]");
    p.until("고침", |_| ops(&sent, "ms-finding").len() == 1);
    p.wait_for("!document.querySelector('.wfinds').busy");
    p.click(".wfind[data-finding='41'] button[data-fmark=skipped]");
    p.until("넘김", |_| ops(&sent, "ms-finding").len() == 2);
    p.wait_for("!document.querySelector('.wfinds').busy");
    p.eval("document.querySelector('.wfdone').open = true");
    p.click(".wfind[data-finding='44'] button[data-fmark=open]");
    p.until("다시 열기", |_| ops(&sent, "ms-finding").len() == 3);
    a.eq(
        json!(ops(&sent, "ms-finding")),
        json!([
            {"op": "ms-finding", "id": 201, "finding": 42, "mark": "fixed"},
            {"op": "ms-finding", "id": 201, "finding": 41, "mark": "skipped"},
            {"op": "ms-finding", "id": 201, "finding": 44, "mark": "open"},
        ]),
        "지적과 표시만 간다",
    );
    a.eq(ops(&sent, "ms-set").len(), 0, "표시는 본문을 바꾸지 않는다");

    // 일관성 검사는 지적으로 올린다
    p.eval("for (const d of document.querySelectorAll('.wai > details')) d.open = true");
    p.click(".wjobs button[data-ai=check]");
    let cmd = p.text(".wcmd:not([hidden])");
    a.ok(cmd.contains("engram-cli ms flag 201 --version 3") && !cmd.contains("ms propose"), format!("지적으로 올리는 명령: {cmd}"));
    a.ok(!p.visible("details.wup"), "일관성 검사에는 직접 올리기 칸이 없다");
    p.click(".wjobs button[data-ai=polish]");
    a.ok(p.visible("details.wup") && p.text(".wcmd:not([hidden])").contains("ms propose"), "다른 일로 돌아오면 다시 보인다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");

    p.goto("http://engram.test/write/old");
    p.wait_shown(".wmid .val.md");
    a.eq(p.count(".wfinds, .wfind"), 0, "옛 API 에서는 지적 칸이 없다");
    a.check(&mut c, "지적: 목록, 문장 선택, 고침, 넘김, 다시 열기, 일관성 검사 안내, 옛 API");
}

/// 「맡기기」(080): /ai 에서 정한 원고 담당이 AI 칸에 보이고, 일(다듬기·이어 쓰기·장면 요약·일관성 검사)을 골라 누르면 `aijob` 으로
/// 이 글과 그 일만 보낸다. 기다리는 중이면 고를 수도 누를 수도 없고, 끝나면 제안이 저절로 올라오며, 실패한 까닭을 보여 준다.
/// 실행기가 맡는 담당이 있으면 빈 제안·지적 칸이 「맡기기」로 이끈다. 담당이 없거나 박스 봇이면 단추 대신 안내다. 담당을 못 읽는 API(모듈 꺼짐·옛 API)면 칸이 없다.
#[test]
fn ai_run_asks_the_assigned_worker() {
    let seat = |engine: &str, model: Value, effort: Value| json!([{"module": "report", "engine": "off"}, {"module": "manuscript", "engine": engine, "model": model, "effort": effort}]);
    let jobs = "/agent/jobs?module=manuscript&target=201&limit=1";
    let w = Web::start(
        routes()
            .set("/agent/assign", seat("claude", json!("opus"), json!("high")))
            .set(jobs, json!([]))
            .set("/ms/proposals?id=201", json!([]))
            .set("/ms/findings?id=201", json!([])),
    );
    let wait = Web::start(
        routes()
            .set("/agent/assign", seat("gemini", json!("gemini-3.8-flash"), Value::Null))
            .set(jobs, json!([{"id": 7, "state": "queued", "error": null}])),
    );
    let failed = Web::start(
        routes()
            .set("/agent/assign", seat("claude", Value::Null, Value::Null))
            .set(jobs, json!([{"id": 6, "state": "failed", "error": "로그인 필요 | claude 종료 1: <x>"}])),
    );
    let done = Web::start(
        routes()
            .set("/agent/assign", seat("claude", Value::Null, Value::Null))
            .set(jobs, json!([{"id": 7, "kind": "polish", "state": "done", "finished_at": "2026-11-29T08:55:46+09:00", "error": null}])),
    );
    let finished: Cell<bool> = Cell::new(false);
    let grok = Web::start(routes().set("/agent/assign", seat("grok", Value::Null, Value::Null)));
    let off = Web::start(routes().set("/agent/assign", seat("off", Value::Null, Value::Null)));
    let old = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let answer: Cell<u16> = Cell::new(409);
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| {
        let web = match r.pathname() {
            "/write/100" => &w,
            "/write/wait" if finished.get() => &done,
            "/write/wait" => &wait,
            "/write/failed" => &failed,
            "/write/grok" => &grok,
            "/write/off" => &off,
            "/write/old" => &old,
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                let code = answer.get();
                return Answer::json(code, &if code == 200 { json!({"ok": true}) } else { json!({"error": "no_worker"}) });
            }
            "/edit" => return Answer::json(200, &json!({"ok": true})),
            _ => return Answer::Abort,
        };
        Answer::html(&web.body("/write/100?at=201"), "")
    });
    p.init_script(NO_ASK);
    p.goto(SCENE);
    p.wait_shown(".wmid .val.md");
    let mut a = Asserts::default();
    a.eq(p.text(".wrun > p.m"), "Claude | opus | 높음에게 맡겨요".to_owned(), "담당, 모델, effort");
    a.eq(
        json!(p.eval(
            "[...document.querySelectorAll('select.wrunk option')].map(o => o.value + ':' + o.textContent + (o.selected ? '*' : ''))"
        )),
        json!(["polish:다듬기*", "continue:이어 쓰기", "synopsis:장면 요약", "check:일관성 검사"]),
        "고를 일, 처음은 다듬기",
    );
    a.eq(p.text(".wprops"), "'맡기기'를 누르면 여기에 생겨요".to_owned(), "빈 제안 칸은 맡기기로 이끈다");
    a.eq(p.text(".wfinds > p.m"), "'맡기기'를 누르면 여기에 생겨요".to_owned(), "빈 지적 칸도");
    a.ok(
        p.eval("const r = document.querySelector('.wrun'); r.parentElement.matches('.wlive') && !r.nextElementSibling && r.parentElement.previousElementSibling?.matches('.wprops') && r.parentElement.nextElementSibling?.matches('.wreq')") == json!(true),
        "제안, 지적 아래, 봇에게 요청 위",
    );
    // 거절되면 까닭을 보이고 다시 누를 수 있다
    p.click("button.wrunb");
    p.until("거절", |_| ops(&sent, "aijob").len() == 1);
    p.wait_for("document.querySelector('.wrun .said').textContent !== ''");
    a.eq(p.text(".wrun .said"), "맡은 AI가 없어요. AI 담당에서 정해 주세요.".to_owned(), "no_worker 안내");
    a.ok(p.eval("document.querySelector('button.wrunb').disabled") == json!(false), "다시 누를 수 있다");
    answer.set(200);
    p.click("button.wrunb");
    p.eval("document.querySelector('select.wrunk').dataset.old = '1'; true");
    p.until("맡김", |_| ops(&sent, "aijob").len() == 2);
    // 맡기면 화면을 새로 읽는다. 새로 그린 뒤에 고른다
    p.wait_for("document.querySelector('select.wrunk') && !document.querySelector('select.wrunk').dataset.old");
    a.eq(json!(ops(&sent, "aijob")[1]), json!({"op": "aijob", "scene": 201, "job": "polish"}), "이 글과 고른 일만 간다");
    p.eval("const s = document.querySelector('select.wrunk'); s.value = 'synopsis'; s.dispatchEvent(new Event('change', {bubbles: true})); true");
    p.click("button.wrunb");
    p.until("요약 맡김", |_| ops(&sent, "aijob").len() == 3);
    a.eq(json!(ops(&sent, "aijob")[2]), json!({"op": "aijob", "scene": 201, "job": "synopsis"}), "고른 일이 간다");

    p.goto("http://engram.test/write/wait");
    p.wait_shown(".wrun");
    a.ok(
        p.eval("document.querySelector('button.wrunb').disabled && document.querySelector('select.wrunk').disabled") == json!(true),
        "기다리는 중이면 고를 수도 누를 수도 없다",
    );
    a.ok(p.text(".wrunst").contains("기다리는 중이에요") && p.text(".wrun > p.m").contains("Gemini | gemini-3.8-flash에게"), "기다림 안내");
    // 쓰는 중이라 1분 새로 고침이 쉬어도, 단추가 꺼진 동안은 10초마다 이 칸만 새로 받아 끝난 것을 보인다
    finished.set(true);
    p.wait_for("document.querySelector('.wrunst')?.textContent.includes('다듬기가 끝났어요')");
    a.ok(p.text(".wrunst").starts_with("다듬기가 끝났어요 (08:55). 위 제안 "), format!("끝난 때와 결과: {}", p.text(".wrunst")));
    a.ok(p.eval("document.querySelector('button.wrunb').disabled") == json!(false), "끝나면 다시 누를 수 있다");
    a.eq(json!(p.eval("document.querySelector('select.wrunk').value")), json!("polish"), "지난번 일이 골라져 있다");
    a.ok(p.count(".wprops li") > 0 && p.text(".wproph").starts_with("제안"), "제안 칸도 새로 받는다");
    p.goto("http://engram.test/write/failed");
    p.wait_shown(".wrun");
    a.eq(
        p.text(".wrunst"),
        "지난번 검사에 실패했어요: 로그인 필요 | claude 종료 1: <x>".to_owned(),
        "실패 까닭(글자 그대로, 종류 없는 옛 줄은 검사)",
    );
    a.eq(p.text(".wrun > p.m"), "Claude에게 맡겨요".to_owned(), "모델이 없으면 이름만");
    p.goto("http://engram.test/write/grok");
    p.wait_shown(".wrun");
    a.ok(p.count("button.wrunb") == 0 && p.text(".wrun").contains("박스 봇이 맡아요"), "박스 봇 자리");
    a.ok(!p.text(".wprops").contains("맡기기"), "박스 봇 자리는 빈 칸이 맡기기로 이끌지 않는다");
    p.goto("http://engram.test/write/off");
    p.wait_shown(".wrun");
    a.ok(p.count("button.wrunb") == 0 && p.count(".wrun a[href='/ai']") == 1, "담당이 없으면 AI 담당으로 가는 길");
    p.goto("http://engram.test/write/old");
    p.wait_shown(".wmid .val.md");
    a.eq(p.count(".wrun"), 0, "담당을 못 읽으면 칸이 없다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(
        &mut c,
        "맡기기: 담당 보이기, 일 고르기, 빈 칸 안내, 거절 안내, 보내기, 기다림, 끝남(저절로, 제안까지), 실패, 박스 봇, 끔, 옛 API",
    );
}

/// 폰: 지적은 AI 서랍 안에 화면 폭으로 들고 단추는 누를 만큼 크다. 문장을 누르면 서랍이 닫히고 본문에서 그 문장이 선택된다.
#[test]
fn findings_fit_phone() {
    let w = Web::start(finding_routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(SCENE);
    p.wait_shown(".wmid .val.md");
    let mut a = Asserts::default();
    p.tap(".wbar [data-wopen=ai]");
    p.wait_shown(".wfind[data-finding='41'] button.wfq");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    for sel in [
        ".wfind[data-finding='41'] button.wfq",
        ".wfind[data-finding='41'] button[data-fmark=fixed]",
        ".wfind[data-finding='41'] button[data-fmark=skipped]",
    ] {
        let r = p.rect(sel);
        a.ok(r.h >= 44.0 && r.x >= 0.0 && r.x + r.w <= 390.0, format!("{sel} 은 44px 이상이고 화면 안이다 {} {}", r.h, r.w));
    }
    p.tap(".wfind[data-finding='41'] button.wfq");
    p.wait_for("!document.body.dataset.wopen");
    p.wait_for(&format!("(t => t && !t.hidden && t.selectionEnd > t.selectionStart)(document.querySelector({BODY:?}))"));
    a.eq(
        p.eval(&format!("(t => t.value.slice(t.selectionStart, t.selectionEnd))(document.querySelector({BODY:?}))")),
        json!("지수는 오른손으로 문을 열었다."),
        "서랍이 닫히고 그 문장이 선택된다",
    );
    a.ok(fits(&mut p), "본문 칸이 열려도 넘치지 않는다");
    a.check(&mut c, "지적: 폰 화면");
}

/// 폰에서도 오늘 쓴 양이 든 글자 수 줄과 하루 목표 칸이 화면 안에 들고, 목표 칸은 누를 만큼 크다.
#[test]
fn daily_fits_phone() {
    let daily = json!({"id": 100, "target": 3000, "today": 1500, "days": [{"day": "2026-11-27", "chars": 1500}], "notes": {"301": 240}});
    let w = Web::start(episode_routes().set("/ms/daily?id=100&days=1", daily));
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(EPISODE);
    p.wait_shown(".wmid .val.md");
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    let line = p.rect(".wcount");
    a.ok(
        line.x >= 0.0 && line.x + line.w <= 390.0 && p.text(".wcount").contains("오늘 +240자"),
        format!("글자 수 줄이 화면 안이다 {}", line.w),
    );
    p.tap(".wbar [data-wopen=bind]");
    p.wait_shown(".wbind details.wmore > summary");
    p.tap(".wbind details.wmore > summary");
    p.wait_shown(".wgoal button.val");
    let val = p.rect(".wgoal button.val");
    a.ok(val.h >= 44.0 && val.x + val.w <= 390.0, format!("목표 칸은 44px 이상이고 화면 안이다 {} {}", val.h, val.w));
    a.ok(fits(&mut p), "차례를 열어도 넘치지 않는다");
    a.check(&mut c, "하루 목표: 폰 화면");
}

/// 062 를 아직 올리지 않은 API 는 글자 수와 회차 번호를 주지 않는다. 그때도 회차는 그려지고 예전처럼 낱말 수가 보인다.
#[test]
fn episode_before_migration() {
    let old = scene(201, "첫 장면", "episode", json!({"id": 111, "kind": "note", "title": "1장", "pos": 1}), json!({"episode_no": 4}));
    let w = Web::start(
        routes()
            .set("/ms/children?id=111", level(111, "note", "1장", vec![row(201, 1, "첫 장면", "episode", 0, json!({}))]))
            .set("/ms/scene?id=201", old),
    );
    let (code, body) = w.get("/write/100?at=111");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(&main, r#"<span class="n">1</span>회차"#);
    has(&main, "단어 120");
    has(&main, r#"<option value="episode" selected>회차</option>"#);
    let (code, body) = w.get("/write/100?at=201");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(&main, r#"<div class="wfoot"><p class="m wcount">17자 | 단어 5 | 목표 800</p></div>"#);
    has(&main, r#"name="episode_no" maxlength="7" value="4""#);
    has(&main, r#"<p class="weye m">4화"#);
}

/// 원고가 아닌 프로젝트, 이 원고 아래가 아닌 글, 모르는 보기는 없는 페이지다. 원고 자체는 맨 위 그릇의 카드 판이다.
#[test]
fn only_this_manuscript() {
    let w = Web::start(routes().set(
        "/ms/scene?id=900",
        scene(900, "남의 장면", "scene", json!({"id": 5, "kind": "project", "title": "다른 프로젝트", "pos": 1}), json!({})),
    ));
    assert_eq!(w.get("/write/5").0, 404, "틀 '원고'가 아닌 프로젝트");
    assert_eq!(w.get("/write/100?at=900").0, 404, "다른 원고의 글");
    assert_eq!(w.get("/write/100?at=999").0, 404, "없는 글");
    assert_eq!(w.get("/write/100?view=table").0, 404, "모르는 보기");
    assert_eq!(w.get("/write/100?at=1x").0, 404, "숫자가 아닌 id");
    let (code, body) = w.get("/write/100");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(&main, r#"<li class="wcard wband" data-ms="110""#);
    has(&main, r#"<option value="chapter" selected>장</option>"#);
    assert!(!main.contains("폴더") && !main.contains(r#"value="folder""#), "옛 폴더(role=folder)는 장으로 읽고 새로 만들 수 없다");
    has(&main, "장면을 선택하세요.");
    assert!(!main.contains("form class=\"iedit"), "원고 자체에는 본문 칸이 없다");
    has(&body, r#"<link rel="stylesheet" href="/a/write."#);
    has(&body, r#"<script src="/a/write."#);
    // 다른 화면은 원고 화면의 파일을 싣지 않는다
    assert!(!w.body("/tasks").contains("/a/write."));
}

const DRAFT: &str = "http://engram.test/write/100?at=110";

/// 그릇(장)에는 아래 글까지 더한 합계가 카드와 머리, 차례에 보인다. 옛 API(062 전)는 낱말 합계만이다.
#[test]
fn holders_show_totals() {
    let w = Web::start(routes());
    let (code, body) = w.get("/write/100?at=110");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(&main, r#"<h1>초고</h1><p class="m wsum">합계 12,000자 | 단어 2,400</p>"#);
    has(&main, r#"<li class="wcard" data-ms="111" data-label="" data-holds>"#);
    has(&main, "합계 8,000자 | 단어 1,600 | 하위 4개");
    has(&main, r#"<span class="wn" title="하위 글 포함">8,000</span>"#);
    let main = main_of(&w.get("/write/100").1);
    has(&main, r#"<h1>겨울 원고</h1><p class="m wsum">합계 12,345자 | 단어 2,460</p>"#);
    // 원고 맨 위의 장은 띠다: 제목 줄에 든 글의 수와 합계, 그 아래에 그 장의 카드
    has(&main, r#"<span class="m">1개 | 합계 345자 | 단어 60</span>"#);
    has(
        &main,
        r#"<li class="wcard wband" data-ms="110" data-label="" data-holds><div class="bh"><a href="/write/100?at=110"><b>초고</b></a>"#,
    );
    has(&main, r#"</div><ul class="wcards" data-parent="110"><li class="wcard" data-ms="111" data-label="" data-holds>"#);
    // 장면 카드는 자기 낱말 수 그대로이고 그릇 표시가 없다
    let main = main_of(&w.get("/write/100?at=111").1);
    has(&main, r##"<li class="wcard" data-ms="202" data-label="민서 시점" data-wl="#123456"><a"##);
    has(&main, "단어 120");
    let old = json!({"id": 111, "words": 0, "chars": 0, "total_words": 1600, "total_chars": 7000, "docs": 3, "target": null});
    let w = Web::start(routes().set("/ms/words?id=111", old));
    has(main_of(&w.get("/write/100?at=110").1), "합계 단어 1,600 | 하위 4개");
}

/// 장면을 장 안으로: 카드를 장 카드 가운데에 끌어 놓거나, 「옮기기」 창에서 옮길 곳을 고른다. 둘 다 `ms-move` 의 parent 가 그 그릇이다.
/// 창에서는 옮길 글 자신과 그 아래, 지금 든 곳을 고를 수 없다. 창이 열려 있는 동안 1분 새로 고침이 쉰다.
#[test]
fn cards_move_into_holders() {
    let w = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let fail = Cell::new(false);
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            if fail.get() { Answer::json(409, &json!({"error": "link_cycle"})) } else { Answer::json(200, &json!({"ok": true})) }
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(DRAFT);
    p.wait_shown(".wcards .wcard");

    // 2장을 1장 카드 가운데에 끌어 놓는다. 옮긴 뒤 새로 읽은 화면이 온 것은 표시(data-old)가 사라진 것으로 안다
    let mut a = Asserts::default();
    p.eval("document.querySelector('.wcards').dataset.old = 1");
    let (from, to) = (p.rect(".wcard[data-ms='112']").center(), p.rect(".wcard[data-ms='111']").center());
    p.mouse_move(from.0, from.1, 2);
    p.mouse_down();
    p.mouse_move(to.0, to.1, 8);
    a.eq(p.eval("[...document.querySelectorAll('.wcard.into')].map(c => c.dataset.ms).join()"), json!("111"), "놓일 그릇에 표시가 붙는다");
    a.eq(
        p.eval("[...document.querySelectorAll('.wcard')].map(c => c.dataset.ms).join()"),
        json!("111,112"),
        "안으로 넣을 때는 차례가 그대로다",
    );
    p.mouse_up();
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 112, "parent": 111}), "그릇 안으로 간다");
    // 새로 읽은 화면이 온 뒤에 다음 끌기를 시작한다. 끄는 도중에 화면이 바뀌면 끌던 카드가 문서에서 떨어져 옮기기가 나가지 않는다
    p.wait_for(
        "!document.querySelector('.dragging') && !document.querySelector('.into') && !document.querySelector('.wcards').dataset.old",
    );

    // 그릇의 앞쪽 가장자리는 예전처럼 차례 바꾸기다
    sent.borrow_mut().clear();
    p.eval("document.querySelector('.wcards').dataset.old = 1");
    let (from, to) = (p.rect(".wcard[data-ms='112']").center(), p.rect(".wcard[data-ms='111']"));
    p.mouse_move(from.0, from.1, 2);
    p.mouse_down();
    p.mouse_move(to.x + to.w * 0.1, to.y + to.h / 2.0, 8);
    a.eq(p.count(".wcard.into"), 0, "가장자리에서는 안으로 표시가 없다");
    p.mouse_up();
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 112, "parent": 110, "before": 111}), "앞에 놓으면 차례만 바뀐다");
    p.wait_for("!document.querySelector('.dragging')");
    a.check(&mut c, "카드를 장 위에 끌어 놓아 안으로");

    // 「옮기기」 창: 자기와 그 아래, 지금 든 곳은 못 고른다
    let mut a = Asserts::default();
    sent.borrow_mut().clear();
    p.wait_for("!document.querySelector('.wcards').dataset.old");
    // 끈 바로 뒤(0.4초)의 누름은 write.js 가 버린다
    p.eval("window.dropped = Date.now()");
    p.wait_for("Date.now() - window.dropped > 500");
    p.click(".wcard[data-ms='111'] .wmv");
    p.wait_for("document.querySelector('dialog.wmove').open");
    a.eq(p.eval("location.href"), json!(DRAFT), "단추를 눌러도 카드 링크로 넘어가지 않는다");
    a.eq(p.text("dialog.wmove h2"), "'1장' 옮기기".to_owned(), "무엇을 옮기는지 보인다");
    let opts = "[...document.querySelectorAll('dialog.wmove option')].map(o => o.value + (o.disabled ? 'x' : '')).join()";
    a.eq(p.eval(opts), json!("100,110x,111x,112,120"), "자기(111)와 지금 든 곳(110)은 고를 수 없다");
    a.ok(resting(&mut p), "창이 열려 있는 동안 새로 고침이 쉰다");
    p.click("dialog.wmove .wmove-x");
    p.wait_for("!document.querySelector('dialog.wmove').open");
    a.eq(ops(&sent, "ms-move").len(), 0, "취소하면 아무것도 나가지 않는다");

    // 장면을 다른 장으로
    p.goto(CHAPTER);
    p.wait_shown(".wcards .wcard");
    p.click(".wcard[data-ms='201'] .wmv");
    p.wait_for("document.querySelector('dialog.wmove').open");
    a.eq(p.eval(opts), json!("100,110,111x,112,120"), "지금 든 장(111)만 막힌다");
    a.eq(p.eval("document.querySelector('dialog.wmove select').value"), json!("110"), "고를 수 있는 첫 장이 골라져 있다");
    p.eval("document.querySelector('dialog.wmove select').value = '112'");
    fail.set(true);
    p.click("dialog.wmove button[type=submit]");
    p.wait_for("document.querySelector('dialog.wmove .said').textContent !== ''");
    a.eq(p.text("dialog.wmove .said"), "자기 하위로는 옮길 수 없어요.".to_owned(), "거절되면 까닭이 창에 보인다");
    a.ok(p.eval("document.querySelector('dialog.wmove').open").as_bool().unwrap_or(false), "거절되면 창이 그대로다");
    fail.set(false);
    sent.borrow_mut().clear();
    p.click("dialog.wmove button[type=submit]");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 201, "parent": 112}), "고른 장 안으로 간다");
    p.wait_for("!document.querySelector('dialog.wmove').open");

    // 본문 화면에서도 옮긴다
    sent.borrow_mut().clear();
    p.goto(TEXT);
    p.wait_shown(".iacts .wmv");
    p.click(".iacts .wmv");
    p.wait_for("document.querySelector('dialog.wmove').open");
    a.eq(p.text("dialog.wmove h2"), "'첫 장면' 옮기기".to_owned(), "본문 화면의 글 제목이 보인다");
    a.eq(p.eval(opts), json!("100,110,111x,112,120"), "본문 화면에서도 지금 든 장만 막힌다");
    p.eval("document.querySelector('dialog.wmove select').value = '110'");
    p.click("dialog.wmove button[type=submit]");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 201, "parent": 110}), "본문 화면에서 고른 곳으로 간다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "'옮기기' 창: 못 고르는 곳, 거절 까닭, 다른 장으로");
}

const BOOK: &str = "http://engram.test/write/100";

/// 원고 맨 위(띠 보기): 카드를 다른 장의 띠로, 띠 밖(맨 위)으로 끌어 옮긴다. 놓은 자리의 다음 카드가 `before` 다.
/// 띠는 띠끼리 차례만 바꾼다. 띠마다 새 글 칸이 있어 그 장 아래에 바로 더한다. 손잡이의 화살표 글쇠는 띠의 끝에서 이웃 띠로 넘어간다.
#[test]
fn cards_cross_bands() {
    let w = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(BOOK);
    p.wait_shown(".wband .wcard");
    // 옮긴 뒤 새로 읽은 화면이 온 것은 표시(data-old)가 사라진 것으로 안다. 끈 바로 뒤(0.4초)의 누름은 write.js 가 버린다
    let settle = |p: &mut Page<'_>, sent: &RefCell<Vec<Value>>| {
        p.wait_for("!document.querySelector('.dragging') && !document.querySelector('.wmid .wcards').dataset.old");
        p.eval("window.dropped = Date.now()");
        p.wait_for("Date.now() - window.dropped > 500");
        sent.borrow_mut().clear();
        p.eval("document.querySelector('.wmid .wcards').dataset.old = 1");
    };
    let home = "document.querySelector(\".wcard[data-ms='121']\").parentNode.dataset.parent";

    // 「자료」 띠의 카드를 「초고」 띠의 2장 앞으로
    let mut a = Asserts::default();
    a.eq(
        p.eval(
            "[...document.querySelectorAll('form.wadd')].map(f => f.dataset.parent + ':' + f.querySelector('[name=role]').value).join()",
        ),
        json!("110:scene,120:scene,100:chapter"),
        "띠마다 새 글 칸이 있고 맨 위 칸은 장이 먼저다",
    );
    settle(&mut p, &sent);
    let (from, to) = (p.rect(".wcard[data-ms='121']").center(), p.rect(".wcard[data-ms='112']"));
    p.mouse_move(from.0, from.1, 2);
    p.mouse_down();
    p.mouse_move(to.x + to.w * 0.1, to.y + to.h / 2.0, 8);
    a.eq(p.eval(home), json!("110"), "끄는 동안 카드가 가리킨 띠 안에 들어와 있다");
    a.eq(p.count(".wcard.into"), 0, "가장자리에서는 안으로 표시가 없다");
    a.ok(resting(&mut p), "끄는 동안 새로 고침이 쉰다");
    p.mouse_up();
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 121, "parent": 110, "before": 112}), "다른 띠의 그 자리로 간다");

    // 띠의 제목 줄에 놓으면 그 띠의 맨 앞이다
    settle(&mut p, &sent);
    let (from, to) = (p.rect(".wcard[data-ms='121']").center(), p.rect(".wband[data-ms='110'] > .bh"));
    p.mouse_move(from.0, from.1, 2);
    p.mouse_down();
    p.mouse_move(to.x + to.w * 0.3, to.y + to.h / 2.0, 8);
    p.mouse_up();
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 121, "parent": 110, "before": 111}), "제목 줄 위는 맨 앞이다");

    // 띠 밖(맨 위의 새 글 칸 자리)에 놓으면 원고 바로 아래의 맨 뒤다
    settle(&mut p, &sent);
    p.eval("document.querySelector('.wcards[data-parent=\"100\"] > .wnew').scrollIntoView({block: 'center'})");
    let (from, to) = (p.rect(".wcard[data-ms='121']").center(), p.rect(".wcards[data-parent='100'] > .wnew").center());
    a.ok(from.1 > 60.0 && to.1 < 740.0, format!("끌 카드와 놓을 자리가 화면 안에 있다 {} {}", from.1, to.1));
    p.mouse_move(from.0, from.1, 2);
    p.mouse_down();
    p.mouse_move(to.0, to.1, 8);
    p.mouse_up();
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 121, "parent": 100}), "띠 밖으로 꺼낸다");

    // 제자리에 다시 놓으면 아무것도 나가지 않는다
    settle(&mut p, &sent);
    p.eval("scrollTo(0, 0)");
    let (from, to) = (p.rect(".wcard[data-ms='121']").center(), p.rect(".wcard[data-ms='112']").center());
    a.ok(from.1 < 740.0, format!("끌 카드가 화면 안에 있다 {}", from.1));
    p.mouse_move(from.0, from.1, 2);
    p.mouse_down();
    p.mouse_move(to.0, to.1, 8);
    // 끄는 카드가 띠에 들어오면서 2장이 밀릴 수 있어, 밀린 자리의 가운데로 한 번 더 간다
    let to = p.rect(".wcard[data-ms='112']").center();
    p.mouse_move(to.0, to.1, 4);
    a.eq(
        p.eval("[...document.querySelectorAll('.wcard.into')].map(c => c.dataset.ms).join()"),
        json!("112"),
        "다른 띠의 장 카드 가운데는 그 안으로다",
    );
    p.mouse_move(from.0, from.1, 8);
    p.mouse_up();
    p.wait_for("!document.querySelector('.dragging')");
    p.idle(200);
    a.eq(sent.borrow().len(), 0, "제자리면 옮기지 않는다");
    p.eval("delete document.querySelector('.wmid .wcards').dataset.old");
    a.check(&mut c, "띠 보기: 카드를 다른 띠로, 띠 밖으로");

    // 띠는 띠끼리 차례만 바꾼다(다른 띠 가운데에 놓아도 안으로 들어가지 않는다)
    let mut a = Asserts::default();
    settle(&mut p, &sent);
    let (from, to) = (p.rect(".wband[data-ms='120'] > .bh .grip").center(), p.rect(".wband[data-ms='110']"));
    p.mouse_move(from.0, from.1, 2);
    p.mouse_down();
    p.mouse_move(to.x + to.w / 2.0, to.y + to.h * 0.4, 8);
    a.eq(p.count(".wcard.into"), 0, "띠를 끌 때는 안으로 표시가 없다");
    p.mouse_up();
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 120, "parent": 100, "before": 110}), "띠의 차례가 바뀐다");

    // 손잡이의 화살표 글쇠: 띠의 첫 카드에서 앞으로 가면 앞 띠의 맨 뒤다
    settle(&mut p, &sent);
    p.focus(".wcard[data-ms='121'] .grip");
    p.press("ArrowLeft");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 121, "parent": 110}), "글쇠로 앞 띠의 맨 뒤로 간다");
    settle(&mut p, &sent);
    p.focus(".wcard[data-ms='112'] .grip");
    p.press("ArrowRight");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(
        ops(&sent, "ms-move")[0].clone(),
        json!({"op": "ms-move", "id": 112, "parent": 120, "before": 121}),
        "글쇠로 뒤 띠의 맨 앞으로 간다",
    );
    a.check(&mut c, "띠 보기: 띠 차례, 글쇠로 이웃 띠로");

    // 띠의 새 글 칸: 그 장 아래에 더한다. 접혀 있다가 누르면 펴진다
    let mut a = Asserts::default();
    settle(&mut p, &sent);
    let add = "form.wadd[data-parent='120']";
    a.ok(
        p.visible(&format!("{add} [name=title]")) && p.visible(&format!("{add} button")) && !p.visible(&format!("{add} textarea")),
        "띠의 새 글 칸은 줄거리만 접혀 있다",
    );
    p.click(&format!("{add} [name=title]"));
    a.ok(p.visible(&format!("{add} textarea")), "누르면 줄거리 칸이 펴진다");
    a.eq(p.count(".dragging"), 0, "새 글 칸을 눌러도 띠가 끌리지 않는다");
    p.type_text("민서");
    p.press("Enter");
    p.until("ms-add", |_| !ops(&sent, "ms-add").is_empty());
    let got = ops(&sent, "ms-add")[0].clone();
    a.eq(json!([got["parent"], got["title"], got["role"]]), json!([120, "민서", "scene"]), "그 장 아래에 장면으로 더한다");
    p.wait_for("document.activeElement?.closest('form.wadd')?.dataset.parent === '120' && document.activeElement.value === ''");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "띠 보기: 띠마다 새 글 칸");
}

/// 폰(띠 보기): 손잡이를 손가락으로 끌어 다른 띠로 옮긴다. 띠의 새 글 칸은 손가락 크기이고 화면 안에 든다.
#[test]
fn cards_cross_bands_by_touch() {
    let w = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(BOOK);
    p.wait_shown(".wband .wcard");
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    let hs = sizes(&mut p, ".wband form.wadd [name=title], .wband .grip");
    a.ok(hs.len() == 7 && hs.iter().all(|h| *h >= 44.0), format!("띠의 새 글 칸과 손잡이는 44px 이상이다 {hs:?}"));
    // 아래 띠(자료)의 카드를 화면 안으로 올려 두고 위 띠(초고)의 2장 앞으로 끈다
    p.eval("document.querySelector(\".wcard[data-ms='121']\").scrollIntoView({block: 'end'})");
    let (grip, to) = (p.rect(".wcard[data-ms='121'] .grip").center(), p.rect(".wcard[data-ms='112']"));
    a.ok(to.y > 0.0 && grip.1 < 760.0, format!("끌 카드와 놓을 자리가 화면 안에 있다 {} {}", to.y, grip.1));
    let touch = |p: &mut Page<'_>, kind: &str, at: Option<(f64, f64)>| {
        let points = at.map_or(json!([]), |(x, y)| json!([{"x": x, "y": y}]));
        p.call("Input.dispatchTouchEvent", json!({"type": kind, "touchPoints": points}));
    };
    touch(&mut p, "touchStart", Some(grip));
    for step in 1..=6 {
        let k = f64::from(step) / 6.0;
        touch(&mut p, "touchMove", Some((grip.0 + (to.x + to.w / 2.0 - grip.0) * k, grip.1 + (to.y + to.h * 0.1 - grip.1) * k)));
    }
    a.eq(
        p.eval("document.querySelector('.wcard.dragging')?.parentNode.dataset.parent"),
        json!("110"),
        "손가락으로 끄는 카드가 가리킨 띠에 들어와 있다",
    );
    p.idle(150);
    touch(&mut p, "touchEnd", None);
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(
        ops(&sent, "ms-move")[0].clone(),
        json!({"op": "ms-move", "id": 121, "parent": 110, "before": 112}),
        "손가락으로 다른 띠의 그 자리로 옮긴다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "좁은 화면 띠 보기: 손가락으로 다른 띠로");
}

/// 폰: 카드의 「옮기기」 단추와 창이 손가락 크기이고 화면 안에 든다. 눌러서 다른 장으로 옮긴다.
#[test]
fn move_fits_phone() {
    let w = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(CHAPTER);
    p.wait_shown(".wcards .wcard");
    let mut a = Asserts::default();
    let hs = sizes(&mut p, ".wcard .wmv");
    a.ok(!hs.is_empty() && hs.iter().all(|h| *h >= 44.0), format!("카드의 옮기기 단추는 44px 이상이다 {hs:?}"));
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    p.tap(".wcard[data-ms='202'] .wmv");
    p.wait_for("document.querySelector('dialog.wmove').open");
    let d = p.rect("dialog.wmove");
    a.ok(d.x >= 0.0 && d.x + d.w <= 390.0, format!("창이 화면 안에 든다 {} {}", d.x, d.w));
    let hs = sizes(&mut p, "dialog.wmove select, dialog.wmove button");
    a.ok(hs.len() == 3 && hs.iter().all(|h| *h >= 44.0), format!("창의 고르기와 단추는 44px 이상이다 {hs:?}"));
    p.eval("document.querySelector('dialog.wmove select').value = '112'");
    p.tap("dialog.wmove button[type=submit]");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 202, "parent": 112}), "눌러서 고른 장 안으로 간다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "좁은 화면: 옮기기 단추와 창");
}

/// 폰(375px)에서 윗줄 단추(차례·패널·집중·명조)는 한 줄에 들고, 보기 전환은 그 아래 제 줄을 가진다.
/// 나무를 읽은 원고는 보기가 넷(본문·카드·목록·이어 보기)이라 단추들과 한 줄에 들지 않는다. 「명조」가 둘째 줄로 내려가던 것을 막는다.
#[test]
fn top_buttons_stay_on_one_row_on_phone() {
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut full = library_routes();
    full.0.extend(read_routes(false).0);
    for (name, routes) in [("나무 없는 API", routes()), ("나무와 자료", full)] {
        let w = Web::start(routes);
        let mut p = b.page(View::new(375, 667).phone(), |r: &Req| match r.pathname() {
            "/write/100" => Answer::html(&w.body(r.path()), ""),
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto(SCENE);
        p.wait_shown(".wbar .wmj");
        let mut a = Asserts::default();
        let tops =
            p.eval("[...new Set([...document.querySelectorAll('.wbar>button')].map(e=>Math.round(e.getBoundingClientRect().top)))].length");
        a.eq(tops, json!(1), "윗줄 단추는 한 줄이다");
        let ws = p.eval("[...document.querySelectorAll('.wbar>button')].map(e=>e.getBoundingClientRect().width).filter(w=>w<44).length");
        a.eq(ws, json!(0), "단추 폭은 44px 이상이다");
        let (seg, bar, last) = (p.rect(".wbar .seg"), p.rect(".wbar"), p.rect(".wbar .wmj"));
        a.ok(
            seg.y >= last.y + last.h - 1.0 && (seg.w - bar.w).abs() < 1.0,
            format!("보기 전환은 단추 줄 아래에 폭을 다 쓴다 {} {} {}", seg.y, seg.w, bar.w),
        );
        let tabs =
            p.eval("[...new Set([...document.querySelectorAll('.wbar .seg a')].map(e=>Math.round(e.getBoundingClientRect().top)))].length");
        a.eq(tabs, json!(1), "보기 전환은 한 줄이다");
        a.ok(fits(&mut p), "가로로 넘치지 않는다");
        a.check(&mut c, format!("좁은 화면: 윗줄 단추 한 줄({name})"));
    }
}

/// 자료 칸의 시트 한 줄(`/ms/library` 의 `sheets`).
fn sheet(id: i64, title: &str, role: &str, summary: &str, linked: Value) -> Value {
    json!({"id": id, "title": title, "version": 2, "role": role, "summary": summary, "chars": 40, "linked": linked})
}

/// 자료집 300 을 「겨울 원고」가 잇고 「재의 왕관」도 같이 쓴다. 장면 201 은 「지수」를 이었다. 310 은 아직 잇지 않은 자료집이다.
fn library_routes() -> Routes {
    let lib = |id: i64, cast: Value| {
        json!({"id": id, "book": {"id": 100, "title": "겨울 원고", "type": "원고"},
            "libraries": [{"id": 300, "title": "북해 연작 자료집", "version": 1, "link": 901, "books": [{"id": 400, "title": "재의 왕관"}],
                "sheets": [sheet(301, "지수", "character", "스물아홉. 왼손잡이.", cast),
                           sheet(302, "민서", "character", "지수의 동생. 말이 빠르다.", json!(null)),
                           sheet(303, "낡은 나침반", "item", "바늘이 늘 북쪽 역을 가리킨다.", json!(null)),
                           sheet(304, "북쪽 역", "place", "눈에 묻힌 종착역.", json!(null)),
                           sheet(305, "겨울 금령", "lore", "해가 진 뒤에는 기차가 서지 않는다.", json!(null))]}],
            "local": [sheet(121, "역무원", "character", "이름이 없다.", json!(null))]})
    };
    let mut rows = board().body("/projects?all=1").as_array().unwrap().clone();
    rows.push(json!({"id": 300, "name": "북해 연작 자료집", "type": "자료집", "subkind": "project"}));
    rows.push(json!({"id": 310, "name": "단편 자료집", "type": "자료집", "subkind": "project"}));
    // 실제 API 는 프로젝트 없는 일이 있으면 id 없는 「프로젝트 없음」 줄을 끝에 붙인다
    rows.push(json!({"id": null, "name": "프로젝트 없음", "type": null, "subkind": null}));
    let page = |id: i64, title: &str, body: &str| {
        json!({"id": id, "kind": "note", "type": "원고 글", "title": title, "body": body, "body_part": 1, "body_parts": 1,
               "version": 2, "status": "active", "tags": [], "props": {"role": "character"}})
    };
    routes()
        .set("/projects?all=1", json!(rows))
        .set("/ms/library?id=201", lib(201, json!({"link": 9, "kind": "cast"})))
        .set("/ms/library?id=100", lib(100, json!(null)))
        .set("/item?id=302", page(302, "민서", "지수의 동생. 말이 빠르다.\n\n- 열아홉\n- **왼쪽 무릎**에 흉터"))
        .set("/item?id=7", page(7, "남의 글", "이 원고의 시트가 아니다"))
        .set("/item?id=300", json!({"id": 300, "kind": "project", "type": "자료집", "title": "북해 연작 자료집", "version": 1}))
        .set("/ms/words?id=300", words(300, 0, 0))
        .set(
            "/ms/children?id=300",
            level(
                300,
                "project",
                "북해 연작 자료집",
                vec![row(301, 1, "지수", "character", 0, json!({})), row(303, 2, "낡은 나침반", "item", 0, json!({}))],
            ),
        )
}

/// 자료 칸: 오른쪽 칸에서 AI 와 자리를 같이 쓰고, 시트는 그 자리에서 펼쳐지고, 「잇기」·「끊기」와 자료집 잇기·만들기가 `/edit` 로 나간다.
#[test]
fn library_pane_reads_and_links_sheets() {
    let w = Web::start(library_routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" | "/write/300" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            Answer::json(200, &if got["op"] == "pnew" { json!({"ok": true, "item": {"id": 320}}) } else { json!({"ok": true, "link": 77}) })
        }
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(SCENE);
    p.wait_shown(".wai");
    p.eval("localStorage.clear()");

    // 오른쪽 칸: 처음은 AI, 「자료」를 누르면 자료 칸이 같은 자리에 온다. 고른 칸은 다른 글로 가도 남는다
    let mut a = Asserts::default();
    a.ok(p.visible(".wai") && !p.visible(".wlib"), "처음에는 AI 칸이다");
    a.ok(!p.visible(".wbar > button"), "넓은 화면에는 서랍 단추가 없다");
    let was = p.rect(".wai");
    p.click(".wai button[data-wside=lib]");
    p.wait_shown(".wlib");
    let now = p.rect(".wlib");
    a.ok(!p.visible(".wai") && (now.x - was.x).abs() < 1.0, format!("자료 칸이 AI 칸 자리에 온다 {} {}", was.x, now.x));
    a.eq(p.attr(".wlib button[data-wside=lib]", "aria-pressed"), Some("true".to_owned()), "고른 칸의 단추가 눌려 있다");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    p.goto(SCENE);
    p.wait_shown(".wlib");
    a.ok(!p.visible(".wai"), "다시 열어도 자료 칸이다");

    // 이 글에 이은 시트가 맨 위, 그 아래는 자료집마다 인물·아이템·장소·설정 순이다
    let text = |p: &mut Page<'_>, js: &str| p.eval(js).as_str().unwrap_or("").to_owned();
    a.eq(
        text(&mut p, "[...document.querySelectorAll('.wlg > h3, .wlh > h3')].map(h => h.textContent).join('|')"),
        "이 글에 연결한 자료|북해 연작 자료집|이 원고 안의 시트".to_owned(),
        "구역 차례",
    );
    a.eq(p.text(".wlg:first-of-type .wsheets b"), "지수".to_owned(), "이은 시트는 위로 올라온다");
    a.eq(p.text(".wlg:first-of-type .wlk"), "연결 해제".to_owned(), "연결한 시트에는 '연결 해제'가 있다");
    a.eq(
        text(&mut p, "[...document.querySelectorAll('.wlg:nth-of-type(2) > h4')].map(h => h.firstChild.textContent.trim()).join('|')"),
        "인물|아이템|장소|설정".to_owned(),
        "역할 차례",
    );
    a.ok(p.text(".wshare").contains("재의 왕관"), "같이 쓰는 원고 이름이 보인다");
    a.eq(p.attr(".wlh a.wgo", "href"), Some("/write/300".to_owned()), "'자료집 열기'는 자료집의 원고 화면이다");
    a.eq(p.count("#wsh-301"), 1, "같은 시트는 한 번만 나온다");
    a.check(&mut c, "자료 칸: AI 와 같은 자리, 이은 시트가 위, 역할별 묶음, 같이 쓰는 원고");

    // 시트를 누르면 그 자리에서 본문이 펼쳐진다. 새로 고침 뒤에도 펼친 채 다시 채운다
    let mut a = Asserts::default();
    a.eq(p.text("#wsh-302 summary .m"), "지수의 동생. 말이 빠르다.".to_owned(), "접힌 시트는 첫 줄을 보인다");
    p.click("#wsh-302 summary");
    p.wait_shown("#wsh-302 .wshb .md");
    a.ok(p.text("#wsh-302 .wshb").contains("왼쪽 무릎"), "본문이 그 자리에 펼쳐진다");
    a.eq(p.count("#wsh-302 .wshb .md strong"), 1, "본문은 마크다운으로 그린다");
    a.eq(p.attr("#wsh-302 .wshb a", "href"), Some("/write/300?at=302&view=text".to_owned()), "'고치기'는 자료집의 그 시트로 간다");
    a.eq(p.eval("location.pathname + location.search"), json!("/write/100?at=201"), "쓰던 글을 떠나지 않는다");
    p.eval("reload()");
    p.wait_shown("#wsh-302 .wshb .md");
    a.ok(p.eval("document.querySelector('#wsh-302').open").as_bool().unwrap_or(false), "새로 고침 뒤에도 펼쳐 있다");
    a.check(&mut c, "자료 칸: 시트가 그 자리에서 펼쳐진다");

    // 잇기는 역할에 맞는 연결로, 끊기는 그 연결을 지운다
    let mut a = Asserts::default();
    for (id, kind) in [(302, "cast"), (303, "bookmark"), (304, "setting"), (305, "bookmark"), (121, "cast")] {
        let n = sent.borrow().len();
        p.click(&format!(".wlk[data-tie='{id}']"));
        p.until("ms-link", |_| sent.borrow().len() > n);
        a.eq(sent.borrow()[n].clone(), json!({"op": "ms-link", "from": 201, "to": id, "kind": kind}), format!("{id} 잇기"));
        p.wait_for("!document.querySelector('.wlib').busy");
    }
    let n = sent.borrow().len();
    p.click(".wlk[data-cut='9']");
    p.until("unlink", |_| sent.borrow().len() > n);
    a.eq(sent.borrow()[n].clone(), json!({"op": "unlink", "link": 9}), "끊기");
    a.check(&mut c, "자료 칸: 잇기(cast, setting, bookmark)와 끊기");

    // 자료집 잇기·만들기·떼기. 이미 이은 자료집은 고르는 칸에 없다
    let mut a = Asserts::default();
    p.wait_for("!document.querySelector('.wlib').busy");
    p.click("#wladd summary");
    p.wait_shown("form.wljoin");
    a.eq(
        text(&mut p, "[...document.querySelectorAll('form.wljoin option')].map(o => o.value + o.textContent).join('|')"),
        "310단편 자료집".to_owned(),
        "아직 잇지 않은 자료집만 고른다",
    );
    let n = sent.borrow().len();
    p.click("form.wljoin button");
    p.until("자료집 잇기", |_| sent.borrow().len() > n);
    a.eq(sent.borrow()[n].clone(), json!({"op": "ms-link", "from": 100, "to": 310, "kind": "bookmark"}), "자료집 잇기");
    // 이은 뒤의 새로 읽기가 끝나야 칸에 적은 글이 남는다
    p.wait_for("!document.querySelector('form.wljoin')?.busy");
    p.wait_shown("form.wlnew");
    let n = sent.borrow().len();
    p.fill("form.wlnew [name=pname]", "새 연작 자료집");
    p.click("form.wlnew button");
    p.until("자료집 만들기", |_| sent.borrow().len() > n + 1);
    let made = sent.borrow()[n].clone();
    a.ok(
        made["op"] == "pnew" && made["pname"] == "새 연작 자료집" && made["type"] == "자료집" && made["subkind"] == "project",
        format!("새 자료집은 틀 '자료집'의 프로젝트다 {made}"),
    );
    a.eq(sent.borrow()[n + 1].clone(), json!({"op": "ms-link", "from": 100, "to": 320, "kind": "bookmark"}), "만든 자료집을 잇는다");
    p.wait_for("!document.querySelector('form.wlnew')?.busy");
    let n = sent.borrow().len();
    p.click("button.wloff");
    p.until("떼기", |_| sent.borrow().len() > n);
    a.eq(sent.borrow()[n].clone(), json!({"op": "unlink", "link": 901}), "이 원고에서 떼기");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "자료 칸: 자료집 잇기, 만들어 잇기, 떼기");

    // 원고 자체를 고르면 이을 글이 없어 단추가 없다. 남의 글 번호를 sheet 로 줘도 그리지 않는다
    let mut a = Asserts::default();
    p.goto("http://engram.test/write/100?sheet=7");
    p.wait_shown(".wlib");
    a.eq(p.count(".wlk"), 0, "원고에서는 잇기 단추가 없다");
    a.ok(p.text(".wlib").contains("글을 선택하면"), "까닭을 알린다");
    a.ok(!p.text(".wlib").contains("이 원고의 시트가 아니다"), "이 원고의 시트가 아닌 글은 그리지 않는다");

    // 자료집을 원고 화면으로 연다. 새 글은 시트 넷 가운데서 고르고 자료 칸은 없다
    p.goto("http://engram.test/write/300");
    p.wait_shown(".wcards .wcard");
    a.eq(
        text(&mut p, "[...document.querySelectorAll('form.wadd [name=role] option')].map(o => o.value).join('|')"),
        "character|place|item|lore".to_owned(),
        "자료집에는 시트만 만든다",
    );
    a.eq(p.value("form.wadd [name=role]"), "character".to_owned(), "처음은 인물이다");
    a.eq(p.count(".wlib"), 0, "자료집 화면에는 자료 칸이 없다");
    a.ok(p.visible(".wai"), "AI 칸은 그대로 보인다(자료 칸을 골라 두었어도)");
    a.eq(p.count(".wbind section:not(.trash) li"), 2, "차례는 시트를 한 구역에 세운다");
    a.eq(p.count(".wbind .wdel"), 0, "자료집에는 '원고 삭제'가 없다");
    a.check(&mut c, "원고에서는 잇기 없음, 자료집은 원고 화면으로 열림");
}

/// 폰: 자료 칸은 아래 서랍이고 누르는 곳은 44px 이상이다.
#[test]
fn library_is_a_drawer_on_phone() {
    let w = Web::start(library_routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(SCENE);
    p.wait_shown(".wmid");
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.ok(!p.visible(".wlib") && !p.visible(".wai"), "가운데만 보인다");
    // 누른 단추는 눌림 표시(scale)가 풀리는 동안 작게 재어진다. 막대 단추는 누르기 전에 잰다
    let bar = sizes(&mut p, ".wbar > button");
    a.ok(!bar.is_empty() && bar.iter().all(|h| *h >= 44.0), format!(".wbar > button 은 44px 이상이다 {bar:?}"));
    p.tap(".wbar button[data-wopen=lib]");
    p.wait_shown(".wlib");
    a.eq(style(&mut p, ".wlib", "position"), "fixed".to_owned(), "자료 칸은 서랍이다");
    a.ok(!p.visible(".wai") && !p.visible(".wtabs"), "서랍에는 자료만 보인다");
    a.ok(fits(&mut p), "서랍을 열어도 넘치지 않는다");
    for sel in [".wlib .wlk", ".wlib .wsheets summary", ".wlib a.wgo", ".wlib .wclose", ".wlib .wloff", "#wladd > summary"] {
        let hs = sizes(&mut p, sel);
        a.ok(!hs.is_empty() && hs.iter().all(|h| *h >= 44.0), format!("{sel} 은 44px 이상이다 {hs:?}"));
    }
    p.tap("#wsh-302 summary");
    p.wait_shown("#wsh-302 .wshb .md");
    a.ok(fits(&mut p), "시트를 펼쳐도 넘치지 않는다");
    p.tap(".wlib .wclose");
    p.wait_for("!document.body.dataset.wopen");
    a.ok(!p.visible(".wlib"), "닫기로 닫힌다");
    a.check(&mut c, "폰: 자료 칸은 서랍, 44px");
}

/// 아이패드 폭(768~1199px): 자료 칸은 오른쪽 옆 서랍이다. 가림막이 없어 열어 둔 채로 본문을 고친다. AI 칸은 가운데 아래 그대로다.
#[test]
fn library_is_a_side_drawer_on_tablet() {
    let w = Web::start(library_routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    for (wide, high) in [(1366, 1024), (1180, 820), (820, 1180)] {
        let mut p = b.page(View::new(wide, high).phone(), |r: &Req| match r.pathname() {
            "/write/100" => Answer::html(&w.body(r.path()), ""),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto(SCENE);
        p.wait_shown(".wmid");
        p.eval("localStorage.setItem('wside', 'lib')");
        p.goto(SCENE);
        p.wait_shown(".wmid");
        let mut a = Asserts::default();
        // 1200px 이상(12.9인치 가로)은 넓은 화면과 같은 세 칸이다. 골라 둔 자료 칸이 패널에 보이고 서랍 단추는 없다
        if wide >= 1200 {
            p.wait_shown(".wlib");
            let (mid, side) = (p.rect(".wmid"), p.rect(".wlib"));
            a.ok(!p.visible(".wai") && p.visible(".wlib .wtabs"), "패널에 골라 둔 자료 칸이 보인다");
            a.ok(mid.x + mid.w <= side.x + 1.0 && mid.w >= 400.0, format!("본문 옆에 패널이 선다 {} {} {}", mid.x, mid.w, side.x));
            a.ok(!p.visible(".wbar button[data-wopen=lib]") && fits(&mut p), "서랍 단추가 없고 가로로 넘치지 않는다");
            a.check(&mut c, format!("아이패드 {wide}x{high}: 세 칸"));
            continue;
        }
        // 그 아래(가로 1180, 세로 820)는 넓은 화면에서 자료 칸을 골라 두었어도 패널이 닫혀 있고 위 줄 단추로 연다
        a.ok(!p.visible(".wlib") && !p.visible(".wai") && !p.visible(".wtabs"), "처음에는 패널이 닫혀 있다");
        let bar = sizes(&mut p, ".wbar button[data-wopen]:not([data-wopen=bind])");
        a.ok(bar.len() == 3 && bar.iter().all(|h| *h >= 44.0), format!("'정보''자료''AI' 단추는 44px 이상이다 {bar:?}"));
        p.tap(".wbar button[data-wopen=lib]");
        p.wait_shown(".wlib");
        let (r, full) = (p.rect(".wlib"), f64::from(wide));
        a.eq(style(&mut p, ".wlib", "position"), "fixed".to_owned(), "자료 칸은 서랍이다");
        a.ok(
            (r.x + r.w - full).abs() < 1.0 && r.w <= 340.0 && r.y == 0.0 && r.h >= f64::from(high) - 1.0,
            format!("오른쪽 옆에 붙는다 {} {} {}", r.x, r.w, r.h),
        );
        a.ok(on_top(&mut p, ".wlib", full - 40.0, 300.0), "서랍이 맨 위에 있다");
        a.eq(style(&mut p, "main", "zIndex"), "auto".to_owned(), "본문 층은 그대로다(아래 탭 막대 위로 올라오지 않는다)");
        a.ok(fits(&mut p), "가로로 넘치지 않는다");
        a.eq(style(&mut p, "body", "overflowY") == "hidden", false, "뒤 화면은 그대로 넘겨 본다");
        for sel in [".wlib .wlk", ".wlib .wsheets summary", ".wlib a.wgo", ".wlib .wclose"] {
            let hs = sizes(&mut p, sel);
            a.ok(!hs.is_empty() && hs.iter().all(|h| *h >= 44.0), format!("{sel} 은 44px 이상이다 {hs:?}"));
        }
        // 서랍을 연 채로 시트를 펼치고 본문을 눌러 고친다
        p.tap("#wsh-302 summary");
        p.wait_shown("#wsh-302 .wshb .md");
        p.click(".wmid .val.md");
        p.wait_shown(BODY);
        a.ok(p.visible(".wlib") && p.visible("#wsh-302 .wshb .md"), "본문을 고치는 동안에도 서랍과 펼친 시트가 남는다");
        let (text, side) = (p.rect(BODY), p.rect(".wlib"));
        a.ok(
            text.x + text.w <= side.x + 1.0 && text.w >= 240.0,
            format!("본문은 서랍 왼쪽에 나란히 있다 {} {} {}", text.x, text.w, side.x),
        );
        a.ok(!p.visible(".wbind"), "서랍이 열린 동안 차례는 접힌다");
        p.tap(".wlib .wclose");
        p.wait_for("!document.body.dataset.wopen");
        a.ok(!p.visible(".wlib"), "닫기로 닫힌다");
        // 정보와 AI 도 같은 서랍으로 열린다
        for (key, pane) in [("info", ".winfo"), ("ai", ".wai")] {
            p.tap(&format!(".wbar button[data-wopen={key}]"));
            p.wait_shown(pane);
            let r = p.rect(pane);
            a.ok((r.x + r.w - full).abs() < 1.0 && !p.visible(".wlib"), format!("{pane} 도 오른쪽 옆 서랍이다 {} {}", r.x, r.w));
            p.tap(&format!("{pane} .wclose"));
            p.wait_for("!document.body.dataset.wopen");
        }
        a.check(&mut c, format!("아이패드 {wide}x{high}: 패널은 오른쪽 옆 서랍"));
    }
}

/// 제목 칸에 `t` 를 입력한다.
fn type_sure(p: &mut Page<'_>, wipe: &str, t: &str) {
    p.eval(&format!(
        "(() => {{ const i = document.querySelector(\"{wipe} .ask input.sure\"); i.value = '{t}'; i.dispatchEvent(new Event('input', {{bubbles: true}})) }})()"
    ));
}

#[test]
fn delete_asks_for_the_title_first() {
    let mut gone = scene(204, "버린 장면", "scene", json!({"id": 111, "kind": "note", "title": "1장", "pos": 1}), json!({}));
    gone["item"]["status"] = json!("cancelled");
    let w = Web::start(
        routes()
            .set("/ms/scene?id=204", gone)
            .set("/ms/children?id=204", level(204, "note", "버린 장면", vec![]))
            .set("/ms/proposals?id=204", json!([])),
    );
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/write" => Answer::html("<main><h1>원고</h1></main>", ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            let book = got["op"] == "ms-purge";
            sent.borrow_mut().push(got);
            Answer::json(
                200,
                &if book {
                    json!({"applied": false, "inside": 12, "kept": 3, "kept_sheets": 2})
                } else {
                    json!({"applied": false, "inside": 0, "counts": {"item_events": 4, "links": 1}})
                },
            )
        }
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    let mut a = Asserts::default();
    let live = w.body("/write/100?at=201&view=text");
    a.ok(live.contains(r#"data-wipe="ms-purge""#) && !live.contains(r#"data-wipe="purge""#), "휴지통에 없는 글에는 '완전 삭제'가 없다");

    // 휴지통의 글: 「복원」 옆의 「완전 삭제」
    p.goto("http://engram.test/write/100?at=204&view=text");
    let wipe = ".iacts .wipe";
    p.wait_shown(&format!("{wipe} button[data-wipe='purge']"));
    a.ok(p.visible(".iacts button[data-iop='restore']") && fits(&mut p), "'복원'과 나란히 있고 넘치지 않는다");
    a.eq(
        p.eval("[...document.querySelectorAll('.wbind .wget p')].map(x => x.querySelector('span').textContent + ' ' + x.querySelector('a').getAttribute('href'))"),
        json!(["원고 전체 /write/100/export?format=txt", "이 글만 /write/100/export?format=txt&at=204"]),
        "글을 골랐으면 그 글만 받는 줄이 하나 더 있다",
    );
    p.click(&format!("{wipe} button[data-wipe='purge']"));
    p.wait_shown(&format!("{wipe} .ask input.sure"));
    a.eq(json!(*sent.borrow()), json!([{"op": "purge", "id": 204}]), "처음에는 미리 보기만 보낸다");
    let asked = p.text(&format!("{wipe} .ask"));
    a.ok(asked.contains("'버린 장면' 항목을 완전히 지워요") && asked.contains("되돌릴 수 없어요"), format!("지울 글을 말한다: {asked}"));
    a.ok(resting(&mut p), "묻는 동안에는 1분 새로 고침이 쉰다");
    a.eq(
        p.eval(&format!("document.querySelector(\"{wipe} .ask button.bad\").disabled")),
        json!(true),
        "제목을 입력하기 전에는 누를 수 없다",
    );
    type_sure(&mut p, wipe, "버린 장면");
    p.click(&format!("{wipe} .ask button.bad"));
    p.wait_for("location.pathname + location.search === '/write/100'");
    a.eq(sent.borrow()[1].clone(), json!({"op": "purge", "id": 204, "apply": true}), "글 하나만 지우고 원고로 돌아간다");

    // 차례 맨 아래 「더보기」 안의 「파일로 받기」와 「원고 삭제」. 원고를 보고 있으면 원고 전체 한 줄뿐이다
    p.click(".wbind .wmore > summary");
    p.wait_shown(".wbind .wget a");
    a.eq(
        p.eval("[...document.querySelectorAll('.wbind .wget a')].map(x => x.getAttribute('href') + ' ' + x.hasAttribute('download') + ' ' + x.textContent)"),
        json!([
            "/write/100/export?format=txt true txt",
            "/write/100/export?format=docx true 워드",
            "/write/100/export?format=hwpx true 한글",
            "/write/100/export?format=pdf true PDF",
            "/write/100/export?format=epub true EPUB"
        ]),
        "받기 줄은 형식 다섯이고 누르면 내려받는다",
    );
    let wipe = ".wbind .wdel .wipe";
    p.wait_shown(&format!("{wipe} button[data-wipe='ms-purge']"));
    sent.borrow_mut().clear();
    p.click(&format!("{wipe} button[data-wipe='ms-purge']"));
    p.wait_shown(&format!("{wipe} .ask input.sure"));
    a.eq(json!(*sent.borrow()), json!([{"op": "ms-purge", "id": 100}]), "처음에는 미리 보기만 보낸다");
    let asked = p.text(&format!("{wipe} .ask"));
    a.ok(
        asked.contains("'겨울 원고' 원고와 그 안의 글 12개를 완전히 지워요")
            && asked.contains("자료집 시트 2개")
            && asked.contains("되돌릴 수 없어요"),
        format!("지울 수와 남는 수를 말한다: {asked}"),
    );
    let side = p.rect(".wbind");
    let ask = p.rect(&format!("{wipe} .ask"));
    a.ok(ask.x >= side.x && ask.x + ask.w <= side.x + side.w + 1.0 && fits(&mut p), "확인 창이 차례 안에 들어간다");
    a.eq(
        p.eval(&format!("document.querySelector(\"{wipe} .ask button.bad\").disabled")),
        json!(true),
        "제목을 입력하기 전에는 누를 수 없다",
    );
    type_sure(&mut p, wipe, "겨울 원고");
    p.click(&format!("{wipe} .ask button.bad"));
    p.until("지우기 요청", |_| sent.borrow().len() == 2);
    p.wait_for("location.pathname === '/write'");
    a.eq(
        sent.borrow()[1].clone(),
        json!({"op": "ms-purge", "id": 100, "apply": true, "inside": 12}),
        "본 글 수와 함께 지우고 원고 목록으로 간다",
    );
    a.check(&mut c, "원고 삭제와 휴지통 글의 완전 삭제는 제목을 먼저 묻는다");
}

#[test]
fn trash_empties_after_typing_the_count() {
    // 휴지통의 글 204 아래에 글이 하나 있다. 이런 글은 `purge` 가 아니라 아래 글까지 지우는 `ms-empty` 로 나간다
    let mut gone = scene(204, "버린 장면", "scene", json!({"id": 111, "kind": "note", "title": "1장", "pos": 1}), json!({}));
    gone["item"]["status"] = json!("cancelled");
    let w = Web::start(
        routes()
            .set("/ms/scene?id=204", gone)
            .set("/ms/children?id=204", level(204, "note", "버린 장면", vec![row(206, 1, "딸린 글", "scene", 0, json!({}))]))
            .set("/ms/words?id=204", words(204, 60, 345))
            .set("/ms/proposals?id=204", json!([])),
    );
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            let book = got["id"] == 100;
            sent.borrow_mut().push(got);
            Answer::json(
                200,
                &if book {
                    json!({"applied": false, "inside": 3, "chars": 12345, "snapshots": 2, "titles": ["버린 장면", "딸린 글", "버린 화"]})
                } else {
                    json!({"applied": false, "inside": 2, "chars": 900, "snapshots": 0, "titles": ["버린 장면", "딸린 글"]})
                },
            )
        }
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    let mut a = Asserts::default();

    // 아래에 글이 있는 휴지통의 글: 「복원」 옆의 「완전 삭제」가 아래 글까지 센다
    p.goto("http://engram.test/write/100?at=204&view=text");
    let wipe = ".iacts .wipe";
    p.wait_shown(&format!("{wipe} button[data-wipe='ms-empty']"));
    a.ok(p.count(".iacts button[data-wipe='purge']") == 0 && fits(&mut p), "아래에 글이 있으면 글 하나만 지우는 단추는 없다");
    p.click(&format!("{wipe} button[data-wipe='ms-empty']"));
    p.wait_shown(&format!("{wipe} .ask input.sure"));
    a.eq(json!(*sent.borrow()), json!([{"op": "ms-empty", "id": 204}]), "처음에는 미리 보기만 보낸다");
    let asked = p.text(&format!("{wipe} .ask"));
    a.ok(
        asked.contains("'버린 장면' 글과 그 아래 글까지 2개(900자)를 완전히 지워요") && asked.contains("되돌릴 수 없어요"),
        format!("지울 글 수와 글자 수를 말한다: {asked}"),
    );
    a.eq(
        p.eval(&format!("document.querySelector(\"{wipe} .ask button.bad\").disabled")),
        json!(true),
        "제목을 입력하기 전에는 누를 수 없다",
    );
    type_sure(&mut p, wipe, "버린 장면");
    p.click(&format!("{wipe} .ask button.bad"));
    p.wait_for("location.pathname + location.search === '/write/100'");
    a.eq(
        sent.borrow()[1].clone(),
        json!({"op": "ms-empty", "id": 204, "apply": true, "inside": 2}),
        "본 글 수와 함께 지우고 원고로 돌아간다",
    );

    // 차례의 휴지통을 펴면 「휴지통 비우기」가 있다. 지울 글 수를 입력해야 지운다
    sent.borrow_mut().clear();
    p.goto("http://engram.test/write/100?at=111");
    p.click(".wbind .trash > summary");
    let wipe = ".wbind .trash .wipe";
    p.wait_shown(&format!("{wipe} button[data-wipe='ms-empty']"));
    p.click(&format!("{wipe} button[data-wipe='ms-empty']"));
    p.wait_shown(&format!("{wipe} .ask input.sure"));
    a.eq(json!(*sent.borrow()), json!([{"op": "ms-empty", "id": 100}]), "원고 id 로 미리 보기를 보낸다");
    let asked = p.text(&format!("{wipe} .ask"));
    a.ok(
        asked.contains("휴지통의 글 3개(12,345자, 스냅샷 2개)를 완전히 지워요: '버린 장면', '딸린 글', '버린 화'.")
            && asked.contains("되돌릴 수 없어요")
            && asked.contains("글 수 3을 입력하세요"),
        format!("지울 수와 제목을 말한다: {asked}"),
    );
    let side = p.rect(".wbind");
    let ask = p.rect(&format!("{wipe} .ask"));
    a.ok(ask.x >= side.x && ask.x + ask.w <= side.x + side.w + 1.0 && fits(&mut p), "확인 창이 차례 안에 들어간다");
    a.ok(resting(&mut p), "묻는 동안에는 1분 새로 고침이 쉰다");
    type_sure(&mut p, wipe, "2");
    a.eq(p.eval(&format!("document.querySelector(\"{wipe} .ask button.bad\").disabled")), json!(true), "다른 수를 입력하면 누를 수 없다");
    type_sure(&mut p, wipe, "3");
    p.click(&format!("{wipe} .ask button.bad"));
    p.until("비우기 요청", |_| sent.borrow().len() == 2);
    a.eq(sent.borrow()[1].clone(), json!({"op": "ms-empty", "id": 100, "apply": true, "inside": 3}), "본 글 수와 함께 비운다");
    a.check(&mut c, "휴지통 비우기는 글 수를, 아래에 글이 있는 휴지통 글은 제목을 먼저 묻는다");
}

/// 이어 보기의 나무(`/ms/tree`)와 본문. 초고(110) 아래 1장(111: 201·202·203, 버린 204)과 2장(112: 3화 211), 인물 시트(113), 「제외」한 자료(120).
/// `big` 이면 201 과 202 가 길어서 한 번에 다 싣지 않는다.
fn read_routes(big: bool) -> Routes {
    let node = |id: i64, parent: i64, depth: i64, title: &str, role: &str, kids: i64, chars: i64, counted: bool| {
        json!({"id": id, "parent": parent, "depth": depth, "title": title, "role": role, "kids": kids, "chars_sp": chars, "counted": counted,
               "status": "active", "version": 1, "episode_no": if role == "episode" { json!(3) } else { Value::Null }})
    };
    let (a, b) = if big { (150_000, 100_000) } else { (19, 7) };
    let tree = json!({"root": {"id": 100, "title": "겨울 원고", "version": 1}, "items": [
        node(110, 100, 1, "초고", "folder", 3, 0, true),
        node(111, 110, 2, "1장", "chapter", 4, 0, true),
        node(201, 111, 3, "첫 장면", "scene", 0, a, true),
        node(202, 111, 3, "둘째 장면", "scene", 0, b, true),
        node(203, 111, 3, "셋째 장면", "scene", 0, 0, true),
        node(204, 111, 3, "버린 장면", "scene", 0, 5, false),
        node(112, 110, 2, "2장", "chapter", 1, 0, true),
        node(211, 112, 3, "먼 길", "episode", 0, 6, true),
        node(113, 110, 2, "서연", "character", 0, 4, true),
        node(120, 100, 1, "자료", "folder", 1, 0, false),
        node(121, 120, 2, "지수", "character", 0, 3, false),
    ]});
    let item = |id: i64, body: &str| json!({"id": id, "kind": "note", "type": "원고 글", "title": "", "version": 1, "body": body, "body_part": 1, "body_parts": 1});
    routes()
        .set("/ms/tree?id=100", tree)
        .set("/item?id=110", item(110, ""))
        .set("/item?id=111", item(111, ""))
        .set("/item?id=201", item(201, "눈이 내렸다.\n\n지수는 **문**을 열었다."))
        .set("/item?id=202", item(202, "역으로 갔다."))
        .set("/item?id=203", item(203, ""))
        .set("/item?id=112", item(112, ""))
        .set("/item?id=211", item(211, "먼 길이다."))
}

const READ: &str = "http://engram.test/write/100?at=111&view=read";

/// 이어 보기: 고른 장 아래의 글이 차례대로 이어지고 읽기만 한다. 글마다 제목 줄, 글자 수, 「수정」이 있고 패널은 없다.
/// 「제외」한 글, 휴지통의 글, 시트는 나오지 않는다. 장면에서 누르면 그 장면이 든 장을 이어 본다.
#[test]
fn reading_joins_the_writing_in_order() {
    let w = Web::start(read_routes(false));
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    for (wide, high) in [(1280, 800), (390, 844)] {
        let view = if wide > 700 { View::new(wide, high) } else { View::new(wide, high).phone() };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/write/100" => Answer::html(&w.body(r.path()), ""),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto(TEXT);
        p.wait_shown(".wmid");
        let mut a = Asserts::default();
        a.eq(
            p.eval("[...document.querySelectorAll('.seg a')].map(x => x.textContent).join('|')"),
            json!("본문|카드|목록|이어 보기"),
            "보기 전환에 이어 보기가 있다",
        );
        a.eq(p.attr(".seg a:last-child", "href"), Some("/write/100?at=111&view=read".to_owned()), "장면에서는 그 장면이 든 장을 이어 본다");
        p.goto(READ);
        p.wait_shown(".wread");
        a.eq(p.attr(".seg a.on", "href"), Some("/write/100?at=111&view=read".to_owned()), "이어 보기가 켜져 있다");
        a.eq(p.text(".wread > h1"), "1장 글 4 | 26자".to_owned(), "고른 장의 이름과 글 수, 글자 수");
        a.eq(
            p.eval("[...document.querySelectorAll('.wpiece')].map(x => x.id + ':' + x.querySelector('h2,h3').tagName + ':' + x.querySelector('h2,h3').textContent).join('|')"),
            json!("r201:H3:첫 장면|r202:H3:둘째 장면|r203:H3:셋째 장면"),
            "차례대로 잇고 버린 글은 뺀다. 본문이 빈 고른 장은 맨 위 제목뿐이다",
        );
        a.ok(p.text("#r201 .md").contains("지수는 문을 열었다.") && p.count("#r201 .md strong") == 1, "본문은 그린 글이다");
        a.eq(p.text("#r201 header .m"), "19자".to_owned(), "글자 수");
        a.eq(p.attr("#r202 header a", "href"), Some("/write/100?at=202&view=text".to_owned()), "'수정'은 그 글의 본문으로 간다");
        a.eq(p.count("#r203 .md") + p.count("#r111 .md"), 0, "빈 글은 제목 줄만 있다");
        a.eq((p.count(".wread textarea"), p.count(".wread form"), p.count(".wrnext")), (0, 0, 0), "고치는 칸도 더 보기도 없다");
        a.ok(!p.visible(".wai") && !p.visible(".winfo") && p.count(".wsnap") == 0, "패널이 없다");
        a.ok(fits(&mut p), "가로로 넘치지 않는다");
        let (mid, read) = (p.rect(".wmid"), p.rect(".wread"));
        a.ok(read.w <= 721.0 && read.x >= mid.x - 1.0, format!("읽는 폭은 720px 까지다 {}", read.w));
        if wide <= 700 {
            let hs = sizes(&mut p, ".wpiece header a");
            a.ok(hs.len() == 3 && hs.iter().all(|h| *h >= 44.0), format!("'수정'은 44px 이상이다 {hs:?}"));
        }
        // 인쇄(2026-11-27): 글 칸만 남는다
        p.call("Emulation.setEmulatedMedia", json!({"media": "print"}));
        a.ok(
            !p.visible(".wbind") && !p.visible(".wbar") && !p.visible("#r202 header a") && !p.visible("nav"),
            "인쇄에는 차례, 보기 전환, '수정', 메뉴가 없다",
        );
        a.ok(p.visible("#r201 .md") && p.visible("#r202 header h3"), "인쇄에 글과 제목은 남는다");
        a.eq(p.rect(".wread").x.round(), 0.0, "인쇄는 종이 왼쪽 끝부터다");
        p.call("Emulation.setEmulatedMedia", json!({"media": ""}));
        a.ok(p.visible(".wbar") && p.visible("#r202 header a"), "인쇄를 끝내면 화면으로 돌아온다");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("이어 보기 {wide}px"));
    }

    // 원고 전체: 폴더·장·회차는 큰 제목이고, 회차는 「3화 제목」, 시트와 「제외」한 글은 없다
    let (code, page) = w.get("/write/100?view=read");
    assert_eq!(code, 200);
    let ids: Vec<&str> = page.match_indices(r#"<article class="wpiece" id="r"#).map(|(i, m)| &page[i + m.len()..i + m.len() + 3]).collect();
    assert_eq!(ids, ["110", "111", "201", "202", "203", "112", "211"], "원고 전체의 차례");
    assert!(page.contains("<h2>3화 먼 길</h2>") && page.contains("겨울 원고 <span class=\"m\">글 7 | 32자</span>"), "회차 제목과 합계");
    assert!(!page.contains("서연") || !page.contains(r#"id="r113""#), "시트는 없다");
    assert!(!page.contains(r#"http-equiv="refresh""#) || !page.contains("wread"), "읽는 동안 새로 고침이 없다");
    assert_eq!(w.get("/write/100?at=111&view=read&from=999").0, 404, "없는 글부터는 없다");
    assert_eq!(w.get("/write/100?at=111&view=read&from=211").0, 404, "고른 장 밖의 글부터는 없다");
    assert_eq!(w.get("/write/100?at=111&view=text&from=201").0, 404, "from 은 이어 보기에만 온다");
    assert_eq!(w.get("/write/100?at=201&view=read&snap=8").0, 404, "스냅샷 비교와 같이 열지 않는다");

    // 긴 원고: 20만 자를 넘기 전까지만 싣고 「더 보기」가 다음 글부터 잇는다
    let w = Web::start(read_routes(true));
    let (_, first) = w.get("/write/100?view=read");
    assert!(first.contains(r#"id="r201""#) && !first.contains(r#"id="r202""#), "넘치는 글 앞에서 끊는다");
    assert!(
        first
            .contains(r#"<p class="wrnext"><a href="/write/100?view=read&amp;from=202">더 보기</a><span class="m">남은 글 4개</span></p>"#),
        "더 보기"
    );
    let (code, rest) = w.get("/write/100?view=read&from=202");
    assert_eq!(code, 200);
    assert!(
        rest.contains(r#"id="r202""#) && rest.contains(r#"id="r211""#) && !rest.contains(r#"id="r201""#) && !rest.contains("wrnext"),
        "나머지를 잇는다"
    );
    assert!(rest.contains(r#"앞의 글 3개는 건너뛰었어요. <a href="/write/100?view=read">처음부터</a>"#), "처음부터");
}

/// 참조 칸: 이 원고의 다른 글을 옆에 두고 읽는다(읽기 전용). 넓은 창은 오른쪽 패널의 한 칸이고 1200px 이상에서 넓어진다.
/// 「글 고르기」에서 찾아 고르거나 「앞 글」로 고르고, 고른 글은 주소의 `ref` 에 남아 다른 글로 가도 그대로다.
#[test]
fn reference_pane_reads_another_note_beside_the_text() {
    let second = "http://engram.test/write/100?at=202";
    let w = Web::start(
        read_routes(false)
            .set("/ms/children?id=202", level(202, "note", "둘째 장면", vec![]))
            .set(
                "/ms/scene?id=202",
                scene(202, "둘째 장면", "scene", json!({"id": 111, "kind": "note", "title": "1장", "pos": 2}), json!({})),
            )
            .set("/ms/proposals?id=202", json!([])),
    );
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(TEXT);
    p.wait_shown(".wai");
    let mut a = Asserts::default();
    a.ok(!p.visible(".wref") && !p.visible("button.wreft"), "처음에는 AI 칸이고 줄 아래 단추는 넓은 창에 없다");
    a.eq(p.count(".wbar button[data-wopen=ref]"), 0, "참조는 서랍 단추가 없다");
    p.click(".wai button[data-wside=ref]");
    p.wait_shown(".wref");
    let (mid, side) = (p.rect(".wmid"), p.rect(".wref"));
    a.ok(!p.visible(".wai") && mid.x + mid.w <= side.x + 1.0 && side.w >= 399.0, format!("오른쪽 패널에 넓게 선다 {} {}", side.x, side.w));
    a.ok(p.visible(BODY) || p.visible(".docbody .val"), "가운데의 본문 칸은 그대로다");
    a.eq(p.attr("details.wrefpick", "open").is_some(), true, "고른 글이 없으면 글 고르기가 펴져 있다");
    a.eq(p.count(".wrprev"), 0, "앞에 본문이 있는 글이 없으면 '앞 글'이 없다");
    let listed = |p: &mut Page<'_>| {
        p.eval("[...document.querySelectorAll('.wrefpick li')].filter(x => x.getClientRects().length).map(x => x.textContent).join('|')")
    };
    a.ok(
        listed(&mut p).as_str().is_some_and(|t| t.starts_with("초고|1장|둘째 장면|셋째 장면|") && !t.contains("첫 장면")),
        format!("이 원고의 글이 차례대로 나오고 지금 글은 없다: {}", listed(&mut p)),
    );
    p.click("input.wrefq");
    p.type_text("둘째");
    a.eq(listed(&mut p), json!("둘째 장면"), "제목으로 찾는다");
    p.click(".wrefpick li:not([hidden]) a");
    p.wait_shown(".wrefdoc");
    a.eq(p.eval("location.href"), json!(format!("{TEXT}&ref=202")), "주소에 참조할 글이 실린다");
    a.eq(p.text(".wrefdoc h3"), "둘째 장면".to_owned(), "고른 글의 제목");
    a.ok(p.text(".wrefdoc .md").contains("역으로 갔다.") && p.text(".wrefdoc header .m") == "7자", "본문과 글자 수");
    a.eq(p.count(".wref textarea") + p.count(".wref form"), 0, "읽기만 한다");
    a.ok(p.visible(".wref") && p.attr("details.wrefpick", "open").is_none(), "참조 칸이 그대로 열려 있고 글 고르기는 접힌다");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");

    // 다른 글로 가도 참조는 남는다. 그 글에서는 「앞 글」이 첫 장면이다
    p.click(".wbind a[href='/write/100?at=202']");
    p.wait_for(&format!("location.href === {:?}", format!("{second}&ref=202")));
    p.wait_shown(".wrefdoc");
    a.eq(p.text(".wrefdoc h3"), "둘째 장면".to_owned(), "다른 글로 가도 참조가 남는다");
    a.eq(p.attr(".wrprev", "href"), Some("/write/100?at=202&ref=201".to_owned()), "'앞 글'은 차례에서 바로 앞의 본문 있는 글이다");
    p.click(".wrprev");
    p.wait_for(&format!("location.href === {:?}", format!("{second}&ref=201")));
    p.wait_shown(".wrefdoc");
    a.ok(p.text(".wrefdoc .md").contains("지수는 문을 열었다.") && p.count(".wrprev") == 0, "앞 글을 펴면 '앞 글' 단추는 없다");
    p.click(".wrefdoc header a");
    p.wait_for(&format!("location.href === {second:?}"));
    a.ok(p.count(".wrefdoc") == 0 && p.visible(".wref"), "닫으면 참조 글만 사라진다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "참조 칸: 글 고르기, 앞 글, 다른 글로 가도 남기");
    drop(p);

    assert_eq!(w.get("/write/100?at=201&ref=999").0, 404, "이 원고에 없는 글");
    assert_eq!(w.get("/write/100?at=201&ref=20x").0, 404, "숫자가 아닌 ref");
    let (code, cards) = w.get("/write/100?at=111&ref=202");
    assert!(code == 200 && !cards.contains(r#"<aside class="wref""#), "카드 보기에는 참조 칸이 없다");

    // 좁은 창: 본문 아래 「참조」 단추가 그 줄 아래로 펼친다. 글을 고른 동안은 펴져 있다
    for (wide, high) in [(1000, 800), (390, 844)] {
        let mut p = b.page(View::new(wide, high).phone(), |r: &Req| match r.pathname() {
            "/write/100" => Answer::html(&w.body(r.path()), ""),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto(TEXT);
        p.wait_shown("button.wreft");
        let mut a = Asserts::default();
        a.ok(!p.visible(".wref"), "처음에는 접혀 있다");
        p.tap("button.wreft");
        p.wait_shown(".wref");
        let (row, pane, mid) = (p.rect(".iacts"), p.rect(".wref"), p.rect(".wmid"));
        a.eq(style(&mut p, ".wref", "position"), "static".to_owned(), "서랍이 아니다");
        a.ok(
            pane.y >= row.y + row.h - 1.0 && (pane.x - mid.x).abs() < 1.0,
            format!("단추 줄 아래, 본문 칸 안에 선다 {} {} {}", row.y, pane.y, pane.x),
        );
        a.eq(p.attr("button.wreft", "aria-expanded"), Some("true".to_owned()), "펼친 것을 단추가 알린다");
        a.ok(
            !p.visible(".wref .wclose") && !p.visible(".wref .wtabs") && fits(&mut p),
            "닫기 단추와 패널 고르기는 없고 가로로 넘치지 않는다",
        );
        for sel in [".wrefpick summary", ".wrefpick li a", "input.wrefq"] {
            let hs = sizes(&mut p, sel);
            a.ok(!hs.is_empty() && hs.iter().all(|h| *h >= 44.0), format!("{sel} 은 44px 이상이다 {hs:?}"));
        }
        p.goto(&format!("{TEXT}&ref=202"));
        p.wait_shown(".wrefdoc");
        a.ok(p.rect(".wref").y >= p.rect(".iacts").y, "글을 고른 동안은 본문 아래에 펴져 있다");
        a.ok(fits(&mut p), "가로로 넘치지 않는다");
        a.check(&mut c, format!("참조 칸 {wide}px"));
    }
}

/// 스냅샷 둘(8 「퇴고 전」, 7 이름 없음)이 있는 첫 장면. 8 은 지금 글과 셋째 줄이 다르고, 9 는 다른 글(202)의 스냅샷이다.
fn snap_routes() -> Routes {
    let head = |id: i64, item: i64, label: &str| {
        json!({"id": id, "item_id": item, "taken_at": "2026-11-20T10:00:00+09:00", "actor": "user", "label": label, "title": "첫 장면",
               "memo": null, "item_version": 2})
    };
    let listed = |id: i64, label: &str| common::with(&head(id, 201, label), json!({"words": 4, "chars": 15}));
    let cmp = |id: i64, item: i64| {
        json!({"from": head(id, item, "퇴고 전"), "to": {"item_id": item, "title": "첫 장면", "item_version": 3}, "same": false,
               "pieces": [{"n": 1, "line": 3, "removed": 1, "added": 1, "before": "지수는 문을 닫았다.", "after": "지수는 문을 열었다."}]})
    };
    let body = |id: i64, item: i64| {
        common::with(
            &head(id, item, "퇴고 전"),
            json!({"body": "눈이 내렸다.\n\n지수는 문을 닫았다.", "body_part": 1, "body_parts": 1, "words": 4, "chars": 15}),
        )
    };
    routes()
        .set("/ms/snapshots?id=201", json!([listed(8, "퇴고 전"), listed(7, "")]))
        .set("/ms/snapshot/compare?id=8", cmp(8, 201))
        .set("/ms/snapshot?id=8", body(8, 201))
        .set("/ms/snapshot/compare?id=9", cmp(9, 202))
        .set(
            "/ms/snapshot/compare?id=7&with=8",
            json!({"from": head(7, 201, ""), "to": head(8, 201, "퇴고 전"), "same": false,
                   "pieces": [{"n": 1, "line": 1, "removed": 1, "added": 1, "before": "비가 내렸다.", "after": "눈이 내렸다."}]}),
        )
        .set(
            "/ms/snapshot?id=7",
            common::with(
                &head(7, 201, ""),
                json!({"body": "비가 내렸다.\n\n지수는 문을 닫았다.", "body_part": 1, "body_parts": 1, "words": 4, "chars": 15}),
            ),
        )
        .set("/ms/snapshot?id=9", body(9, 202))
}

const SNAP: &str = "http://engram.test/write/100?at=201&view=text&snap=8";

/// 스냅샷: 넓은 창은 오른쪽 패널의 한 칸이다. 지금 글을 저장하고(`ms-snap`), 줄을 누르면 가운데에 스냅샷과 지금 글이 나란히 서고,
/// 「되돌리기」는 읽은 버전과 스냅샷 번호를 `ms-restore` 로 보낸다. 버전이 다르면 바꾸지 않고 비교 화면에 머문다.
#[test]
fn snapshots_list_compare_and_restore() {
    let w = Web::start(snap_routes());
    let (sent, conflict): (RefCell<Vec<Value>>, Cell<bool>) = (RefCell::new(Vec::new()), Cell::new(false));
    // 첫 스냅샷 저장은 답 없이 끊긴다(폰이 tailnet 에서 끊길 때). 다시 누르면 같은 열쇠로 간다
    let cut = Cell::new(true);
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            if got["op"] == "ms-snap" && cut.replace(false) {
                Answer::Abort
            } else if conflict.get() {
                Answer::json(409, &json!({"error": "version_conflict", "item": {"id": 201, "version": 4}}))
            } else {
                Answer::json(200, &json!({"ok": true}))
            }
        }
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(TEXT);
    p.wait_shown(".wai");
    let mut a = Asserts::default();
    a.ok(!p.visible(".wsnap") && !p.visible("button.wsnapt"), "처음에는 AI 칸이고 줄 아래 단추는 넓은 창에 없다");
    a.eq(p.count(".wbar button[data-wopen=snap]"), 0, "스냅샷은 서랍 단추가 없다");
    p.click(".wai button[data-wside=snap]");
    p.wait_shown(".wsnap");
    let (mid, side) = (p.rect(".wmid"), p.rect(".wsnap"));
    a.ok(!p.visible(".wai") && mid.x + mid.w <= side.x + 1.0, format!("오른쪽 패널에 선다 {} {} {}", mid.x, mid.w, side.x));
    a.eq(p.count(".wsnaps li"), 2, "스냅샷이 줄로 보인다");
    a.ok(
        p.text(".wsnaps li:first-child").contains("#8 퇴고 전") && p.text(".wsnaps li:last-child").contains("#7 이름 없음"),
        format!("이름과 번호가 보인다: {}", p.text(".wsnaps")),
    );
    a.ok(
        p.text(".wsnaps li:first-child").contains("11/20 10:00") && p.text(".wsnaps li:first-child").contains("15자"),
        "저장한 때와 글자 수가 보인다",
    );
    p.click("form.wsnapf [name=note]");
    p.type_text("2차 퇴고");
    p.press("Enter");
    p.until("ms-snap", |_| !ops(&sent, "ms-snap").is_empty());
    p.wait_for("document.querySelector('form.wsnapf .said')?.textContent !== ''");
    a.eq(p.eval("document.querySelector('form.wsnapf [name=note]').value"), json!("2차 퇴고"), "끊기면 친 이름이 남는다");
    p.click("form.wsnapf button[type=submit]");
    p.until("ms-snap 다시", |_| ops(&sent, "ms-snap").len() == 2);
    p.wait_for("document.querySelector('form.wsnapf [name=note]')?.value === ''");
    p.click("form.wsnapf button[type=submit]");
    p.until("ms-snap 3", |_| ops(&sent, "ms-snap").len() == 3);
    // 열쇠는 따로 본다: 끊겨 다시 누른 것은 같은 열쇠, 저장된 뒤의 새 누름은 새 열쇠
    let snaps = ops(&sent, "ms-snap");
    let keys: Vec<String> = snaps.iter().map(|s| s["request_id"].as_str().unwrap_or_default().to_owned()).collect();
    let bare: Vec<Value> = snaps
        .iter()
        .map(|s| {
            let mut s = s.clone();
            s.as_object_mut().map(|o| o.remove("request_id"));
            s
        })
        .collect();
    a.eq(
        bare,
        vec![
            json!({"op": "ms-snap", "id": 201, "note": "2차 퇴고"}),
            json!({"op": "ms-snap", "id": 201, "note": "2차 퇴고"}),
            json!({"op": "ms-snap", "id": 201}),
        ],
        "지금 글을 이름과 함께 저장하고, 끊기면 같은 것을 다시 보내고, 이름 없이도 저장한다",
    );
    a.ok(keys.iter().all(|k| k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit())), format!("열쇠는 32자 16진수: {keys:?}"));
    a.ok(keys[0] == keys[1] && keys[1] != keys[2], format!("다시 누르면 같은 열쇠, 새 저장은 새 열쇠: {keys:?}"));
    p.wait_shown(".wsnap");

    // 줄을 누르면 가운데에 비교가 펴진다. 패널은 그대로 스냅샷 칸이다
    p.click(".wsnaps li:first-child a");
    p.wait_shown(".wcmp.snap");
    a.eq(p.eval("location.href"), json!(SNAP), "주소에 스냅샷이 실린다");
    a.eq(heads(&mut p), json!("스냅샷|지금 글"), "왼쪽이 스냅샷, 오른쪽이 지금 글이다");
    a.eq(p.text(".cpiece .cold"), "지수는 문을 닫았다.".to_owned(), "스냅샷의 줄");
    a.eq(p.text(".cpiece .cnew"), "지수는 문을 열었다.".to_owned(), "지금 글의 줄");
    a.ok(p.text(".wcmp .csame").contains("눈이 내렸다."), "같은 글도 사이에 보인다");
    a.eq(p.count(".wcmp input"), 0, "고르는 칸은 없다");
    a.ok(p.visible(".wsnap") && p.attr(".wsnaps li:first-child a", "aria-current").is_some(), "패널에 지금 보는 스냅샷이 표시된다");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");

    // 버전이 다르면 바꾸지 않는다
    conflict.set(true);
    p.click("button.crest");
    p.wait_for("document.querySelector('.wcmp .said')?.textContent.includes('먼저 바뀌었어요')");
    a.eq(
        ops(&sent, "ms-restore"),
        vec![json!({"op": "ms-restore", "id": 201, "version": 3, "snapshot": 8})],
        "읽은 버전과 스냅샷 번호를 보낸다",
    );
    a.eq(p.eval("location.href"), json!(SNAP), "비교 화면에 머문다");
    conflict.set(false);
    p.click("button.crest");
    p.wait_for(&format!("location.href === {TEXT:?} && !!document.querySelector('.wmid form.iedit')"));
    a.eq(ops(&sent, "ms-restore").len(), 2, "되돌린 뒤 본문으로 돌아간다");
    a.eq(ops(&sent, "ms-set").len(), 0, "본문을 바로 고치는 길(ms-set)로 가지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "스냅샷: 패널의 목록, 지금 글 저장, 비교, 되돌리기");

    assert_eq!(w.get("/write/100?at=201&snap=9").0, 404, "다른 글의 스냅샷");
    assert_eq!(w.get("/write/100?at=201&snap=99").0, 404, "없는 스냅샷");
    assert_eq!(w.get("/write/100?at=201&snap=8x").0, 404, "숫자가 아닌 스냅샷 id");
    assert_eq!(w.get("/write/100?snap=8").0, 404, "원고 자체에는 스냅샷이 없다");
    assert_eq!(w.get("/write/100?at=201&snap=8&compare=31").0, 404, "제안 비교와 같이 열지 않는다");
}

/// 스냅샷끼리 비교, 이름 바꾸기, 「이름 있는 것만」. 비교 대상을 다른 스냅샷으로 바꾸면 주소에 `with` 가 실리고 먼저 남긴 것이 왼쪽에 서며 되돌리기 단추가 없다.
/// 연필은 그 줄에 이름 칸을 펴고 `ms-snap-name` 으로 보낸다(비우면 이름 없이). 필터는 이름 없는 줄을 가리고 기기에 남는다.
#[test]
fn snapshots_compare_each_other_rename_and_filter() {
    let w = Web::start(snap_routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true}))
        }
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(TEXT);
    p.wait_shown(".wai");
    p.eval("localStorage.setItem('wside', 'snap')");
    p.goto(SNAP);
    p.wait_shown(".wcmp.snap");
    let mut a = Asserts::default();
    let pick = |p: &mut Page<'_>, v: &str| {
        p.eval(&format!(
            "(() => {{ const s = document.querySelector('.cwith select'); s.value = {v:?}; s.dispatchEvent(new Event('change', {{bubbles: true}})) }})()"
        ));
    };
    a.eq(
        p.eval("[...document.querySelectorAll('.cwith option')].map(o => o.textContent + (o.selected ? '*' : '')).join('|')"),
        json!("지금 글*|#7 이름 없음 | 11/20 10:00"),
        "비교 대상은 지금 글과 다른 스냅샷이다",
    );
    pick(&mut p, "7");
    p.wait_shown(".wcmp.snap.two");
    a.eq(p.eval("location.href"), json!(format!("{SNAP}&with=7")), "주소에 비교 대상이 실린다");
    a.eq(heads(&mut p), json!("#7 이름 없음 | 11/20 10:00|#8 퇴고 전 | 11/20 10:00"), "먼저 남긴 것이 왼쪽이다");
    a.eq(p.text(".cpiece .cold"), "비가 내렸다.".to_owned(), "먼저 남긴 스냅샷의 줄");
    a.eq(p.text(".cpiece .cnew"), "눈이 내렸다.".to_owned(), "나중 스냅샷의 줄");
    a.ok(p.text(".wcmp .csame").contains("지수는 문을 닫았다."), "같은 글도 사이에 보인다");
    a.eq(p.count("button.crest"), 0, "스냅샷끼리는 되돌리기 단추가 없다");
    a.eq(p.eval("document.querySelector('.cwith select').value"), json!("7"), "고른 비교 대상이 남는다");
    a.ok(p.attr(".wsnaps li:first-child a", "aria-current").is_some(), "패널에는 처음 고른 스냅샷이 표시된다");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    pick(&mut p, "");
    p.wait_for(&format!("location.href === {SNAP:?} && !!document.querySelector('button.crest')"));
    a.eq(heads(&mut p), json!("스냅샷|지금 글"), "지금 글로 돌아오면 되돌리기가 다시 있다");

    // 이름 바꾸기. 칸이 펴진 동안 1분 새로 고침이 쉰다
    p.click(".wsnaps li:first-child button.wsren");
    p.wait_shown("form.wsrenf input");
    a.eq(p.eval("document.querySelector('form.wsrenf input').value"), json!("퇴고 전"), "지금 이름이 들어 있다");
    a.ok(resting(&mut p), "이름을 고치는 동안에는 1분 새로 고침이 쉰다");
    let (row, form) = (p.rect(".wsnaps li:first-child"), p.rect("form.wsrenf"));
    a.ok(form.x >= row.x && form.x + form.w <= row.x + row.w + 1.0 && fits(&mut p), "이름 칸이 그 줄 안에 선다");
    p.type_text("1차 퇴고");
    p.press("Enter");
    p.until("ms-snap-name", |_| !ops(&sent, "ms-snap-name").is_empty());
    a.eq(
        ops(&sent, "ms-snap-name"),
        vec![json!({"op": "ms-snap-name", "id": 201, "snapshot": 8, "note": "1차 퇴고"})],
        "글과 스냅샷 번호, 새 이름을 보낸다",
    );
    p.wait_for("!document.querySelector('form.wsrenf')");
    p.click(".wsnaps li:last-child button.wsren");
    p.wait_shown("form.wsrenf input");
    p.click(".wsnaps li:last-child button.wsren");
    p.wait_for("!document.querySelector('form.wsrenf')");
    p.click(".wsnaps li:last-child button.wsren");
    p.wait_shown("form.wsrenf button[type=submit]");
    p.click("form.wsrenf button[type=submit]");
    p.until("ms-snap-name 2", |_| ops(&sent, "ms-snap-name").len() == 2);
    a.eq(
        ops(&sent, "ms-snap-name")[1].clone(),
        json!({"op": "ms-snap-name", "id": 201, "snapshot": 7}),
        "연필을 다시 누르면 닫히고, 빈 이름은 이름 없이 보낸다",
    );
    p.wait_for("!document.querySelector('form.wsrenf')");

    // 이름 있는 것만
    let shown = |p: &mut Page<'_>| p.eval("[...document.querySelectorAll('.wsnaps li')].filter(x => x.getClientRects().length).length");
    a.eq(shown(&mut p), json!(2), "처음에는 다 보인다");
    p.click("label.wnamed input");
    a.eq(shown(&mut p), json!(1), "이름 없는 줄을 가린다");
    a.ok(p.visible(".wsnaps li[data-named]"), "이름 있는 줄은 남는다");
    p.goto(SNAP);
    p.wait_shown(".wcmp.snap");
    a.ok(p.eval("document.querySelector('label.wnamed input').checked").as_bool() == Some(true), "다시 열어도 남는다");
    a.eq(shown(&mut p), json!(1), "다시 열어도 가려져 있다");
    p.click("label.wnamed input");
    a.eq(shown(&mut p), json!(2), "끄면 다 보인다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "스냅샷끼리 비교, 이름 바꾸기, 이름 있는 것만");

    assert_eq!(w.get("/write/100?at=201&snap=8&with=8").0, 404, "같은 스냅샷끼리");
    assert_eq!(w.get("/write/100?at=201&with=7").0, 404, "snap 없이 with 만");
    assert_eq!(w.get("/write/100?at=201&snap=8&with=9").0, 404, "다른 글의 스냅샷과");
    assert_eq!(w.get("/write/100?at=201&snap=8&with=7x").0, 404, "숫자가 아닌 with");
    assert_eq!(w.get("/write/100?at=201&snap=7&with=8").0, 200, "어느 쪽을 골라도 먼저 남긴 것이 왼쪽");
}

/// 스냅샷은 창 폭 1199px 이하에서 서랍이 아니다. 본문 아래 단추 줄의 「스냅샷」이 그 줄 아래로 목록을 펼치고, 본문과 차례를 덮지 않는다.
#[test]
fn snapshots_unfold_below_on_narrow() {
    let w = Web::start(snap_routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    for (wide, high) in [(1000, 800), (820, 1180), (390, 844)] {
        let mut p = b.page(View::new(wide, high).phone(), |r: &Req| match r.pathname() {
            "/write/100" => Answer::html(&w.body(r.path()), ""),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto(TEXT);
        p.wait_shown(".wmid");
        // 넓은 창에서 스냅샷 칸을 골라 두었어도 좁은 창에서는 접혀 있다
        p.eval("localStorage.setItem('wside', 'snap')");
        p.goto(TEXT);
        p.wait_shown("button.wsnapt");
        let mut a = Asserts::default();
        a.ok(!p.visible(".wsnap"), "처음에는 접혀 있다");
        a.eq(p.count(".wbar button[data-wopen=snap]"), 0, "위 줄에 서랍 단추가 없다");
        a.ok(p.text("button.wsnapt").contains('2'), format!("단추에 개수가 보인다: {}", p.text("button.wsnapt")));
        p.tap("button.wsnapt");
        p.wait_shown(".wsnap");
        let (row, list, mid) = (p.rect(".iacts"), p.rect(".wsnap"), p.rect(".wmid"));
        a.eq(style(&mut p, ".wsnap", "position"), "static".to_owned(), "서랍이 아니다");
        a.ok(
            list.y >= row.y + row.h - 1.0 && list.y - (row.y + row.h) <= 40.0,
            format!("단추 줄 바로 아래로 펼친다 {} {} {}", row.y, row.h, list.y),
        );
        a.ok(
            (list.x - mid.x).abs() < 1.0 && list.x + list.w <= f64::from(wide) + 1.0,
            format!("본문 칸 안에 선다 {} {} {}", list.x, mid.x, list.w),
        );
        a.ok(p.eval("!document.body.dataset.wopen").as_bool() == Some(true) && fits(&mut p), "서랍을 열지 않고 가로로 넘치지 않는다");
        a.eq(p.attr("button.wsnapt", "aria-expanded"), Some("true".to_owned()), "펼친 것을 단추가 알린다");
        a.ok(!p.visible(".wsnap .wclose") && !p.visible(".wsnap .wtabs"), "닫기 단추와 패널 고르기는 없다");
        for sel in [".wsnaps a", ".wsnaps button.wsren", "form.wsnapf button", "form.wsnapf input"] {
            let hs = sizes(&mut p, sel);
            a.ok(!hs.is_empty() && hs.iter().all(|h| *h >= 44.0), format!("{sel} 은 44px 이상이다 {hs:?}"));
        }
        if wide <= 700 {
            a.eq(style(&mut p, "form.wsnapf input", "fontSize"), "16px".to_owned(), "이름 칸의 글자는 16px 이다");
        }
        p.tap("button.wsnapt");
        p.wait_for("!document.body.dataset.wsnap");
        a.ok(!p.visible(".wsnap"), "다시 누르면 접힌다");
        // 비교를 연 동안은 목록이 비교 아래에 펴져 있다
        p.goto(SNAP);
        p.wait_shown(".wcmp.snap");
        let (cmp, list) = (p.rect(".wcmp"), p.rect(".wsnap"));
        a.ok(p.visible(".wsnap") && list.y >= cmp.y + cmp.h - 1.0, format!("비교 아래에 목록이 있다 {} {} {}", cmp.y, cmp.h, list.y));
        if wide <= 700 {
            a.eq(style(&mut p, ".wcmp .ccols", "display"), "none".to_owned(), "휴대폰은 위아래로 쌓는다");
            a.eq(
                p.eval("getComputedStyle(document.querySelector('.cpiece .cold'), '::before').content"),
                json!("\"스냅샷\""),
                "쌓인 칸에 이름이 붙는다",
            );
        }
        a.ok(fits(&mut p), "비교도 가로로 넘치지 않는다");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("스냅샷 {wide}x{high}: 줄 아래로 펼친다"));
    }
}

/// 옮기기 창의 움직임(2026-11-27): 뜰 때는 살짝 커지며 나타나고 배경이 함께 어두워진다. 닫힐 때는 바로 꺼지지 않고
/// 옅어지는 동안 남되 그동안은 눌리지 않는다. 전환 시간이 0 이면(움직임 줄이기) 바로 닫힌다.
#[test]
fn move_dialog_opens_and_closes_smoothly() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800).motion(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(CHAPTER);
    p.wait_shown(".wcard");
    let mut a = Asserts::default();
    let state = "(() => { const d = document.querySelector('dialog.wmove'), cs = getComputedStyle(d); return [d.open, cs.display !== 'none', cs.pointerEvents, d.getAnimations().length > 0]; })()";

    p.eval("document.documentElement.style.setProperty('--t-large', '800ms'); document.documentElement.style.setProperty('--t-normal', '800ms'); document.querySelector('dialog.wmove').showModal(); true");
    a.eq(p.eval(state), json!([true, true, "auto", true]), "창이 뜰 때 움직인다");
    p.wait_animations();
    a.eq(p.eval("getComputedStyle(document.querySelector('dialog.wmove')).opacity"), json!("1"), "다 뜨면 또렷하다");

    p.eval("document.querySelector('dialog.wmove').close(); true");
    a.eq(p.eval(state), json!([false, true, "none", true]), "닫으면 옅어지는 동안 남고 그동안은 눌리지 않는다");
    p.wait_animations();
    a.eq(p.eval(state), json!([false, false, "none", false]), "다 옅어지면 빠진다");

    p.eval("document.documentElement.style.setProperty('--t-large', '0s'); document.documentElement.style.setProperty('--t-normal', '0s'); document.querySelector('dialog.wmove').showModal(); document.querySelector('dialog.wmove').close(); true");
    a.eq(p.eval(state)[1].clone(), json!(false), "전환 시간이 0 이면 바로 닫힌다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "옮기기 창은 부드럽게 뜨고 닫힌다");
}

/// 원고 화면의 움직임(2026-11-27). 넓은 창: 패널 탭을 바꾸거나 집중 모드를 켜고 끄면 누른 직후에만 `data-wmove` 가 붙어
/// 바뀐 것이 옅게 나타난다. 폰: 차례 서랍은 밀려 들어오고, 닫을 때는 바로 꺼지지 않고 옅어지는 동안 남되 눌리지 않는다.
#[test]
fn panes_and_focus_mode_move_gently() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut a = Asserts::default();
    let anim = |sel: &str| {
        format!(
            "(() => {{ const e = document.querySelector('{sel}'); return [document.body.dataset.wmove ?? null, e ? getComputedStyle(e).animationName : null]; }})()"
        )
    };
    {
        let mut p = b.page(View::new(1280, 800).motion(), |r: &Req| match r.pathname() {
            "/write/100" => Answer::html(&w.body(r.path()), ""),
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto(TEXT);
        p.wait_shown(".wbar .wzen");
        a.eq(p.eval(&anim(".wai")), json!([null, "none"]), "처음 뜰 때는 움직이지 않는다");
        p.click(".wai button[data-wside=info]");
        a.eq(p.eval(&anim(".winfo")), json!(["tab", "fade"]), "탭을 바꾸면 새 내용이 옅게 나타난다");
        p.wait_for("!document.body.dataset.wmove");
        p.click(".winfo button[data-wside=info]");
        a.eq(p.eval(&anim(".winfo")), json!([null, "none"]), "같은 탭을 다시 누르면 움직이지 않는다");
        p.click(".wbar .wzen");
        a.eq(p.eval(&anim(".wmid")), json!(["zen", "fade"]), "집중을 켜면 본문이 옅게 자리를 잡는다");
        a.eq(p.eval("document.body.classList.contains('wfocus')"), json!(true), "집중 모드는 바로 켜진다(상태가 먼저)");
        p.press("Escape");
        a.eq(p.eval(&anim(".wmid")), json!(["unzen", "fade"]), "집중을 끄면 돌아온 것들이 옅게 나타난다");
        p.wait_for("!document.body.dataset.wmove");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음(넓은 창)");
    }
    {
        let mut p = b.page(View::new(390, 760).phone().motion(), |r: &Req| match r.pathname() {
            "/write/100" => Answer::html(&w.body(r.path()), ""),
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto(CHAPTER);
        p.wait_shown(".wbar button[data-wopen=bind]");
        let state = "(() => { const e = document.querySelector('.wbind'), cs = getComputedStyle(e); return [cs.display !== 'none', cs.pointerEvents, cs.opacity === '1']; })()";
        p.eval("document.documentElement.style.setProperty('--t-normal', '800ms'); true");
        p.tap(".wbar button[data-wopen=bind]");
        p.wait_for("document.body.dataset.wopen === 'bind'");
        p.wait_animations();
        a.eq(p.eval(state), json!([true, "auto", true]), "차례 서랍이 다 열리면 또렷하고 눌린다");
        p.press("Escape");
        p.wait_for("!document.body.dataset.wopen");
        let s = p.eval(state);
        a.eq(json!([s[0].clone(), s[1].clone()]), json!([true, "none"]), "닫으면 옅어지는 동안 남고 그동안은 눌리지 않는다");
        p.wait_animations();
        a.eq(p.eval(state)[0].clone(), json!(false), "다 옅어지면 빠진다");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음(폰)");
    }
    a.check(&mut c, "원고 화면의 패널과 집중 모드는 부드럽게 바뀐다");
}

/// 좁은 창에서 줄 아래로 펼치는 스냅샷 칸(2026-11-27): 뚝 나타나지 않고 위에서 살짝 내려오며 옅게 들어온다. 접으면 바로 빠진다.
#[test]
fn snapshots_unfold_gently_below_the_text() {
    let w = Web::start(snap_routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut a = Asserts::default();
    let mut p = b.page(View::new(820, 1180).phone().motion(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(TEXT);
    p.wait_shown("button.wsnapt");
    p.eval("document.documentElement.style.setProperty('--t-normal', '800ms'); true");
    p.tap("button.wsnapt");
    let s = p.eval("(() => { const cs = getComputedStyle(document.querySelector('.wsnap')); return [cs.display, cs.animationName, +cs.opacity < 1]; })()");
    a.eq(s, json!(["block", "wsnap-in", true]), "펼치면 바로 자리를 잡고 옅게 들어오는 중이다");
    p.wait_animations();
    a.eq(p.eval("getComputedStyle(document.querySelector('.wsnap')).opacity"), json!("1"), "다 들어오면 또렷하다");
    p.tap("button.wsnapt");
    a.ok(!p.visible(".wsnap"), "접으면 바로 빠진다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "좁은 창의 스냅샷 칸은 옅게 펼쳐진다");
}

/// 카드 끌기의 움직임(2026-11-27): 끌려서 자리가 바뀌면 이웃 카드가 뚝 옮겨지지 않고 미끄러져 비켜 주고,
/// 놓으면 카드가 살짝 컸다가 앉는다. 빠르게 끌고 멈춰도 마지막 자리까지 간다(비켜 주는 동안 쉰 자리 바꾸기를 뒤이어 한다).
#[test]
fn dragged_card_makes_neighbours_slide() {
    let w = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800).motion(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            Answer::json(200, &answer(&got, 3))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(CHAPTER);
    p.wait_shown(".wcard[data-ms='201']");
    let mut a = Asserts::default();
    p.eval("document.documentElement.style.setProperty('--t-normal', '400ms'); true");
    let first = p.rect(".wcard[data-ms='201']").center();
    let last = p.rect(".wcard[data-ms='203']");
    p.mouse_move(first.0, first.1, 2);
    p.mouse_down();
    p.mouse_move(last.x + last.w * 0.8, last.y + last.h / 2.0, 8);
    let sliding = "[...document.querySelectorAll('.wcard:not(.dragging)')].filter(c => c.getAnimations().some(x => x.playState === 'running')).length";
    a.ok(p.eval(sliding).as_u64() >= Some(1), "자리가 바뀌면 이웃 카드가 미끄러진다");
    // 손을 멈춘 채 기다리면 마지막 자리까지 간다
    p.wait_for("[...document.querySelectorAll('.wcard')].map(c => c.dataset.ms).join() === '202,203,201'");
    p.mouse_up();
    a.eq(
        p.eval("getComputedStyle(document.querySelector(\".wcard[data-ms='201']\")).animationName"),
        json!("settle"),
        "놓으면 카드가 자리에 앉는다",
    );
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 201, "parent": 111}), "옮긴 자리가 그대로 나간다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "카드를 끌면 이웃이 비켜 주고 놓으면 자리에 앉는다");
}

/// 원고 새 글: 끊긴 동안 더한 회차는 보낼 목록에 쌓이고(번호는 기다리는 것까지 세어 겹치지 않는다) 연결되면 같은 request_id 로 보낸다.
#[test]
fn new_episode_waits_for_connection() {
    let w = Web::start(episode_routes());
    let online = Cell::new(false);
    let sent = RefCell::new(Vec::<Value>::new());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            if !online.get() {
                return Answer::Abort;
            }
            Answer::json(200, &answer(&got, 3))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(SERIAL);
    p.wait_shown(".wcards .wcard");
    p.eval("localStorage.clear()");
    let keys = "Object.keys(localStorage).filter(k => k.startsWith('engram:draft:out:')).length";

    let mut a = Asserts::default();
    for (n, t) in [(1, "셋째 화"), (2, "넷째 화")] {
        p.click("form.wadd [name=title]");
        p.type_text(t);
        p.press("Enter");
        p.wait_for(&format!("{keys} === {n}"));
    }
    a.eq(p.value("form.wadd [name=title]"), String::new(), "칸을 비운다");
    let said = p.text("form.wadd .said");
    a.ok(
        said.starts_with("연결이 끊겼어요. 연결되면 추가할게요.") && said.contains("'셋째 화' | '넷째 화'"),
        format!("기다린다고 알린다: {said}"),
    );
    let first: Vec<Value> = ops(&sent, "ms-add");
    a.eq(
        json!(first.iter().map(|x| x["episode_no"].clone()).collect::<Vec<_>>()),
        json!(["3", "4"]),
        "기다리는 회차까지 세어 번호가 겹치지 않는다",
    );
    sent.borrow_mut().clear();
    online.set(true);
    p.eval("dispatchEvent(new Event('online'))");
    p.wait_for(&format!("{keys} === 0"));
    let s = ops(&sent, "ms-add");
    a.eq(
        json!(s.iter().map(|x| [x["request_id"].clone(), x["title"].clone()]).collect::<Vec<_>>()),
        json!(first.iter().map(|x| [x["request_id"].clone(), x["title"].clone()]).collect::<Vec<_>>()),
        "같은 request_id 로 차례대로 보낸다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "원고 새 글도 연결되면 저장한다");
}

fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("WRITE_LOOK_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 원고 화면의 칸·드롭다운·주 단추도 공용 모양이다(2026-12-01). 화면 CSS 가 칸을 따로 그려 PC 에서 다른 화면보다 낮고(32px)
/// 흐린 테두리였고, 양식 밖 드롭다운(맡길 일, 비교 대상)에는 브라우저 기본 화살표가 나왔다.
/// `.fields` 안의 칸은 `--ctl-l` 높이, 드롭다운은 기본 모양을 끄고 공용 화살표를 그린다. `WRITE_LOOK_SHOTS=<폴더>` 면 화면을 남긴다.
#[test]
fn fields_follow_the_shared_look() {
    let w = Web::start(routes());
    let cw = Web::start(compare_routes());
    let mut c = Checks::new("browser_write.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1280, 900), "pc"), (View::new(1024, 1366).phone(), "ipad"), (View::new(390, 844).phone(), "phone")] {
        for (k, url, web) in [("chapter", CHAPTER, &w), ("scene", SCENE, &w), ("compare", COMPARE, &cw)] {
            let mut p = b.page(view.clone(), |r: &Req| match r.pathname() {
                "/write/100" => Answer::html(&web.body(r.path()), ""),
                "/edit" => Answer::json(200, &json!({"ok": true})),
                _ => Answer::Abort,
            });
            p.init_script(NO_ASK);
            p.goto(url);
            p.wait_shown("main .wmid");
            shot(&mut p, &format!("{at}-{k}"));
            let got = p.eval(common::FIELDS_LOOK);
            let mut a = Asserts::default();
            a.eq(got["bad"].clone(), json!([]), format!("{at} {k}: 공용 칸, 단추 모양과 다르다"));
            a.check(&mut c, format!("{at} {k}: 원고 칸, 드롭다운, 주 단추가 공용 모양 ({}칸)", got["n"]));
        }
    }
}
