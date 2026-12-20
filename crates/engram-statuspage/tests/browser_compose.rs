//! 글 칸 도우미(`assets/compose.js`, 2026-11-19). 줄 앞 「/」 명령, 「[[」 이름 잇기, ⌘B, 노트 본문의 할 일 상자 누르기.
//! Alt+↑↓ 줄 옮기기, 번호 목록 번호 다시 매기기, 새 글 칸의 미리보기(/preview), 수식(`$…$`)을 브라우저가 MathML 로 그리는지와 수식 안 「\」 명령, Enter 로 목록 잇기, Alt+Shift+↑↓ 줄 복제, ⌘E·⌘⇧X, 고른 글에 주소 붙여 링크 만들기, 코드 블록 「복사」 단추도 여기서 본다. 본문은 마크다운 글 그대로 저장한다. 상자를 누르면 그 줄의 `[ ]`/`[x]` 만 바뀐 본문이 /edit 로 가는지 실제 Chrome 에서 본다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

const BODY: &str = "메모\n\n- [ ] 하나\n- [x] 둘";

fn page_html() -> String {
    page_of(BODY)
}

fn page_of(body: &str) -> String {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body}));
    Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42")
}

/// 본문 칸을 열어 비우고 커서를 둔다.
const OPEN: &str = r#"(() => {
  const t = document.querySelector('form.iedit textarea[name=body]');
  t.hidden = false; t.value = ''; t.focus(); t.setSelectionRange(0, 0);
  return document.activeElement === t;
})()"#;

const MENU: &str = r#"(() => { const b = document.querySelector('.cmenu'); return b && !b.hidden ? [...b.querySelectorAll('li')].map(li => li.textContent) : null; })()"#;
const VALUE: &str = "document.querySelector('form.iedit textarea[name=body]').value";

#[test]
fn note_body_helpers() {
    let html = page_html();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let asked: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2, "body": got["body"].clone()}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        "/canvas.json" if r.url.contains("heads=") => {
            asked.borrow_mut().push(r.url.clone());
            Answer::json(200, &json!({"heads": ["첫 절", "둘째 절", "끝 맺음"]}))
        }
        "/canvas.json" => Answer::json(
            200,
            &json!({"found": [{"id": 7, "kind": "task", "title": "가계부"}, {"id": 8, "kind": "note", "title": "같은 이름"}, {"id": 9, "kind": "note", "title": "같은 이름"}]}),
        ),
        _ => Answer::Abort,
    });
    p.watch_busy();
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");

    // 할 일 상자: 줄 번호는 원문 줄이고, 누르면 그 줄만 바뀐 본문을 보낸다. 고치는 칸은 열리지 않는다
    let mut a = Asserts::default();
    a.eq(json!(p.attr(".val.md input[data-line]", "data-line")), json!("2"), "첫 상자는 원문 셋째 줄");
    p.click(".val.md input[data-line=\"2\"]");
    p.until("본문 저장", |_| !sent.borrow().is_empty());
    p.quiet(); // 저장 뒤 읽기 모양을 새로 받아 갈아 끼울 때까지
    let first = sent.borrow().first().cloned().unwrap_or(Value::Null);
    a.eq(first["op"].clone(), json!("iset"), "노트 칸 저장으로 보낸다");
    a.eq(first["version"].clone(), json!(1), "판 번호를 함께 보낸다");
    a.eq(first["body"].clone(), json!("메모\n\n- [x] 하나\n- [x] 둘"), "그 줄의 표시만 바뀐다");
    a.ok(p.eval("document.querySelector('form.iedit textarea[name=body]').hidden") == json!(true), "본문 고치는 칸은 열리지 않는다");
    a.check(&mut c, "할 일 상자를 누르면 그 줄만 바꿔 저장한다");

    // 「/」 명령: 줄 앞에서만 열리고 Enter 로 넣는다
    let mut a = Asserts::default();
    a.eq(p.eval(OPEN), json!(true), "본문 칸에 커서");
    p.call("Input.insertText", json!({"text": "/할"}));
    a.eq(p.eval(MENU), json!(["할 일- [ ]"]), "찾는 말로 명령을 거른다");
    p.press("Enter");
    a.eq(p.eval(VALUE), json!("- [ ] "), "명령 글로 바뀐다");
    a.eq(p.eval(MENU), Value::Null, "고르면 닫힌다");
    p.call("Input.insertText", json!({"text": "a/b"}));
    a.eq(p.eval(MENU), Value::Null, "줄 중간의 / 는 열지 않는다");
    a.check(&mut c, "줄 앞 / 로 명령을 넣는다");

    // 「[[」 이름 잇기: 고른 제목을 닫는 괄호까지 넣는다. 같은 이름이 둘이면 번호로 잇는다
    let mut a = Asserts::default();
    p.eval(OPEN);
    p.call("Input.insertText", json!({"text": "[[가"}));
    p.wait_for(&format!("({MENU})?.length === 3"));
    a.eq(p.eval(MENU), json!(["가계부할 일", "같은 이름노트", "같은 이름노트"]), "찾은 항목");
    p.press("Enter");
    a.eq(p.eval(VALUE), json!("[[가계부]]"), "제목으로 잇는다");
    p.call("Input.insertText", json!({"text": " [[같"}));
    p.wait_for(&format!("({MENU})?.length === 3"));
    p.press("ArrowDown");
    p.press("Enter");
    a.eq(p.eval(VALUE), json!("[[가계부]] [[#8|같은 이름]]"), "같은 이름은 번호로 잇는다");
    p.call("Input.insertText", json!({"text": " [[가"}));
    p.wait_for(MENU);
    p.press("Escape");
    a.eq(p.eval(MENU), Value::Null, "Esc 는 창만 닫는다");
    a.ok(p.eval("document.querySelector('form.iedit textarea[name=body]').hidden") == json!(false), "Esc 가 칸을 닫지 않는다");
    a.check(&mut c, "[[ 로 항목 이름을 잇는다");

    // 「[[이름#」 제목 고르기: 그 노트의 제목을 한 번 받아 친 글로 거르고, 고르면 [[이름#제목]] 이 된다
    let mut a = Asserts::default();
    p.eval(OPEN);
    p.call("Input.insertText", json!({"text": "[[가계부#"}));
    p.wait_for(&format!("({MENU})?.length === 3"));
    a.eq(p.eval(MENU), json!(["첫 절제목", "둘째 절제목", "끝 맺음제목"]), "그 노트의 제목들");
    p.call("Input.insertText", json!({"text": "절"}));
    a.eq(p.eval(MENU), json!(["첫 절제목", "둘째 절제목"]), "친 글로 거른다");
    p.press("ArrowDown");
    p.press("Enter");
    a.eq(p.eval(VALUE), json!("[[가계부#둘째 절]]"), "이름#제목으로 잇는다");
    a.eq(p.eval(MENU), Value::Null, "고르면 닫힌다");
    a.eq(json!(asked.borrow().len()), json!(1), "제목은 한 번만 받는다");
    a.ok(asked.borrow().first().is_some_and(|u| u.ends_with("heads=%EA%B0%80%EA%B3%84%EB%B6%80")), "노트 이름으로 묻는다");
    p.call("Input.insertText", json!({"text": " [[가계부#없는"}));
    p.wait_for(&format!("({MENU})?.[0] === '고를 제목이 없어요'"));
    p.press("Enter");
    a.ok(p.eval(VALUE).as_str().is_some_and(|v| v.ends_with("[[가계부#없는\n")), "고를 것이 없으면 Enter 는 줄바꿈이다");
    a.check(&mut c, "[[이름# 으로 노트 안 제목을 고른다");

    // ⌘B: 고른 글을 감싸고, 다시 누르면 푼다
    let mut a = Asserts::default();
    p.eval(OPEN);
    p.call("Input.insertText", json!({"text": "굵게"}));
    let bold = "(() => { const t = document.querySelector('form.iedit textarea[name=body]'); t.setSelectionRange(0, t.value.length); \
                t.dispatchEvent(new KeyboardEvent('keydown', {key: 'b', code: 'KeyB', metaKey: true, bubbles: true, cancelable: true})); return t.value; })()";
    a.eq(p.eval(bold), json!("**굵게**"), "Cmd+B 로 감싼다");
    let again = "(() => { const t = document.querySelector('form.iedit textarea[name=body]'); \
                 t.dispatchEvent(new KeyboardEvent('keydown', {key: 'b', code: 'KeyB', metaKey: true, bubbles: true, cancelable: true})); return t.value; })()";
    a.eq(p.eval(again), json!("굵게"), "한 번 더 누르면 푼다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "Cmd+B 로 굵게 감싸고 푼다");
}

