//! 메뉴 묶음, 건너뛰기 링크, 폰에서 누르는 자리의 크기(2026-11-19).
//! 실제 Chrome 에서 메뉴를 끌고, Tab 으로 건너뛰고, 폰 폭에서 손가락이 닿는 높이를 짚어 본다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

/// 메뉴 링크를 다른 묶음 위로 끌면 그대로 있고, 같은 묶음 안에서는 옮겨진다.
const DRAG: &str = r#"(() => {
  const nav = document.querySelector('nav');
  const order = () => [...nav.children].filter(c => c.matches('a:not(.brand)')).map(a => a.getAttribute('href'));
  const fire = (type, el, more = {}) => el.dispatchEvent(Object.assign(new Event(type, {bubbles: true, cancelable: true}), {dataTransfer: {}, ...more}));
  const link = href => nav.querySelector(`:scope > a[href="${href}"]`);
  const start = order(), held = link('/notes');
  fire('dragstart', held);
  fire('dragover', link('/status'), {clientY: link('/status').getBoundingClientRect().top});
  const across = order();
  fire('dragover', link('/tasks'), {clientY: link('/tasks').getBoundingClientRect().top});
  const within = order();
  fire('dragend', held);
  return {start, across, within, heads: [...nav.querySelectorAll(':scope > .h')].map(h => h.textContent)};
})()"#;

/// 누르는 것의 가운데에서 위아래 21px 자리를 짚어도 그것이 잡히는지. 잡히지 않는 것의 이름을 준다.
const SMALL: &str = r#"(async () => {
  const more = document.querySelector('.tabs details.more');
  more.open = true;
  await new Promise(r => setTimeout(r, 300));
  const bad = [];
  for (const el of document.querySelectorAll('.seg a, main .card details > summary, form.note .nt, h1.ttl, .tabs .menu a')) {
    if (!el.getBoundingClientRect().height) continue;
    el.scrollIntoView({block: 'center'});
    const r = el.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
    const hit = dy => el.contains(document.elementFromPoint(x, y + dy));
    if (!el.closest('.menu')) more.open = false;
    if (!(hit(-21) && hit(21))) bad.push(`${el.tagName.toLowerCase()}.${el.className} ${Math.round(r.height)}px`);
    more.open = true;
  }
  return {bad, heads: [...more.querySelectorAll('.menu .h')].map(h => h.textContent),
          side: [...document.querySelectorAll('nav > .h')].filter(h => h.getBoundingClientRect().height).length};
})()"#;

#[test]
fn menu_groups_skip_link_and_phone_targets() {
    let web = Web::start(board());
    let home = web.body(&format!("/?at={AT}"));
    let mut b = common::browser();
    let mut c = Checks::new("browser_nav_groups.rs");

    // 넓은 화면: 묶음 이름과 끌기
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    {
        let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
            "/" if r.navigation => Answer::html(&home, ""),
            "/edit" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({}))
            }
            _ => Answer::Abort,
        });
        p.goto(&format!("http://engram.test/?at={AT}"));
        let mut a = Asserts::default();
        let got = p.eval(DRAG);
        p.until("순서 저장 요청", |_| !sent.borrow().is_empty());
        a.eq(got["heads"].clone(), json!(["기록", "정리", "운영"]), "옆 메뉴에 묶음 이름 셋이 있다");
        a.eq(got["across"].clone(), got["start"].clone(), "다른 묶음 위로 끌면 옮겨지지 않는다");
        let start: Vec<&str> = got["start"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
        let mut want = start.clone();
        want.retain(|h| *h != "/notes");
        want.insert(want.iter().position(|h| *h == "/tasks").unwrap(), "/notes");
        a.eq(got["within"].clone(), json!(want), "같은 묶음 안에서는 끈 자리로 옮겨진다");
        a.eq(sent.borrow()[0].clone(), json!({"op": "order", "name": "nav", "keys": want}), "옮긴 순서를 저장한다(묶음 이름은 빠진다)");
        a.check(&mut c, "메뉴는 묶음 안에서만 끌린다");

        // 건너뛰기 링크: 첫 Tab 에 보이고, 누르면 다음 Tab 이 본문 안으로 간다
        let mut a = Asserts::default();
        a.ok(p.eval("document.querySelector('a.skip').getBoundingClientRect().bottom <= 0") == true, "평소에는 화면 밖에 있다");
        p.press("Tab");
        a.ok(p.eval("document.activeElement.matches('a.skip')") == true, "첫 Tab 이 건너뛰기 링크에 선다");
        p.wait_for("document.activeElement.getBoundingClientRect().top >= 0"); // 초점을 받으면 화면 안으로 내려온다(0.1초)
        p.press("Enter");
        p.wait_for("location.hash === '#main'");
        p.press("Tab");
        a.ok(p.eval("document.querySelector('main').contains(document.activeElement)") == true, "다음 Tab 은 본문 안이다");
        a.check(&mut c, "건너뛰기 링크로 메뉴를 넘어 본문으로 간다");
    }

    // 폰: 보기 전환, 접는 줄, 노트 태그 단추, 큰 제목, 「더보기」 링크는 44px 높이로 눌린다
    let mut a = Asserts::default();
    for path in ["/", "/notes", "/projects", "/project/2", "/bots"] {
        let html = web.body(path);
        let mut p = b.page(View::new(390, 844).phone(), move |r: &Req| if r.navigation { Answer::html(&html, "") } else { Answer::Abort });
        p.goto(&format!("http://engram.test{path}"));
        let got = p.eval(SMALL);
        a.eq(got["bad"].clone(), json!([]), format!("{path}: 44px 보다 낮게 눌리는 것이 없다"));
        a.eq(got["heads"].clone(), json!(["기록", "정리", "운영"]), format!("{path}: '더보기'에 묶음 이름이 있다"));
        a.eq(got["side"].clone(), json!(0), format!("{path}: 옆 메뉴의 묶음 이름은 폰에서 숨는다"));
    }
    a.check(&mut c, "폰에서 누르는 자리가 44px 이상이다");
}

/// 1200px 이상에서 「더보기」를 열면 메뉴가 본문 위로 겹치지 않고, 닫으면 좁은 폭으로 돌아온다.
#[test]
fn wide_more_pushes_the_body() {
    let web = Web::start(board());
    let home = web.body(&format!("/?at={AT}"));
    let mut b = common::browser();
    let mut c = Checks::new("browser_nav_groups.rs");
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/" if r.navigation => Answer::html(&home, ""),
        _ => Answer::Abort,
    });
    p.goto(&format!("http://engram.test/?at={AT}"));
    let mut a = Asserts::default();
    a.ok(p.eval("innerWidth") == json!(1280), "창이 1200px 이상이다");
    let closed = p.rect("nav");
    p.eval("document.querySelector('nav details.navall').open = true");
    let nav = p.rect("nav");
    let main = p.rect("main");
    let nav_right = nav.x + nav.w;
    let main_left = main.x;
    a.ok(nav.w > closed.w, format!("더보기를 열면 메뉴가 넓어진다({} → {})", closed.w, nav.w));
    a.ok(nav_right <= main_left, format!("펼친 메뉴 오른쪽({nav_right})이 본문 왼쪽({main_left})을 넘지 않는다"));
    p.eval("document.querySelector('nav details.navall').open = false");
    let back = p.rect("nav");
    a.ok((back.w - closed.w).abs() < 0.5, format!("닫으면 메뉴 폭이 {}에서 {}로 돌아온다", closed.w, back.w));
    a.check(&mut c, "넓은 화면에서 더보기는 본문을 밀고, 닫으면 좁아진다");
}
