//! 링크 미리보기(2026-12-08). 노트 본문의 다른 노트 링크에 마우스를 올려 잠깐 두면 그 노트의 제목, 종류, 본문 앞부분이 링크 아래
//! 작은 칸에 뜬다. 칸이나 링크를 떠나면 닫히고, 키보드 초점으로도 뜨며 Esc 로 닫는다. 터치 화면(hover:none)에서는 뜨지 않는다.
//! 같은 링크는 브라우저가 기억해 서버에 한 번만 묻는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

fn routes() -> Routes {
    let note = with(
        &said(),
        json!({"body": "앞 [[이어진 글]] 뒤\n\n그냥 [다른 글](/item/9) 도 있다", "body_parts": 1, "body_part": 1, "project_id": null}),
    );
    board()
        .set("/item?id=42", note)
        .set(
            "/links?id=42",
            json!({"out": [{"id": 1, "kind": "mention", "label": "언급", "props": {},
                            "item": {"id": 7, "kind": "note", "title": "이어진 글", "status": "active", "aliases": []}}], "in": []}),
        )
        .set("/item?id=7", item(7, "이어진 글", json!({"kind": "note", "status": "active", "body_parts": 1, "body": "미리 본문 **굵게**"})))
        .set("/links?id=7", no_links())
        .set(
            "/item?id=9",
            item(
                9,
                "다른 글",
                json!({"kind": "task", "status": "todo", "body_parts": 1,
                 "body": format!("할 일 본문\n\n{}\n\n{}", "긴 줄 ".repeat(60), "더 긴 줄 ".repeat(50))}),
            ),
        )
        .set("/links?id=9", no_links())
}

const BOX: &str = r#"(() => { const b = document.querySelector('.peek'); if (!b) return null; const r = b.getBoundingClientRect();
  const a = document.querySelector('.docbody a[href="/item/7"]').getBoundingClientRect();
  return {text: b.textContent, top: r.top - a.bottom, inside: r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight,
    role: b.getAttribute('role'), aria: document.querySelector('[aria-describedby="peek"]')?.getAttribute('href') ?? null}; })()"#;

