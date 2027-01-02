//! 일정 달력 손가락 조작(2026-11-22, `assets/edit.js` 끝). 폰·아이패드에서 날짜 칸을 누르면 화면 위에 그날 일정 더하기 칸이 뜨고
//! 커서가 바로 들어가며, 목록은 그날로 새로 읽는다. 달력을 옆으로 밀면 다음 달로 넘어가고, 짧게 밀거나 세로로 밀면 그대로다.
//! 마우스로 누르면 예전처럼 날짜 칸이 링크다(`browser_calendar.rs`). 실제 아이패드·폰 자판 확인은 따로 해야 한다.

mod common;

use std::cell::RefCell;

use common::pages::calendar_fixture;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

const SHEET: &str = r#"(() => {
  const f = document.querySelector('form.evsheet:not(.out)'), i = f && f.querySelector('input');
  const list = document.querySelector('.calv>form.evadd');
  return { open: !!f, day: f ? f.dataset.day : null, today: f ? f.dataset.today : null, head: f ? f.querySelector('.evsh b').textContent : null,
    focused: !!i && document.activeElement === i, inMain: !!f && !!f.closest('main'), url: location.pathname + location.search,
    sel: [...document.querySelectorAll('.cal .cell.sel')].map(c => c.dataset.day).join(),
    listForm: list ? getComputedStyle(list).visibility : null, said: f ? f.querySelector('.parse').textContent : null,
    top: f ? Math.round(f.getBoundingClientRect().top) : null, scrollW: document.documentElement.scrollWidth };
})()"#;

/// 달력 가운데에서 손가락을 `dx`·`dy` 만큼 여러 번에 나눠 끈다. 손가락은 아직 떼지 않는다.
fn drag(p: &mut Page<'_>, dx: f64, dy: f64) {
    let r = p.eval("(r => [r.left + r.width / 2, r.top + r.height / 2])(document.querySelector('.cal').getBoundingClientRect())");
    let (x, y) = (r[0].as_f64().unwrap(), r[1].as_f64().unwrap());
    p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
    for k in 1..=8 {
        let f = f64::from(k) / 8.0;
        p.call("Input.dispatchTouchEvent", json!({"type": "touchMove", "touchPoints": [{"x": x + dx * f, "y": y + dy * f}]}));
        p.idle(16);
    }
}

/// 손가락을 떼고, 제자리로 돌아가거나 옆 달로 미끄러지는 움직임이 끝날 때까지 기다린다(고정 400ms 대신)
fn lift(p: &mut Page<'_>) {
    p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
    p.wait_animations();
}

fn swipe(p: &mut Page<'_>, dx: f64, dy: f64) {
    drag(p, dx, dy);
    lift(p);
}

/// 옆 달 달력이 모두 숨어 있다(밀 때만 보인다)
const HIDDEN: &str = "[...document.querySelectorAll('.calghost')].every(g => getComputedStyle(g).display === 'none')";

/// 닫히는 움직임만 800ms 로 늘린다. 시험 기계가 바쁘면 150ms 안에 닫히는 중을 읽지 못한다
const SLOW_OUT: &str = "(() => { const s = document.createElement('style'); s.textContent = 'form.evsheet.out{animation-duration:800ms!important}'; document.head.append(s); return true; })()";

/// 닫히는 중인 더하기 칸. 닫은 직후에 읽는다
const CLOSING: &str = r#"(() => {
  const o = document.querySelectorAll('form.evsheet.out'), f = o[0];
  return { n: o.length, anim: f ? getComputedStyle(f).animationName : null, events: f ? getComputedStyle(f).pointerEvents : null,
    inert: f ? f.inert : null, focused: !!f && f.contains(document.activeElement) };
})()"#;

/// 밀고 있는 동안 옆에 붙은 이웃 달 달력
const GHOST: &str = r#"(() => {
  const c = document.querySelector('main .cal'), g = c && c.querySelector('.calghost:not(.prev)');
  if (!g) return null;
  const a = c.getBoundingClientRect(), b = g.getBoundingClientRect();
  return { first: g.querySelector('.cell').dataset.day, beside: Math.round(b.left - a.right), width: Math.round(b.width - a.width),
    height: Math.round(b.height - a.height), inert: g.inert, hidden: g.getAttribute('aria-hidden'), clip: c.style.clipPath !== '' };
})()"#;