/// 제목 고르는 창은 긴 제목이 와도 1280 과 390 화면 안에 있고, 창 안팎으로 가로 넘침이 없다.
#[test]
fn heading_menu_fits_wide_and_phone_screens() {
    let html = page_html();
    let long = "아주긴제목".repeat(12);
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    for (w, h) in [(1280, 900), (390, 844)] {
        let mut p = b.page(View::new(w, h), |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/canvas.json" => Answer::json(200, &json!({"heads": ["짧은 절", long, format!("띄어 쓴 {}", "긴 제목 ".repeat(12))]})),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/item/42");
        p.wait_shown(".val.md input[data-line]");
        let mut a = Asserts::default();
        a.eq(p.eval(OPEN), json!(true), "본문 칸에 커서");
        p.call("Input.insertText", json!({"text": format!("{}[[가계부#", "가".repeat(40))}));
        p.wait_for(&format!("({MENU})?.length === 3"));
        let over = "(() => { const b = document.querySelector('.cmenu'), r = b.getBoundingClientRect(), d = document.documentElement; \
                    return [Math.max(0, Math.ceil(r.right - innerWidth)), Math.max(0, Math.ceil(-r.left)), b.scrollWidth - b.clientWidth, d.scrollWidth - d.clientWidth]; })()";
        a.eq(p.eval(over), json!([0, 0, 0, 0]), "창 오른쪽·왼쪽 넘침, 창 안 가로 넘침, 화면 가로 넘침");
        a.check(&mut c, format!("제목 고르는 창이 {w}px 화면 안에 있다"));
    }
}

/// 글 칸에 글을 넣고 커서(a..b)를 둔 뒤 Alt+화살표를 눌러 칸의 글과 고른 자리를 돌려준다.
fn alt_move(key: &str, text: &str, a: usize, b: usize) -> String {
    format!(
        r#"(() => {{ const t = document.querySelector('form.iedit textarea[name=body]'); t.hidden = false; t.focus(); t.value = {text:?}; t.setSelectionRange({a}, {b});
        const e = new KeyboardEvent('keydown', {{key: {key:?}, altKey: true, bubbles: true, cancelable: true}}); t.dispatchEvent(e);
        return [t.value, t.selectionStart, t.selectionEnd, e.defaultPrevented]; }})()"#
    )
}

#[test]
fn alt_arrows_move_lines() {
    let html = page_html();
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");
    let mut a = Asserts::default();
    // 한 줄: 위아래로 자리를 바꾸고 커서가 줄을 따라간다. 맨 위·맨 아래에서는 그대로 두되 키는 먹는다(줄바꿈 이동을 막지 않는다)
    a.eq(p.eval(&alt_move("ArrowUp", "가\n나\n다", 4, 4)), json!(["가\n다\n나", 2, 2, true]), "한 줄을 위로");
    a.eq(p.eval(&alt_move("ArrowDown", "가\n나\n다", 0, 0)), json!(["나\n가\n다", 2, 2, true]), "한 줄을 아래로");
    a.eq(p.eval(&alt_move("ArrowUp", "가\n나\n다", 0, 0)), json!(["가\n나\n다", 0, 0, true]), "맨 위 줄은 그대로");
    // 고른 여러 줄은 한 덩어리로
    a.eq(p.eval(&alt_move("ArrowDown", "가\n나\n다\n라", 0, 3)), json!(["다\n가\n나\n라", 2, 5, true]), "고른 줄들을 함께");
    a.check(&mut c, "Alt+↑↓ 로 줄을 옮긴다");

    // 목록: 안쪽 줄을 달고 같은 깊이 이웃과 바꾼다. 부모 쪽으로는 넘어가지 않는다
    let mut a = Asserts::default();
    a.eq(
        p.eval(&alt_move("ArrowDown", "- a\n  - a1\n- b\n- c", 0, 0)),
        json!(["- b\n- a\n  - a1\n- c", 4, 4, true]),
        "항목이 안쪽 줄과 함께 내려간다",
    );
    a.eq(p.eval(&alt_move("ArrowUp", "- a\n- b\n  - b1", 4, 4)), json!(["- b\n  - b1\n- a", 0, 0, true]), "항목이 안쪽 줄과 함께 올라간다");
    a.eq(
        p.eval(&alt_move("ArrowUp", "- a\n  - a1\n  - a2", 11, 11)),
        json!(["- a\n  - a2\n  - a1", 4, 4, true]),
        "같은 깊이 이웃과 바꾼다",
    );
    a.eq(
        p.eval(&alt_move("ArrowUp", "- a\n  - a1\n  - a2", 4, 4)),
        json!(["- a\n  - a1\n  - a2", 4, 4, true]),
        "부모 위로는 넘어가지 않는다",
    );
    a.eq(
        p.eval(&alt_move("ArrowDown", "- a\n  - a1\n- b", 4, 4)),
        json!(["- a\n  - a1\n- b", 4, 4, true]),
        "부모 아래로도 넘어가지 않는다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "목록 항목은 안쪽 줄과 함께 같은 깊이에서만 옮긴다");

    // 번호 목록: 옮긴 뒤 번호를 처음 번호부터 다시 매긴다. 커서는 글자를 따라간다
    let mut a = Asserts::default();
    a.eq(
        p.eval(&alt_move("ArrowDown", "1. a\n2. b\n3. c", 4, 4)),
        json!(["1. b\n2. a\n3. c", 9, 9, true]),
        "내린 항목과 이웃의 번호가 바뀐다",
    );
    a.eq(p.eval(&alt_move("ArrowUp", "5) a\n6) b", 6, 8)), json!(["5) b\n6) a", 1, 3, true]), "시작 번호와 구분 글자는 그대로");
    a.eq(
        p.eval(&alt_move("ArrowUp", "9. a\n10. b\n   - 안\n\n1. 딴 목록", 9, 9)),
        json!(["9. b\n   - 안\n10. a\n\n1. 딴 목록", 3, 3, true]),
        "자릿수가 달라져도 커서는 같은 글자에, 빈 줄 너머 목록은 그대로",
    );
    a.eq(
        p.eval(&alt_move("ArrowDown", "1. a\n   1. a1\n   2. a2\n2. b", 10, 10)),
        json!(["1. a\n   1. a2\n   2. a1\n2. b", 19, 19, true]),
        "안쪽 목록은 안쪽끼리 매긴다",
    );
    a.eq(
        p.eval(&alt_move("ArrowDown", "1. a\n1. b\n1. c", 0, 0)),
        json!(["1. b\n1. a\n1. c", 5, 5, true]),
        "번호가 모두 같은 목록은 두고 줄만 옮긴다",
    );
    a.eq(
        p.eval("(() => { document.execCommand('undo'); return document.querySelector('form.iedit textarea[name=body]').value; })()"),
        json!("1. a\n1. b\n1. c"),
        "되돌리기 한 번으로 돌아온다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "번호 목록은 옮긴 뒤 번호를 다시 매긴다");
}

/// 글 칸에 글을 넣고 커서(a..b)를 둔 뒤 키 하나를 보내 칸의 글과 고른 자리, 키를 먹었는지를 돌려준다. `mods` 는 KeyboardEvent 선택지(JSON)
fn key_on(mods: &str, key: &str, code: &str, text: &str, a: usize, b: usize) -> String {
    format!(
        r#"(() => {{ const t = document.querySelector('form.iedit textarea[name=body]'); t.hidden = false; t.focus(); t.value = {text:?}; t.setSelectionRange({a}, {b});
        const e = new KeyboardEvent('keydown', {{...{mods}, key: {key:?}, code: {code:?}, bubbles: true, cancelable: true}}); t.dispatchEvent(e);
        return [t.value, t.selectionStart, t.selectionEnd, e.defaultPrevented]; }})()"#
    )
}

