//! 줄 안 편집기(`li.ed`)의 미리보기 목록(2026-11-23). 할 일 줄 모양(`ul.log li` 는 칸 세 개짜리 grid)이
//! 편집기 안 본문(`.md`)의 목록 항목에도 걸려, 미리보기를 누르면 목록 글이 좁은 첫 칸에 갇혀 한두 글자씩 세로로 쪼개졌다.
//! 줄 모양은 `ul.log` 의 바로 아래 줄에만 건다. 목록 항목이 편집기 폭만큼 넓고 한 줄로 서는지 실제 Chrome 에서 본다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const BODY: &str = "- 트리니티 B63R4W 15:30~16:25 1688-8686\n- 제주항공 UEKRHW 08:20~09:15 1599-1500";
const HTML: &str = "<ul><li>트리니티 B63R4W 15:30~16:25 1688-8686</li><li>제주항공 UEKRHW 08:20~09:15 1599-1500</li></ul><p><a href=\"https://a.b\">링크</a></p>";

/// 편집기 틀을 할 일 줄 사이(`ul.log` 안 `li.ed`)에 찍어 넣고 본문 칸에 글을 넣는다.
fn setup() -> String {
    format!(
        r#"(() => {{
  const ed = document.querySelector('#editor');
  const li = document.createElement('li');
  li.className = 'ed';
  li.append(ed.content.cloneNode(true));
  let ul = document.querySelector('main ul.log');
  if (!ul) {{ ul = document.createElement('ul'); ul.className = 'log'; document.querySelector('main').append(ul); }}
  ul.append(li);
  li.querySelector('fieldset').disabled = false;
  const t = li.querySelector('textarea');
  t.value = {body};
  t.focus();
  t.scrollIntoView({{ block: 'center' }});
  return !!li.querySelector('.pvb');
}})()"#,
        body = json!(BODY)
    )
}

const SHAPE: &str = r#"(() => {
  const v = document.querySelector('li.ed .pv'), w = v.getBoundingClientRect().width;
  // line-height 가 normal 이면 글자 크기로 줄 높이를 잡는다. 24px 로 두면 두 줄(36px)이 딱 1.5 라 소수점 오차로 1 이나 2 로 갈렸다
  const lh = parseFloat(getComputedStyle(v).lineHeight) || parseFloat(getComputedStyle(v).fontSize) * 1.2;
  const li = [...v.querySelectorAll('li')].map(l => {
    const r = l.getBoundingClientRect(), s = getComputedStyle(l);
    return { display: s.display, wide: r.width > w * 0.7, lines: Math.round(r.height / lh) };
  });
  const a = getComputedStyle(v.querySelector('a'));
  return { li, link: a.display };
})()"#;

#[test]
fn preview_list_in_row_editor_is_not_squeezed() {
    let html = Web::start(board()).body("/");
    let mut c = Checks::new("browser_preview_list.rs");
    let mut b = common::browser();
    // 폰 폭에서는 한 항목이 두 줄로 접히는 게 자연스럽다. 쪼개지면 항목마다 스무 줄이 넘는다.
    for (view, lines) in [(View::new(1440, 900), 1), (View::new(390, 844), 2)] {
        let html = html.clone();
        let mut p = b.page(view, move |r: &Req| match r.pathname() {
            _ if r.navigation => Answer::html(&html, ""),
            "/preview" if r.method == "POST" => Answer::json(200, &json!({"html": HTML})),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/");
        p.wait_shown("main");
        let mut a = Asserts::default();
        a.eq(p.eval(&setup()), json!(true), "편집기 본문 칸에 미리보기 단추가 생긴다");
        p.click("li.ed .pvb");
        p.wait_for("!document.querySelector('li.ed .pv').hidden");
        let one = json!({"display": "list-item", "wide": true, "lines": lines});
        a.eq(p.eval(SHAPE), json!({"li": [one, one], "link": "inline"}), "목록 항목은 할 일 줄 모양을 받지 않고 편집기 폭으로 선다");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "줄 안 편집기의 미리보기 목록이 세로로 쪼개지지 않는다");
    }
}
