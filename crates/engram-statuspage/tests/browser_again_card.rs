//! 다시 보기 카드(2026-12-15). 노트에 `==강조==` 해 둔 글 몇 줄이 오늘 대시보드 오른쪽 칸 맨 아래에 온다(폰에서는 아래쪽 한 칸).
//! 긴 글도 화면을 옆으로 밀지 않고, 줄마다 그 노트로 가는 링크가 있다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// `AGAIN_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("AGAIN_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

#[test]
fn again_card_sits_at_the_end_of_the_side_column() {
    let long = format!("띄어쓰기없이아주긴강조문장{}", "가나다라마바사".repeat(24));
    let rows = json!([
        {"id": 42, "title": "읽은 책", "text": "천천히 가는 것이 빨리 가는 것이다"},
        {"id": 43, "title": "회의 메모", "text": long},
        {"id": 44, "title": "여행", "text": "셋째 문장"},
    ]);
    let w = Web::start(board().set(format!("/highlights?day={}", now_day()), rows));
    let page = w.body("/");
    let mut c = Checks::new("browser_again_card.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1440, 900), "1440"), (View::new(390, 844).phone(), "390")] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/" => Answer::html(&page, ""),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        p.goto("https://engram.test/");
        p.wait_shown(".card.again");
        let v = p.eval(
            r#"(() => { const r = x => x.getBoundingClientRect(), card = document.querySelector('.card.again'), side = card.closest('.side');
  return {last: side.lastElementChild === card, lines: card.querySelectorAll('li').length, head: card.querySelector('h2').textContent,
    links: [...card.querySelectorAll('li a')].map(x => x.getAttribute('href')), inside: r(card).left >= r(side).left - 1 && r(card).right <= r(side).right + 1,
    page: document.documentElement.scrollWidth <= innerWidth}; })()"#,
        );
        a.eq(
            v,
            json!({"last": true, "lines": 3, "head": "다시 보기", "links": ["/item/42", "/item/43", "/item/44"], "inside": true, "page": true}),
            format!("{at}: 오른쪽 칸 맨 아래, 세 줄, 숫자 없는 제목, 노트 링크, 긴 글도 넘치지 않는다"),
        );
        p.eval("document.querySelector('.card.again').scrollIntoView({block: 'end'})");
        shot(&mut p, &format!("{at}-다시보기"));
        a.check(&mut c, format!("{at}: 다시 보기 카드"));
    }
}
