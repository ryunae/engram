//! 공용 화면 부품. 엔그램 옛 화면과 따로 도는 모듈이 같은 글꼴, 아이콘, 색, 크기, 단추, 입력 칸, 목록 줄을 쓰게 하는 한 곳이다.
//!
//! 정본은 셋이다: 값은 `engram/static/tokens.css`, 모양은 `assets/ui.css`, 아이콘은 `engram/static/icons.svg`. 여기를 고치면 쓰는 화면이 모두 바뀐다.
//! 모듈은 값을 베끼지 않는다. [`sheet`] 로 CSS 한 장을 만들고, 자기 CSS 에는 배치와 자기에게만 있는 모양만 적고, [`strays`] 를 시험에서 불러 지킨다.
//!
//! 모듈의 화면 틀:
//! ```
//! use engram_ui as ui;
//! let tabs = ui::tabs("회계 메뉴", "/", &[("/", "내역", 0), ("/review", "검토", 3)]);
//! let body = format!(
//!     r#"<body class="mod">{}<main id="main">{}{tabs}</main></body>"#,
//!     ui::sprite(&["chevron-right", "external-link"]),
//!     ui::head("회계", Some("https://engram.example")),
//! );
//! assert!(body.contains("Engram") && body.contains(r#"aria-current="page""#));
//! ```
//!
//! 그리는 함수는 HTML 글을 돌려준다(maud 는 `PreEscaped` 로 감싼다). 이름, 글, 주소는 여기서 이스케이프하고, `side`·`body`·`act`·`attrs` 처럼
//! 「이미 그린 조각」이라고 적은 것만 그대로 넣는다. 스크립트가 필요한 부품은 없다.

mod parts;
mod stray;

pub use parts::*;
pub use stray::{strays, strays_in_code};

/// 색, 글자, 간격, 크기, 시간 값과 글꼴 줄.
pub const TOKENS: &str = include_str!("../../../engram/static/tokens.css");
/// 공용 부품의 모양.
pub const CSS: &str = include_str!("../assets/ui.css");
/// 아이콘 모두(Lucide, `engram/static/LICENSE-lucide.txt`). 모듈은 쓰는 것만 [`sprite`] 로 고른다.
pub const ICON_SPRITE: &str = include_str!("../../../engram/static/icons.svg");

/// 글꼴 파일(Pretendard, OFL, `engram/static/LICENSE-pretendard.txt`). `(이름, 바이트)`. 모듈은 둘 다 [`sheet`] 에 준 길 아래에 이 이름으로 낸다.
/// ks 는 자주 쓰는 글자, ext 는 그 밖의 한글이다. 둘째가 없으면 드문 글자만 다른 글꼴로 보인다.
pub const FONTS: [(&str, &[u8]); 2] = [
    ("pretendard-ks.woff2", include_bytes!("../../../engram/static/pretendard-ks.woff2")),
    ("pretendard-ext.woff2", include_bytes!("../../../engram/static/pretendard-ext.woff2")),
];
pub const FONT_TYPE: &str = "font/woff2";

/// 화면을 옮기다 움직임이 끊기면(창 크기가 바뀌거나 다른 곳을 또 누르면) 크롬이 콘솔에 남기는 오류를 지우는 한 줄. 이동에는 영향이 없어 넣지 않아도 된다.
/// `<head>` 안에 미루지 않는 스크립트로 둔다(`defer` 면 늦다).
pub const MOVE_JS: &str = r#"for(const t of["pageswap","pagereveal"])addEventListener(t,e=>{for(const k of["ready","finished","updateCallbackDone"])e.viewTransition?.[k].catch(()=>{})})"#;

/// 규칙마다 한 줄로 적은 CSS 에서 줄바꿈과 `}` 뒤 빈칸을 뗀다.
pub fn minify(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut before = '\0';
    for c in css.chars() {
        if !(c == '\n' || (c == ' ' && before == '}')) {
            out.push(c);
        }
        before = c;
    }
    out
}

/// 모듈이 내보낼 CSS 한 장: 값, 공용 부품, 그 모듈의 것(`own`) 차례. `fonts` 는 글꼴을 내는 길(`/a` 처럼, 끝 `/` 없이)이다.
pub fn sheet(fonts: &str, own: &str) -> String {
    // 명조는 엔그램의 원고 화면만 쓴다
    let tokens: String =
        TOKENS.lines().filter(|l| !(l.starts_with("@font-face") && l.contains("Nanum Myeongjo"))).map(|l| format!("{l}\n")).collect();
    minify(&tokens.replace("url(/pretendard-", &format!("url({fonts}/pretendard-"))) + &minify(CSS) + &minify(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 글꼴 줄은 둘이고, 둘 다 모듈이 준 길을 가리킨다.
    #[test]
    fn sheet_points_fonts_at_the_module() {
        let css = sheet("/a", ".mine{color:var(--text-2)}");
        assert_eq!(css.matches("@font-face").count(), FONTS.len());
        for (name, bytes) in FONTS {
            assert!(css.contains(&format!("url(/a/{name})")), "{name}");
            assert!(bytes.starts_with(b"wOF2"), "{name}");
        }
        assert!(!css.contains("url(/pretendard") && !css.contains("nanum"));
        assert!(css.find("--text-2:").unwrap() < css.find(".grp>summary").unwrap());
        assert!(css.ends_with(".mine{color:var(--text-2)}"));
    }

    /// 공용 CSS 가 부르는 값은 모두 tokens.css 나 그 안에 있다.
    #[test]
    fn every_token_exists() {
        for name in CSS.split("var(--").skip(1).filter_map(|s| s.split([',', ')']).next()) {
            let set = format!("--{name}:");
            assert!(name == "c" || name == "arr" || TOKENS.contains(&set) || CSS.contains(&set), "--{name}");
        }
    }

    /// 규칙마다 한 줄이고, 구간의 경계는 767/768, 1199/1200 뿐이다.
    #[test]
    fn one_rule_per_line_and_two_breaks() {
        for (n, line) in CSS.lines().enumerate() {
            assert!(line.chars().count() <= 1000 && !line.contains("} "), "ui.css {}번째 줄", n + 1);
        }
        for w in CSS.split("-width:").skip(1).filter_map(|s| s.split_once("px)").map(|x| x.0)).filter(|s| s.len() < 6) {
            assert!(["767", "768", "1199", "1200"].contains(&w), "{w}px");
        }
    }
}
