//! 노트 편집기(/notes/new, /item/<id>/edit)와 노트 목록 위 한 줄 입력(2026-12-15).
//! 목록의 한 줄 입력은 Enter 로 바로 남기고, 「편집기」 는 쓰던 글과 고른 태그를 들고 편집기로 간다.
//! 편집기는 메뉴 없이 화면을 다 쓰고 위 막대에 단추를 모으고(글 칸과 겹치지 않는다) 글 칸이 그 아래 화면을 다 쓴다. 옆 칸(태그·날짜·프로젝트·목차)은
//! 넓은 화면에서 접고 펴며 접은 상태를 기억하고, 폰에서는 「정보」 로 여는 아래 시트다. 쓰던 글은 기기에 남아 다시 열면 되살아난다.
//! 여기서 보는 것은 노트 틀을 못 그린 화면(이 시험의 가짜 API 에는 나무가 없다)과 좁은 화면의 모양이다. 틀 안의 편집기(노트 4-1)는 `browser_note_edit_frame` 이 본다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `NOTE_EDITOR_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTE_EDITOR_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 편집기의 상자들. 겹침은 맞닿는 것을 넘어 1px 넘게 포개진 것만 센다. 글 칸이 숨었으면(미리보기) 미리보기 칸으로 잰다.
const LOOK: &str = r#"(() => {
  const f = document.querySelector('form.ned'), t = f.querySelector('textarea'), pv = f.querySelector('.pv'), r = x => x.getBoundingClientRect();
  const box = r(t.hidden ? pv : t), side = f.querySelector('.nside'), bar = r(f.querySelector('.nbar'));
  const hit = (a, b) => a.width > 0 && b.width > 0 && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
  const btns = [...f.querySelectorAll('.nbar button, .nbar a')].filter(b => r(b).width > 0);
  return {names: btns.map(b => b.textContent), over: btns.filter(b => hit(r(b), box)).map(b => b.textContent),
          each: btns.some((b, i) => btns.some((o, j) => i < j && hit(r(b), r(o)))), inbar: btns.every(b => r(b).top >= bar.top - 1 && r(b).bottom <= bar.bottom + 1),
          fills: Math.round(innerHeight - box.bottom), top: Math.round(box.top - bar.bottom), side: r(side).width > 0, sideHit: hit(r(side), box) && getComputedStyle(side).position !== 'fixed',
          cover: (q => [q.left, q.top, innerWidth - q.right, innerHeight - q.bottom].every(n => Math.abs(n) < 1))(r(f)) && r(document.querySelector('nav')).width === 0, page: document.documentElement.scrollWidth, tall: document.documentElement.scrollHeight, w: innerWidth, h: innerHeight,
          out: [...document.querySelectorAll('main *')].filter(x => { const q = r(x); return q.width > 0 && (q.right > innerWidth + 1 || q.left < -1) && !x.closest('.scroll'); }).length};
})()"#;

const LONG: &str = r#"(() => { const t = document.querySelector('form.ned textarea');
  t.value = ['긴 노트 제목', '', '## 첫 절', ...Array.from({length: 40}, (_, i) => `${i + 1}번째 줄이에요. 끝까지 보여야 해요`), '```', '## 코드 안 제목', '```', '### 작은 절', '끝 줄'].join('\n');
  t.dispatchEvent(new Event('input', {bubbles: true})); t.setSelectionRange(t.value.length, t.value.length); t.scrollTop = t.scrollHeight; })()"#;

