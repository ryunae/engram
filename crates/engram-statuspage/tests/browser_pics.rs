//! 그림 다루기(`assets/compose.js`, 2026-12-14). 읽는 화면의 그림을 누르면 메뉴가 뜨고, 단추는 본문의 `![설명|크기](/img/번호)` 글자만 고쳐 저장한다.
//! 고치는 칸 아래에는 그 글의 그림이 작은 줄로 보인다. 본문 문법은 그대로다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::fake::Reply;
use engram_testkit::{Checks, Value, json};

const BODY: &str = "매장 사진\n\n![입구](/img/12)\n\n끝\n\n![](/img/13)\n\n```\n![코드 안](/img/14)\n```";
const SVG: &str =
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200"><rect width="400" height="200" fill="#888"/></svg>"##;

fn page_of(body: &str) -> String {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body}));
    Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42")
}

/// 메뉴 첫 줄(크기)과 둘째 줄의 n 번째 단추.
fn button(row: u8, n: u8) -> String {
    format!(".imenu>div:nth-child({row})>button:nth-child({n})")
}

const SHOWN: &str = r#"(() => { const r = document.querySelector('.imenu').getBoundingClientRect();
  return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight && r.width > 0; })()"#;

#[test]
fn picture_menu_edits_only_the_markdown() {
    let body = RefCell::new(BODY.to_owned());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_pics.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&page_of(&body.borrow()), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            *body.borrow_mut() = got["body"].as_str().unwrap_or_default().to_owned();
            sent.borrow_mut().push(got.clone());
            Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": sent.borrow().len() + 1, "body": got["body"].clone()}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        path if path.starts_with("/img/") => Answer::Reply(Reply::bytes(200, "image/svg+xml", SVG)),
        _ => Answer::Abort,
    });
    p.watch_busy();
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md img");
    let last = |sent: &RefCell<Vec<Value>>| sent.borrow().last().map_or(Value::Null, |v| v["body"].clone());
    let saved = |p: &mut engram_testkit::browser::Page<'_>, n: usize| {
        p.until("본문 저장", |_| sent.borrow().len() == n);
        p.quiet();
        p.wait_shown(".val.md img");
    };

    // 메뉴: 그림을 누르면 뜨고, 고치는 칸은 열리지 않는다
    let mut a = Asserts::default();
    p.click(".val.md img[src=\"/img/12\"]");
    p.wait_shown(".imenu");
    a.eq(
        p.eval("[...document.querySelectorAll('.imenu button')].map(b => b.textContent)"),
        json!(["작게", "보통", "크게", "꽉 차게", "위로", "아래로", "크게 보기", "커버로", "지우기"]),
        "크기 넷과 옮기기, 크게 보기, 커버로, 지우기",
    );
    a.eq(p.eval(SHOWN), json!(true), "메뉴가 화면 안에 다 보인다");
    a.eq(p.eval("document.querySelector('.imenu input').value"), json!("입구"), "설명 칸에 지금 설명");
    a.eq(p.eval("document.querySelector('form.iedit textarea[name=body]').hidden"), json!(true), "고치는 칸은 열리지 않는다");
    p.click(&button(1, 3));
    saved(&mut p, 1);
    a.eq(last(&sent), json!(BODY.replace("![입구]", "![입구|75%]")), "「크게」는 그 그림 글자에 크기만 붙인다");
    a.eq(json!(p.attr(".val.md img[src=\"/img/12\"]", "width")), json!("75%"), "다시 그린 그림에 너비가 붙는다");
    a.eq(json!(p.count(".imenu")), json!(0), "고르면 메뉴가 닫힌다");
    a.check(&mut c, "그림을 눌러 크기를 바꾼다");

    // 설명: 칸에 쓰고 Enter. 대괄호는 빈칸으로 바꿔 그림 글자가 깨지지 않는다
    let mut a = Asserts::default();
    p.click(".val.md img[src=\"/img/12\"]");
    p.wait_shown(".imenu");
    a.eq(json!(p.attr(&button(1, 3), "aria-pressed")), json!("true"), "지금 크기가 눌린 모양");
    p.fill(".imenu input", "가게 [입구]");
    p.press("Enter");
    saved(&mut p, 2);
    let now = BODY.replace("![입구]", "![가게  입구|75%]");
    a.eq(last(&sent), json!(now), "설명만 바뀌고 크기는 남는다");
    a.eq(json!(p.attr(".val.md img[src=\"/img/12\"]", "alt")), json!("가게  입구"), "그림 설명(alt)이 바뀐다");
    a.check(&mut c, "설명을 고친다");

    // 아래로: 빈 줄로 나뉜 다음 덩어리(「끝」)를 넘는다. 맨 위 덩어리 위로는 더 못 간다
    let mut a = Asserts::default();
    p.click(".val.md img[src=\"/img/12\"]");
    p.wait_shown(".imenu");
    p.click(&button(2, 2));
    saved(&mut p, 3);
    let moved = "매장 사진\n\n끝\n\n![가게  입구|75%](/img/12)\n\n![](/img/13)\n\n```\n![코드 안](/img/14)\n```";
    a.eq(last(&sent), json!(moved), "그림 줄이 「끝」 아래로 간다");
    p.click(".val.md img[src=\"/img/13\"]");
    p.wait_shown(".imenu");
    a.eq(p.eval(&format!("document.querySelector('{}').disabled", button(2, 2))), json!(false), "아래에 코드 덩어리가 있어 내릴 수 있다");
    p.click(&button(2, 5));
    saved(&mut p, 4);
    a.eq(
        last(&sent),
        json!("매장 사진\n\n끝\n\n![가게  입구|75%](/img/12)\n\n```\n![코드 안](/img/14)\n```"),
        "「지우기」는 그 그림 줄만 지운다(코드 안 글자는 그림이 아니라 그대로)",
    );
    a.eq(json!(p.count(".val.md img")), json!(1), "화면에 그림이 하나 남는다");
    a.check(&mut c, "그림을 옮기고 지운다");

    // 크게 보기: 누르면 닫힌다. 본문은 보내지 않는다
    let mut a = Asserts::default();
    p.click(".val.md img");
    p.wait_shown(".imenu");
    p.click(&button(2, 3));
    p.wait_for("document.querySelector('dialog.ibig')?.open === true");
    a.eq(p.eval("document.querySelector('dialog.ibig img').getAttribute('src')"), json!("/img/12"), "같은 그림을 크게 띄운다");
    p.click("dialog.ibig");
    p.wait_for("document.querySelector('dialog.ibig').open === false");
    p.click(".val.md img");
    p.wait_shown(".imenu");
    p.press("Escape");
    a.eq(json!(p.count(".imenu")), json!(0), "Esc 로 메뉴를 닫는다");
    a.eq(json!(sent.borrow().len()), json!(4), "보기와 닫기는 저장하지 않는다");
    a.check(&mut c, "크게 보기와 닫기");

    // 고치는 칸 아래 그림 줄: 그 글의 그림만큼 작은 그림이 뜨고, 누르면 글 칸에서 그 글자를 고른다
    let mut a = Asserts::default();
    p.click(".val.md p");
    p.wait_shown("form.iedit .pstrip button");
    a.eq(json!(p.count("form.iedit .pstrip button")), json!(1), "그림 하나에 작은 그림 하나(코드 안 글자는 세지 않는다)");
    p.click("form.iedit .pstrip button");
    a.eq(
        p.eval("(() => { const t = document.querySelector('form.iedit textarea[name=body]'); return [document.activeElement === t, t.value.slice(t.selectionStart, t.selectionEnd)]; })()"),
        json!([true, "![가게  입구|75%](/img/12)"]),
        "작은 그림을 누르면 글 칸이 열린 채 그 그림 글자가 골라진다",
    );
    p.eval("(() => { const t = document.querySelector('form.iedit textarea[name=body]'); t.setRangeText('', t.selectionStart, t.selectionEnd); t.dispatchEvent(new Event('input', {bubbles: true})); })()");
    a.eq(json!(p.visible("form.iedit .pstrip")), json!(false), "그림 글자를 지우면 그림 줄도 사라진다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "고치는 칸 아래 그림 줄");
}