/// 입력칸 안 편집 더하기(2026-11-23): Alt+Shift+↑↓ 줄 복제, ⌘E 코드, ⌘⇧X 취소선. 한글 조합 중에는 가로채지 않는다
#[test]
fn duplicate_lines_and_inline_marks() {
    let html = page_html();
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");
    let dup = |dir: &str, text: &str, a: usize, b: usize| key_on("{altKey: true, shiftKey: true}", dir, dir, text, a, b);
    let mut a = Asserts::default();
    a.eq(p.eval(&dup("ArrowDown", "가\n나\n다", 2, 2)), json!(["가\n나\n나\n다", 4, 4, true]), "↓ 는 아래에 복사하고 커서가 복사본으로");
    a.eq(p.eval(&dup("ArrowUp", "가\n나\n다", 2, 2)), json!(["가\n나\n나\n다", 2, 2, true]), "↑ 는 커서가 위쪽에 남는다");
    a.eq(p.eval(&dup("ArrowDown", "가\n나\n다", 0, 3)), json!(["가\n나\n가\n나\n다", 4, 7, true]), "고른 줄들을 함께 복제");
    a.eq(p.eval(&dup("ArrowDown", "가\n나\n다", 0, 2)), json!(["가\n가\n나\n다", 2, 4, true]), "줄 끝 줄바꿈까지 고르면 그 줄만");
    a.eq(p.eval(&dup("ArrowDown", "가\n나", 3, 3)), json!(["가\n나\n나", 5, 5, true]), "마지막 줄도 복제");
    a.eq(
        p.eval(&dup("ArrowDown", "1. a\n2. b\n3. c", 8, 8)),
        json!(["1. a\n2. b\n3. b\n4. c", 13, 13, true]),
        "번호 목록은 번호를 다시 매긴다",
    );
    a.eq(
        p.eval("(() => { document.execCommand('undo'); return document.querySelector('form.iedit textarea[name=body]').value; })()"),
        json!("1. a\n2. b\n3. c"),
        "되돌리기 한 번으로 돌아온다",
    );
    a.eq(
        p.eval(&key_on("{altKey: true, shiftKey: true, isComposing: true}", "ArrowDown", "ArrowDown", "가\n나", 0, 0)),
        json!(["가\n나", 0, 0, false]),
        "한글 조합 중에는 손대지 않는다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "Alt+Shift+↑↓ 로 줄을 복제한다");

    let mut a = Asserts::default();
    a.eq(p.eval(&key_on("{metaKey: true}", "e", "KeyE", "코드", 0, 2)), json!(["`코드`", 1, 3, true]), "Cmd+E 는 코드로 감싼다");
    a.eq(p.eval(&key_on("{metaKey: true}", "e", "KeyE", "`코드`", 1, 3)), json!(["코드", 0, 2, true]), "한 번 더 누르면 푼다");
    a.eq(p.eval(&key_on("{ctrlKey: true}", "e", "KeyE", "가", 1, 1)), json!(["가``", 2, 2, true]), "고른 글이 없으면 빈 코드 사이에 커서");
    a.eq(
        p.eval(&key_on("{metaKey: true, shiftKey: true}", "x", "KeyX", "취소", 0, 2)),
        json!(["~~취소~~", 2, 4, true]),
        "Cmd+⇧X 는 취소선으로 감싼다",
    );
    a.eq(
        p.eval(&key_on("{metaKey: true, shiftKey: true}", "b", "KeyB", "가", 0, 1)),
        json!(["가", 0, 1, false]),
        "다른 Cmd+⇧ 조합은 브라우저에 둔다",
    );
    a.eq(
        p.eval(&key_on("{metaKey: true, isComposing: true}", "e", "KeyE", "코드", 0, 2)),
        json!(["코드", 0, 2, false]),
        "한글 조합 중에는 가로채지 않는다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "Cmd+E 코드, Cmd+⇧X 취소선");
}

/// 본문 칸에 글을 넣고 커서(고른 자리)를 둔다.
fn tab(shift: bool, text: &str, a: usize, b: usize) -> String {
    format!(
        r#"(() => {{ const t = document.querySelector('form.iedit textarea[name=body]'); t.hidden = false; t.focus(); t.value = {text:?}; t.setSelectionRange({a}, {b});
        const e = new KeyboardEvent('keydown', {{key: 'Tab', shiftKey: {shift}, bubbles: true, cancelable: true}}); t.dispatchEvent(e);
        return [t.value, t.selectionStart, t.selectionEnd, e.defaultPrevented]; }})()"#
    )
}

#[test]
fn tab_indents_lines() {
    let html = page_html();
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");

    let mut a = Asserts::default();
    a.eq(p.eval(&tab(false, "가나\n다", 1, 1)), json!(["  가나\n다", 3, 3, true]), "글 줄은 2칸 들이고 커서가 따라간다");
    a.eq(p.eval(&tab(true, "  가나\n다", 3, 3)), json!(["가나\n다", 1, 1, true]), "Shift+Tab 으로 내어 쓴다");
    a.eq(p.eval(&tab(true, "\t가", 1, 1)), json!(["가", 0, 0, true]), "탭 글자 하나도 한 번에 내어 쓴다");
    a.eq(p.eval(&tab(false, "", 0, 0)), json!(["  ", 2, 2, true]), "빈 줄도 들인다");
    a.eq(p.eval(&tab(false, "가\n\n나\n다", 0, 5)), json!(["  가\n\n  나\n다", 0, 8, true]), "고른 줄들을 함께 들이고 빈 줄은 둔다");
    a.eq(p.eval(&tab(true, "  가\n 나\n다", 0, 9)), json!(["가\n나\n다", 0, 5, true]), "고른 줄들을 있는 만큼 내어 쓴다");
    a.check(&mut c, "Tab 으로 줄을 들이고 Shift+Tab 으로 내어 쓴다");

    let mut a = Asserts::default();
    a.eq(
        p.eval(&tab(false, "- 가\n- 나\n  - 다\n- 라", 6, 6)),
        json!(["- 가\n  - 나\n    - 다\n- 라", 8, 8, true]),
        "항목은 딸린 줄과 함께 윗 항목 아래로",
    );
    a.eq(
        p.eval(&tab(true, "- 가\n  - 나\n    - 다\n- 라", 8, 8)),
        json!(["- 가\n- 나\n  - 다\n- 라", 6, 6, true]),
        "내어 쓰면 부모 깊이로",
    );
    a.eq(
        p.eval(&tab(false, "1. 가\n2. 나\n3. 다", 9, 9)),
        json!(["1. 가\n   1. 나\n2. 다", 12, 12, true]),
        "번호 목록은 3칸 들이고 양쪽 번호를 다시 매긴다",
    );
    a.eq(
        p.eval(&tab(true, "1. 가\n   1. 나\n   2. 다\n   3. 라\n2. 마", 19, 19)),
        json!(["1. 가\n   1. 나\n2. 다\n   1. 라\n3. 마", 16, 16, true]),
        "내어 쓴 항목은 바깥 번호를 잇고, 뒤에 남은 안쪽 목록은 1부터",
    );
    a.eq(p.eval(&tab(false, "- [ ] 가\n- [ ] 나", 14, 14)), json!(["- [ ] 가\n  - [ ] 나", 16, 16, true]), "할 일도 같다");
    a.check(&mut c, "목록 항목은 Tab 으로 아래 목록이 된다");

    let mut a = Asserts::default();
    a.eq(p.eval(&tab(true, "가나", 1, 1)), json!(["가나", 1, 1, false]), "내어 쓸 게 없는 Shift+Tab 은 막지 않는다(앞 칸으로 간다)");
    a.eq(p.eval(OPEN), json!(true), "본문 칸에 커서");
    p.call("Input.insertText", json!({"text": "/할"}));
    p.press("Tab");
    a.eq(p.eval(VALUE), json!("- [ ] "), "명령 창이 열려 있으면 Tab 은 고르기다");
    p.press("Tab");
    a.eq(p.eval(VALUE), json!("  - [ ] "), "진짜 Tab 글쇠로도 들인다");
    a.ok(
        p.eval("document.activeElement === document.querySelector('form.iedit textarea[name=body]')") == json!(true),
        "칸을 벗어나지 않는다",
    );
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "Tab 이 다른 쓰임과 부딪히지 않는다");
}

