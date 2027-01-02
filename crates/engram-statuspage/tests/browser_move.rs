//! 새 화면의 움직임(12/27)을 옮긴 것(2026-12-29). 실제 Chrome 에서 돌린다.
//! - 1분 새로 고침 때 자리가 바뀐 줄은 옛 자리에서 미끄러지고 새 줄은 내려앉는다(refresh.js 의 slip). 움직임 줄이기면 그냥 바뀐다.
//! - 목록 줄에서 한 건 화면으로 가거나 돌아오면 누른 줄 글과 그 화면의 제목이 한 이름(vt-title)으로 이어지고 0.3초 동안 펼쳐진다
//!   (2027-01-02, 움직임 시안의 값. 메뉴로 옮길 때의 0.15초는 browser_nav_motion.rs).
//! - 일정 화면의 날짜나 일정을 누르면 목록이 달력 옆에 선 화면에서는 달력과 보던 높이가 그대로고 목록만 바뀐다(2027-01-02).

mod common;

use common::board::*;
use common::pages::{CAL_NOW, Site, calendar_routes};
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

/// 대시보드 「AI 작업」 카드에 실을 작업 목록. `order` 차례로 하는 중 묶음에 넣는다(바뀐 때가 새것부터라 앞일수록 새것).
fn jobs(order: &[&str]) -> Value {
    let list: Vec<Value> = order
        .iter()
        .enumerate()
        .map(|(i, j)| {
            json!({"group": "on", "job": j, "title": format!("일 {j}"), "repo": "garden/app", "step": 3,
                   "at": format!("2026-10-29T0{}:00:00Z", 8 - i), "url": format!("https://room.example/#{j}")})
        })
        .collect();
    json!({"on": true, "ready": true, "room": "https://room.example", "read_at": "2026-10-29T09:00:00Z", "reading": false,
           "answer": {"jobs": list}})
}

fn home(order: &[&str]) -> String {
    let w = Web::start(board().set("/rondo/board?fresh=1", jobs(order)));
    w.clock(Some(&format!("{AT}T12:00:00+09:00")));
    w.body("/")
}

/// `Element.animate` 를 부른 줄(data-move)과 움직임 모양을 적는다.
const RECORD: &str = "window.__anim = []; const real = Element.prototype.animate;
Element.prototype.animate = function (frames, opts) {
  if (this.dataset && this.dataset.move) window.__anim.push({key: this.dataset.move, from: Object.keys(frames[0]).sort().join(',')});
  return real.call(this, frames, opts);
};";