#[test]
fn note_editor_fills_the_screen_and_the_list_has_one_line() {
    let known = json!({"aliases": [], "ops": [], "tags": [
        {"tag": "메모", "n": 8, "notes": 8, "tasks": 0, "events": 0, "protected": true},
        {"tag": "독서", "n": 2, "notes": 2, "tasks": 0, "events": 0, "protected": false}]});
    let w = Web::start(board().set("/tags", known));
    let (list, editor) = (w.body("/notes"), w.body("/notes/new?tag=%EC%A7%80%EC%8B%9D"));
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_note_editor.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1440, 900), "1440"), (View::new(390, 844).phone(), "390")] {
        sent.borrow_mut().clear();
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&list, ""),
            "/notes/new" => Answer::html(&editor, ""),
            "/item/90" => Answer::html("<!doctype html><title>남긴 노트</title><main><h1>남긴 노트</h1></main>", ""),
            "/preview" if r.method == "POST" => Answer::json(200, &json!({"html": "<h1>긴 노트 제목</h1><p>본문</p>"})),
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 90, "version": 1, "status": "open"}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();

        // 목록: 한 줄 입력에서 Enter 로 바로 남긴다
        p.goto("https://engram.test/notes");
        common::note_line(&mut p);
        a.ok(p.rect("form.note[data-line] textarea").h <= 60.0, format!("{at}: 목록의 쓰는 칸은 한 줄 높이"));
        p.click("form.note[data-line] textarea");
        p.type_text("한 줄 메모");
        p.press("Enter");
        p.until("한 줄 입력이 보내진다", |_| !sent.borrow().is_empty());
        a.eq(
            json!([sent.borrow()[0]["op"], sent.borrow()[0]["log"], sent.borrow()[0]["tags"]]),
            json!(["note", "한 줄 메모", ["메모"]]),
            format!("{at}: Enter 로 남긴다"),
        );
        p.wait_for("document.querySelector('form.note[data-line] textarea').value === ''");
        // Shift+Enter 는 줄바꿈이고 보내지 않는다
        p.click("form.note[data-line] textarea");
        p.type_text("들고 갈 글");
        p.press("Shift+Enter");
        p.type_text("둘째 줄");
        a.eq(json!(sent.borrow().len()), json!(1), format!("{at}: Shift+Enter 는 보내지 않는다"));
        a.eq(p.value("form.note[data-line] textarea"), "들고 갈 글\n둘째 줄".to_owned(), format!("{at}: Shift+Enter 는 줄바꿈"));
        shot(&mut p, &format!("{at}-list"));

        // 「편집기」: 쓰던 글과 고른 태그를 들고 편집기로
        p.click("form.note[data-line] a.nfull");
        p.wait_shown("form.ned textarea");
        p.wait_shown("form.ned .ntools .pvb");
        a.eq(
            p.eval("[location.pathname, new URLSearchParams(location.search).getAll('tag')]"),
            json!(["/notes/new", ["메모"]]),
            format!("{at}: 고른 태그와 함께 편집기로 간다"),
        );
        a.eq(p.value("form.ned textarea"), "들고 갈 글\n둘째 줄".to_owned(), format!("{at}: 쓰던 글을 들고 간다"));
        a.eq(p.text("form.ned .nttl"), "들고 갈 글".to_owned(), format!("{at}: 첫 줄이 제목"));

        // 모양: 가로로 안 넘치고, 단추는 위 막대 안에 있어 글 칸과 안 겹치고, 글 칸이 화면 끝까지 쓴다
        p.eval(LONG);
        for mode in ["쓰는 중", "미리보기"] {
            if mode == "미리보기" {
                p.click("form.ned .pvb");
                p.wait_for("!document.querySelector('form.ned .pv').hidden");
            }
            let v = p.eval(LOOK);
            let what = format!("{at} {mode}");
            a.eq(v["over"].clone(), json!([]), format!("{what}: 글 칸을 덮는 단추 없음 (단추 {})", v["names"]));
            a.eq(v["inbar"].clone(), json!(true), format!("{what}: 단추는 모두 위 막대 안"));
            a.eq(v["each"].clone(), json!(false), format!("{what}: 단추끼리 안 겹친다"));
            a.eq(v["sideHit"].clone(), json!(false), format!("{what}: 옆 칸이 글 칸과 안 겹친다"));
            a.ok(v["page"].as_i64() <= v["w"].as_i64(), format!("{what}: 쪽이 가로로 넘치지 않는다 {} <= {}", v["page"], v["w"]));
            a.ok(
                v["tall"].as_i64() <= v["h"].as_i64(),
                format!("{what}: 쪽은 세로로 스크롤되지 않는다(글 칸 안에서 스크롤) {} <= {}", v["tall"], v["h"]),
            );
            a.eq(v["out"].clone(), json!(0), format!("{what}: 화면 밖으로 밀린 요소 없음"));
            a.eq(
                json!([v["top"].clone(), v["fills"].clone(), v["cover"].clone()]),
                json!([0, 0, true]),
                format!("{what}: 편집기가 화면을 다 쓰고(메뉴 없음), 글 칸은 위 막대 아래부터 화면 끝까지"),
            );
            shot(&mut p, &format!("{at}-{mode}"));
        }
        p.click("form.ned .pvb");
        p.wait_for("!document.querySelector('form.ned textarea').hidden");

        // 목차: 코드 안 제목은 빼고, 누르면 그 줄로 간다
        let toc = "[...document.querySelectorAll('form.ned .ntoc button')].map(b => b.textContent)";
        if at == "1440" {
            a.eq(p.eval(LOOK)["side"].clone(), json!(true), format!("{at}: 옆 칸이 펼쳐져 있다"));
            a.eq(p.eval(toc), json!(["첫 절", "작은 절"]), format!("{at}: 목차는 제목 줄(코드 안은 뺀다)"));
            p.click("form.ned .ntoc li:first-child button");
            a.eq(
                p.eval("(() => { const t = document.querySelector('form.ned textarea'); return [document.activeElement === t, t.value.slice(t.selectionStart, t.selectionStart + 6), t.scrollTop < 200]; })()"),
                json!([true, "## 첫 절", true]),
                format!("{at}: 목차를 누르면 그 줄에 커서가 가고 보이게 올라온다"),
            );
            // 접기: 「정보」 와 ⌘\ 로 접고 펴며, 접은 상태는 다시 열어도 남는다
            p.click("form.ned .ninfo");
            let v = p.eval(LOOK);
            a.eq(
                json!([v["side"].clone(), json!(p.attr("form.ned .ninfo", "aria-expanded"))]),
                json!([false, "false"]),
                format!("{at}: 「정보」 로 옆 칸을 접는다"),
            );
            a.ok(v["page"].as_i64() <= v["w"].as_i64() && v["out"] == json!(0), format!("{at}: 접어도 넘치지 않는다"));
            shot(&mut p, &format!("{at}-접음"));
            p.goto("https://engram.test/notes/new");
            p.wait_shown("form.ned .ntools .pvb");
            a.eq(p.eval(LOOK)["side"].clone(), json!(false), format!("{at}: 접은 상태를 기억한다"));
            p.click("form.ned textarea");
            p.press("Meta+\\");
            a.eq(p.eval(LOOK)["side"].clone(), json!(true), format!("{at}: ⌘\\ 로 다시 편다"));
        } else {
            a.eq(p.eval(LOOK)["side"].clone(), json!(false), format!("{at}: 폰에서는 옆 칸이 숨어 있다"));
            a.eq(p.eval("[...document.querySelectorAll('form.ned .ntools button')].filter(b => b.getBoundingClientRect().width > 0).map(b => b.textContent)"), json!(["미리보기"]), format!("{at}: 위 막대에는 미리보기만(그림·파일은 서식 줄)"));
            p.tap("form.ned .ninfo");
            p.wait_shown("form.ned .nside");
            let v = p.eval("(() => { const s = document.querySelector('form.ned .nside'), r = s.getBoundingClientRect(); return [getComputedStyle(s).position, Math.round(innerHeight - r.bottom), r.left, r.right <= innerWidth, r.height <= innerHeight * .71]; })()");
            a.eq(v, json!(["fixed", 0, 0, true, true]), format!("{at}: 「정보」 가 아래 시트를 연다"));
            a.eq(p.eval(toc), json!(["첫 절", "작은 절"]), format!("{at}: 시트에 목차가 있다"));
            a.ok(p.eval(LOOK)["page"].as_i64() <= Some(390), format!("{at}: 시트가 열려도 넘치지 않는다"));
            shot(&mut p, &format!("{at}-시트"));
            p.tap("form.ned .nshut");
            a.eq(p.eval(LOOK)["side"].clone(), json!(false), format!("{at}: 「닫기」 로 시트를 닫는다"));
            // 자판 위 서식 줄 끝에 그림과 파일이 있다
            p.tap("form.ned textarea");
            p.wait_shown("#fbar");
            a.eq(
                p.eval("[...document.querySelectorAll('#fbar button')].map(b => b.textContent).filter(t => t === '그림' || t === '파일')"),
                json!(["그림", "파일"]),
                format!("{at}: 서식 줄에 그림·파일"),
            );
            // 「강조」 는 고른 글을 == 로 감싼다(다시 보기 카드가 꺼내는 글)
            let was = p.eval("(() => { const t = document.querySelector('form.ned textarea'), v = t.value; t.value = '가 나 다'; t.setSelectionRange(2, 3); return v; })()");
            p.tap("#fbar button[aria-label='형광펜으로 강조']");
            a.eq(
                p.eval("document.querySelector('form.ned textarea').value"),
                json!("가 ==나== 다"),
                format!("{at}: 강조 단추가 고른 글을 감싼다"),
            );
            p.eval(&format!("(() => {{ const t = document.querySelector('form.ned textarea'); t.value = {was}; t.dispatchEvent(new Event('input', {{bubbles: true}})); }})()"));
        }

        // 쓰던 글 되살리기: 쓰고 나갔다 다시 열면 남아 있다
        p.eval(LONG);
        p.wait_for("/^임시 저장 \\d\\d:\\d\\d$/.test(document.querySelector('form.ned .nstate').textContent)");
        p.goto("https://engram.test/notes");
        common::note_line(&mut p);
        p.goto("https://engram.test/notes/new?tag=%EC%A7%80%EC%8B%9D");
        p.wait_shown("form.ned .ntools .pvb");
        a.ok(p.value("form.ned textarea").starts_with("긴 노트 제목\n\n## 첫 절\n1번째 줄"), format!("{at}: 쓰던 글이 되살아난다"));
        a.eq(p.text("form.ned .nttl"), "긴 노트 제목".to_owned(), format!("{at}: 되살린 글의 제목"));

        // 남기기: 고른 태그(주소의 태그 + 더한 태그), 날짜, 프로젝트를 함께 보내고 그 노트로 간다. 쓰던 글은 지운다
        if at == "390" {
            p.tap("form.ned .ninfo");
            p.wait_shown("form.ned .nside");
        }
        a.eq(
            p.eval("[...document.querySelectorAll('#ntags option')].map(o => o.value)"),
            json!(["메모", "독서"]),
            format!("{at}: 태그 자동 완성 목록"),
        );
        p.click("form.ned .ntag");
        p.type_text("독서");
        p.press("Enter");
        a.eq(json!(sent.borrow().len()), json!(1), format!("{at}: 태그 칸의 Enter 는 남기지 않는다"));
        p.eval("(() => { const f = document.querySelector('form.ned'); f.querySelector('[name=day]').value = '2026-12-01'; f.querySelector('[name=project_id]').value = '10'; })()");
        if at == "390" {
            p.tap("form.ned .nshut");
        }
        p.click("form.ned textarea");
        p.press("Meta+Enter");
        p.wait_for("location.pathname === '/item/90'");
        let got = sent.borrow()[1].clone();
        a.eq(
            json!([got["op"], got["tags"], got["day"], got["project_id"]]),
            json!(["note", ["지식", "독서"], "2026-12-01", 10]),
            format!("{at}: 태그·날짜·프로젝트를 함께 보낸다"),
        );
        a.ok(got["log"].as_str().is_some_and(|l| l.starts_with("긴 노트 제목\n\n## 첫 절")), format!("{at}: 쓴 글을 그대로 보낸다"));
        a.eq(p.eval("localStorage.getItem('engram:draft:note:/notes/new')"), Value::Null, format!("{at}: 남기면 쓰던 글 보관을 지운다"));

        // Esc 는 뒤로 가고 쓰던 글은 남는다
        p.goto("https://engram.test/notes/new");
        p.wait_shown("form.ned .ntools .pvb");
        p.click("form.ned textarea");
        p.type_text("나가도 남는 글");
        p.press("Escape");
        p.wait_for("location.pathname === '/notes'");
        a.ok(
            p.eval("JSON.parse(localStorage.getItem('engram:draft:note:/notes/new')).v") == json!("나가도 남는 글"),
            format!("{at}: Esc 로 나가도 쓰던 글이 기기에 남는다"),
        );
        p.eval("localStorage.clear()");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 노트 편집기와 한 줄 입력"));
    }
}