#[test]
fn math_tables_colors_and_numbers() {
    let html = page_of(
        "$$\n\\begin{aligned}a&=b+c+d+e\\\\ a+b+c+d&=e\\end{aligned}\n$$\n\n$$\n\\begin{equation}x\\end{equation}\n$$\n\n$$\ny \\tag{가}\n$$\n\n$$\n\\begin{equation}\\textcolor{red}{z}\\end{equation}\n$$\n\n- [ ] 하나",
    );
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");

    let mut a = Asserts::default();
    // 여러 줄 식: 왼쪽 칸은 오른쪽 끝이, 오른쪽 칸은 왼쪽 끝이 줄마다 같고, 두 칸이 「=」 에서 붙는다
    let cols = r#"(() => { const box = td => { const k = [...td.children].map(x => x.getBoundingClientRect()); return [Math.min(...k.map(r => r.left)), Math.max(...k.map(r => r.right))]; };
      const [r1, l1, r2, l2] = [...document.querySelectorAll('.val.md mtable.eqs mtd')].map(box), near = (x, y) => Math.abs(x - y) < 1.5;
      return [near(r1[1], r2[1]), near(l1[0], l2[0]), r2[0] < r1[0] - 10, l1[1] > l2[1] + 10, l1[0] - r1[1] < 8]; })()"#;
    a.eq(p.eval(cols), json!([true, true, true, true, true]), "칸이 = 을 사이에 두고 맞는다");
    a.check(&mut c, "여러 줄 식의 칸을 맞춘다");

    let mut a = Asserts::default();
    let nums = r#"(() => [...document.querySelectorAll('.val.md .eqn')].map(n => { const m = n.previousElementSibling.getBoundingClientRect(), r = n.getBoundingClientRect();
      return [n.textContent + getComputedStyle(n, '::before').content.replace(/^none$/, ''), r.left >= m.right, r.top < m.bottom && r.bottom > m.top, r.width > 0]; }))()"#;
    a.eq(
        p.eval(nums),
        json!([["\"(\" counter(eq) \")\"", true, true, true], ["(가)", true, true, true], ["\"(\" counter(eq) \")\"", true, true, true]]),
        "번호는 식 오른쪽 같은 줄에 선다",
    );
    let wide = "(() => { const e = [...document.querySelectorAll('.val.md .eq')].map(x => x.getBoundingClientRect().width), n = [...document.querySelectorAll('.val.md .eqn.auto')].map(x => x.getBoundingClientRect().width); return [e.every(w => w > 300), n[0] > 0 && n[0] === n[1]]; })()";
    a.eq(p.eval(wide), json!([true, true]), "식 줄은 칸 너비를 쓰고 차례 번호 둘은 같은 너비(한 자리)다");
    let tone = "(() => { const m = document.querySelector('.val.md .tc-red mi, .val.md mi.tc-red, .val.md .tc-red'), base = document.querySelector('.val.md mtable.eqs mi'); return getComputedStyle(m).color !== getComputedStyle(base).color; })()";
    a.eq(p.eval(tone), json!(true), "색을 준 글자는 다른 색이다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "수식 번호와 색");
}

/// 1×1 PNG.
const DOT: &str = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360f8cfc0f01f00050001ff89993d1d0000000049454e44ae426082";

fn unhex(h: &str) -> Vec<u8> {
    (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// 본문 칸에 그림 파일을 붙여 넣는다. `make` 는 `File` 하나를 돌려주는 식이다(약속일 수 있다).
fn paste(make: &str, text: &str) -> String {
    format!(
        r#"(async () => {{ const t = document.querySelector('form.iedit textarea[name=body]'); t.hidden = false; t.value = '앞  뒤'; t.focus(); t.setSelectionRange(2, 2);
        const dt = new DataTransfer(); dt.items.add(await ({make})); if ({text:?}) dt.setData('text/plain', {text:?});
        const e = new ClipboardEvent('paste', {{clipboardData: dt, bubbles: true, cancelable: true}}); t.dispatchEvent(e); return e.defaultPrevented; }})()"#
    )
}

#[test]
fn pasted_pictures_upload_and_show() {
    let html = page_of("그림 ![점](/img/5) 끝\n\n- [ ] 하나");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let refuse: RefCell<bool> = RefCell::new(false);
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/img/5" => Answer::Reply(engram_testkit::browser::Reply::bytes(200, "image/png", unhex(DOT))),
        "/image" if r.method == "POST" => {
            let got = r.json();
            let head = |k: &str| r.headers.iter().find(|h| h.0.eq_ignore_ascii_case(k)).map(|h| h.1.clone()).unwrap_or_default();
            sent.borrow_mut()
                .push(json!({"mime": got["mime"], "hex": got["hex"], "edit": head("x-engram-edit"), "type": head("content-type")}));
            if *refuse.borrow() {
                Answer::json(403, &json!({"error": "view_only"}))
            } else {
                Answer::json(200, &json!({"ok": true, "id": 5, "url": "/img/5"}))
            }
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");

    let mut a = Asserts::default();
    p.wait_for("document.querySelector('.val.md img')?.complete");
    let shown = "(() => { const i = document.querySelector('.val.md img'); return [i.getAttribute('src'), i.alt, i.naturalWidth, i.getAttribute('loading')]; })()";
    a.eq(p.eval(shown), json!(["/img/5", "점", 1, "lazy"]), "본문의 /img/번호 는 그림으로 보인다");
    a.check(&mut c, "붙여 넣은 그림을 본문에 그린다");

    let mut a = Asserts::default();
    let dot = format!("new File([new Uint8Array({:?})], 'a.png', {{type: 'image/png'}})", unhex(DOT));
    a.eq(p.eval(&paste(&dot, "")), json!(true), "그림 붙여넣기는 가로챈다");
    p.until("올리기", |_| !sent.borrow().is_empty());
    p.wait_for(&format!("{VALUE} === '앞 ![그림](/img/5) 뒤'"));
    let first = sent.borrow()[0].clone();
    a.eq(
        first,
        json!({"mime": "image/png", "hex": DOT, "edit": "1", "type": "application/json"}),
        "바이트를 16진 글자로, 고치기 머리글과 함께 보낸다",
    );
    a.eq(
        p.eval(&format!("[{VALUE}, document.activeElement.selectionStart]")),
        json!(["앞 ![그림](/img/5) 뒤", 15]),
        "커서 자리에 그림 글자가 들어가고 커서는 그 뒤",
    );
    a.eq(p.eval(&paste(&dot, "글도 있음")), json!(false), "글이 함께 든 붙여넣기는 건드리지 않는다");
    let svg = "new File(['<svg xmlns=\"http://www.w3.org/2000/svg\"/>'], 'a.svg', {type: 'image/svg+xml'})";
    a.eq(p.eval(&paste(svg, "")), json!(true), "SVG 는 그림이 아니라 파일로 붙인다");
    p.wait_for("document.activeElement.validationMessage.startsWith('파일을')");
    a.eq(p.eval(VALUE), json!("앞  뒤"), "파일 올리기가 안 되면 자리 표시를 지운다");
    a.eq(json!(sent.borrow().len()), json!(1), "그 둘은 그림으로 보내지 않는다");
    a.check(&mut c, "그림을 붙여 넣으면 올리고 글자를 넣는다");

    // 2MB 를 넘는 그림은 줄여서 다시 담아 보낸다
    let mut a = Asserts::default();
    let big = r#"(async () => { const c = document.createElement('canvas'); c.width = c.height = 1600; const g = c.getContext('2d'), d = g.createImageData(1600, 1600);
      let x = 1; for (let i = 0; i < d.data.length; i++) { x = (x * 1103515245 + 12345) & 0x7fffffff; d.data[i] = i % 4 === 3 ? 255 : (x >> 16) & 255; } g.putImageData(d, 0, 0);
      const b = await new Promise(r => c.toBlob(r, 'image/png')); window.bigSize = b.size; return new File([b], 'big.png', {type: 'image/png'}); })()"#;
    a.eq(p.eval(&paste(big, "")), json!(true), "큰 그림도 가로챈다");
    p.until("줄인 그림 올리기", |_| sent.borrow().len() == 2);
    p.wait_for(&format!("{VALUE} === '앞 ![그림](/img/5) 뒤'"));
    let second = sent.borrow()[1].clone();
    let (mime, len) = (second["mime"].as_str().unwrap_or("").to_owned(), second["hex"].as_str().map_or(0, str::len));
    a.ok(p.eval("window.bigSize > 2097152") == json!(true), "시험 그림이 2MB 를 넘는다");
    a.ok(
        matches!(mime.as_str(), "image/webp" | "image/jpeg") && len > 0 && len <= 2 * 2097152,
        format!("줄여서 2MB 안으로 보낸다: {mime} {len}"),
    );
    a.check(&mut c, "큰 그림은 줄여서 올린다");

    // 올리지 못하면 자리 표시를 지우고 까닭을 알린다
    let mut a = Asserts::default();
    *refuse.borrow_mut() = true;
    a.eq(p.eval(&paste(&dot, "")), json!(true), "가로챈다");
    p.until("거절", |_| sent.borrow().len() == 3);
    p.wait_for(&format!("{VALUE} === '앞  뒤'"));
    a.eq(p.eval("document.activeElement.validationMessage"), json!("이 기기에서는 그림을 올릴 수 없어요"), "까닭을 칸에 알린다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "거절되면 글을 그대로 둔다");
}

