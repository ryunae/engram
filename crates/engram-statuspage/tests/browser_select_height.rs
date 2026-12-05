//! 프로젝트를 고르는 칸(`select`)이 옆 입력 칸과 같은 높이여야 한다(2026-11-09).
//! Safari 는 기본 모양의 `select` 에 높이와 여백을 주지 않아, 대시보드 편집기와 할 일 상세에서 프로젝트 칸만 납작했다.
//! 기본 모양을 끄고(`appearance: none`) 화살표를 CSS 로 그린다. 이 시험은 Chrome 이라 Safari 의 납작함은 못 보고,
//! 기본 모양이 꺼졌는지와 높이가 입력 칸과 같은지를 본다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 편집기 틀을 찍어 넣고 「고치기」 폼의 숨은 칸을 연 뒤, 고르기 칸마다 (기본 모양 꺼짐, 같은 폼 첫 글 칸과 높이 차이).
const LOOK: &str = r#"(() => {
  const ed = document.querySelector('#editor');
  if (ed) {
    const li = document.createElement('li');
    li.className = 'ed';
    li.append(ed.content.cloneNode(true));
    (document.querySelector('main ul.log') || document.querySelector('main')).append(li);
    li.querySelector('fieldset').disabled = false;
  }
  for (const el of document.querySelectorAll('main form :is(input,select)[hidden]')) el.hidden = false;
  const out = [];
  for (const s of document.querySelectorAll('main :is(.editor,form) select')) {
    const form = s.closest('.editor,form');
    const text = form.querySelector('input:not([type=checkbox]):not([type=hidden]):not([type=date]):not([type=time])');
    if (!text) continue;
    out.push({
      name: s.name,
      flat: getComputedStyle(s).appearance === 'none',
      gap: Math.round(Math.abs(s.getBoundingClientRect().height - text.getBoundingClientRect().height)),
    });
  }
  return out;
})()"#;

#[test]
fn project_selects_match_text_fields() {
    let task = item(7, "가계부", json!({"project": "가계 부", "project_id": 2}));
    let w = Web::start(board().set("/item?id=7", task).set("/links?id=7", no_links()));
    let mut c = Checks::new("browser_select_height.rs");
    let mut b = common::browser();
    for path in ["/", "/item/7"] {
        let html = w.body(path);
        let mut p = b.page(View::new(1280, 900), move |r: &Req| match r.navigation {
            true => Answer::html(&html, ""),
            false => Answer::Abort,
        });
        p.goto(&format!("http://engram.test{path}"));
        p.wait_shown("main");
        let got = p.eval(LOOK);
        let rows = got.as_array().cloned().unwrap_or_default();
        let mut a = Asserts::default();
        a.ok(rows.iter().any(|r| r["name"] == "project_id"), format!("{path}: 프로젝트 고르기 칸을 못 찾음 {got}"));
        for r in &rows {
            a.eq(r["flat"].clone(), json!(true), format!("{path} {}: 기본 모양을 끈다", r["name"]));
            a.ok(r["gap"].as_i64().unwrap_or(99) <= 1, format!("{path} {}: 입력 칸과 높이가 {}px 다르다", r["name"], r["gap"]));
        }
        a.check(&mut c, format!("{path}: 고르기 칸이 입력 칸과 같은 모양과 높이"));
    }
}

/// 태그 화면 위 도구 줄(2026-11-09): 고르기 17px, 글 칸 22px 에 움푹한 기본 테두리였고 옆 단추와 높이가 달랐다.
const TAGBAR: &str = r#"(() => {
  const bar = document.querySelector('.tagbar');
  if (!bar) return null;
  const h = (el) => Math.round(el.getBoundingClientRect().height);
  const [s, i, b] = ['select', 'input', 'button'].map((q) => bar.querySelector(q));
  return { select: h(s), input: h(i), button: h(b), border: getComputedStyle(i).borderTopStyle };
})()"#;

#[test]
fn tag_bar_controls_match_other_fields() {
    let data = json!({"tags": [{"tag": "메모", "n": 9, "notes": 9, "tasks": 0, "events": 0, "protected": true}], "aliases": [], "ops": []});
    let html = Web::start(board().set("/tags", data)).body("/tags");
    let mut c = Checks::new("browser_select_height.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), move |r: &Req| match r.navigation {
        true => Answer::html(&html, ""),
        false => Answer::Abort,
    });
    p.goto("http://engram.test/tags");
    p.wait_shown("main");
    let got = p.eval(TAGBAR);
    let mut a = Asserts::default();
    a.ok(got.is_object(), format!("도구 줄을 못 찾음 {got}"));
    a.eq(got["border"].clone(), json!("solid"), "글 칸이 기본 모양이 아니다");
    a.eq(got["select"].clone(), got["input"].clone(), format!("고르기와 글 칸 높이 {got}"));
    a.eq(got["button"].clone(), got["input"].clone(), format!("단추와 글 칸 높이 {got}"));
    a.ok(got["input"].as_i64().unwrap_or(0) >= 36, format!("다른 화면 입력 칸(36px)보다 낮다 {got}"));
    a.check(&mut c, "/tags: 도구 줄 칸이 다른 입력 칸과 같은 모양과 높이");
}
