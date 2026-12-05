//! 일정 주간 보기의 시간축과 달력에서 바로 고치기(2026-11-24, `pages/calendar.rs` 의 `week_cells`·`quick_form`, `assets/edit.js` 의 `layCal`·`calTo`).
//! 시각 있는 일정이 제 시각 높이에 놓이는지, 겹치는 일정이 나란한지, 종일 일정이 위 줄에 있는지 화면에서 재고,
//! 펼친 일정의 칸을 고치면 읽은 판과 함께 `iset` 이 나가는지, 날짜를 옮기면 주소가 그 날로 따라가는지 본다.
//! 기다림은 고정 시간이 아니라 페이지가 조용해질 때까지다(`quiet`). 실제 아이패드 확인은 따로 해야 한다.

mod common;

use std::cell::RefCell;

use common::pages::week_fixture;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

const WEEK: &str = r#"(() => {
  const g = document.querySelector('main .cal.wk'), box = e => e.getBoundingClientRect(), r = n => Math.round(n * 10) / 10;
  const cols = [...g.querySelectorAll(':scope > .wkc')], col = g.querySelector(':scope > .wkc[data-day="2026-11-05"]'), c = box(col);
  const tv = id => { const a = col.querySelector(`a.tv[href*="e=${id}#"]`), b = box(a);
    return { top: r(b.top - c.top), h: r(b.height), left: r(b.left - c.left), w: r(b.width), pos: getComputedStyle(a).position }; };
  const chip = g.querySelector('.cell[data-day="2026-11-05"] .ev'), hrs = g.querySelector('.wkg.hrs');
  return { laid: g.classList.contains('laid'), cols: cols.length, widths: new Set(cols.map(x => Math.round(box(x).width))).size,
    colH: r(c.height), colW: r(c.width), hrsH: r(box(hrs).height), hours: hrs.children.length, hour: r(box(hrs.children[0]).height),
    dentist: tv(3), meet: tv(10), lunch: tv(4), dinner: tv(5),
    allDayAbove: box(g.querySelector('.cell[data-day="2026-11-05"]')).bottom <= c.top + 1, chipShown: getComputedStyle(chip).display !== 'none',
    cells: g.querySelectorAll(':scope > .cell').length, headCols: document.querySelectorAll('.calw.wk span').length,
    headLeft: Math.round(box(document.querySelectorAll('.calw.wk span')[1]).left - box(cols[0]).left),
    barOneLine: new Set([...document.querySelectorAll('.calbar > *')].map(x => Math.round(box(x).top + box(x).height / 2))).size,
    scrollW: document.documentElement.scrollWidth <= innerWidth, tabs: [...document.querySelectorAll('.calt')].map(a => a.textContent + (a.classList.contains('on') ? '*' : '')).join() };
})()"#;

/// 열린 칸에 값을 넣는다(시각·날짜 칸은 글자 입력이 브라우저마다 달라 값을 바로 넣고 input 을 알린다)
fn put(p: &mut Page<'_>, name: &str, value: &str) {
    p.eval(&format!(
        "(x => {{ x.focus(); x.value = {}; x.dispatchEvent(new Event('input', {{bubbles: true}})); return true }})(document.querySelector('form.evq [name={name}]'))",
        json!(value)
    ));
}

/// 고치는 칸의 k 째 값을 눌러 연다. 폰에서는 아래 탭 줄에 가리지 않게 화면 가운데로 먼저 올린다
fn open(p: &mut Page<'_>, k: usize, touch: bool) {
    let cell = format!("form.evq label:nth-of-type({k}) > .val");
    p.wait_shown(&cell);
    p.eval(&format!("document.querySelector({}).scrollIntoView({{block: 'center'}})", json!(cell)));
    if touch { p.tap(&cell) } else { p.click(&cell) }
}

fn near(got: &Value, want: f64) -> bool {
    (got.as_f64().unwrap_or(f64::NAN) - want).abs() <= 1.5
}

