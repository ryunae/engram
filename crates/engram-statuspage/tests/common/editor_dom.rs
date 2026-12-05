//! 보드 편집기 시험이 가짜 DOM 하네스를 돌리는 자리. 화면이 그린 페이지와 시나리오를 하네스
//! (`editor_dom.js`)에 넘기고, Chrome 빈 탭에서 `Runtime.evaluate` 로 돌린다. 입력은 `board3::scene_input`.
//!
//! `LIVE`, `TICK` 은 시나리오가 함께 쓰는 JS 글이다.

use engram_testkit::browser::{Answer, Req, View};
use engram_testkit::{Value, json};

use super::board::Routes;
use super::board3::{editor_routes, scene_input};

const HARNESS: &str = include_str!("editor_dom.js");

/// `Editor.LIVE`: 한 건 페이지의 칸을 열고 고치고 떠나는 도우미.
pub const LIVE: &str = r#"
        const fieldOf = (f, n) => f.querySelector(`[name=${n}]`), cellOf = (f, n) => { const x = fieldOf(f, n); return (x.closest(".dayf") ?? x).previousElementSibling; };
        const openCell = async (f, n) => { await click(cellOf(f, n)); return fieldOf(f, n); };
        const leave = async x => { x.blur(); fire("focusout", x, {relatedTarget: null}); await settle(); };
        const edit = async (f, n, text) => { const x = await openCell(f, n); x.value = text; fire("input", x); await leave(x); };
        const posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);"#;

/// `Editor.TICK`: 태그 페이지의 고르기 칸 도우미.
pub const TICK: &str = r#"
        const f = document.querySelector(".tagform"), posts = () => calls.filter(c => c.url === "/edit").map(c => c.body);
        const tick = v => { const x = f.querySelector(`[name=t][value="${v}"]`); x.checked = !x.checked; fire("input", x); };
        const look = () => click(f.querySelector('[data-tag-go="look"]'));
        answer(c => c.url === "/edit" ? [200, {count: 4, samples: ["글"]}] : [404, {}]);"#;

/// `self.LIVE + scenario`.
pub fn live(s: &str) -> String {
    format!("{LIVE}{s}")
}

/// `self.TICK + scenario`.
pub fn tick(s: &str) -> String {
    format!("{TICK}{s}")
}

/// `self.scene(path, scenario, **data)`. 길은 `Editor.routes()`, 처음 답은 없음(404).
pub fn scene(path: &str, scenario: &str, data: Value) -> Value {
    scene_with(path, editor_routes(), scenario, Value::Null, data)
}

/// `self.scene(path, scenario, routes, boot, **data)`. node 의 종료 코드 0 은 "시나리오가 던지지 않고 페이지 오류가 없다"로 본다.
/// 시나리오마다 Chrome 을 새로 띄운다(node 를 시나리오마다 새로 띄운 것과 같다. 창 전역을 바꾸는 하네스라 탭을 새로 써도 된다).
pub fn scene_with(path: &str, routes: Routes, scenario: &str, boot: Value, data: Value) -> Value {
    let input = scene_input(path, routes, scenario, boot, data);
    let js = format!("(async (STDIN) => {{\n{HARNESS}\n}})({})", json!(input));
    let mut b = super::browser();
    let mut p = b.page(View::new(800, 600), |_: &Req| Answer::Abort);
    let out = p.try_eval(&js).unwrap_or_else(|e| panic!("시나리오가 던졌다: {e}"));
    p.idle(50);
    let errors = p.errors(&[]);
    assert!(errors.is_empty(), "페이지 오류: {errors:?}");
    serde_json::from_str(out.as_str().unwrap_or_else(|| panic!("JSON 글이 아니다: {out}"))).unwrap()
}

/// `assertRegex(x, "^[0-9a-f]{32}$")`.
#[track_caller]
pub fn assert_rid(v: &Value) {
    let s = v.as_str().unwrap_or_else(|| panic!("글이 아니다: {v}"));
    assert!(s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "request_id {s}");
}

/// `d.pop(key)`.
pub fn pop(v: &mut Value, key: &str) -> Value {
    v.as_object_mut().unwrap().shift_remove(key).unwrap_or_else(|| panic!("{key} 없음"))
}
