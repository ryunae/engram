//! 화면 자판(2026-11-23, `assets/compose.js` 끝). 아이패드·폰에서 글 칸·입력 칸에 커서가 있는 동안 아래 탭 막대를 숨기고,
//! 자판이 화면 아래를 가리면 노트 본문 칸(문서형 노트, 줄 안 편집기)의 커서 줄이 자판 위에 오도록 페이지를 올린다.
//! 시험용 Chrome 에는 화면 자판이 없어서 `visualViewport` 를 흉내 낸 것으로 바꿔 끼우고 높이를 줄여 자판이 올라온 것처럼 한다.
//! 실제 아이패드(크롬 웹 앱, WebKit) 자판에서의 움직임은 따로 봐야 한다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// 아이패드 Air 세로 화면. 1199px 이하라 아래 탭 막대가 선다
const W: u32 = 820;
const H: u32 = 1180;

/// `visualViewport` 를 바꿔 끼운다. `__kb(px)` 로 자판 높이를 정하면 보이는 영역이 그만큼 낮아지고 resize 가 난다
const FAKE_VV: &str = r#"(() => {
  const t = new EventTarget(); let kb = 0;
  Object.defineProperties(t, {
    height: {get: () => document.documentElement.clientHeight - kb}, width: {get: () => innerWidth},
    offsetTop: {get: () => 0}, offsetLeft: {get: () => 0}, pageTop: {get: () => scrollY}, pageLeft: {get: () => scrollX}, scale: {get: () => 1}});
  Object.defineProperty(window, 'visualViewport', {value: t, configurable: true});
  window.__kb = px => { kb = px; t.dispatchEvent(new Event('resize')); };
})()"#;

const STATE: &str = r#"(() => {
  const b = document.body, tabs = document.querySelector('.tabs');
  return {typing: b.classList.contains('typing'), kb: b.classList.contains('kb'), h: b.style.getPropertyValue('--kb'),
    tabs: tabs ? getComputedStyle(tabs).display : null};
})()"#;

/// 커서 줄 아래 끝의 화면 위치(칸이 안에서 스크롤하면 그만큼 뺀다)
fn caret_bottom(sel: &str) -> String {
    format!(
        r#"(() => {{
  const t = document.querySelector({sel:?}), cs = getComputedStyle(t), d = document.createElement('div');
  for (const k of ['boxSizing','width','paddingTop','paddingLeft','paddingRight','borderTopWidth','borderLeftWidth','borderRightWidth','borderStyle','fontFamily','fontSize','lineHeight','overflowWrap','wordBreak']) d.style[k] = cs[k];
  Object.assign(d.style, {{position: 'absolute', visibility: 'hidden', whiteSpace: 'pre-wrap'}});
  d.textContent = t.value.slice(0, t.selectionEnd); const m = document.createElement('span'); m.textContent = '|'; d.append(m);
  document.body.append(d); const y = m.offsetTop + m.offsetHeight; d.remove();
  return t.getBoundingClientRect().top + (parseFloat(cs.borderTopWidth) || 0) + y - t.scrollTop;
}})()"#
    )
}

fn frames(p: &mut Page<'_>) {
    p.eval("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))");
}

fn tap_at(p: &mut Page<'_>, x: f64, y: f64) {
    p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
    p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
}

fn long_body() -> String {
    let mut s = String::from("# 자판 시험\n");
    for i in 1..=40 {
        s += &format!("\n{i}번째 문단입니다. 자판이 올라와도 커서 줄이 보여야 합니다.\n");
    }
    s + "\n끝 문단 표식"
}

