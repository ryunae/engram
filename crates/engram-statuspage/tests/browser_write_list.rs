//! 원고 「목록」 보기(`/write/<원고>?view=list`)와 찾아서 고르는 「옮기기」 창을 Chrome 으로 연다.
//! 표는 원고 나무 전체(`/ms/tree`)로 그린다. 여기서는 그 답을 가짜로 준다(답 모양은 설계 문서의 약속대로).
//! 칩과 찾기 칸은 서버를 다시 부르지 않고 거르고, 여러 개를 골라 옮기면 `ms-move` 가 `ids` 로 한 번 나가며 「되돌리기」가 옮기기 전 자리로 돌린다.
//! `/ms/tree` 가 없는 API 에서는 목록 단추가 없고 옮기기 창은 예전 것이다(그 창의 시험은 browser_write.rs).

mod common;

use std::cell::{Cell, RefCell};

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

const LIST: &str = "http://engram.test/write/100?view=list";
const TOP: &str = "http://engram.test/write/100";
const NO_ASK: &str = "addEventListener('beforeunload', e => e.stopImmediatePropagation(), true)";

/// `/ms/children` 의 한 줄(차례와 카드가 읽는다).
fn row(id: i64, pos: i64, title: &str, role: &str, kids: i64) -> Value {
    json!({"id": id, "link": id + 1000, "n": pos, "pos": pos, "title": title, "version": 3, "status": "active", "role": role,
           "synopsis": null, "label": null, "scene_status": null, "include": null, "words": 120, "target": null, "kids": kids})
}

fn level(id: i64, kind: &str, title: &str, rows: Vec<Value>) -> Value {
    json!({"parent": {"id": id, "kind": kind, "title": title, "version": 3}, "items": rows})
}

fn words(id: i64) -> Value {
    json!({"id": id, "words": 0, "chars": 0, "total_words": 100, "total_chars": 900, "docs": 3, "target": null,
           "chars_sp": 0, "total_chars_sp": 1000, "target_chars": null})
}

/// `/ms/tree` 의 한 줄. 없는 칸은 null 이다.
fn node(id: i64, parent: i64, depth: i64, pos: i64, title: &str, role: &str, over: Value) -> Value {
    common::with(
        &json!({"id": id, "parent": parent, "depth": depth, "pos": pos, "title": title, "version": 3, "status": "active", "role": role,
                "synopsis": null, "scene_status": null, "label": null, "include": null, "pov": null, "place": null, "episode_no": null,
                "chars_sp": 0, "target_chars": null, "published_at": null, "kids": 0, "counted": true, "edited_at": null,
                "cast": [], "setting": []}),
        over,
    )
}

fn episode(id: i64, parent: i64, pos: i64, no: i64, title: &str, over: Value) -> Value {
    node(id, parent, 3, pos, title, "episode", common::with(&json!({"episode_no": no, "target_chars": 5000}), over))
}

fn tree(items: Vec<Value>) -> Value {
    json!({"root": {"id": 100, "title": "등대지기", "version": 1}, "items": items})
}

/// 초고(1부 항구: 42~44화와 버린 글, 2부 귀항: 45화)와 자료(인물 시트, 빈 폴더). 「버린 장면 모음」은 차례에서 펴지 않은 곳이다.
fn nodes() -> Vec<Value> {
    vec![
        node(110, 100, 1, 1, "초고", "folder", json!({"kids": 2})),
        node(111, 110, 2, 1, "1부 항구", "chapter", json!({"kids": 4})),
        episode(
            201,
            111,
            1,
            42,
            "꺼진 등",
            json!({"scene_status": "초고", "label": "빨강", "pov": "해린", "place": "등대", "chars_sp": 4812,
                   "published_at": "2026-11-20", "edited_at": "2026-11-24T09:00:00+09:00"}),
        ),
        episode(202, 111, 2, 43, "밀물", json!({"scene_status": "초고", "pov": "해린", "place": "방파제", "chars_sp": 5140})),
        episode(
            203,
            111,
            3,
            44,
            "무전",
            json!({"scene_status": "수정", "pov": "도윤", "place": "통신실", "chars_sp": 4251, "synopsis": "도윤이 무전기를 고친다"}),
        ),
        episode(204, 111, 4, 99, "버린 화", json!({"status": "cancelled", "counted": false})),
        node(112, 110, 2, 2, "2부 귀항", "chapter", json!({"kids": 1})),
        episode(205, 112, 1, 45, "빈 배", json!({"scene_status": "구상", "chars_sp": 3020})),
        node(120, 100, 1, 2, "자료", "folder", json!({"kids": 2, "include": "제외"})),
        node(121, 120, 2, 1, "해린", "character", json!({"kids": 0, "chars_sp": 300, "counted": false})),
        node(122, 120, 2, 2, "버린 장면 모음", "folder", json!({"kids": 0})),
    ]
}

/// 나무 읽기가 없는 API(064 전). 가짜 API 는 모르는 길에 400 을 준다.
fn old_routes() -> Routes {
    let types = json!([{"name": "원고 글", "kind": "note", "props": [
        {"name": "label", "format": "select", "options": ["빨강", "파랑"]},
        {"name": "scene_status", "format": "select", "options": ["구상", "초고", "수정", "완성"]},
        {"name": "include", "format": "select", "options": ["포함", "제외"]}]}]);
    let mut r = board()
        .set("/item?id=100", json!({"id": 100, "kind": "project", "type": "원고", "title": "등대지기", "version": 1}))
        .set(
            "/ms/children?id=100",
            level(100, "project", "등대지기", vec![row(110, 1, "초고", "folder", 2), row(120, 2, "자료", "folder", 2)]),
        )
        .set(
            "/ms/children?id=110",
            level(110, "note", "초고", vec![row(111, 1, "1부 항구", "chapter", 4), row(112, 2, "2부 귀항", "chapter", 1)]),
        )
        .set(
            "/ms/children?id=120",
            level(120, "note", "자료", vec![row(121, 1, "해린", "character", 0), row(122, 2, "버린 장면 모음", "folder", 0)]),
        )
        .set("/types", types);
    for id in [100, 110, 120, 111, 112] {
        r = r.set(format!("/ms/words?id={id}"), words(id));
    }
    r
}

fn routes() -> Routes {
    old_routes().set("/ms/tree?id=100", tree(nodes()))
}

/// 한 장에 장면 25개. 20개가 넘는 묶음 옮기기를 본다.
fn many_routes() -> Routes {
    let mut items =
        vec![node(110, 100, 1, 1, "초고", "folder", json!({"kids": 2})), node(111, 110, 2, 1, "1부 항구", "chapter", json!({"kids": 25}))];
    items.extend((1..=25).map(|n| node(300 + n, 111, 3, n, &format!("장면 {n}"), "scene", json!({"kids": 0, "chars_sp": 100}))));
    items.push(node(112, 110, 2, 2, "2부 귀항", "chapter", json!({"kids": 0})));
    old_routes().set("/ms/tree?id=100", tree(items))
}

fn ops(sent: &RefCell<Vec<Value>>, op: &str) -> Vec<Value> {
    sent.borrow().iter().filter(|s| s["op"] == op).cloned().collect()
}

/// 보이는 줄의 id.
fn shown(p: &mut Page<'_>) -> Value {
    p.eval("[...document.querySelectorAll('.wl .wlr')].filter(r => !r.hidden).map(r => r.dataset.ms).join()")
}

