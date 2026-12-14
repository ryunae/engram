//! 틀 항목 표(/types/items, 2026-12-14). 줄은 항목, 칸은 틀의 속성이다. 칸을 고치면 그 줄의 판 번호로 `/edit` 의 cell 을 보내고,
//! 틀 값 검사에 걸리면 그 말을 보인다. 폭 1280 에서는 표, 390 에서는 줄마다 카드이고 어느 쪽도 가로로 넘치지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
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
              {"id": 11, "kind": "note", "title": "달까지 가자", "status": "active", "version": 4, "props": {"state": "읽는 중", "쪽": 120, "갈래": ["소설", "한국"]}},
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
