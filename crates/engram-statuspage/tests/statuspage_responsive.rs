//! 화면 CSS 의 넓은 화면 격자와 휴대폰 폭 범위.
//!
//! 여러 폭의 Chrome 으로 재는 시험은 `browser_responsive.rs` 에 있다.

mod common;

use common::{Calls, split_own};
use engram_testkit::json;

#[test]
fn test_desktop_grid_and_phone_width_scope() {
    let css = Calls::new().ok("pages.const", json!(["CSS"]));
    let (wide, phone) = split_own(css.as_str().unwrap(), "@media (max-width:767px){");
    assert!(wide.contains(".grid.daily{display:grid;grid-template-columns:3fr 2fr}"));
    assert!(!wide.contains("40rem"));
    assert_eq!(phone.matches("40rem").count(), 2);
    assert!(phone.contains(".grid.daily{grid-template-columns:1fr}"));
}

/// 봇 화면 접기(12/18): 「나머지 N줄」·「그 밖 N」 접기는 폰만이 아니라 모든 폭이다. 규칙이 어떤 @media 안에도 없어야 한다.
#[test]
fn test_bots_fold_on_every_width() {
    let css = Calls::new().ok("pages.const", json!(["CSS"]));
    let css = css.as_str().unwrap();
    for rule in [
        "details.bot:not(:has(details.moresw[open])) :is(li.f-old,h3.old){display:none!important}",
        ".card:has(>details.moresw:not([open])) li.wrow:not(:has(>.state.decision)){display:none}",
    ] {
        let at = css.find(rule).unwrap_or_else(|| panic!("{rule}"));
        let depth = css[..at].matches('{').count() - css[..at].matches('}').count();
        assert_eq!(depth, 0, "{rule} 은 @media 밖이다");
    }
    assert!(!css.contains("details.moresw{display:none}"), "넓은 화면에서도 스위치가 보인다");
}
