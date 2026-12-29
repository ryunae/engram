//! 화면 파일(CSS, 스크립트, 글꼴, 아이콘). 실행 파일 안에 넣고 `/assets/<이름>?v=<해시>` 로 준다.
//! 해시가 맞으면 오래 저장해도 되고(immutable), 틀리거나 없으면 매번 묻게 한다(ETag). 빌드 도구 없이 손으로 쓴 파일 그대로다.

use std::collections::HashMap;
use std::sync::LazyLock;

use axum::body::Body;
use axum::extract::{Path, RawQuery};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG, IF_NONE_MATCH};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use sha2::{Digest, Sha256};

pub struct Asset {
    pub bytes: Vec<u8>,
    pub kind: &'static str,
    pub hash: String,
}

const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const WOFF2: &str = "font/woff2";
const SVG: &str = "image/svg+xml";
pub const PNG: &str = "image/png";

/// (이름, 바이트, 종류). 글꼴은 CSS 보다 먼저 둔다(CSS 안의 글꼴 주소에 해시를 붙인다).
const FILES: &[(&str, &[u8], &str)] = &[
    ("fonts/Pretendard-Regular.subset.woff2", include_bytes!("../assets/fonts/Pretendard-Regular.subset.woff2"), WOFF2),
    ("fonts/Pretendard-SemiBold.subset.woff2", include_bytes!("../assets/fonts/Pretendard-SemiBold.subset.woff2"), WOFF2),
    ("fonts/Pretendard-Bold.subset.woff2", include_bytes!("../assets/fonts/Pretendard-Bold.subset.woff2"), WOFF2),
    ("icons.svg", include_bytes!("../assets/icons.svg"), SVG),
    // 홈 화면 앱 아이콘(`app`). 옛 화면 앱(어두운 바탕)과 헷갈리지 않게 호박색 바탕이다
    ("icons/icon-32.png", include_bytes!("../assets/icons/icon-32.png"), PNG),
    ("icons/icon-192.png", include_bytes!("../assets/icons/icon-192.png"), PNG),
    ("icons/icon-512.png", include_bytes!("../assets/icons/icon-512.png"), PNG),
    ("icons/icon-maskable-512.png", include_bytes!("../assets/icons/icon-maskable-512.png"), PNG),
    ("icons/apple-touch-icon.png", include_bytes!("../assets/icons/apple-touch-icon.png"), PNG),
    ("htmx.min.js", include_bytes!("../assets/vendor/htmx.min.js"), JS),
    ("web.js", include_bytes!("../assets/web.js"), JS),
    // 본문 칸의 그림과 파일 넣기. 올리는 칸이 있는 쪽만 읽는다
    ("up.js", include_bytes!("../assets/up.js"), JS),
    ("tokens.css", include_bytes!("../assets/tokens.css"), CSS),
    ("parts.css", include_bytes!("../assets/parts.css"), CSS),
];

fn short_hash(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

pub static ASSETS: LazyLock<HashMap<&'static str, Asset>> = LazyLock::new(|| {
    let mut out: HashMap<&'static str, Asset> = HashMap::new();
    for (name, bytes, kind) in FILES {
        let mut bytes = bytes.to_vec();
        if *kind == CSS {
            // CSS 가 가리키는 다른 파일(글꼴) 주소에 그 파일의 해시를 붙인다
            let mut text = String::from_utf8(bytes).expect("CSS 는 UTF-8");
            for (other, a) in &out {
                text = text.replace(&format!("\"/assets/{other}\""), &format!("\"/assets/{other}?v={}\"", a.hash));
            }
            bytes = text.into_bytes();
        }
        let hash = short_hash(&bytes);
        out.insert(name, Asset { bytes, kind, hash });
    }
    out
});

/// 페이지가 쓰는 주소. 없는 이름이면 시험에서 잡히게 멈춘다.
pub fn url(name: &str) -> String {
    let a = ASSETS.get(name).unwrap_or_else(|| panic!("assets 에 {name} 이 없음"));
    format!("/assets/{name}?v={}", a.hash)
}