/// 고르는 창은 시험에서 띄우지 않는다. 숨은 고르개의 click 을 세고 막은 뒤, 고른 파일을 직접 넣어 change 를 낸다.
const NO_PICKER: &str = r#"window.opened = 0; document.addEventListener('click', e => { if (e.target.matches?.('input[type=file]')) { window.opened++; e.preventDefault(); } }, true);"#;

fn chosen(make: &str) -> String {
    format!(
        r#"(() => {{ const i = document.querySelector('body > input[type=file]'), dt = new DataTransfer(); dt.items.add({make}); i.files = dt.files;
        i.dispatchEvent(new Event('change', {{bubbles: true}})); return [i.accept, i.multiple, i.hidden]; }})()"#
    )
}

#[test]
fn picture_button_picks_and_uploads_on_a_phone() {
    let html = page_html();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/image" if r.method == "POST" => {
            sent.borrow_mut().push(r.json()["mime"].clone());
            Answer::json(200, &json!({"ok": true, "id": 5, "url": "/img/5"}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");
    p.eval(NO_PICKER);

    // 단추: 글 칸에 포커스가 가면 생기고, 눌러도 글 칸이 닫히지 않는다
    let mut a = Asserts::default();
    a.eq(p.eval(OPEN), json!(true), "본문 칸에 커서");
    p.call("Input.insertText", json!({"text": "앞 "}));
    a.ok(p.visible("form.iedit .picb"), "'그림' 단추가 보인다");
    let r = p.rect("form.iedit .picb");
    a.ok(r.h >= 44.0 && r.w >= 44.0, format!("손가락 크기: {}x{}", r.w, r.h));
    p.tap("form.iedit .picb");
    p.wait_for("window.opened === 1");
    a.eq(
        p.eval("(() => { const t = document.querySelector('form.iedit textarea[name=body]'); return [t.hidden, document.activeElement === t]; })()"),
        json!([false, true]),
        "누른 뒤에도 글 칸은 열려 있고 커서가 남는다",
    );
    let dot = format!("new File([new Uint8Array({:?})], 'a.png', {{type: 'image/png'}})", unhex(DOT));
    a.eq(p.eval(&chosen(&dot)), json!(["image/*", true, true]), "그림만 고르는 숨은 고르개");
    p.until("올리기", |_| !sent.borrow().is_empty());
    p.wait_for(&format!("{VALUE} === '앞 ![그림](/img/5)'"));
    a.eq(json!(sent.borrow().clone()), json!(["image/png"]), "붙여넣기와 같은 길로 올린다");
    a.check(&mut c, "'그림' 단추로 그림을 골라 넣는다");

    // 「/그림」 명령: 손가락으로 골라도 고르는 창이 뜨고 「/」 글자는 지운다
    let mut a = Asserts::default();
    p.call("Input.insertText", json!({"text": "\n/그림"}));
    a.eq(p.eval(MENU), json!(["그림사진"]), "명령에 그림이 있다");
    p.tap(".cmenu li");
    p.wait_for("window.opened === 2");
    a.eq(p.eval(VALUE), json!("앞 ![그림](/img/5)\n"), "명령 글자는 지운다");
    a.eq(p.eval(MENU), Value::Null, "고르면 닫힌다");
    p.eval(&chosen(&dot));
    p.wait_for(&format!("{VALUE} === '앞 ![그림](/img/5)\\n![그림](/img/5)'"));
    let text = "new File(['글'], 'a.txt', {type: 'text/plain'})";
    p.tap("form.iedit .picb");
    p.wait_for("window.opened === 3");
    p.eval(&chosen(text));
    a.eq(p.eval("document.activeElement.validationMessage"), json!("그림 파일만 넣을 수 있어요"), "그림이 아니면 알린다");
    a.eq(json!(sent.borrow().len()), json!(2), "그림이 아닌 파일은 보내지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "'/그림' 명령으로 그림을 골라 넣는다");
}

fn body_set(text: &str, a: usize, b: usize) -> String {
    format!(
        r#"(() => {{ const t = document.querySelector('form.iedit textarea[name=body]'); t.hidden = false; t.focus(); t.value = {text:?}; t.setSelectionRange({a}, {b}); return true; }})()"#
    )
}

#[test]
fn deleting_a_line_renumbers_the_ordered_list() {
    let html = page_html();
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");
    const STATE: &str = "(() => { const t = document.querySelector('form.iedit textarea[name=body]'); return [t.value, t.selectionStart, t.selectionEnd]; })()";
    let mut a = Asserts::default();
    p.eval(&body_set("1. a\n2. b\n3. c\n4. d", 5, 10));
    p.press("Backspace");
    a.eq(p.eval(STATE), json!(["1. a\n2. c\n3. d", 5, 5]), "가운데 줄을 지우면 뒤 번호가 당겨진다");
    p.eval("document.execCommand('undo')");
    a.eq(p.eval(STATE)[0].clone(), json!("1. a\n3. c\n4. d"), "되돌리면 번호 매기기만 먼저 풀린다");
    p.eval(&body_set("1. a\n2. b\n3. c", 0, 5));
    p.press("Backspace");
    a.eq(p.eval(STATE), json!(["1. b\n2. c", 0, 0]), "첫 줄을 지워도 처음 번호부터");
    p.eval(&body_set("1. a\n2. b\n3. c", 5, 5));
    p.press("Backspace");
    a.eq(p.eval(STATE), json!(["1. a2. b\n2. c", 4, 4]), "줄 맨 앞에서 지워 윗줄에 붙으면 아래 번호가 당겨진다");
    p.eval(&body_set("9. a\n10. b\n11. c\n글", 0, 5));
    p.press("Delete");
    a.eq(p.eval(STATE), json!(["9. b\n10. c\n글", 0, 0]), "Delete 키로 지워도 같다");
    // 줄 수가 그대로면(글자만 지우면) 번호에 손대지 않는다
    p.eval(&body_set("1. a\n3. b", 6, 6));
    p.press("Backspace");
    a.eq(p.eval(STATE), json!(["1. a\n. b", 5, 5]), "번호 글자를 지우는 중에는 그대로");
    p.eval(&body_set("- a\n- b\n\n3. c\n4. d", 4, 8));
    p.press("Backspace");
    a.eq(p.eval(STATE), json!(["- a\n\n3. c\n4. d", 4, 4]), "번호 목록이 아닌 줄을 지우면 그대로");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "줄을 지우면 번호 목록의 번호를 다시 매긴다");
}

#[test]
fn enter_continues_lists() {
    let html = page_html();
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");
    const STATE: &str = "(() => { const t = document.querySelector('form.iedit textarea[name=body]'); return [t.value, t.selectionStart, t.selectionEnd]; })()";
    let mut enter = |text: &str, at: usize| {
        p.eval(&body_set(text, at, at));
        p.press("Enter");
        p.eval(STATE)
    };
    let mut a = Asserts::default();
    a.eq(enter("- 가", 3), json!(["- 가\n- ", 6, 6]), "목록 항목 끝에서 다음 항목을 잇는다");
    a.eq(enter("* 가\n글", 3), json!(["* 가\n* \n글", 6, 6]), "쓰던 표시 글자를 따른다");
    a.eq(enter("- 가나", 3), json!(["- 가\n- 나", 6, 6]), "항목 중간에서 나누면 뒤쪽이 새 항목이 된다");
    a.eq(enter("  - 가", 5), json!(["  - 가\n  - ", 10, 10]), "들여 쓴 깊이를 지킨다");
    a.eq(enter("- [x] 가", 7), json!(["- [x] 가\n- [ ] ", 14, 14]), "할 일은 빈 상자로 잇는다");
    a.eq(enter("1. 가\n2. 나", 4), json!(["1. 가\n2. \n3. 나", 8, 8]), "번호는 하나 올리고 뒤 번호를 다시 매긴다");
    a.eq(enter("9) 가", 4), json!(["9) 가\n10) ", 9, 9]), "구분 글자와 자릿수가 바뀌어도 커서는 표시 뒤다");
    a.eq(enter("1. 가\n1. 나", 9), json!(["1. 가\n1. 나\n1. ", 13, 13]), "번호가 모두 같은 목록은 그 번호로 잇는다");
    a.check(&mut c, "Enter 로 목록, 할 일, 번호 목록을 잇는다");

    let mut a = Asserts::default();
    a.eq(enter("- 가\n- ", 6), json!(["- 가\n", 4, 4]), "빈 항목에서 Enter 면 표시를 지워 목록을 끝낸다");
    a.eq(enter("- [ ] 가\n- [ ] ", 14), json!(["- [ ] 가\n", 8, 8]), "빈 할 일도 같다");
    a.eq(enter("- 가\n  - 나\n  - ", 14), json!(["- 가\n  - 나\n- ", 12, 12]), "안쪽 빈 항목은 한 단계 내어 쓴다");
    a.eq(enter("가", 1), json!(["가\n", 2, 2]), "목록이 아닌 줄은 그대로");
    a.eq(enter("```\n- 가", 7), json!(["```\n- 가\n", 8, 8]), "코드 울타리 안은 그대로");
    a.eq(enter("```\n코드\n```\n- 가", 14), json!(["```\n코드\n```\n- 가\n- ", 17, 17]), "닫힌 울타리 뒤는 잇는다");
    a.eq(enter("$$\n- a", 6), json!(["$$\n- a\n", 7, 7]), "수식 줄 안은 그대로");
    a.eq(enter("- - -", 5), json!(["- - -\n", 6, 6]), "구분선은 목록이 아니다");
    a.eq(enter("- 가\n- ", 2), json!(["- \n가\n- ", 3, 3]), "표시 바로 뒤에서 나누면 손대지 않는다");
    p.eval(OPEN);
    p.call("Input.insertText", json!({"text": "/할"}));
    p.press("Enter");
    a.eq(p.eval(VALUE), json!("- [ ] "), "명령 창이 열려 있으면 Enter 는 고르기다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "빈 항목의 Enter 는 목록을 끝내고, 목록 밖에서는 끼어들지 않는다");
}

/// 본문 칸에 글을 넣고 고른 다음 글자를 붙여 넣는다.
fn paste_text(body: &str, a: usize, b: usize, clip: &str) -> String {
    format!(
        r#"(() => {{ const t = document.querySelector('form.iedit textarea[name=body]'); t.hidden = false; t.focus(); t.value = {body:?}; t.setSelectionRange({a}, {b});
        const dt = new DataTransfer(); dt.setData('text/plain', {clip:?});
        const e = new ClipboardEvent('paste', {{clipboardData: dt, bubbles: true, cancelable: true}}); t.dispatchEvent(e);
        return [t.value, t.selectionStart, t.selectionEnd, e.defaultPrevented]; }})()"#
    )
}

