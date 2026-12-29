//! 봇 묶음 화면의 「묶음 되돌리기」(2026-12-29). 실제 Chrome 에서 돌린다.
//! 첫 누름은 단추를 「한 번 더 누르면 되돌려요」로 바꾸기만 하고, 두 번째에 동작 set_revert 를 보낸다.
//! 실패하면 단추를 제자리로 되돌리고 그 카드에 까닭을 적는다. 되면 다시 읽어 되돌린 모양을 보인다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

fn set_html(reverted: bool) -> String {
    let at = |hm: &str| format!("{AT}T{hm}:00+09:00");
    let one = json!({"id": 12, "actor": "mybot", "why": "주간 정리", "source": null, "started_at": at("08:00"), "last_at": at("08:30"),
        "reverted_at": if reverted { json!(at("12:00")) } else { Value::Null }, "reverted_by": if reverted { json!("user") } else { Value::Null },
        "live": false, "can_revert": !reverted, "kept": [], "links": [],
        "items": [{"item_id": 7, "title": "가계부", "kind": "task", "status": "todo", "version": 1, "made": true, "fields": [], "at": at("08:30")}]});
    let w = Web::start(board().set("/set?id=12", one));
    w.clock(Some(&format!("{AT}T12:00:00+09:00")));
    let (code, html) = w.get("/sets/12");
    assert_eq!(code, 200, "{html}");
    html
}

#[test]
fn set_revert_asks_twice_and_rolls_back_when_it_fails() {
    let (live, done) = (set_html(false), set_html(true));
    let mut c = Checks::new("browser_sets.rs");
    let mut b = common::browser();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let answer: RefCell<(u16, Value)> = RefCell::new((409, json!({"error": "set_reverted"})));
    let reverted = RefCell::new(false);
    let mut p = b.page(View::new(360, 800).phone(), |r: &Req| match r.pathname() {
        "/sets/12" => Answer::html(if *reverted.borrow() { &done } else { &live }, ""),
        "/edit" => {
            sent.borrow_mut().push(r.json());
            let (code, body) = answer.borrow().clone();
            if code == 200 {
                *reverted.borrow_mut() = true;
            }
            Answer::json(code, &body)
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/sets/12");
    let btn = "button[data-set]";
    p.wait_shown(btn);
    let mut a = Asserts::default();
    let size = p.eval(&format!(
        "(() => {{ const r = document.querySelector({btn:?}).getBoundingClientRect(); return [r.width >= 44, r.height >= 44]; }})()"
    ));
    a.eq(size, json!([true, true]), "누르는 자리는 44px 이상");
    p.click(btn);
    a.eq(p.text(btn), "한 번 더 누르면 되돌려요".to_owned(), "첫 누름은 묻기만 한다");
    a.eq(p.eval(&format!("document.querySelector({btn:?}).classList.contains('sure')")), json!(true), "위험색으로 채운다");
    a.eq(sent.borrow().len(), 0, "첫 누름은 보내지 않는다");
    p.click(btn);
    p.wait_for(&format!(
        "!document.querySelector({btn:?}).disabled && document.querySelector('#set-head .said').textContent === '이미 되돌린 묶음이에요. 새로 고침해 주세요.'"
    ));
    a.eq(sent.borrow().last().cloned(), Some(json!({"op": "set_revert", "set_id": 12})), "묶음 번호를 set_id 로 보낸다");
    a.eq(p.text(btn), "묶음 되돌리기".to_owned(), "실패하면 단추를 제자리로");
    a.eq(p.eval(&format!("document.querySelector({btn:?}).classList.contains('sure')")), json!(false), "실패하면 위험색을 뗀다");
    *answer.borrow_mut() = (200, json!({"id": 12, "items": 1, "links": 0, "kept": []}));
    p.click(btn);
    p.click(btn);
    p.wait_for(&format!(
        "!document.querySelector({btn:?}) && document.querySelector('#set-head').textContent.includes('되돌림 | 12:00 | user')"
    ));
    a.eq(sent.borrow().len(), 2, "되면 한 번 더 보내지 않는다");
    a.check(&mut c, "묶음 되돌리기는 두 번 눌러 set_revert 를 보내고, 실패하면 되돌리고 까닭을 적고, 되면 다시 읽는다");
}