#[test]
fn calendar_week_time_axis_and_edit_in_place() {
    let documents = week_fixture();
    let docs = documents.as_object().unwrap();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let clash: RefCell<bool> = RefCell::new(false);
    let mut c = Checks::new("browser_calendar_week.rs");
    let mut b = common::browser();
    for view in [View::new(1280, 900), View::new(1024, 1366).phone().motion(), View::new(390, 844).phone()] {
        let (width, touch) = (view.width, view.width < 1200);
        let mut p = b.page(view, |r: &Req| match (r.method.as_str(), r.pathname()) {
            ("POST", "/edit") => {
                let body = r.json();
                sent.borrow_mut().push(body.clone());
                if *clash.borrow() {
                    let now = json!({"id": 3, "version": 9, "title": "치과 검진", "day": "2026-11-05", "starts_at": "10:30:00"});
                    return Answer::json(409, &json!({"error": "version_conflict", "item": now}));
                }
                let day = body["day"].as_str().unwrap_or("2026-11-05");
                Answer::json(
                    200,
                    &json!({"ok": true, "item": {"id": 3, "version": 5, "title": "치과", "day": day, "starts_at": "10:30:00"}}),
                )
            }
            ("GET", "/edit") => Answer::json(200, &json!({})),
            // 날짜를 옮긴 뒤의 주소는 같은 화면으로 답한다(새로 읽기가 실패하지 않게)
            _ => match docs.get(r.path()).or_else(|| r.path().contains("e=3").then(|| &docs["/events?m=2026-11&d=2026-11-05&e=3"])) {
                Some(html) => Answer::html(html.as_str().unwrap(), ""),
                None => Answer::Abort,
            },
        });
        p.watch_busy();
        let at = format!("{width}px");
        let mut a = Asserts::default();

        // ---- 주간 보기: 시간축에 제 시각·길이로, 겹치면 나란히 ----
        p.goto("http://engram.test/events?w=2026-11-02");
        p.wait_shown(".cal.wk");
        p.eval("document.fonts.ready.then(() => true)");
        let m = p.eval(WEEK);
        let (col_h, col_w, hour) = (m["colH"].as_f64().unwrap(), m["colW"].as_f64().unwrap(), m["hour"].as_f64().unwrap());
        a.eq(
            json!([m["laid"], m["cols"], m["widths"], m["cells"], m["headCols"], m["hours"]]),
            json!([true, 7, 1, 7, 8, 15]),
            "일곱 날, 7시~22시 열다섯 칸",
        );
        a.ok(near(&m["hrsH"], col_h) && near(&m["colH"], hour * 15.0), format!("시각 눈금과 날 칸의 높이가 같다: {m}"));
        a.ok(m["headLeft"].as_f64().unwrap().abs() <= 1.0, format!("요일 줄이 날 칸과 맞는다: {}", m["headLeft"]));
        // 09:00 치과: 7시에서 두 칸 아래, 끝이 없어 한 칸 높이, 온 너비
        let d = &m["dentist"];
        a.eq(d["pos"].clone(), json!("absolute"), "시간축 일정은 제자리에 놓인다");
        a.ok(near(&d["top"], hour * 2.0) && near(&d["h"], hour), format!("09:00 은 두 칸 아래 한 칸 높이: {d}"));
        a.ok(d["w"].as_f64().unwrap() > col_w * 0.9, "겹치지 않으면 온 너비");
        // 12:00~13:00 과 12:30~13:30 은 반씩 나란히
        let (x, y) = (&m["meet"], &m["lunch"]);
        a.ok(near(&x["top"], hour * 5.0) && near(&y["top"], hour * 5.5), format!("겹치는 둘도 제 시각에: {x} {y}"));
        a.ok(
            x["left"].as_f64().unwrap() + x["w"].as_f64().unwrap() <= y["left"].as_f64().unwrap() + 1.0
                && near(&x["w"], y["w"].as_f64().unwrap())
                && x["w"].as_f64().unwrap() < col_w * 0.55,
            format!("겹치는 둘은 반씩 나란히: {x} {y}"),
        );
        a.ok(near(&m["dinner"]["top"], hour * 11.0), "18:00 은 열한 칸 아래");
        a.eq(m["allDayAbove"].clone(), json!(true), "종일 일정 줄은 시간축 위다");
        a.eq(m["chipShown"].clone(), json!(width > 700), "종일 일정 이름은 넓은 화면에서 보인다(폰은 점)");
        a.eq(
            json!([m["barOneLine"], m["scrollW"], m["tabs"]]),
            json!([if width > 700 { 1 } else { 2 }, true, "월,주*,3일"]),
            "윗줄은 한 줄(폰은 기간이 윗줄, 단추가 아랫줄), 가로 넘침 없음, '주'가 골라짐",
        );

        // 시간축의 일정을 누르면 그 일정이 목록에서 펼쳐진다
        if !touch {
            p.click(r#".wkc a.tv[href*="e=3#"]"#);
            p.wait_for("/[?&]w=2026-11-02&d=2026-11-05&e=3/.test(location.search) && !!document.querySelector('form.evq')");
        }

        // ---- 달력에서 바로 고치기 ----
        p.goto("http://engram.test/events?m=2026-11&d=2026-11-05&e=3");
        p.wait_shown("form.evq");
        p.quiet();
        let n = sent.borrow().len();
        open(&mut p, 4, touch);
        p.wait_shown("form.evq [name=starts]");
        a.eq(p.eval("document.activeElement?.name").clone(), json!("starts"), "값을 누르면 그 칸이 열리고 커서가 든다");
        put(&mut p, "starts", "10:30");
        p.press("Enter");
        p.quiet();
        a.eq(
            json!(sent.borrow()[n..]),
            json!([{"op": "iset", "id": 3, "version": 4, "starts": "10:30"}]),
            "고친 칸만, 읽은 판과 함께 보낸다",
        );
        a.eq(p.eval("document.querySelector('h1').textContent").clone(), json!("일정"), "화면 제목은 그대로다");
        a.ok(
            p.eval("document.querySelector('#undo')?.textContent ?? ''").as_str().unwrap_or("").contains("'치과'"),
            "되돌리기 줄에 일정 이름",
        );

        // 날짜를 옮기면 그 날로 주소가 따라가 옮긴 일정이 펼쳐진 채 남는다(저장 뒤 새로 읽은 화면은 고정 값이라 판이 다시 4 다)
        let n = sent.borrow().len();
        open(&mut p, 2, touch);
        p.wait_shown("form.evq [name=day]");
        put(&mut p, "day", "2026-11-06");
        p.press("Enter");
        p.quiet();
        a.eq(json!(sent.borrow()[n..]), json!([{"op": "iset", "id": 3, "version": 4, "day": "2026-11-06"}]), "날짜만 보낸다");
        a.eq(
            p.eval("location.pathname + location.search + location.hash").clone(),
            json!("/events?m=2026-11&d=2026-11-06&e=3#ev-3"),
            "주소가 옮긴 날로 바뀐다",
        );

        // 다른 곳에서 먼저 바뀌었으면 덮어쓰지 않고 쓰던 글을 남긴다
        *clash.borrow_mut() = true;
        open(&mut p, 1, touch);
        p.wait_shown("form.evq [name=title]");
        p.fill("form.evq [name=title]", "치과 예약");
        p.press("Enter");
        p.quiet();
        *clash.borrow_mut() = false;
        let s = p.eval("(f => [f.querySelector('.said').textContent !== '', f.querySelector('[name=title]').value, !!f.querySelector('.fixes button'), f.dataset.version])(document.querySelector('form.evq'))");
        a.eq(s.clone(), json!([true, "치과 예약", true, "9"]), "판이 다르면 거절을 알리고 쓴 글과 고를 단추를 남긴다");
        // 쓰던 글이 남아 있으면 떠날 때 브라우저가 묻는다. 취소해 비운다
        p.click("form.evq .fixes button[data-cell=back]");
        p.quiet();
        a.eq(p.eval("document.querySelector('form.evq [name=title]').value").clone(), json!("치과 검진"), "취소하면 지금 값으로 돌아간다");

        // ---- 손가락으로 주 넘기기(아이패드) ----
        if width == 1024 {
            p.goto("http://engram.test/events?w=2026-11-02");
            p.wait_shown(".cal.wk.laid");
            p.wait_for("document.querySelectorAll('main .cal.wk > .calghost.laid').length === 2");
            let r = p.eval("(r => [r.left + r.width / 2, r.top + r.height / 2])(document.querySelector('.cal').getBoundingClientRect())");
            let (x, y) = (r[0].as_f64().unwrap(), r[1].as_f64().unwrap());
            p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
            for k in 1..=8 {
                p.call(
                    "Input.dispatchTouchEvent",
                    json!({"type": "touchMove", "touchPoints": [{"x": x - 280.0 * f64::from(k) / 8.0, "y": y}]}),
                );
                p.idle(16);
            }
            let g = p.eval(
                "(c => { const g = c.querySelector('.calghost:not(.prev)'), a = c.getBoundingClientRect(), b = g.getBoundingClientRect(); \
                 return [getComputedStyle(g).display, Math.round(b.left - a.right), Math.round(b.height - a.height), g.querySelector('.cell').dataset.day] })(document.querySelector('main .cal'))",
            );
            a.eq(g.clone(), json!(["grid", 0, 0, "2026-11-09"]), "미는 동안 다음 주가 같은 높이로 바로 옆에 붙어 있다");
            p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
            p.wait_for("location.search === '?w=2026-11-09'");
            p.wait_animations();
            a.eq(
                p.eval("(c => [c.classList.contains('laid'), c.style.transform, c.querySelector(':scope > .cell').dataset.day])(document.querySelector('main .cal.wk'))").clone(),
                json!([true, "", "2026-11-09"]),
                "왼쪽으로 밀면 다음 주로 넘어가 제자리에 놓인다",
            );
        }
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{at}: 주간 시간축과 달력에서 바로 고치기"));
    }
}
