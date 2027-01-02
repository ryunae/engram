//! 할 일 줄 편집 칸이 닫힐 때의 움직임(2026-11-23, `assets/edit.js` 의 `close`). 열릴 때는 살짝 내려오며 나타나는데(PR 354)
//! 닫힐 때는 뚝 사라졌다. 이제 날짜 달력(PR 364)처럼 `.out` 이 붙어 위로 올라가며 옅어지고 차지하던 높이도 줄어든 뒤 빠진다.
//! 사라지는 동안은 눌리지 않고(inert) 열린 칸으로 치지 않아 바로 다시 누르면 새 칸이 뜬다. 움직임 줄이기면 바로 빠진다.
//! 일정 더하기 칸(`form.evsheet`)의 닫힘은 `browser_calendar_touch.rs` 가 본다.

mod common;

use common::board::*;
use common::board3::{edit_projects, edit_task};
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

/// 첫 할 일 줄을 누른다(줄 안 링크를 피해 줄 자체에 click 을 보낸다).
const TOGGLE: &str = "(() => { const li = document.querySelector('main ul.log>li[data-id]'); li.click(); return li.dataset.id; })()";

const OPEN: &str = "document.querySelector('li.ed:not(.out) fieldset:not([disabled])') !== null";

/// 닫히는 중인 편집 칸과 지금 열린 칸의 수.
const STATE: &str = r#"(() => {
  const o = document.querySelector('li.ed.out'), f = o && o.querySelector('form.editor');
  return { open: document.querySelectorAll('li.ed:not(.out)').length, closing: document.querySelectorAll('li.ed.out').length,
    anim: f ? getComputedStyle(f).animationName : null, events: o ? getComputedStyle(o).pointerEvents : null,
    inert: o ? o.inert : null, hidden: o ? o.getAttribute('aria-hidden') : null,
    focusInside: !!o && o.contains(document.activeElement), onRow: document.activeElement?.matches?.('li[data-id]') ?? false };
})()"#;

