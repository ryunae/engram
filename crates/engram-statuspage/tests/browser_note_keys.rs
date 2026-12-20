//! 키보드 훑기(2026-12-20, 노트 1-6). 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 넓은 화면의 노트 한 장 화면: j, k 는 어디서나, 위아래 화살표는 목록의 줄에 초점이 있을 때 줄을 옮기고 본문만 바꿔 끼운다(쪽을 옮기지 않는다).
//! Enter 는 본문으로 초점을 옮기고 그 뒤 화살표는 가로채지 않는다. 키를 누르고 있으면 줄만 옮기고 뗄 때 한 번 받는다.
//! 좌우 화살표는 나무 가지를 접고 편다(나무에 초점이 있으면 그 가지, 아니면 지금 목록의 가지). 접고 편 것은 기기에 남는다.
//! 글 칸, 빠른 열기(⌘K) 창, 쓰던 글이 있을 때, 꾸밈 키와 함께일 때는 가로채지 않는다.
//! `/notes` 는 미리 읽기 칸이 바뀌고, 미리 읽기를 끄면 초점만 옮긴다. `/` 는 그 화면의 노트 검색 칸으로 간다. 폰(1200px 아래)은 아무것도 달라지지 않는다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// 지금 화면. `focus` 는 초점이 있는 곳(줄이면 그 주소), `last` 는 마지막 키와 그 키를 화면이 가로챘는지다.
const NOW: &str = r#"(() => { const q = x => document.querySelector(x), f = document.activeElement;
  return { at: location.pathname + location.search, h1: q('.dochead h1')?.textContent ?? null, kept: window.kept === 1,
    focus: !f ? null : f.matches('main > .sheet.doc') ? 'doc' : f.matches('.npane') ? 'pane' : f.matches('a') ? f.getAttribute('href')
      : f.matches('input') ? (f.closest('nav') ? 'nav' : f.closest('dialog') ? 'go' : 'find') : f.tagName,
    cur: [...document.querySelectorAll('main ul.log a[aria-current]')].map(a => a.getAttribute('href')),
    pane: q('.npane h2')?.textContent ?? null, last: window.last ?? null,
    tags: q('.ntr details[data-k=tags]')?.open ?? null, house: q('.ntr details[data-k=a20]')?.open ?? null,
    saved: JSON.parse(localStorage.getItem('ntree') || '{}'),
    over: document.documentElement.scrollWidth - innerWidth }; })()"#;
/// 쪽을 옮기면 사라지는 표시와, 화면 스크립트 뒤에 듣는 키 기록
const KEEP: &str =
    "window.kept = 1; window.last = null; document.addEventListener('keydown', e => { window.last = [e.code, e.defaultPrevented]; })";

fn h1(title: &str) -> String {
    format!("document.querySelector('.dochead h1')?.textContent === '{title}'")
}

/// 자판에 없는 키(한글 자리, 누르고 있기)는 직접 보낸다
fn raw(p: &mut Page<'_>, kind: &str, key: &str, repeat: bool) {
    p.call("Input.dispatchKeyEvent", json!({"type": kind, "key": key, "code": "KeyJ", "windowsVirtualKeyCode": 74, "autoRepeat": repeat}));
}

fn slash(p: &mut Page<'_>) {
    p.call("Input.dispatchKeyEvent", json!({"type": "keyDown", "key": "/", "code": "Slash", "windowsVirtualKeyCode": 191, "text": "/"}));
    p.call("Input.dispatchKeyEvent", json!({"type": "keyUp", "key": "/", "code": "Slash", "windowsVirtualKeyCode": 191}));
}

