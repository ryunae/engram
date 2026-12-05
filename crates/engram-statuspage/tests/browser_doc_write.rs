//! 노트 본문 쓰는 칸 다듬기(2026-11-22, 크래프트식 노트 편집기 2단계). 읽는 모양을 누르면 같은 글꼴·줄 간격·글 폭의 쓰는 칸이 열리고,
//! 누른 블록(원문 줄 `data-l`)의 누른 글자 자리에 커서가 놓이며, 누른 줄이 화면에서 크게 움직이지 않는다.
//! 터치 기기는 확대를 막으려고 입력칸 글자를 16px 로 두므로 읽는 모양도 16px 로 맞춘다. 쓰는 칸은 안쪽 스크롤 없이 글 길이만큼 늘어난다. 저장하는 동안 노트를 흐리게 하지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

fn body() -> String {
    let mut s = String::from(
        "# 회의 메모\n\n첫 문단은 조금 긴 글입니다. 읽는 화면과 쓰는 칸이 같은 모양인지 봅니다.\n둘째 줄\n\n- [ ] 하나\n- 둘\n",
    );
    for i in 1..=30 {
        s += &format!("\n## 단락 {i}\n\n{i}번째 문단입니다. 글이 길어서 화면 아래로 내려갑니다.\n");
    }
    s + "\n끝 문단 표식"
}

/// 읽는 모양에서 글자 `t` 가 있는 곳을 화면 가운데로 옮기고 그 글자의 왼쪽 가운데 자리를 준다.
fn at(t: &str) -> String {
    format!(
        r#"(() => {{
  const w = document.createTreeWalker(document.querySelector('.val.md'), NodeFilter.SHOW_TEXT);
  let n; while ((n = w.nextNode()) && !n.data.includes({t:?}));
  n.parentElement.scrollIntoView({{block: 'center'}});
  const r = document.createRange(), i = n.data.indexOf({t:?}); r.setStart(n, i); r.setEnd(n, i + 1);
  const b = r.getBoundingClientRect();
  return {{x: b.left + 1, y: b.top + b.height / 2}};
}})()"#
    )
}

const STATE: &str = r#"(() => {
  const t = document.querySelector('form.iedit textarea[name=body]'), v = document.querySelector('.val.md');
  const cs = getComputedStyle(t), vs = getComputedStyle(v);
  return {open: !t.hidden, focused: document.activeElement === t, after: t.value.slice(t.selectionStart, t.selectionStart + 6),
    fs: cs.fontSize === vs.fontSize, lh: cs.lineHeight === vs.lineHeight, inner: t.scrollHeight - t.clientHeight};
})()"#;

/// 커서 줄의 화면 위치. 숨은 상자에 앞 글을 넣어 잰다.
const CARET_Y: &str = r#"(() => {
  const t = document.querySelector('form.iedit textarea[name=body]'), cs = getComputedStyle(t), d = document.createElement('div');
  for (const k of ['boxSizing','width','paddingTop','paddingLeft','paddingRight','borderTopWidth','borderLeftWidth','borderRightWidth','borderStyle','fontFamily','fontSize','lineHeight','overflowWrap','wordBreak']) d.style[k] = cs[k];
  Object.assign(d.style, {position: 'absolute', visibility: 'hidden', whiteSpace: 'pre-wrap'});
  d.textContent = t.value.slice(0, t.selectionStart); const m = document.createElement('span'); m.textContent = '|'; d.append(m);
  document.body.append(d); const y = m.offsetTop + m.offsetHeight / 2; d.remove();
  return t.getBoundingClientRect().top + y;
})()"#;