#[test]
fn row_editor_closes_smoothly() {
    let html = Web::start(board()).body(&format!("/?at={AT}"));
    let mut c = Checks::new("browser_close_motion.rs");
    let mut b = common::browser();
    // 닫히는 움직임을 보므로 움직임을 켠다
    let mut p = b.page(View::new(1280, 900).motion(), move |r: &Req| match r.pathname() {
        _ if r.navigation => Answer::html(&html, ""),
        "/edit" if r.method != "POST" => Answer::json(200, &json!({"task": edit_task(), "projects": edit_projects(), "area_box": ""})),
        _ => Answer::Abort,
    });
    p.goto(&format!("http://engram.test/?at={AT}"));
    p.wait_shown("main ul.log>li[data-id]");
    let mut a = Asserts::default();
    // 닫히는 중을 읽으므로 그동안을 넉넉히 늘린다(시험 기계가 바쁘면 150ms 안에 못 읽는다)
    p.eval("(() => { const s = document.createElement('style'); s.id = 'slow'; s.textContent = 'ul.log>li.ed.out,ul.log>li.ed.out>form.editor{transition-duration:800ms!important;animation-duration:800ms!important}'; document.head.append(s); return true; })()");

    p.eval(TOGGLE);
    p.wait_for(OPEN);
    p.wait_animations();
    // 같은 줄을 다시 누르면 닫힌다
    p.eval(TOGGLE);
    a.eq(
        p.eval(STATE),
        json!({"open": 0, "closing": 1, "anim": "lift", "events": "none", "inert": true, "hidden": "true", "focusInside": false, "onRow": true}),
        "다시 누르면 뚝 사라지지 않고 위로 옅어지며 닫힌다(그동안 눌리지 않고, 커서는 줄로 돌아간다)",
    );
    // 사라지는 중에 또 누르면 새 칸이 뜬다
    p.eval(TOGGLE);
    p.wait_for(OPEN);
    a.eq(p.eval(STATE)["open"].clone(), json!(1), "사라지는 중에 다시 누르면 새 편집 칸이 뜬다");
    p.wait_for("!document.querySelector('li.ed.out')");
    a.eq(p.eval("document.querySelectorAll('li.ed').length"), json!(1), "닫힌 칸은 다 사라진 뒤 빠진다");

    // Esc 로 닫아도 같다. 높이가 줄어 아래 줄이 끌려 올라온다
    p.eval("document.querySelector('li.ed input[name=title]').focus(); true");
    let below = "Math.round(document.querySelector('li.ed').nextElementSibling?.getBoundingClientRect().top ?? -1)";
    let before = p.eval(below);
    p.press("Escape");
    let s = p.eval(STATE);
    a.eq(
        json!([s["closing"].clone(), s["anim"].clone(), s["focusInside"].clone()]),
        json!([1, "lift", false]),
        "Esc 로 닫아도 부드럽게 사라진다",
    );
    p.wait_animations();
    p.wait_for("!document.querySelector('li.ed')");
    let after =
        p.eval("Math.round(document.querySelector('main ul.log>li[data-id]').nextElementSibling?.getBoundingClientRect().top ?? -1)");
    if before.as_f64() > Some(0.0) {
        a.ok(after.as_f64() < before.as_f64(), "칸이 빠지면 아래 줄이 올라온다");
    }

    // 움직임 줄이기(전환 시간 0)면 바로 뺀다
    p.eval("document.getElementById('slow').remove(); document.documentElement.style.setProperty('--t-normal', '0s'); true");
    p.eval(TOGGLE);
    p.wait_for(OPEN);
    p.eval(TOGGLE);
    a.eq(p.eval("document.querySelectorAll('li.ed').length"), json!(0), "전환 시간이 0 이면 바로 빠진다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "할 일 편집 칸은 부드럽게 닫히고 바로 다시 열 수 있다");
}

/// 알림 띠를 하나 만들어 띄운다(`edit.js` 의 `undo` 가 만드는 것과 같은 모양).
const TOAST: &str = "(() => { const t = document.createElement('div'); t.id = 'undo'; t.setAttribute('role', 'status'); t.textContent = '저장했어요. '; document.body.append(t); return true; })()";

/// 알림 띠(2026-11-27): 올라오며 나타나던 띠가 사라질 때는 뚝 꺼졌다. 이제 `hidden` 은 바로 붙고(상태가 먼저),
/// 화면에서는 `--t-fast` 동안 아래로 옅어지며 빠진다. 전환 시간이 0 이면(움직임 줄이기) 바로 빠진다.
#[test]
fn toast_leaves_smoothly() {
    let html = Web::start(board()).body(&format!("/?at={AT}"));
    let mut c = Checks::new("browser_close_motion.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900).motion(), move |r: &Req| match r.pathname() {
        _ if r.navigation => Answer::html(&html, ""),
        _ => Answer::Abort,
    });
    p.goto(&format!("http://engram.test/?at={AT}"));
    p.wait_shown("main");
    let mut a = Asserts::default();
    let vars = p.eval(
        "['--t-large','--t-linger','--ease-exit','--ease-pop','--shift'].map(n => getComputedStyle(document.documentElement).getPropertyValue(n).trim())",
    );
    a.eq(
        vars,
        json!(["300ms", "400ms", "cubic-bezier(.4,0,1,1)", "cubic-bezier(.3,1.5,.5,1)", "12px"]),
        "모션 변수가 고른 시안(2026-12-27)의 값이다",
    );

    // 사라지는 중을 읽으므로 그동안을 늘린다
    p.eval("document.documentElement.style.setProperty('--t-fast', '800ms'); true");
    p.eval(TOAST);
    p.wait_animations();
    p.eval("document.querySelector('#undo').hidden = true; true");
    let s = p.eval("(() => { const t = document.querySelector('#undo'), cs = getComputedStyle(t); return [t.hidden, cs.display !== 'none', document.getAnimations().some(x => x.effect.target === t)]; })()");
    a.eq(s, json!([true, true, true]), "hidden 은 바로 붙고 띠는 옅어지는 동안 남는다");
    p.wait_animations();
    a.eq(p.eval("getComputedStyle(document.querySelector('#undo')).display"), json!("none"), "다 옅어지면 빠진다");

    // 전환 시간이 0 이면 바로 빠진다
    p.eval("document.documentElement.style.setProperty('--t-fast', '0s'); document.querySelector('#undo').hidden = false; true");
    p.wait_animations();
    p.eval("document.querySelector('#undo').hidden = true; true");
    a.eq(p.eval("getComputedStyle(document.querySelector('#undo')).display"), json!("none"), "전환 시간이 0 이면 바로 빠진다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "알림 띠는 아래로 옅어지며 사라진다");
}

/// 화면이 보내는 요청의 시각을 적어 둔다(다시 받기가 언제 나갔는지 본다).
const SPY: &str = "window.__f = []; const of = window.fetch; window.fetch = (u, o) => { window.__f.push([String(u), (o && o.method) || 'GET', performance.now()]); return of(u, o); };";

/// 아직 안 끝낸 할 일의 n 번째 체크를 누르고 그 시각을 `__t` 에 적는다.
fn tick(n: usize) -> String {
    format!(
        "(() => {{ const b = [...document.querySelectorAll('main li[data-id] button.tick[data-op=done]')][{n}]; if (!b) return null; (window.__t ||= []).push(performance.now()); b.click(); const li = b.closest('li'); return ['ticking' in li.dataset, getComputedStyle(b, '::before').animationName]; }})()"
    )
}

/// 누른 뒤 화면을 다시 받은 횟수와, 첫 다시 받기가 마지막 누름에서 얼마나 뒤였는지(ms).
const WAITED: &str = "(() => { const r = window.__f.filter(x => x[1] === 'GET' && !x[0].includes('/edit') && x[2] > window.__t[0]); return r.length ? Math.round(r[0][2] - window.__t.at(-1)) : null; })()";

/// 할 일 완료(2026-11-27): 체크하면 표시가 튀듯 바뀌고, 줄은 `--t-linger` 만큼 머문 뒤에 화면을 다시 받아 빠진다.
/// 머무는 동안 다른 줄을 또 체크하면 마지막 누름부터 다시 잰다. 시간이 0 이면(움직임 줄이기) 기다리지 않는다.
#[test]
fn finished_task_lingers_before_it_leaves() {
    let html = Web::start(board()).body(&format!("/?at={AT}"));
    let mut c = Checks::new("browser_close_motion.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 900).motion(), move |r: &Req| match r.pathname() {
        "/edit" if r.method == "POST" => Answer::json(200, &json!({"ok": true, "item": {"id": 1, "version": 9}})),
        "/edit" => Answer::json(200, &json!({"task": edit_task(), "projects": edit_projects(), "area_box": ""})),
        _ => Answer::html(&html, ""),
    });
    p.init_script(SPY);
    p.goto(&format!("http://engram.test/?at={AT}"));
    p.wait_shown("main ul.log>li[data-id]");
    let mut a = Asserts::default();
    a.ok(
        p.eval("document.querySelectorAll('main li[data-id] button.tick[data-op=done]').length").as_u64() >= Some(2),
        "안 끝낸 할 일이 둘 이상 있다",
    );

    p.eval("document.documentElement.style.setProperty('--t-linger', '700ms'); true");
    a.eq(p.eval(&tick(0)), json!([true, "tick"]), "체크하면 줄에 표시가 붙고 체크 표시가 튀듯 바뀐다");
    // 머무는 동안 다른 줄을 또 체크한다
    p.wait_for("performance.now() - window.__t[0] > 250");
    a.eq(p.eval(&tick(1))[0].clone(), json!(true), "머무는 동안 다른 줄도 체크된다");
    a.eq(p.eval(WAITED), json!(null), "머무는 동안은 화면을 다시 받지 않는다");
    p.wait_for(&format!("{WAITED} !== null"));
    a.ok(p.eval(WAITED).as_i64() >= Some(690), "마지막 누름부터 다시 재서 그만큼 머문 뒤에 다시 받는다");

    // 시간이 0 이면 기다리지 않는다
    p.wait_for("document.querySelectorAll('li[data-ticking]').length === 0");
    p.eval("document.documentElement.style.setProperty('--t-linger', '0s'); window.__f = []; window.__t = []; true");
    if !p.eval(&tick(0)).is_null() {
        p.wait_for(&format!("{WAITED} !== null"));
        a.ok(p.eval(WAITED).as_i64() < Some(600), "시간이 0 이면 바로 다시 받는다");
    }
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "완료한 할 일은 잠깐 머문 뒤 빠진다");
}