#[test]
fn keys_walk_the_note_list_and_fold_the_tree_on_wide_screens() {
    let note = |id: i64, title: &str| {
        with(
            &said(),
            json!({"id": id, "title": title, "body": format!("{title}의 본문"), "body_parts": 1, "body_part": 1, "project_id": null, "tags": ["메모"]}),
        )
    };
    let shop = json!({"project_id": 5, "project": "가게", "created_by": "user",
                      "areas": [{"id": 21, "name": "부엌", "link_id": null, "via": "가게", "parent": {"id": 20, "name": "집"}}]});
    let tree = json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "types": [],
                      "areas": [{"id": 20, "name": "집", "parent_id": null, "n": 5}, {"id": 21, "name": "부엌", "parent_id": 20, "n": 3}],
                      "projects": [{"id": 5, "name": "가게", "subkind": "project", "n": 2, "areas": [21]}],
                      "tags": [{"tag": "메모", "n": 3}], "today": []});
    let rows: Vec<_> = (0..50).map(|i| note_row(200 + i, &format!("가게 줄 {i}"), json!(["메모"]), "")).collect();
    let narrowed = with(
        &notes(),
        json!({"total": 2, "items": [note_row(7, "첫 노트", json!(["메모"]), ""), note_row(8, "둘째 노트", json!(["메모"]), "")]}),
    );
    let day = now_day();
    let mut stub = board()
        .set(format!("/note_tree?day={day}"), tree.clone())
        .set(format!("/note_tree?day={day}&who=bot"), tree)
        .set("/items?kind=note&tag=%EB%A9%94%EB%AA%A8&not_by=user&limit=50", narrowed)
        .set("/items?kind=note&by=user&project=5&limit=50", with(&notes(), json!({"total": 50, "items": rows})))
        .set("/item?id=7", note(7, "첫 노트"))
        .set("/item?id=8", note(8, "둘째 노트"));
    for id in [7, 8, 200, 201, 203] {
        stub = stub.set(format!("/links?id={id}"), json!({"out": [], "in": []}));
        if id >= 200 {
            stub = stub.set(format!("/item?id={id}"), with(&note(id, &format!("가게 줄 {}", id - 200)), shop.clone()));
        }
    }
    let web = Web::with(stub, Opts { owner: Some("user"), ..Opts::default() });
    let cond = "in=tag%3A%EB%A9%94%EB%AA%A8&in=who%3Abot";
    let (first, second) = (format!("/item/7?{cond}"), format!("/item/8?{cond}"));
    let list = "/notes?tag=%EB%A9%94%EB%AA%A8&who=bot";
    let mut c = Checks::new("browser_note_keys.rs");
    let mut b = common::browser();
    for (width, phone) in [(1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        // 문서 요청(쪽을 옮긴 횟수)과 스크립트가 받은 노트 화면
        let (loads, got) = (RefCell::new(0), RefCell::new(Vec::new()));
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            x if x == "/notes" || x.starts_with("/item/") => {
                if r.navigation {
                    *loads.borrow_mut() += 1;
                } else {
                    got.borrow_mut().push(r.pathname().to_owned());
                }
                Answer::html(&web.body(r.path()), "")
            }
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        p.goto(&format!("https://engram.test{first}"));
        p.wait_shown(".sheet.doc");
        if phone {
            // 1200px 아래는 달라지는 것이 없다: 키를 가로채지 않고 쪽도 그대로다
            p.eval(KEEP);
            p.press("j");
            p.press("ArrowLeft");
            p.idle(200);
            let now = p.eval(NOW);
            a.eq(
                (now["at"].clone(), now["kept"].clone(), now["last"].clone(), now["over"].clone()),
                (json!(first), json!(true), json!(["ArrowLeft", false]), json!(0)),
                format!("폰의 노트 화면은 그대로 {now}"),
            );
            p.goto(&format!("https://engram.test{list}"));
            p.wait_shown("main ul.log a");
            p.eval(KEEP);
            p.press("j");
            p.idle(200);
            let now = p.eval(NOW);
            a.eq(
                (now["at"].clone(), now["kept"].clone(), now["last"].clone(), now["over"].clone()),
                (json!(list), json!(true), json!(["KeyJ", false]), json!(0)),
                format!("폰의 목록은 그대로 {now}"),
            );
            a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
            drop(p);
            a.check(&mut c, format!("{width}: 키보드 훑기"));
            continue;
        }
        p.wait_for("document.querySelector('.dochead .nlt')");
        p.eval(KEEP);

        // j 는 초점이 어디에 있든 다음 줄로 간다: 쪽을 옮기지 않고 본문만 바뀌며 초점은 그 줄에 선다
        p.press("j");
        p.wait_for(&h1("둘째 노트"));
        let now = p.eval(NOW);
        a.eq(
            (now["at"].clone(), now["kept"].clone(), now["focus"].clone(), now["cur"].clone(), now["over"].clone()),
            (json!(second), json!(true), json!(second), json!([second]), json!(0)),
            format!("j 로 다음 노트 {now}"),
        );
        a.eq(*loads.borrow(), 1, "문서는 처음 한 번만 받는다");
        // 목록에 초점이 있으면 위아래 화살표가 줄을 옮긴다. 맨 끝 줄에서 아래는 아무 일도 없다
        p.press("ArrowDown");
        p.press("ArrowUp");
        p.wait_for(&h1("첫 노트"));
        let now = p.eval(NOW);
        a.eq(
            (now["at"].clone(), now["kept"].clone(), now["focus"].clone()),
            (json!(first), json!(true), json!(first)),
            format!("위 화살표 {now}"),
        );
        // 한글 자판(j 자리가 ㅓ)에서도 먹는다. k 는 앞 줄이다
        raw(&mut p, "rawKeyDown", "ㅓ", false);
        raw(&mut p, "keyUp", "ㅓ", false);
        p.wait_for(&h1("둘째 노트"));
        p.press("k");
        p.wait_for(&h1("첫 노트"));
        p.press("j");
        p.wait_for(&h1("둘째 노트"));

        // Enter 는 본문으로 초점을 옮긴다. 그 뒤 화살표는 가로채지 않는다(읽는 중의 스크롤)
        p.press("Enter");
        a.eq(p.eval(NOW)["focus"].clone(), json!("doc"), "Enter 로 본문에 초점");
        p.press("ArrowDown");
        p.idle(200);
        let now = p.eval(NOW);
        a.eq(
            (now["h1"].clone(), now["at"].clone(), now["last"].clone()),
            (json!("둘째 노트"), json!(second), json!(["ArrowDown", false])),
            format!("본문에서는 화살표를 그대로 둔다 {now}"),
        );

        // 빠른 열기(⌘K) 창에서는 친 글자가 칸에 들어가고 노트는 그대로다
        p.press("Meta+k");
        p.wait_shown("dialog.go input");
        p.press("k");
        p.press("ArrowDown");
        p.idle(200);
        let now = p.eval(NOW);
        a.eq(
            (now["h1"].clone(), now["focus"].clone(), p.value("dialog.go input")),
            (json!("둘째 노트"), json!("go"), "k".to_owned()),
            format!("빠른 열기 창에서는 가로채지 않는다 {now}"),
        );
        // 글이 든 검색 칸에서 Escape 는 글부터 지운다. 다시 눌러 닫는다
        p.press("Meta+k");
        p.wait_for("!document.querySelector('dialog')");
        // 글 칸에 커서가 있을 때와, 다른 곳에 쓰던 글이 있을 때(누르면 쪽을 옮겨 글을 잃는다)도 그대로다. 노트 화면의 `/` 는 옆 메뉴의 검색 칸이다
        slash(&mut p);
        a.eq(p.eval(NOW)["focus"].clone(), json!("nav"), "노트 화면의 / 는 옆 메뉴 검색");
        p.press("k");
        p.press("ArrowLeft");
        p.eval("document.activeElement.blur()");
        p.press("k");
        p.idle(200);
        let now = p.eval(NOW);
        a.eq(
            (now["h1"].clone(), now["at"].clone(), p.value("nav .nfind input"), now["last"].clone(), now["tags"].clone()),
            (json!("둘째 노트"), json!(second), "k".to_owned(), json!(["KeyK", false]), json!(true)),
            format!("글 칸과 쓰던 글 {now}"),
        );
        p.eval("document.querySelector('nav .nfind input').value = ''");
        p.press("Escape");
        // 꾸밈 키와 함께면 브라우저의 것이다(⌥ 왼쪽은 뒤로 가기)
        p.press("Shift+ArrowLeft");
        a.eq(p.eval(NOW)["tags"].clone(), json!(true), "꾸밈 키와 함께면 가지를 접지 않는다");

        // 좌우 화살표: 초점이 나무 밖이면 지금 목록의 가지(태그 '메모' 를 품은 「태그」)를 접고 편다. 접고 편 것은 기기에 남는다
        p.press("ArrowLeft");
        let shut = p.eval(NOW);
        p.press("ArrowLeft");
        p.press("ArrowRight");
        let open = p.eval(NOW);
        a.eq(
            (
                shut["tags"].clone(),
                shut["saved"]["tags"].clone(),
                shut["last"].clone(),
                open["tags"].clone(),
                open["saved"]["tags"].clone(),
            ),
            (json!(false), json!(0), json!(["ArrowLeft", true]), json!(true), json!(1)),
            format!("지금 목록의 가지 접고 펴기 {shut} {open}"),
        );
        // 나무에 초점이 있으면 그 가지다: 접혀 있던 「집」 을 펴고 다시 접는다
        p.eval("document.querySelector('.ntr details[data-k=a20] > summary a').focus()");
        let before = p.eval(NOW);
        p.press("ArrowRight");
        let opened = p.eval(NOW);
        p.press("ArrowLeft");
        let closed = p.eval(NOW);
        a.eq(
            (
                before["house"].clone(),
                opened["house"].clone(),
                closed["house"].clone(),
                closed["saved"]["a20"].clone(),
                closed["tags"].clone(),
            ),
            (json!(false), json!(true), json!(false), json!(0), json!(true)),
            format!("초점이 있는 가지 접고 펴기 {closed}"),
        );
        a.eq(
            (closed["h1"].clone(), closed["kept"].clone(), closed["over"].clone()),
            (json!("둘째 노트"), json!(true), json!(0)),
            "노트는 그대로",
        );

        // 키를 누르고 있으면 줄만 옮기고(받지 않는다) 뗄 때 선 줄을 한 번 받는다
        p.goto("https://engram.test/item/200?in=project%3A5");
        p.wait_for("document.querySelector('.dochead .nlt')");
        p.eval(KEEP);
        got.borrow_mut().clear();
        raw(&mut p, "rawKeyDown", "j", false);
        raw(&mut p, "rawKeyDown", "j", true);
        raw(&mut p, "rawKeyDown", "j", true);
        p.idle(200);
        let held = p.eval(NOW);
        raw(&mut p, "keyUp", "j", false);
        p.wait_for(&h1("가게 줄 3"));
        let now = p.eval(NOW);
        a.eq(
            (held["focus"].clone(), got.borrow().clone(), now["at"].clone(), now["kept"].clone(), now["over"].clone()),
            (
                json!("/item/203?in=project%3A5"),
                vec!["/item/201".to_owned(), "/item/203".to_owned()],
                json!("/item/203?in=project%3A5"),
                json!(true),
                json!(0),
            ),
            format!("누르고 있다가 떼기 {held} {now}"),
        );

        // /notes: j 로 미리 읽기 칸이 바뀌고 Enter 는 그 칸으로 초점을 옮긴다. 쪽은 그대로다
        p.goto(&format!("https://engram.test{list}"));
        p.wait_for("document.querySelector('.npane h2')?.textContent === '첫 노트'");
        p.eval(KEEP);
        p.press("j");
        p.wait_for("document.querySelector('.npane h2')?.textContent === '둘째 노트'");
        p.press("Enter");
        p.press("ArrowUp");
        p.idle(200);
        let now = p.eval(NOW);
        a.eq(
            (now["at"].clone(), now["kept"].clone(), now["pane"].clone(), now["focus"].clone(), now["cur"].clone(), now["over"].clone()),
            (json!(list), json!(true), json!("둘째 노트"), json!("pane"), json!([second]), json!(0)),
            format!("목록 화면의 미리 읽기 {now}"),
        );
        // 미리 읽기를 끄면(⌘\) 초점만 옮긴다(Enter 로 연다). `/` 는 이 화면의 노트 검색 칸이다
        p.press("Meta+\\");
        p.press("j");
        p.idle(200);
        let off = p.eval(NOW);
        slash(&mut p);
        let now = p.eval(NOW);
        a.eq(
            (off["at"].clone(), off["kept"].clone(), off["focus"].clone(), off["pane"].clone(), now["focus"].clone(), now["over"].clone()),
            (json!(list), json!(true), json!(first), Value::Null, json!("find"), json!(0)),
            format!("미리 읽기 없이 {off} {now}"),
        );
        a.eq(p.value("main form[action='/notes'] input[name=q]"), String::new(), "누른 / 는 칸에 들어가지 않는다");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 키보드 훑기"));
    }
}
