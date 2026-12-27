//! 홈 화면 앱. 새 화면을 폰, 아이패드, 맥의 홈 화면(웹앱)에 옛 화면 앱과 나란히 둘 수 있게 manifest 와 아이콘을 낸다.
//! 이름(`words::APP_HOME`)과 아이콘(호박색 바탕)은 옛 화면 앱(Engram, 어두운 바탕)과 다르다. 새 화면은 주소(serve 문 포트)가
//! 옛 화면과 달라서 브라우저도 다른 앱으로 둔다.
//!
//! `/sw.js` 는 옛 화면이 남긴 오프라인 저장(service worker)을 지우는 글이다. 새 화면은 저장을 쓰지 않는다. 기본 주소(443)를
//! 새 화면으로 돌리면 그 주소에 옛 화면이 등록한 저장이 남아 옛 아이콘과 옛 화면 사본을 계속 낸다. 브라우저는 저장이 등록된
//! 주소의 `/sw.js` 를 다시 받아 보는데, 그때 이 글을 받아 저장 상자를 비우고 스스로 등록을 푼다. 기본 주소를 옛 화면으로
//! 되돌리면 옛 화면이 제 `/sw.js` 를 다시 등록한다.

use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::Response;
use engram_core::json::{self, Value};

use crate::assets;
use crate::words;

pub const MANIFEST: &str = "/manifest.webmanifest";
/// 홈 화면에 둔 앱이 여는 곳.
pub const START: &str = "/now";
/// 맨 위 막대 색. 바탕색(`tokens.css` 의 `--bg`)과 같다.
pub const THEME_LIGHT: &str = "#ffffff";
pub const THEME_DARK: &str = "#121212";

/// 옛 화면이 등록한 저장을 지우는 글(위 설명). 가져오기를 가로채지 않는다.
pub const SW_CLEAR: &str = "// 엔그램 새 화면은 오프라인 저장을 쓰지 않는다. 이 주소에 옛 화면이 남긴 저장 상자를 비우고 등록을 푼다.\n\
self.addEventListener(\"install\",()=>self.skipWaiting());\n\
self.addEventListener(\"activate\",e=>e.waitUntil((async()=>{for(const k of await caches.keys())await caches.delete(k);\
await self.registration.unregister();for(const c of await self.clients.matchAll({type:\"window\"}))c.navigate(c.url)})()));\n";

/// manifest 글. 아이콘 주소에 해시가 붙어 아이콘을 바꾸면 홈 화면 앱도 다시 받는다.
pub fn manifest() -> String {
    let icon = |name: &str, sizes: &str, purpose: &str| {
        Value::dict([
            ("src", Value::str(assets::url(name))),
            ("sizes", Value::str(sizes)),
            ("type", Value::str(assets::PNG)),
            ("purpose", Value::str(purpose)),
        ])
    };
    let v = Value::dict([
        ("id", Value::str("/")),
        ("name", Value::str(words::APP_HOME_NAME)),
        ("short_name", Value::str(words::APP_HOME)),
        ("lang", Value::str(words::LANG)),
        ("start_url", Value::str(START)),
        ("scope", Value::str("/")),
        ("display", Value::str("standalone")),
        ("background_color", Value::str(THEME_LIGHT)),
        ("theme_color", Value::str(THEME_LIGHT)),
        (
            "icons",
            Value::List(vec![
                icon("icons/icon-192.png", "192x192", "any"),
                icon("icons/icon-512.png", "512x512", "any"),
                icon("icons/icon-maskable-512.png", "512x512", "maskable"),
            ]),
        ),
    ]);
    json::dumps(&v, false, false)
}

fn reply(kind: &'static str, cache: &'static str, body: impl Into<Body>) -> Response {
    Response::builder().header(CONTENT_TYPE, kind).header(CACHE_CONTROL, cache).body(body.into()).unwrap()
}

pub async fn manifest_file() -> Response {
    reply("application/manifest+json", "no-cache", manifest())
}

/// 아이폰은 링크가 없어도 맨 위 주소의 아이콘을 찾는다(`/apple-touch-icon.png`). 브라우저 탭은 `/favicon.ico` 를 찾는다.
pub async fn touch_icon() -> Response {
    reply(assets::PNG, "public, max-age=86400", assets::ASSETS["icons/apple-touch-icon.png"].bytes.clone())
}

pub async fn favicon() -> Response {
    reply(assets::PNG, "public, max-age=86400", assets::ASSETS["icons/icon-32.png"].bytes.clone())
}

/// 늘 새로 받게 한다(브라우저는 저장 글을 24시간 넘게 쓰지 않지만, 돌린 날 바로 지워지게).
pub async fn sw_clear() -> Response {
    reply("text/javascript; charset=utf-8", "no-cache", SW_CLEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_names_the_new_app_and_points_at_hashed_icons() {
        let v = json::loads(&manifest()).unwrap();
        let s = |k: &str| match &v {
            Value::Dict(m) => match m.get(k) {
                Some(Value::Str(x)) => x.clone(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        assert_eq!((s("start_url").as_str(), s("scope").as_str(), s("display").as_str()), (START, "/", "standalone"));
        assert_ne!(s("short_name"), "Engram", "옛 화면 앱 이름과 달라야 함");
        let text = manifest();
        for name in ["icons/icon-192.png", "icons/icon-512.png", "icons/icon-maskable-512.png"] {
            assert!(text.contains(&assets::url(name)), "{name}");
        }
        assert!(text.contains("\"maskable\""));
    }

    #[test]
    fn clearing_worker_does_not_take_over_fetches() {
        assert!(SW_CLEAR.contains("unregister()") && SW_CLEAR.contains("caches.delete"));
        assert!(!SW_CLEAR.contains("\"fetch\""), "가져오기를 가로채지 않는다");
    }
}