/// 보이는 묶음 제목과 그 수.
fn groups(p: &mut Page<'_>) -> Value {
    p.eval("[...document.querySelectorAll('.wl .wlg')].filter(g => !g.hidden).map(g => g.querySelector('.gp').textContent + ' = ' + g.querySelector('.gn').textContent).join(' | ')")
}

/// 옮길 곳. 못 고르는 곳에는 x 가 붙는다.
fn dests(p: &mut Page<'_>) -> Value {
    p.eval("[...document.querySelectorAll('dialog.wfind .wall .opt')].filter(o => !o.hidden).map(o => o.dataset.dest + (o.disabled ? 'x' : '')).join()")
}

fn open(p: &mut Page<'_>) -> bool {
    p.eval("!!document.querySelector('dialog.wfind')?.open").as_bool().unwrap_or(false)
}

fn fits(p: &mut Page<'_>) -> bool {
    p.eval("document.documentElement.scrollWidth <= innerWidth + 1").as_bool().unwrap_or(false)
}

fn tick(p: &mut Page<'_>, id: i64) {
    p.click(&format!(".wlr[data-ms='{id}'] .wlc input"));
}

/// 넓은 화면: 원고의 모든 글이 한 표에, 칩과 찾기로 거르고, 여러 개를 골라 찾은 곳으로 옮기고 되돌린다. 진행도 한 번에 바꾼다.
#[test]
fn list_filters_picks_moves_and_undoes() {
    let w = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    // 거절할 동작과 그 답. 없으면 모두 200 이다
    let fail: Cell<Option<(i64, &str)>> = Cell::new(None);
    let mut c = Checks::new("browser_write_list.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            match fail.get() {
                Some((id, error)) if got["id"] == id || id == 0 => Answer::json(409, &json!({"error": error})),
                _ => Answer::json(200, &json!({"ok": true, "moved": got["ids"]})),
            }
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(LIST);
    p.wait_shown(".wl .wlr");
    p.eval("localStorage.clear()");

    // 표: 차례 순서, 그릇은 묶음 제목, 휴지통의 글은 없다
    let mut a = Asserts::default();
    a.eq(p.text(".seg a.on"), "목록".to_owned(), "보기 단추에 '목록'이 켜져 있다");
    a.eq(
        p.eval("[...document.querySelectorAll('.seg a')].map(x => x.textContent).join()"),
        json!("카드,목록,이어 보기"),
        "원고 자체에는 본문이 없다",
    );
    a.eq(shown(&mut p), json!("201,202,203,205,121"), "모든 글이 차례 순서로 나온다(버린 화는 없다)");
    a.eq(
        groups(&mut p),
        json!("초고 > 1부 항구 = 3 | 14,203자 | 초고 > 2부 귀항 = 1 | 3,020자 | 자료 = 1 | 300자"),
        "그릇마다 묶음 제목과 수, 글자 수",
    );
    a.eq(p.text(".wlr[data-ms='201'] .ep"), "42화".to_owned(), "회차 번호");
    a.eq(p.text(".wlr[data-ms='201'] .sz"), "4,812 / 5,000".to_owned(), "글자 / 목표");
    a.eq(p.text(".wlr[data-ms='201'] .dt"), "11/24".to_owned(), "고친 날");
    a.eq(p.text(".wlr[data-ms='203'] .wpv") + ", " + &p.text(".wlr[data-ms='203'] .wpl"), "도윤, 통신실".to_owned(), "시점과 장소");
    a.eq(p.attr(".wlr[data-ms='201'] .t", "href"), Some("/write/100?at=201".to_owned()), "제목을 누르면 그 글로 간다");
    a.eq(p.count(".wai"), 0, "목록 보기에는 AI 칸이 없다");
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.ok(!p.visible(".wlsel"), "고르기 전에는 묶음 막대가 없다");
    let tick_bit = p.eval("parseInt(document.querySelector('script[src^=\"/a/js-\"]').src.match(/js-(..)/)[1], 16) & 1");
    a.eq(tick_bit, json!(0), "목록 보기는 1분 새로고침을 싣지 않는다");
    let chips = p.eval("[...document.querySelectorAll('.wlchips .chip')].map(c => c.textContent).join()");
    a.eq(chips, json!("구상1,초고2,수정1,없음1,인물1,회차4,발행1,미발행3,빨강1"), "칩: 진행, 종류, 발행, 라벨과 그 수");
    let (bar, row) = (p.rect(".wlbar"), p.rect(".wlchips"));
    a.ok(
        row.y < bar.y + bar.h && row.y + row.h > bar.y && row.x > bar.x + bar.w,
        format!("넓은 화면에서는 찾기와 필터가 한 줄이다 {} {}", bar.y, row.y),
    );
    a.check(&mut c, "목록: 원고 전체가 한 표에, 묶음 제목과 칩");

    // 칩: 같은 묶음은 또는, 묶음 사이는 그리고. 찾기 칸은 제목·줄거리·시점·장소
    let mut a = Asserts::default();
    p.click(".chip[data-f='st'][data-v='초고']");
    a.eq(shown(&mut p), json!("201,202"), "초고만 남는다");
    a.eq(groups(&mut p), json!("초고 > 1부 항구 = 2 | 9,952자"), "묶음의 수도 거른 대로다");
    p.click(".chip[data-f='st'][data-v='수정']");
    a.eq(shown(&mut p), json!("201,202,203"), "같은 묶음의 칩은 또는");
    p.click(".chip[data-f='pub'][data-v='n']");
    a.eq(shown(&mut p), json!("202,203"), "발행일이 없는 회차만");
    p.click(".chip[data-f='st'][data-v='초고']");
    p.click(".chip[data-f='st'][data-v='수정']");
    p.click(".chip[data-f='pub'][data-v='n']");
    a.eq(p.count(".chip[aria-pressed=true]"), 0, "다시 누르면 꺼진다");
    p.click(".wlq");
    p.type_text("도윤");
    a.eq(shown(&mut p), json!("203"), "시점으로 찾는다");
    p.fill(".wlq", "무전기");
    a.eq(shown(&mut p), json!("203"), "줄거리로 찾는다");
    p.fill(".wlq", "없는 말");
    a.ok(p.visible(".wlnone"), "맞는 글이 없으면 알린다");
    p.fill(".wlq", "");
    a.eq(shown(&mut p), json!("201,202,203,205,121"), "지우면 모두 돌아온다");
    a.eq(sent.borrow().len(), 0, "거르기와 찾기는 아무것도 보내지 않는다");
    a.check(&mut c, "목록: 칩으로 거르기, 표 안에서 찾기");

    // 두 개를 골라 찾은 곳의 맨 앞으로
    let mut a = Asserts::default();
    tick(&mut p, 201);
    tick(&mut p, 202);
    a.eq(p.text(".wlsel .wln"), "2개 선택 | 9,952자".to_owned(), "고른 수와 글자 수");
    p.click(".wlsel .wlmv");
    p.wait_for("document.querySelector('dialog.wfind').open");
    a.eq(p.text("dialog.wfind h2"), "2개 옮기기".to_owned(), "몇 개를 옮기는지 보인다");
    a.eq(dests(&mut p), json!("100,110,111x,112,120,122"), "펴지 않은 폴더(122)까지 모두 나오고 지금 있는 곳(111)은 못 고른다");
    a.eq(p.text("dialog.wfind .opt[data-dest='112'] .on"), "초고 > 2부 귀항".to_owned(), "옮길 곳은 길로 보인다");
    a.ok(!p.visible("dialog.wfind .wrecent-l"), "처음에는 최근에 옮긴 곳이 없다");
    p.click("dialog.wfind [name=q]");
    p.type_text("귀항");
    a.eq(dests(&mut p), json!("112"), "찾은 곳만 남는다");
    a.eq(p.text("dialog.wfind .wall-l"), "찾은 곳 1".to_owned(), "찾은 수");
    a.eq(p.text("dialog.wfind [type=submit]"), "'2부 귀항' 안으로 2개 옮기기".to_owned(), "단추에 옮길 곳과 수가 보인다");
    p.click("dialog.wfind [data-end='first']");
    p.click("dialog.wfind [type=submit]");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(
        ops(&sent, "ms-move")[0].clone(),
        json!({"op": "ms-move", "ids": [201, 202], "parent": 112, "before": 205}),
        "여러 개는 ids 로 한 번에, 맨 앞은 그 그릇의 첫 글 앞이다",
    );
    p.wait_for("!document.querySelector('dialog.wfind').open && !!document.querySelector('.wundo')");
    a.eq(p.text(".wundo span"), "2개를 '2부 귀항' 안으로 옮겼어요".to_owned(), "옮긴 뒤에 알린다");
    a.ok(!p.visible(".wlsel"), "옮긴 뒤에는 고른 것이 풀린다");
    a.eq(p.eval("localStorage.getItem('engram.ms.recent.100')"), json!("[\"112\"]"), "옮긴 곳을 기기에 기억한다");

    // 되돌리기: 옮기기 전 그릇의, 뒤따르던 글 앞으로
    sent.borrow_mut().clear();
    p.click(".wundo button");
    p.until("되돌리기", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(
        ops(&sent, "ms-move")[0].clone(),
        json!({"op": "ms-move", "ids": [201, 202], "parent": 111, "before": 203}),
        "옮기기 전 자리로 돌린다",
    );
    p.wait_for("document.querySelector('.wundo span')?.textContent === '되돌렸어요'");
    a.eq(p.count(".wundo button"), 0, "되돌리기는 한 번이다");
    a.check(&mut c, "목록: 여러 개 골라 찾은 곳으로 옮기기, 되돌리기");

    // 하나만 옮길 때: 최근에 옮긴 곳이 먼저 골라져 있다. 거절되면 까닭이 창에 남는다
    let mut a = Asserts::default();
    sent.borrow_mut().clear();
    tick(&mut p, 203);
    p.click(".wlsel .wlmv");
    p.wait_for("document.querySelector('dialog.wfind').open");
    a.eq(p.text("dialog.wfind h2"), "'무전' 옮기기".to_owned(), "하나면 그 글의 제목이 보인다");
    a.eq(p.eval("document.querySelector('dialog.wfind .wrecent .opt')?.dataset.dest"), json!("112"), "최근에 옮긴 곳이 맨 위에 있다");
    a.eq(p.text("dialog.wfind [type=submit]"), "'2부 귀항' 안으로 옮기기".to_owned(), "최근에 옮긴 곳이 골라져 있다");
    fail.set(Some((0, "link_cycle")));
    p.click("dialog.wfind [type=submit]");
    p.wait_for("document.querySelector('dialog.wfind .said').textContent !== ''");
    a.eq(p.text("dialog.wfind .said"), "자기 하위로는 옮길 수 없어요.".to_owned(), "거절되면 까닭이 보인다");
    a.ok(open(&mut p), "거절되면 창이 그대로다");
    a.eq(p.count(".wundo button"), 0, "거절되면 되돌리기가 없다");
    fail.set(None);
    sent.borrow_mut().clear();
    p.click("dialog.wfind [type=submit]");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 203, "parent": 112}), "하나는 id 로, 맨 뒤는 before 없이");
    p.wait_for("!document.querySelector('dialog.wfind').open");
    a.check(&mut c, "옮기기 창: 최근에 옮긴 곳, 거절 까닭, 하나 옮기기");

    // 진행 한 번에 바꾸기: 글마다 ms-set, 안 된 글은 고른 채로 남는다
    let mut a = Asserts::default();
    sent.borrow_mut().clear();
    p.wait_shown(".wl .wlr");
    tick(&mut p, 201);
    tick(&mut p, 205);
    fail.set(Some((205, "version_conflict")));
    p.eval("const s = document.querySelector('.wlset'); s.value = '완성'; s.dispatchEvent(new Event('change', {bubbles: true}))");
    p.until("ms-set", |_| ops(&sent, "ms-set").len() == 2);
    a.eq(
        json!(ops(&sent, "ms-set")),
        json!([{"op": "ms-set", "id": 201, "version": 3, "scene_status": "완성"}, {"op": "ms-set", "id": 205, "version": 3, "scene_status": "완성"}]),
        "고른 글마다 판과 함께 보낸다",
    );
    p.wait_for("document.querySelector('.wlsel .said')?.textContent !== ''");
    a.ok(p.text(".wlsel .said").starts_with("1개는 바꾸지 못했어요"), "안 된 수를 알린다");
    a.eq(p.text(".wlsel .wln"), "1개 선택 | 3,020자".to_owned(), "안 된 글만 고른 채로 남는다");
    p.click(".wlsel .wlx");
    a.ok(!p.visible(".wlsel"), "'풀기'로 고른 것을 푼다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "목록: 진행 한 번에 바꾸기");
}