/// 폰 폭(390px): 메뉴가 화면 밖으로 밀리지 않고 단추는 손가락 크기다.
#[test]
fn picture_menu_fits_a_phone() {
    let html = page_of(BODY);
    let mut c = Checks::new("browser_pics.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        path if path.starts_with("/img/") => Answer::Reply(Reply::bytes(200, "image/svg+xml", SVG)),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md img");
    let mut a = Asserts::default();
    p.tap(".val.md img[src=\"/img/13\"]");
    p.wait_shown(".imenu");
    a.eq(p.eval(SHOWN), json!(true), "메뉴가 화면 안에 다 보인다");
    a.eq(
        p.eval("[...document.querySelectorAll('.imenu button')].every(b => b.getBoundingClientRect().height >= 44)"),
        json!(true),
        "단추 높이 44px 이상",
    );
    a.eq(
        p.eval("[...document.querySelectorAll('.imenu button')].every(b => b.getBoundingClientRect().width >= 44)"),
        json!(true),
        "짧은 이름의 단추(위로)도 폭 44px 이상",
    );
    a.eq(p.eval("document.documentElement.scrollWidth <= innerWidth"), json!(true), "가로로 밀리지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "폰 폭에서 그림 메뉴");
}

const GROUP: &str = "글\n\n![가](/img/1)\n![](/img/2)\n![](/img/3)\n\n![입구](/img/4)";
/// 묶음의 칸들이 한 줄에 나란하고 모두 화면 안인가, 캡션 글, 가로 넘침.
const TILES: &str = r#"(() => { const fs = [...document.querySelectorAll('.val.md p.pics.n3 .fig')].map(f => f.getBoundingClientRect());
  return [fs.length, fs.every(r => Math.abs(r.top - fs[0].top) < 1 && r.left >= 0 && r.right <= innerWidth && r.width > 60),
    fs.every((r, k) => !k || r.left >= fs[k - 1].right), document.querySelector('.val.md p.pics.n3 .cap').textContent,
    document.documentElement.scrollWidth <= innerWidth]; })()"#;
