//! 일정 달력: 390·1280·1680 에서 격자 모양, 가로 넘침, 모바일 점·선택 목록, 눌림 표시(계산된 스타일)를 본다.
//! 페이지는 Rust 화면이 달력 시계로 그린다(`calendar_fixture`). 실패를 모아 PASS 줄 하나로 낸다.

mod common;

use common::pages::calendar_fixture;
use engram_testkit::browser::{Answer, Req, View};
use engram_testkit::{Checks, Value};

const MEASURE: &str = r#"(() => {
  const cells = [...document.querySelectorAll('.cal .cell')];
  const box = el => el.getBoundingClientRect();
  const style = el => getComputedStyle(el);
  const visible = el => el && style(el).display !== 'none' && box(el).width > 0;
  const five = document.querySelector('.cell[data-day="2026-11-05"]');
  return {
    scrollWidth: document.documentElement.scrollWidth,
    cells: cells.length,
    columns: new Set(cells.map(c => Math.round(box(c).left))).size,
    weeks: new Set(cells.map(c => Math.round(box(c).top))).size,
    minCellHeight: Math.min(...cells.map(c => box(c).height)),
    firstHead: document.querySelector('.calw span').textContent,
    firstDay: cells[0].dataset.day,
    today: document.querySelectorAll('.cell.today').length,
    buttons: [...document.querySelectorAll('.calbar .cb')].map(b => ({ h: box(b).height, cursor: style(b).cursor, bg: style(b).backgroundColor, text: b.innerText })),
    barOneLine: new Set([...document.querySelectorAll('.calbar > *')].map(x => Math.round(box(x).top + box(x).height / 2))).size,
    dn: [...document.querySelectorAll('.cell .dn')].slice(0, 7).map(a => ({ cursor: style(a).cursor, bg: style(a.firstElementChild).backgroundColor, cellCursor: style(a.parentElement).cursor })),
    chips: [...document.querySelectorAll('.cell .ev')].map(c => ({ visible: visible(c), cursor: style(c).cursor, bg: style(c).backgroundColor, shadow: style(c).boxShadow, deco: style(c).textDecorationLine })),
    more: [...document.querySelectorAll('.cell .cmore')].map(c => ({ visible: visible(c), cursor: style(c).cursor, color: style(c).color, deco: style(c).textDecorationLine, text: c.textContent })),
    accent: style(document.querySelector('.cb.now')).color,
    dots: five ? { visible: visible(five.querySelector('.dots')), n: five.querySelectorAll('.dots i').length } : null,
    rows: [...document.querySelectorAll('.evdays ul.evl li')].map(li => li.id),
    rowHeights: [...document.querySelectorAll('.evdays .evt')].map(a => box(a).height),
    evtCursor: [...document.querySelectorAll('.evdays .evt')].map(a => style(a).cursor),
    detail: !!document.querySelector('.evdays .evd') && visible(document.querySelector('.evdays .go')),
    cellBorders: cells.slice(0, 3).map(c => style(c).borderTopWidth),
    gridRight: box(document.querySelector('.cal')).right,
    listLeft: document.querySelector('.evdays') ? box(document.querySelector('.evdays')).left : 0,
    listWidth: document.querySelector('.dayl') ? box(document.querySelector('.dayl')).width : 0,
    gridWidth: box(document.querySelector('.cal')).width,
  };
})()"#;

/// 날짜별 목록의 시각이 있는 첫 줄에서 제목을 길게 바꾸고 시각 칸의 높이를 앞뒤로 잰다. 그런 줄이 없으면 null.
const TIME_STAYS: &str = r#"(() => {
  const tm = [...document.querySelectorAll('.evdays .evt .tm')].find(x => x.getClientRects().length && x.textContent.trim());
  if (!tm) return null;
  const before = tm.getBoundingClientRect().height, title = tm.parentElement.lastElementChild, was = title.textContent;
  title.textContent = '아주 긴 일정 제목 '.repeat(12);
  const after = tm.getBoundingClientRect().height, lines = title.getBoundingClientRect().height;
  title.textContent = was;
  return {before, after, lines};
})()"#;

