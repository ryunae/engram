//! 틀 항목 표(/types/items, 2026-12-14). 줄은 항목, 칸은 틀의 속성이다. 칸을 고치면 그 줄의 판 번호로 `/edit` 의 cell 을 보내고,
//! 틀 값 검사에 걸리면 그 말을 보인다. 폭 1280 에서는 표, 390 에서는 줄마다 카드이고 어느 쪽도 가로로 넘치지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Reply, Req, View};
use engram_testkit::{Checks, Value, json};

/// `TABLE_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("TABLE_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 화면 안에 보이는지: 표가 뷰포트 폭을 넘지 않고, 첫 줄의 칸 입력들이 모두 뷰포트 안에 있다.
const LOOK: &str = r#"(() => {
  const t = document.querySelector('table.ttable'), row = t.querySelector('tbody tr');
  const boxes = [...row.querySelectorAll('a, input, select')].map(x => x.getBoundingClientRect());
  return {wide: document.documentElement.scrollWidth <= innerWidth,
          inside: boxes.every(r => r.width > 0 && r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight),
          low: Math.min(...boxes.slice(1).map(r => Math.round(r.height))),
          said: getComputedStyle(document.querySelector('.tview .said')).position,
          head: getComputedStyle(t.querySelector('thead')).display,
          label: getComputedStyle(row.querySelector('td:nth-child(2)'), '::before').content};
})()"#;

