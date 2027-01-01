//! 해시 주소의 CSS·스크립트(`/a/<이름>.<해시>.<css|js>`). 페이지(HTML)는 no-store 로 늘 새로 받고,
//! 페이지가 가리키는 파일은 내용 해시가 주소에 들어 있어 오래 둔다(immutable). 배포 앞뒤로 열려 있던 페이지가 옛 해시를
//! 물으면 지금 글을 주되 저장하지 않게 한다. 다른 GET 과 같은 문(Host·Origin)을 지난다.

mod common;

use common::board::*;
use common::{Calls, asset, head};
use engram_testkit::{http, json};
use sha2::{Digest, Sha256};

const IMMUTABLE: &str = "private, max-age=31536000, immutable";

/// 서버와 같은 셈: SHA-256 앞 8바이트의 16진.
fn tag(text: &str) -> String {
    Sha256::digest(text.as_bytes())[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn page_css() -> String {
    Calls::new().ok("pages.const", json!(["CSS"])).as_str().unwrap().to_owned()
}

/// 페이지가 싣는 `(CSS 주소, 스크립트 주소)`. 머리의 움직임 글(motion.js)은 빼고 그 화면의 글을 본다.
fn files(body: &str) -> (String, String) {
    let css = between(body, r#"<link rel="stylesheet" href=""#, r#"">"#).unwrap().to_owned();
    let js = between_all(body, r#"<script src=""#, r#""></script>"#).into_iter().find(|x| x.starts_with("/a/js-")).unwrap().to_owned();
    (css, js)
}

#[test]
fn page_points_at_the_current_hash() {
    let w = Web::start(board());
    let r = w.send("/", true, "GET", &[]);
    assert_eq!(r.header("Cache-Control"), Some("no-store"));
    let body = r.text();
    let (css, js) = files(&body);
    assert_eq!(css, format!("/a/page.{}.css", tag(&page_css())));
    let (text, ctype, now) = asset(&js).unwrap();
    assert!(now && ctype.starts_with("text/javascript"), "{js}");
    assert_eq!(js, format!("/a/{}.{}.js", js[3..].split('.').next().unwrap(), tag(&text)));
    // 판 표시는 실행 파일의 판 그대로다(1분 새로 고침이 이 값으로 새 배포를 알아챈다)
    let build = Calls::new().ok("pages.const", json!(["BUILD"])).as_str().unwrap().to_owned();
    assert_eq!(build.len(), 16);
    has(&body, format!(r#"<meta name="engram-build" content="{build}">"#));
}

#[test]
fn hashed_files_are_cached_for_long() {
    let w = Web::start(board());
    let (css, js) = files(&w.body("/"));
    for local in [true, false] {
        for (path, ctype) in [(&css, "text/css; charset=utf-8"), (&js, "text/javascript; charset=utf-8")] {
            let r = w.send(path, local, "GET", &[]);
            assert_eq!(r.status, 200, "{path}");
            assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE), "{path}");
            assert_eq!(r.header("Content-Type"), Some(ctype), "{path}");
            assert_eq!(r.header("X-Content-Type-Options"), Some("nosniff"), "{path}");
            assert_eq!(r.header("Cross-Origin-Resource-Policy"), Some("same-origin"), "{path}");
            assert_eq!(tag(&r.text()), path.rsplit('.').nth(1).unwrap(), "{path}");
        }
    }
    assert_eq!(w.send(&css, true, "GET", &[]).text(), page_css());
}

/// 손님이 gzip 을 받으면 페이지·CSS·스크립트를 압축해 보낸다. 풀면 압축하지 않은 답과 바이트가 같고, 머리(캐시·종류·nosniff)는 그대로다.
/// 사이의 저장소가 섞지 않게 늘 `Vary: Accept-Encoding` 이다. 글꼴처럼 이미 압축된 것은 건드리지 않는다.
#[test]
fn text_is_gzipped_when_asked() {
    let w = Web::start(board());
    let (css, js) = files(&w.body("/"));
    let gz = |path: &str| {
        let port = w.port(true);
        http::raw(port, &head(port, "GET", path, &[("Accept-Encoding", "gzip, deflate, br")], None))
    };
    for path in [css.as_str(), js.as_str(), "/"] {
        let plain = w.send(path, true, "GET", &[]);
        let r = gz(path);
        assert_eq!(r.status, 200, "{path}");
        assert_eq!(r.header("Content-Encoding"), Some("gzip"), "{path}");
        assert_eq!(r.header("Vary"), Some("Accept-Encoding"), "{path}");
        assert_eq!(plain.header("Content-Encoding"), None, "{path}");
        assert_eq!(plain.header("Vary"), Some("Accept-Encoding"), "{path}");
        for k in ["Cache-Control", "Content-Type", "X-Content-Type-Options"] {
            assert_eq!(r.header(k), plain.header(k), "{path} {k}");
        }
        assert_eq!(r.header("Content-Length"), Some(r.body.len().to_string().as_str()), "{path}");
        let mut back = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&r.body[..]), &mut back).unwrap();
        assert!(r.body.len() * 2 < back.len(), "{path}: {} -> {}", back.len(), r.body.len());
        if path != "/" {
            assert_eq!(back, plain.body, "{path}");
        }
    }
    let font = gz("/pretendard-ks.woff2");
    assert_eq!((font.status, font.header("Content-Encoding"), font.header("Vary")), (200, None, None));
}

/// 배포 앞에 받은 페이지가 배포 뒤에 옛 해시를 묻거나(또는 되돌린 판이 새 해시를 묻거나) 해도 화면이 깨지지 않게 지금 글을 준다.
/// 그 주소에 다른 글이 굳지 않게 저장하지 말라고 한다.
#[test]
fn old_hash_gets_current_text_without_caching() {
    let w = Web::start(board());
    let (css, js) = files(&w.body("/"));
    let old = |p: &str| {
        let (stem, ext) = p.rsplit_once('.').unwrap();
        format!("{}.0123456789abcdef.{ext}", stem.rsplit_once('.').unwrap().0)
    };
    for path in [&css, &js] {
        let now = w.send(path, true, "GET", &[]);
        let r = w.send(&old(path), true, "GET", &[]);
        assert_eq!(r.status, 200, "{path}");
        assert_eq!(r.header("Cache-Control"), Some("no-store"), "{path}");
        assert_eq!(r.body, now.body, "{path}");
    }
}

#[test]
fn unknown_files_are_not_found() {
    let w = Web::start(board());
    let (css, _) = files(&w.body("/"));
    let hash = css.rsplit('.').nth(1).unwrap().to_owned();
    for path in [
        format!("/a/nope.{hash}.css"),
        format!("/a/page.{hash}.js"),
        format!("/a/page.{}.css", hash.to_uppercase()),
        format!("/a/page.{}.css", &hash[1..]),
        "/a/page.css".to_owned(),
        "/a/".to_owned(),
        format!("/a/js-zz.{hash}.js"),
        format!("/a/js-100.{hash}.js"),
        format!("/a/js-00.{hash}.js"), // 스크립트가 없는 조합
        format!("/a/../page.{hash}.css"),
    ] {
        let r = w.send(&path, true, "GET", &[]);
        assert_eq!(r.status, 404, "{path}");
        assert_eq!(r.header("Cache-Control"), Some("no-store"), "{path}");
    }
}

/// 새 경로도 다른 화면과 같은 문을 지난다. 남의 Host 로는 받지 못하고, 쓰기(POST)는 되지 않는다.
#[test]
fn same_gate_as_every_page() {
    let w = Web::start(board());
    let (css, js) = files(&w.body("/"));
    for path in [&css, &js] {
        for local in [true, false] {
            let r = w.send(path, local, "GET", &[("Host", "evil.example")]);
            assert_eq!(r.status, 403, "{path} {local}");
            assert!(!r.text().contains("{"), "{path}");
            let r = w.send(path, local, "POST", &[("Origin", "http://evil.example")]);
            assert_eq!(r.status, 403, "{path} {local}");
        }
        // MagicDNS 이름은 tailnet 쪽에서 받는다
        let r = w.send(path, false, "GET", &[("Host", MAGICDNS)]);
        assert_eq!(r.status, 200, "{path}");
        // 같은 출처의 POST 도 파일을 주지 않는다(127.0.0.1 쪽은 없는 길, tailnet 쪽은 읽기만)
        assert_eq!(w.send(path, true, "POST", &[]).status, 404, "{path}");
        assert_eq!(w.send(path, false, "POST", &[]).status, 403, "{path}");
    }
}

/// 같은 조합의 페이지는 같은 파일을 가리켜 한 번 받은 파일을 다시 쓴다. 캔버스·개발 보드만 CSS 를 하나 더 싣는다.
#[test]
fn pages_share_files() {
    let w = Web::start(board());
    let (css_a, js_a) = files(&w.body("/tasks"));
    let (css_b, js_b) = files(&w.body("/events"));
    assert_eq!(css_a, css_b);
    assert_eq!(js_a, js_b);
}