/// 있는 노트도 같은 편집기로 고친다(/item/<id>/edit, 2026-12-15). 글 칸은 본문, 제목은 옆 칸 맨 위이고 옆 칸 끝에 연결이 있다.
/// 바뀐 칸만 본문 고치기로 보내고 저장해도 편집기에 머문다(노트 4-2). 그사이 다른 곳에서 바뀌었으면 저장하지 않고 알린 뒤, 다시 누르면 새 판으로 저장한다.
/// 「노트」 와 Esc 로 노트 화면에 돌아간다. 자동 저장은 `browser_note_autosave.rs` 가 본다.
#[test]
fn existing_note_opens_in_the_same_editor() {
    let body = "첫 문단\n\n## 첫 절\n내용";
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body, "version": 3, "day": "2026-10-27"}));
    let links = json!({"out": [], "in": [{"id": 9, "kind": "mention", "label": "언급됨", "props": {}, "day": "2026-12-04", "item": {"id": 7, "kind": "note", "title": "부른 노트", "status": "active"}}]});
    let known =
        json!({"aliases": [], "ops": [], "tags": [{"tag": "독서", "n": 2, "notes": 2, "tasks": 0, "events": 0, "protected": false}]});
    let w = Web::start(board().set("/item?id=42", note).set("/links?id=42", links).set("/tags", known).set("/shares?item=42", json!([])));
    let (view, editor) = (w.body("/item/42"), w.body("/item/42/edit"));
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_note_editor.rs");
    let mut b = common::browser();
    for (size, at) in [(View::new(1440, 900), "1440"), (View::new(390, 844).phone(), "390")] {
        sent.borrow_mut().clear();
        let mut p = b.page(size, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&view, ""),
            "/item/42/edit" => Answer::html(&editor, ""),
            "/preview" if r.method == "POST" => Answer::json(200, &json!({"html": "<p>첫 문단</p><h2>첫 절</h2>"})),
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                // 첫 저장은 그사이 다른 곳에서 바뀐 것으로 답한다(판 4). 둘째는 받는다
                if sent.borrow().len() == 1 {
                    Answer::json(
                        409,
                        &json!({"error": "version_conflict", "item": {"id": 42, "version": 4, "title": "회고", "body": "남이 고친 글"}}),
                    )
                } else {
                    Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 5}}))
                }
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();

        // 노트 화면의 「편집기」 가 이 편집기를 연다
        p.goto("https://engram.test/item/42");
        p.wait_shown(".dochead a.nedit");
        a.ok(p.eval("(() => { const r = document.querySelector('.dochead a.nedit').getBoundingClientRect(); return r.right <= innerWidth && document.documentElement.scrollWidth <= innerWidth; })()") == json!(true), format!("{at}: 노트 화면이 넘치지 않는다"));
        p.click(".dochead a.nedit");
        p.wait_shown("form.ned .ntools .pvb");
        a.eq(p.eval("location.pathname"), json!("/item/42/edit"), format!("{at}: 「편집기」 가 편집기를 연다"));
        a.eq(
            p.eval("(() => { const f = document.querySelector('form.ned'), g = n => f.querySelector(`[name=${n}]`).value; return [g('body'), g('title'), g('day'), f.querySelector('.nttl').textContent, [...f.querySelectorAll('button.nt[aria-pressed=true]')].map(b => b.dataset.tag)]; })()"),
            json!([body, "회고", "2026-10-27", "회고", ["회고"]]),
            format!("{at}: 본문·제목·날짜·태그가 채워져 있다"),
        );
        a.eq(p.eval("[document.querySelector('form.ned .nlinks').textContent.includes('부른 노트'), document.querySelector('form.ned .nlinks').textContent.includes('12/4'), [...document.querySelectorAll('form.ned .ntoc button')].map(b => b.textContent)]"), json!([true, true, ["첫 절"]]), format!("{at}: 옆 칸에 연결(날짜 포함)과 목차"));

        // 모양: 새 노트 편집기와 같다
        for mode in ["쓰는 중", "미리보기"] {
            if mode == "미리보기" {
                p.click("form.ned .pvb");
                p.wait_for("!document.querySelector('form.ned .pv').hidden");
            }
            let v = p.eval(LOOK);
            let what = format!("{at} {mode}");
            a.eq(
                json!([v["over"].clone(), v["each"].clone(), v["sideHit"].clone(), v["out"].clone()]),
                json!([[], false, false, 0]),
                format!("{what}: 단추와 글 칸이 안 겹치고 밀린 요소 없음 (단추 {})", v["names"]),
            );
            a.eq(v["inbar"].clone(), json!(true), format!("{what}: 단추는 모두 위 막대 안"));
            a.ok(
                v["page"].as_i64() <= v["w"].as_i64() && v["tall"].as_i64() <= v["h"].as_i64(),
                format!("{what}: 쪽이 넘치지 않는다 {}x{} <= {}x{}", v["page"], v["tall"], v["w"], v["h"]),
            );
            a.eq(
                json!([v["top"].clone(), v["fills"].clone(), v["cover"].clone()]),
                json!([0, 0, true]),
                format!("{what}: 편집기가 화면을 다 쓴다"),
            );
            shot(&mut p, &format!("edit-{at}-{mode}"));
        }
        p.click("form.ned .pvb");
        p.wait_for("!document.querySelector('form.ned textarea').hidden");

        // 고치기: 본문에 한 줄 더하고, 옆 칸에서 제목·태그·프로젝트를 바꾼다
        p.click("form.ned textarea");
        p.type_text(" 덧붙임");
        p.wait_for("/^임시 저장 \\d\\d:\\d\\d$/.test(document.querySelector('form.ned .nstate').textContent)");
        a.ok(
            p.eval("JSON.parse(localStorage.getItem('engram:draft:note:/item/42/edit')).v") == json!(format!("{body} 덧붙임")),
            format!("{at}: 쓰던 글은 노트 번호별 자리에 남는다"),
        );
        if at == "390" {
            p.tap("form.ned .ninfo");
            p.wait_shown("form.ned .nside");
            shot(&mut p, &format!("edit-{at}-시트"));
        }
        p.eval("(() => { const f = document.querySelector('form.ned'), t = f.querySelector('[name=title]'); t.value = '고친 제목'; t.dispatchEvent(new Event('input', {bubbles: true})); f.querySelector('[name=project_id]').value = '10'; })()");
        a.eq(p.text("form.ned .nttl"), "고친 제목".to_owned(), format!("{at}: 제목 칸을 고치면 위 막대 제목도 바뀐다"));
        p.click("form.ned .ntag");
        p.type_text("독서");
        p.press("Enter");
        if at == "390" {
            p.tap("form.ned .nshut");
        }

        // 버전 충돌: 저장하지 않고 알리고, 쓴 글은 그대로 둔다
        p.click("form.ned .nbar button.pri");
        p.wait_for("document.querySelector('form.ned .said').textContent !== ''");
        a.eq(json!(sent.borrow()[0]), json!({"op": "iset", "id": 42, "version": 3, "title": "고친 제목", "body": format!("{body} 덧붙임"), "project_id": 10, "tag_list": ["회고", "독서"]}), format!("{at}: 바뀐 칸만 보낸다(날짜는 안 바꿨다)"));
        a.ok(p.text("form.ned .said").starts_with("다른 곳에서 먼저 바뀌었어요."), format!("{at}: 버전 충돌을 알린다"));
        a.eq(
            json!([p.eval("location.pathname"), json!(p.value("form.ned textarea"))]),
            json!(["/item/42/edit", format!("{body} 덧붙임")]),
            format!("{at}: 충돌이면 떠나지 않고 쓴 글이 남는다"),
        );
        let v = p.eval(LOOK);
        a.eq(
            json!([v["over"].clone(), v["out"].clone(), json!(v["page"].as_i64() <= v["w"].as_i64())]),
            json!([[], 0, true]),
            format!("{at}: 안내가 떠도 단추와 글 칸이 안 겹치고 넘치지 않는다"),
        );
        shot(&mut p, &format!("edit-{at}-충돌"));

        // 확인하고 다시 누르면 새 판으로 저장한다. 저장해도 편집기에 머문다(노트 4-2)
        p.click("form.ned textarea");
        p.press("Meta+Enter");
        p.wait_for("/^저장됨 \\d\\d:\\d\\d$/.test(document.querySelector('form.ned .nstate').textContent)");
        a.eq(
            json!([
                p.eval("location.pathname"),
                p.eval("document.querySelector('form.ned').dataset.version"),
                json!(p.text("form.ned .said"))
            ]),
            json!(["/item/42/edit", "5", ""]),
            format!("{at}: 저장해도 편집기에 머물고 판을 새로 맞추고 안내를 지운다"),
        );
        a.eq(
            json!([sent.borrow()[1]["version"], sent.borrow()[1]["title"]]),
            json!([4, "고친 제목"]),
            format!("{at}: 다시 누르면 새 판으로 보낸다"),
        );
        a.eq(
            p.eval("localStorage.getItem('engram:draft:note:/item/42/edit')"),
            Value::Null,
            format!("{at}: 저장하면 쓰던 글 보관을 지운다"),
        );

        // 바꾼 것이 없으면 보내지 않는다. 「노트」 로 돌아간다. Esc 도 뒤로
        p.click("form.ned .nbar button.pri");
        p.click("form.ned .nback");
        p.wait_for("location.pathname === '/item/42'");
        a.eq(json!(sent.borrow().len()), json!(2), format!("{at}: 바꾼 것이 없으면 보내지 않는다"));
        p.goto("https://engram.test/item/42/edit");
        p.wait_shown("form.ned .ntools .pvb");
        p.click("form.ned textarea");
        p.press("Escape");
        p.wait_for("location.pathname === '/item/42'");
        p.eval("localStorage.clear()");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 있는 노트 편집기"));
    }
}

