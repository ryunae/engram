//! 추이 선이 붙은 칸도 휴대폰 폭에서는 설명 글을 숨긴다(2026-11-12).
//! 선을 설명 글 뒤에 붙이면서 그 글이 「마지막 자식」이 아니게 되어, 768px 아래에서 숨기는 규칙이 닿지 않았다.
//! 실제 Chrome 에서 계산된 모양으로 본다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 추이 선이 있는 칸마다 `[이름 글, 큰 숫자, 설명 글, 선, 선의 뜻]` 이 보이는지.
const LOOK: &str = r#"(() => [...document.querySelectorAll('.tiles .tile')].filter(t => t.querySelector('svg.spark')).map(t =>
  [...t.children].map(x => getComputedStyle(x).display !== 'none')))()"#;

#[test]
fn spark_tiles_hide_their_line_of_text_on_phones() {
    let nums = |n: i64| json!([0, 0, 0, 0, 0, 0, 0, 1, 2, 3, n, 2, 1, 4]);
    let trend = json!({"days": [], "done": nums(5), "notes": nums(6), "by_actor": [{"actor": "mybot", "n": nums(7)}]});
    let web = Web::start(board().set("/trend", trend));
    web.clock(Some(&format!("{AT}T12:00:00+09:00")));
    let html = web.body("/?view=week");
    let mut b = common::browser();
    let mut c = Checks::new("browser_tile_spark.rs");
    for (width, want_text) in [(1280u32, true), (390, false)] {
        let page_html = html.clone();
        let mut p = b.page(View::new(width, 844), move |r: &Req| match r.pathname() {
            "/" if r.navigation => Answer::html(&page_html, ""),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/?view=week");
        p.wait_shown(".tiles .tile svg.spark");
        let mut a = Asserts::default();
        let got = p.eval(LOOK);
        let rows = got.as_array().unwrap();
        a.eq(rows.len(), 3, "할 일, 노트, 봇이 한 일 칸에 선이 있다");
        a.eq(got.clone(), json!(vec![json!([true, true, want_text, true, true]); 3]), "이름, 숫자, 설명 글, 선, 선의 뜻");
        a.check(&mut c, format!("{width}px: 설명 글은 {}", if want_text { "보인다" } else { "숨는다" }));
    }
}
