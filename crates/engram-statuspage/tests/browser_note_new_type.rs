//! 새 노트의 틀 고르기(2026-12-21, 노트 0-6). 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 새 노트 편집기(/notes/new: ⌥N, ⌘K ⇧Enter, 폰 [+] 의 「편집기」 가 모두 여기로 온다) 위 막대에 틀 고르기 칸이 있다.
//! 틀을 고르면 그 틀의 본문 틀이 제목 줄 아래에 채워진다(자리 표시는 날짜·요일·제목으로 바뀐다). 쓴 글이 있으면 건드리지 않고,
//! 채운 글 그대로면 다른 틀의 글로 바꾸거나 걷는다. 「틀 없음」 은 글 칸을 비워 둔다. 남기면 고른 틀이 같이 간다. 제목 줄이 비면 남기지 않는다.
//! 고른 틀은 쓰던 글과 같이 이 기기에 남아 다시 열어도 그대로다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `NOTE_NEW_TYPE_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTE_NEW_TYPE_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 지금 화면. `pick` 은 고르기 칸 [보이는가, 위 막대 안인가, 고른 값], `opts` 는 고를 수 있는 값들이다.
const NOW: &str = r#"(() => { const q = x => document.querySelector(x), s = q('form.ned select.ntype'), ta = q('form.ned textarea'),
    r = s.getBoundingClientRect(), b = q('form.ned .nbar').getBoundingClientRect();
  return { pick: [r.width > 0, r.left >= b.left && r.right <= b.right && r.top >= b.top && r.bottom <= b.bottom, s.value],
    opts: [...s.options].map(o => o.value), text: ta.value, caret: ta.selectionStart, toc: [...document.querySelectorAll('form.ned .ntoc button')].map(x => x.textContent),
    said: q('form.ned .said').textContent, kept: [localStorage.getItem('ntype'), localStorage.getItem('engram:draft:note:/notes/new') !== null],
    over: document.documentElement.scrollWidth - innerWidth, tall: document.documentElement.scrollHeight - innerHeight }; })()"#;

fn pick(p: &mut Page<'_>, name: &str) {
    p.eval(&format!(
        "(s => {{ s.value = {}; s.dispatchEvent(new Event('change', {{bubbles: true}})); }})(document.querySelector('form.ned select.ntype'))",
        json!(name)
    ));
}

fn web() -> Web {
    let day = now_day();
    let tree = json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "types": [], "areas": [], "projects": [],
                      "tags": [{"tag": "메모", "n": 2}], "today": []});
    let types = json!([
        {"name": "장소", "kind": "note", "props": [], "version": 1, "subkinds": [],
         "body": "### 한줄평\n\n### 정보\n- 간 날: {{date}} ({{weekday}})\n- 이름: {{title}}\n\n### 좋았던 점\n"},
        {"name": "독서", "kind": "note", "props": [{"name": "저자", "format": "text"}], "version": 1, "subkinds": [], "body": ""},
        {"name": "기억", "kind": "note", "props": [{"name": "종류", "format": "select", "options": ["선호"], "required": true}], "version": 1, "subkinds": []},
        {"name": "루틴", "kind": "note", "props": [], "version": 1, "subkinds": []},
        // 가져오기용 틀(옛 값을 적어 둔 칸이 있다)은 고르기 칸에 없다
        {"name": "볼트 노트", "kind": "note", "props": [{"name": "가져온 제목", "format": "text"}, {"name": "가져온 날짜", "format": "date"}], "version": 1, "subkinds": []},
        {"name": "project", "kind": "project", "props": [], "version": 1, "subkinds": ["project"]}]);
    Web::with(board().set(format!("/note_tree?day={day}"), tree).set("/types", types), Opts { owner: Some("user"), ..Opts::default() })
}