#[test]
fn doc_note_caret_stays_above_keyboard() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": long_body()}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_keyboard.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(W, H).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2}})),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(FAKE_VV);
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md [data-l]");
    let mut a = Asserts::default();
    a.eq(p.eval(STATE)["tabs"].clone(), json!("grid"), "처음에는 아래 탭 막대가 보인다");

    // 끝 문단을 손가락으로 누르면 쓰는 칸이 열리고 커서가 그 자리에 놓인다
    let pt = p.eval(
        r#"(() => { const w = document.createTreeWalker(document.querySelector('.val.md'), NodeFilter.SHOW_TEXT); let n;
  while ((n = w.nextNode()) && !n.data.includes('끝 문단')); n.parentElement.scrollIntoView({block: 'center'});
  const r = document.createRange(); r.setStart(n, 0); r.setEnd(n, 1); const b = r.getBoundingClientRect(); return [b.left + 1, b.top + b.height / 2]; })()"#,
    );
    tap_at(&mut p, pt[0].as_f64().unwrap_or(0.0), pt[1].as_f64().unwrap_or(0.0));
    let ta = "form.iedit textarea[name=body]";
    p.wait_shown(ta);
    p.wait_for(&format!("document.activeElement === document.querySelector({ta:?})"));
    frames(&mut p);
    let s = p.eval(STATE);
    a.eq(s["typing"].clone(), json!(true), "쓰는 동안 body.typing");
    a.eq(s["tabs"].clone(), json!("none"), "쓰는 동안 아래 탭 막대를 숨긴다");
    a.eq(s["kb"].clone(), json!(false), "자판이 아직 없으면 kb 가 없다");

    // 자판이 화면 아래 700px 을 가린다. 커서 줄(화면 가운데쯤)이 가려지므로 페이지가 올라가야 한다
    let kb = 700.0;
    let low = f64::from(H) - kb;
    a.ok(p.eval(&caret_bottom(ta)).as_f64().unwrap_or(0.0) > low, "자판을 올리기 전 커서 줄은 자판이 덮을 자리에 있다");
    p.eval(&format!("__kb({kb})"));
    frames(&mut p);
    let s = p.eval(STATE);
    a.eq(s["kb"].clone(), json!(true), "자판이 올라오면 body.kb");
    a.eq(s["h"].clone(), json!("700px"), "자판 높이를 --kb 로 둔다");
    let y = p.eval(&caret_bottom(ta)).as_f64().unwrap_or(9999.0);
    a.ok(y <= low + 1.0 && y > 0.0, format!("자판이 올라오면 커서 줄이 자판 위로 온다 {y} <= {low}"));

    // 끝에서 줄을 더해 가며 써도 커서 줄이 자판 아래로 내려가지 않는다
    p.eval(&format!("(t => t.setSelectionRange(t.value.length, t.value.length))(document.querySelector({ta:?}))"));
    for _ in 0..8 {
        p.press("Enter");
        p.type_text("새 줄");
        frames(&mut p);
    }
    let y = p.eval(&caret_bottom(ta)).as_f64().unwrap_or(9999.0);
    a.ok(y <= low + 1.0 && y > 0.0, format!("끝에 줄을 더해도 커서 줄이 자판 위에 있다 {y} <= {low}"));

    // 칸을 벗어나면 탭 막대가 돌아오고 자판 자리도 걷힌다
    p.blur(ta);
    p.eval("__kb(0)");
    frames(&mut p);
    let s = p.eval(STATE);
    a.eq(s["typing"].clone(), json!(false), "칸을 벗어나면 typing 이 빠진다");
    a.eq(s["kb"].clone(), json!(false), "칸을 벗어나면 kb 가 빠진다");
    a.eq(s["tabs"].clone(), json!("grid"), "칸을 벗어나면 아래 탭 막대가 돌아온다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "문서형 노트 칸의 커서가 자판에 가리지 않고 아래 탭 막대가 숨는다");
}

/// 줄 안 편집기(`li.ed`)의 본문 칸. 칸은 높이가 정해져 있고 안에서 스크롤한다
#[test]
fn row_editor_caret_stays_above_keyboard() {
    let html = Web::start(board()).body("/");
    let mut c = Checks::new("browser_keyboard.rs");
    let mut b = common::browser();
    for touch in [true, false] {
        let html = html.clone();
        let view = if touch { View::new(W, H).phone() } else { View::new(W, H) };
        let mut p = b.page(view, move |r: &Req| match r.pathname() {
            _ if r.navigation => Answer::html(&html, ""),
            _ => Answer::Abort,
        });
        p.init_script(FAKE_VV);
        p.goto("http://engram.test/");
        p.wait_shown("main");
        let mut a = Asserts::default();
        let body = json!((1..=30).map(|i| format!("- {i}번째 줄")).collect::<Vec<_>>().join("\n"));
        p.eval(&format!(
            r#"(() => {{
  const li = document.createElement('li'); li.className = 'ed'; li.append(document.querySelector('#editor').content.cloneNode(true));
  let ul = document.querySelector('main ul.log');
  if (!ul) {{ ul = document.createElement('ul'); ul.className = 'log'; document.querySelector('main').append(ul); }}
  ul.append(li); li.querySelector('fieldset').disabled = false;
  const t = li.querySelector('textarea'); t.value = {body};
  t.scrollIntoView({{block: 'center'}}); t.focus(); t.setSelectionRange(t.value.length, t.value.length); t.scrollTop = t.scrollHeight;
}})()"#
        ));
        frames(&mut p);
        let ta = "li.ed textarea[name=body]";
        let s = p.eval(STATE);
        if !touch {
            a.eq(s["typing"].clone(), json!(false), "마우스 기기에서는 typing 을 달지 않는다");
            a.eq(s["tabs"].clone(), json!("grid"), "마우스 기기에서는 쓰는 동안에도 탭 막대가 그대로다");
            a.eq(p.eval("document.querySelector('#fbar')"), json!(null), "마우스 기기에서는 서식 줄을 달지 않는다");
            a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
            a.check(&mut c, "마우스 기기의 좁은 화면은 그대로");
            continue;
        }
        a.eq(s["tabs"].clone(), json!("none"), "줄 안 편집기에 쓰는 동안 아래 탭 막대를 숨긴다");
        let kb = 600.0;
        let low = f64::from(H) - kb;
        p.eval(&format!("__kb({kb})"));
        frames(&mut p);
        let y = p.eval(&caret_bottom(ta)).as_f64().unwrap_or(9999.0);
        a.ok(y <= low + 1.0 && y > 0.0, format!("줄 안 편집기의 커서 줄이 자판 위로 온다 {y} <= {low}"));
        p.type_text(" 더");
        frames(&mut p);
        let y = p.eval(&caret_bottom(ta)).as_f64().unwrap_or(9999.0);
        a.ok(y <= low + 1.0 && y > 0.0, format!("쓰고 나서도 커서 줄이 자판 위에 있다 {y} <= {low}"));
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "줄 안 편집기의 커서가 자판에 가리지 않는다");
    }
}