/// 20개가 넘으면 개수를 한 번 더 묻는다. 「보이는 글 모두 고르기」로 고른다.
#[test]
fn many_asks_once_more() {
    let w = Web::start(many_routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write_list.rs");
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
    p.goto(LIST);
    p.wait_shown(".wl .wlr");
    p.eval("localStorage.clear()");
    let mut a = Asserts::default();
    p.click(".wlall");
    a.eq(p.text(".wlsel .wln"), "25개 선택 | 2,500자".to_owned(), "보이는 글을 모두 고른다");
    p.click(".wlsel .wlmv");
    p.wait_for("document.querySelector('dialog.wfind').open");
    p.click("dialog.wfind .wall .opt[data-dest='112']");
    p.click("dialog.wfind [type=submit]");
    p.wait_for("document.querySelector('dialog.wfind .said').textContent !== ''");
    a.ok(p.text("dialog.wfind .said").starts_with("25개를 한 번에 옮겨요"), "20개가 넘으면 한 번 더 묻는다");
    a.eq(sent.borrow().len(), 0, "묻는 동안에는 아무것도 나가지 않는다");
    p.click("dialog.wfind [type=submit]");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    let moved = ops(&sent, "ms-move")[0].clone();
    a.eq(moved["ids"].as_array().map(Vec::len), Some(25), "한 번 더 누르면 모두 한 번에 나간다");
    a.eq(json!([moved["ids"][0], moved["ids"][24], moved["parent"]]), json!([301, 325, 112]), "차례 순서 그대로다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "목록: 20개가 넘는 묶음 옮기기는 한 번 더 묻는다");
}

/// 카드 보기의 옮기기 단추도 같은 창을 쓴다. 차례에서 펴지 않은 곳도 찾아서 고른다. 자기와 그 아래, 지금 있는 곳은 못 고른다.
#[test]
fn cards_use_the_same_box() {
    let w = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write_list.rs");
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
    p.goto(TOP);
    p.wait_shown(".wcards .wcard");
    p.eval("localStorage.clear()");
    let mut a = Asserts::default();
    a.eq(
        p.eval("[...document.querySelectorAll('.seg a')].map(x => x.textContent).join()"),
        json!("카드,목록,이어 보기"),
        "카드 보기에 '목록' 단추가 있다",
    );
    a.eq(p.attr(".seg a:not(.on)", "href"), Some("/write/100?view=list".to_owned()), "'목록'은 원고 전체 표다");
    a.eq(p.count("dialog.wmove select"), 0, "예전 고르기 목록은 없다");
    p.click(".wcard[data-ms='120'] .wmv");
    p.wait_for("document.querySelector('dialog.wfind').open");
    a.eq(p.text("dialog.wfind h2"), "'자료' 옮기기".to_owned(), "무엇을 옮기는지 보인다");
    a.eq(dests(&mut p), json!("100x,110,111,112,120x,122x"), "지금 있는 곳(100), 자기(120)와 그 아래(122)는 못 고른다");
    a.eq(p.text("dialog.wfind [type=submit]"), "'초고' 안으로 옮기기".to_owned(), "고를 수 있는 첫 장이 골라져 있다");
    p.click("dialog.wfind [name=q]");
    p.type_text("없는 곳");
    a.ok(p.visible("dialog.wfind .wnone"), "맞는 곳이 없으면 알린다");
    a.ok(
        p.eval("document.querySelector('dialog.wfind [type=submit]').disabled").as_bool().unwrap_or(false),
        "고른 곳이 없으면 옮기지 못한다",
    );
    p.fill("dialog.wfind [name=q]", "항구");
    p.press("Enter");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 120, "parent": 111}), "찾아서 Enter 로 그 안에 넣는다");
    p.wait_for("!!document.querySelector('.wundo')");
    sent.borrow_mut().clear();
    p.click(".wundo button");
    p.until("되돌리기", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 120, "parent": 100}), "맨 뒤에 있던 글은 before 없이 돌아간다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "카드의 옮기기 단추도 찾아서 고르는 창을 쓴다");
}

