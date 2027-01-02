//! 새 화면의 움직임(12/27)을 옮긴 것(2026-12-29). 실제 Chrome 에서 돌린다.
//! - 1분 새로 고침 때 자리가 바뀐 줄은 옛 자리에서 미끄러지고 새 줄은 내려앉는다(refresh.js 의 slip). 움직임 줄이기면 그냥 바뀐다.
//! - 목록 줄에서 한 건 화면으로 가거나 돌아오면 누른 줄 글과 그 화면의 제목이 한 이름(vt-title)으로 이어지고 0.3초 동안 펼쳐진다
//!   (2027-01-02, 움직임 시안의 값. 메뉴로 옮길 때의 0.15초는 browser_nav_motion.rs).

mod common;

use common::board::*;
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
