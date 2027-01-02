//! 모듈이 공용 값을 다시 적었는지 본다. 모듈의 시험이 부른다:
//! `assert!(engram_ui::strays(CSS).is_empty())`. 공용 부품이 있어도 모듈이 값을 베끼기 시작하면 다시 갈라지기 때문이다.

use std::collections::HashSet;

use crate::{CSS, TOKENS};

/// 모듈 CSS 에서 공용 규격을 벗어난 줄. 비어 있어야 한다. 한 줄에 `<줄 번호>: <까닭>: <적힌 것>`.
///
/// - 글꼴 파일을 직접 부름(`@font-face`), 글꼴 이름을 직접 적음
/// - `tokens.css` 에 있는 이름을 다시 정함
/// - 색을 값으로 적음(`#…`, `rgb(…)` 따위), 글자 크기와 둥근 모서리와 움직임 시간을 숫자로 적음
/// - 왼쪽에 굵은 테두리(색 구분은 이름 옆 점, [`crate::dot`])
/// - 공용 부품과 똑같은 고르개로 모양을 다시 적음(`button{…}`, `.seg a{…}`)
/// - 화면 폭 구간이 767/768, 1199/1200 이 아님
pub fn strays(css: &str) -> Vec<String> {
    let shared = shared_selectors();
    let tokens: HashSet<&str> = TOKENS.split(['{', ';', '\n']).filter_map(|d| d.trim().split_once(':')?.0.strip_prefix("--")).collect();
    let mut out = Vec::new();
    each_rule(css, &mut |line, at, selector, body| {
        let mut bad = |why: &str, what: &str| out.push(format!("{line}: {why}: {what}"));
        if selector.starts_with("@font-face") {
            return bad("글꼴은 sheet 가 낸다", selector);
        }
        for one in split_top(selector, ',') {
            let one = one.trim();
            if shared.contains(&(at.to_owned(), one.to_owned())) || (at.is_empty() && shared.iter().any(|s| s.1 == one)) {
                bad("공용 부품을 다시 적음", one);
            }
        }
        for (name, value) in split_top(body, ';').iter().filter_map(|d| d.split_once(':')) {
            let (name, value) = (name.trim(), value.trim());
            let what = format!("{name}:{value}");
            if name.strip_prefix("--").is_some_and(|n| tokens.contains(n)) {
                bad("공용 값을 다시 정함", &what);
            }
            if raw_color(value) {
                bad("색은 var(--이름) 로", &what);
            }
            if (name == "font-size" || name == "font") && sized(value) {
                bad("글자 크기는 var(--fs-이름) 로", &what);
            }
            if name == "font-family" && !(value.starts_with("var(") || value == "inherit") {
                bad("글꼴은 var(--font-이름) 로", &what);
            }
            if name.starts_with("border") && name.ends_with("radius") && sized(value) {
                bad("모서리는 var(--r-이름) 로", &what);
            }
            if name.starts_with("border-left")
                && ["2px", "3px", "4px", "5px", "6px", "8px"].iter().any(|w| value.split(' ').any(|v| v == *w))
            {
                bad("왼쪽 굵은 테두리 대신 점", &what);
            }
            if (name.starts_with("transition") || name.starts_with("animation")) && timed(value) {
                bad("시간은 var(--t-이름) 로", &what);
            }
        }
    });
    for (n, line) in css.lines().enumerate() {
        for part in line.split("@media").skip(1) {
            let head = part.split('{').next().unwrap_or("");
            for w in head.split("-width:").skip(1).filter_map(|s| s.split([')', ' ']).next()) {
                if !["767px", "768px", "1199px", "1200px"].contains(&w.trim()) {
                    out.push(format!("{}: 구간은 768 과 1200 뿐: {w}", n + 1));
                }
            }
        }
    }
    out
}

