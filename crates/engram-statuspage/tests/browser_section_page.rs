//! 긴 노트의 절 주소(2026-12-09). 노트 화면은 본문을 8000자 쪽으로 나눠 그린다(이어 붙여 보이는 5쪽까지는 한 화면).
//! 절이 지금 쪽에 없으면 화면 JS 가 `/heads?id=` 표를 읽어 그 절이 있는 쪽(`?part=`)으로 옮겨 가고 그 절로 스크롤한다.
//! 다른 노트에서 온 링크(`/item/번호#절`)와 같은 노트 안 목차 링크(`#절`) 둘 다다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

const WHERE: &str = r#"(() => { const h = document.getElementById(decodeURIComponent(location.hash.slice(1)));
  return {at: location.pathname + location.search + location.hash, page: document.querySelector('p.turn')?.textContent ?? '',
    seen: !!h && h.getBoundingClientRect().top >= 0 && h.getBoundingClientRect().top < innerHeight}; })()"#;

#[test]
fn section_link_opens_the_page_that_has_it() {
    let w = Web::start(long_note_routes());
    let mut c = Checks::new("browser_section_page.rs");
    let mut b = common::browser();
    let (opens, asked): (RefCell<Vec<String>>, RefCell<Vec<String>>) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/9" if r.navigation => {
            opens.borrow_mut().push(r.path().to_owned());
            Answer::html(&w.body(r.path()), "")
        }
        "/heads" => {
            asked.borrow_mut().push(r.path().to_owned());
            let (code, body) = w.get(r.path());
            Answer::json(code, &serde_json::from_str::<Value>(&body).unwrap_or(Value::Null))
        }
        _ => Answer::Abort,
    });
    let mut a = Asserts::default();
    // 다른 노트에서 온 링크: 1쪽이 열리고 4쪽으로 옮겨 간다
    p.goto("http://engram.test/item/9#%EB%92%A4-%EC%A0%88");
    p.until("4쪽으로 간다", |p| p.eval(WHERE)["page"].as_str().is_some_and(|t| t.contains("4/6쪽")));
    let got = p.eval(WHERE);
    a.eq(got["at"].clone(), json!("/item/9?part=4#%EB%92%A4-%EC%A0%88"), "절이 있는 쪽 주소로 바뀐다");
    a.eq(got["seen"].clone(), json!(true), "그 절이 화면에 보인다");
    // 같은 노트 안 목차 링크: 1쪽에서 눌러도 4쪽으로 간다
    p.goto("http://engram.test/item/9?part=1");
    p.wait_shown(r##".md a[href="#뒤-절"]"##);
    p.click(r##".md a[href="#뒤-절"]"##);
    p.until("목차 링크도 4쪽으로 간다", |p| p.eval(WHERE)["page"].as_str().is_some_and(|t| t.contains("4/6쪽")));
    a.eq(p.eval(WHERE)["seen"].clone(), json!(true), "목차 링크로 온 절이 화면에 보인다");
    // 이미 지금 쪽에 있는 절과 어느 쪽에도 없는 절은 그대로 둔다
    p.goto("http://engram.test/item/9#%EC%95%9E-%EC%A0%88");
    p.wait_shown("p.turn");
    let stay = p.eval(WHERE)["at"].clone();
    p.goto("http://engram.test/item/9?part=1#%EC%97%86%EC%9D%8C");
    p.wait_shown("p.turn");
    p.until("표를 읽는다", |_| asked.borrow().len() >= 3);
    let none = p.eval(WHERE)["at"].clone();
    // 제목 앞 이모지가 id 에 있던 옛 주소(`#🧼-씻기`)도 그 절로 간다: 다른 쪽이면 그 쪽으로,
    // 지금 쪽 안에서 옛 주소로 옮기면(#만 바뀌어 다시 읽지 않는다) 주소만 고친다
    p.goto("http://engram.test/item/9#%F0%9F%A7%BC-%EC%94%BB%EA%B8%B0");
    p.until("옛 주소도 6쪽으로 간다", |p| p.eval(WHERE)["page"].as_str().is_some_and(|t| t.contains("6/6쪽")));
    let old_far = p.eval(WHERE);
    p.goto("http://engram.test/item/9?part=6#%F0%9F%A7%BC-%EC%94%BB%EA%B8%B0");
    p.until("지금 쪽 옛 주소는 주소만 고친다", |p| p.eval(WHERE)["at"].as_str().is_some_and(|t| !t.contains("%F0")));
    let old_here = p.eval(WHERE);
    drop(p);
    a.eq(old_far["at"].clone(), json!("/item/9?part=6#%EC%94%BB%EA%B8%B0"), "옛 주소는 새 id 주소로 바뀐다");
    a.eq(old_far["seen"].clone(), json!(true), "옛 주소로 온 절이 화면에 보인다");
    a.eq(old_here["at"].clone(), json!("/item/9?part=6#%EC%94%BB%EA%B8%B0"), "지금 쪽 옛 주소도 새 id 로");
    a.eq(old_here["seen"].clone(), json!(true), "지금 쪽 옛 주소로 온 절이 화면에 보인다");
    a.eq(stay, json!("/item/9#%EC%95%9E-%EC%A0%88"), "지금 쪽에 있는 절은 옮기지 않는다");
    a.eq(none, json!("/item/9?part=1#%EC%97%86%EC%9D%8C"), "없는 절은 그대로 둔다");
    a.eq(
        opens.into_inner(),
        ["/item/9", "/item/9?part=4", "/item/9?part=1", "/item/9?part=4", "/item/9", "/item/9?part=1", "/item/9", "/item/9?part=6"]
            .map(str::to_owned)
            .to_vec(),
        "쪽은 필요할 때만 옮긴다",
    );
    a.eq(asked.borrow().iter().all(|q| q == "/heads?id=9"), true, "표는 이 노트 것만 읽는다");
    a.check(&mut c, "절 주소 쪽 찾기");
}
