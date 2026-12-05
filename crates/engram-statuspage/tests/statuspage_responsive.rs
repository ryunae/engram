//! 화면 CSS 의 넓은 화면 격자와 휴대폰 폭 범위.
//!
//! 여러 폭의 Chrome 으로 재는 시험은 `browser_responsive.rs` 에 있다.

mod common;

use common::Calls;
use engram_testkit::json;

#[test]
fn test_desktop_grid_and_phone_width_scope() {
    let css = Calls::new().ok("pages.const", json!(["CSS"]));
    let (wide, phone) = css.as_str().unwrap().split_once("@media (max-width:767px){").unwrap();
    assert!(wide.contains(".grid.daily{display:grid;grid-template-columns:3fr 2fr}"));
    assert!(!wide.contains("40rem"));
    assert_eq!(phone.matches("40rem").count(), 2);
    assert!(phone.contains(".grid.daily{grid-template-columns:1fr}"));
}