/// 할 일 화면의 편집 칸(2026-11-27): 창 폭 1200px 이상에서는 오른쪽 패널이라 오른쪽에서 밀려 들어오고 닫힐 때 오른쪽으로 빠진다.
/// 다른 줄로 바꿔 열 때는 패널이 다시 밀려 들어오지 않고 내용만 바뀐다. 1199px 이하는 지금처럼 줄 아래로 펴진다.
#[test]
fn task_panel_slides_from_the_right_when_wide() {
    let html = Web::start(board()).body("/tasks");
    let mut c = Checks::new("browser_close_motion.rs");
    let mut b = common::browser();
    let mut a = Asserts::default();
    let row = |n: usize| {
        format!("(() => {{ const li = [...document.querySelectorAll('main ul.log>li[data-id]')][{n}]; li.click(); return true; }})()")
    };
    let anim = "(() => { const o = document.querySelector('li.ed:not(.out)'), x = document.querySelector('li.ed.out'), n = e => e ? getComputedStyle(e).animationName : null; return [n(o), n(o && o.querySelector('form.editor')), n(x), x ? getComputedStyle(x).display : null]; })()";
    for (width, opened, closed) in [
        (1280, json!(["panel-in", "none", null, null]), json!([null, null, "panel-out", "block"])),
        (900, json!(["none", "drop", null, null]), json!([null, null, "none", "block"])),
    ] {
        let html = html.clone();
        let mut p = b.page(View::new(width, 900).motion(), move |r: &Req| match r.pathname() {
            _ if r.navigation => Answer::html(&html, ""),
            "/edit" if r.method != "POST" => Answer::json(200, &json!({"task": edit_task(), "projects": edit_projects(), "area_box": ""})),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/tasks");
        p.wait_shown("main ul.log>li[data-id]");
        p.eval("document.documentElement.style.setProperty('--t-normal', '800ms'); true");
        p.eval(&row(0));
        p.wait_for(OPEN);
        a.eq(p.eval(anim), opened, format!("{width}px: 열릴 때의 움직임"));
        p.wait_animations();
        if width > 1000 {
            // 다른 줄로 바꿔 열면 앞 패널은 바로 빠지고 새 패널은 다시 밀려 들어오지 않는다
            p.eval(&row(1));
            p.wait_for("document.querySelector('li.ed.out') && document.querySelector('li.ed:not(.out) fieldset:not([disabled])')");
            a.eq(p.eval(anim), json!(["none", "none", "panel-out", "none"]), "다른 줄로 바꾸면 내용만 바뀐다");
            p.wait_for("!document.querySelector('li.ed.out')");
        }
        p.press("Escape");
        a.eq(p.eval(anim), closed, format!("{width}px: 닫힐 때의 움직임"));
        p.wait_for("!document.querySelector('li.ed')");
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    }
    a.check(&mut c, "할 일 패널은 넓은 창에서 오른쪽에서 밀려 들어온다");
}

/// 한 번에 튀던 곳(2027-01-02): 할 일 편집 칸과 「여러 줄」 입력은 낮은 데서 펴지고, 빠른 열기 창은 옅어졌다가 빠진다. 움직임 줄이기면 바로 바뀐다.
#[test]
fn boxes_unfold_instead_of_jumping() {
    let html = Web::start(board()).body(&format!("/?at={AT}"));
    let mut c = Checks::new("browser_close_motion.rs");
    let mut b = common::browser();
    for (motion, moves) in [("no-preference", true), ("reduce", false)] {
        let html = html.clone();
        let mut p = b.page(View { reduced_motion: motion, ..View::new(1280, 900) }, move |r: &Req| match r.pathname() {
            _ if r.navigation => Answer::html(&html, ""),
            "/edit" if r.method != "POST" => Answer::json(200, &json!({"task": edit_task(), "projects": edit_projects(), "area_box": ""})),
            _ => Answer::Abort,
        });
        p.goto(&format!("http://engram.test/?at={AT}"));
        p.wait_shown("main ul.log>li[data-id]");
        // 펴지는 중을 읽으므로 그동안을 늘린다
        p.eval("document.documentElement.style.cssText = '--t-slow:1600ms;--t-normal:1600ms;--t-large:1600ms'; true");
        let mut a = Asserts::default();
        // 불러오는 막대(.sk)처럼 끝이 없는 움직임은 finish() 를 받지 못한다
        let end = "document.getAnimations().filter(x => x.effect.getComputedTiming().endTime !== Infinity).forEach(x => x.finish()); true";
        for (what, press, sel) in
            [("여러 줄", "document.querySelector('.qseg button[data-q=many]').click()", ".qadd"), ("할 일 편집 칸", TOGGLE, "li.ed")]
        {
            let tall = format!("document.querySelector('{sel}')?.getBoundingClientRect().height ?? 0");
            let before = p.eval(&tall).as_f64().unwrap();
            p.eval(press);
            let first = p.eval(&tall).as_f64().unwrap();
            if sel == "li.ed" {
                p.wait_for(OPEN);
            }
            p.eval(end);
            let full = p.eval(&tall).as_f64().unwrap();
            let low = first - before < (full - before) / 2.0;
            a.ok(full - before > 20.0 && low == moves, format!("{what}: {before} → {first} → {full}"));
        }
        p.press("Meta+k");
        p.wait_for("document.querySelector('dialog.go[open]')");
        p.eval(end);
        // Esc 는 창을 먼저 닫고 close 이벤트를 다음 차례에 보낸다. 화면 코드가 그 이벤트를 받은 바로 뒤에 재야 늘 같은 때를 본다
        p.eval(
            "window.left = null; document.querySelector('dialog.go').addEventListener('close', () => { \
             window.left = [!!document.querySelector('dialog.go[open]'), !!document.querySelector('dialog.go')]; }); true",
        );
        p.press("Escape");
        p.wait_for("window.left");
        a.eq(p.eval("window.left"), json!([false, moves]), "빠른 열기는 닫힌 뒤 옅어지는 동안만 남는다");
        p.eval(end);
        p.wait_for("!document.querySelector('dialog.go')");
        a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
        a.check(&mut c, format!("칸과 창이 한 번에 튀지 않는다({motion})"));
    }
}