pub async fn serve(Path(name): Path<String>, RawQuery(q): RawQuery, headers: HeaderMap) -> Response {
    let Some(a) = ASSETS.get(name.as_str()) else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header(CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(Body::from("not_found\n"))
            .unwrap();
    };
    let etag = format!("\"{}\"", a.hash);
    let fresh = q.as_deref() == Some(&format!("v={}", a.hash));
    let cache = if fresh { "public, max-age=31536000, immutable" } else { "no-cache" };
    let mut b = Response::builder().header(ETAG, &etag).header(CACHE_CONTROL, cache);
    if headers.get(IF_NONE_MATCH).is_some_and(|v| v.as_bytes() == etag.as_bytes()) {
        return b.status(StatusCode::NOT_MODIFIED).body(Body::empty()).unwrap();
    }
    b = b.header(CONTENT_TYPE, HeaderValue::from_static(a.kind));
    b.status(StatusCode::OK).body(Body::from(a.bytes.clone())).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_points_at_hashed_fonts_and_uses_only_two_breakpoints() {
        for name in ["tokens.css", "parts.css"] {
            let css = String::from_utf8(ASSETS[name].bytes.clone()).unwrap();
            for (i, part) in css.split("@media").enumerate().skip(1) {
                let cond = part.split('{').next().unwrap().trim();
                assert!(
                    [
                        "(min-width: 768px)",
                        "(min-width: 1200px)",
                        // 경계가 아니라 마우스 있는 기기만(목록 넓게의 줄 단추는 올릴 때만 보인다)
                        "(min-width: 1200px) and (hover: hover)",
                        "(prefers-reduced-motion: reduce)",
                        "(prefers-reduced-motion: no-preference)"
                    ]
                    .contains(&cond),
                    "{name} 의 {i} 번째 @media 조건 {cond} (모바일 우선, 768·1200 만)"
                );
            }
            assert!(!css.contains("data:"), "{name}: CSS data URI 금지");
            assert!(!css.contains("max-width: 767") && !css.contains("max-width:767"), "{name}: max-width 구간 대신 모바일 우선");
        }
        let tokens = String::from_utf8(ASSETS["tokens.css"].bytes.clone()).unwrap();
        for f in ["Pretendard-Regular.subset.woff2", "Pretendard-Bold.subset.woff2"] {
            let want = format!("/assets/fonts/{f}?v={}", ASSETS[format!("fonts/{f}").as_str()].hash);
            assert!(tokens.contains(&want), "{want}");
        }
    }

    /// CSS 를 (선택자, 속성, 값) 으로 편다. 주석은 뺀다. @media 안의 선언도 같은 모양으로 나온다
    fn decls(css: &str) -> Vec<(String, String, String)> {
        let mut text = String::with_capacity(css.len());
        let mut rest = css;
        while let Some(i) = rest.find("/*") {
            text.push_str(&rest[..i]);
            rest = rest[i..].find("*/").map_or("", |j| &rest[i + j + 2..]);
        }
        text.push_str(rest);
        let (mut out, mut sel, mut seg) = (Vec::new(), String::new(), String::new());
        for c in text.chars() {
            match c {
                '{' => sel = std::mem::take(&mut seg).trim().to_owned(),
                ';' | '}' => {
                    if let Some((p, v)) = seg.split_once(':') {
                        out.push((sel.clone(), p.trim().to_owned(), v.trim().to_owned()));
                    }
                    seg.clear();
                }
                _ => seg.push(c),
            }
        }
        out
    }

    /// 값 안의 px 수(앞이 글자나 - 로 이어진 이름이면 수가 아니다)
    fn px_numbers(v: &str) -> Vec<String> {
        let b = v.as_bytes();
        let mut out = Vec::new();
        for (i, _) in v.match_indices("px") {
            let mut j = i;
            while j > 0 && (b[j - 1].is_ascii_digit() || b[j - 1] == b'.') {
                j -= 1;
            }
            let named = j > 0 && (b[j - 1].is_ascii_alphabetic() || b[j - 1] == b'_' || (b[j - 1] == b'-' && j > 1 && b[j - 2] == b'-'));
            if j < i && !named {
                out.push(v[j..i].to_owned());
            }
        }
        out
    }

    fn text(name: &str) -> String {
        String::from_utf8(ASSETS[name].bytes.clone()).unwrap()
    }

    /// 간격은 눈금 하나(DESIGN_SPEC.md 2장, IBM Carbon spacing scale). padding, margin, gap 에는 px 를 바로 적지 않고
    /// --sp-* 와 누름 칸 예외(--touch-pad, --ico)만 쓴다. calc 안의 선 굵기 1px 와 env() 의 0px 만 된다.
    /// 글 안 들여쓰기(목록 기호 자리)는 글자 크기를 따라가야 해서 em 으로 적는다
    #[test]
    fn css_spacing_uses_one_scale() {
        let tokens = text("tokens.css");
        let scale = [
            ("--sp-05", 2),
            ("--sp-1", 4),
            ("--sp-2", 8),
            ("--sp-3", 12),
            ("--sp-4", 16),
            ("--sp-5", 24),
            ("--sp-6", 32),
            ("--sp-7", 40),
            ("--sp-8", 48),
        ];
        let defined: Vec<_> = decls(&tokens).into_iter().filter(|(_, p, _)| p.starts_with("--sp-")).collect();
        assert_eq!(defined.len(), scale.len(), "간격 토큰은 눈금 {} 개만: {defined:?}", scale.len());
        for (name, px) in scale {
            assert!(defined.iter().any(|(_, p, v)| p == name && *v == format!("{px}px")), "{name}: {px}px");
        }
        let spacing = |p: &str| {
            ["padding", "margin", "gap", "row-gap", "column-gap"]
                .iter()
                .any(|k| p == *k || p.strip_prefix(k).is_some_and(|r| r.starts_with('-')))
        };
        let mut bad = Vec::new();
        for name in ["tokens.css", "parts.css"] {
            for (sel, p, v) in decls(&text(name)) {
                if !spacing(&p) {
                    continue;
                }
                for n in px_numbers(&v) {
                    let ok = n.parse::<f32>() == Ok(0.0) || (n == "1" && v.contains("calc("));
                    if !ok {
                        bad.push(format!("{name}: {sel} {{ {p}: {v} }}"));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "간격 눈금 밖의 값(--sp-* 로 적을 것):\n{}", bad.join("\n"));
    }

    /// 모서리는 50% 나 var(--r-*) 만(프로젝트 규칙). 굵기는 --w-* 셋만. 글자 크기는 --fs-* 만 쓰고,
    /// 아래 목록은 알고 남긴 것이다(DESIGN_SPEC.md 3장 「남은 어긋남」). 목록 밖에 새로 생기면 실패한다
    #[test]
    fn css_radius_weight_and_type_use_tokens() {
        let known_type = [
            (".seat .code-big", "font"),
            (".map .ch", "font"),
            (".map .nm", "font"),
            (".map .ct", "font"),
            (".map .ch", "font-size"),
            (".map .nm", "font-size"),
            (".map .ct", "font-size"),
            (".shd h1", "font"),
            (".slot", "font-size"),
        ];
        let tokens = text("tokens.css");
        for (name, px) in [("--r-xs", 4), ("--r-s", 8), ("--r-m", 12), ("--r-pill", 999)] {
            assert!(tokens.contains(&format!("{name}: {px}px;")), "{name}: {px}px");
        }
        let mut bad = Vec::new();
        for (sel, p, v) in decls(&text("parts.css")) {
            if p.ends_with("radius") {
                let ok = v
                    .split_whitespace()
                    .all(|w| w == "0" || w == "50%" || w == "inherit" || (w.starts_with("var(--r-") && w.ends_with(')')));
                if !ok {
                    bad.push(format!("모서리 {sel} {{ {p}: {v} }}"));
                }
            }
            if (p == "font-weight" && v.chars().next().is_some_and(|c| c.is_ascii_digit()))
                || (p == "font" && v.split_whitespace().next().is_some_and(|w| w.chars().all(|c| c.is_ascii_digit())))
            {
                bad.push(format!("굵기 {sel} {{ {p}: {v} }}"));
            }
            if p == "font-size" || p == "font" {
                let size = if p == "font" {
                    v.split_whitespace().find(|w| w.starts_with(|c: char| c.is_ascii_digit())).unwrap_or("")
                } else {
                    v.as_str()
                };
                let raw = size.contains("px") || size.contains("rem");
                if raw && !known_type.iter().any(|(s, q)| sel == *s && p == *q) {
                    bad.push(format!("글자 {sel} {{ {p}: {v} }}"));
                }
            }
        }
        assert!(bad.is_empty(), "토큰 밖의 값:\n{}", bad.join("\n"));
    }

    /// 컨트롤 테두리(--edge)는 바탕, 올린 칸, 칸 안과 3:1 이상(WCAG 1.4.11, DESIGN_SPEC.md 6장).
    /// 입력 칸, 글 칸, 요일 고르기의 테두리는 --edge 만 쓴다. 구분선(--line)은 옅게 두어 이 기준 밖이다
    #[test]
    fn css_control_edge_contrast() {
        let tokens = text("tokens.css");
        let pair = |name: &str| -> [[f64; 3]; 2] {
            let (_, _, v) = decls(&tokens).into_iter().find(|(_, p, _)| p == name).unwrap_or_else(|| panic!("{name} 없음"));
            let inner = v.strip_prefix("light-dark(").and_then(|r| r.strip_suffix(')')).unwrap_or_else(|| panic!("{name}: {v}"));
            let rgb = |h: &str| {
                let h = h.trim().trim_start_matches('#');
                [0, 2, 4].map(|i| f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap()) / 255.0)
            };
            let (l, d) = inner.split_once(',').unwrap();
            [rgb(l), rgb(d)]
        };
        let lum = |c: [f64; 3]| {
            let f = |x: f64| if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
        };
        let ratio = |a: [f64; 3], b: [f64; 3]| {
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        };
        let edge = pair("--edge");
        for back in ["--bg", "--sur", "--inp"] {
            let b = pair(back);
            for (mode, i) in [("밝은", 0), ("어두운", 1)] {
                let r = ratio(edge[i], b[i]);
                assert!(r >= 3.0, "{mode} 모드 --edge / {back} = {r:.2} (3:1 아래)");
            }
        }
        let controls = [".cap .in, .seat .in, .fld .in, .addl .in", ".fld .area", ".dpk .ds", ".dpk label + label"];
        let all = decls(&text("parts.css"));
        for sel in controls {
            let got: Vec<_> = all.iter().filter(|(s, p, _)| s == sel && (p == "border" || p == "box-shadow")).collect();
            assert!(!got.is_empty(), "{sel} 의 테두리가 없음");
            for (_, p, v) in got {
                assert!(v.contains("var(--edge)") && !v.contains("var(--line)"), "{sel} {{ {p}: {v} }} 는 --edge 로");
            }
        }
    }

    #[test]
    fn script_is_plain_and_small() {
        let js = String::from_utf8(ASSETS["web.js"].bytes.clone()).unwrap();
        assert!(!js.contains("eval(") && !js.contains("new Function") && !js.contains("innerHTML"));
        // 바이트로 센다(한글 주석은 글자마다 3바이트). 화면 31 의 서버에 닿지 않을 때 알림 줄과 친 글 지키기,
        // 넓은 화면 세 칸의 자리 지키기와 곁 새로 받기, 움직임(쪽 사이 전환 이름표, 할 일 끝내기, 다시 읽기 때 줄 옮김),
        // 알림 뒤 주소에 보기 칸 남기기(일정 화면), 넓은 화면 회계 내역 추가 펼치기까지
        assert!(js.len() < 16500, "{}", js.len());
        let up = String::from_utf8(ASSETS["up.js"].bytes.clone()).unwrap();
        assert!(!up.contains("eval(") && !up.contains("new Function") && !up.contains("innerHTML"));
        assert!(up.len() < 8000, "{}", up.len());
    }
}