fn data() -> Value {
    json!({"type": {"name": "독서", "kind": "note", "version": 1, "props": [
              {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"]},
              {"name": "쪽", "format": "number"},
              {"name": "읽은 날", "format": "date"},
              {"name": "갈래", "format": "multiselect"}]},
           "total": 3, "items": [
              {"id": 11, "kind": "note", "title": "달까지 가자", "status": "active", "version": 4, "cover": 9, "props": {"state": "읽는 중", "쪽": 120, "갈래": ["소설", "한국"]}},
              {"id": 12, "kind": "note", "title": "사피엔스", "status": "active", "version": 2, "props": {"state": "다 읽음", "쪽": 636, "읽은 날": "2026-12-01"}},
              {"id": 13, "kind": "note", "title": "아직 안 읽은 책", "status": "active", "version": 1, "props": {}}]})
}

#[test]
fn type_table_sorts_filters_and_saves_cells() {
    let web = Web::start(
        board()
            .set("/types", json!([{"name": "독서", "kind": "note", "props": []}, {"name": "영화", "kind": "note", "props": []}]))
            .set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", data()),
    );
    let plain = web.body("/types/items?type=%EB%8F%85%EC%84%9C");
    let by_pages = web.body("/types/items?type=%EB%8F%85%EC%84%9C&sort=%EC%AA%BD&desc=1");
    let found = web.body("/types/items?type=%EB%8F%85%EC%84%9C&q=%EC%82%AC%ED%94%BC");
    let mut c = Checks::new("browser_type_table.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match (r.pathname(), r.search()) {
            ("/types/items", s) if s.contains("sort=") => Answer::html(&by_pages, ""),
            ("/types/items", s) if s.contains("q=") => Answer::html(&found, ""),
            ("/types/items", _) => Answer::html(&plain, ""),
            ("/edit", _) if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got.clone());
                if got["value"] == "쪽수 아님" {
                    Answer::json(409, &json!({"error": "invalid_props"}))
                } else {
                    Answer::json(200, &json!({"ok": true, "item": {"id": got["id"], "version": got["version"].as_i64().unwrap_or(0) + 1}}))
                }
            }
            _ => Answer::Abort,
        });
        let ids = "[...document.querySelectorAll('table.ttable tbody tr')].map(r => +r.dataset.id)";
        p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C");
        p.wait_shown("table.ttable tbody tr");
        let mut a = Asserts::default();
        a.eq(p.eval(ids), json!([11, 12, 13]), format!("{at}: 줄은 항목"));
        a.eq(p.text(".head h1"), "독서".to_owned(), format!("{at}: 제목은 틀 이름"));
        let look = p.eval(LOOK);
        a.eq(look["wide"].clone(), json!(true), format!("{at}: 가로로 넘치지 않는다"));
        a.eq(look["inside"].clone(), json!(true), format!("{at}: 첫 줄의 제목과 칸이 모두 화면 안에 보인다"));
        a.eq(look["said"].clone(), json!("sticky"), format!("{at}: 저장·거절 알림은 아래 줄을 고칠 때도 화면 위에 붙어 보인다"));
        if phone {
            a.eq(look["head"].clone(), json!("none"), format!("{at}: 폰에서는 머리 줄 대신"));
            a.eq(look["label"].clone(), json!("\"상태\""), format!("{at}: 칸마다 이름이 붙는다"));
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {}", look["low"]));
        } else {
            a.eq(look["head"].clone(), json!("table-header-group"), format!("{at}: 넓은 화면은 표"));
        }
        shot(&mut p, &format!("table-{at}"));

        // 숫자 칸: 숫자로 보내고, 되면 그 줄의 판 번호가 오른다. 같은 줄을 이어 고치면 오른 판으로 보낸다
        p.fill("tr[data-id='11'] input[name='쪽']", "250");
        p.press("Enter");
        p.wait_for("document.querySelector(\"tr[data-id='11']\").dataset.version === '5'");
        a.eq(p.text(".tview .said"), "저장했어요.".to_owned(), format!("{at}: 저장했다고 알린다"));
        p.eval("(() => { const s = document.querySelector(\"tr[data-id='11'] select[name=state]\"); s.value = '다 읽음'; s.dispatchEvent(new Event('change', {bubbles: true})); })()");
        p.wait_for("document.querySelector(\"tr[data-id='11']\").dataset.version === '6'");
        p.fill("tr[data-id='11'] input[name='갈래']", "소설, 여행 ,");
        p.press("Enter");
        p.wait_for("document.querySelector(\"tr[data-id='11']\").dataset.version === '7'");
        // 틀 값 검사에 걸리면 판은 그대로고 왜 안 됐는지 보인다
        p.fill("tr[data-id='12'] input[name='쪽']", "쪽수 아님");
        p.press("Enter");
        p.wait_for("/넣을 수 없는 값/.test(document.querySelector('.tview .said').textContent)");
        a.eq(p.attr("tr[data-id='12']", "data-version"), Some("2".to_owned()), format!("{at}: 거절되면 판은 그대로"));
        // 표가 길어 아래로 내려가 있어도(표 묶음을 길게 늘려 본다) 알림은 화면 안에 붙어 보인다
        let stuck = p.eval("(() => { document.querySelector('.tview').style.minHeight = '3000px'; scrollTo(0, 400); const r = document.querySelector('.tview .said').getBoundingClientRect(); const ok = scrollY > 0 && r.height > 0 && r.top >= 0 && r.bottom <= innerHeight; scrollTo(0, 0); return ok; })()");
        a.eq(stuck, json!(true), format!("{at}: 내려가 있어도 거절 알림이 화면 안"));
        shot(&mut p, &format!("table-{at}-refused"));
        a.eq(
            json!(*sent.borrow()),
            json!([
                {"op": "cell", "id": 11, "version": 4, "name": "쪽", "value": 250},
                {"op": "cell", "id": 11, "version": 5, "name": "state", "value": "다 읽음"},
                {"op": "cell", "id": 11, "version": 6, "name": "갈래", "value": ["소설", "여행"]},
                {"op": "cell", "id": 12, "version": 2, "name": "쪽", "value": "쪽수 아님"}
            ]),
            format!("{at}: 보낸 동작"),
        );

        // 정렬은 머리 칸 링크, 거르기는 찾기 칸(둘 다 주소로 간다)
        p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C&sort=%EC%AA%BD&desc=1");
        p.wait_shown("table.ttable tbody tr");
        a.eq(p.eval(ids), json!([12, 11, 13]), format!("{at}: 쪽 큰 것부터, 빈 값은 뒤"));
        a.eq(p.eval("document.querySelector('th[aria-sort=descending]')?.textContent"), json!("쪽"), format!("{at}: 정렬한 칸"));
        if !phone {
            a.eq(
                p.eval("getComputedStyle(document.querySelector('th[aria-sort=descending] a'), '::after').content"),
                json!("\" \u{25bc}\""),
                format!("{at}: 정렬한 칸에 내림 세모"),
            );
        }
        p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C");
        p.wait_shown("table.ttable tbody tr");
        p.fill(".tview input[type=search]", "사피");
        p.press("Enter");
        p.wait_for("document.querySelectorAll('table.ttable tbody tr').length === 1 && location.search.includes('q=')");
        a.eq(p.eval(ids), json!([12]), format!("{at}: 찾는 말에 맞는 줄만"));
        a.ok(p.eval("location.search").as_str().unwrap_or("").contains("type="), format!("{at}: 찾아도 틀은 그대로"));
        shot(&mut p, &format!("table-{at}-found"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 틀 항목 표"));
    }
}