/// 웹에서 담기(2026-12-15): 노트 목록의 북마클릿 링크와, `#title=&url=&text=` 로 열린 편집기가 글 칸을 채우는 것.
#[test]
fn web_clip_fills_the_editor_from_the_hash() {
    let w = Web::start(board());
    let (list, editor) = (w.body("/notes"), w.body("/notes/new"));
    assert!(!list.to_lowercase().contains("javascript:"), "HTML 에는 북마클릿 글이 없다");
    let mut c = Checks::new("browser_note_editor.rs");
    let mut b = common::browser();
    const DRAFT: &str = "JSON.parse(localStorage.getItem('engram:draft:note:/notes/new'))?.v ?? null";
    const FILLED: &str = "웹 [제목]\n\n> 고른 문장\n>\n> 둘째 문단\n\n[웹 (제목)](https://example.com/a_%28b%29?q=1)";
    for (view, at) in [(View::new(1440, 900), "1440"), (View::new(390, 844).phone(), "390")] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&list, ""),
            "/notes/new" => Answer::html(&editor, ""),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();

        // 목록: 링크는 넓은 화면에만 보이고, 북마클릿 글은 화면이 뜬 뒤 이 화면의 주소로 만들어진다. 여기서 누르면 쓰는 법만 알린다
        p.goto("https://engram.test/notes");
        common::note_line(&mut p);
        let href = p.attr("a.nclip", "href").unwrap_or_default();
        a.ok(
            href.starts_with("javascript:") && href.contains("\"https://engram.test/notes/new#\""),
            format!("{at}: 북마클릿 주소: {href}"),
        );
        // 화면을 다시 읽어 링크가 새로 그려져도 북마클릿 주소가 다시 들어간다(안 그러면 북마크 막대에 /notes/new 가 저장된다)
        p.eval("(() => { document.querySelector('a.nclip').setAttribute('href', '/notes/new'); document.dispatchEvent(new Event('engram:reloaded')); })()");
        a.ok(p.attr("a.nclip", "href").unwrap_or_default().starts_with("javascript:"), format!("{at}: 다시 읽은 뒤에도 북마클릿 주소"));
        if at == "1440" {
            p.click("a.nclip");
            a.eq(
                json!([
                    p.text("form.note[data-line] .said"),
                    p.eval("location.pathname"),
                    p.eval("document.querySelector('form.note[data-line] .said').classList.contains('note')")
                ]),
                json!(["북마크 막대로 끌어다 놓고, 담을 웹 페이지에서 눌러 주세요", "/notes", true]),
                format!("{at}: 목록에서 누르면 안내만"),
            );
        } else {
            a.eq(p.eval("document.querySelector('a.nclip').getBoundingClientRect().width"), json!(0), format!("{at}: 폰에서는 숨는다"));
        }
        a.ok(p.eval("document.documentElement.scrollWidth <= innerWidth") == json!(true), format!("{at}: 목록이 넘치지 않는다"));
        shot(&mut p, &format!("{at}-clip-list"));

        // 북마클릿을 돌리면 보던 페이지의 제목·주소·고른 문장을 # 뒤에 실은 편집기 주소를 연다(팝업이 막히면 그 탭에서 — 여기서는 연 주소만 본다)
        let opened = p.eval(
            "(() => { let u = null; const open = window.open; window.open = x => { u = x; return {}; }; document.title = '웹 [제목]'; \
             (0, eval)(decodeURI(document.querySelector('a.nclip').href.slice(11))); window.open = open; return u; })()",
        );
        let opened = opened.as_str().unwrap_or_default().to_owned();
        a.ok(
            opened.starts_with("https://engram.test/notes/new#title=") && opened.contains("&url=https%3A%2F%2Fengram.test%2Fnotes&text="),
            format!("{at}: 북마클릿이 여는 주소: {opened}"),
        );

        // 편집기: 제목, 고른 문장(인용), 링크로 채우고 주소에서 # 을 지운다. 위 막대 제목도 따라온다
        let hash = "title=%EC%9B%B9+%5B%EC%A0%9C%EB%AA%A9%5D&url=https%3A%2F%2Fexample.com%2Fa_(b)%3Fq%3D1&text=%EA%B3%A0%EB%A5%B8+%EB%AC%B8%EC%9E%A5%0A%0A%EB%91%98%EC%A7%B8+%EB%AC%B8%EB%8B%A8";
        p.goto(&format!("https://engram.test/notes/new#{hash}"));
        p.wait_shown("form.ned .ntools .pvb");
        a.eq(p.value("form.ned textarea"), FILLED.to_owned(), format!("{at}: 글 칸이 찬다"));
        a.eq(
            json!([p.eval("location.hash"), p.eval("location.pathname")]),
            json!(["", "/notes/new"]),
            format!("{at}: 주소에서 # 을 지운다"),
        );
        a.eq(p.text("form.ned .nttl"), "웹 [제목]".to_owned(), format!("{at}: 위 막대 제목"));
        let v = p.eval(LOOK);
        a.ok(v["page"].as_i64() <= v["w"].as_i64() && v["out"] == json!(0), format!("{at}: 넘치지 않는다: {v}"));
        shot(&mut p, &format!("{at}-clip-editor"));
        // 담은 글은 기기에 남아, # 이 지워진 주소로 다시 열어도 그대로다
        p.wait_for(&format!("({DRAFT}) !== null"));
        p.goto("https://engram.test/notes");
        common::note_line(&mut p);
        p.goto("https://engram.test/notes/new");
        p.wait_shown("form.ned .ntools .pvb");
        a.eq(p.value("form.ned textarea"), FILLED.to_owned(), format!("{at}: 다시 열어도 남는다"));

        // 쓰던 글이 있으면 덮지 않고 그 뒤에 잇는다. http·https 가 아닌 주소는 링크로 만들지 않는다
        p.eval("localStorage.setItem('engram:draft:note:/notes/new', JSON.stringify({v: '쓰던 글\\n', base: '', at: Date.now()}))");
        p.goto("https://engram.test/notes");
        common::note_line(&mut p);
        p.goto("https://engram.test/notes/new#title=%EB%91%98%EC%A7%B8&url=javascript%3Aalert(1)");
        p.wait_shown("form.ned .ntools .pvb");
        a.eq(p.value("form.ned textarea"), "쓰던 글\n\n둘째".to_owned(), format!("{at}: 쓰던 글 뒤에 잇는다"));
        p.wait_for(&format!("({DRAFT}) === '쓰던 글\\n\\n둘째'"));

        // 제목만 온 것(빠른 열기 Shift+Enter): 글 칸은 차지만 아무것도 안 쓰고 나가면 쓰던 글로 남지 않는다. 이어서 쓰면 남는다
        p.eval("localStorage.clear()");
        p.goto("https://engram.test/notes");
        common::note_line(&mut p);
        p.goto("https://engram.test/notes/new#title=%EB%8B%AD");
        p.wait_shown("form.ned .ntools .pvb");
        a.eq(json!([p.value("form.ned textarea"), p.eval("location.hash")]), json!(["닭", ""]), format!("{at}: 제목만 채운다"));
        p.goto("https://engram.test/notes");
        common::note_line(&mut p);
        a.eq(p.eval(DRAFT), json!(null), format!("{at}: 안 쓰고 나가면 쓰던 글이 없다"));
        p.goto("https://engram.test/notes/new#title=%EB%8B%AD");
        p.wait_shown("form.ned .ntools .pvb");
        p.focus("form.ned textarea");
        p.type_text(" 사기");
        p.wait_for(&format!("({DRAFT})?.includes('사기')"));
        a.ok(p.eval(DRAFT).as_str().is_some_and(|v| v.contains('닭')), format!("{at}: 이어서 쓰면 제목까지 남는다"));

        // 담는 것이 아닌 # 은 건드리지 않는다
        p.eval("localStorage.clear()");
        p.goto("https://engram.test/notes");
        common::note_line(&mut p);
        p.goto("https://engram.test/notes/new#other");
        p.wait_shown("form.ned .ntools .pvb");
        a.eq(json!([p.value("form.ned textarea"), p.eval("location.hash")]), json!(["", "#other"]), format!("{at}: 다른 # 은 그대로"));
        p.eval("localStorage.clear()");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 웹에서 담기"));
    }
}

