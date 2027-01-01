//! 영역이 많으면(2027-01-01) 줄에는 붙은 영역과 후보 넷만 서고, 「영역 추가」가 줄 아래로 고르는 칸을 편다.
//! 실제 Chrome 에서 펴고 닫기, 큰 영역 묶음 펴기, 이름 일부로 찾기, 찾기 칸 Enter 로 붙이기, 화살표와 Escape,
//! 폭 넘침, 폰의 줄 높이(44px)를 본다. 영역 이름은 지어낸 것이다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

/// 큰 영역 셋(작은 영역을 거느림)과 작은 영역 없는 둘. 수는 든 할 일 수(후보 순서).
fn areas() -> Value {
    let tree: [(&str, &[(&str, i64)]); 5] = [
        ("일", &[("회의", 14), ("보고", 9), ("기획", 6)]),
        ("집", &[("청소", 8), ("장보기", 7), ("수리", 1)]),
        ("몸", &[("달리기", 5), ("병원", 3)]),
        ("사진", &[]),
        ("여행 준비", &[]),
    ];
    let (mut out, mut id) = (Vec::new(), 100);
    for (big, subs) in tree {
        let up = id;
        out.push(with(&sub(up, big, "area"), json!({"parent_id": null, "todo": 2, "done": 0})));
        id += 1;
        for (name, n) in subs {
            out.push(with(&sub(id, name, "area"), json!({"parent_id": up, "todo": n, "done": 0})));
            id += 1;
        }
    }
    Value::Array(out)
}

fn page_html() -> String {
    let task = with(
        &item(42, "다음 주 보고서 초안", json!({"project": null})),
        json!({"project_id": null, "body_parts": 1, "body_part": 1,
               "areas": [{"id": 101, "name": "회의", "link_id": 5, "parent": {"id": 100, "name": "일"}}]}),
    );
    Web::start(board().set("/projects?subkind=area", areas()).set("/item?id=42", task).set("/journal?id=42", json!([]))).body("/item/42")
}

/// 칩 줄의 단추 글(「영역 추가」 빼고), 고르는 칸에 보이는 단추의 읽는 이름, 칸 상태.
const STATE: &str = r#"(() => {
  const box = document.querySelector('main .areas'), p = box.querySelector('.apanel'), add = box.querySelector('button.aadd');
  const seen = x => x.checkVisibility();
  return {
    row: [...box.querySelectorAll(':scope>.agrp>button.area')].map(b => b.textContent),
    open: !p.hidden, expanded: add.getAttribute('aria-expanded'), paused: box.classList.contains('open'),
    shown: [...p.querySelectorAll('button.area')].filter(seen).map(b => b.getAttribute('aria-label')),
    groups: [...p.querySelectorAll('summary')].filter(seen).map(s => s.textContent),
    none: seen(p.querySelector('.anone')),
    focus: document.activeElement.matches('input.afind') ? 'find' : document.activeElement.matches('button.aadd') ? 'add'
      : document.activeElement.matches('summary') ? 'summary:' + document.activeElement.textContent : document.activeElement.tagName,
  };
})()"#;

fn answer(html: &str, r: &Req) -> Answer {
    match (r.method.as_str(), r.pathname()) {
        (_, "/item/42") if r.navigation => Answer::html(html, ""),
        // 붙이는 요청이 맞을 때만 잘 붙었다고 답한다
        ("POST", "/edit") if r.json() == json!({"op": "area", "from": 42, "to": 110}) => Answer::json(200, &json!({"link": 77})),
        ("POST", "/edit") => Answer::json(400, &json!({"error": "bad"})),
        _ => Answer::Abort,
    }
}

