//! 웹 앱 날짜 달력(`assets/edit.js` 끝, 2026-11-22). 아이패드 웹 앱(크롬·Safari 홈 화면 웹 앱)에서 기본 날짜 달력이 날짜를 눌러도 고르지 못했다.
//! 웹 앱으로 열었을 때(`navigator.standalone` 이나 `display-mode: standalone`)만 날짜 칸을 누르면 Engram 달력이 뜨고,
//! 고른 날이 원래 칸에 들어가며 input·change 가 간다. 닫을 때 날짜 칸에 커서를 돌려 두면 아이패드가 기본 달력을 또 띄우므로 커서를 두지 않는다. 일반 탭에서는 기본 달력을 그대로 둔다. 실제 아이패드 확인은 따로 해야 한다.
//! 닫을 때(2026-11-23)는 `.out` 이 붙어 위로 살짝 올라가며 옅어지고 높이가 줄어든 뒤 빠진다. 사라지는 동안은 눌리지 않는다.
//! 달력 바깥을 누르면 누름이 끝날 때(pointerup) 닫는다(2026-11-25, ENG-34). 누르는 순간(pointerdown) 닫았을 때는 달력 높이만큼 화면이 밀려
//! 뗄 때 손가락 밑에 그 단추가 없었고, 「날짜 없음」 이나 달력 아래 칸의 첫 누름이 먹히지 않았다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// 편집기 틀을 찍어 넣고 날짜를 2026-11-22 로 둔다. `app` 이면 웹 앱처럼 보이게 한다.
fn setup(app: bool) -> String {
    format!(
        r#"(() => {{
  if ({app}) Object.defineProperty(navigator, 'standalone', {{ value: true, configurable: true }});
  const ed = document.querySelector('#editor');
  const li = document.createElement('li');
  li.className = 'ed';
  li.append(ed.content.cloneNode(true));
  (document.querySelector('main ul.log') || document.querySelector('main')).append(li);
  li.querySelector('fieldset').disabled = false;
  const i = li.querySelector('input[name=day]');
  i.value = '2026-11-22';
  window.seen = [];
  for (const t of ['input', 'change']) i.addEventListener(t, () => seen.push(t));
  i.scrollIntoView({{ block: 'center' }});
  return true;
}})()"#
    )
}

const STATE: &str = r#"(() => {
  const i = document.querySelector('li.ed input[name=day]'), c = document.querySelector('.dpk:not(.out)');
  return { value: i.value, open: !!c, title: c ? c.querySelector('.dpkh b').textContent : null,
    on: c ? c.querySelector('[aria-pressed=true]')?.textContent ?? null : null, seen: window.seen, focused: document.activeElement === i,
    motion: [getComputedStyle(i.closest('form.editor')).animationName, c ? getComputedStyle(c.firstElementChild).animationName : null] };
})()"#;

/// 닫히는 중인 달력의 모습. 닫힌 직후에 읽는다.
const CLOSING: &str = r#"(() => {
  const o = document.querySelectorAll('.dpk.out'), c = o[0];
  return { n: o.length, anim: c ? getComputedStyle(c.firstElementChild).animationName : null,
    events: c ? getComputedStyle(c).pointerEvents : null, hidden: c?.getAttribute('aria-hidden') ?? null, role: c?.getAttribute('role') ?? null };
})()"#;

/// 사람처럼 누른다: 누르고 조금 있다가 뗀다. 그 사이 화면이 밀리면 click 이 그 요소에 닿지 않는다.
fn press(p: &mut Page, sel: &str) {
    let (x, y) = p.rect(sel).center();
    p.mouse_move(x, y, 1);
    p.mouse_down();
    p.idle(120);
    p.mouse_up();
}

