//! 노트 본문의 꾸민 블록(2026-11-22, 크래프트식 노트 편집기 3단계). 마크다운으로 적은 알림 상자(`> [!tip] 제목`),
//! 접는 문단(`> [!note]- 제목`), 한 줄에 홀로 있는 `[[이름]]` 카드를 브라우저가 상자로 그린다.
//! 접는 문단의 제목을 누르면 펼치기만 하고 쓰는 칸은 열지 않는다. 상자 안 글을 누르면 누른 줄에서 쓰는 칸이 열린다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const BODY: &str = "첫 문단\n\n> [!tip] 팁 제목\n> 상자 안 글\n\n> [!warning]- 접은 제목\n> 숨은 글\n\n[[위키 B]]\n\n끝 문단";

const STATE: &str = r#"(() => {
  const q = s => document.querySelector(s), bg = s => getComputedStyle(q(s)).backgroundColor;
  const card = q('.val.md .wcard a');
  return {tip: bg('.val.md .co-tip') !== 'rgba(0, 0, 0, 0)', warn: bg('.val.md details.co-warn') !== bg('.val.md .co-tip'),
    closed: !q('.val.md details.co').open && !q('.val.md details.co p').checkVisibility(), card: card.getAttribute('href'), flex: getComputedStyle(card).display,
    tall: card.getBoundingClientRect().height >= 32, editing: !q('form.iedit textarea[name=body]').hidden};
})()"#;

#[test]
fn styled_blocks_draw_and_fold() {
    let link = json!({"id": 150, "kind": "related", "label": "관련", "props": {}, "item": {"id": 50, "kind": "note", "title": "위키 B", "status": "active"}});
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": BODY}));
    let routes = board().set("/item?id=42", note).set("/links?id=42", json!({"out": [link], "in": []}));
    let html = Web::start(routes).body("/item/42");
    let mut c = Checks::new("browser_doc_blocks.rs");
    let mut b = common::browser();
    for view in [View::new(1280, 800), View::new(390, 760).phone()] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/item/42");
        p.wait_shown(".val.md .wcard");

        let mut a = Asserts::default();
        let got = p.eval(STATE);
        a.eq(got["tip"].clone(), json!(true), "알림 상자에 바탕색");
        a.eq(got["warn"].clone(), json!(true), "주의 상자는 팁과 색이 다르다");
        a.eq(got["closed"].clone(), json!(true), "- 로 적은 접는 문단은 닫혀 있다");
        a.eq(got["card"].clone(), json!("/item/50"), "홀로 있는 [[이름]] 은 그 노트로 가는 카드");
        a.eq(got["flex"].clone(), json!("flex"), "카드는 한 줄 상자");
        a.eq(got["tall"].clone(), json!(true), "카드는 누르기 쉬운 높이");
        a.eq(got["editing"].clone(), json!(false), "처음엔 읽는 모양");
        a.check(&mut c, "꾸민 블록을 상자로 그린다");

        let mut a = Asserts::default();
        p.click(".val.md details.co>summary");
        let got = p.eval(STATE);
        a.eq(p.eval("document.querySelector('.val.md details.co').open"), json!(true), "제목을 누르면 펼친다");
        a.eq(got["editing"].clone(), json!(false), "펼치기만 하고 쓰는 칸은 열지 않는다");
        p.click(".val.md .co-tip>p:last-child");
        p.wait_shown("form.iedit textarea[name=body]");
        let line = "(() => { const t = document.querySelector('form.iedit textarea[name=body]'); const s = t.value.lastIndexOf('\\n', t.selectionStart - 1) + 1; return t.value.slice(s, t.value.indexOf('\\n', s)); })()";
        a.eq(p.eval(line), json!("> 상자 안 글"), "상자 안 글을 누르면 그 줄에서 연다");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "접는 문단은 눌러서 펼치고 상자는 눌러서 고친다");
    }
}
