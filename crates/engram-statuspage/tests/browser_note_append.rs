//! 메모를 다른 노트 끝에 붙이기(2026-12-15). 메모 노트의 더 보기 메뉴에서 「다른 노트에 붙이기」 를 누르면 찾기 칸이 열리고,
//! 노트를 고르면 묻지 않고 바로 붙는다(napp). 「되돌리기」 는 붙인 노트의 본문 되돌리기(back)와 메모 복원(restore)을 차례로 보내고,
//! 붙인 노트가 그 뒤에 또 바뀌었으면(back 이 version_conflict) 메모만 살리고 그렇게 알린다.

mod common;

use std::cell::{Cell, RefCell};

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `NOTE_APPEND_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTE_APPEND_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

#[test]
fn memo_is_appended_to_a_note_and_brought_back() {
    let memo = with(
        &said(),
        json!({"id": 7, "kind": "note", "title": "붙일 메모", "tags": ["메모"], "project_id": null, "body_parts": 1, "body_part": 1, "body": "", "version": 3}),
    );
    let w = Web::start(board().set("/item?id=7", memo).set("/links?id=7", no_links()));
    let page = w.body("/item/7");
    let mut c = Checks::new("browser_note_append.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1440, 900), "1440"), (View::new(390, 844).phone(), "390")] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let changed = Cell::new(false);
        let gone = Cell::new(false);
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/7" => Answer::html(&page, ""),
            "/go" => Answer::json(
                200,
                &json!({"items": [{"href": "/item/8", "title": "붙일 곳 노트", "kind": "note"}, {"href": "/item/7", "title": "붙일 메모", "kind": "note"},
                                   {"href": "/item/9", "title": "붙일 할 일", "kind": "task"}]}),
            ),
            "/edit" if r.method == "POST" => {
                let body = r.json();
                sent.borrow_mut().push(body.clone());
                match body["op"].as_str() {
                    Some("napp") => Answer::json(
                        200,
                        &json!({"ok": true, "item": {"id": 7, "version": 4, "status": "cancelled"}, "into": {"id": 8, "version": 6, "was": 5, "title": "붙일 곳 노트"}}),
                    ),
                    Some("back") if gone.get() => Answer::json(404, &json!({"error": "not_found"})),
                    Some("back") if changed.get() => Answer::json(409, &json!({"error": "version_conflict"})),
                    _ => Answer::json(200, &json!({"ok": true, "item": {"id": body["id"], "version": 9}})),
                }
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        for round in ["되돌림", "바뀐 뒤", "없어진 뒤"] {
            sent.borrow_mut().clear();
            changed.set(round == "바뀐 뒤");
            gone.set(round == "없어진 뒤");
            p.goto("https://engram.test/item/7");
            p.wait_shown("details.dmenu summary");
            // 더 보기 메뉴의 「다른 노트에 붙이기」 가 찾기 칸을 연다
            p.click("details.dmenu summary");
            p.wait_shown("button.napp");
            p.click("button.napp");
            p.wait_shown(".panel.napp .nappq");
            a.eq(p.eval("document.activeElement.className"), json!("nappq"), format!("{at} {round}: 찾기 칸에 커서가 간다"));
            p.type_text("붙일");
            p.wait_shown("button.nappgo");
            a.eq(
                p.eval("[...document.querySelectorAll('button.nappgo')].map(b => b.textContent)"),
                json!(["붙일 곳 노트"]),
                format!("{at} {round}: 노트만 보이고 자기 자신은 빠진다"),
            );
            let look = p.eval(
                "(() => { const b = document.querySelector('button.nappgo').getBoundingClientRect(); \
                 return [document.documentElement.scrollWidth <= innerWidth, b.height >= 32, b.right <= innerWidth]; })()",
            );
            a.eq(look, json!([true, true, true]), format!("{at} {round}: 가로로 넘치지 않는다"));
            if round == "되돌림" {
                shot(&mut p, &format!("{at}-찾기"));
            }
            // 칸을 다시 열면 앞의 검색어, 결과, 알림 글이 비어 있다
            p.eval("document.querySelector('.panel.napp .said').textContent = '앞의 알림'");
            p.click("details.dmenu summary");
            p.wait_shown("button.napp");
            p.click("button.napp");
            a.eq(
                p.eval("(() => { const p = document.querySelector('.panel.napp'); return [p.hidden, p.querySelector('.nappq').value, p.querySelectorAll('.nappl > *').length, p.querySelector('.said').textContent, document.activeElement.className]; })()"),
                json!([false, "", 0, "", "nappq"]),
                format!("{at} {round}: 다시 열면 비어 있다"),
            );
            p.type_text("붙일");
            p.wait_shown("button.nappgo");
            // 고르면 묻지 않고 바로 붙이고 「되돌리기」 가 뜬다
            p.click("button.nappgo");
            p.wait_shown("#undo button.undo");
            a.eq(
                sent.borrow().clone(),
                vec![json!({"op": "napp", "id": 7, "version": 3, "to": 8})],
                format!("{at} {round}: 메모와 붙일 노트를 보낸다"),
            );
            a.eq(
                p.eval("document.querySelector('#undo').textContent"),
                json!("'붙일 곳 노트'에 붙였어요. 되돌리기"),
                format!("{at} {round}: 붙였다는 띠"),
            );
            a.ok(
                p.eval("document.documentElement.scrollWidth <= innerWidth") == json!(true),
                format!("{at} {round}: 띠가 떠도 넘치지 않는다"),
            );
            if round == "되돌림" {
                shot(&mut p, &format!("{at}-붙임"));
            }
            p.click("#undo button.undo");
            p.until("되돌리기 두 걸음이 간다", |_| sent.borrow().len() == 3);
            a.eq(
                sent.borrow()[1..].to_vec(),
                vec![json!({"op": "back", "id": 8, "version": 6, "to": 5}), json!({"op": "restore", "id": 7, "version": 4})],
                format!("{at} {round}: 본문 되돌리기 다음에 메모 복원"),
            );
            if round == "되돌림" {
                p.wait_for("document.querySelector('#undo').hidden");
            } else if round == "없어진 뒤" {
                // 붙인 노트가 그 사이 없어졌어도 메모는 살린다
                p.wait_for("document.querySelector('#undo').textContent.startsWith('메모는 되살렸어요')");
                a.eq(
                    p.text("#undo"),
                    "메모는 되살렸어요. 붙인 노트는 그 뒤에 없어졌어요.".to_owned(),
                    format!("{at} {round}: 메모만 살렸다고 알린다"),
                );
            } else {
                // 붙인 노트가 그 뒤에 바뀌었으면 본문은 두고 메모만 살린다
                p.wait_for("document.querySelector('#undo').textContent.startsWith('메모는 되살렸어요')");
                a.eq(
                    p.text("#undo"),
                    "메모는 되살렸어요. 붙인 노트는 그 뒤에 바뀌어서 붙인 글이 그대로 있어요.".to_owned(),
                    format!("{at} {round}: 메모만 살렸다고 알린다"),
                );
            }
        }
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 메모 붙이기"));
    }
}
