//! 블록 손잡이(2026-12-14, `assets/compose.js`). 노트 읽는 화면의 블록 옆 손잡이로 위로, 아래로, 복제, 지우기, 종류 바꾸기를 하고
//! 끌어서 옮긴다. 단추는 마크다운 본문의 줄 묶음만 바꿔 지금 저장 길(`/edit`)로 보낸다. 손잡이는 마우스 기기에만 달고(좁은 창 390px 포함), 터치 기기에는 「블록 옮기기」 단추를 켠 동안만 블록을 눌러 같은 창을 연다.

mod common;

use std::cell::{Cell, RefCell};

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::fake::Reply;
use engram_testkit::{Checks, Value, json};

const BODY: &str = "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n## 메모\n\n끝 문단";

/// 손잡이들이 화면 안에 있고 제 블록의 첫 줄 높이에 있는가
const HANDLES: &str = r#"(() => {
  const va = document.querySelector('.val.md'), bs = [...va.querySelectorAll('[data-l]')], hs = [...va.querySelectorAll('.bhs .bhb')];
  return {n: hs.length, blocks: bs.length, page: document.documentElement.scrollWidth, w: innerWidth,
    inside: hs.every(h => { const r = h.getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth && r.width > 0; }),
    lined: hs.every((h, i) => Math.abs(h.getBoundingClientRect().top - bs[i].getBoundingClientRect().top) <= 2)};
})()"#;

const MENU: &str = r#"(() => {
  const m = document.querySelector('#bmenu'); if (!m || m.hidden) return null; const r = m.getBoundingClientRect();
  return {inside: r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight, items: [...m.querySelectorAll('li:not([hidden])')].map(l => l.textContent)};
})()"#;

/// 가운데 자리. 화면이 자리를 잡는 동안(연결 칸이 늦게 뜬다) 누르면 옆 블록을 누르게 되므로 두 번 재서 같을 때까지 기다린다
fn center(p: &mut Page<'_>, js: &str) -> (f64, f64) {
    let read = |p: &mut Page<'_>| {
        let v = p.eval(&format!(
            "(() => {{ const r = ({js}).getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()"
        ));
        (v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0))
    };
    let mut at = read(p);
    for _ in 0..20 {
        p.idle(60);
        let now = read(p);
        if now == at {
            break;
        }
        at = now;
    }
    at
}