#[test]
fn pasted_address_wraps_the_selection_and_code_copies() {
    let html = page_of("앞\n\n```\nlet a = 1;\n  b\n```\n\n- [ ] 하나");
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");

    // 코드 블록 복사: 안쪽 주소(http)라 숨은 칸을 골라 복사하는 길로 간다. 복사되는 글자를 copy 이벤트에서 잡는다
    let mut a = Asserts::default();
    p.wait_shown(".val.md .cbox > button.cpy");
    a.eq(p.eval("document.querySelectorAll('.val.md .cbox > pre + button.cpy').length"), json!(1), "코드 블록마다 단추 하나");
    p.eval("window.got = null; document.addEventListener('copy', () => { window.got = document.activeElement.value ?? null })");
    p.click(".val.md button.cpy");
    p.wait_for("document.querySelector('.val.md button.cpy').getAttribute('aria-label') !== '코드 복사'");
    a.eq(p.eval("window.got"), json!("let a = 1;\n  b"), "코드 글자를 그대로 복사한다");
    a.eq(p.eval("document.querySelector('.val.md button.cpy').getAttribute('aria-label')"), json!("복사됨"), "복사했다고 알린다");
    a.eq(p.eval("document.querySelector('form.iedit textarea[name=body]').hidden"), json!(true), "단추를 눌러도 고치는 칸은 열리지 않는다");
    let again = r#"(() => { const v = document.querySelector('.val.md'); v.innerHTML = '<pre><code>둘</code></pre><pre><code>셋</code></pre>';
      return new Promise(r => setTimeout(() => r(v.querySelectorAll('.cbox > pre + button.cpy').length), 50)); })()"#;
    a.eq(p.eval(again), json!(2), "본문이 갈아 끼워지면 다시 단다");
    let size = p.eval("(() => { const r = document.querySelector('.val.md button.cpy').getBoundingClientRect(), w = document.querySelector('.val.md .cbox').getBoundingClientRect(); return [r.right <= w.right, r.top >= w.top]; })()");
    a.eq(size, json!([true, true]), "단추는 코드 상자 오른쪽 위 안에 있다");
    a.check(&mut c, "코드 블록의 '복사' 단추가 코드 글자를 복사한다");

    let mut a = Asserts::default();
    a.eq(
        p.eval(&paste_text("여기 글 보기", 3, 4, " https://a.b/c?d=1 \n")),
        json!(["여기 [글](https://a.b/c?d=1) 보기", 25, 25, true]),
        "고른 글이 링크 글이 되고 커서는 링크 뒤다",
    );
    a.eq(
        p.eval(&paste_text("글", 0, 1, "https://a.b/c_(d)")),
        json!(["[글](https://a.b/c_%28d%29)", 26, 26, true]),
        "주소의 괄호는 바꿔 넣는다",
    );
    a.eq(p.eval(&paste_text("글", 1, 1, "https://a.b"))[3].clone(), json!(false), "고른 글이 없으면 그냥 붙여 넣는다");
    a.eq(p.eval(&paste_text("글", 0, 1, "주소 https://a.b"))[3].clone(), json!(false), "주소만 든 글이 아니면 그냥 붙여 넣는다");
    a.eq(p.eval(&paste_text("글", 0, 1, "ftp://a.b"))[3].clone(), json!(false), "http, https 만 링크로 만든다");
    a.eq(p.eval(&paste_text("가\n나", 0, 3, "https://a.b"))[3].clone(), json!(false), "여러 줄을 골랐으면 그냥 붙여 넣는다");
    a.eq(p.eval(&paste_text("[가]", 0, 3, "https://a.b"))[3].clone(), json!(false), "대괄호가 든 글은 그냥 붙여 넣는다");
    a.eq(p.eval(&paste_text("http://x.y", 0, 10, "https://a.b"))[3].clone(), json!(false), "주소를 골랐으면 바꿔 넣는다");
    a.eq(p.eval(&paste_text("$a b$", 1, 2, "https://a.b"))[3].clone(), json!(false), "수식 안은 그냥 붙여 넣는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "글을 골라 주소를 붙여 넣으면 링크가 된다");
}

