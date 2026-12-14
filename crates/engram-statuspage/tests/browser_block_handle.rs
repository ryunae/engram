//! 블록 손잡이(2026-12-14, `assets/compose.js`). 노트 읽는 화면의 블록 옆 손잡이로 위로, 아래로, 복제, 지우기, 종류 바꾸기를 하고
//! 끌어서 옮긴다. 단추는 마크다운 본문의 줄 묶음만 바꿔 지금 저장 길(`/edit`)로 보낸다. 마우스 기기에만 달고(좁은 창 390px 포함) 터치 기기에는 달지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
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

    // 터치 기기에는 손잡이를 달지 않는다. 글 첫머리를 눌러도 지금처럼 쓰는 칸이 열린다
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md [data-l]");
    let mut a = Asserts::default();
    a.eq(json!(p.count(".val.md .bhs")), json!(0), "터치 기기에는 손잡이가 없다");
    let at = center(&mut p, "document.querySelectorAll('.val.md [data-l]')[1]");
    p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": 18.0, "y": at.1}]}));
    p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
    p.wait_shown("form.iedit textarea[name=body]");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "터치 기기에는 블록 손잡이 없음");
}