#[test]
fn auto_refresh_slides_moved_rows_and_drops_new_ones() {
    let (first, next) = (home(&["a", "b", "c"]), home(&["c", "a", "new"]));
    let mut b = common::browser();
    let mut c = Checks::new("browser_move.rs");
    for (motion, moves) in [("no-preference", true), ("reduce", false)] {
        let (first, next) = (first.clone(), next.clone());
        let mut p = b.page(View { reduced_motion: motion, ..View::new(1280, 900) }, move |r: &Req| match r.pathname() {
            "/" if r.navigation => Answer::html(&first, ""),
            "/" if r.method == "GET" => Answer::html(&next, ""),
            _ => Answer::Abort,
        });
        p.init_script(RECORD);
        p.goto(&format!("http://engram.test/?at={AT}"));
        p.wait_shown(r#"li[data-move="rondo:a"]"#);
        p.eval("reload(true).then(() => window.__done = true)");
        p.wait_for("window.__done === true");
        let mut a = Asserts::default();
        let order = p.eval("[...document.querySelectorAll('.card.rondo li[data-move]')].map(x => x.dataset.move)");
        a.eq(order, json!(["rondo:c", "rondo:a", "rondo:new"]), "새로 고친 차례");
        let got = p.eval("window.__anim");
        let by = |k: &str| got.as_array().unwrap().iter().filter(|x| x["key"] == k).map(|x| x["from"].clone()).collect::<Vec<_>>();
        if moves {
            a.eq(by("rondo:c"), vec![json!("transform")], "자리가 바뀐 줄은 옛 자리에서 미끄러진다");
            a.eq(by("rondo:a"), vec![json!("transform")], "밀린 줄도 미끄러진다");
            a.eq(by("rondo:new"), vec![json!("opacity,transform")], "새 줄은 내려앉는다");
        } else {
            a.eq(got, json!([]), "움직임 줄이기면 움직이지 않는다");
        }
        a.check(&mut c, format!("1분 새로고침 줄 옮기기({motion})"));
    }
}

/// 새 화면이 드러날 때 도는 움직임의 이름과 길이(ms), 이름이 붙은 글. 떠날 때 지운다: 뒤로 가면 쪽이 통째로 되살아나, 처음 열 때 적어 둔 값을 읽을 수 있다.
const MOVED: &str = "addEventListener('pagehide', () => delete window.__moved);
addEventListener('pagereveal', async e => {
  const moved = e.viewTransition;
  if (moved) await moved.ready;
  const all = moved ? document.getAnimations() : [];
  window.__moved = {parts: Object.fromEntries(all.map(a => [a.effect.pseudoElement ?? '', a.effect.getComputedTiming().duration])),
    title: [...document.querySelectorAll('.vt')].map(x => x.textContent.trim())};
})";

/// 누른 줄의 이름이 한 건 화면의 제목으로 이어지고(0.3초) 돌아올 때는 거꾸로 간다. 할 일과 일정뿐 아니라 프로젝트 줄도 같다.
/// 스크립트가 글 끝에서 늦게 돌면 첫 그림에 맞추지 못해 이어지지 않는 때가 있어 머리에 싣는다(싣는 자리는 board_1.rs 가 본다).
#[test]
fn row_title_carries_into_the_opened_page_and_back() {
    // 대시보드 일정 줄의 링크를 시험 항목(42, 제목을 고칠 수 있는 할 일)으로 돌린다
    let web = Web::start(board());
    web.clock(Some(&format!("{AT}T12:00:00+09:00")));
    let (home, item) = (web.body("/").replace(r#"href="/item/30""#, r#"href="/item/42""#), web.body("/item/42"));
    let projects = web.body("/projects");
    let mut b = common::browser();
    let mut c = Checks::new("browser_move.rs");
    let row = "main li a[href^=\"/project/\"]";
    let href = projects.split(r#"href="/project/"#).nth(1).and_then(|x| x.split('"').next()).expect("프로젝트 줄").to_owned();
    let project = web.body(&format!("/project/{href}"));
    for (motion, want) in [("no-preference", true), ("reduce", false)] {
        for (from, sel, to) in
            [("/", r#"li.event a[href="/item/42"]"#, "/item/42".to_owned()), ("/projects", row, format!("/project/{href}"))]
        {
            let pages = [("/", home.clone()), ("/projects", projects.clone()), ("/item/42", item.clone())];
            let (project, one) = (project.clone(), format!("/project/{href}"));
            let mut p = b.page(View { reduced_motion: motion, ..View::new(390, 844).phone() }, move |r: &Req| {
                match pages.iter().find(|x| x.0 == r.pathname()) {
                    Some(x) if r.navigation => Answer::html(&x.1, ""),
                    None if r.navigation && r.pathname() == one => Answer::html(&project, ""),
                    _ => Answer::Abort,
                }
            });
            p.init_script(MOVED);
            p.goto(&format!("http://engram.test{from}"));
            p.wait_shown(sel);
            let mut a = Asserts::default();
            for (step, at) in [("열기", to.as_str()), ("돌아오기", from)] {
                if step == "열기" {
                    p.click(sel);
                } else {
                    p.eval("history.back(); true");
                }
                p.wait_for(&format!("location.pathname === '{at}' && window.__moved"));
                let got = p.eval("window.__moved");
                let time = |part: &str| got["parts"].get(part).cloned().unwrap_or(Value::Null);
                let long = if want { json!(300.0) } else { Value::Null };
                for part in ["::view-transition-group(vt-title)", "::view-transition-new(page)"] {
                    a.eq(time(part).as_f64(), long.as_f64(), format!("{step}: {part}"));
                }
                a.eq(got["title"].as_array().map(Vec::len), Some(usize::from(want)), format!("{step}: 이름은 쪽마다 하나 {got}"));
                p.wait_for("!document.querySelector('.vt') && !document.documentElement.classList.contains('ga')");
            }
            a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
            a.check(&mut c, format!("{from} 줄 제목이 {to} 제목으로 이어진다({motion})"));
        }
    }
}

/// 일정 화면의 날짜와 일정은 같은 달력을 다시 여는 링크다. 1200 이상에서는 달력이 그대로 있고(쪽 전체 움직임 없음, 스크롤 높이 그대로) 옆 목록만 바뀌며,
/// 누른 일정의 이름은 펼친 일정의 이름 자리로 이어진다. 목록이 달력 아래에 서는 좁은 화면에서는 누른 곳으로 내려간다. 달을 넘기는 단추는 전처럼 쪽이 통째로 움직인다.
#[test]
fn calendar_stays_while_only_the_list_changes() {
    let site = Site::start(calendar_routes());
    site.clock(CAL_NOW);
    let (five, two, open) = ("/events?m=2026-11&d=2026-11-05", "/events?m=2026-11&d=2026-11-02", "/events?m=2026-11&d=2026-11-05&e=3");
    let docs: Vec<(&str, String)> = [five, two, open, "/events?m=2026-12"]
        .map(|x| {
            let (code, body) = site.get(x);
            assert_eq!(code, 200, "{x}");
            (x, body)
        })
        .into();
    let mut b = common::browser();
    let mut c = Checks::new("browser_move.rs");
    for (width, side) in [(1280, true), (800, false)] {
        let docs = docs.clone();
        let mut p = b.page(View::new(width, 900).motion(), move |r: &Req| match docs.iter().find(|x| x.0 == r.path()) {
            Some(x) if r.navigation => Answer::html(&x.1, ""),
            _ => Answer::Abort,
        });
        p.init_script(MOVED);
        p.goto(&format!("http://engram.test{five}"));
        // 쪽을 일부러 길게 만들어 내려 둔다. 다음 쪽이 이만큼 길지 않아도 보던 높이를 지켜야 한다
        p.eval("document.fonts.ready.then(() => { document.querySelector('.calv').style.paddingBottom = '400px'; scrollTo(0, 200); })");
        let mut a = Asserts::default();
        let day = |d: &str| format!(r#".cell[data-day="2026-11-{d}"] .dn"#);
        // 좁은 화면의 칸에는 일정 이름이 없어(점만) 목록의 줄을 누른다
        let event = if side { r#".cal .ev[href*="e=3"]"# } else { r#".evdays .evt[href*="e=3"]"# };
        for (name, sel, to, title) in [("날짜", day("02"), two, 0), ("다시 날짜", day("05"), five, 0), ("일정", event.to_owned(), open, 1)]
        {
            p.click(&sel);
            p.wait_for(&format!("location.pathname + location.search === '{to}' && window.__moved"));
            let got = p.eval("window.__moved");
            let has = |part: &str| got["parts"].get(part).is_some();
            a.eq(has("::view-transition-new(pane)"), side, format!("{width} {name}: 목록만 바뀐다 {got}"));
            a.eq(has("::view-transition-new(page)"), !side, format!("{width} {name}: 쪽 전체 움직임 {got}"));
            a.eq(got["title"].as_array().map(Vec::len), Some(title), format!("{width} {name}: 이어지는 이름 {got}"));
            a.eq(has("::view-transition-group(vt-title)"), title == 1, format!("{width} {name}: 이름이 미끄러진다 {got}"));
            p.wait_for("!document.querySelector('.vt') && !document.documentElement.matches('.ga,.turn')");
            if side {
                a.eq(p.eval("scrollY"), json!(200), format!("{width} {name}: 보던 높이"));
            }
        }
        p.click(r#".calbar a[href="/events?m=2026-12"]"#);
        p.wait_for("location.search === '?m=2026-12' && window.__moved");
        let got = p.eval("window.__moved.parts");
        a.eq(got["::view-transition-new(page)"].as_f64(), Some(150.0), format!("{width} 달 넘기기: {got}"));
        a.eq(got.get("::view-transition-new(pane)").is_some(), false, format!("{width} 달 넘기기: {got}"));
        a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
        a.check(&mut c, format!("일정 화면: 날짜와 일정을 누르면 목록만 바뀐다({width})"));
    }
}