#[test]
fn block_handle_moves_copies_deletes_and_retypes() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": BODY}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_block_handle.rs");
    let mut b = common::browser();
    for (view, name) in [(View::new(1280, 800), "데스크톱 블록 손잡이"), (View::new(390, 760), "좁은 창 390px 블록 손잡이")]
    {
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
        let mut a = Asserts::default();
        // 블록: 0 제목, 1 첫 문단, 2 사과, 3 배, 4 메모, 5 끝 문단. (블록, 고를 글, 저장될 본문)
        let cases = [
            (1, "아래로", "# 장보기\n\n- 사과\n\n첫 문단\n둘째 줄\n\n- 배\n\n## 메모\n\n끝 문단"),
            (3, "위로", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 배\n- 사과\n\n## 메모\n\n끝 문단"),
            (5, "위로", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n끝 문단\n\n## 메모"),
            (2, "복제", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 사과\n- 배\n\n## 메모\n\n끝 문단"),
            (1, "복제", "# 장보기\n\n첫 문단\n둘째 줄\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n## 메모\n\n끝 문단"),
            (4, "지우기", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n끝 문단"),
            (5, "할 일로 바꾸기", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n## 메모\n\n- [ ] 끝 문단"),
            (4, "글로 바꾸기", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n메모\n\n끝 문단"),
            (3, "제목으로 바꾸기", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n\n## 배\n\n## 메모\n\n끝 문단"),
        ];
        for (n, pick, want) in cases {
            p.goto("http://engram.test/item/42");
            p.wait_shown(".val.md [data-l]");
            p.wait_for("document.querySelectorAll('.val.md .bhs .bhb').length > 0");
            if n == 1 && pick == "아래로" {
                let s = p.eval(HANDLES);
                a.eq(s["n"].clone(), json!(6), "블록마다 손잡이 하나");
                a.eq(s["inside"].clone(), json!(true), "손잡이가 화면 안에 있다");
                a.eq(s["lined"].clone(), json!(true), "손잡이가 제 블록 첫 줄 높이에 있다");
                a.eq(s["page"].clone(), s["w"].clone(), "화면이 옆으로 밀리지 않는다");
            }
            sent.borrow_mut().clear();
            let at = center(&mut p, &format!("document.querySelectorAll('.val.md .bhs .bhb')[{n}]"));
            p.click_at(at.0, at.1);
            p.wait_for("(m => !!m && !m.hidden)(document.querySelector('#bmenu'))");
            let m = p.eval(MENU);
            a.eq(m["inside"].clone(), json!(true), format!("{pick}: 창이 화면 안에 있다"));
            a.eq(
                p.eval("document.querySelector('form.iedit textarea[name=body]').hidden"),
                json!(true),
                "손잡이를 눌러도 쓰는 칸은 열리지 않는다",
            );
            let item = format!("[...document.querySelectorAll('#bmenu li:not([hidden])')].find(l => l.textContent === {pick:?})");
            let at = center(&mut p, &item);
            p.click_at(at.0, at.1);
            if pick == "지우기" {
                a.eq(json!(sent.borrow().len()), json!(0), "지우기는 한 번 눌러서는 지우지 않는다");
                let at = center(&mut p, "document.querySelector('#bmenu li[data-k=del]')");
                p.click_at(at.0, at.1);
            }
            p.until("저장 요청", |_| !sent.borrow().is_empty());
            a.eq(sent.borrow()[0]["body"].clone(), json!(want), format!("{n}번 블록 {pick}"));
        }
        // 맨 위 블록에는 「위로」 가 없고, 표나 코드처럼 글이 아닌 블록은 종류를 바꾸지 않는다(여기서는 제목 블록의 창만 본다)
        p.goto("http://engram.test/item/42");
        p.wait_for("document.querySelectorAll('.val.md .bhs .bhb').length > 0");
        let at = center(&mut p, "document.querySelectorAll('.val.md .bhs .bhb')[0]");
        p.click_at(at.0, at.1);
        p.wait_for("(m => !!m && !m.hidden)(document.querySelector('#bmenu'))");
        a.ok(!p.eval(MENU)["items"].as_array().is_some_and(|v| v.contains(&json!("위로"))), "맨 위 블록에는 위로가 없다");
        p.press("Escape");
        a.eq(p.eval(MENU), json!(null), "Esc 로 창을 닫는다");
        {
            // 끝 문단 손잡이를 끌어 첫 문단 위에 놓는다
            sent.borrow_mut().clear();
            let from = center(&mut p, "document.querySelectorAll('.val.md .bhs .bhb')[5]");
            let to = p.eval("document.querySelectorAll('.val.md [data-l]')[1].getBoundingClientRect().top + 2").as_f64().unwrap_or(0.0);
            p.mouse_move(from.0, from.1, 1);
            p.mouse_down();
            p.mouse_move(from.0, to, 8);
            a.eq(json!(p.count(".val.md .bhl")), json!(1), "끄는 동안 놓을 자리 줄이 보인다");
            p.mouse_up();
            p.until("끌어 옮긴 저장 요청", |_| !sent.borrow().is_empty());
            a.eq(
                sent.borrow()[0]["body"].clone(),
                json!("# 장보기\n\n끝 문단\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n## 메모"),
                "끌어서 옮기기",
            );
            a.eq(p.eval(MENU), json!(null), "끌고 나서 창이 뜨지 않는다");
        }
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, name);
    }

    // 터치 기기에는 손잡이 대신 「블록 옮기기」 단추만 있다. 꺼져 있으면 글 첫머리를 눌러도 지금처럼 쓰는 칸이 열린다
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2, "body": got["body"].clone()}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    const BODY_HIDDEN: &str = "document.querySelector('form.iedit textarea[name=body]').hidden";
    let block = |n: usize| format!("document.querySelectorAll('.val.md [data-l]')[{n}]");
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md [data-l]");
    p.wait_shown(".btog");
    let mut a = Asserts::default();
    a.eq(json!(p.count(".val.md .bhs")), json!(0), "터치 기기에는 손잡이가 없다");
    let s = p.eval(
        r#"(() => { const r = document.querySelector('.btog').getBoundingClientRect(), v = document.querySelector('.val.md').getBoundingClientRect();
  return {inside: r.left >= 0 && r.right <= innerWidth && r.height >= 40, above: r.bottom <= v.top, page: document.documentElement.scrollWidth, w: innerWidth}; })()"#,
    );
    a.eq(s["inside"].clone(), json!(true), "단추가 화면 안에 있고 손가락으로 누를 만하다");
    a.eq(s["above"].clone(), json!(true), "단추가 본문 글을 가리지 않는다");
    a.eq(s["page"].clone(), s["w"].clone(), "화면이 옆으로 밀리지 않는다");
    let at = center(&mut p, &block(1));
    tap_at(&mut p, 18.0, at.1);
    p.wait_shown("form.iedit textarea[name=body]");
    a.eq(p.eval(MENU), json!(null), "꺼져 있으면 창이 뜨지 않는다");

    // 켜고 블록을 누르면 쓰는 칸 대신 창이 뜬다. 글 첫머리를 눌러도 같다
    let cases = [
        (1, "아래로", "# 장보기\n\n- 사과\n\n첫 문단\n둘째 줄\n\n- 배\n\n## 메모\n\n끝 문단"),
        (3, "위로", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 배\n- 사과\n\n## 메모\n\n끝 문단"),
        (4, "지우기", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n끝 문단"),
        (5, "할 일로 바꾸기", "# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n## 메모\n\n- [ ] 끝 문단"),
    ];
    for (n, pick, want) in cases {
        p.goto("http://engram.test/item/42");
        p.wait_shown(".btog");
        p.tap(".btog");
        p.wait_for("document.querySelector('.btog').getAttribute('aria-pressed') === 'true'");
        sent.borrow_mut().clear();
        let at = center(&mut p, &block(n));
        tap_at(&mut p, if n == 1 { 18.0 } else { at.0 }, at.1);
        p.wait_for("(m => !!m && !m.hidden)(document.querySelector('#bmenu'))");
        let m = p.eval(MENU);
        a.eq(m["inside"].clone(), json!(true), format!("터치 {pick}: 창이 화면 안에 있다"));
        if n == 1 {
            let clear =
                format!("document.querySelector('#bmenu').getBoundingClientRect().top >= {}.getBoundingClientRect().bottom", block(n));
            a.eq(p.eval(&clear), json!(true), "아래에 자리가 있으면 창이 고른 블록을 가리지 않는다");
        }
        a.eq(p.eval(BODY_HIDDEN), json!(true), "켠 동안에는 블록을 눌러도 쓰는 칸이 열리지 않는다");
        a.eq(p.eval("document.documentElement.scrollWidth === innerWidth"), json!(true), "창이 떠도 화면이 옆으로 밀리지 않는다");
        let item = format!("[...document.querySelectorAll('#bmenu li:not([hidden])')].find(l => l.textContent === {pick:?})");
        let at = center(&mut p, &item);
        tap_at(&mut p, at.0, at.1);
        if pick == "지우기" {
            a.eq(json!(sent.borrow().len()), json!(0), "터치 지우기도 한 번 눌러서는 지우지 않는다");
            let at = center(&mut p, "document.querySelector('#bmenu li[data-k=del]')");
            tap_at(&mut p, at.0, at.1);
        }
        p.until("터치 저장 요청", |_| !sent.borrow().is_empty());
        a.eq(sent.borrow()[0]["body"].clone(), json!(want), format!("터치 {n}번 블록 {pick}"));
    }
    // 저장하고 본문이 다시 그려져도 켜진 채다. 창의 「옮기기 끝」 으로 끄면 다시 쓰는 칸이 열린다.
    // 창은 저장 뒤에도 옮긴 블록 곁에 떠 있으므로(2026-12-15) 블록을 다시 누르지 않고 그 창에서 끈다
    p.wait_for("document.querySelector('form.iedit textarea[name=body]').sending !== 1");
    p.idle(300);
    a.eq(p.attr(".btog", "aria-pressed"), Some("true".to_owned()), "저장 뒤에도 켜져 있다");
    p.wait_for("(m => !!m && !m.hidden)(document.querySelector('#bmenu'))");
    let at = center(&mut p, "document.querySelector('#bmenu li[data-k=off]')");
    tap_at(&mut p, at.0, at.1);
    p.wait_for("document.querySelector('.btog').getAttribute('aria-pressed') === 'false'");
    a.eq(p.eval(MENU), json!(null), "끄면 창이 닫힌다");
    a.eq(p.eval(BODY_HIDDEN), json!(true), "끄는 누름으로 쓰는 칸이 열리지 않는다");
    let at = center(&mut p, &block(0));
    tap_at(&mut p, 18.0, at.1);
    p.wait_shown("form.iedit textarea[name=body]");
    // 터치로 그린 뒤 마우스 기기로 바뀌어 본문을 다시 그리면 단추를 걷고 손잡이를 단다(둘이 같이 보이지 않는다)
    p.goto("http://engram.test/item/42");
    p.wait_shown(".btog");
    p.tap(".btog");
    p.call("Emulation.setTouchEmulationEnabled", json!({"enabled": false}));
    p.call("Emulation.setDeviceMetricsOverride", json!({"width": 390, "height": 760, "deviceScaleFactor": 1, "mobile": false}));
    p.wait_for("!matchMedia('(pointer:coarse)').matches");
    p.eval("(v => v.replaceWith(v.cloneNode(true)))(document.querySelector('.val.md'))");
    p.wait_for("document.querySelectorAll('.val.md .bhs .bhb').length > 0");
    a.eq(json!(p.count(".btog")), json!(0), "마우스로 바뀌면 단추가 남지 않는다");
    a.eq(p.eval("document.body.classList.contains('bon')"), json!(false), "켜 둔 것도 꺼진다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "터치 기기 블록 옮기기 단추");
}

/// 손가락으로 그 자리를 누른다
fn tap_at(p: &mut Page<'_>, x: f64, y: f64) {
    p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
    p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
}

/// `n` 번 손잡이를 눌러 창에서 `pick` 을 고른다(지우기는 두 번 누른다)
fn choose(p: &mut Page<'_>, n: usize, pick: &str) {
    p.wait_for("document.querySelectorAll('.val.md .bhs .bhb').length > 0");
    let at = center(p, &format!("document.querySelectorAll('.val.md .bhs .bhb')[{n}]"));
    p.click_at(at.0, at.1);
    p.wait_for("(m => !!m && !m.hidden)(document.querySelector('#bmenu'))");
    let item = format!("[...document.querySelectorAll('#bmenu li:not([hidden])')].find(l => l.textContent === {pick:?})");
    let at = center(p, &item);
    p.click_at(at.0, at.1);
    if pick == "지우기" {
        let at = center(p, "document.querySelector('#bmenu li[data-k=del]')");
        p.click_at(at.0, at.1);
    }
}

/// 안쪽 목록 항목은 손잡이 없이 부모 항목과 같이 움직이고, 블록 뒤의 각주 정의는 앞 블록을 옮기거나 지워도 제자리에 남는다
#[test]
fn block_handle_keeps_nested_items_and_footnote_definitions_whole() {
    const NESTED: &str = "- 하나\n  - 둘\n- 셋\n\n가[^a]\n\n[^a]: 설명\n\n끝";
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": NESTED}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_block_handle.rs");
    let mut b = common::browser();
    for (view, name) in
        [(View::new(1280, 800), "데스크톱 안쪽 항목과 각주 정의"), (View::new(390, 760), "좁은 창 390px 안쪽 항목과 각주 정의")]
    {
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
        let mut a = Asserts::default();
        // 블록: 0 하나(안쪽 둘 포함), 1 셋, 2 가, 3 끝. 각주 정의 줄은 블록이 아니다
        let cases = [
            (0, "아래로", "- 셋\n- 하나\n  - 둘\n\n가[^a]\n\n[^a]: 설명\n\n끝"),
            (0, "지우기", "- 셋\n\n가[^a]\n\n[^a]: 설명\n\n끝"),
            (0, "복제", "- 하나\n  - 둘\n- 하나\n  - 둘\n- 셋\n\n가[^a]\n\n[^a]: 설명\n\n끝"),
            (2, "지우기", "- 하나\n  - 둘\n- 셋\n\n[^a]: 설명\n\n끝"),
            (2, "위로", "- 하나\n  - 둘\n\n가[^a]\n\n- 셋\n\n[^a]: 설명\n\n끝"),
            (3, "위로", "- 하나\n  - 둘\n- 셋\n\n끝\n\n가[^a]\n\n[^a]: 설명"),
        ];
        for (n, pick, want) in cases {
            p.goto("http://engram.test/item/42");
            p.wait_shown(".val.md [data-l]");
            p.wait_for("document.querySelectorAll('.val.md .bhs .bhb').length > 0");
            if n == 0 && pick == "아래로" {
                let s = p.eval(
                    r#"(() => { const va = document.querySelector('.val.md'), hs = [...va.querySelectorAll('.bhs .bhb')],
  bs = [...va.querySelectorAll(':scope>[data-l],:scope>ul>[data-l]')];
  return {n: hs.length, all: va.querySelectorAll('[data-l]').length, page: document.documentElement.scrollWidth, w: innerWidth,
    inside: hs.every(h => { const r = h.getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth && r.width > 0 && r.top >= 0 && r.bottom <= innerHeight; }),
    lined: hs.every((h, i) => Math.abs(h.getBoundingClientRect().top - bs[i].getBoundingClientRect().top) <= 2)}; })()"#,
                );
                a.eq(s["all"].clone(), json!(5), "안쪽 항목에도 줄 번호는 있다");
                a.eq(s["n"].clone(), json!(4), "손잡이는 맨 바깥 블록에만");
                a.eq(s["inside"].clone(), json!(true), "손잡이가 화면 안에 있다");
                a.eq(s["lined"].clone(), json!(true), "손잡이가 제 블록 첫 줄 높이에 있다");
                a.eq(s["page"].clone(), s["w"].clone(), "화면이 옆으로 밀리지 않는다");
            }
            sent.borrow_mut().clear();
            choose(&mut p, n, pick);
            p.until("저장 요청", |_| !sent.borrow().is_empty());
            a.eq(sent.borrow()[0]["body"].clone(), json!(want), format!("{n}번 블록 {pick}"));
        }
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, name);
    }
}

/// 저장이 실패해도 손잡이가 잠긴 채로 남지 않는다. 「취소」로 글을 되돌리면 다시 쓸 수 있다
#[test]
fn block_handle_works_again_after_a_failed_save() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": BODY}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_block_handle.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            match sent.borrow().len() {
                1 => Answer::json(500, &json!({"error": "db_error"})),
                _ => Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2, "body": got["body"].clone()}})),
            }
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    let mut a = Asserts::default();
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md [data-l]");
    choose(&mut p, 1, "아래로");
    p.until("실패하는 저장 요청", |_| sent.borrow().len() == 1);
    p.wait_shown("form.iedit button[data-cell=back]");
    // 저장 안 된 글이 칸에 남아 있는 동안에는 화면과 글이 달라 손잡이가 보내지 않는다
    choose(&mut p, 1, "아래로");
    p.idle(300);
    a.eq(json!(sent.borrow().len()), json!(1), "저장 안 된 글 위에 또 보내지 않는다");
    let at = center(&mut p, "document.querySelector('form.iedit button[data-cell=back]')");
    p.click_at(at.0, at.1);
    p.wait_for("(t => t.value === t.defaultValue)(document.querySelector('form.iedit textarea[name=body]'))");
    choose(&mut p, 5, "위로");
    p.until("취소 뒤 저장 요청", |_| sent.borrow().len() == 2);
    a.eq(
        sent.borrow()[1]["body"].clone(),
        json!("# 장보기\n\n첫 문단\n둘째 줄\n\n- 사과\n- 배\n\n끝 문단\n\n## 메모"),
        "실패 뒤에도 손잡이가 움직인다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "저장 실패 뒤 블록 손잡이");
}

