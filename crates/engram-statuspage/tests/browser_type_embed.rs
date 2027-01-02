//! 노트 본문에 끼운 틀 항목 표(`> [!type] 틀 이름`, 2026-12-15). 노트를 열면 그 자리에 틀 항목이 표로 나오고, 칸을 고치면
//! 틀 항목 표와 같은 길(`/edit` 의 cell)로 그 항목만 고친다. 노트 본문은 보내지 않고 쓰는 칸도 열리지 않는다.
//! 폭 1280 에서는 표, 390 에서는 줄마다 카드이고 어느 쪽도 가로로 넘치지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

const BODY: &str = "# 책장\n\n요즘 읽는 책이에요.\n\n> [!type] 독서\n> 칸: 상태, 쪽, 갈래\n> 정렬: 쪽 내림\n\n끝 문단";

/// `EMBED_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("EMBED_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 화면 안에 보이는지: 쪽이 가로로 넘치지 않고, 표의 모든 줄의 제목과 칸 입력이 좌우로 뷰포트 안에 있다.
const LOOK: &str = r#"(() => {
  const box = document.querySelector('.val.md .bx-type'), t = box.querySelector('table.ttable');
  const boxes = [...t.querySelectorAll('tbody a, tbody input, tbody select')].map(x => x.getBoundingClientRect());
  return {page: document.documentElement.scrollWidth, w: innerWidth,
          inside: boxes.every(r => r.width > 0 && r.left >= 0 && r.right <= innerWidth),
          out: [...document.querySelectorAll('main *')].filter(x => { const r = x.getBoundingClientRect(); return r.width > 0 && (r.right > innerWidth + 1 || r.left < -1) && !x.closest('.scroll'); }).length,
          low: Math.min(...[...t.querySelectorAll('tbody input, tbody select')].map(x => Math.round(x.getBoundingClientRect().height))),
          head: getComputedStyle(t.querySelector('thead')).display,
          label: getComputedStyle(t.querySelector('tbody td:nth-child(2)'), '::before').content,
          count: box.querySelector('.co-t').textContent, link: box.querySelector('.co-t a').getAttribute('href')};
})()"#;

