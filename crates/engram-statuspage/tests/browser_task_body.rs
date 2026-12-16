//! 할 일 본문도 노트처럼 그린다(#6241). 옵시디언에서 온 할 일의 위키링크·목록이 글자로 보이지 않고,
//! 누르면 원문 칸이 열리며, 저장하면 새로 그린 본문(`.val.md`)으로 갈아 끼운다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::board3::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

#[test]
fn task_body_renders_and_swaps_after_save() {
    let page = |body: &str| Web::start(task_page_routes(json!({"body": body}))).body("/item/12");
    let (before, after) = (page("[[자료/이름]] 보기\n- 하나\n- 둘\n\n```\n코드\n```"), page("고친 **굵게**"));
    assert!(
        before.contains(r#"<h2>본문 <span class="c"></span></h2><div class="val md" tabindex="0" role="button" aria-label="본문 수정">"#),
        "{before}"
    );
    assert!(before.contains("<li>하나</li>") && !before.contains("[[자료/이름]] 보기</"), "{before}");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_task_body.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/12" => Answer::html(if sent.borrow().is_empty() { &before } else { &after }, ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            Answer::json(200, &json!({"ok": true, "item": {"id": 12, "version": 5, "body": got["body"].clone()}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/12");
    let mut a = Asserts::default();
    p.wait_shown("form.iedit .val.md li");
    // 본문을 눌러도 코드 상자의 「코드 복사」 단추가 눌리지 않는다(label 의 대상은 원문 칸)
    p.wait_shown("form.iedit .val.md button.cpy");
    p.click("form.iedit .val.md li");
    p.wait_shown("form.iedit textarea[name=body]");
    a.eq(p.eval("document.querySelector('form.iedit button.cpy').getAttribute('aria-label')"), json!("코드 복사"), "복사 단추는 그대로");
    p.eval("(() => { const t = document.querySelector('form.iedit textarea[name=body]'); t.value = '고친 **굵게**'; t.dispatchEvent(new Event('input', {bubbles: true})); })()");
    p.blur("form.iedit textarea[name=body]");
    p.until("저장 요청", |_| !sent.borrow().is_empty());
    a.eq(sent.borrow()[0]["body"].clone(), json!("고친 **굵게**"), "원문을 보낸다");
    p.wait_shown("form.iedit .val.md strong");
    a.eq(
        p.eval("document.querySelector('form.iedit .val.md').innerHTML"),
        json!("<p>고친 <strong>굵게</strong></p>"),
        "새로 그린 본문으로 갈아 끼운다",
    );
    a.eq(p.eval("document.querySelector('form.iedit textarea[name=body]').hidden"), json!(true), "원문 칸은 닫힌다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "할 일 본문을 그리고 저장 뒤 갈아 끼운다");
}