/// 긴 글에서 폰으로 블록을 옮겨도 화면이 튀지 않는다(2026-12-15). 저장하고 본문을 다시 그린 뒤에도 옮긴 블록은 누르기 전과 같은 화면 높이에 있고,
/// 창은 그 블록 곁에 다시 떠서 연달아 누를 수 있고, 쓰는 칸이나 다른 요소로 초점이 가지 않는다
#[test]
fn phone_block_move_keeps_the_block_where_it_was_on_screen() {
    let join = |ps: &[String]| format!("# 긴 글\n\n{}", ps.join("\n\n"));
    let mut ps: Vec<String> =
        (1..=40).map(|i| if i % 4 == 0 { format!("문단 {i:02}\n둘째 줄\n셋째 줄") } else { format!("문단 {i:02}") }).collect();
    // (블록 번호, 고를 글, 그 뒤 옮긴 블록의 번호). 블록 0 은 제목, k 는 k 번째 문단이다
    let steps = [
        (20, "아래로", Some(21)),
        (21, "아래로", Some(22)),
        (22, "위로", Some(21)),
        (21, "복제", Some(21)),
        (21, "할 일로 바꾸기", Some(21)),
        (21, "지우기", None),
    ];
    let render = |body: &str| {
        let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body}));
        Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42")
    };
    let mut pages = vec![(join(&ps), render(&join(&ps)))];
    for (n, pick, _) in steps {
        let i = n - 1;
        match pick {
            "아래로" => ps.swap(i, i + 1),
            "위로" => ps.swap(i, i - 1),
            "복제" => ps.insert(i, ps[i].clone()),
            "할 일로 바꾸기" => ps[i] = format!("- [ ] {}", ps[i]),
            _ => drop(ps.remove(i)),
        }
        pages.push((join(&ps), render(&join(&ps))));
    }
    // 지운 뒤 21번 블록을 아래로 두 번 더 옮긴다(저장 중 연타, 그 뒤 이어 누르기)
    for i in [20, 21] {
        ps.swap(i, i + 1);
        pages.push((join(&ps), render(&join(&ps))));
    }
    let now = RefCell::new(pages[0].1.clone());
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let (hold, fail, version) = (Cell::new(false), Cell::new(false), Cell::new(1));
    let mut c = Checks::new("browser_block_handle.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&now.borrow(), ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            if fail.get() {
                return Answer::json(500, &json!({"error": "internal"}));
            }
            if let Some((_, html)) = pages.iter().find(|(body, _)| got["body"] == json!(body)) {
                *now.borrow_mut() = html.clone();
            }
            version.set(version.get() + 1);
            let reply = Reply::json(200, &json!({"ok": true, "item": {"id": 42, "version": version.get(), "body": got["body"].clone()}}));
            if hold.get() { Answer::Hold(reply) } else { Answer::Reply(reply) }
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    let block = |n: usize| format!("document.querySelectorAll('.val.md [data-l]')[{n}]");
    const STATE: &str = r#"(() => { const a = document.activeElement, m = document.querySelector('#bmenu'), open = !!m && !m.hidden;
  return {y: scrollY, active: a ? a.tagName + '.' + a.className : '', menu: open, typing: document.body.classList.contains('typing'),
    body_hidden: document.querySelector('form.iedit textarea[name=body]').hidden, menu_top: open ? m.getBoundingClientRect().top : null,
    menu_in: open && (r => r.top >= 0 && r.bottom <= innerHeight)(m.getBoundingClientRect())}; })()"#;
    p.goto("http://engram.test/item/42");
    p.wait_shown(".btog");
    p.tap(".btog");
    p.wait_for("document.querySelector('.btog').getAttribute('aria-pressed') === 'true'");
    p.eval(&format!("scrollTo(0, scrollY + {}.getBoundingClientRect().top - 300)", block(20)));
    p.idle(200);
    let mut a = Asserts::default();
    let top = |p: &mut Page<'_>, n: usize| p.eval(&format!("{}.getBoundingClientRect().top", block(n))).as_f64().unwrap();
    let line = p.eval(&format!("parseFloat(getComputedStyle({}).lineHeight)", block(1))).as_f64().unwrap();
    for (i, (n, pick, after)) in steps.into_iter().enumerate() {
        sent.borrow_mut().clear();
        // 첫 누름만 블록을 눌러 창을 연다. 그 뒤로는 다시 뜬 창을 그대로 쓴다(연달아 누르기)
        if i == 0 {
            let at = center(&mut p, &block(n));
            tap_at(&mut p, at.0, at.1);
        }
        if i == 0 {
            p.wait_for("(m => !!m && !m.hidden)(document.querySelector('#bmenu'))");
        } else if p.eval(STATE)["menu"] != json!(true) {
            a.ok(false, format!("{i} {pick}: 창이 떠 있지 않아 연달아 누를 수 없다"));
            break;
        }
        let (was, before) = (top(&mut p, n), p.eval(STATE));
        let text = p.eval(&format!("{}.textContent", block(n)));
        let item = format!("[...document.querySelectorAll('#bmenu li:not([hidden])')].find(l => l.textContent === {pick:?})");
        let at = center(&mut p, &item);
        tap_at(&mut p, at.0, at.1);
        if pick == "지우기" {
            let at = center(&mut p, "document.querySelector('#bmenu li[data-k=del]')");
            tap_at(&mut p, at.0, at.1);
        }
        p.until("터치 저장 요청", |_| !sent.borrow().is_empty());
        a.eq(sent.borrow()[0]["body"].clone(), json!(pages[i + 1].0), format!("{i}: {n}번 블록 {pick} 저장"));
        p.wait_for("document.querySelector('form.iedit textarea[name=body]').sending !== 1");
        p.idle(600);
        let s = p.eval(STATE);
        a.eq(s["body_hidden"].clone(), json!(true), format!("{i} {pick}: 쓰는 칸이 열리지 않는다"));
        a.eq(s["typing"].clone(), json!(false), format!("{i} {pick}: 자판이 열리는 칸에 초점이 없다"));
        a.eq(p.attr(".btog", "aria-pressed"), Some("true".to_owned()), format!("{i} {pick}: 켜진 채다"));
        let Some(m) = after else {
            a.ok(
                (s["y"].as_f64().unwrap() - before["y"].as_f64().unwrap()).abs() <= line,
                format!("{i} {pick}: 화면이 그 자리다 ({} -> {})", before["y"], s["y"]),
            );
            a.eq(s["menu"].clone(), json!(false), format!("{i} {pick}: 지운 뒤에는 창이 없다"));
            a.eq(
                s["active"].as_str().unwrap_or("").starts_with("BODY"),
                true,
                format!("{i} {pick}: 초점이 다른 요소로 가지 않는다 ({})", s["active"]),
            );
            continue;
        };
        if pick != "할 일로 바꾸기" {
            a.eq(p.eval(&format!("{}.textContent", block(m))), text, format!("{i} {pick}: {m}번이 옮긴 블록이다"));
        }
        let got = top(&mut p, m);
        a.ok((got - was).abs() <= line, format!("{i} {pick}: 옮긴 블록이 같은 화면 높이에 있다 ({was} -> {got}, 한 줄 {line})"));
        a.eq(s["menu"].clone(), json!(true), format!("{i} {pick}: 창이 다시 떠 있다"));
        a.eq(s["menu_in"].clone(), json!(true), format!("{i} {pick}: 다시 뜬 창이 화면 안에 있다"));
        a.eq(s["active"].clone(), before["active"].clone(), format!("{i} {pick}: 초점이 창에 그대로 있다"));
        if let (Some(x), Some(y)) = (before["menu_top"].as_f64(), s["menu_top"].as_f64()) {
            a.ok((x - y).abs() <= line * 4.0, format!("{i} {pick}: 창이 같은 자리 곁에 뜬다 ({x} -> {y})"));
        }
    }
    // 저장하는 중에 또 눌러도(연타) 한 번만 저장한다. 답이 온 뒤 블록은 같은 화면 높이에, 창은 곁에 있다
    const DOWN: &str = "[...document.querySelectorAll('#bmenu li:not([hidden])')].find(l => l.textContent === '아래로')";
    const SAVED: &str = "document.querySelector('form.iedit textarea[name=body]').sending !== 1";
    sent.borrow_mut().clear();
    let at = center(&mut p, &block(21));
    tap_at(&mut p, at.0, at.1);
    p.wait_for("(m => !!m && !m.hidden)(document.querySelector('#bmenu'))");
    let (was, text) = (top(&mut p, 21), p.eval(&format!("{}.textContent", block(21))));
    hold.set(true);
    let at = center(&mut p, DOWN);
    tap_at(&mut p, at.0, at.1);
    p.until("미룬 저장 요청", |p| p.held() == 1);
    tap_at(&mut p, at.0, at.1);
    tap_at(&mut p, at.0, at.1);
    p.idle(200);
    a.eq(json!(sent.borrow().len()), json!(1), "연타: 저장하는 중의 누름은 보내지 않는다");
    a.eq(p.eval(STATE)["menu"].clone(), json!(true), "연타: 저장하는 중에도 창이 떠 있다");
    hold.set(false);
    p.release();
    p.wait_for(SAVED);
    p.idle(600);
    let s = p.eval(STATE);
    a.eq(json!(sent.borrow().len()), json!(1), "연타: 답이 온 뒤에도 한 번만 저장했다");
    a.eq(sent.borrow()[0]["body"].clone(), json!(pages[steps.len() + 1].0), "연타: 한 칸만 내려갔다");
    a.eq(p.eval(&format!("{}.textContent", block(22))), text.clone(), "연타: 22번이 옮긴 블록이다");
    let got = top(&mut p, 22);
    a.ok((got - was).abs() <= line, format!("연타: 옮긴 블록이 같은 화면 높이에 있다 ({was} -> {got}, 한 줄 {line})"));
    a.eq(s["menu"].clone(), json!(true), "연타: 창이 다시 떠 있다");
    a.eq(s["active"].clone(), json!("LI.bmi"), "연타: 초점이 창에 있다");
    // 답이 온 뒤의 누름은 이어서 옮긴다
    let at = center(&mut p, DOWN);
    tap_at(&mut p, at.0, at.1);
    p.until("이어 누른 저장 요청", |_| sent.borrow().len() == 2);
    p.wait_for(SAVED);
    p.idle(600);
    a.eq(sent.borrow()[1]["body"].clone(), json!(pages[steps.len() + 2].0), "이어 누르기: 한 칸 더 내려갔다");
    a.eq(p.eval(&format!("{}.textContent", block(23))), text, "이어 누르기: 23번이 옮긴 블록이다");
    let got = top(&mut p, 23);
    a.ok((got - was).abs() <= line, format!("이어 누르기: 옮긴 블록이 같은 화면 높이에 있다 ({was} -> {got}, 한 줄 {line})"));
    a.eq(p.eval(STATE)["menu"].clone(), json!(true), "이어 누르기: 창이 다시 떠 있다");
    // 저장이 실패하면 창을 닫는다(화면이 저장된 글과 달라 더 옮길 수 없다). 칸 아래 「다시 저장 / 취소」가 뜬다
    fail.set(true);
    sent.borrow_mut().clear();
    let at = center(&mut p, DOWN);
    tap_at(&mut p, at.0, at.1);
    p.until("실패할 저장 요청", |_| !sent.borrow().is_empty());
    p.wait_shown("form.iedit .fixes");
    p.idle(600);
    let s = p.eval(STATE);
    a.eq(s["menu"].clone(), json!(false), "저장 실패: 창이 닫힌다");
    a.eq(s["body_hidden"].clone(), json!(true), "저장 실패: 쓰는 칸이 열리지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "폰 블록 옮기기 뒤 화면 위치");
}