#[test]
fn calendar_touch_tap_adds_and_swipe_turns_month() {
    let documents = calendar_fixture();
    let docs = documents.as_object().unwrap();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let read: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_calendar_touch.rs");
    let mut b = common::browser();
    // 놓은 뒤 미끄러지는 움직임을 재므로 움직임을 켠다
    for view in [View::new(390, 844).phone().motion(), View::new(1024, 1366).phone().motion()] {
        let wide = view.width > 600;
        let mut p = b.page(view, |r: &Req| match (r.method.as_str(), r.pathname()) {
            ("POST", "/edit") => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 99}}))
            }
            _ => {
                read.borrow_mut().push(r.path().to_string());
                match docs.get(r.path()) {
                    Some(html) => Answer::html(html.as_str().unwrap(), ""),
                    None => Answer::Abort,
                }
            }
        });
        let at = if wide { "아이패드" } else { "폰" };
        let mut a = Asserts::default();
        p.goto("http://engram.test/events");
        p.wait_shown(".cal");
        p.eval("document.fonts.ready.then(() => true)");

        p.tap(r#".cell[data-day="2026-11-05"] .dn"#);
        p.wait_for("document.querySelector('form.evsheet') && /d=2026-11-05/.test(location.search)");
        p.wait_for("[...document.querySelectorAll('.dayl h2')].some(h => h.textContent.includes('11월 5일'))");
        let s = p.eval(SHEET);
        a.eq(s["open"].clone(), json!(true), "날짜 칸을 누르면 더하기 칸이 뜬다");
        a.eq(s["day"].clone(), json!("2026-11-05"), "누른 날의 칸이다");
        a.eq(s["today"].clone(), json!("2026-11-02"), "오늘 기준을 달력에서 읽는다");
        a.eq(s["head"].clone(), json!("11월 5일 목요일"), "칸 머리에 날짜를 보인다");
        a.eq(s["focused"].clone(), json!(true), "커서가 바로 들어간다(자판이 뜬다)");
        a.eq(s["inMain"].clone(), json!(false), "목록을 새로 읽어도 남도록 main 밖에 둔다");
        a.eq(s["url"].clone(), json!("/events?m=2026-11&d=2026-11-05"), "주소는 그날로 바뀐다");
        a.eq(s["sel"].clone(), json!("2026-11-05"), "누른 칸이 골라진다");
        a.eq(s["listForm"].clone(), json!("hidden"), "달력 위의 같은 더하기 칸은 겹치지 않게 숨기고 자리는 남긴다");
        if s["top"].as_f64().unwrap_or(999.0) > 40.0 {
            a.eq(s["top"].clone(), json!("<= 40"), "더하기 칸은 화면 맨 위에 뜬다");
        }

        p.call("Input.insertText", json!({"text": "15:00 치과"}));
        a.eq(p.eval(SHEET)["said"].clone(), json!("Enter로 추가 '치과' | 11/5(목) 15:00"), "쓰는 대로 읽은 결과를 보인다");
        p.press("Enter");
        p.wait_for("/추가했어요/.test(document.querySelector('form.evsheet .parse').textContent)");
        let got = sent.borrow().last().cloned().unwrap_or(Value::Null);
        a.eq(
            json!([got["op"].clone(), got["title"].clone(), got["day"].clone(), got["starts_at"].clone()]),
            json!(["event", "치과", "2026-11-05", "15:00"]),
            "그날로 일정을 더한다",
        );
        let s = p.eval(SHEET);
        a.eq(s["focused"].clone(), json!(true), "더한 뒤에도 칸이 남아 이어서 쓸 수 있다");

        // 닫히는 중을 읽으므로 그동안을 넉넉히 늘린다(시험 기계가 바쁘면 150ms 안에 못 읽는다)
        p.eval(SLOW_OUT);
        p.tap(".evsheet .evx");
        a.eq(p.eval(SHEET)["open"].clone(), json!(false), "닫기 단추로 닫는다");
        a.eq(
            p.eval(CLOSING),
            json!({"n": 1, "anim": "lift", "events": "none", "inert": true, "focused": false}),
            "더하기 칸은 뚝 사라지지 않고 위로 옅어지며 닫힌다(그동안 눌리지 않는다)",
        );
        a.eq(p.eval(SHEET)["listForm"].clone(), json!("visible"), "닫으면 달력 위의 더하기 칸이 돌아온다");
        // 사라지는 중에 같은 날을 다시 누르면 새 칸이 뜬다
        p.tap(r#".cell[data-day="2026-11-05"] .dn"#);
        p.wait_for("document.querySelector('form.evsheet:not(.out)')");
        a.eq(p.eval(SHEET)["focused"].clone(), json!(true), "사라지는 중에 다시 누르면 새 더하기 칸이 뜨고 커서가 들어간다");
        p.tap(".evsheet:not(.out) .evx");
        p.wait_for("!document.querySelector('form.evsheet')");

        // 짧게 밀기·세로 밀기는 그대로, 넉넉히 왼쪽으로 밀면 다음 달
        swipe(&mut p, -30.0, 0.0);
        a.eq(p.eval("location.search").clone(), json!("?m=2026-11&d=2026-11-05"), "짧게 밀면 달이 그대로다");
        a.eq(p.eval("document.querySelector('.cal').style.transform").clone(), json!(""), "제자리로 돌아온다");
        a.eq(p.eval(HIDDEN).clone(), json!(true), "돌아오면 옆 달을 숨긴다");
        swipe(&mut p, 10.0, -200.0);
        a.eq(p.eval("location.search").clone(), json!("?m=2026-11&d=2026-11-05"), "세로로 밀면 달이 그대로다");
        a.eq(p.eval("document.querySelector('form.evsheet') === null").clone(), json!(true), "밀어도 더하기 칸이 뜨지 않는다");
        p.eval("window.sameDoc = 1");
        // 손가락이 닿은 뒤로 다음 달은 미리 읽혀 옆에 숨어 있다. 끌기 시작한 뒤에 읽으면 늦게 붙어 끊긴다
        p.wait_for("document.querySelector('main .cal > .calghost:not(.prev)')");
        a.eq(p.eval(HIDDEN).clone(), json!(true), "미리 붙인 옆 달은 밀기 전엔 보이지 않는다");
        let tall = p.eval("Math.round(document.querySelector('main .cal').getBoundingClientRect().height)").clone();
        read.borrow_mut().clear();
        drag(&mut p, -220.0, 12.0);
        let g = p.eval(GHOST);
        a.eq(g["first"].clone(), json!("2026-11-30"), "밀고 있으면 다음 달 달력이 옆에 붙어 함께 밀린다");
        a.eq(json!([g["beside"].clone(), g["width"].clone()]), json!([0, 0]), "다음 달은 바로 옆에 같은 너비로 붙는다");
        a.eq(g["height"].clone(), json!(0), "일정 수가 달라도 두 달 달력의 높이가 같다");
        a.eq(
            json!([g["inert"].clone(), g["hidden"].clone(), g["clip"].clone()]),
            json!([true, "true", true]),
            "옆 달은 누를 수 없고 칸 밖은 가린다",
        );
        // 놓은 뒤 화면마다 다음 달 첫 칸의 자리를 적는다: 옆 달에서 바뀐 달력으로 끊김 없이 이어져야 한다
        p.eval(
            r#"(() => { window.track = []; const f = () => { const c = document.querySelector('main .cal');
  const x = c.querySelector('.calghost:not(.prev) .cell') || (/m=2026-12/.test(location.search) ? c.querySelector('.cell') : null);
  if (x) window.track.push(x.getBoundingClientRect().left - document.querySelector('main .calw').getBoundingClientRect().left);
  if (window.track.length < 90) requestAnimationFrame(f) }; requestAnimationFrame(f); return true })()"#,
        );
        lift(&mut p);
        p.wait_for("document.querySelector('.calbar .cm').textContent.includes('12월')");
        p.wait_for("window.track.length >= 90");
        let t: Vec<f64> = p.eval("window.track").as_array().unwrap().iter().filter_map(Value::as_f64).collect();
        let w = p.eval("document.querySelector('main .cal').getBoundingClientRect().width").as_f64().unwrap_or(1.0);
        let jump = t.windows(2).map(|x| (x[1] - x[0]).abs()).fold(0.0, f64::max);
        let back = t.windows(2).any(|x| x[1] > x[0] + 0.5);
        if jump > w / 3.0 || back || t.last().is_none_or(|x| x.abs() > 0.5) {
            a.eq(
                json!(t),
                json!(format!("한 쪽으로 이어지다 0에서 멈춤, 한 번에 {:.0}px 미만", w / 3.0)),
                "놓으면 다음 달이 끊김 없이 제자리로 미끄러진다",
            );
        }
        a.eq(p.eval("window.sameDoc === 1").clone(), json!(true), "페이지를 새로 열지 않고 main 만 바꾼다");
        a.eq(
            json!(read.borrow().iter().filter(|x| x.starts_with("/events?m=2026-12")).count()),
            json!(0),
            "밀 때는 다음 달을 다시 읽지 않는다",
        );
        a.eq(
            p.eval("Math.round(document.querySelector('main .cal').getBoundingClientRect().height)").clone(),
            tall,
            "넘긴 달력도 높이가 같다",
        );
        a.eq(
            p.eval(&format!("(c => [c.style.transform, {HIDDEN}])(document.querySelector('main .cal'))")).clone(),
            json!(["", true]),
            "바뀐 달력은 제자리에 옆 달이 보이지 않게 놓인다",
        );
        a.eq(p.eval("location.search").clone(), json!("?m=2026-12"), "왼쪽으로 밀면 다음 달");
        a.eq(p.eval("document.querySelector('form.evsheet') === null").clone(), json!(true), "넘긴 뒤 더하기 칸이 뜨지 않는다");
        a.eq(p.eval("document.documentElement.scrollWidth <= innerWidth").clone(), json!(true), "밀어도 가로 스크롤이 생기지 않는다");
        // 떠난 달은 돌아갈 옆 달로 바로 붙어 있어, 되돌아 밀어도 기다리지 않는다
        a.eq(
            p.eval("(g => g ? g.querySelector('.cell').dataset.day : null)(document.querySelector('main .cal > .calghost.prev'))").clone(),
            json!("2026-10-26"),
            "떠난 달은 이전 달로 바로 옆에 붙는다",
        );
        swipe(&mut p, 220.0, 0.0);
        p.wait_for("document.querySelector('.calbar .cm').textContent.includes('11월')");
        a.eq(
            json!([p.eval("location.search").clone(), p.eval("window.sameDoc === 1").clone()]),
            json!(["?m=2026-11", true]),
            "오른쪽으로 밀면 이전 달로 돌아온다",
        );

        // 화면 전환이 끝나기 전에 새 전환을 시작하면 브라우저가 앞 전환을 건너뛰며 그 ready 를 거절한다. 받아 주지 않으면
        // "Transition was skipped" 가 처리 안 된 오류로 남아 이 시험이 가끔 실패했다(맥 머지 검사, 2026-11-23)
        a.eq(
            p.eval(
                "Promise.all([glide(() => {}), glide(() => {})]).then(() => new Promise(r => setTimeout(r, 600)))\
                 .then(() => !!document.startViewTransition && !matchMedia('(prefers-reduced-motion:reduce)').matches)",
            )
            .clone(),
            json!(true),
            "잇단 화면 전환을 시험한다",
        );
        a.eq(p.eval("document.documentElement.classList.contains('glide')").clone(), json!(false), "전환이 끝나면 glide 표시를 뗀다");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{at}: 날짜 누르면 더하기, 옆으로 밀면 달 넘김"));
    }
}
