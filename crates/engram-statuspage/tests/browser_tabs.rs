//! 탭 바꾸기(2026-11-27, `/tabs`). 폰 아래 탭 네 자리에 둘 화면을 고른다. 전에는 대시보드·할 일·일정·노트로 굳어 있었다.
//! 저장은 `order` 동작(이름 `tabs`)으로 가고, 같은 화면을 두 번 고르면 보내지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

#[test]
fn phone_tabs_can_be_chosen() {
    let w = Web::start(board());
    let html = w.body("/tabs");
    let mut c = Checks::new("browser_tabs.rs");
    let mut b = common::browser();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let loads = RefCell::new(0);
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/tabs" if r.navigation => {
            *loads.borrow_mut() += 1;
            Answer::html(&html, "")
        }
        "/edit" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true}))
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/tabs");
    p.wait_shown("form.tabset");
    let mut a = Asserts::default();
    let got = p.eval(
        r#"(() => { const f = document.querySelector('form.tabset'), ss = [...f.querySelectorAll('select')], tabs = document.querySelector('.tabs').getBoundingClientRect();
  return {now: ss.map(s => s.value), tall: [...ss, ...f.querySelectorAll('button')].every(x => x.getBoundingClientRect().height >= 44),
    wide: document.documentElement.scrollWidth <= innerWidth, clear: f.querySelector('button[type=submit]').getBoundingClientRect().bottom <= tabs.top,
    msg: getComputedStyle(f.querySelector('.msg')).display}; })()"#,
    );
    a.eq(got["now"].clone(), json!(["/", "/tasks", "/events", "/notes"]), "지금 탭이 골라져 있다");
    a.eq((got["tall"].clone(), got["wide"].clone()), (json!(true), json!(true)), "누르는 것은 44px 이상이고 가로로 넘치지 않는다");
    a.eq((got["clear"].clone(), got["msg"].clone()), (json!(true), json!("none")), "저장 단추가 탭 막대에 가리지 않고 빈 알림 줄은 숨는다");
    let look = p.eval(common::FIELDS_LOOK);
    a.eq((look["bad"].clone(), look["n"].clone()), (json!([]), json!(4)), "드롭다운과 주 단추가 공용 모양이다");

    // 같은 화면을 두 번 고르면 보내지 않고 알린다
    p.eval(r#"(() => { const ss = document.querySelectorAll('form.tabset select'); ss[0].value = '/tasks'; })()"#);
    p.click("form.tabset button[type=submit]");
    p.until("알림", |p| {
        p.eval("document.querySelector('form.tabset .msg').textContent").as_str() == Some("같은 화면을 두 번 골랐습니다.")
    });
    a.eq(sent.borrow().len(), 0, "겹치면 보내지 않는다");

    // 고쳐서 저장하면 고른 차례로 보내고 화면을 다시 읽는다
    p.eval(r#"(() => { const ss = document.querySelectorAll('form.tabset select'); ss[0].value = '/inbox'; ss[3].value = '/'; })()"#);
    p.click("form.tabset button[type=submit]");
    p.until("저장하고 다시 읽는다", |_| sent.borrow().len() == 1 && *loads.borrow() == 2);
    a.eq(
        sent.borrow()[0].clone(),
        json!({"op": "order", "name": "tabs", "keys": ["/inbox", "/tasks", "/events", "/"]}),
        "고른 네 화면을 보낸다",
    );

    p.wait_shown("form.tabset button[data-reset]");
    p.click("form.tabset button[data-reset]");
    p.until("기본값으로", |_| sent.borrow().len() == 2 && *loads.borrow() == 3);
    a.eq(sent.borrow()[1].clone(), json!({"op": "order", "name": "tabs", "keys": []}), "'기본값으로'는 빈 목록을 보낸다");
    drop(p);
    a.check(&mut c, "탭 바꾸기 390px");
}