/// 넓은 화면(1440px 이상) 편집기의 「나란히」(2026-12-17). 켜면 글 칸 오른쪽에 미리보기가 늘 보이고 쓰는 대로 다시 그린다.
/// 켠 것은 기기에 남아 다시 열어도 나란히다. 1440px 밑에서는 단추가 숨고 바꿔 보기 그대로다.
#[test]
fn wide_editor_shows_preview_side_by_side() {
    let w = Web::start(board());
    let editor = w.body("/notes/new");
    let mut c = Checks::new("browser_note_editor.rs");
    let mut b = common::browser();
    const SIDE: &str = r#"(() => { const f = document.querySelector('form.ned'), r = x => x.getBoundingClientRect(), t = r(f.querySelector('textarea')), v = r(f.querySelector('.pv')), s = r(f.querySelector('.nside'));
      return {split: f.classList.contains('split'), apart: t.width > 300 && v.width > 300 && t.right <= v.left + 1 && (s.width === 0 || v.right <= s.left + 1) && Math.abs(t.top - v.top) < 1,
              pvb: r(f.querySelector('.pvb')).width, page: document.documentElement.scrollWidth <= innerWidth, text: f.querySelector('.pv').textContent}; })()"#;
    for (view, at) in [(View::new(1440, 900), "1440"), (View::new(1280, 800), "1280")] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes/new" => Answer::html(&editor, ""),
            "/preview" if r.method == "POST" => {
                Answer::json(200, &json!({"html": format!("<p>{}</p>", r.json()["text"].as_str().unwrap_or(""))}))
            }
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        p.goto("https://engram.test/notes/new");
        p.wait_shown("form.ned .ntools .pvb");
        if at == "1280" {
            a.eq(
                p.eval("document.querySelector('form.ned .nsp').getBoundingClientRect().width"),
                json!(0),
                format!("{at}: 「나란히」 는 숨는다"),
            );
            p.eval("localStorage.setItem('nsplit', '1')");
            p.goto("https://engram.test/notes/new");
            p.wait_shown("form.ned .ntools .pvb");
            let v = p.eval(SIDE);
            a.eq(
                json!([v["split"].clone(), p.eval("document.querySelector('form.ned .pv').hidden")]),
                json!([false, true]),
                format!("{at}: 기억해 둔 나란히도 좁은 화면에서는 바꿔 보기"),
            );
        } else {
            p.click("form.ned textarea");
            p.type_text("첫 글");
            p.click("form.ned .nsp");
            p.wait_for("document.querySelector('form.ned .pv').textContent === '첫 글'");
            let v = p.eval(SIDE);
            a.eq(
                json!([
                    v["split"].clone(),
                    v["apart"].clone(),
                    v["pvb"].clone(),
                    v["page"].clone(),
                    p.attr("form.ned .nsp", "aria-pressed")
                ]),
                json!([true, true, 0, true, "true"]),
                format!("{at}: 글 칸과 미리보기가 나란히, 안 겹치고 안 넘친다 {v}"),
            );
            shot(&mut p, "1440-나란히");
            p.click("form.ned textarea");
            p.type_text(" 더");
            p.wait_for("document.querySelector('form.ned .pv').textContent === '첫 글 더'");
            a.ok(true, format!("{at}: 쓰는 대로 미리보기가 따라온다"));
            p.click("form.ned .ninfo");
            a.eq(p.eval(SIDE)["apart"].clone(), json!(true), format!("{at}: 옆 칸을 접어도 나란히"));
            p.click("form.ned .ninfo");
            p.goto("https://engram.test/notes/new");
            p.wait_shown("form.ned > .pv");
            p.wait_for("document.querySelector('form.ned .pv').textContent === '첫 글 더'");
            a.eq(p.eval(SIDE)["split"].clone(), json!(true), format!("{at}: 다시 열어도 나란히"));
            p.click("form.ned .nsp");
            let v = p.eval(SIDE);
            a.eq(
                json!([
                    v["split"].clone(),
                    p.eval("document.querySelector('form.ned .pv').hidden"),
                    v["pvb"].as_f64().is_some_and(|w| w > 0.0)
                ]),
                json!([false, true, true]),
                format!("{at}: 끄면 바꿔 보기로"),
            );
        }
        p.eval("localStorage.clear()");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 나란히 미리보기"));
    }
}