/// 화면 안에 보이는지(보기 공통): 가로로 넘치지 않고, `sel` 에 맞는 보이는 것들이 모두 뷰포트 폭 안에 있다.
fn fits(p: &mut Page<'_>, sel: &str) -> Value {
    p.eval(&format!(
        r#"(() => {{
  const boxes = [...document.querySelectorAll('{sel}')].map(x => x.getBoundingClientRect()).filter(r => r.width > 0);
  return {{wide: document.documentElement.scrollWidth <= innerWidth, n: boxes.length,
          inside: boxes.every(r => r.left >= 0 && r.right <= innerWidth), top: boxes.length > 0 && boxes[0].top >= 0 && boxes[0].bottom <= innerHeight,
          low: Math.min(...boxes.map(r => Math.round(r.height)))}};
}})()"#
    ))
}

/// 보기 바꾸기(2026-12-15): 같은 줄들을 보드·카드·달력으로 본다. 보드에서 카드의 고르기를 바꾸면 저장하고 화면을 다시 읽는다.
#[test]
fn type_views_switch_between_table_board_cards_calendar() {
    let web = Web::start(
        board()
            .set("/types", json!([{"name": "독서", "kind": "note", "props": []}, {"name": "영화", "kind": "note", "props": []}]))
            .set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", data()),
    );
    let at_view = |v: &str| web.body(&format!("/types/items?type=%EB%8F%85%EC%84%9C{v}"));
    let (table, lanes, cards, cal) = (at_view(""), at_view("&view=board"), at_view("&view=cards"), at_view("&view=cal&month=2026-12"));
    let cal_nov = at_view("&view=cal&month=2026-11");
    let mut c = Checks::new("browser_type_table.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match (r.pathname(), r.param("view")) {
            ("/types/items", Some("board")) => Answer::html(&lanes, ""),
            ("/types/items", Some("cards")) => Answer::html(&cards, ""),
            ("/types/items", Some("cal")) if r.param("month") == Some("2026-11") => Answer::html(&cal_nov, ""),
            ("/types/items", Some("cal")) => Answer::html(&cal, ""),
            ("/types/items", _) => Answer::html(&table, ""),
            ("/img/9", _) => Answer::Reply(Reply::bytes(
                200,
                "image/svg+xml",
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300"><rect width="400" height="300" fill="#8ab"/></svg>"##,
            )),
            ("/edit", _) if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 12, "version": 3}}))
            }
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        let tabs = "[...document.querySelectorAll('.tviews a')].map(x => x.textContent + (x.getAttribute('aria-current') ? '*' : ''))";
        p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C");
        p.wait_shown("table.ttable tbody tr");
        a.eq(p.eval(tabs), json!(["표*", "보드", "카드", "달력"]), format!("{at}: 보기 단추 넷"));
        let look = fits(&mut p, ".tviews a, .tbar input");
        a.eq(look["wide"].clone(), json!(true), format!("{at} 표: 가로로 넘치지 않는다"));
        a.eq((look["inside"].clone(), look["top"].clone()), (json!(true), json!(true)), format!("{at} 표: 보기 단추와 찾기 칸이 화면 안"));

        // 보드: 줄기는 선택지 차례, 값 없는 줄은 「없음」
        p.click(".tviews a:nth-child(2)");
        p.wait_shown(".tboard .bx-lane li");
        a.eq(p.eval(tabs), json!(["표", "보드*", "카드", "달력"]), format!("{at}: 보드로 바뀜"));
        a.eq(
            p.eval("[...document.querySelectorAll('.tboard .bx-lane')].map(l => [l.querySelector('.co-t').textContent, [...l.querySelectorAll('li')].map(x => +x.dataset.id)])"),
            json!([["읽는 중 1", [11]], ["다 읽음 1", [12]], ["없음 1", [13]]]),
            format!("{at}: 줄기와 카드"),
        );
        let look = fits(&mut p, ".tboard li, .tboard li a, .tboard li select");
        a.eq(
            (look["wide"].clone(), look["inside"].clone(), look["n"].clone()),
            (json!(true), json!(true), json!(9)),
            format!("{at} 보드: 카드와 고르기가 화면 폭 안"),
        );
        if phone {
            let low = fits(&mut p, ".tboard li select, .tviews a")["low"].as_i64().unwrap_or(0);
            a.ok(low >= 40, format!("{at} 보드: 누르는 곳 {low}px"));
        }
        shot(&mut p, &format!("views-{at}-board"));
        // 끌어 옮기기(2026-12-15): 넓은 화면에서는 카드를 마우스로 끌어 다른 줄기에 놓으면 고르기와 같은 cell 을 보낸다. 폰은 끌 수 없고 고르기 그대로다
        let lane_of = |v: &str| format!(".tboard .bx-lane[data-v='{v}']");
        a.eq(
            p.eval("[...document.querySelectorAll('.tboard .bx-lane')].map(l => l.dataset.v)"),
            json!(["읽는 중", "다 읽음", ""]),
            format!("{at}: 줄기에 놓을 값"),
        );
        a.eq(json!(p.visible(".tdrag")), json!(!phone), format!("{at}: 끌기 안내는 마우스 화면에만"));
        if phone {
            p.tap("li[data-id='11'] span");
            a.eq(
                p.eval("document.querySelector(\"li[data-id='11']\").draggable"),
                json!(false),
                format!("{at}: 손가락으로는 끌리지 않는다"),
            );
        } else {
            let (from, to) = (p.rect("li[data-id='11'] span").center(), p.rect(&lane_of("다 읽음")).center());
            p.mouse_move(from.0, from.1, 1);
            p.mouse_down();
            p.mouse_move(from.0 + 30.0, from.1 + 10.0, 4);
            p.mouse_move(to.0, to.1, 8);
            p.wait_for("!!document.querySelector('.tboard li.dragging') && document.querySelector(\".bx-lane[data-v='다 읽음']\").classList.contains('over')");
            shot(&mut p, &format!("views-{at}-board-drag"));
            p.eval("window.before = 1");
            p.mouse_up();
            p.wait_for("window.before === undefined && !!document.querySelector('.tboard li')");
            a.eq(
                json!(*sent.borrow()),
                json!([{"op": "cell", "id": 11, "version": 4, "name": "state", "value": "다 읽음"}]),
                format!("{at}: 끌어 놓으면 그 줄기 값으로 cell"),
            );
            a.eq(p.eval("document.activeElement?.closest('li')?.dataset.id"), json!("11"), format!("{at}: 옮긴 카드를 다시 잡는다"));
            // 같은 줄기에 놓으면 아무것도 보내지 않는다
            sent.borrow_mut().clear();
            let home = p.rect(&lane_of("읽는 중")).center();
            p.mouse_move(from.0, from.1, 1);
            p.mouse_down();
            p.mouse_move(from.0 + 30.0, from.1 + 10.0, 4);
            p.mouse_move(home.0, home.1 + 40.0, 4);
            p.wait_for("!!document.querySelector('.tboard li.dragging')");
            p.mouse_up();
            p.wait_for("!document.querySelector('.dragging, .over')");
            a.eq(json!(*sent.borrow()), json!([]), format!("{at}: 제자리에 놓으면 안 보낸다"));
            // 키보드: 카드 안에서 Alt+Shift+왼쪽이면 앞 줄기로(「없음」 → 「다 읽음」). 저장되면 그 카드의 고르기를 다시 잡는다
            p.focus("li[data-id='13'] select");
            p.eval("window.before = 1");
            p.press("Alt+Shift+ArrowLeft");
            p.wait_for("window.before === undefined && !!document.querySelector('.tboard li')");
            a.eq(
                json!(*sent.borrow()),
                json!([{"op": "cell", "id": 13, "version": 1, "name": "state", "value": "다 읽음"}]),
                format!("{at}: 키보드로 앞 줄기로"),
            );
            a.eq(
                p.eval("document.activeElement?.closest('li')?.dataset.id"),
                json!("13"),
                format!("{at}: 옮긴 카드를 다시 잡는다(키보드)"),
            );
            // 끝 줄기에서 더 가면 아무 일도 없다
            sent.borrow_mut().clear();
            p.press("Alt+Shift+ArrowRight");
            p.idle(100);
            a.eq(json!(*sent.borrow()), json!([]), format!("{at}: 끝 줄기에서는 안 보낸다"));
        }
        sent.borrow_mut().clear();
        // 카드의 고르기를 바꾸면 cell 을 보내고 화면을 다시 읽는다(다시 읽으면 심어 둔 표시가 사라진다)
        p.eval("(() => { window.before = 1; const s = document.querySelector(\"li[data-id='12'] select[name=state]\"); s.value = '읽는 중'; s.dispatchEvent(new Event('change', {bubbles: true})); })()");
        p.wait_for("window.before === undefined && !!document.querySelector('.tboard li')");
        a.eq(
            json!(*sent.borrow()),
            json!([{"op": "cell", "id": 12, "version": 2, "name": "state", "value": "읽는 중"}]),
            format!("{at}: 보낸 동작"),
        );

        // 카드: 줄 하나가 카드 하나, 커버가 맨 위
        p.click(".tviews a:nth-child(3)");
        p.wait_shown(".tcards li");
        p.wait_for("document.querySelector('.tcards img').naturalWidth > 0");
        a.eq(
            p.eval("[...document.querySelectorAll('.tcards li')].map(x => x.querySelector('a').textContent)"),
            json!(["달까지 가자", "사피엔스", "아직 안 읽은 책"]),
            format!("{at}: 카드 셋"),
        );
        a.eq(p.eval("document.querySelector('.tcards li').firstElementChild.tagName"), json!("IMG"), format!("{at}: 커버가 카드 맨 위"));
        let look = fits(&mut p, ".tcards li, .tcards img, .tcards li a");
        a.eq(
            (look["wide"].clone(), look["inside"].clone(), look["top"].clone()),
            (json!(true), json!(true), json!(true)),
            format!("{at} 카드: 화면 안"),
        );
        shot(&mut p, &format!("views-{at}-cards"));

        // 달력: 날짜 칸(읽은 날)으로 놓는다. 넓으면 7칸 표, 폰에서는 항목 있는 날만 줄로
        p.click(".tviews a:nth-child(4)");
        p.wait_for("!!document.querySelector('.tcal')");
        p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C&view=cal&month=2026-12");
        p.wait_shown(".tcal .tev");
        a.eq(p.text(".calbar .cm"), "2026년 12월".to_owned(), format!("{at}: 달"));
        a.eq(
            p.eval("[...document.querySelectorAll('.tday.has')].map(d => d.textContent)"),
            json!(["1 화사피엔스"]),
            format!("{at}: 12월 1일에 놓임"),
        );
        let look = fits(&mut p, ".tday, .tev, .calbar a");
        a.eq((look["wide"].clone(), look["inside"].clone()), (json!(true), json!(true)), format!("{at} 달력: 화면 폭 안"));
        a.eq(look["n"].clone(), json!(if phone { 1 + 1 + 3 } else { 42 + 1 + 3 }), format!("{at} 달력: 폰은 항목 있는 날만, 넓으면 42칸"));
        if phone {
            let low = fits(&mut p, ".tev, .calbar a")["low"].as_i64().unwrap_or(0);
            a.ok(low >= 44, format!("{at} 달력: 누르는 곳 {low}px"));
        }
        a.ok(p.text(".tview").contains("날짜가 없는 항목 2개"), format!("{at}: 날짜 없는 항목 수"));
        shot(&mut p, &format!("views-{at}-cal"));
        // 11월 표에는 12월 1일이 흐린 칸으로 걸친다. 폰의 줄 목록에는 다른 달 날짜를 섞지 않는다(아래 「이 달에 0개」 와 맞게)
        p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C&view=cal&month=2026-11");
        p.wait_for("document.querySelector('.calbar .cm')?.textContent === '2026년 11월'");
        a.eq(json!(p.count(".tday.out.has")), json!(1), format!("{at}: 다음 달 첫 주 항목이 표에 걸친다"));
        a.eq(fits(&mut p, ".tday.has")["n"].clone(), json!(if phone { 0 } else { 1 }), format!("{at}: 폰 목록에는 다른 달 날짜가 없다"));
        a.eq(
            p.eval("getComputedStyle(document.querySelector('.tcal'), '::after').content.includes('항목이 없어요')"),
            json!(phone),
            format!("{at}: 폰은 빈 달 안내"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 틀 항목 보기 바꾸기"));
    }
}

