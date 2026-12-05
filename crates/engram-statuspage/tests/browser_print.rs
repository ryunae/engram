//! 인쇄 모양(2026-11-27). 노트를 종이나 PDF 로 낼 때 글만 남는다: 메뉴·단추·입력 칸이 빠지고, 어두운 화면에서도
//! 흰 바탕에 검은 글자이고, 접어 둔 문단은 펼쳐진다. 화면 모양은 그대로다. 원고 이어 보기의 인쇄는 `browser_write.rs`.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const BODY: &str = "# 회의 메모\n\n첫 문단입니다. [바깥 링크](https://a.b) 를 봅니다.\n\n> [!note]- 접는 문단\n> 접힌 글\n\n- [ ] 할 일\n\n```\ncode\n```\n";

/// 화면에 보이는 것. 접힌 문단은 높이로 잰다(펼치면 안쪽 글만큼 커진다).
const SEEN: &str = r#"(() => {
  const shown = s => { const e = document.querySelector(s); return !!e && e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden'; };
  const cs = s => getComputedStyle(document.querySelector(s));
  const fold = document.querySelector('.md details.co');
  return {
    nav: shown('nav'), menu: shown('.dmenu'), body: shown('.val.md p'), title: shown('h1.ttl'), links: shown('section.card.note'),
    left: Math.round(document.querySelector('main').getBoundingClientRect().left),
    ink: cs('.val.md p').color, paper: cs('body').backgroundColor,
    url: getComputedStyle(document.querySelector('.val.md a'), '::after').content,
    fold: fold.open ? null : Math.round(fold.getBoundingClientRect().height),
  };
})()"#;

#[test]
fn note_prints_as_text_only() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": BODY}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_print.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md [data-l]");

    let mut a = Asserts::default();
    let screen = p.eval(SEEN);
    a.eq(
        (screen["nav"].clone(), screen["menu"].clone(), screen["body"].clone()),
        (json!(true), json!(true), json!(true)),
        "화면에는 메뉴와 본문이 다 있다",
    );
    a.ok(screen["left"].as_i64().unwrap_or(0) > 40, format!("화면에서는 본문이 메뉴 옆이다 {screen}"));
    a.eq(screen["url"].clone(), json!("none"), "화면에서는 링크 뒤에 주소를 적지 않는다");
    let closed = screen["fold"].as_i64().unwrap_or(0);

    for scheme in ["light", "dark"] {
        p.call("Emulation.setEmulatedMedia", json!({"media": "print", "features": [{"name": "prefers-color-scheme", "value": scheme}]}));
        let got = p.eval(SEEN);
        a.eq((got["nav"].clone(), got["menu"].clone()), (json!(false), json!(false)), format!("{scheme}: 메뉴와 더 보기가 빠진다"));
        a.eq(
            (got["title"].clone(), got["body"].clone(), got["links"].clone()),
            (json!(true), json!(true), json!(true)),
            format!("{scheme}: 제목, 본문, 연결은 남는다"),
        );
        a.eq(got["left"].clone(), json!(0), format!("{scheme}: 본문이 종이 왼쪽 끝부터다"));
        a.eq(
            (got["ink"].clone(), got["paper"].clone()),
            (json!("rgb(0, 0, 0)"), json!("rgb(255, 255, 255)")),
            format!("{scheme}: 흰 바탕에 검은 글자"),
        );
        a.eq(got["url"].clone(), json!("\" (https://a.b)\""), format!("{scheme}: 바깥 링크는 주소를 같이 적는다"));
        a.ok(got["fold"].as_i64().unwrap_or(0) > closed + 10, format!("{scheme}: 접힌 문단을 펼쳐 찍는다 {closed} -> {got}"));
        a.eq(p.eval("[...document.querySelectorAll('main button, main input:not([type=checkbox]), main textarea, main select')].filter(e => e.getClientRects().length).length"), json!(0), format!("{scheme}: 단추와 입력 칸이 없다"));
        a.ok(p.visible(".md li.task input"), format!("{scheme}: 본문의 할 일 상자는 남는다"));
    }
    p.call("Emulation.setEmulatedMedia", json!({"media": "", "features": []}));
    // 접는 문단은 닫히는 움직임이 끝나야 제 높이다
    p.wait_for(&format!("Math.round(document.querySelector('.md details.co').getBoundingClientRect().height) === {closed}"));
    a.eq(p.eval(SEEN), screen, "인쇄를 끝내면 화면 모양이 그대로다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "노트 인쇄는 글만 남긴다");
}
