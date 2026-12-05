//! 메뉴를 눌러 화면을 옮길 때의 움직임은 0.15초 안에 끝난다(2026-11-12).
//! 0.24초일 때는 새 화면이 뜬 뒤에도 미끄러지는 동안 클릭이 늦게 먹는 것처럼 느껴졌다.
//! 실제 Chrome 에서 화면을 옮기고, 그때 도는 움직임 가운데 가장 늦게 끝나는 시각을 잰다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 새 화면이 드러날 때 도는 움직임의 이름과, 그 가운데 150ms 뒤에도 도는 것.
const MOVED: &str = "addEventListener('pagereveal', async e => {
  const moved = e.viewTransition;
  if (moved) await moved.ready;
  const all = moved ? document.getAnimations() : [];
  window.__moved = {parts: all.map(a => a.effect.pseudoElement), slow: all.filter(a => a.effect.getComputedTiming().endTime > 150).map(a => a.effect.pseudoElement)};
})";

#[test]
fn moving_between_screens_ends_within_150ms() {
    let web = Web::start(board());
    let (home, tasks) = (web.body(&format!("/?at={AT}")), web.body("/tasks"));
    let mut b = common::browser();
    let mut c = Checks::new("browser_nav_motion.rs");
    // 화면을 옮기는 움직임 자체를 재므로 움직임을 켠다
    let mut p = b.page(View::new(1280, 800).motion(), move |r: &Req| match r.pathname() {
        "/" if r.navigation => Answer::html(&home, ""),
        "/tasks" if r.navigation => Answer::html(&tasks, ""),
        _ => Answer::Abort,
    });
    p.init_script(MOVED);
    p.goto(&format!("http://engram.test/?at={AT}"));
    p.click(r#"nav a[href="/tasks"]"#);
    p.wait_for("location.pathname === '/tasks' && window.__moved");

    let mut a = Asserts::default();
    let got = p.eval("window.__moved");
    let parts = got["parts"].as_array().unwrap();
    a.eq(parts.iter().any(|x| x == "::view-transition-new(page)"), true, "새 화면이 들어오는 움직임이 돈다");
    a.eq(got["slow"].clone(), json!([]), "150ms 뒤에도 도는 움직임이 없다");
    a.check(&mut c, "화면을 옮기는 움직임이 0.15초 안에 끝난다");
}

/// 폰(1199px 이하)의 아래 탭 막대는 화면을 옮기는 동안에도 맨 위에 그린다(2026-11-29).
/// 이름이 없으면 막대는 뿌리 그림에 묻히고 그 위에 옛 화면(`page`)이 그려져, 아래쪽 칸(봇이 한 일 등)이 막대 위로 겹쳐 보였다.
/// 막대는 자리가 그대로라 움직이지 않으니 0.15초 기준도 그대로 지킨다.
#[test]
fn phone_tab_bar_stays_on_top_while_moving() {
    let web = Web::start(board());
    let (home, tasks) = (web.body(&format!("/?at={AT}")), web.body("/tasks"));
    let mut b = common::browser();
    let mut c = Checks::new("browser_nav_motion.rs");
    let mut p = b.page(View::new(390, 844).motion().phone(), move |r: &Req| match r.pathname() {
        "/" if r.navigation => Answer::html(&home, ""),
        "/tasks" if r.navigation => Answer::html(&tasks, ""),
        _ => Answer::Abort,
    });
    p.init_script(MOVED);
    p.goto(&format!("http://engram.test/?at={AT}"));
    p.click(r#".tabs a[href="/tasks"]"#);
    p.wait_for("location.pathname === '/tasks' && window.__moved");

    let mut a = Asserts::default();
    let got = p.eval("window.__moved");
    a.eq(p.eval("getComputedStyle(document.querySelector('.tabs')).viewTransitionName"), json!("tabs"), "아래 탭 막대가 따로 그려진다");
    a.eq(got["slow"].clone(), json!([]), "150ms 뒤에도 도는 움직임이 없다");
    a.check(&mut c, "폰에서 화면을 옮길 때 아래 탭 막대가 옛 화면에 덮이지 않는다");
}
