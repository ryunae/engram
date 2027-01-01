//! 목록 + 자세히(2026-12-15). 1800px 이상의 할 일·인박스는 줄을 누르면 목록 옆 나머지 폭에 고치는 칸이 선다.
//! 2560px 와 3440px 는 목록 오른쪽부터 화면 끝까지(3440px 에서도 목록과 겹치지 않는다), 1440px 는 오른쪽 380px 패널, 390px 폰은 줄 아래다. 세 폭 모두 가로 넘침이 없다.

mod common;

use common::board::*;
use common::board3::{edit_projects, edit_task};
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const SEEN: &str = r#"(() => { const ed = document.querySelector('li.ed:not(.out)'), r = ed?.getBoundingClientRect(), row = document.querySelector('main ul.log>li[data-id]').getBoundingClientRect(),
  hint = getComputedStyle(document.querySelector('main'), '::after');
  return {over: document.documentElement.scrollWidth - innerWidth, fixed: ed ? getComputedStyle(ed).position === 'fixed' : null, width: r?.width ?? null,
    gap: r ? innerWidth - r.right : null, clear: r ? r.left >= row.right - 1 : null, below: r ? r.top >= row.bottom - 1 : null,
    form: ed?.querySelector('form.editor').getBoundingClientRect().width ?? null, list: row.width, rowRight: row.right,
    hint: hint.content !== 'none' && hint.position === 'fixed' ? parseFloat(hint.left) : null}; })()"#;

#[test]
fn tasks_and_inbox_edit_beside_the_list_on_very_wide_screens() {
    let w = Web::start(board());
    let mut c = Checks::new("browser_list_detail.rs");
    let mut b = common::browser();
    for path in ["/tasks", "/inbox"] {
        let html = w.body(path);
        for (width, phone) in [(3440u32, false), (2560, false), (1440, false), (390, true)] {
            let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
            let mut p = b.page(view, |r: &Req| match r.pathname() {
                _ if r.navigation => Answer::html(&html, ""),
                "/edit" if r.method != "POST" => {
                    Answer::json(200, &json!({"task": edit_task(), "projects": edit_projects(), "area_box": ""}))
                }
                _ => Answer::Abort,
            });
            p.goto(&format!("http://engram.test{path}"));
            p.wait_shown("main ul.log>li[data-id]");
            let mut a = Asserts::default();
            let idle = p.eval(SEEN);
            a.eq(idle["over"].clone(), json!(0), format!("가로 넘침 없음 {idle}"));
            a.eq(idle["hint"].is_null(), width < 1800, format!("고른 줄이 없으면 아주 넓은 화면에만 안내 칸 {idle}"));
            if width >= 1800 {
                a.ok(
                    idle["hint"].as_f64().zip(idle["rowRight"].as_f64()).is_some_and(|(h, r)| h >= r - 1.0),
                    format!("안내 칸이 목록과 안 겹침 {idle}"),
                );
                a.eq(
                    p.eval("getComputedStyle(document.querySelector('main'), '::after').pointerEvents"),
                    json!("none"),
                    "안내 칸은 누르기를 가로채지 않는다",
                );
            }
            p.eval("document.querySelector('main ul.log>li[data-id]').click()");
            p.wait_for("document.querySelector('li.ed:not(.out) fieldset:not([disabled])') !== null");
            p.wait_animations();
            let got = p.eval(SEEN);
            a.eq((got["over"].clone(), got["hint"].clone()), (json!(0), json!(null)), format!("열어도 넘침 없고 안내 칸은 빠짐 {got}"));
            if phone {
                a.eq((got["fixed"].clone(), got["below"].clone()), (json!(false), json!(true)), format!("폰은 줄 아래 {got}"));
            } else {
                a.eq(
                    (got["fixed"].clone(), got["clear"].clone(), got["gap"].clone()),
                    (json!(true), json!(true), json!(0)),
                    format!("목록 옆, 화면 끝까지 {got}"),
                );
                if width >= 1800 {
                    a.ok(got["width"].as_f64().is_some_and(|x| x > f64::from(width) * 0.5), format!("나머지 폭을 다 쓴다 {got}"));
                    a.ok(got["form"].as_f64().is_some_and(|x| x <= 680.0), format!("고치는 칸은 읽는 폭 {got}"));
                    a.ok(got["list"].as_f64().is_some_and(|x| x <= 776.0), format!("목록 폭(줄은 바탕색 자리로 양쪽 8px 넓다) {got}"));
                } else {
                    a.eq(got["width"].clone(), json!(380), format!("오른쪽 380px 패널 {got}"));
                }
            }
            a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "스크립트 오류 없음");
            drop(p);
            a.check(&mut c, format!("{path} {width}px"));
        }
    }
}
