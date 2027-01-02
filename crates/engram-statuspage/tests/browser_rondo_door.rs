//! 봇이 한 일 화면 「오케스트레이터 연결」 켜고 끄기(2026-12-29). 실제 Chrome 에서 돌린다.
//! 단추를 누르면 바로 모양이 바뀌고 동작 door 를 보낸다. 실패하면 모양을 되돌리고 그 줄에 적는다.
//! 그 아래 접은 「오케스트레이터가 읽는 기억」은 펼치면 줄마다 그 기억으로 가는 링크이고 폰에서도 옆으로 넘치지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

fn bots_page(on: bool) -> String {
    let st = json!({"on": on, "marked": 14, "tokens": [{"label": "rondo"}], "last_read": format!("{AT}T09:58:00+09:00"), "reads": 3});
    let long = "아주 긴 제목이 붙은 기억도 폰 폭 안에서 줄을 바꿔 옆으로 넘치지 않아야 한다".repeat(2);
    let mems = json!({"total": 14, "items": [
        {"id": 41, "title": "배포는 맥에서만", "tags": ["지식", "론도", "운영"]},
        {"id": 40, "title": long, "tags": ["지식", "론도"]}]});
    let w = Web::start(
        board()
            .set(bots_api(AT), day_feed(&bots()))
            .set("/rondo", st)
            .set("/rondo/memories", mems)
            .set(
                "/pm",
                json!({"on": on, "projects": 9, "tokens": [{"id": 5, "actor": "pm", "last_used_at": format!("{AT}T10:20:00+09:00")}]}),
            )
            .set("/pm/waiting", json!({"on": on, "ready": true, "count": 2, "error": null, "room": null})),
    );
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
    // PM 연결 단추는 같은 부품이고 제 동작을 보낸다
    *answer.borrow_mut() = 500;
    let pm = "#pm-door button.sw[role=switch]";
    p.click(pm);
    p.wait_for(&format!(
        "!document.querySelector({pm:?}).disabled && document.querySelector('#pm-door small').textContent === '바꾸지 못했어요'"
    ));
    a.eq(sent.borrow().last().cloned(), Some(json!({"op": "pm_door", "on": false})), "PM 끄기를 보낸다");
    a.check(&mut c, "오케스트레이터 연결 단추가 door 를 보내고 실패하면 되돌린다");
}

#[test]
fn memories_fold_opens_into_link_rows() {
    let html = bots_page(false);
    let mut c = Checks::new("browser_rondo_door.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(360, 800).phone(), |r: &Req| match r.pathname() {
        "/bots" => Answer::html(&html, ""),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/bots");
    let fold = "#rondo-door details#rondo-mems";
    p.wait_shown(&format!("{fold}>summary"));
    let mut a = Asserts::default();
    a.eq(p.eval(&format!("document.querySelector({fold:?}).open")), json!(false), "처음에는 접혀 있다");
    p.click(&format!("{fold}>summary"));
    p.wait_shown(&format!("{fold} a.lr"));
    let got = p.eval(&format!(
        "(() => {{ const rows = [...document.querySelectorAll('{fold} a.lr')]; return [rows.map(a => a.getAttribute('href')), \
         rows.every(a => a.getBoundingClientRect().height >= 44), document.documentElement.scrollWidth <= innerWidth]; }})()"
    ));
    a.eq(got, json!([["/item/41", "/item/40"], true, true]), "펼치면 기억마다 링크 줄, 누르는 자리 44px 이상, 옆으로 넘치지 않는다");
    a.eq(p.eval(&format!("document.querySelector('{fold} p.m').textContent")), json!("외 12개"), "줄로 못 보인 기억은 수만");
    a.check(&mut c, "오케스트레이터가 읽는 기억 접기가 펼쳐지고 줄이 기억으로 간다");
}
