//! 봇이 한 일 화면 「론도 연결」 켜고 끄기(2026-12-29). 실제 Chrome 에서 돌린다.
//! 단추를 누르면 바로 모양이 바뀌고 동작 door 를 보낸다. 실패하면 모양을 되돌리고 그 줄에 적는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

fn bots_page(on: bool) -> String {
    let st = json!({"on": on, "marked": 14, "tokens": [{"label": "rondo"}], "last_read": format!("{AT}T09:58:00+09:00"), "reads": 3});
    let w = Web::start(board().set(bots_api(AT), day_feed(&bots())).set("/rondo", st));
    w.clock(Some(&format!("{AT}T12:00:00+09:00")));
    let (code, html) = w.get("/bots");
    assert_eq!(code, 200, "{html}");
    html
}

#[test]
fn door_switch_sends_door_and_rolls_back_when_it_fails() {
    let html = bots_page(true);
    let mut c = Checks::new("browser_rondo_door.rs");
    let mut b = common::browser();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let answer: RefCell<u16> = RefCell::new(500);
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/bots" => Answer::html(&html, ""),
        "/edit" => {
            sent.borrow_mut().push(r.json());
            Answer::json(*answer.borrow(), &json!({"error": "down"}))
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/bots");
    let sw = "#rondo-door button.sw[role=switch]";
    p.wait_shown(sw);
    let mut a = Asserts::default();
    a.eq(p.attr(sw, "aria-checked"), Some("true".to_owned()), "켜짐으로 그린다");
    let size = p.eval(&format!(
        "(() => {{ const r = document.querySelector({sw:?}).getBoundingClientRect(); return [r.width >= 44, r.height >= 44]; }})()"
    ));
    a.eq(size, json!([true, true]), "누르는 자리는 44px 이상");
    p.click(sw);
    p.wait_for(&format!(
        "!document.querySelector({sw:?}).disabled && document.querySelector('#rondo-door small').textContent === '바꾸지 못했어요'"
    ));
    a.eq(sent.borrow().last().cloned(), Some(json!({"op": "door", "on": false})), "끄기를 보낸다");
    a.eq(p.attr(sw, "aria-checked"), Some("true".to_owned()), "실패하면 켜짐으로 되돌린다");
    a.check(&mut c, "론도 연결 단추가 door 를 보내고 실패하면 되돌린다");
}