#[test]
fn web_app_date_picker() {
    let html = Web::start(board()).body("/");
    let mut c = Checks::new("browser_date_cal.rs");
    let mut b = common::browser();
    // 달력이 내려오며 열리고 옅어지며 닫히는 움직임을 보므로 움직임을 켠다
    for (app, view) in [(true, View::new(1280, 900).motion()), (false, View::new(1280, 900).motion())] {
        let html = html.clone();
        let mut p = b.page(view, move |r: &Req| match r.navigation {
            true => Answer::html(&html, ""),
            false => Answer::Abort,
        });
        p.goto("http://engram.test/");
        p.wait_shown("main");
        p.eval(&setup(app));
        p.click("li.ed input[name=day]");
        let mut a = Asserts::default();
        if !app {
            a.eq(p.eval(STATE)["open"].clone(), json!(false), "일반 탭에서는 Engram 달력을 띄우지 않는다");
            a.eq(p.eval(STATE)["focused"].clone(), json!(true), "기본 날짜 칸에 커서가 있다");
            press(&mut p, "li.ed button[data-op=undate]");
            a.eq(p.eval(STATE)["value"].clone(), json!(""), "기본 날짜 칸에 커서가 있어도 날짜 없음은 한 번에 지운다");
            a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
            a.check(&mut c, "일반 탭은 기본 날짜 달력 그대로");
            continue;
        }
        let s = p.eval(STATE);
        a.eq(s["open"].clone(), json!(true), "웹 앱에서 날짜 칸을 누르면 달력이 뜬다");
        a.eq(s["title"].clone(), json!("2026년 11월"), "지금 값의 달을 보인다");
        a.eq(s["on"].clone(), json!("22"), "지금 값의 날을 표시한다");
        a.eq(s["motion"].clone(), json!(["drop", "drop"]), "편집 칸과 달력은 뚝 바뀌지 않고 살짝 내려오며 나타난다");
        p.click(".dpk:not(.out) [data-day=\"2026-11-25\"]");
        let s = p.eval(STATE);
        a.eq(s["value"].clone(), json!("2026-11-25"), "누른 날이 칸에 들어간다");
        a.eq(s["seen"].clone(), json!(["input", "change"]), "input, change 를 보낸다");
        a.eq(s["open"].clone(), json!(false), "고르면 달력이 닫힌다");
        a.eq(s["focused"].clone(), json!(false), "고른 뒤 날짜 칸에 커서를 두지 않는다(아이패드는 기본 달력을 또 띄운다)");
        a.eq(
            p.eval(CLOSING),
            json!({"n": 1, "anim": "lift", "events": "none", "hidden": "true", "role": null}),
            "고른 뒤 달력은 뚝 사라지지 않고 위로 옅어지며 닫힌다(그동안 눌리지 않는다)",
        );
        p.wait_for("!document.querySelector('.dpk')");
        p.click("li.ed input[name=day]");
        p.click(".dpk:not(.out) [data-cal=\"1\"]");
        a.eq(p.eval(STATE)["title"].clone(), json!("2026년 12월"), "다음 달로 넘긴다");
        p.click(".dpk:not(.out) [data-day=\"2026-12-03\"]");
        a.eq(p.eval(STATE)["value"].clone(), json!("2026-12-03"), "넘긴 달의 날도 고른다");
        p.click("li.ed input[name=day]");
        p.press("Escape");
        let s = p.eval(STATE);
        a.eq(s["open"].clone(), json!(false), "Esc 로 닫는다");
        a.eq(s["value"].clone(), json!("2026-12-03"), "닫기만 하면 값은 그대로");
        a.eq(s["focused"].clone(), json!(false), "Esc 로 닫아도 날짜 칸에 커서를 두지 않는다");
        a.eq(p.eval(CLOSING)["anim"].clone(), json!("lift"), "Esc 로 닫아도 부드럽게 사라진다");
        p.wait_for("!document.querySelector('.dpk')");
        p.click("li.ed input[name=day]");
        p.click(".dpk:not(.out) [data-cal=\"x\"]");
        a.eq(p.eval(STATE)["open"].clone(), json!(false), "닫기 단추로 닫는다");
        p.click("li.ed input[name=day]");
        a.eq(p.eval(STATE)["open"].clone(), json!(true), "사라지는 중에 다시 눌러도 새 달력이 뜬다");
        p.press("Escape");
        p.wait_for("!document.querySelector('.dpk')");
        p.eval("document.documentElement.style.setProperty('--t-normal', '0s'); true");
        p.click("li.ed input[name=day]");
        p.press("Escape");
        a.eq(p.eval("document.querySelectorAll('.dpk').length"), json!(0), "전환 시간이 0(움직임 줄이기)이면 바로 빠진다");
        p.eval("document.documentElement.style.removeProperty('--t-normal'); true");
        p.click("li.ed button[data-op=undate]");
        a.eq(p.eval(STATE)["value"].clone(), json!(""), "날짜 없음 단추는 그대로 된다");
        p.eval(
            "window.hit = []; document.addEventListener('click', e => hit.push(e.target.name || e.target.tagName), true); \
             document.querySelector('li.ed input[name=day]').value = '2026-11-22'; true",
        );
        p.click("li.ed input[name=day]");
        // 화면 맨 아래가 아니어야 달력이 닫힐 때 아래 칸이 올라온다
        p.eval("document.querySelector('li.ed input[name=tag_list]').scrollIntoView({ block: 'end' }); true");
        press(&mut p, "li.ed input[name=tag_list]");
        a.eq(p.eval("hit.at(-1)"), json!("tag_list"), "달력이 떠 있어도 달력 아래 칸의 첫 누름이 그 칸에 닿는다");
        a.eq(p.eval(STATE)["open"].clone(), json!(false), "바깥을 누르면 달력이 닫힌다");
        p.wait_for("!document.querySelector('.dpk')");
        p.click("li.ed input[name=day]");
        p.eval("scrollTo(0, document.documentElement.scrollHeight); true");
        press(&mut p, "li.ed button[data-op=undate]");
        let s = p.eval(STATE);
        a.eq(s["value"].clone(), json!(""), "달력이 떠 있고 화면이 맨 아래여도 날짜 없음은 한 번에 지운다");
        a.eq(s["open"].clone(), json!(false), "날짜 없음을 누르면 달력도 닫힌다");
        p.wait_for("!document.querySelector('.dpk')");
        p.click("li.ed input[name=day]");
        p.eval(
            "(() => { const i = document.createElement('input'); i.type = 'date'; i.id = 'other'; \
             document.querySelector('li.ed .when').after(i); i.scrollIntoView({ block: 'center' }); return true; })()",
        );
        press(&mut p, "#other");
        a.eq(
            p.eval("[!!document.querySelector('#other ~ .dpk:not(.out)'), !!document.querySelector('li.ed .when .dpk:not(.out)')]"),
            json!([true, false]),
            "달력이 떠 있을 때 다른 날짜 칸을 누르면 그 칸의 달력이 뜨고 떼어도 닫히지 않는다",
        );
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "웹 앱에서는 Engram 달력으로 날짜를 고른다");
    }
}
