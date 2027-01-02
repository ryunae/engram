//! 노트 목록 미리 읽기(2026-12-15, 노트 1-5 에서 1200px 부터). 1200px 이상의 /notes 는 왼쪽 목록 옆 칸에 고른 노트를 펼쳐 읽는다.
//! 2560px, 1440px, 1200px 에서는 누르면 쪽을 옮기지 않고 옆 칸이 바뀌고, 두 번 누르거나 「한 장으로」 로 한 장 화면에 간다. ⌘\ 로 끄면 예전처럼 쪽을 옮긴다.
//! 골라서 읽은 노트는 연 기록(`/seen`)을 그 노트의 주소로 남겨 「최근」 에 쌓인다. 화면이 뜰 때 저절로 펼쳐진 첫 노트는 남기지 않는다.
//! 1180px 와 390px 폰은 옆 칸이 없고 예전 한 칸 그대로다(누르면 바로 열린다). 다섯 폭 모두 가로 넘침이 없다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

const SEEN: &str = r#"(() => { const p = document.querySelector('.npane'), m = document.querySelector('main').getBoundingClientRect(), r = p?.getBoundingClientRect();
  return {over: document.documentElement.scrollWidth - innerWidth, pane: !!r && r.width > 0, path: location.pathname,
    gap: r ? innerWidth - r.right : null, clear: r ? r.left >= m.right - 1 : null, list: m.width,
    title: p?.querySelector('h2')?.textContent ?? null, text: p?.querySelector('.md')?.textContent.trim() ?? null,
    read: p?.querySelector('.md')?.getBoundingClientRect().width ?? null, full: p?.querySelector('.npfull')?.getAttribute('href') ?? null,
    on: [...document.querySelectorAll('main ul.log a[aria-current]')].map(a => a.getAttribute('href')),
    btn: getComputedStyle(document.querySelector('.npt')).display !== 'none'}; })()"#;

#[test]
fn notes_list_opens_the_picked_note_beside_it_on_very_wide_screens() {
    let note = |id: i64, title: &str, body: &str| {
        with(&said(), json!({"id": id, "title": title, "body": body, "body_parts": 1, "body_part": 1, "project_id": null}))
    };
    let w = Web::start(
        board()
            .set("/item?id=42", note(42, "회고", "첫 노트 본문"))
            .set("/item?id=44", note(44, "작업일지 한 줄", "- [ ] 둘째 노트 본문"))
            .set("/links?id=44", json!({"out": [], "in": []})),
    );
    let mut c = Checks::new("browser_notes_pane.rs");
    let mut b = common::browser();
    for (width, phone) in [(2560, false), (1440, false), (1200, false), (1180, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let seen = std::cell::RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" | "/item/42" | "/item/44" => Answer::html(&w.body(r.pathname()), ""),
            "/seen" => {
                seen.borrow_mut().push(r.param("p").unwrap_or("").to_owned());
                Answer::text(204, "")
            }
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/notes");
        p.wait_shown("main ul.log a[href=\"/item/44?in=all\"]");
        let mut a = Asserts::default();
        if width < 1200 {
            let got = p.eval(SEEN);
            a.eq(
                (got["over"].clone(), got["pane"].clone(), got["btn"].clone()),
                (json!(0), json!(false), json!(false)),
                format!("옆 칸 없이 한 칸 {got}"),
            );
            if phone {
                p.tap("main ul.log a[href=\"/item/44?in=all\"]");
            } else {
                p.click("main ul.log a[href=\"/item/44?in=all\"]");
            }
            p.wait_for("location.pathname === '/item/44'");
        } else {
            // 처음에는 맨 위 노트가 펼쳐져 있다
            p.wait_for("document.querySelector('.npane .md')?.textContent.includes('첫 노트 본문')");
            let got = p.eval(SEEN);
            a.eq(
                (got["over"].clone(), got["clear"].clone(), got["gap"].clone()),
                (json!(0), json!(true), json!(0)),
                format!("넘침·겹침 없이 화면 끝까지 {got}"),
            );
            a.eq(
                (got["title"].clone(), got["full"].clone(), got["on"].clone()),
                (json!("회고"), json!("/item/42?in=all"), json!(["/item/42?in=all"])),
                "맨 위 노트가 펼쳐지고 목록에 표시",
            );
            let least = if width == 1200 { 560.0 } else { 600.0 };
            a.ok(got["read"].as_f64().is_some_and(|x| (least..=760.0).contains(&x)), format!("글 읽는 폭 {got}"));
            a.ok(got["list"].as_f64().is_some_and(|x| (420.0..=500.0).contains(&x)), format!("목록 칸 폭(목록 420px + 양쪽 여백) {got}"));
            // 다른 노트를 누르면 쪽은 그대로고 옆 칸이 바뀐다. 읽기만 한다(할 일 상자는 못 누른다)
            p.click("main ul.log a[href=\"/item/44?in=all\"]");
            p.wait_for("document.querySelector('.npane .md')?.textContent.includes('둘째 노트 본문')");
            let got = p.eval(SEEN);
            a.eq(
                (got["path"].clone(), got["title"].clone(), got["on"].clone()),
                (json!("/notes"), json!("작업일지 한 줄"), json!(["/item/44?in=all"])),
                "쪽은 그대로, 옆 칸만 바뀜",
            );
            a.eq(p.eval("[...document.querySelectorAll('.npane input')].every(i => i.disabled)"), json!(true), "읽기만");
            // 골라 읽은 노트는 그 주소로 연 기록이 남는다(「최근」). 저절로 펼쳐진 첫 노트(42)는 안 남는다
            p.until("고른 노트의 연 기록", |_| seen.borrow().iter().any(|x| x == "%2Fitem%2F44"));
            a.eq(seen.borrow().clone(), vec!["%2Fnotes".to_owned(), "%2Fitem%2F44".to_owned()], "연 기록은 화면과 고른 노트만");
            // 목록을 새로 받았는데 펼친 노트가 목록에 없으면 옆 칸을 비운다
            p.eval("document.querySelector('main ul.log a[href=\"/item/44?in=all\"]').closest('li').remove(); document.dispatchEvent(new Event('engram:reloaded'))");
            let got = p.eval(SEEN);
            a.eq((got["title"].clone(), got["on"].clone()), (Value::Null, json!([])), format!("사라진 노트는 옆 칸에서도 비움 {got}"));
            p.goto("http://engram.test/notes");
            p.wait_for("document.querySelector('.npane .md')?.textContent.includes('첫 노트 본문')");
            // ⌘\ 로 끄면 옆 칸이 사라지고 기기에 남는다. 「미리 읽기」 로 다시 켠다
            p.press("Meta+\\");
            let got = p.eval(SEEN);
            a.eq((got["pane"].clone(), p.eval("localStorage.getItem('npane')")), (json!(false), json!("0")), "끄기와 기억");
            p.click(".npt");
            p.wait_for("document.querySelector('.npane .md')?.textContent.includes('첫 노트 본문')");
            // 「한 장으로」 는 한 장 화면으로 간다
            p.click(".npfull");
            p.wait_for("location.pathname === '/item/42'");
            // 끈 채로 누르면 예전처럼 쪽을 옮긴다
            p.goto("http://engram.test/notes");
            p.wait_shown(".npane .md");
            p.press("Meta+\\");
            p.click("main ul.log a[href=\"/item/44?in=all\"]");
            p.wait_for("location.pathname === '/item/44'");
        }
        a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("노트 목록 {width}px"));
    }
}
