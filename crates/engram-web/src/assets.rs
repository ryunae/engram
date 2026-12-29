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