#[test]
fn doc_body_opens_where_clicked() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body()}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_doc_write.rs");
    let mut b = common::browser();
    for view in [View::new(1280, 800), View::new(390, 760).phone()] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/edit" if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got.clone());
                Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2, "body": got["body"].clone()}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/item/42");
        p.wait_shown(".val.md [data-l]");

        let mut a = Asserts::default();
        for (t, after) in [("모양인지", "모양인지 봅"), ("20번째", "20번째 문"), ("끝 문단", "끝 문단 표")] {
            let pt = p.eval(&at(t));
            let (x, y) = (pt["x"].as_f64().unwrap_or(0.0), pt["y"].as_f64().unwrap_or(0.0));
            p.click_at(x, y);
            p.wait_shown("form.iedit textarea[name=body]");
            let got = p.eval(STATE);
            a.eq(got["open"].clone(), json!(true), format!("{t}: 쓰는 칸이 열린다"));
            a.eq(got["focused"].clone(), json!(true), format!("{t}: 쓰는 칸에 커서"));
            a.eq(got["after"].clone(), json!(after), format!("{t}: 누른 글자 앞에 커서"));
            a.eq(got["fs"].clone(), json!(true), "읽는 모양과 글자 크기가 같다");
            a.eq(got["lh"].clone(), json!(true), "읽는 모양과 줄 간격이 같다");
            a.ok(got["inner"].as_i64().unwrap_or(9) <= 1, format!("{t}: 칸 안에서 스크롤하지 않는다 {got}"));
            let cy = p.eval(CARET_Y).as_f64().unwrap_or(0.0);
            a.ok((cy - y).abs() < 40.0, format!("{t}: 누른 줄이 화면에서 크게 움직이지 않는다 {cy} {y}"));
            p.press("Escape");
            p.wait_shown(".val.md");
        }
        a.check(&mut c, "누른 자리에 커서를 두고 같은 모양으로 연다");

        let mut a = Asserts::default();
        let pt = p.eval(&at("끝 문단"));
        p.click_at(pt["x"].as_f64().unwrap_or(0.0), pt["y"].as_f64().unwrap_or(0.0));
        p.wait_shown("form.iedit textarea[name=body]");
        let tall = p.rect("form.iedit textarea[name=body]").h;
        p.eval("(() => { const t = document.querySelector('form.iedit textarea[name=body]'); t.setSelectionRange(t.value.length, t.value.length); })()");
        p.press("Enter");
        p.press("Enter");
        p.type_text("새 줄");
        let grown = p.rect("form.iedit textarea[name=body]").h;
        a.ok(grown > tall + 20.0, format!("줄을 더하면 칸이 늘어난다 {tall} -> {grown}"));
        a.eq(p.eval(STATE)["inner"].clone(), json!(0), "늘어난 뒤에도 안쪽 스크롤이 없다");
        let dim = "(() => { const f = document.querySelector('form.iedit.doc'); f.setAttribute('aria-busy', 'true'); const o = getComputedStyle(f).opacity; f.setAttribute('aria-busy', 'false'); return o; })()";
        a.eq(p.eval(dim), json!("1"), "저장 중 표시가 노트를 흐리게 하지 않는다");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "쓰는 칸은 글 길이만큼 늘어난다");
    }
}

/// 8천 자씩 쪽으로 나뉜 긴 노트(2026-11-22). 화면이 쪽을 이어 붙여 열므로 뒤쪽 글을 눌러 고쳐도 본문 전체가 저장된다.
#[test]
fn long_note_saves_whole_body() {
    let mut whole = String::new();
    for i in 1..=400 {
        whole += &format!("{i}번째 문단입니다. 긴 노트가 여러 쪽으로 나뉘어도 한 번에 고칩니다.\n\n");
    }
    whole += "꼬리 표식";
    let chars: Vec<char> = whole.chars().collect();
    let parts = chars.len().div_ceil(8000);
    assert!(parts >= 3, "{parts}");
    let part = |n: usize| -> Value {
        let text: String = chars[(n - 1) * 8000..(n * 8000).min(chars.len())].iter().collect();
        with(&said(), json!({"project_id": null, "body": text, "body_parts": parts, "body_part": n}))
    };
    let mut routes = board().set("/item?id=42", part(1)).set("/links?id=42", no_links());
    for n in 2..=parts {
        routes = routes.set(format!("/item?id=42&part={n}"), part(n));
    }
    let html = Web::start(routes).body("/item/42");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_doc_write.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2, "body": got["body"].clone()}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md [data-l]");
    let mut a = Asserts::default();
    let pt = p.eval(&at("꼬리 표식"));
    p.click_at(pt["x"].as_f64().unwrap_or(0.0), pt["y"].as_f64().unwrap_or(0.0));
    p.wait_shown("form.iedit textarea[name=body]");
    a.eq(p.eval(STATE)["after"].clone(), json!("꼬리 표식"), "뒤쪽 글을 누른 자리에 커서");
    p.type_text("고친 ");
    p.blur("form.iedit textarea[name=body]");
    p.until("저장 요청", |_| !sent.borrow().is_empty());
    let got = sent.borrow()[0].clone();
    a.eq(got["op"].clone(), json!("iset"), "노트 고치기로 보낸다");
    let want = whole.replace("꼬리 표식", "고친 꼬리 표식");
    a.eq(got["body"].as_str().map(|s| s.chars().count()), Some(want.chars().count()), "본문 전체를 보낸다");
    a.ok(got["body"].as_str() == Some(want.as_str()), "앞쪽 글이 그대로 남는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "쪽으로 나뉜 긴 노트를 통째로 고친다");
}