/// 틀마다 기본 보기(2026-12-15): 주소에 view 가 없으면 틀에 정해 둔 보기로 열고, 다른 보기에서 「이 보기를 기본으로」를 누르면 그 보기를 보낸다.
#[test]
fn type_opens_its_default_view_and_keeps_a_new_one() {
    let kept = |view: Value| {
        let mut d = data();
        d["type"]["view"] = view;
        Web::start(
            board()
                .set("/types", json!([{"name": "독서", "kind": "note", "props": []}, {"name": "영화", "kind": "note", "props": []}]))
                .set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", d),
        )
    };
    // 보드(상태로 묶음)가 기본인 틀과, 표를 기본으로 되돌린 뒤의 틀
    let (lanes_web, table_web) = (kept(json!({"view": "board", "by": "state"})), kept(json!({"view": "", "by": ""})));
    let lanes = lanes_web.body("/types/items?type=%EB%8F%85%EC%84%9C");
    let table = lanes_web.body("/types/items?type=%EB%8F%85%EC%84%9C&view=table");
    let table_kept = table_web.body("/types/items?type=%EB%8F%85%EC%84%9C&view=table");
    let mut c = Checks::new("browser_type_table.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match (r.pathname(), r.param("view")) {
            ("/types/items", Some("table")) if sent.borrow().is_empty() => Answer::html(&table, ""),
            ("/types/items", Some("table")) => Answer::html(&table_kept, ""),
            ("/types/items", _) => Answer::html(&lanes, ""),
            ("/types/act", _) if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true}))
            }
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        let tabs = "[...document.querySelectorAll('.tviews a')].map(x => x.textContent + (x.getAttribute('aria-current') ? '*' : ''))";
        p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C");
        p.wait_shown(".tboard .bx-lane li");
        a.eq(p.eval(tabs), json!(["표", "보드*", "카드", "달력"]), format!("{at}: 주소에 view 가 없으면 기본 보기(보드)"));
        a.eq(json!(p.count("form.tdef")), json!(0), format!("{at}: 기본 보기에서는 단추가 없다"));
        a.ok(p.text(".tview > p.m").contains("이 틀의 기본 보기예요."), format!("{at}: 기본 보기라고 알린다"));
        a.eq(fits(&mut p, ".tviews a, .tbar input")["wide"].clone(), json!(true), format!("{at} 기본 보드: 가로로 넘치지 않는다"));
        shot(&mut p, &format!("default-{at}-board"));

        // 표로 가면(table 로 적힌 링크) 단추가 나오고, 누르면 지금 보기를 보낸 뒤 화면을 다시 읽는다
        p.click(".tviews a:nth-child(1)");
        p.wait_shown("table.ttable tbody tr");
        a.ok(p.eval("location.search").as_str().unwrap_or("").contains("view=table"), format!("{at}: 표는 table 로 연다"));
        let look = fits(&mut p, "form.tdef button, .tviews a, .tbar input");
        a.eq(
            (look["wide"].clone(), look["inside"].clone(), look["top"].clone(), look["n"].clone()),
            (json!(true), json!(true), json!(true), json!(6)),
            format!("{at} 표: 단추가 화면 안이고 가로로 넘치지 않는다"),
        );
        if phone {
            let low = fits(&mut p, "form.tdef button")["low"].as_i64().unwrap_or(0);
            a.ok(low >= 44, format!("{at}: 누르는 곳 {low}px"));
        }
        shot(&mut p, &format!("default-{at}-table"));
        p.eval("window.before = 1");
        p.click("form.tdef button");
        p.wait_for("window.before === undefined && !!document.querySelector('table.ttable tbody tr')");
        a.eq(json!(*sent.borrow()), json!([{"op": "view", "type": "독서", "view": "", "by": ""}]), format!("{at}: 보낸 동작"));
        a.eq(json!(p.count("form.tdef")), json!(0), format!("{at}: 기본이 되면 단추가 없어진다"));
        a.eq(fits(&mut p, ".tviews a, .tbar input")["wide"].clone(), json!(true), format!("{at} 정한 뒤: 가로로 넘치지 않는다"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 틀 기본 보기"));
    }
}