#[test]
fn link_peek_opens_on_hover_and_focus() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_peek.rs");
    let mut b = common::browser();
    let asked: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/42" if r.navigation => Answer::html(&w.body(r.path()), ""),
        "/peek" => {
            asked.borrow_mut().push(r.path().to_owned());
            let (code, body) = w.get(r.path());
            Answer::json(code, &serde_json::from_str::<Value>(&body).unwrap_or(Value::Null))
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".docbody a[href=\"/item/7\"]");
    let mut a = Asserts::default();
    p.hover(".docbody a[href=\"/item/7\"]");
    p.wait_shown(".peek");
    let got = p.eval(BOX);
    a.ok(
        got["text"].as_str().is_some_and(|t| t.contains("이어진 글") && t.contains("메모") && t.contains("미리 본문 굵게")),
        format!("제목, 종류, 본문 {got}"),
    );
    a.ok(got["top"].as_f64().is_some_and(|d| (0.0..=16.0).contains(&d)), format!("링크 바로 아래 {got}"));
    a.eq(
        (got["inside"].clone(), got["role"].clone(), got["aria"].clone()),
        (json!(true), json!("tooltip"), json!("/item/7")),
        "화면 안, 설명 칸",
    );
    // 칸 안으로 옮겨도 닫히지 않는다
    p.hover(".peek a");
    p.eval("new Promise(r => setTimeout(r, 500))");
    a.ok(!p.eval(BOX).is_null(), "칸 위에서는 열려 있다");
    p.mouse_move(1200.0, 780.0, 3);
    p.wait_for("!document.querySelector('.peek')"); // 떠나면 닫힌다
    p.hover(".docbody a[href=\"/item/7\"]");
    p.wait_shown(".peek");
    p.mouse_move(1200.0, 780.0, 3);
    p.wait_for("!document.querySelector('.peek')"); // 다시 닫힌다
    a.eq(asked.borrow().clone(), vec!["/peek?id=7".to_owned()], "같은 링크는 한 번만 묻는다");
    // 기다리는 사이(0.35초 전)에 떠나면 칸이 잠깐이라도 뜨지 않는다. 같은 링크라 답은 이미 있다
    p.eval("window.__flash = 0; new MutationObserver(m => { if (document.querySelector('.peek')) __flash++ }).observe(document.body, {childList: true})");
    p.hover(".docbody a[href=\"/item/7\"]");
    p.eval("new Promise(r => setTimeout(r, 250))");
    p.mouse_move(1200.0, 780.0, 1);
    p.eval("new Promise(r => setTimeout(r, 700))");
    a.eq(p.eval("__flash"), json!(0), "기다리는 사이에 떠나면 뜨지 않는다");
    p.focus(".docbody a[href=\"/item/9\"]");
    p.wait_shown(".peek");
    let got = p.eval("document.querySelector('.peek').textContent");
    a.ok(got.as_str().is_some_and(|t| t.contains("다른 글") && t.contains("할 일 본문")), format!("초점으로도 뜬다 {got}"));
    p.press("Escape");
    p.wait_for("!document.querySelector('.peek')"); // Esc 로 닫힌다
    // 본문 밖 링크(연결 카드)에는 뜨지 않는다
    p.hover(".card a[href=\"/item/7\"]");
    p.eval("new Promise(r => setTimeout(r, 700))");
    a.ok(p.eval(BOX).is_null(), "본문 밖 링크에는 뜨지 않는다");
    drop(p);
    a.check(&mut c, "1280px 마우스와 초점");

    // 창이 낮아 링크 위아래 어디에도 칸이 다 들어가지 않으면 칸을 화면 안(8px 안쪽)에 묶는다
    let mut p = b.page(View::new(1280, 300), |r: &Req| match r.pathname() {
        "/item/42" if r.navigation => Answer::html(&w.body(r.path()), ""),
        "/peek" => {
            let (code, body) = w.get(r.path());
            Answer::json(code, &serde_json::from_str::<Value>(&body).unwrap_or(Value::Null))
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".docbody a[href=\"/item/9\"]");
    p.eval(
        "(() => { const a = document.querySelector('.docbody a[href=\"/item/9\"]'); scrollBy(0, a.getBoundingClientRect().top - 130); })()",
    );
    p.hover(".docbody a[href=\"/item/9\"]");
    p.wait_shown(".peek");
    let got = p.eval(
        "(() => { const r = document.querySelector('.peek').getBoundingClientRect(), a = document.querySelector('.docbody a[href=\"/item/9\"]').getBoundingClientRect(); \
         return {top: r.top, bottom: r.bottom, high: innerHeight, link: a.top, tall: r.height}; })()",
    );
    let mut a = Asserts::default();
    a.ok(
        got["top"].as_f64().is_some_and(|t| t >= 8.0) && got["bottom"].as_f64() <= got["high"].as_f64().map(|h| h - 8.0),
        format!("낮은 창에서도 칸이 화면 안 {got}"),
    );
    drop(p);
    a.check(&mut c, "1280x300 낮은 창");

    let asked: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/item/42" if r.navigation => Answer::html(&w.body(r.path()), ""),
        "/peek" => {
            asked.borrow_mut().push(r.path().to_owned());
            Answer::Abort
        }
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".docbody a[href=\"/item/7\"]");
    p.hover(".docbody a[href=\"/item/7\"]");
    p.eval("new Promise(r => setTimeout(r, 800))");
    let mut a = Asserts::default();
    a.ok(p.eval(BOX).is_null(), "터치 화면에서는 뜨지 않는다");
    drop(p);
    a.eq(asked.into_inner(), Vec::<String>::new(), "터치 화면에서는 묻지 않는다");
    a.check(&mut c, "390px 터치");
}
