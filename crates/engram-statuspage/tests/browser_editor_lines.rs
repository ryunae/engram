//! 편집기 본문 칸의 줄 간격(2026-11-22). 아이패드에서 대시보드·할 일 편집기의 본문에 Enter 를 치면 둘째 줄부터 줄 사이가 크게 벌어졌다.
//! 칸 줄(`.editor .fld`)은 이름표를 칸 높이(`--ctl`)에 맞추려고 줄 높이를 크게 두고 마지막 자식만 `normal` 로 되돌렸는데,
//! 글 칸 도우미(`compose.js`)가 본문 칸 뒤에 미리보기 칸(`.pv`)과 「미리보기·그림」 줄(`.cbar`)을 붙이면서 본문 칸이 마지막 자식이 아니게 됐다.
//! 그래서 본문 칸이 큰 줄 높이를 물려받았다. 이름표(`.m`) 말고는 모두 `normal` 이어야 한다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 편집기 틀을 찍어 넣고 본문 칸에 들어가 도우미 줄을 붙인 뒤, (도우미 줄이 붙었는지, 글자 크기 대비 줄 높이, 줄 수를 늘릴 때 한 줄 높이).
const LOOK: &str = r#"(() => {
  const ed = document.querySelector('#editor');
  const li = document.createElement('li');
  li.className = 'ed';
  li.append(ed.content.cloneNode(true));
  (document.querySelector('main ul.log') || document.querySelector('main')).append(li);
  li.querySelector('fieldset').disabled = false;
  const t = li.querySelector('textarea[name=body]');
  t.focus();
  const cs = getComputedStyle(t), fs = parseFloat(cs.fontSize);
  const lh = cs.lineHeight === 'normal' ? fs * 1.3 : parseFloat(cs.lineHeight);
  t.style.resize = 'none'; t.style.height = 'auto'; t.rows = 1; t.style.minHeight = '0';
  t.value = 'a'; const one = t.scrollHeight;
  t.value = 'a\nb\nc'; const three = t.scrollHeight;
  return { bar: !!t.parentNode.querySelector(':scope>.cbar'), ratio: Math.round(lh / fs * 100) / 100, line: Math.round((three - one) / 2 / fs * 100) / 100 };
})()"#;

#[test]
fn editor_body_keeps_normal_line_height() {
    let w = Web::start(board());
    let html = w.body("/");
    let mut c = Checks::new("browser_editor_lines.rs");
    let mut b = common::browser();
    for view in [View::new(1280, 900), View::new(1180, 820)] {
        let html = html.clone();
        let mut p = b.page(view, move |r: &Req| match r.navigation {
            true => Answer::html(&html, ""),
            false => Answer::Abort,
        });
        p.goto("http://engram.test/");
        p.wait_shown("main");
        let got = p.eval(LOOK);
        let mut a = Asserts::default();
        a.eq(got["bar"].clone(), json!(true), "본문 칸 뒤에 도우미 줄이 붙는다");
        a.ok(got["ratio"].as_f64().unwrap_or(9.0) < 1.8, format!("본문 칸 줄 높이가 글자의 1.8배보다 작다 {got}"));
        a.ok(got["line"].as_f64().unwrap_or(9.0) < 1.8, format!("줄을 늘려도 한 줄이 글자의 1.8배보다 작다 {got}"));
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "편집기 본문 칸은 줄 간격이 보통이다");
    }
}