/// 서식 줄의 자리와 글 칸 상태
const BAR: &str = r#"(() => {
  const f = document.querySelector('#fbar'), t = document.querySelector('form.iedit textarea[name=body]');
  if (!f || f.hidden) return {shown: false};
  const r = f.getBoundingClientRect(), bs = [...f.querySelectorAll('button')].map(b => b.getBoundingClientRect());
  return {shown: true, top: r.top, bottom: r.bottom, n: bs.length, inside: bs.every(b => b.left >= 0 && b.right <= innerWidth && b.height >= 44 && b.width >= 44),
    page: document.documentElement.scrollWidth, focus: document.activeElement === t};
})()"#;

/// 폰(390px)에서 자판이 올라오면 그 바로 위에 서식 줄이 붙고, 단추가 커서 줄의 표시를 바꾼다(2026-12-14)
#[test]
fn phone_format_bar_sits_above_keyboard() {
    const PW: u32 = 390;
    const PH: u32 = 844;
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": long_body()}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_keyboard.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(PW, PH).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2}})),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(FAKE_VV);
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md [data-l]");
    let mut a = Asserts::default();
    a.eq(p.eval(BAR)["shown"].clone(), json!(false), "쓰기 전에는 서식 줄이 없다");
    let pt = p.eval(
        r#"(() => { const w = document.createTreeWalker(document.querySelector('.val.md'), NodeFilter.SHOW_TEXT); let n;
  while ((n = w.nextNode()) && !n.data.includes('끝 문단')); n.parentElement.scrollIntoView({block: 'center'});
  const r = document.createRange(); r.setStart(n, 0); r.setEnd(n, 1); const b = r.getBoundingClientRect(); return [b.left + 1, b.top + b.height / 2]; })()"#,
    );
    tap_at(&mut p, pt[0].as_f64().unwrap_or(0.0), pt[1].as_f64().unwrap_or(0.0));
    let ta = "form.iedit textarea[name=body]";
    p.wait_shown(ta);
    p.wait_for(&format!("document.activeElement === document.querySelector({ta:?})"));
    let kb = 336.0;
    let low = f64::from(PH) - kb;
    p.eval(&format!("__kb({kb})"));
    frames(&mut p);
    let s = p.eval(BAR);
    a.eq(s["shown"].clone(), json!(true), "글 칸에 쓰는 동안 서식 줄이 보인다");
    a.ok((s["bottom"].as_f64().unwrap_or(0.0) - low).abs() <= 1.0, format!("서식 줄 아래 끝이 자판 위 끝이다 {} = {low}", s["bottom"]));
    a.eq(s["n"].clone(), json!(8), "단추 8개");
    a.eq(s["inside"].clone(), json!(true), "단추가 모두 화면 안이고 44px 이상이다");
    a.eq(s["page"].clone(), json!(PW), "화면이 옆으로 밀리지 않는다");
    let top = s["top"].as_f64().unwrap_or(0.0);
    let y = p.eval(&caret_bottom(ta)).as_f64().unwrap_or(9999.0);
    a.ok(y <= top + 1.0 && y > 0.0, format!("커서 줄이 서식 줄 위에 있다 {y} <= {top}"));

    // 끝에 새 줄을 두고 단추를 손가락으로 누른다. 누를 때마다 마지막 줄을 본다
    p.eval(&format!("(t => t.setSelectionRange(t.value.length, t.value.length))(document.querySelector({ta:?}))"));
    p.press("Enter");
    p.type_text("장보기");
    frames(&mut p);
    let tap = |p: &mut Page<'_>, label: &str| -> String {
        let pt = p.eval(&format!(
            "(() => {{ const r = document.querySelector('#fbar button[aria-label={label:?}]').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()"
        ));
        tap_at(p, pt[0].as_f64().unwrap_or(0.0), pt[1].as_f64().unwrap_or(0.0));
        frames(p);
        p.eval(&format!("document.querySelector({ta:?}).value.split('\\n').pop()")).as_str().unwrap_or("").to_string()
    };
    a.eq(json!(tap(&mut p, "목록")), json!("- 장보기"), "목록");
    a.eq(json!(tap(&mut p, "할 일 상자")), json!("- [ ] 장보기"), "체크");
    a.eq(json!(tap(&mut p, "들여쓰기")), json!("  - [ ] 장보기"), "들여쓰기");
    a.eq(json!(tap(&mut p, "내어쓰기")), json!("- [ ] 장보기"), "내어쓰기");
    a.eq(json!(tap(&mut p, "제목")), json!("## 장보기"), "제목");
    a.eq(json!(tap(&mut p, "제목")), json!("### 장보기"), "제목을 다시 누르면 한 단계 작게");
    a.eq(json!(tap(&mut p, "제목")), json!("장보기"), "세 번째에 표시를 뗀다");
    a.eq(p.eval(BAR)["focus"].clone(), json!(true), "단추를 눌러도 글 칸의 커서가 남는다");
    a.eq(json!(tap(&mut p, "명령 고르기")), json!("/"), "「/」 는 글이 있는 줄이면 아랫줄에 넣는다");
    p.wait_for("(m => !!m && !m.hidden)(document.querySelector('#cmenu'))");
    let m = p
        .eval("(() => { const m = document.querySelector('#cmenu'); return m && !m.hidden ? m.getBoundingClientRect().bottom : null; })()");
    let top = p.eval(BAR)["top"].as_f64().unwrap_or(0.0);
    a.ok(m.as_f64().is_some_and(|y| y <= top + 1.0), format!("명령 창이 열리고 서식 줄을 덮지 않는다 {m} <= {top}"));
    p.press("Backspace");
    a.eq(json!(tap(&mut p, "표 넣기")), json!("|  |  |"), "표는 빈 줄에 바로 넣는다");
    a.ok(
        p.eval(&format!("document.querySelector({ta:?}).value.endsWith('장보기\\n| 칸 | 칸 |\\n|---|---|\\n|  |  |')")) == json!(true),
        "표 머리 줄과 구분 줄",
    );
    let y = p.eval(&caret_bottom(ta)).as_f64().unwrap_or(9999.0);
    let top = p.eval(BAR)["top"].as_f64().unwrap_or(0.0);
    a.ok(y <= top + 1.0 && y > 0.0, format!("넣은 뒤에도 커서 줄이 서식 줄 위에 있다 {y} <= {top}"));

    // 자판만 내리고 커서는 남는다(아이폰, 2026-12-18). 아래 탭이 돌아오고 서식 줄이 숨는다. 칸을 다시 누르면 자판과 서식 줄이 돌아온다
    p.eval("__kb(0)");
    frames(&mut p);
    let s = p.eval(STATE);
    a.eq(p.eval(BAR)["shown"].clone(), json!(false), "자판을 내리면 커서가 남아도 서식 줄이 숨는다");
    a.eq(s["typing"].clone(), json!(false), "자판을 내리면 커서가 남아도 typing 이 빠진다");
    a.eq(s["tabs"].clone(), json!("grid"), "자판을 내리면 아래 탭 막대가 돌아온다");
    a.eq(p.eval(&format!("document.activeElement === document.querySelector({ta:?})")), json!(true), "커서는 글 칸에 남아 있다");
    p.eval(&format!("__kb({kb})"));
    frames(&mut p);
    let s = p.eval(STATE);
    a.eq(p.eval(BAR)["shown"].clone(), json!(true), "자판이 다시 올라오면 서식 줄이 돌아온다");
    a.eq(s["tabs"].clone(), json!("none"), "자판이 다시 올라오면 아래 탭 막대가 숨는다");

    p.blur(ta);
    p.eval("__kb(0)");
    frames(&mut p);
    a.eq(p.eval(BAR)["shown"].clone(), json!(false), "칸을 벗어나면 서식 줄이 사라진다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "폰 자판 위 서식 줄");
}