#[test]
fn new_note_picks_a_type_and_its_body_template_fills_the_empty_editor() {
    let web = web();
    let day = now_day();
    let wd = ["월", "화", "수", "목", "금", "토", "일"][weekday(day_of(&day)) as usize];
    let filled = |title: &str| format!("{title}\n\n### 한줄평\n\n### 정보\n- 간 날: {day} ({wd})\n- 이름: {title}\n\n### 좋았던 점\n");
    let mut c = Checks::new("browser_note_new_type.rs");
    let mut b = common::browser();
    for width in [1440, 390] {
        let view = if width > 700 { View::new(width, 900) } else { View::new(width, 844).phone() };
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes/new" => Answer::html(&web.body(r.path()), ""),
            "/item/7" => Answer::html("<main><h1>남긴 노트</h1></main>", ""),
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 7, "version": 1}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        p.goto("https://engram.test/notes/new");
        p.wait_shown("form.ned .ntools .pvb");
        let got = p.eval(NOW);
        a.eq(
            (got["pick"].clone(), got["opts"].clone(), got["text"].clone(), got["over"].clone(), got["tall"].clone()),
            (json!([true, true, ""]), json!(["", "장소", "독서"]), json!(""), json!(0), json!(0)),
            format!("위 막대의 틀 고르기 칸, 처음은 「틀 없음」 이고 글 칸은 비어 있다 {got}"),
        );
        shot(&mut p, &format!("{width}-틀없음"));

        // 틀을 고르면 본문 틀이 제목 줄 아래에 채워지고 커서는 제목 줄에 선다. 채운 글은 쓴 글이 아니라 쓰던 글로 남지 않는다
        pick(&mut p, "장소");
        p.idle(600);
        let got = p.eval(NOW);
        a.eq(
            (got["text"].clone(), got["caret"].clone(), got["toc"].clone(), got["kept"].clone(), got["over"].clone()),
            (json!(filled("")), json!(0), json!(["한줄평", "정보", "좋았던 점"]), json!(["장소", false]), json!(0)),
            format!("본문 틀이 채워진다 {got}"),
        );
        // 제목 줄이 비면 남기지 않는다(본문 틀의 첫 줄이 제목이 되지 않게)
        p.click("form.ned .nbar button.pri");
        p.idle(200);
        let got = p.eval(NOW);
        a.eq((got["said"].clone(), sent.borrow().len()), (json!("첫 줄에 제목을 적어 주세요."), 0), format!("제목 없이는 안 남긴다 {got}"));

        // 채운 글 그대로면 다른 틀로 바꿀 때 걷는다(본문 틀이 없는 틀, 「틀 없음」)
        pick(&mut p, "독서");
        a.eq(p.eval(NOW)["text"].clone(), json!(""), "본문 틀이 없는 틀로 바꾸면 채운 글을 걷는다");
        pick(&mut p, "장소");
        pick(&mut p, "");
        let got = p.eval(NOW);
        a.eq((got["text"].clone(), got["kept"].clone()), (json!(""), json!([null, false])), format!("「틀 없음」 은 비워 둔다 {got}"));

        // 제목을 먼저 적고 고르면 제목은 그대로, 그 아래에 채운다({{title}} 은 그 제목)
        p.click("form.ned textarea");
        p.type_text("성수 카페");
        pick(&mut p, "장소");
        let got = p.eval(NOW);
        a.eq(
            (got["text"].clone(), got["caret"].clone(), got["said"].clone()),
            (json!(filled("성수 카페")), json!(5), json!("")),
            format!("제목 아래에 채운다. 제목을 적으라는 말은 쓰기 시작하면 걷힌다 {got}"),
        );
        shot(&mut p, &format!("{width}-채움"));

        // 쓴 글이 있으면 틀을 바꿔도 글은 그대로다. 고른 틀은 쓰던 글과 같이 남아 다시 열어도 그대로다
        p.eval("(t => { t.setSelectionRange(t.value.length, t.value.length); })(document.querySelector('form.ned textarea'))");
        p.type_text("- 창가 자리");
        let mine = format!("{}- 창가 자리", filled("성수 카페"));
        pick(&mut p, "독서");
        a.eq(p.eval(NOW)["text"].clone(), json!(mine), "쓴 글은 건드리지 않는다");
        p.wait_for("localStorage.getItem('engram:draft:note:/notes/new') !== null");
        p.goto("https://engram.test/notes/new");
        p.wait_shown("form.ned .ntools .pvb");
        p.wait_for("document.querySelector('form.ned textarea').value !== ''");
        let got = p.eval(NOW);
        a.eq(
            (got["pick"][2].clone(), got["text"].clone(), got["over"].clone()),
            (json!("독서"), json!(mine), json!(0)),
            format!("다시 열어도 고른 틀과 쓰던 글 {got}"),
        );

        // 남기면 고른 틀이 같이 간다. 기기에 적어 둔 틀은 지운다
        p.click("form.ned .nbar button.pri");
        p.wait_for("location.pathname === '/item/7'");
        let first = sent.borrow()[0].clone();
        a.eq(
            (first["op"].clone(), first["type"].clone(), first["log"].clone()),
            (json!("note"), json!("독서"), json!(mine)),
            format!("틀과 글을 보낸다 {first}"),
        );
        a.eq(p.eval("localStorage.getItem('ntype')"), json!(null), "남기면 적어 둔 틀을 지운다");

        // 빠른 열기 ⇧Enter 가 들고 온 제목(#title=) 아래에도 채운다. 틀을 안 고르면 틀 없이 간다
        p.goto("https://engram.test/notes/new#title=%EC%9D%84%EC%A7%80%EB%A1%9C%20%EB%B0%A5%EC%A7%91");
        p.wait_shown("form.ned .ntools .pvb");
        p.wait_for("document.querySelector('form.ned textarea').value !== ''");
        a.eq(p.eval(NOW)["pick"][2].clone(), json!(""), "쓰던 글이 없으면 옛 틀을 되살리지 않는다");
        pick(&mut p, "장소");
        let got = p.eval(NOW);
        a.eq(
            (got["text"].clone(), got["kept"][1].clone()),
            (json!(filled("을지로 밥집")), json!(false)),
            format!("들고 온 제목 아래에 채운다 {got}"),
        );
        pick(&mut p, "");
        a.eq(p.eval(NOW)["text"].clone(), json!("을지로 밥집"), "걷으면 제목만 남는다");
        p.click("form.ned .nbar button.pri");
        p.wait_for("location.pathname === '/item/7'");
        let second = sent.borrow()[1].clone();
        a.eq(
            (second.get("type").cloned(), second["log"].clone()),
            (None, json!("을지로 밥집")),
            format!("틀 없는 노트는 틀을 안 보낸다 {second}"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 새 노트 틀 고르기"));
    }
}