/// 표 맨 아래 「+ 새 항목」 줄(2026-12-15): 제목과 칸 값을 적고 엔터를 치면 그 틀의 항목을 만들고(`/edit` 의 tnew) 화면을 다시 읽는다.
/// 일정 틀은 날짜를 같이 묻는다. 그 줄의 칸을 채우는 것은 칸 고치기(cell)로 가지 않는다. 1280 과 390 어느 쪽도 가로로 넘치지 않는다.
#[test]
fn type_table_adds_an_item_from_the_bottom_row() {
    let data = json!({"type": {"name": "모임", "kind": "event", "version": 1, "props": [
              {"name": "state", "label": "상태", "format": "select", "options": ["갈 것", "다녀옴"]},
              {"name": "쪽", "format": "number"},
              {"name": "갈래", "format": "multiselect"},
              {"name": "확인", "format": "check"}]},
           "total": 1, "items": [
              {"id": 21, "kind": "event", "title": "독서 모임", "status": "active", "version": 1, "day": "2026-12-20", "props": {"state": "갈 것"}}]});
    let html = Web::start(
        board()
            .set("/types", json!([{"name": "모임", "kind": "event", "props": []}]))
            .set("/type/items?type=%EB%AA%A8%EC%9E%84&limit=1000", data),
    )
    .body("/types/items?type=%EB%AA%A8%EC%9E%84");
    let mut c = Checks::new("browser_type_table.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/types/items" => Answer::html(&html, ""),
            "/edit" if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got.clone());
                if got["title"] == "거절" {
                    Answer::json(409, &json!({"error": "invalid_props"}))
                } else {
                    Answer::json(200, &json!({"ok": true, "item": {"id": 99, "version": 1}}))
                }
            }
            _ => Answer::Abort,
        });
        p.goto("https://engram.test/types/items?type=%EB%AA%A8%EC%9E%84");
        p.wait_shown("table.ttable tfoot tr.tnew input[data-new=title]");
        let mut a = Asserts::default();
        let look = "(() => { const boxes = [...document.querySelectorAll('tr.tnew input, tr.tnew select, tr.tnew button')].map(x => x.getBoundingClientRect());
          return {page: document.documentElement.scrollWidth - innerWidth, n: boxes.length,
                  out: [...document.querySelectorAll('main *')].filter(x => { const r = x.getBoundingClientRect(); return r.width > 0 && (r.right > innerWidth + 1 || r.left < -1) && !x.closest('.scroll'); }).length,
                  inside: boxes.every(r => r.width > 0 && r.left >= 0 && r.right <= innerWidth),
                  rows: document.querySelectorAll('table.ttable tbody tr').length}; })()";
        let seen = p.eval(look);
        a.ok(seen["page"].as_i64().unwrap_or(1) <= 0, format!("{at}: 가로로 넘치지 않는다 {}", seen["page"]));
        a.eq(seen["out"].clone(), json!(0), format!("{at}: 화면 밖으로 밀린 요소 없음"));
        a.eq((seen["inside"].clone(), seen["n"].clone()), (json!(true), json!(7)), format!("{at}: 제목·날짜·단추와 칸 넷이 화면 폭 안"));
        a.eq(seen["rows"].clone(), json!(1), format!("{at}: 더하는 줄은 항목 줄에 섞이지 않는다"));
        if phone {
            // 체크 칸은 누르는 곳을 ::after 로 넓힌다(칸 고치기와 같다)
            let low = p.eval("Math.min(...[...document.querySelectorAll('tr.tnew input:not([type=checkbox]), tr.tnew select, tr.tnew button')].map(x => Math.round(x.getBoundingClientRect().height)))");
            a.ok(low.as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {low}"));
        }
        // 제목이 없으면 보내지 않고 알린다. 일정 틀은 날짜도 있어야 한다
        p.eval("document.querySelector('tr.tnew [data-new=title]').focus()");
        p.press("Enter");
        p.wait_for("/제목을 적어/.test(document.querySelector('.tview .said').textContent)");
        p.fill("tr.tnew [data-new=title]", "송년회");
        p.press("Enter");
        p.wait_for("/날짜를 골라/.test(document.querySelector('.tview .said').textContent)");
        a.eq(json!(*sent.borrow()), json!([]), format!("{at}: 제목이나 날짜가 없으면 보내지 않는다"));
        // 칸을 채운다(change 가 나도 칸 고치기로 가지 않는다). 숫자는 숫자로, 여러 개 고르기는 목록으로, 빈 칸은 빼고 보낸다
        p.eval(r#"(() => { const set = (s, v) => { const x = document.querySelector('tr.tnew ' + s); if (x.type === 'checkbox') x.checked = v; else x.value = v; x.dispatchEvent(new Event('change', {bubbles: true})); };
          set('[data-new=day]', '2026-12-31'); set('[data-n="쪽"]', '12'); set('[data-n="갈래"]', '가, 나 ,'); set('[data-n="확인"]', true); window.before = 1; })()"#);
        shot(&mut p, &format!("add-{at}"));
        p.eval("document.querySelector('tr.tnew [data-new=title]').focus()");
        p.press("Enter");
        // 화면을 다시 읽고(심어 둔 표시가 사라진다) 더했다고 알리며 커서는 다시 제목 칸에 있다
        p.wait_for(
            "window.before === undefined && /'송년회' 항목을 추가했어요/.test(document.querySelector('.tview .said')?.textContent || '')",
        );
        a.eq(p.eval("document.activeElement?.dataset?.new"), json!("title"), format!("{at}: 이어서 적을 수 있게 커서는 제목 칸"));
        shot(&mut p, &format!("add-{at}-done"));
        let first = sent.borrow().first().cloned().unwrap_or(json!({}));
        a.eq(first["request_id"].as_str().map(str::len), Some(32), format!("{at}: 요청 번호"));
        let mut rest = first.clone();
        rest.as_object_mut().map(|o| o.remove("request_id"));
        a.eq(
            (rest, sent.borrow().len()),
            (json!({"op": "tnew", "type": "모임", "kind": "event", "title": "송년회", "day": "2026-12-31", "props": {"쪽": 12, "갈래": ["가", "나"], "확인": true}}), 1),
            format!("{at}: 보낸 것은 새 항목 하나"),
        );
        // 틀 값 검사에 걸리면(단추로 보낸다) 왜 안 됐는지 보이고 적은 것은 남는다
        p.fill("tr.tnew [data-new=title]", "거절");
        p.eval("(() => { const d = document.querySelector('tr.tnew [data-new=day]'); d.value = '2026-12-31'; })()");
        p.click("tr.tnew button.tadd");
        p.wait_for("/꼭 채워야 하는 칸/.test(document.querySelector('.tview .said').textContent)");
        a.eq(
            p.eval("document.querySelector('tr.tnew [data-new=title]').value"),
            json!("거절"),
            format!("{at}: 거절되면 적은 제목은 남는다"),
        );
        a.eq(json!(sent.borrow().len()), json!(2), format!("{at}: 단추로도 보낸다"));
        shot(&mut p, &format!("add-{at}-refused"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 틀 항목 표의 새 항목 줄"));
    }
}

