//! 다단(2026-12-15). 1200px 이상에서 태그와 회고 목록은 여러 단으로 흐르고, 달력은 창 폭을 다 쓴다.
//! 2560px 에서 오른쪽 빈 곳이 화면의 15% 아래고, 1180px 와 390px 폰은 한 단이다. 네 폭 모두 가로 넘침이 없다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 목록 줄들의 왼쪽 자리 수(단 수)와 가장 오른쪽 끝. 줄이 단 사이에서 쪼개졌는지도 본다(높이가 화면보다 큰 줄).
fn seen(rows: &str) -> String {
    format!(
        r#"(() => {{ const li = [...document.querySelectorAll('{rows}')].map(e => e.getBoundingClientRect()).filter(r => r.height > 0);
  const hit = (a, b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
  return {{over: document.documentElement.scrollWidth - innerWidth, n: li.length, cols: new Set(li.map(r => Math.round(r.left))).size,
    gap: Math.round(innerWidth - Math.max(...li.map(r => r.right))), overlap: li.some((a, i) => li.slice(i + 1).some(b => hit(a, b)))}}; }})()"#
    )
}

#[test]
fn tags_retro_and_calendar_fill_very_wide_screens() {
    let notes: Vec<_> = (1..=12).map(|i| note_row(100 + i, &format!("회고 {i}"), json!(["회고"]), "오늘 한 일을 돌아봤다")).collect();
    let tags: Vec<_> =
        (1..=40).map(|i| json!({"tag": format!("태그{i}"), "n": i, "notes": i, "tasks": 0, "events": 0, "protected": false})).collect();
    let w = Web::start(
        board()
            .set(format!("/items?kind=note&tag={RETRO}&limit=200"), json!({"total": 12, "tags": [], "items": notes}))
            .set("/tags", json!({"tags": tags, "aliases": [], "ops": []})),
    );
    let mut c = Checks::new("browser_wide_cols.rs");
    let mut b = common::browser();
    for (path, rows) in [("/retro", "main ul.log > li"), ("/tags", "ul.taglist > li"), ("/events", ".calv > *")] {
        let html = w.body(path);
        for (width, phone) in [(2560u32, false), (1440, false), (1180, false), (390, true)] {
            let view = if phone { View::new(width, 844).phone() } else { View::new(width, 1000) };
            let mut p = b.page(view, |r: &Req| if r.navigation { Answer::html(&html, "") } else { Answer::Abort });
            p.goto(&format!("http://engram.test{path}"));
            p.wait_shown(rows);
            let got = p.eval(&seen(rows));
            let mut a = Asserts::default();
            a.eq(got["over"].clone(), json!(0), format!("가로 넘침 없음 {got}"));
            if path != "/events" {
                a.eq(got["overlap"].clone(), json!(false), format!("줄 겹침 없음 {got}"));
            }
            if width >= 1200 {
                a.ok(got["gap"].as_f64().is_some_and(|x| x < f64::from(width) * 0.15), format!("오른쪽 빈 곳이 화면의 15% 아래 {got}"));
                a.ok(got["cols"].as_u64().is_some_and(|n| n >= 2), format!("여러 단 {got}"));
            } else if path == "/retro" {
                a.eq(got["cols"].clone(), json!(1), format!("좁으면 한 단 {got}"));
            }
            drop(p);
            a.check(&mut c, format!("{path} {width}px"));
        }
    }
}