/// 모듈 코드에서 직접 그린 아이콘이 있는 줄. 아이콘은 [`crate::icon`] 과 [`crate::sprite`] 로 쓴다. 비어 있어야 한다.
pub fn strays_in_code(code: &str) -> Vec<String> {
    let found =
        |line: &str| line.contains("<symbol") || line.contains(r#"viewBox="0 0 24 24""#) || line.contains(r#"viewBox=\"0 0 24 24\""#);
    code.lines().enumerate().filter(|(_, l)| found(l)).map(|(n, l)| format!("{}: 직접 그린 아이콘: {}", n + 1, l.trim())).collect()
}

/// 공용 CSS 의 고르개 `(구간, 고르개)`.
fn shared_selectors() -> HashSet<(String, String)> {
    let mut all = HashSet::new();
    each_rule(CSS, &mut |_, at, selector, _| {
        for one in split_top(selector, ',') {
            all.insert((at.to_owned(), one.trim().to_owned()));
        }
    });
    all
}

/// `#1c1c1c`, `rgb(…)` 처럼 값으로 적은 색. `var(--…)` 안의 이름은 아니다.
fn raw_color(value: &str) -> bool {
    let hex = value.split('#').skip(1).any(|s| {
        let n = s.bytes().take_while(u8::is_ascii_hexdigit).count();
        matches!(n, 3 | 4 | 6 | 8) && !s.as_bytes().get(n).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-')
    });
    hex || ["rgb(", "rgba(", "hsl(", "hsla(", "oklch(", "lab(", "lch("].iter().any(|f| value.contains(f))
}

/// 길이를 숫자로 적었나(`12px`, `1rem`). `0` 과 `50%`, 둘레 글자에 견준 `em` 은 아니다.
fn sized(value: &str) -> bool {
    ["px", "rem", "pt"].iter().any(|unit| value.match_indices(unit).any(|(i, _)| value[..i].ends_with(|c: char| c.is_ascii_digit())))
}

/// 시간을 숫자로 적었나(`120ms`, `.2s`).
fn timed(value: &str) -> bool {
    value.split([' ', ',']).any(|v| {
        v.strip_suffix("ms")
            .or_else(|| v.strip_suffix('s'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
    })
}

/// 괄호 밖의 `sep` 로 쪼갠다.
fn split_top(s: &str, sep: char) -> Vec<&str> {
    let (mut out, mut depth, mut from) = (Vec::new(), 0i32, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if c == sep && depth == 0 => {
                out.push(&s[from..i]);
                from = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[from..]);
    out
}

/// 규칙마다 `(줄 번호, 감싼 구간, 고르개, 선언들)`. 설명은 빈칸으로 지우고, `@keyframes` 안은 건너뛴다.
fn each_rule(css: &str, f: &mut dyn FnMut(usize, &str, &str, &str)) {
    let mut text = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        text.push_str(&rest[..i]);
        let end = rest[i..].find("*/").map_or(rest.len(), |n| i + n + 2);
        text.extend(rest[i..end].chars().filter(|c| *c == '\n'));
        rest = &rest[end..];
    }
    text.push_str(rest);
    let mut at: Vec<&str> = Vec::new();
    let mut from = 0;
    let mut i = 0;
    while let Some(n) = text[i..].find(['{', '}', ';']) {
        let here = i + n;
        i = here + 1;
        match text.as_bytes()[here] {
            b'{' => {
                let head = text[from..here].trim();
                let close = || text[i..].find('}').map_or(text.len(), |n| i + n);
                if head.starts_with("@keyframes") {
                    // 안쪽 묶음까지 통째로 넘는다
                    let mut depth = 1;
                    let skip = text[i..].find(|c| {
                        depth += match c {
                            '{' => 1,
                            '}' => -1,
                            _ => 0,
                        };
                        depth == 0
                    });
                    i = skip.map_or(text.len(), |n| i + n + 1);
                } else if head.starts_with('@') && !head.starts_with("@font-face") && !head.starts_with("@view-transition") {
                    at.push(head);
                } else {
                    let end = close();
                    let line = text[..here].matches('\n').count() + 1;
                    f(line, at.last().copied().unwrap_or(""), head, &text[i..end]);
                    i = (end + 1).min(text.len());
                }
            }
            b'}' => {
                at.pop();
            }
            _ => {}
        }
        from = i;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 공용 CSS 가 스스로 지키는지: 다시 적음을 빼면 걸리는 것은 까닭이 있는 몇 줄뿐이다.
    #[test]
    fn shared_css_follows_its_own_rules() {
        let left: Vec<String> = strays(CSS).into_iter().filter(|s| !s.contains("공용 부품을 다시 적음")).collect();
        // 켜고 끄기 단추의 그림자, 아이폰이 화면을 키우지 않게 하는 16px, 불러오는 막대의 느린 깜빡임
        let fine = ["box-shadow:0 1px 2px rgb(0 0 0/.25)", "font-size:16px!important", "sk-in var(--t-normal) .15s", "opacity .15s .25s"];
        assert!(left.iter().all(|s| fine.iter().any(|f| s.contains(f))), "{left:#?}");
    }

    #[test]
    fn catches_copies() {
        for (css, why) in [
            ("@font-face{font-family:X;src:url(x)}", "글꼴은 sheet"),
            (":root{--ctl:40px}", "공용 값을"),
            (".a{color:#1c1c1c}", "색은"),
            (".a{background:rgb(0 0 0/.1)}", "색은"),
            (".a{font-size:17px}", "글자 크기"),
            (".a{font-family:Arial}", "글꼴은 var"),
            (".a{border-radius:6px}", "모서리"),
            (".a{border-left:4px solid var(--warn)}", "점"),
            (".a{transition:color .2s}", "시간"),
            ("button{padding:0}", "다시 적음: button"),
            (".x{margin:0}\n.b,.seg a{padding:0}", "2: 공용 부품을 다시 적음: .seg a"),
            ("@media (max-width:600px){.a{margin:0}}", "구간"),
            ("/* button{} */\n@keyframes k{from{opacity:0}}.a{color:#fff}", "2: 색은"),
        ] {
            let got = strays(css);
            assert!(got.len() == 1 && got[0].contains(why), "{css}: {got:?}");
        }
    }

    #[test]
    fn lets_the_module_lay_out() {
        let fine = ".a{display:grid;gap:var(--sp-2);color:var(--text-2);font-size:var(--fs-s);border-radius:50%;border-left:1px solid var(--line-1)}\n@media (min-width:1200px){.a{grid-template-columns:1fr 2fr}}\n.card .mine{margin:0}\n:root{--c-in:var(--c-project)}";
        assert_eq!(strays(fine), Vec::<String>::new());
        assert_eq!(strays(""), Vec::<String>::new());
    }

    #[test]
    fn catches_hand_drawn_icons() {
        assert_eq!(strays_in_code("let a = 1;\nsvg viewBox=\"0 0 24 24\" {}").len(), 1);
        assert!(strays_in_code(r#"<svg viewBox="0 0 100 4">"#).is_empty());
    }
}