fn data() -> Value {
    json!({"type": {"name": "독서", "kind": "note", "version": 1, "props": [
              {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"]},
              {"name": "쪽", "format": "number"},
              {"name": "읽은 날", "format": "date"},
              {"name": "갈래", "format": "multiselect"}]},
           "total": 3, "items": [
              {"id": 11, "kind": "note", "title": "달까지 가자", "status": "active", "version": 4, "props": {"state": "읽는 중", "쪽": 120, "갈래": ["소설", "한국"]}},
              {"id": 12, "kind": "note", "title": "사피엔스: 유인원에서 사이보그까지 인간 역사의 대담하고 위대한 질문", "status": "active", "version": 2, "props": {"state": "다 읽음", "쪽": 636, "읽은 날": "2026-12-01"}},
              {"id": 13, "kind": "note", "title": "아직 안 읽은 책", "status": "active", "version": 1, "props": {}}]})
}

#[test]
fn type_table_in_a_note_shows_and_saves_cells() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": BODY}));
    let html = Web::start(
        board().set("/item?id=42", note).set("/links?id=42", no_links()).set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", data()),
    )
    .body("/item/42");
    let mut c = Checks::new("browser_type_embed.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/edit" if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got.clone());
                if got["value"] == "쪽수 아님" {
                    Answer::json(409, &json!({"error": "invalid_props"}))
                } else {
                    Answer::json(200, &json!({"ok": true, "item": {"id": got["id"], "version": got["version"].as_i64().unwrap_or(0) + 1}}))
                }
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.goto("https://engram.test/item/42");
        p.wait_shown(".val.md table.ttable tbody tr");
        let mut a = Asserts::default();
        let ids = "[...document.querySelectorAll('.val.md table.ttable tbody tr')].map(r => +r.dataset.id)";
        a.eq(p.eval(ids), json!([12, 11, 13]), format!("{at}: 줄은 틀 항목, 쪽 큰 것부터, 빈 값은 뒤"));
        let look = p.eval(LOOK);
        a.ok(look["page"].as_i64() <= look["w"].as_i64(), format!("{at}: 쪽이 가로로 넘치지 않는다 {} <= {}", look["page"], look["w"]));
        a.eq(look["out"].clone(), json!(0), format!("{at}: 화면 밖으로 밀린 요소 없음"));
        a.eq(look["count"].clone(), json!("독서 3"), format!("{at}: 틀 이름과 줄 수"));
        a.eq(
            look["link"].clone(),
            json!("/types/items?type=%EB%8F%85%EC%84%9C&sort=%EC%AA%BD&desc=1"),
            format!("{at}: 이름은 표 전체로 간다"),
        );
        if phone {
            a.eq(look["inside"].clone(), json!(true), format!("{at}: 줄마다 제목과 칸이 화면 안"));
            a.eq(look["head"].clone(), json!("none"), format!("{at}: 폰에서는 머리 줄 대신"));
            a.eq(look["label"].clone(), json!("\"상태\""), format!("{at}: 칸마다 이름이 붙는다"));
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {}", look["low"]));
        } else {
            a.eq(look["head"].clone(), json!("table-header-group"), format!("{at}: 넓은 화면은 표"));
        }
        shot(&mut p, &format!("embed-{at}"));

        // 칸을 고치면 그 항목만 고친다(cell). 노트 본문 폼은 보내지 않고 쓰는 칸도 열리지 않는다
        p.fill("tr[data-id='11'] input[data-n='쪽']", "250");
        p.press("Enter");
        p.wait_for("document.querySelector(\"tr[data-id='11']\").dataset.version === '5'");
        a.eq(p.text(".bx-type .tview .said"), "저장했어요.".to_owned(), format!("{at}: 표 안에서 저장했다고 알린다"));
        p.eval("(() => { const s = document.querySelector(\"tr[data-id='11'] select[data-n=state]\"); s.value = '다 읽음'; s.dispatchEvent(new Event('change', {bubbles: true})); })()");
        p.wait_for("document.querySelector(\"tr[data-id='11']\").dataset.version === '6'");
        p.fill("tr[data-id='12'] input[data-n='쪽']", "쪽수 아님");
        p.press("Enter");
        p.wait_for("/넣을 수 없는 값/.test(document.querySelector('.bx-type .tview .said').textContent)");
        // 칸에서 나가도(focusout) 본문 폼이 저장하러 가지 않는다
        p.eval("document.activeElement.blur()");
        p.idle(200);
        a.eq(
            json!(*sent.borrow()),
            json!([
                {"op": "cell", "id": 11, "version": 4, "name": "쪽", "value": 250},
                {"op": "cell", "id": 11, "version": 5, "name": "state", "value": "다 읽음"},
                {"op": "cell", "id": 12, "version": 2, "name": "쪽", "value": "쪽수 아님"}
            ]),
            format!("{at}: 보낸 것은 칸 고치기뿐"),
        );
        a.eq(p.eval("document.querySelector('.val.md').hidden"), json!(false), format!("{at}: 표를 만져도 본문 쓰는 칸은 안 열린다"));
        shot(&mut p, &format!("embed-{at}-refused"));
        // 표 밖의 글을 누르면 평소처럼 쓰는 칸이 열리고, 원문에는 자리 글만 있다
        p.eval("document.querySelector('.val.md > p:last-of-type').click()");
        p.wait_for("document.querySelector('.val.md').hidden === true");
        a.eq(
            p.eval("document.querySelector('textarea[name=body]').value"),
            json!(BODY),
            format!("{at}: 본문에 남는 것은 틀 이름과 고른 것뿐"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 노트 안 틀 표"));
    }
}

const VIEWS: &str = "# 책장\n\n> [!type] 독서\n> 보기: 보드\n> 묶음: 상태\n\n가운데 문단\n\n> [!type] 독서\n> 보기: 카드\n> 칸: 상태, 쪽\n\n> [!type] 독서\n> 보기: 달력\n> 날짜: 읽은 날\n\n끝 문단";

/// `보기:` 줄(2026-12-15): 노트 안의 틀 표를 보드·카드·달력으로 본다. 보드 카드의 고르기를 바꾸면 그 항목만 고치고 화면을 다시 읽는다.
#[test]
fn type_views_in_a_note_fit_and_move_cards() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": VIEWS}));
    let html = Web::start(
        board().set("/item?id=42", note).set("/links?id=42", no_links()).set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", data()),
    )
    .body("/item/42");
    let mut c = Checks::new("browser_type_embed.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 12, "version": 3}}))
            }
            _ => Answer::Abort,
        });
        p.goto("https://engram.test/item/42");
        p.wait_shown(".val.md .tboard li");
        let mut a = Asserts::default();
        let look = p.eval(
            r#"(() => {
  const boxes = sel => [...document.querySelectorAll(sel)].map(x => x.getBoundingClientRect()).filter(r => r.width > 0);
  return {page: document.documentElement.scrollWidth, w: innerWidth,
          out: [...document.querySelectorAll('main *')].filter(x => { const r = x.getBoundingClientRect(); return r.width > 0 && (r.right > innerWidth + 1 || r.left < -1) && !x.closest('.scroll'); }).length,
          lanes: [...document.querySelectorAll('.val.md .tboard .bx-lane')].map(l => [l.querySelector('.co-t').textContent, l.querySelectorAll('li').length]),
          cards: [...document.querySelectorAll('.val.md .tcards li')].map(l => l.textContent),
          days: boxes('.val.md .tday').length, bar: document.querySelectorAll('.val.md .calbar a, .val.md .tby').length,
          low: Math.min(...boxes('.val.md .tboard select').map(r => Math.round(r.height))),
          links: [...document.querySelectorAll('.val.md .bx-type > .co-t a')].map(x => x.getAttribute('href'))};
})()"#,
        );
        a.ok(look["page"].as_i64() <= look["w"].as_i64(), format!("{at}: 쪽이 가로로 넘치지 않는다 {} <= {}", look["page"], look["w"]));
        a.eq(look["out"].clone(), json!(0), format!("{at}: 화면 밖으로 밀린 요소 없음"));
        a.eq(look["lanes"].clone(), json!([["읽는 중 1", 1], ["다 읽음 1", 1], ["없음 1", 1]]), format!("{at}: 보드 줄기"));
        a.eq(look["cards"][0].clone(), json!("달까지 가자상태 읽는 중쪽 120"), format!("{at}: 카드는 고른 칸만"));
        a.eq(look["bar"].clone(), json!(0), format!("{at}: 달 넘기기와 칸 고르기 단추는 없다"));
        if phone {
            a.ok(look["days"].as_i64().unwrap_or(99) <= 1, format!("{at}: 폰 달력은 항목 있는 날만 {}", look["days"]));
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {}", look["low"]));
        } else {
            a.eq(look["days"].clone(), json!(42), format!("{at}: 달력은 42칸"));
        }
        a.eq(
            look["links"].clone(),
            json!([
                "/types/items?type=%EB%8F%85%EC%84%9C&view=board&by=state",
                "/types/items?type=%EB%8F%85%EC%84%9C&view=cards",
                "/types/items?type=%EB%8F%85%EC%84%9C&view=cal&by=%EC%9D%BD%EC%9D%80+%EB%82%A0"
            ]),
            format!("{at}: 이름은 같은 보기의 전체 화면으로 간다"),
        );
        shot(&mut p, &format!("views-{at}"));
        p.eval("document.querySelector('.val.md .tcal').scrollIntoView({block: 'center'})");
        shot(&mut p, &format!("views-{at}-cal"));
        // 카드 바탕을 눌러도 본문 쓰는 칸은 안 열린다. 고르기를 바꾸면 그 항목만 고치고(cell) 화면을 다시 읽는다
        p.eval("document.querySelector('.val.md .tboard li').click()");
        p.idle(100);
        a.eq(p.eval("document.querySelector('.val.md').hidden"), json!(false), format!("{at}: 보드를 눌러도 쓰는 칸은 안 열린다"));
        p.eval("(() => { window.before = 1; const s = document.querySelector(\"li[data-id='12'] select[data-n=state]\"); s.value = '읽는 중'; s.dispatchEvent(new Event('change', {bubbles: true})); })()");
        p.wait_for("window.before === undefined && !!document.querySelector('.val.md .tboard li')");
        a.eq(
            json!(*sent.borrow()),
            json!([{"op": "cell", "id": 12, "version": 2, "name": "state", "value": "읽는 중"}]),
            format!("{at}: 보낸 것은 칸 고치기뿐"),
        );
        // 끌어 옮기기(2026-12-15): 노트 안 보드도 넓은 화면에서는 카드를 끌어 줄기에 놓는다. 보내는 것은 같은 cell 이고 본문 쓰는 칸은 안 열린다
        if !phone {
            sent.borrow_mut().clear();
            p.wait_animations(); // 다시 읽은 쪽이 바뀌는 동안에는 누른 것이 카드에 닿지 않는다
            p.eval("document.querySelector('.val.md .tboard').scrollIntoView({block: 'center'})");
            let (from, to) = (p.rect(".val.md li[data-id='11'] span").center(), p.rect(".val.md .bx-lane[data-v='다 읽음']").center());
            p.mouse_move(from.0, from.1, 1);
            p.mouse_down();
            p.mouse_move(from.0 + 30.0, from.1 + 10.0, 4);
            p.mouse_move(to.0, to.1, 8);
            p.wait_for("document.querySelector(\".val.md .bx-lane[data-v='다 읽음']\").classList.contains('over')");
            shot(&mut p, &format!("views-{at}-drag"));
            p.eval("window.before = 1");
            p.mouse_up();
            p.wait_for("window.before === undefined && !!document.querySelector('.val.md .tboard li')");
            a.eq(
                json!(*sent.borrow()),
                json!([{"op": "cell", "id": 11, "version": 4, "name": "state", "value": "다 읽음"}]),
                format!("{at}: 끌어 놓으면 그 줄기 값으로 cell"),
            );
            a.eq(p.eval("document.querySelector('.val.md').hidden"), json!(false), format!("{at}: 끌어도 쓰는 칸은 안 열린다"));
        }
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 노트 안 틀 보기"));
    }
}

