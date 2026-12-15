//! 노트 아래 백링크(2026-12-15). 이 노트를 `[[ ]]` 로 부른 노트가 「연결」 칸에 제목, 종류, 날짜, 부른 블록으로 나온다.
//! 1280px 에서는 본문 오른쪽 칼럼, 390px 폰에서는 본문 아래다. 두 폭 모두 가로 넘침이 없고 제목을 누르면 그 노트로 간다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

fn routes() -> Routes {
    let note = with(&said(), json!({"body": "본문 한 줄\n\n둘째 문단", "body_parts": 1, "body_part": 1, "project_id": null}));
    let long = "아주긴제목".repeat(12);
    let back = |id: i64, title: &str, day: Option<&str>, text: &str, hit: (usize, usize)| {
        let mut v = json!({"id": id, "kind": "mention", "label": "언급됨", "props": {}, "ctx": [{"text": text, "hits": [[hit.0, hit.1]]}], "ctx_count": 1,
                           "item": {"id": id, "kind": "note", "title": title, "status": "active", "aliases": []}});
        if let Some(d) = day {
            v["day"] = json!(d);
        }
        v
    };
    board().set("/item?id=42", note).set(
        "/links?id=42",
        json!({"out": [], "in": [back(7, "부른 노트", Some("2026-12-04"), "- 회의에서 [[회고]] 를 정함", (7, 13)),
                                  back(8, &long, Some("2026-11-30"), &format!("{} [[회고]]", "띄어쓰기없는긴글".repeat(20)), (161, 167)),
                                  back(9, "날짜 없는 노트", None, "[[회고]] 만", (0, 6))]}),
    )
}

const SEEN: &str = r#"(() => { const c = document.querySelector('.sheet.doc > .card'), r = c.getBoundingClientRect(),
  d = document.querySelector('.docbody').getBoundingClientRect(), li = [...c.querySelectorAll('ul > li')];
  return {over: document.documentElement.scrollWidth - innerWidth, left: r.left, right: r.right, below: r.top >= d.bottom, beside: r.left >= d.right,
    rows: li.map(x => x.querySelector('.m').textContent), marks: li.map(x => x.querySelector('.ctx mark')?.textContent ?? null),
    wide: li.filter(x => x.getBoundingClientRect().right > innerWidth + .5 || x.scrollWidth > x.clientWidth + 1).length,
    tall: Math.min(...li.map(x => x.querySelector('a').getBoundingClientRect().height))}; })()"#;

#[test]
fn backlinks_show_under_the_note_on_desktop_and_phone() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_backlinks.rs");
    let mut b = common::browser();
    for (view, phone) in [(View::new(1280, 800), false), (View::new(390, 844).phone(), true)] {
        let name = if phone { "390px 폰" } else { "1280px" };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" | "/item/7" if r.navigation => Answer::html(&w.body("/item/42"), ""),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/item/42");
        p.wait_shown(".sheet.doc > .card a[href=\"/item/7\"]");
        let mut a = Asserts::default();
        let got = p.eval(SEEN);
        a.eq(got["rows"].clone(), json!(["메모 | 12/4", "메모 | 11/30", "메모"]), "종류와 날짜, 날짜 없는 노트는 종류만");
        a.eq(got["marks"].clone(), json!(["회고", "회고", "회고"]), "부른 자리 표시");
        a.eq((got["over"].clone(), got["wide"].clone()), (json!(0), json!(0)), format!("가로 넘침 없음 {got}"));
        a.ok(
            got["left"].as_f64().is_some_and(|x| x >= 0.0)
                && got["right"].as_f64().is_some_and(|x| x <= if phone { 390.0 } else { 1280.0 }),
            format!("칸이 화면 안 {got}"),
        );
        a.eq(got[if phone { "below" } else { "beside" }].clone(), json!(true), format!("폰은 본문 아래, 넓은 화면은 본문 옆 {got}"));
        p.eval("document.querySelector('.sheet.doc > .card a[href=\"/item/7\"]').scrollIntoView({block: 'center'})");
        if phone {
            p.tap(".sheet.doc > .card a[href=\"/item/7\"]")
        } else {
            p.click(".sheet.doc > .card a[href=\"/item/7\"]")
        }
        p.wait_for("location.pathname === '/item/7'");
        drop(p);
        a.check(&mut c, name);
    }
}