/// 폰(390): 줄마다 두 줄, 칩은 가로로 밀고, 창은 아래에서 올라온다. 누르는 곳은 44px 이상이고 가로로 넘치지 않는다.
#[test]
fn list_fits_phone() {
    let w = Web::start(routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write_list.rs");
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
    p.goto(LIST);
    p.wait_shown(".wl .wlr");
    p.eval("localStorage.clear()");
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.ok(p.visible(".wlr[data-ms='201'] .meta") && !p.visible(".wlr[data-ms='201'] .sz"), "글자 수와 시점은 제목 아래 한 줄로 접힌다");
    a.eq(p.text(".wlr[data-ms='201'] .meta"), "4,812 / 5,000 | 해린 | 11/24".to_owned(), "접힌 줄");
    let heights = "[...document.querySelectorAll('.wlr .wlc, .wlchips .chip, .wlq')].map(e => e.getBoundingClientRect().height)";
    let hs: Vec<f64> = p.eval(heights).as_array().unwrap().iter().map(|h| h.as_f64().unwrap()).collect();
    a.ok(hs.iter().all(|h| *h >= 44.0), format!("고르는 칸, 칩, 찾기 칸은 44px 이상이다 {hs:?}"));
    a.eq(p.eval("getComputedStyle(document.querySelector('.wlchips')).flexWrap"), json!("nowrap"), "칩은 한 줄이고 가로로 민다");
    p.tap(".wlr[data-ms='205'] .wlc input");
    a.ok(p.visible(".wlsel"), "고르면 묶음 막대가 뜬다");
    a.ok(fits(&mut p), "묶음 막대가 떠도 넘치지 않는다");
    p.tap(".wlsel .wlmv");
    p.wait_for("document.querySelector('dialog.wfind').open");
    let d = p.rect("dialog.wfind");
    a.ok(d.x >= 0.0 && d.x + d.w <= 390.5 && d.y + d.h >= 759.0, format!("창이 화면 아래에 붙어 뜬다 {} {} {} {}", d.x, d.w, d.y, d.h));
    let sizes = "[...document.querySelectorAll('dialog.wfind .opt, dialog.wfind .row button, dialog.wfind [name=q]')].map(e => e.getBoundingClientRect().height)";
    let hs: Vec<f64> = p.eval(sizes).as_array().unwrap().iter().map(|h| h.as_f64().unwrap()).collect();
    a.ok(hs.iter().all(|h| *h >= 44.0), format!("옮길 곳과 단추는 44px 이상이다 {hs:?}"));
    p.tap("dialog.wfind .wall .opt[data-dest='111']");
    p.tap("dialog.wfind [type=submit]");
    p.until("ms-move", |_| !ops(&sent, "ms-move").is_empty());
    a.eq(ops(&sent, "ms-move")[0].clone(), json!({"op": "ms-move", "id": 205, "parent": 111}), "눌러서 고른 장 안으로 간다");
    p.wait_for("!!document.querySelector('.wundo')");
    let u = p.rect(".wundo");
    a.ok(u.x >= 0.0 && u.x + u.w <= 390.5, format!("되돌리기가 화면 안에 든다 {} {}", u.x, u.w));
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "좁은 화면: 목록, 묶음 막대, 옮기기 창");
}