#[test]
fn preview_shows_rendered_text_without_saving() {
    let html = page_html();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/preview" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"html": "<p><strong>굵게</strong></p>"}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");
    // 새 글 칸(노트 남기기)을 만들어 글자를 넣고 포커스를 준다
    let made = r#"(() => { const f = document.createElement('form'); f.className = 'note';
      f.innerHTML = '<textarea name="log"></textarea><button>남기기</button>'; document.querySelector('main').append(f);
      const t = f.querySelector('textarea'); t.value = '**굵게**'; t.focus(); return !!f.querySelector('.pvb'); })()"#;
    let mut a = Asserts::default();
    a.eq(p.eval(made), json!(true), "글 칸에 포커스가 가면 미리보기 단추가 생긴다");
    p.click("form.note .pvb");
    p.wait_for("!document.querySelector('form.note .pv').hidden");
    a.eq(p.eval("document.querySelector('form.note .pv').innerHTML"), json!("<p><strong>굵게</strong></p>"), "받은 모양을 보여 준다");
    a.eq(p.eval("document.querySelector('form.note textarea').hidden"), json!(true), "글 칸은 숨는다");
    a.eq(json!(sent.borrow().clone()), json!([{"text": "**굵게**"}]), "쓴 글을 그대로 보낸다");
    a.eq(json!(p.eval("document.querySelector('form.note .pvb').textContent")), json!("계속 쓰기"), "단추가 바뀐다");
    p.click("form.note .pvb");
    a.eq(p.eval("[document.querySelector('form.note .pv').hidden, document.querySelector('form.note textarea').hidden, document.querySelector('form.note textarea').value]"), json!([true, false, "**굵게**"]), "다시 누르면 글 칸으로 돌아온다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "미리보기는 글을 저장하지 않고 변환 결과만 보여 준다");
}

#[test]
fn math_is_drawn_and_helped() {
    let html = page_of("분수 $\\frac{a}{b}$ 글\n\n$$\nx^2\n$$\n\n- [ ] 하나");
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");

    // 서버가 낸 MathML 을 브라우저가 수식으로 그린다(스크립트 없이). 분수는 위아래로 쌓여 한 줄 글자보다 높다
    let mut a = Asserts::default();
    let drawn = r#"(() => { const m = [...document.querySelectorAll('.val.md math')], f = document.querySelector('.val.md mfrac');
      const [num, den] = [...f.children].map(x => x.getBoundingClientRect());
      return [m.length, m.every(x => x.namespaceURI === 'http://www.w3.org/1998/Math/MathML'), num.bottom <= den.top + 1,
        m[1].getAttribute('display'), getComputedStyle(m[1]).display, !!m[1].closest('div.scroll'), document.querySelector('.val.md msup').getBoundingClientRect().width > 0]; })()"#;
    a.eq(p.eval(drawn), json!([2, true, true, "block", "block math", true, true]), "글 속 수식과 따로 선 수식");
    a.check(&mut c, "수식은 브라우저의 MathML 로 그린다");

    // 「/수식」 은 $ 한 쌍을 넣고 커서를 그 사이에 둔다. 수식 안에서만 「\」 뒤에 명령을 권한다
    let mut a = Asserts::default();
    a.eq(p.eval(OPEN), json!(true), "본문 칸에 커서");
    p.call("Input.insertText", json!({"text": "\\al"}));
    a.eq(p.eval(MENU), Value::Null, "수식 밖의 \\ 는 열지 않는다");
    p.eval(OPEN);
    p.call("Input.insertText", json!({"text": "/수식"}));
    a.eq(p.eval(MENU), json!(["수식$", "수식 줄$$"]), "수식 명령 둘");
    p.press("Enter");
    a.eq(p.eval(&format!("[{VALUE}, document.activeElement.selectionStart]")), json!(["$$", 1]), "커서는 $ 사이");
    p.call("Input.insertText", json!({"text": "\\al"}));
    a.eq(p.eval(MENU), json!(["\\alphaα"]), "수식 안에서는 명령을 권한다");
    p.press("Enter");
    a.eq(p.eval(VALUE), json!("$\\alpha$"), "고른 명령을 넣는다");
    p.call("Input.insertText", json!({"text": "+\\fr"}));
    p.press("Enter");
    a.eq(
        p.eval(&format!("[{VALUE}, document.activeElement.selectionStart]")),
        json!(["$\\alpha+\\frac{}{}$", 14]),
        "인수가 있으면 첫 괄호 안에 커서",
    );
    p.call("Input.insertText", json!({"text": "\\pi"}));
    a.eq(p.eval(MENU), Value::Null, "다 쓴 명령에는 창을 띄우지 않는다");
    p.eval("(() => { const t = document.activeElement; t.value = '$$\\n\\n$$'; t.setSelectionRange(3, 3); })()");
    p.call("Input.insertText", json!({"text": "\\su"}));
    a.eq(p.eval(MENU), json!(["\\sum∑", "\\subset⊂"]), "$$ 줄 사이도 수식 안이다");
    p.press("Escape");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "수식 명령을 넣고 수식 안에서 \\ 명령을 권한다");
}

fn chosen_doc(make: &str) -> String {
    format!(
        r#"(() => {{ const i = [...document.querySelectorAll('body > input[type=file]')].find(x => !x.accept), dt = new DataTransfer(); dt.items.add({make}); i.files = dt.files;
        i.dispatchEvent(new Event('change', {{bubbles: true}})); return [i.accept, i.multiple, i.hidden]; }})()"#
    )
}

