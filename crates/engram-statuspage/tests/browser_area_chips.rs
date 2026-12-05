//! 영역 줄의 버튼은 고른 것과 안 고른 것이 한눈에 달라야 한다(2026-11-09).
//! 영역이 하나뿐인 프로젝트에서 안 고른 버튼이 고른 값처럼 보였다. 안 고른 버튼은 점선과 `+`,
//! 고른 버튼은 `✓` 로 그린다. 실제 Chrome 에서 계산된 모양으로 본다.
//! 기호는 글자가 아니라 CSS 로 그린 선이다(2026-11-26). 글자 `+`·`✓` 는 글꼴마다 굵기가 달랐다.
//! 줄 앞에 「없음」을 붙이는 안은 첫 버튼을 값 칸 세로선에서 밀어내(`browser_responsive.rs` 줄 맞춤) 뺐다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 버튼마다 앞 기호와 테두리.
const LOOK: &str = r#"(() => {
  const mark = el => getComputedStyle(el, '::before');
  const bs = [...document.querySelectorAll('main .areas button')];
  return {
    plus: bs.map(b => mark(b).backgroundImage.includes('gradient')),
    tick: bs.map(b => mark(b).borderBottomWidth !== '0px' && mark(b).transform !== 'none'),
    dashed: bs.map(b => getComputedStyle(b).borderStyle === 'dashed'),
  };
})()"#;

#[test]
fn area_buttons_show_whether_picked() {
    let routes = board().set("/projects?subkind=area", json!([sub(13, "아버지", "area"), sub(14, "개인 건강", "area")]));
    let html = Web::start(routes).body("/project/2");
    let mut b = common::browser();
    let mut c = Checks::new("browser_area_chips.rs");
    let mut p = b.page(View::new(1280, 800), move |r: &Req| match r.pathname() {
        "/project/2" if r.navigation => Answer::html(&html, ""),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/project/2");
    p.wait_shown("main .areas button");

    let mut a = Asserts::default();
    let got = p.eval(LOOK);
    a.eq(got["plus"].clone(), json!([true, true]), "안 고른 버튼은 +");
    a.eq(got["dashed"].clone(), json!([true, true]), "안 고른 버튼은 점선");
    a.check(&mut c, "안 고른 영역은 고를 수 있는 것으로 보인다");

    let mut a = Asserts::default();
    p.eval("document.querySelector('main .areas button').setAttribute('aria-pressed', 'true')");
    let got = p.eval(LOOK);
    a.eq(got["tick"].clone(), json!([true, false]), "고른 버튼만 ✓");
    a.eq(got["plus"].clone(), json!([false, true]), "안 고른 버튼만 +");
    a.eq(got["dashed"].clone(), json!([false, true]), "고른 버튼은 점선이 아니다");
    a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
    a.check(&mut c, "고른 영역은 고른 것으로 보인다");
}
