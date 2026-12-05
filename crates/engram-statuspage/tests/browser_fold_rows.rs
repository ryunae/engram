//! 접힌 칸(「완료 N」) 안의 줄도 바깥 줄처럼 양옆으로 8px 나와 그려져야 한다(2026-11-12).
//! 접힌 칸이 가로로도 잘라서, 그 안에서 편집창을 열면 「제목」「날짜」 같은 왼쪽 이름과 오른쪽 끝이 잘렸다.
//! 실제 Chrome 에서 줄의 왼쪽·오른쪽 끝을 짚어 그 줄이 잡히는지 본다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 접힌 칸을 열고, 그 안 첫 줄이 칸보다 얼마나 나왔는지와 나온 자리를 짚으면 그 줄이 잡히는지.
const LOOK: &str = r#"(async () => {
  const d = document.querySelector('main details#done');
  d.open = true;
  await new Promise(r => setTimeout(r, 500));
  const li = d.querySelector('li[data-id]'), box = d.getBoundingClientRect(), r = li.getBoundingClientRect();
  const hit = x => li.contains(document.elementFromPoint(x, r.top + r.height / 2));
  return {out: [box.left - r.left, r.right - box.right], hit: [hit(r.left + 2), hit(r.right - 2)]};
})()"#;

#[test]
fn rows_in_a_fold_are_not_cut_at_the_sides() {
    let html = Web::start(board()).body(&format!("/?at={AT}"));
    let mut b = common::browser();
    let mut c = Checks::new("browser_fold_rows.rs");
    let mut p = b.page(View::new(1280, 800), move |r: &Req| match r.pathname() {
        "/" if r.navigation => Answer::html(&html, ""),
        _ => Answer::Abort,
    });
    p.goto(&format!("http://engram.test/?at={AT}"));
    p.wait_shown("main details#done summary");

    let mut a = Asserts::default();
    let got = p.eval(LOOK);
    a.eq(got["out"].clone(), json!([8, 8]), "줄은 접힌 칸보다 양옆으로 8px 나온다");
    a.eq(got["hit"].clone(), json!([true, true]), "나온 자리도 잘리지 않고 그 줄이다");
    a.check(&mut c, "접힌 칸 안의 줄이 양옆에서 잘리지 않는다");
}