#[test]
fn file_button_and_paste_attach_files() {
    let html = page_of("자료 [보고서.pdf](/file/3) 끝\n\n- [ ] 하나");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let pics: RefCell<usize> = RefCell::new(0);
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/file" if r.method == "POST" => {
            let head = |k: &str| r.headers.iter().find(|h| h.0.eq_ignore_ascii_case(k)).map(|h| h.1.clone()).unwrap_or_default();
            let name = engram_core::url::unquote(&head("x-engram-name"));
            sent.borrow_mut().push(json!({
                "name": name, "type": head("x-engram-type"), "ctype": head("content-type"), "edit": head("x-engram-edit"),
                "body": String::from_utf8_lossy(&r.body).into_owned(),
            }));
            Answer::json(200, &json!({"ok": true, "id": 3, "name": name, "url": "/file/3"}))
        }
        "/image" if r.method == "POST" => {
            *pics.borrow_mut() += 1;
            Answer::json(200, &json!({"ok": true, "id": 5, "url": "/img/5"}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md input[data-line]");
    p.eval(NO_PICKER);

    let mut a = Asserts::default();
    a.eq(
        p.eval("(() => { const l = document.querySelector('.val.md a[href^=\"/file/\"]'); return [l.getAttribute('href'), l.textContent, getComputedStyle(l).display]; })()"),
        json!(["/file/3", "보고서.pdf", "inline-flex"]),
        "본문의 /file/번호 는 파일 칩으로 보인다",
    );
    a.check(&mut c, "붙인 파일을 본문에 보인다");

    let mut a = Asserts::default();
    a.eq(p.eval(OPEN), json!(true), "본문 칸에 커서");
    p.call("Input.insertText", json!({"text": "앞 "}));
    a.ok(p.visible("form.iedit .docb"), "'파일' 단추가 보인다");
    let r = p.rect("form.iedit .docb");
    a.ok(r.h >= 44.0 && r.w >= 44.0, format!("손가락 크기: {}x{}", r.w, r.h));
    p.tap("form.iedit .docb");
    p.wait_for("window.opened === 1");
    let pdf = "new File(['%PDF-1'], '분기 [최종].pdf', {type: 'application/pdf'})";
    a.eq(p.eval(&chosen_doc(pdf)), json!(["", true, true]), "종류를 가리지 않는 숨은 고르개");
    p.until("올리기", |_| !sent.borrow().is_empty());
    p.wait_for(&format!("{VALUE}.endsWith('(/file/3)')"));
    a.eq(
        sent.borrow()[0].clone(),
        json!({"name": "분기 [최종].pdf", "type": "application/pdf", "ctype": "application/octet-stream", "edit": "1", "body": "%PDF-1"}),
        "바이트 그대로, 이름은 머리글로 보낸다",
    );
    a.eq(p.eval(VALUE), json!("앞 [분기 (최종).pdf](/file/3)"), "커서 자리에 링크 글자가 들어간다(대괄호는 괄호로)");
    a.check(&mut c, "'파일' 단추로 파일을 골라 넣는다");

    let mut a = Asserts::default();
    p.call("Input.insertText", json!({"text": "\n/파일"}));
    a.eq(p.eval(MENU), json!(["파일PDF, 문서 등"]), "명령에 파일이 있다");
    p.tap(".cmenu li");
    p.wait_for("window.opened === 2");
    let mixed = "new File([new Uint8Array([137,80,78,71,13,10,26,10])], 'a.png', {type: 'image/png'})";
    p.eval(&chosen_doc(mixed));
    p.until("그림은 그림으로", |_| *pics.borrow() == 1);
    a.eq(json!(sent.borrow().len()), json!(1), "그림을 고르면 그림 길로 올린다");
    a.check(&mut c, "'/파일' 명령, 그림은 그림으로");

    let mut a = Asserts::default();
    let big = "new File([new Uint8Array(10485761)], 'big.zip', {type: 'application/zip'})";
    p.eval("document.querySelector('form.iedit textarea[name=body]').focus()");
    p.tap("form.iedit .docb");
    p.wait_for("window.opened === 3");
    p.eval(&chosen_doc(big));
    p.wait_for("document.activeElement.validationMessage !== ''");
    a.eq(
        p.eval("document.activeElement.validationMessage"),
        json!("파일이 너무 커요(한 개 10MB까지)"),
        "10MB 를 넘으면 보내지 않고 알린다",
    );
    a.eq(json!(sent.borrow().len()), json!(1), "큰 파일은 보내지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "큰 파일은 거절한다");
}

/// 노트·작업일지 쓰는 칸의 단추(미리보기·그림·파일, 남기기)는 글 칸 아래 줄에 있다(2026-12-15). 글 칸 위에 얹혀 마지막 줄을 덮지 않는다.
/// 폭 1440 과 390 에서 단추 상자와 글 칸(미리보기 칸) 상자가 겹치지 않고, 단추끼리도 안 겹치고, 가로로 넘치지 않는다.
#[test]
fn write_box_buttons_sit_under_the_text() {
    let notes = Web::start(board()).body("/notes");
    let todo = with(&item(7, "보고서 쓰기", json!({})), json!({"project_id": 1, "body_parts": 1, "body_part": 1}));
    let task = Web::start(board().set("/item?id=7", todo).set("/links?id=7", no_links()).set("/journal?id=7", json!([]))).body("/item/7");
    // 글 칸(숨었으면 미리보기 칸)과 단추들의 상자. 겹침은 상자끼리 맞닿는 것을 넘어 1px 넘게 포개진 것만 센다
    let look = |form: &str| {
        format!(
            r#"(() => {{
  const f = document.querySelector({form:?}), t = f.querySelector('textarea'), pv = f.querySelector('.pv');
  const box = (t.hidden ? pv : t).getBoundingClientRect(), r = x => x.getBoundingClientRect();
  const hit = (a, b) => a.width > 0 && b.width > 0 && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
  const bar = f.querySelector(':scope > .cbar'), send = f.querySelector(':scope > button');
  const btns = [...bar.querySelectorAll('button'), send].filter(b => r(b).width > 0);
  return {{names: btns.map(b => b.textContent), over: btns.filter(b => hit(r(b), box)).map(b => b.textContent),
          each: btns.some((b, i) => btns.some((o, j) => i < j && hit(r(b), r(o)))), under: btns.every(b => r(b).top >= box.bottom - 1),
          page: document.documentElement.scrollWidth, w: innerWidth,
          // 접힌 칸 안(노트 목록의 「정렬/거르기」 안 거르기 칸의 날짜 칸)은 그려지지 않으니 세지 않는다. 재려고 읽으면 자리가 잡혀 화면 밖으로 나온 것처럼 보인다
          out: [...document.querySelectorAll('main *')].filter(x => {{ const q = r(x); return q.width > 0 && (q.right > innerWidth + 1 || q.left < -1) && !x.closest('.scroll') && x.checkVisibility(); }}).length}};
}})()"#
        )
    };
    let mut c = Checks::new("browser_compose.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1440, 900), "1440"), (View::new(390, 844).phone(), "390")] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&notes, ""),
            "/item/7" => Answer::html(&task, ""),
            "/preview" if r.method == "POST" => Answer::json(
                200,
                &json!({"html": "<p>첫 줄</p><p>둘째 줄</p><p>셋째 줄</p><p>넷째 줄</p><p>다섯째 줄</p><p>여섯째 줄</p>"}),
            ),
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        for (url, form) in [("https://engram.test/notes", "form.note.fields"), ("https://engram.test/item/7", "form.log")] {
            p.goto(url);
            let ta = format!("{form} textarea");
            // 폰의 노트 목록은 쓰는 칸이 접혀 있어 [+] 로 연다(노트 1-7)
            if form == "form.note.fields" {
                common::note_line(&mut p);
            }
            p.wait_shown(&ta);
            p.click(&ta);
            p.wait_shown(&format!("{form} > .cbar .pvb"));
            // 칸 높이보다 긴 글을 넣고 맨 끝 줄에 커서를 둔다
            p.eval(&format!(
                "(() => {{ const t = document.querySelector({ta:?}); t.value = Array.from({{length: 12}}, (_, i) => `${{i + 1}}번째 줄이에요. 끝까지 보여야 해요`).join('\\n'); t.dispatchEvent(new Event('input', {{bubbles: true}})); t.setSelectionRange(t.value.length, t.value.length); t.scrollTop = t.scrollHeight; }})()"
            ));
            for mode in ["쓰는 중", "미리보기"] {
                if mode == "미리보기" {
                    p.click(&format!("{form} .pvb"));
                    p.wait_for(&format!("!document.querySelector('{form} .pv').hidden"));
                }
                let v = p.eval(&look(form));
                let what = format!("{at} {form} {mode}");
                a.eq(v["over"].clone(), json!([]), format!("{what}: 글 칸을 덮는 단추 없음 (단추 {})", v["names"]));
                a.eq(v["under"].clone(), json!(true), format!("{what}: 단추는 모두 글 칸 아래"));
                a.eq(v["each"].clone(), json!(false), format!("{what}: 단추끼리 안 겹친다"));
                a.ok(v["page"].as_i64() <= v["w"].as_i64(), format!("{what}: 쪽이 가로로 넘치지 않는다 {} <= {}", v["page"], v["w"]));
                a.eq(v["out"].clone(), json!(0), format!("{what}: 화면 밖으로 밀린 요소 없음"));
                if let Ok(dir) = std::env::var("CBAR_SHOTS") {
                    use base64::Engine;
                    p.eval(&format!("document.querySelector({form:?}).scrollIntoView({{block: 'center'}})"));
                    let s = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
                    let png = base64::engine::general_purpose::STANDARD.decode(s["data"].as_str().unwrap()).unwrap();
                    std::fs::write(format!("{dir}/{at}-{}-{mode}.png", &form[5..8]), png).unwrap();
                }
            }
            // 화면을 떠날 때 쓰던 글을 묻지 않게 비운다
            p.eval(&format!("(() => {{ const f = document.querySelector({form:?}); f.querySelector('.pvb').click(); const t = f.querySelector('textarea'); t.value = ''; t.dispatchEvent(new Event('input', {{bubbles: true}})); }})()"));
        }
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 쓰는 칸 단추는 글 칸 아래"));
    }
}