/// 커버가 본문 폭을 채우고 화면 안에 있는가.
const COVER: &str = r#"(() => { const i = document.querySelector('.val.md p.cover img'); if (!i) return null; const r = i.getBoundingClientRect(), b = i.closest('.val').getBoundingClientRect();
  return [r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight, r.width >= b.width - 40, r.height >= 120 && r.height <= 280, document.documentElement.scrollWidth <= innerWidth]; })()"#;

/// 묶음·캡션·커버(2b). 연달은 그림은 세 칸으로 나란하고, 「커버로」는 그 그림 글자를 맨 위로 옮겨 cover 를 적는다. 데스크톱과 폰 폭에서 같다.
#[test]
fn picture_groups_and_cover() {
    let mut c = Checks::new("browser_pics.rs");
    for (name, view) in [("데스크톱", View::new(1280, 900)), ("폰 390px", View::new(390, 844).phone())] {
        let body = RefCell::new(GROUP.to_owned());
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut b = common::browser();
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&page_of(&body.borrow()), ""),
            "/edit" if r.method == "POST" => {
                let got = r.json();
                *body.borrow_mut() = got["body"].as_str().unwrap_or_default().to_owned();
                sent.borrow_mut().push(got.clone());
                Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2, "body": got["body"].clone()}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            path if path.starts_with("/img/") => Answer::Reply(Reply::bytes(200, "image/svg+xml", SVG)),
            _ => Answer::Abort,
        });
        p.watch_busy();
        p.goto("http://engram.test/item/42");
        p.wait_shown(".val.md p.pics.n3 img");
        let mut a = Asserts::default();
        a.eq(p.eval(TILES), json!([3, true, true, "가", true]), "세 칸이 한 줄에 나란히 화면 안에 있고 캡션이 보인다");
        a.eq(p.text(".val.md p.pics.n1 .cap"), "입구".to_owned(), "혼자 있는 그림도 설명이 캡션으로 보인다");
        p.eval("document.querySelector('.val.md img[src=\"/img/4\"]').scrollIntoView({block: 'center'})");
        p.click(".val.md img[src=\"/img/4\"]");
        p.wait_shown(".imenu");
        a.eq(p.eval(SHOWN), json!(true), "메뉴가 화면 안에 다 보인다");
        a.eq(p.text(&button(2, 4)), "커버로".to_owned(), "커버로 단추");
        p.click(&button(2, 4));
        p.until("본문 저장", |_| sent.borrow().len() == 1);
        p.quiet();
        p.wait_shown(".val.md p.cover img");
        a.eq(
            sent.borrow()[0]["body"].clone(),
            json!("![입구](/img/4)\n\n글\n\n![가](/img/1)\n![](/img/2)\n![](/img/3)"),
            "그 그림 글자가 맨 위 혼자 한 줄로 간다",
        );
        p.eval("scrollTo(0, 0)");
        a.eq(p.eval(COVER), json!([true, true, true, true]), "커버가 본문 폭을 채우고 화면 안에 있다");
        a.eq(p.eval(TILES), json!([3, true, true, "가", true]), "묶음은 그대로다");
        p.click(".val.md p.cover img");
        p.wait_shown(".imenu");
        a.eq(
            p.eval(&format!("document.querySelector('{}').disabled", button(2, 4))),
            json!(true),
            "이미 커버인 그림은 「커버로」가 꺼져 있다",
        );
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{name}: 묶음과 캡션, 커버로"));
    }
}