/// 보드에서 옮기기가 거절되면(2026-12-15): 카드와 고르기는 제자리로 돌아오고, 화면을 다시 읽지 않고, 왜 안 됐는지 보인다.
/// 선택지에 없는 값의 줄기로 옮기다 거절되면 잠깐 넣었던 선택지도 남지 않는다. 다시 잡기 표시(tmove)도 남기지 않는다.
#[test]
fn board_move_refused_puts_the_card_back() {
    let mut d = data();
    d["items"][2] = json!({"id": 13, "kind": "note", "title": "덮은 책", "status": "active", "version": 1, "props": {"state": "버림"}});
    let web = Web::start(
        board()
            .set("/types", json!([{"name": "독서", "kind": "note", "props": []}]))
            .set("/type/items?type=%EB%8F%85%EC%84%9C&limit=1000", d),
    );
    let lanes = web.body("/types/items?type=%EB%8F%85%EC%84%9C&view=board");
    let mut c = Checks::new("browser_type_table.rs");
    let mut b = common::browser();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/types/items" => Answer::html(&lanes, ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            let why = if got["value"] == "버림" { "version_conflict" } else { "invalid_props" };
            sent.borrow_mut().push(got);
            Answer::json(409, &json!({"error": why}))
        }
        _ => Answer::Abort,
    });
    let mut a = Asserts::default();
    let state = |id: i64| {
        format!(
            "(() => {{ const li = document.querySelector(\"li[data-id='{id}']\"), s = li.querySelector('select'); return {{lane: li.closest('.bx-lane').dataset.v, value: s.value, opts: [...s.options].map(o => o.value).includes('버림'), kept: window.before, mark: sessionStorage.getItem('tmove'), said: document.querySelector('.tview .said').textContent}}; }})()"
        )
    };
    p.goto("https://engram.test/types/items?type=%EB%8F%85%EC%84%9C&view=board");
    p.wait_shown(".tboard .bx-lane li");
    a.eq(
        p.eval("[...document.querySelectorAll('.tboard .bx-lane')].map(l => l.dataset.v)"),
        json!(["읽는 중", "다 읽음", "버림"]),
        "줄기: 선택지 둘과 선택지에 없는 값 하나",
    );
    p.eval("window.before = 1");
    // 판이 어긋남(version_conflict): 선택지에 없는 값 줄기로 옮기다 거절
    p.focus("li[data-id='12'] select");
    p.press("Alt+Shift+ArrowRight");
    p.wait_for("/먼저 바뀌었어요/.test(document.querySelector('.tview .said').textContent)");
    let got = p.eval(&state(12));
    a.eq(
        (got["lane"].clone(), got["value"].clone(), got["opts"].clone()),
        (json!("다 읽음"), json!("다 읽음"), json!(false)),
        "판 어긋남: 카드와 고르기는 제자리, 임시 선택지는 없다",
    );
    a.eq((got["kept"].clone(), got["mark"].clone()), (json!(1), json!(null)), "판 어긋남: 다시 읽지 않고 다시 잡기 표시도 없다");
    // 틀 값 검사(invalid_props)
    p.focus("li[data-id='11'] select");
    p.press("Alt+Shift+ArrowRight");
    p.wait_for("/넣을 수 없는 값/.test(document.querySelector('.tview .said').textContent)");
    let got = p.eval(&state(11));
    a.eq((got["lane"].clone(), got["value"].clone()), (json!("읽는 중"), json!("읽는 중")), "값 거절: 카드와 고르기는 제자리");
    a.eq((got["kept"].clone(), got["mark"].clone()), (json!(1), json!(null)), "값 거절: 다시 읽지 않고 다시 잡기 표시도 없다");
    // Ctrl·Cmd 가 같이 눌리면 옮기기가 아니다
    p.press("Control+Alt+Shift+ArrowRight");
    p.press("Meta+Alt+Shift+ArrowRight");
    p.idle(100);
    a.eq(
        json!(*sent.borrow()),
        json!([
            {"op": "cell", "id": 12, "version": 2, "name": "state", "value": "버림"},
            {"op": "cell", "id": 11, "version": 4, "name": "state", "value": "다 읽음"}
        ]),
        "보낸 동작은 거절된 둘뿐",
    );
    a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "보드: 옮기기가 거절되면 되돌린다");
}