const ADD: &str = "# 책장\n\n> [!type] 독서\n> 칸: 쪽, 갈래\n\n끝 문단";

/// 노트 안 틀 표의 「+ 새 항목」 줄(2026-12-15): 엔터를 치면 그 틀의 항목을 만든다(`/edit` 의 tnew). 본문에 적은 칸만 보이므로
/// 안 보이는 꼭 채울 칸(상태)은 제목 옆에서 묻는다. 노트 본문 폼은 보내지 않고 쓰는 칸도 열리지 않는다.
#[test]
fn type_table_in_a_note_adds_an_item() {
    let mut frame = data();
    frame["type"]["props"][0]["required"] = json!(true);
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": ADD}));
    let html = Web::start(
        board().set("/item?id=42", note).set("/links?id=42", no_links()).set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", frame),
    )
    .body("/item/42");
    let mut c = Checks::new("browser_type_embed.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 99, "version": 1}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.goto("https://engram.test/item/42");
        p.wait_shown(".val.md table.ttable tfoot tr.tnew input[data-new=title]");
        let mut a = Asserts::default();
        let seen = p.eval(
            r#"(() => { const boxes = [...document.querySelectorAll('.val.md tr.tnew input, .val.md tr.tnew select, .val.md tr.tnew button')].map(x => x.getBoundingClientRect());
  return {page: document.documentElement.scrollWidth - innerWidth, n: boxes.length,
          out: [...document.querySelectorAll('main *')].filter(x => { const r = x.getBoundingClientRect(); return r.width > 0 && (r.right > innerWidth + 1 || r.left < -1) && !x.closest('.scroll'); }).length,
          inside: boxes.every(r => r.width > 0 && r.left >= 0 && r.right <= innerWidth), low: Math.min(...boxes.map(r => Math.round(r.height))),
          asks: [...document.querySelectorAll('.val.md tr.tnew label')].map(x => x.textContent.trim().split(' ')[0])}; })()"#,
        );
        a.ok(seen["page"].as_i64().unwrap_or(1) <= 0, format!("{at}: 쪽이 가로로 넘치지 않는다 {}", seen["page"]));
        a.eq(seen["out"].clone(), json!(0), format!("{at}: 화면 밖으로 밀린 요소 없음"));
        a.eq(seen["asks"].clone(), json!(["상태"]), format!("{at}: 안 보이는 꼭 채울 칸만 따로 묻는다"));
        a.eq(seen["n"].clone(), json!(5), format!("{at}: 제목, 상태, 단추, 쪽, 갈래"));
        if phone {
            a.eq(seen["inside"].clone(), json!(true), format!("{at}: 더하는 줄이 화면 폭 안"));
            a.ok(seen["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {}", seen["low"]));
        }
        p.eval("document.querySelector('.val.md tr.tnew').scrollIntoView({block: 'center'})");
        p.eval(r#"(() => { const s = document.querySelector('.val.md tr.tnew select[data-n=state]'); s.value = '읽는 중'; s.dispatchEvent(new Event('change', {bubbles: true})); window.before = 1; })()"#);
        p.fill(".val.md tr.tnew [data-n='쪽']", "300");
        p.fill(".val.md tr.tnew [data-new=title]", "새로 산 책");
        shot(&mut p, &format!("embed-add-{at}"));
        p.press("Enter");
        p.wait_for("window.before === undefined && /'새로 산 책' 항목을 추가했어요/.test(document.querySelector('.bx-type .tview .said')?.textContent || '')");
        let mut rest = sent.borrow().first().cloned().unwrap_or(json!({}));
        rest.as_object_mut().map(|o| o.remove("request_id"));
        a.eq(
            (rest, sent.borrow().len()),
            (json!({"op": "tnew", "type": "독서", "kind": "note", "title": "새로 산 책", "props": {"state": "읽는 중", "쪽": 300}}), 1),
            format!("{at}: 보낸 것은 새 항목 하나(본문 폼과 칸 고치기는 안 간다)"),
        );
        a.eq(p.eval("document.querySelector('.val.md').hidden"), json!(false), format!("{at}: 본문 쓰는 칸은 안 열린다"));
        shot(&mut p, &format!("embed-add-{at}-done"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 노트 안 틀 표의 새 항목 줄"));
    }
}

const SORT: &str = "# 책장\n\n> [!type] 독서\n> 칸: 상태, 쪽\n> 줄: 2\n\n끝 문단";

/// 머리 칸을 누르면 그 칸으로 다시 놓는다(2026-12-15). 화면에서만이라 아무것도 보내지 않고 본문의 자리 글도 그대로다.
/// 「줄:」 에 잘린 줄까지 같이 재고, 숫자 칸은 숫자로, 빈 값은 어느 쪽이든 뒤다. 폰(390)은 머리 줄이 없어 받은 차례 그대로다.
#[test]
fn type_table_in_a_note_sorts_by_a_head_cell() {
    let mut d = data();
    d["total"] = json!(4);
    d["items"][2]["props"] = json!({"쪽": 9});
    d["items"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": 14, "kind": "note", "title": "가장 먼저 올 책", "status": "active", "version": 1, "props": {}}));
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": SORT}));
    let html = Web::start(
        board().set("/item?id=42", note).set("/links?id=42", no_links()).set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", d),
    )
    .body("/item/42");
    let mut c = Checks::new("browser_type_embed.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.goto("https://engram.test/item/42");
        p.wait_shown(".val.md table.ttable tbody tr");
        let mut a = Asserts::default();
        // 보이는 줄(눈에 보이는 것만)과 머리 칸 표시, 넘침
        let seen = r#"(() => {
  const t = document.querySelector('.val.md table.ttable');
  return {ids: [...t.querySelectorAll('tbody tr')].filter(r => r.getBoundingClientRect().height > 0).map(r => +r.dataset.id),
          rows: t.querySelectorAll('tbody tr').length,
          marks: [...t.querySelectorAll('thead th')].map(h => h.getAttribute('aria-sort') || ''),
          page: document.documentElement.scrollWidth, w: innerWidth,
          out: [...document.querySelectorAll('main *')].filter(x => { const r = x.getBoundingClientRect(); return r.width > 0 && (r.right > innerWidth + 1 || r.left < -1) && !x.closest('.scroll'); }).length};
})()"#;
        let fits = |p: &mut Page<'_>, a: &mut Asserts, ids: Value, marks: Value, what: &str| {
            let v = p.eval(seen);
            a.eq(v["ids"].clone(), ids, format!("{at}: {what}"));
            a.eq(v["marks"].clone(), marks, format!("{at}: {what}: 머리 칸 표시"));
            a.eq(v["rows"].clone(), json!(4), format!("{at}: {what}: 잘린 줄도 숨겨서 와 있다"));
            a.ok(v["page"].as_i64() <= v["w"].as_i64(), format!("{at}: {what}: 쪽이 가로로 넘치지 않는다 {} <= {}", v["page"], v["w"]));
            a.eq(v["out"].clone(), json!(0), format!("{at}: {what}: 화면 밖으로 밀린 요소 없음"));
        };
        fits(&mut p, &mut a, json!([11, 12]), json!(["", "", ""]), "받은 차례로 두 줄");
        if phone {
            a.eq(
                p.eval("getComputedStyle(document.querySelector('.val.md table.ttable thead')).display"),
                json!("none"),
                format!("{at}: 폰에는 누를 머리 줄이 없다"),
            );
        } else {
            p.click(".val.md table.ttable thead th:nth-child(3)");
            fits(&mut p, &mut a, json!([13, 11]), json!(["", "", "ascending"]), "쪽 작은 것부터(9, 120). 글자 차례가 아니다");
            a.eq(
                p.eval("getComputedStyle(document.querySelector('.val.md th[aria-sort=ascending]'), '::after').content"),
                json!("\" ▲\""),
                format!("{at}: 정렬한 칸에 세모"),
            );
            shot(&mut p, &format!("sort-{at}"));
            p.click(".val.md table.ttable thead th:nth-child(3)");
            fits(&mut p, &mut a, json!([12, 11]), json!(["", "", "descending"]), "다시 누르면 큰 것부터. 빈 값은 그래도 뒤");
            p.click(".val.md table.ttable thead th:nth-child(1)");
            fits(&mut p, &mut a, json!([14, 11]), json!(["ascending", "", ""]), "제목 가나다. 잘려 있던 줄이 올라온다");
            p.click(".val.md table.ttable thead th:nth-child(2)");
            fits(&mut p, &mut a, json!([12, 11]), json!(["", "ascending", ""]), "고르기 칸은 고른 글자 차례");
            // 자판: 탭이 닿고 엔터로 누른다
            p.eval("document.dispatchEvent(new KeyboardEvent('keydown', {key: 'Tab', bubbles: true}))");
            p.focus(".val.md table.ttable thead th:nth-child(1)");
            p.press("Enter");
            fits(&mut p, &mut a, json!([14, 11]), json!(["ascending", "", ""]), "자판으로도 누른다");
            a.eq(
                p.eval("document.querySelector('.val.md').hidden"),
                json!(false),
                format!("{at}: 머리 칸을 눌러도 본문 쓰는 칸은 안 열린다"),
            );
        }
        p.idle(200);
        a.eq(json!(*sent.borrow()), json!([]), format!("{at}: 아무것도 보내지 않는다"));
        p.eval("document.querySelector('.val.md > p:last-of-type').click()");
        p.wait_for("document.querySelector('.val.md').hidden === true");
        a.eq(p.eval("document.querySelector('textarea[name=body]').value"), json!(SORT), format!("{at}: 본문의 자리 글은 그대로"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 노트 안 틀 표 머리 칸 정렬"));
    }
}