fn transparent(c: &Value) -> bool {
    c == "rgba(0, 0, 0, 0)" || c == "transparent"
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

#[test]
fn calendar_browser_test_viewports_and_clickable_cues() {
    let documents = calendar_fixture();
    let docs = documents.as_object().unwrap();
    let mut b = common::browser();
    let mut c = Checks::new("browser_calendar.rs");
    let mut failures: Vec<String> = Vec::new();
    let mut rows = 0;
    let mut fail = |m: String| failures.push(m);
    for (width, height) in [(390u32, 844u32), (1280, 800), (1680, 1000)] {
        let phone = width == 390;
        let w = f64::from(width);
        let mut page = b.page(View::new(width, height), |r: &Req| match docs.get(r.path()) {
            Some(html) if r.navigation => Answer::html(html.as_str().unwrap(), ""),
            _ => Answer::Abort,
        });
        for route in docs.keys() {
            page.goto(&format!("http://engram.test{route}"));
            page.eval("document.fonts.ready.then(() => true)");
            let m = page.eval(MEASURE);
            rows += 1;
            let at = format!("{width} {route}");
            let empty = route == "/events?m=2026-12";
            if n(&m["scrollWidth"]) > w {
                fail(format!("{at}: scrollWidth {}", m["scrollWidth"]));
            }
            if m["cells"] != 42 || m["columns"] != 7 || m["weeks"] != 6 {
                fail(format!("{at}: grid {}/{}/{}", m["cells"], m["columns"], m["weeks"]));
            }
            if m["firstHead"] != "월" || m["firstDay"] != if route.contains("2026-12") { "2026-11-30" } else { "2026-10-26" } {
                fail(format!("{at}: not monday start"));
            }
            if m["today"] != if route.contains("2026-12") { 0 } else { 1 } {
                fail(format!("{at}: today count {}", m["today"]));
            }
            if n(&m["minCellHeight"]) < 44.0 {
                fail(format!("{at}: cell height {}", m["minCellHeight"]));
            }
            if m["barOneLine"] != 1 {
                fail(format!("{at}: top bar wraps"));
            }
            let tall = if width > 1000 { 32.0 } else { 44.0 };
            for b in list(&m["buttons"]) {
                if n(&b["h"]).round() != tall {
                    fail(format!("{at}: button {} height {}", b["text"], b["h"]));
                }
                if b["cursor"] != "pointer" || transparent(&b["bg"]) {
                    fail(format!("{at}: button {} not clickable-looking", b["text"]));
                }
            }
            for d in list(&m["dn"]) {
                if d["cursor"] != "pointer" || d["cellCursor"] != "pointer" || transparent(&d["bg"]) {
                    fail(format!("{at}: date cell not clickable-looking"));
                }
            }
            if list(&m["cellBorders"]).iter().any(|w| w != "0px") {
                fail(format!("{at}: cells have borders"));
            }
            let (chips, more) = (list(&m["chips"]), list(&m["more"]));
            if empty {
                if !chips.is_empty() {
                    fail(format!("{at}: chips in empty month"));
                }
            } else if phone {
                if chips.iter().any(|c| c["visible"] == true) || more.iter().any(|c| c["visible"] == true) {
                    fail(format!("{at}: chips visible on phone"));
                }
                let dots = &m["dots"];
                if dots.is_null() || dots["visible"] != true || dots["n"] != 3 {
                    fail(format!("{at}: dots {dots}"));
                }
            } else {
                if chips.len() != 5 || !chips.iter().all(|c| c["visible"] == true) {
                    fail(format!("{at}: chips {}", chips.len()));
                }
                for c in chips {
                    if c["cursor"] != "pointer" || transparent(&c["bg"]) || c["shadow"] == "none" || c["deco"] != "none" {
                        fail(format!("{at}: chip not clickable-looking"));
                    }
                }
                if more.len() != 1 || more[0]["visible"] != true || more[0]["text"] != "+2개" {
                    fail(format!("{at}: more {}", m["more"]));
                }
                for c in more {
                    if c["cursor"] != "pointer" || c["deco"] != "none" || c["color"] != m["accent"] {
                        fail(format!("{at}: +N not accent link"));
                    }
                }
                if !m["dots"].is_null() && m["dots"]["visible"] == true {
                    fail(format!("{at}: dots visible on web"));
                }
            }
            for h in list(&m["rowHeights"]) {
                if n(h) < tall {
                    fail(format!("{at}: list row {h}"));
                }
            }
            // 제목이 길어 두 줄이 되어도 시각은 한 줄로 남는다(2026-12-03). 제목을 늘리기 전과 뒤의 시각 높이를 견준다
            let tm = page.eval(TIME_STAYS);
            if !tm.is_null() && tm["before"] != tm["after"] {
                fail(format!("{at}: 긴 제목에서 시각이 줄바꿈된다 {tm}"));
            }
            if list(&m["evtCursor"]).iter().any(|c| c != "pointer") {
                fail(format!("{at}: list row not pointer"));
            }
            if route.ends_with("e=3") && m["detail"] != true {
                fail(format!("{at}: detail missing"));
            }
            if width > 1200 && !empty && n(&m["listLeft"]) < n(&m["gridRight"]) {
                fail(format!("{at}: list not beside grid"));
            }
            if phone && n(&m["listWidth"]) != 0.0 && (n(&m["listWidth"]) - n(&m["gridWidth"])).abs() > 1.0 {
                fail(format!("{at}: list {} narrower than grid {}", m["listWidth"], m["gridWidth"]));
            }
        }
        // 날짜 칸 누르기: 모바일은 칸 가운데를 눌러 그날 목록으로, 웹은 칩을 눌러 상세로 간다.
        page.goto("http://engram.test/events");
        if phone {
            page.click(r#".cell[data-day="2026-11-05"]"#);
            page.wait_for("/d=2026-11-05/.test(location.href)");
            let ids = page.eval("[...document.querySelectorAll('.evdays ul.evl li')].map(li => li.id).join()");
            if ids != "ev-2,ev-3,ev-4,ev-5" {
                fail(format!("390 tap list {ids}"));
            }
            if page.eval("scrollY") != 0 {
                fail("390 date tap scrolled the calendar away".into());
            }
            let below = page.eval("document.querySelector('.evdays').getBoundingClientRect().top >= document.querySelector('.cal').getBoundingClientRect().bottom");
            if below != true {
                fail("390 list not below grid".into());
            }
        } else {
            page.click(r#".cell[data-day="2026-11-05"] .ev >> nth=1"#);
            page.wait_for("/e=3/.test(location.href)");
            if !page.visible(".evdays .evd") {
                fail(format!("{width} chip click detail"));
            }
        }
    }
    println!("{failures:?}");
    c.check_d(format!("{rows} calendar page/viewport layouts"), failures.is_empty(), failures.join("\n"));
}

/// 달력 칸 고르기의 움직임(2026-11-27): 고른 칸의 바탕과 날짜 동그라미가 뚝 바뀌지 않고 이어서 바뀐다.
/// 바탕은 겹친 그림이 아니라 안쪽 그림자로 칠한다(그림은 이어서 바뀌지 않는다). 움직임 줄이기에서는 바로 바뀐다.
#[test]
fn picked_day_changes_colour_smoothly() {
    let documents = calendar_fixture();
    let docs = documents.as_object().unwrap();
    let mut b = common::browser();
    let mut c = Checks::new("browser_calendar.rs");
    let mut failures: Vec<String> = Vec::new();
    let look = r#"(() => { const e = document.querySelector('.cal .cell[data-day="2026-11-05"]'), cs = getComputedStyle(e), d = getComputedStyle(e.querySelector('.dn span'));
      const was = cs.boxShadow; e.classList.add('sel'); const mid = cs.boxShadow; e.classList.remove('sel');
      return { props: cs.transitionProperty, time: cs.transitionDuration, dn: d.transitionProperty + ' ' + d.transitionDuration, image: cs.backgroundImage, moving: was === mid }; })()"#;
    for (motion, time, dn) in [(true, "0.12s, 0.12s", "background-color 0.12s"), (false, "0s", "none 0s")] {
        let view = if motion { View::new(1280, 800).motion() } else { View::new(1280, 800) };
        let mut page = b.page(view, |r: &Req| match docs.get(r.path()) {
            Some(html) if r.navigation => Answer::html(html.as_str().unwrap(), ""),
            _ => Answer::Abort,
        });
        page.goto("http://engram.test/events");
        let m = page.eval(look);
        if m["time"] != time || m["dn"] != dn || m["image"] != "none" || (motion && m["props"] != "background-color, box-shadow") {
            failures.push(format!("motion={motion}: {m}"));
        }
        // 움직임이 켜져 있으면 고른 직후의 그림자는 아직 옛 값에서 출발한다. 꺼져 있으면 바로 새 값이다
        if m["moving"] != motion {
            failures.push(format!("motion={motion}: 고른 직후 그림자 {m}"));
        }
    }
    println!("{failures:?}");
    c.check_d("picked day cell changes colour smoothly", failures.is_empty(), failures.join("\n"));
}