/// 나무 읽기가 없는 API(064 전): 목록 단추가 없고 옮기기 창은 예전 고르기 목록이다. `view=list` 로 와도 카드 보기다.
#[test]
fn old_api_keeps_old_screen() {
    let w = Web::start(old_routes());
    let (code, body) = w.get("/write/100");
    assert_eq!(code, 200);
    let main = main_of(&body);
    hasnt(&main, "목록</a>");
    has(
        &main,
        r#"<dialog class="dlg wmove fields" aria-labelledby="wmove-t"><form><h2 id="wmove-t">옮기기</h2><label>옮길 곳<select name="parent">"#,
    );
    let (code, body) = w.get("/write/100?view=list");
    assert_eq!(code, 200);
    let main = main_of(&body);
    has(&main, r#"<ul class="wcards""#);
    hasnt(&main, "wlist");
    // 나무를 읽으면 목록과 새 창이다. 휴지통의 글과 못 읽는 보기 이름은 받지 않는다
    let w = Web::start(routes());
    let main = main_of(&w.get("/write/100?view=list").1);
    has(&main, r#"<section class="wlist" aria-label="목록"><h1>등대지기 <span class="m">글 5</span></h1>"#);
    has(&main, r#"<dialog class="dlg wmove fields wfind""#);
    // 휴지통의 글은 목록에는 없고 차례의 휴지통에만 한 번 나온다(나무를 읽으면 차례가 휴지통을 나무 전체에서 모은다)
    has(&main, r#"<span class="t">버린 화</span></a></li></ul><div class="wipe""#);
    assert_eq!(main.matches("버린 화").count(), 1, "{main}");
    assert_eq!(w.get("/write/100?view=table").0, 404);
}

/// 본문 검색에 쓰는 나무: 시트가 연결된 글이 있다. 121(해린)은 원고 안 시트, 901(통신실)은 자료집 시트, 999 는 이름을 모르는 시트다.
fn find_routes(word: &str, found: Value) -> Routes {
    let items: Vec<Value> = nodes()
        .into_iter()
        .map(|n| match n["id"].as_i64() {
            Some(201) => common::with(&n, json!({"cast": [121]})),
            Some(203) => common::with(&n, json!({"cast": [121], "setting": [901]})),
            Some(205) => common::with(&n, json!({"cast": [999]})),
            _ => n,
        })
        .collect();
    let sheet = |id: i64, title: &str, role: &str| json!({"id": id, "title": title, "version": 1, "role": role, "summary": "", "chars": 0, "linked": null});
    let library = json!({"id": 100, "book": {"id": 100, "title": "등대지기", "type": "원고"},
        "libraries": [{"id": 900, "title": "공용 자료", "version": 1, "link": 5, "books": [], "sheets": [sheet(901, "통신실", "place")]}],
        "local": [sheet(121, "해린", "character")]});
    old_routes()
        .set("/ms/tree?id=100", tree(items))
        .set("/ms/library?id=100", library)
        .set(format!("/ms/find?{}", engram_core::py::urlencode(&[("id", "100"), ("q", word), ("limit", "50")])), found)
}

fn found() -> Value {
    json!({"search": "keyword_only", "items": [
        {"id": 203, "title": "무전", "hits": 3, "text": "도윤은 젖은 무전기를 수건으로 감쌌다. <b>주파수</b>는 여전히 잡음뿐이었다. 무전기는 말이 없었다."},
        {"id": 205, "title": "빈 배", "hits": 2, "text": "갑판에 남은 것은 꺼진 무전기 하나와 풀린 밧줄이었다."},
        {"id": 111, "title": "1부 항구", "hits": 1, "text": "1부 머리말. 무전기."},
        {"id": 204, "title": "버린 화", "hits": 5, "text": "무전기 무전기"},
        {"id": 201, "title": "꺼진 등", "hits": 0, "text": "등대 불빛이 꺼졌다."}]})
}

/// 본문 검색: 찾기 칸에서 Enter 를 누르면 같은 표에 그 단어가 나온 글만 남고, 켜 둔 칩이 그대로 걸린다. 「목록으로」로 돌아온다.
/// 시트 칩(인물·장소)은 그 시트가 연결된 글만 남긴다.
#[test]
fn body_search_keeps_chips_and_marks_words() {
    let w = Web::start(find_routes("무전기", found()));
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write_list.rs");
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
    p.goto(LIST);
    p.wait_shown(".wl .wlr");

    // 시트 칩: 원고 안 시트와 자료집 시트의 이름이 나오고, 이름을 모르는 시트는 없다
    let mut a = Asserts::default();
    let chips = p.eval(
        "[...document.querySelectorAll('.wlchips .chip[data-f=cast], .wlchips .chip[data-f=setting]')].map(c => c.textContent).join()",
    );
    a.eq(chips, json!("해린2,통신실1"), "인물, 장소 칩과 연결된 글의 수");
    p.click(".chip[data-f='cast'][data-v='121']");
    a.eq(shown(&mut p), json!("201,203"), "그 인물이 연결된 글만 남는다");
    p.click(".chip[data-f='setting'][data-v='901']");
    a.eq(shown(&mut p), json!("203"), "인물과 장소는 그리고다");
    p.click(".chip[data-f='cast'][data-v='121']");
    p.click(".chip[data-f='setting'][data-v='901']");
    a.check(&mut c, "목록: 인물, 장소 칩으로 연결된 글만 보기");

    // 칩을 켠 채 본문 검색
    let mut a = Asserts::default();
    p.click(".chip[data-f='st'][data-v='수정']");
    p.click(".wlq");
    p.type_text("무전기");
    p.press("Enter");
    p.wait_for("!!document.querySelector('.wlist[data-body] .wlr .hit')");
    a.ok(p.eval("location.search").as_str().is_some_and(|s| s.contains("view=list") && s.contains("body=1")), "주소에 검색이 남는다");
    a.eq(p.eval("document.querySelector('.wlq').value"), json!("무전기"), "찾기 칸에 검색어가 남는다");
    a.eq(shown(&mut p), json!("203"), "켜 둔 칩이 그대로 걸린다");
    a.eq(p.attr(".chip[data-f='st'][data-v='수정']", "aria-pressed"), Some("true".to_owned()), "칩이 켜진 채다");
    a.eq(p.text(".wlfn"), "글 1 | 3곳".to_owned(), "보이는 글과 곳의 수");
    p.click(".chip[data-f='st'][data-v='수정']");
    a.eq(shown(&mut p), json!("111,201,203,205"), "찾은 글이 차례 순서로(본문이 있는 장도 줄로, 휴지통의 글은 없다)");
    a.eq(p.text(".wlfn"), "글 4 | 6곳".to_owned(), "칩을 끄면 수가 늘어난다");
    a.eq(
        p.eval("[...document.querySelectorAll('.wlr[data-ms=\"203\"] .hit mark')].map(m => m.textContent).join()"),
        json!("무전기,무전기"),
        "단어마다 표시한다",
    );
    a.ok(
        p.eval("document.querySelector('.wlr[data-ms=\"203\"] .hit').innerHTML").as_str().is_some_and(|h| h.contains("&lt;b&gt;주파수")),
        "본문의 태그는 글자로 나온다",
    );
    a.eq(p.text(".wlr[data-ms='203'] .hit .num"), "3곳".to_owned(), "글마다 나온 횟수");
    a.eq(p.count(".wlr[data-ms='201'] .hit .num"), 0, "뜻으로만 찾은 글에는 횟수가 없다");
    a.ok(
        p.text(".wlfound").contains("'무전기' 본문 검색") && p.text(".wlfound").contains("단어로만 검색했어요"),
        "머리 줄과 단어로만 찾았다는 알림",
    );
    a.eq(
        p.eval("[...document.querySelectorAll('.wlchips .chip[data-f=st]')].map(c => c.textContent).join()"),
        json!("구상1,초고1,수정1,없음1"),
        "칩의 수는 찾은 글만 센다",
    );
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    tick(&mut p, 203);
    tick(&mut p, 205);
    a.eq(p.text(".wlsel .wln"), "2개 선택 | 7,271자".to_owned(), "찾은 글을 그대로 고를 수 있다");
    p.click(".wlsel .wlx");
    a.check(&mut c, "본문 검색: 찾은 글만, 칩과 함께, 단어 표시");

    // 목록으로
    let mut a = Asserts::default();
    p.click("a.wlback");
    p.wait_for("!document.querySelector('.wlist[data-body]') && document.querySelectorAll('.wl .wlr').length === 5");
    a.eq(shown(&mut p), json!("201,202,203,205,121"), "모든 글이 돌아온다");
    a.eq(p.eval("document.querySelector('.wlq').value"), json!(""), "찾기 칸이 비워진다");
    a.eq(p.eval("location.search"), json!("?view=list"), "주소도 목록이다");
    // 찾은 글이 없을 때(가짜 API 는 모르는 말에 400 을 준다)
    p.click(".wlq");
    p.type_text("없는말");
    p.press("Enter");
    p.wait_for("!!document.querySelector('.wlist[data-body]')");
    a.eq(p.count(".wl .wlr"), 0, "찾은 글이 없다");
    a.ok(p.text(".wlist").contains("일치하는 글이 없어요"), "없다고 알린다");
    a.eq(p.text(".wlfn"), "글 0 | 0곳".to_owned(), "수는 0 이다");
    a.eq(sent.borrow().len(), 0, "검색은 아무것도 쓰지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "본문 검색: 목록으로 돌아오기, 빈 결과");
}

/// 좁은 화면의 본문 검색: 단어 주변 글이 줄 아래에 붙고 가로로 넘치지 않는다. 주소로 바로 열어도 같다.
#[test]
fn body_search_fits_phone() {
    let w = Web::start(find_routes("무전기", found()));
    let mut c = Checks::new("browser_write_list.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(&format!("{LIST}&{}&body=1", engram_core::py::urlencode(&[("q", "무전기")])));
    p.wait_shown(".wl .wlr .hit");
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.eq(shown(&mut p), json!("111,201,203,205"), "주소로 열어도 찾은 글만 나온다");
    let (row, hit) = (p.rect(".wlr[data-ms='203']"), p.rect(".wlr[data-ms='203'] .hit"));
    a.ok(
        hit.x >= row.x && hit.x + hit.w <= row.x + row.w + 0.5 && hit.h > 0.0,
        format!("단어 주변 글이 줄 안에 든다 {} {} {} {}", hit.x, hit.w, row.x, row.w),
    );
    let h = p.rect(".wlbar .wlgo").h;
    a.ok(h >= 44.0, format!("본문 검색 단추는 44px 이상이다 {h}"));
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "좁은 화면: 본문 검색");
}

/// 서버가 그리는 것: 검색은 목록 보기에서만, 검색어는 100자까지, 단어 앞뒤만 남긴다.
#[test]
fn body_search_page() {
    let long = "가".repeat(200) + "무전기" + &"나".repeat(200);
    let w =
        Web::start(find_routes("무전기", json!({"search": "ranked", "items": [{"id": 203, "title": "무전", "hits": 1, "text": long}]})));
    let q = engram_core::py::urlencode(&[("q", "무전기")]);
    let main = main_of(&w.get(&format!("/write/100?view=list&{q}&body=1")).1);
    has(&main, r#"<section class="wlist" aria-label="목록" data-body><h1>등대지기 <span class="m">글 5</span></h1>"#);
    has(
        &main,
        format!("<p class=\"hit\">...{}<mark>무전기</mark>{}... <span class=\"num\">1곳</span></p>", "가".repeat(40), "나".repeat(117)),
    );
    has(&main, r#"<span class="wlfn">글 1 | 1곳</span> <a class="wlback" href="/write/100?view=list">목록으로</a>"#);
    hasnt(&main, "단어로만");
    // body=1 이 없으면 그냥 목록이다(찾기 칸은 화면에서 거른다)
    let main = main_of(&w.get(&format!("/write/100?view=list&{q}")).1);
    hasnt(&main, "data-body");
    hasnt(&main, r#"class="hit""#);
    assert_eq!(w.get(&format!("/write/100?view=list&q={}&body=1", "a".repeat(101))).0, 404);
}

/// 목록의 움직임(2026-11-27): 칩으로 거르면 줄들이 한 번 옅게 다시 들어오고, 찾기 칸에 글자를 칠 때는 움직이지 않는다.
/// 줄을 고르면 바탕색이 이어서 바뀐다.
#[test]
fn chips_fade_the_rows_but_typing_does_not() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_write_list.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800).motion(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(LIST);
    p.wait_shown(".wl .wlr");
    let mut a = Asserts::default();
    let anim = "[document.body.dataset.wmove ?? null, getComputedStyle(document.querySelector('.wl')).animationName]";
    a.eq(p.eval(anim), json!([null, "none"]), "처음 뜰 때는 움직이지 않는다");
    p.fill(".wlq", "항구");
    a.eq(p.eval(anim), json!([null, "none"]), "글자를 칠 때는 움직이지 않는다");
    p.fill(".wlq", "");
    p.click(".chip[data-f='st'][data-v='초고']");
    a.eq(p.eval(anim), json!(["list", "fade"]), "칩으로 거르면 줄들이 옅게 다시 들어온다");
    a.eq(shown(&mut p), json!("201,202"), "거른 결과는 바로 반영된다(상태가 먼저)");
    p.wait_for("!document.body.dataset.wmove");
    a.eq(p.eval(anim), json!([null, "none"]), "끝나면 표시가 빠진다");
    let t = p.eval("(() => { const cs = getComputedStyle(document.querySelector('.wl .wlr')); return [cs.transitionProperty, cs.transitionDuration]; })()");
    a.eq(t, json!(["background-color", "0.12s"]), "줄을 고르면 바탕색이 이어서 바뀐다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "목록은 칩으로 거를 때만 옅게 바뀐다");
}

/// `/ms/find-exact` 의 한 줄.
fn exact_row(id: i64, title: &str, hits: i64, big: bool, spots: Value) -> Value {
    json!({"id": id, "title": title, "version": 3, "hits": hits, "chars": if big { 40_100 } else { 5000 }, "big": big, "spots": spots})
}

fn exact_path(word: &str, case: bool) -> String {
    let mut pairs = vec![("id", "100"), ("q", word)];
    if case {
        pairs.push(("case", "1"));
    }
    format!("/ms/find-exact?{}", engram_core::py::urlencode(&pairs))
}

/// 「해린」이 세 글에 나온다(205 는 4만 자를 넘는 글). 「가」는 60개 글에 나온다(더 보기).
fn exact_routes() -> Routes {
    let spot = |b: &str, h: &str, a: &str| json!({"before": b, "hit": h, "after": a});
    let found = json!({"find": "해린", "case": false, "notes": 3, "hits": 7, "items": [
        exact_row(201, "꺼진 등", 5, false, json!([spot("", "해린", "은 등대로 올라갔다.\n바람이 셌다. 그는"), spot("올라갔다.\n바람이 셌다. 그는 난간을 ", "해린", "의 손이"), spot("<b>", "해린", "&")])),
        exact_row(203, "무전", 1, false, json!([spot("도윤이 ", "해린", "을 불렀다.")])),
        exact_row(205, "빈 배", 1, true, json!([spot("", "해린", "")])),
    ]});
    let many: Vec<Value> = (1..=60).map(|n| exact_row(300 + n, &format!("장면 {n}"), 2, false, json!([spot("", "가", "나다")]))).collect();
    routes()
        .set(exact_path("해린", false), found.clone())
        .set(exact_path("해린", true), found)
        .set(exact_path("가", false), json!({"find": "가", "case": false, "notes": 60, "hits": 120, "items": many}))
}

fn exact_shown(p: &mut Page<'_>) -> Value {
    p.eval("[...document.querySelectorAll('.wlrs .wlrr')].filter(r => !r.hidden).map(r => r.dataset.ms).join()")
}

/// 찾아 바꾸기: 「바꾸기」로 두 칸을 펴고 찾으면 글마다 바뀌기 전·후가 나온다. 고른 글만 `ms-replace` 로 나가고, 끝나면 「되돌리기」가 `ms-unreplace` 로 돌린다.
#[test]
fn replace_previews_picks_swaps_and_undoes() {
    let w = Web::start(exact_routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write_list.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            let body = r.json();
            sent.borrow_mut().push(body.clone());
            match body["op"].as_str() {
                Some("ms-replace") => Answer::json(
                    200,
                    &json!({"ok": true, "find": "해린", "with": "지우", "hits": 5,
                            "done": [{"id": 201, "title": "꺼진 등", "hits": 5, "snapshot": 31, "version": 4}],
                            "skipped": [{"id": 203, "title": "무전", "reason": "changed"}]}),
                ),
                Some("ms-unreplace") => Answer::json(200, &json!({"ok": true, "done": [{"id": 201, "title": "꺼진 등"}], "skipped": []})),
                _ => Answer::json(200, &json!({"ok": true})),
            }
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(LIST);
    p.wait_shown(".wl .wlr");

    let mut a = Asserts::default();
    a.ok(!p.visible(".wlrep"), "바꾸기 칸은 처음에는 접혀 있다");
    p.click(".wlrt");
    p.wait_shown(".wlrep .wlrq");
    a.eq(p.attr(".wlrt", "aria-expanded"), Some("true".to_owned()), "단추가 펼친 것을 알린다");
    p.type_text("해린");
    p.click(".wlrw");
    p.type_text("지우");
    p.press("Enter");
    p.wait_shown(".wlrs .wlrr");
    let search = p.eval("decodeURIComponent(location.search)");
    a.eq(search, json!("?view=list&find=해린&to=지우"), "주소에 찾을 말과 바꿀 말이 남는다");
    a.eq(exact_shown(&mut p), json!("201,203,205"), "그 말이 나온 글이 차례 순서로 다 나온다");
    a.eq(p.count(".wl .wlr"), 0, "표는 결과로 바뀐다");
    a.eq(p.text(".wlrn"), "글 3 | 7곳".to_owned(), "글과 곳의 수");
    a.eq(
        p.eval("[...document.querySelectorAll('.wlrr[data-ms=\"201\"] .wlrx li')].map(l => l.textContent).join(' / ')"),
        json!("해린지우은 등대로 올라갔다. 바람이 셌다. 그는... / ...올라갔다. 바람이 셌다. 그는 난간을 해린지우의 손이 / <b>해린지우&"),
        "앞뒤 글과 함께 바뀌기 전, 후가 나온다(줄바꿈은 빈칸, 꺾쇠는 글자 그대로)",
    );
    a.eq(p.text(".wlrr[data-ms='201'] .wlrest"), "외 2곳".to_owned(), "보여 주지 않은 곳의 수");
    a.eq(p.count(".wlrr[data-ms='205'] input"), 0, "4만 자를 넘는 글은 고를 수 없다");
    a.ok(p.text(".wlrr[data-ms='205']").contains("4만 자가 넘는 글이라 바꾸지 않아요"), "까닭을 알린다");
    a.eq(p.text(".wlrdo"), "선택한 글 2개에서 6곳 바꾸기".to_owned(), "처음에는 바꿀 수 있는 글이 모두 골라져 있다");
    a.ok(p.visible(".wlrep") && p.eval("document.querySelector('.wlrq').value") == json!("해린"), "바꾸기 칸에 말이 남는다");
    p.click(".wlrr[data-ms='203'] .wlc input");
    a.eq(p.text(".wlrdo"), "선택한 글 1개에서 5곳 바꾸기".to_owned(), "끈 글은 뺀다");
    a.eq(sent.borrow().len(), 0, "찾기는 아무것도 쓰지 않는다");
    a.check(&mut c, "찾아 바꾸기: 미리 보기와 글 선택");

    let mut a = Asserts::default();
    p.click(".wlrdo");
    p.wait_shown(".wundo.wswap");
    a.eq(
        json!(*sent.borrow()),
        json!([{"op": "ms-replace", "id": 100, "find": "해린", "with": "지우", "rows": [[201, 3]]}]),
        "고른 글과 화면이 본 버전만 보낸다",
    );
    a.eq(p.text(".wundo.wswap span"), "글 1개에서 5곳을 바꿨어요 | 건너뜀: 그 사이 수정된 글 1개".to_owned(), "바꾼 수와 건너뛴 까닭");
    p.click(".wundo .wsundo");
    p.until("ms-unreplace", |_| !ops(&sent, "ms-unreplace").is_empty());
    a.eq(
        ops(&sent, "ms-unreplace"),
        vec![json!({"op": "ms-unreplace", "id": 100, "rows": [[31, 4]]})],
        "스냅샷과 바꾼 뒤 버전으로 되돌린다",
    );
    p.wait_for("document.querySelector('.wundo.wswap span')?.textContent === '되돌렸어요'");
    a.eq(p.count(".wundo .wsundo"), 0, "되돌리기 단추는 한 번만 쓴다");
    // 대소문자 구분을 켜고 다시 찾기
    p.click(".wlrep .wlrc input");
    p.click(".wlrep button[type=submit]");
    // 주소는 화면을 다시 읽기 전에 먼저 바뀐다. 다시 그린 결과(단추의 data-case)가 올 때까지 기다린다
    p.wait_for("location.search.includes('case=1') && !!document.querySelector('.wlrdo[data-case]')");
    a.ok(p.text(".wlfound").contains("대소문자 구분"), "머리 줄에 대소문자 구분이 나온다");
    a.ok(p.attr(".wlrdo", "data-case").is_some(), "바꿀 때도 같이 보낸다");
    // 목록으로
    p.click("a.wlback");
    p.wait_shown(".wl .wlr");
    a.ok(!p.visible(".wlrep"), "목록으로 돌아오면 바꾸기 칸이 접힌다");
    a.eq(p.eval("location.search"), json!("?view=list"), "주소도 목록이다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "찾아 바꾸기: 바꾸기와 되돌리기");
}

/// 결과가 50줄을 넘으면 접어 두고 「더 보기」로 편다. 접힌 줄은 바꾸지 않는다. 한 글자면 경고한다. 폰에서도 넘치지 않는다.
#[test]
fn replace_shows_fifty_rows_at_a_time_and_fits_phone() {
    let w = Web::start(exact_routes());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_write_list.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/write/100" => Answer::html(&w.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true, "done": [], "skipped": [], "hits": 0}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto(&format!("{LIST}&{}", engram_core::py::urlencode(&[("find", "가"), ("to", "나")])));
    p.wait_shown(".wlrs .wlrr");
    let mut a = Asserts::default();
    a.ok(fits(&mut p), "가로로 넘치지 않는다");
    a.eq(p.eval("document.querySelectorAll('.wlrs .wlrr:not([hidden])').length"), json!(50), "처음에는 50줄");
    a.ok(p.text(".wlfound").contains("한 글자라 다른 단어 안에서도 일치해요"), "한 글자면 경고한다");
    a.eq(p.text(".wlrdo"), "선택한 글 50개에서 100곳 바꾸기".to_owned(), "접힌 줄은 세지 않는다");
    a.eq(p.text(".wlrmore"), "더보기 10".to_owned(), "남은 줄 수");
    let h = (p.rect(".wlrdo").h, p.rect(".wlrmore").h, p.rect(".wlrt").h, p.rect(".wlrep button[type=submit]").h);
    a.ok(h.0 >= 44.0 && h.1 >= 44.0 && h.2 >= 44.0 && h.3 >= 44.0, format!("단추는 44px 이상이다 {h:?}"));
    p.eval("document.querySelector('.wlrmore').scrollIntoView({block: 'center'})");
    p.click(".wlrmore");
    a.eq(p.eval("document.querySelectorAll('.wlrs .wlrr:not([hidden])').length"), json!(60), "더보기로 나머지가 펴진다");
    a.ok(!p.visible(".wlrmore"), "다 폈으면 단추가 사라진다");
    a.eq(p.text(".wlrdo"), "선택한 글 60개에서 120곳 바꾸기".to_owned(), "편 줄까지 센다");
    a.ok(fits(&mut p), "펴도 가로로 넘치지 않는다");
    // 긴 목록에서도 아래에 붙은 바꾸기 단추가 아래 탭 줄에 가리지 않는다
    let (go, tabs) = (p.rect(".wlrdo"), p.rect(".tabs"));
    a.ok(go.y + go.h <= tabs.y, format!("바꾸기 단추가 탭 줄 위에 있다 {} {} {}", go.y, go.h, tabs.y));
    p.tap(".wlrdo");
    p.until("ms-replace", |_| !ops(&sent, "ms-replace").is_empty());
    a.eq(ops(&sent, "ms-replace")[0]["rows"].as_array().map(Vec::len), Some(60), "편 줄을 모두 보낸다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "찾아 바꾸기: 50줄씩 더보기, 좁은 화면");
}

/// 서버가 그리는 것: 정확히 찾기는 목록 보기에서만, 말은 100자까지. 바꿀 말이 없으면 찾기만 한다. 본문 검색은 50건이 차면 「더 보기」로 200건까지 받는다.
#[test]
fn replace_and_more_page() {
    let hit = |n: i64| json!({"id": 1000 + n, "title": format!("글 {n}"), "hits": 1, "text": "무전기"});
    let full = |n: i64| json!({"search": "ranked", "items": (0..n).map(hit).collect::<Vec<_>>()});
    let w = Web::start(
        exact_routes()
            .set(format!("/ms/find?{}", engram_core::py::urlencode(&[("id", "100"), ("q", "무전기"), ("limit", "50")])), full(50))
            .set(format!("/ms/find?{}", engram_core::py::urlencode(&[("id", "100"), ("q", "무전기"), ("limit", "200")])), full(200)),
    );
    let enc = |pairs: &[(&str, &str)]| engram_core::py::urlencode(pairs);
    let main = main_of(&w.get(&format!("/write/100?view=list&{}", enc(&[("find", "해린")]))).1);
    has(
        &main,
        r#"<b>'해린'</b> 정확히 검색 <span class="wlrn">글 3 | 7곳</span> <a class="wlback" href="/write/100?view=list">목록으로</a>"#,
    );
    has(&main, "<li><mark>해린</mark>은 등대로 올라갔다. 바람이 셌다. 그는...</li>");
    has(&main, "<li>&lt;b&gt;<mark>해린</mark>&amp;</li>");
    has(&main, "바꿀 말을 넣고 다시 찾으면 바꿀 수 있어요.");
    hasnt(&main, "wlrdo");
    hasnt(&main, r#"type="checkbox" checked"#);
    hasnt(&main, r#"class="wlrep fields" method="get" action="/write/100" aria-label="찾아 바꾸기" hidden"#);
    let main = main_of(&w.get(&format!("/write/100?view=list&{}", enc(&[("find", "해린"), ("to", "지우"), ("case", "1")]))).1);
    has(
        &main,
        r#"<button type="button" class="wlrdo pri" data-find="해린" data-with="지우" data-case>선택한 글 2개에서 6곳 바꾸기</button>"#,
    );
    has(&main, r#" | 대소문자 구분 <a class="wlback""#);
    has(&main, r#"name="case" value="1" checked>"#);
    // 가짜 API 가 모르는 말(400)은 찾은 글이 없는 것으로 그린다
    let main = main_of(&w.get(&format!("/write/100?view=list&{}", enc(&[("find", "없는말"), ("to", "x")]))).1);
    has(&main, "일치하는 글이 없어요");
    hasnt(&main, "wlrdo");
    // 그냥 목록에는 접힌 바꾸기 칸과 단추가 있다
    let main = main_of(&w.get("/write/100?view=list").1);
    has(&main, r#"<button type="button" class="wlrt" aria-expanded="false">바꾸기</button>"#);
    has(&main, r#"aria-label="찾아 바꾸기" hidden>"#);
    for bad in [
        format!("/write/100?{}", enc(&[("find", "해린")])),
        format!("/write/100?view=list&find={}", "a".repeat(101)),
        format!("/write/100?view=list&find=a&to={}", "a".repeat(101)),
        "/write/100?view=list&to=a".to_owned(),
        "/write/100?view=list&case=1".to_owned(),
        "/write/100?view=list&find=a&case=2".to_owned(),
        "/write/100?view=list&more=1".to_owned(),
    ] {
        assert_eq!(w.get(&bad).0, 404, "{bad}");
    }
    // 본문 검색의 더 보기
    let q = enc(&[("q", "무전기")]);
    let main = main_of(&w.get(&format!("/write/100?view=list&{q}&body=1")).1);
    has(&main, format!(r#" | <a class="wlmore" href="/write/100?view=list&amp;q={}&amp;body=1&amp;more=1">더보기</a>"#, &q[2..]));
    hasnt(&main, "결과가 더 있을 수 있어요");
    let main = main_of(&w.get(&format!("/write/100?view=list&{q}&body=1&more=1")).1);
    has(&main, "200건까지만 보여요. 전부 보려면 '바꾸기'에서 정확히 찾아 주세요");
    hasnt(&main, "wlmore");
}

/// 목록 보기의 찾기 칸·「진행 바꾸기」 드롭다운·바꾸기 칸도 공용 모양이다(2026-12-01, `browser_write.rs` 의 `fields_follow_the_shared_look`).
#[test]
fn list_fields_follow_the_shared_look() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_write_list.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1280, 900), "pc"), (View::new(1024, 1366).phone(), "ipad"), (View::new(390, 844).phone(), "phone")] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/write/100" => Answer::html(&w.body(r.path()), ""),
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto(LIST);
        p.wait_shown(".wl .wlr");
        // 글을 하나 고르면 아래 「선택한 글」 막대(옮기기·진행 바꾸기)가 나온다. 「바꾸기」를 누르면 바꾸기 칸이 열린다
        p.eval("document.querySelector('.wl .wlr .wlc input').click()");
        p.wait_shown(".wlsel select");
        p.click(".wlrt");
        p.wait_shown(".wlrep input[type=text]");
        if let Ok(dir) = std::env::var("WRITE_LOOK_SHOTS") {
            use base64::Engine;
            let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
            let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
            std::fs::write(format!("{dir}/{at}-list.png"), png).unwrap();
        }
        let got = p.eval(common::FIELDS_LOOK);
        let mut a = Asserts::default();
        a.eq(got["bad"].clone(), json!([]), format!("{at} 목록: 공용 칸, 단추 모양과 다르다"));
        a.check(&mut c, format!("{at} 목록: 칸, 드롭다운, 주 단추가 공용 모양 ({}칸)", got["n"]));
    }
}
