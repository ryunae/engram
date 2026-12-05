//! 새로 고침 스크립트를 하네스 JS 로 돌리는 세 시험(`markdown_test_task_box_keeps_refresh`,
//! `views_test_refresh_waits_for_typing_not_focus`, `refresh_slows_down_on_an_untouched_screen`). Chrome 의 빈 페이지에서 돌린다.
//!
//! 하네스 글(`BOX_HARNESS`, `REFRESH_HARNESS`)은 `common/board.rs` 에 있고, `in_chrome` 이 껍데기만 바꾼다.
//! 입력은 Rust 화면이 그린 페이지의 스크립트다(`box_script`, `refresh_script`). "던지지 않고 페이지 오류가 없다"를 통과로 본다.

mod common;

use common::board::{BOX_HARNESS, IDLE_HARNESS, REFRESH_HARNESS, box_script, refresh_script};
use engram_testkit::browser::{Answer, Req, View};
use engram_testkit::{Checks, Value, json};

/// node 하네스를 Chrome 빈 페이지에서 도는 글로 바꾼다. 바꾸는 것은 껍데기 셋뿐이고 판정 논리는 그대로다.
/// - 입력: `require("fs").readFileSync(0, "utf8")` → 스크립트 글 값.
/// - 흉내: `globalThis.X =` → 함수 안 `var X =`. Chrome 의 `document`, `location` 은 덮어쓸 수 없고 `location` 에 쓰면 이동한다.
///   스크립트는 함수 안 직접 `eval` 로 돌아 이 이름들을 먼저 본다.
/// - 출력: 마지막 `(async () => {...})()` 의 `console.log(x)` → 그 약속이 `x` 로 풀린다.
fn in_chrome(harness: &str, src: &str) -> String {
    let swaps = [
        (r#"require("fs").readFileSync(0, "utf8")"#.to_owned(), json!(src).to_string()),
        ("globalThis.".into(), "var ".into()),
        ("\n(async () => {".into(), "\nreturn (async () => {".into()),
        ("console.log(".into(), "return (".into()),
    ];
    let mut body = harness.to_owned();
    for (from, to) in swaps {
        assert!(body.contains(&from), "하네스에 {from:?} 이 없다");
        body = body.replace(&from, &to);
    }
    format!("(async () => {{{body}}})()")
}

/// 빈 페이지에서 돌려 `(돌려준 값, 페이지 오류)`.
fn run(harness: &str, src: &str) -> (Value, Vec<String>) {
    let mut b = common::browser();
    let mut p = b.page(View::new(800, 600), |_: &Req| Answer::Abort);
    let out = p.eval(&in_chrome(harness, src));
    p.idle(100);
    (out, p.errors(&[]))
}

#[test]
fn markdown_test_task_box_keeps_refresh() {
    let (out, errors) = run(BOX_HARNESS, &box_script());
    let mut c = Checks::new("browser_board.rs(task_box)");
    c.check_d("노트에 체크 상자가 있어도 1분 새로 고침이 한 번 돈다", out == "1" && errors.is_empty(), format!("{out} {errors:?}"));
}

#[test]
fn views_test_refresh_waits_for_typing_not_focus() {
    let (out, errors) = run(REFRESH_HARNESS, &refresh_script());
    let got: Value = serde_json::from_str(out.as_str().unwrap_or("null")).unwrap();
    let want = json!({"typed": 0, "just_emptied": 0, "emptied": 1, "hidden": 0, "selected": 0, "touched": 0, "touch_over": 1, "scrolled": 0,
                      "unfocused_text": 0});
    let mut c = Checks::new("browser_board.rs(refresh)");
    c.check_d("새로 고침은 포커스가 아니라 입력을 기다린다", got == want && errors.is_empty(), format!("{got} {errors:?}"));
}

/// 5분 넘게 아무도 건드리지 않은 화면은 5분에 한 번만 다시 받는다. 다시 건드리거나 가려졌다 보이면 곧바로 한 번 받고 1분 간격으로 돌아온다.
#[test]
fn refresh_slows_down_on_an_untouched_screen() {
    let (out, errors) = run(IDLE_HARNESS, &refresh_script());
    let got: Value = serde_json::from_str(out.as_str().unwrap_or("null")).unwrap();
    let want = json!({"fresh": 4, "idle": 2, "quiet": 0, "wake": [[5100], 1], "back": 3, "hidden": 0, "shown": [[1000], 1]});
    let mut c = Checks::new("browser_board.rs(idle)");
    c.check_d("건드리지 않는 화면은 새로 고침이 느려진다", got == want && errors.is_empty(), format!("{got} {errors:?}"));
}