#[test]
fn area_picker_opens_filters_and_attaches() {
    let html = page_html();
    let mut b = common::browser();
    let mut c = Checks::new("browser_area_pick.rs");
    let mut p = b.page(View::new(1280, 800), |r: &Req| answer(&html, r));
    p.goto("http://engram.test/item/42");
    p.wait_shown("main .areas button.aadd");

    let mut a = Asserts::default();
    let got = p.eval(STATE);
    a.eq(got["row"].clone(), json!(["일 > 회의", "일 > 기획", "일 > 보고", "집 > 장보기", "집 > 청소"]), "줄에는 붙은 영역과 후보 넷만");
    a.eq((got["open"].clone(), got["expanded"].clone()), (json!(false), json!("false")), "고르는 칸은 닫혀 있다");
    a.check(&mut c, "영역이 많아도 줄은 짧다");

    let mut a = Asserts::default();
    p.click("main .areas button.aadd");
    let got = p.eval(STATE);
    a.eq(
        (got["open"].clone(), got["expanded"].clone(), got["paused"].clone()),
        (json!(true), json!("true"), json!(true)),
        "펴지고 새로고침이 쉰다",
    );
    a.eq(got["groups"].clone(), json!(["몸", "일", "집"]), "작은 영역을 거느린 큰 영역은 접힌 묶음");
    a.eq(got["shown"].clone(), json!(["사진", "여행 준비"]), "접힌 묶음 속 줄은 안 보인다");
    a.eq(got["focus"].clone(), json!("find"), "마우스 기기에서는 찾기 칸에 바로 들어간다");
    let (panel, row) = (p.rect("main .areas .apbox"), p.rect("main .areas button.aadd"));
    a.ok(panel.y >= row.y + row.h, format!("칸은 칩 줄 아래에 선다 {panel:?} {row:?}"));
    a.check(&mut c, "「영역 추가」가 줄 아래로 고르는 칸을 편다");

    let mut a = Asserts::default();
    p.click("main .apanel details#ab-42-104>summary");
    a.eq(
        p.eval(STATE)["shown"].clone(),
        json!(["사진", "여행 준비", "집", "집 > 수리", "집 > 장보기", "집 > 청소"]),
        "묶음을 펴면 큰 영역 자신이 맨 위 줄",
    );
    a.check(&mut c, "큰 영역 묶음을 펴고 접는다");

    let mut a = Asserts::default();
    p.fill("main input.afind", "달");
    let got = p.eval(STATE);
    a.eq(got["shown"].clone(), json!(["몸 > 달리기"]), "이름 일부로 찾으면 맞는 줄만, 그 묶음은 펴진다");
    a.eq(got["none"].clone(), json!(false), "맞는 줄이 있으면 빈 안내가 없다");
    p.fill("main input.afind", "없는 이름");
    let got = p.eval(STATE);
    a.eq((got["shown"].clone(), got["none"].clone()), (json!([]), json!(true)), "없으면 「일치하는 영역이 없어요」");
    p.fill("main input.afind", "");
    a.eq(
        p.eval(STATE)["shown"].clone(),
        json!(["사진", "여행 준비", "집", "집 > 수리", "집 > 장보기", "집 > 청소"]),
        "비우면 접고 편 것이 찾기 전으로",
    );
    a.check(&mut c, "이름 일부로 찾는다");

    let mut a = Asserts::default();
    p.press("Enter");
    a.eq(p.eval(STATE)["row"].as_array().map(Vec::len), Some(5), "빈 찾기 칸의 Enter 는 아무것도 붙이지 않는다");
    p.fill("main input.afind", "병원");
    p.press("Enter");
    p.wait_for("document.querySelector('main .apanel button[data-area=\"110\"]').getAttribute('aria-pressed') === 'true'");
    let got = p.eval(STATE);
    a.eq(
        got["row"].clone(),
        json!(["일 > 회의", "일 > 기획", "일 > 보고", "집 > 장보기", "집 > 청소", "몸 > 병원"]),
        "붙인 영역은 줄 끝 칩으로도 선다",
    );
    a.eq(
        p.attr("main .areas>.agrp>button.area[data-area=\"110\"]", "data-link"),
        Some("77".to_owned()),
        "칩은 받은 연결 번호로 뗄 수 있다",
    );
    a.eq((p.value("main input.afind"), got["focus"].clone()), (String::new(), json!("find")), "찾기 칸은 비고 초점은 그대로");
    a.check(&mut c, "찾기 칸 Enter 로 맞는 첫 영역을 붙인다");

    let mut a = Asserts::default();
    p.press("ArrowDown");
    a.eq(p.eval(STATE)["focus"].clone(), json!("summary:몸"), "아래 화살표는 다음 줄로");
    p.press("ArrowUp");
    a.eq(p.eval(STATE)["focus"].clone(), json!("find"), "위 화살표는 앞 줄로");
    p.press("Escape");
    let got = p.eval(STATE);
    a.eq(
        (got["open"].clone(), got["paused"].clone(), got["focus"].clone()),
        (json!(false), json!(false), json!("add")),
        "Escape 는 닫고 「영역 추가」로",
    );
    a.eq(p.eval("document.documentElement.scrollWidth - document.documentElement.clientWidth"), json!(0), "가로로 넘치지 않는다");
    a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
    a.check(&mut c, "키보드로 옮기고 닫는다");
}

#[test]
fn area_picker_rows_are_big_enough_on_a_phone() {
    let html = page_html();
    let mut b = common::browser();
    let mut c = Checks::new("browser_area_pick.rs");
    let mut p = b.page(View::new(360, 740).phone(), |r: &Req| answer(&html, r));
    p.goto("http://engram.test/item/42");
    p.wait_shown("main .areas button.aadd");
    p.tap("main .areas button.aadd");
    p.tap("main .apanel details#ab-42-100>summary");

    let mut a = Asserts::default();
    let tall = p.eval(
        "[...document.querySelectorAll('main .apanel summary, main .apanel button.area, main .areas button.aadd, main .apanel input.afind')]\
         .filter(x => x.checkVisibility()).map(x => Math.round(x.getBoundingClientRect().height))",
    );
    let short: Vec<&Value> = tall.as_array().unwrap().iter().filter(|h| h.as_i64().unwrap() < 44).collect();
    a.eq(short, Vec::<&Value>::new(), "누르는 줄은 모두 44px 이상");
    a.ok(tall.as_array().unwrap().len() >= 10, format!("펴진 묶음의 줄까지 쟀다 {tall}"));
    a.eq(p.eval("document.activeElement.matches('input.afind')"), json!(false), "폰은 펼 때 자판을 띄우지 않는다");
    a.eq(p.eval("document.documentElement.scrollWidth - document.documentElement.clientWidth"), json!(0), "가로로 넘치지 않는다");
    let (box_, main) = (p.rect("main .areas .apbox"), p.rect("main"));
    a.ok(box_.x >= main.x && box_.x + box_.w <= main.x + main.w + 0.5, format!("칸이 본문 폭 안에 든다 {box_:?} {main:?}"));
    a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
    a.check(&mut c, "폰에서 고르는 칸의 줄은 누르기 넉넉하다");
}
