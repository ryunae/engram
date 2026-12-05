//! 불러오지 못한 자리와 빈 자리는 다르게 보인다(2026-11-27). 대시보드에서 「없음」과 「루틴을 불러오지 못했어요」가
//! 같은 옅은 글자로 나와 고장인지 비었는지 가릴 수 없었다. 못 불러온 자리는 색 띠로 그리고 「다시 시도」를 둔다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const R_DAY: &str = "/routines?from=2026-10-29&to=2026-10-29";

#[test]
fn failed_section_stands_apart_from_an_empty_one() {
    let w = Web::start(board().fail(R_DAY, 502, json!({"error": "api_down"})));
    let html = w.body("/?at=2026-10-29");
    assert!(html.contains(r#"<p class="unread" role="status">루틴을 불러오지 못했어요. <a href="">다시 시도</a></p>"#), "{html}");
    let mut c = Checks::new("browser_unread.rs");
    let mut b = common::browser();
    for (wide, high) in [(1280, 800), (390, 844)] {
        let view = if wide > 700 { View::new(wide, high) } else { View::new(wide, high).phone() };
        // 연 주소를 모두 적는다. 다른 것을 눌러 딴 화면으로 가면 기다리다 끝나지 않고 어디로 갔는지 보인다
        let mut opens: Vec<String> = Vec::new();
        let mut p = b.page(view, |r: &Req| {
            if !r.navigation {
                return Answer::Abort;
            }
            opens.push(r.path().to_owned());
            Answer::html(&html, "")
        });
        p.goto("http://engram.test/?at=2026-10-29");
        p.wait_shown(".card.routine .unread");
        let mut a = Asserts::default();
        let got = p.eval(
            r#"(() => {
  const u = document.querySelector('.card.routine .unread'), cs = getComputedStyle(u), card = u.closest('.card').getBoundingClientRect(), r = u.getBoundingClientRect();
  const m = document.createElement('p'); m.className = 'm'; m.textContent = '없음'; u.after(m); const quiet = getComputedStyle(m); const out = {
    ink: cs.color !== quiet.color, band: cs.backgroundColor !== 'rgba(0, 0, 0, 0)' && cs.backgroundColor !== quiet.backgroundColor,
    inside: r.left >= card.left - 1 && r.right <= card.right + 1, wide: document.documentElement.scrollWidth <= innerWidth,
    link: u.querySelector('a').getBoundingClientRect().height };
  m.remove(); return out;
})()"#,
        );
        a.eq((got["ink"].clone(), got["band"].clone()), (json!(true), json!(true)), "빈 자리 글자와 색이 다르고 띠가 있다");
        a.eq((got["inside"].clone(), got["wide"].clone()), (json!(true), json!(true)), "카드 안에 들어가고 가로로 넘치지 않는다");
        if wide <= 700 {
            a.ok(got["link"].as_f64().unwrap_or(0.0) >= 44.0, format!("'다시 시도'는 44px 이상이다 {got}"));
        }
        // 폰에서는 아래 탭 줄(고정)이 화면 끝을 덮는다. 링크가 그 밑에 걸쳐 있으면 탭을 누르게 되므로 가운데로 올린 뒤 누른다
        // (맥 머지 검사에서 폰 너비만 실패, 2026-11-27)
        let top = p.eval(
            r#"(() => { const l = document.querySelector('.card.routine .unread a'); l.scrollIntoView({block: 'center'});
  const r = l.getBoundingClientRect(); return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === l; })()"#,
        );
        a.eq(top, json!(true), "'다시 시도'가 다른 것에 덮이지 않는다");
        p.click(".card.routine .unread a");
        p.until("다시 연다", |p| p.held() == 0 && p.eval("performance.getEntriesByType('navigation')[0].type").as_str().is_some());
        p.wait_shown(".card.routine .unread");
        drop(p);
        a.eq(opens, vec!["/?at=2026-10-29".to_owned(); 2], "'다시 시도'는 같은 화면을 다시 연다");
        a.check(&mut c, format!("못 불러온 자리 {wide}px"));
    }
}
