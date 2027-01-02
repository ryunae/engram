//! 아이콘, 매니페스트, 글꼴, 머리 링크, 아이콘 스프라이트.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use common::Calls;
use common::pages::*;
use engram_testkit::{Value, json};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const ICONS: [(&str, u32); 7] = [
    ("/favicon-16.png", 16),
    ("/favicon-32.png", 32),
    ("/apple-touch-icon.png", 180),
    ("/icon-192.png", 192),
    ("/icon-512.png", 512),
    ("/icon-maskable-512.png", 512),
    ("/logo.png", 56),
];
const OPAQUE: [&str; 2] = ["/apple-touch-icon.png", "/icon-maskable-512.png"];

/// `((가로, 세로), 색 형식)`.
fn png_head(data: &[u8]) -> ((u32, u32), u8) {
    let be = |i: usize| u32::from_be_bytes(data[i..i + 4].try_into().unwrap());
    ((be(16), be(20)), data[25])
}

/// `(상태, Content-Type, Cache-Control, 본문)`.
fn fetch(site: &Site, path: &str, local: bool, headers: &[(&str, &str)]) -> (u16, String, String, Vec<u8>) {
    let r = site.send(path, local, "GET", headers);
    let h = |n| r.header(n).unwrap_or("").to_owned();
    (r.status, h("Content-Type"), h("Cache-Control"), r.body.clone())
}

fn hosts() -> [(bool, Vec<(&'static str, &'static str)>); 2] {
    [(true, Vec::new()), (false, vec![("Host", MAGICDNS)])]
}

#[test]
fn test_icons_on_both_listeners() {
    let site = Site::start(full());
    for (local, host) in hosts() {
        for (path, size) in ICONS {
            let (code, ctype, cache, data) = fetch(&site, path, local, &host);
            assert_eq!((code, ctype.as_str(), cache.as_str()), (200, "image/png", "public, max-age=86400"), "{path}");
            assert_eq!(&data[..8], PNG, "{path}");
            let (dims, color) = png_head(&data);
            assert_eq!(dims, (size, size), "{path}");
            assert_eq!(color == 2, OPAQUE.contains(&path), "{path} 투명도");
        }
        let (code, ctype, cache, data) = fetch(&site, "/favicon.ico", local, &host);
        assert_eq!((code, ctype.as_str(), cache.as_str()), (200, "image/x-icon", "public, max-age=86400"));
        let le16 = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
        let le32 = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!((le16(0), le16(2), le16(4)), (0, 1, 3));
        let mut sizes = Vec::new();
        for i in 0..usize::from(le16(4)) {
            let e = 6 + 16 * i;
            let (w, h, n, at) = (u32::from(data[e]), u32::from(data[e + 1]), le32(e + 8), le32(e + 12));
            let frame = &data[at..at + n];
            assert_eq!(&frame[..8], PNG);
            assert_eq!(png_head(frame).0, (w, h));
            sizes.push(w);
        }
        sizes.sort();
        assert_eq!(sizes, [16, 32, 48]);
    }
}

#[test]
fn test_foreign_host_and_origin_refused() {
    let site = Site::start(full());
    let origin = format!("http://{EVIL}");
    for local in [true, false] {
        for path in ICONS.iter().map(|i| i.0).chain(["/favicon.ico", "/manifest.webmanifest"]) {
            assert_eq!(fetch(&site, path, local, &[("Host", EVIL)]).0, 403, "{path}");
            assert_eq!(fetch(&site, path, local, &[("Origin", &origin)]).0, 403, "{path}");
        }
    }
}

#[test]
fn test_other_names_are_not_found() {
    let site = Site::start(full());
    for path in ["/icon-1024.png", "/favicon.ico/x", "/static/logo.png", "/logo.png.bak", "/../static/logo.png"] {
        assert_eq!(fetch(&site, path, true, &[]).0, 404, "{path}");
    }
}

/// `^#[0-9a-f]{6}$`.
fn hex_color(v: &Value) -> bool {
    let s = v.as_str().unwrap_or("");
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

#[test]
fn test_manifest() {
    let site = Site::start(full());
    for (local, host) in hosts() {
        let (code, ctype, cache, data) = fetch(&site, "/manifest.webmanifest", local, &host);
        assert_eq!((code, ctype.as_str(), cache.as_str()), (200, "application/manifest+json", "public, max-age=86400"));
        let m: Value = serde_json::from_slice(&data).unwrap();
        assert_eq!(
            (&m["name"], &m["short_name"], &m["start_url"], &m["display"]),
            (&json!("Engram"), &json!("Engram"), &json!("/"), &json!("standalone"))
        );
        assert!(hex_color(&m["background_color"]), "{}", m["background_color"]);
        assert!(hex_color(&m["theme_color"]), "{}", m["theme_color"]);
        let icons = m["icons"].as_array().unwrap();
        assert!(icons.iter().any(|i| i.get("purpose").and_then(Value::as_str).unwrap_or("any") == "maskable"));
        for icon in icons {
            let src = icon["src"].as_str().unwrap();
            let (code, ctype, _, img) = fetch(&site, src, local, &host);
            assert_eq!((code, ctype.as_str()), (200, icon["type"].as_str().unwrap()), "{src}");
            let (w, h) = png_head(&img).0;
            assert_eq!(format!("{w}x{h}"), icon["sizes"].as_str().unwrap(), "{src}");
        }
    }
}

/// `HTMLParser` 로 읽은 머리: 모든 `<link>` 속성, 이름 있는 `<meta>`, `<nav>` 안의 태그와 글.
#[derive(Default)]
struct Head {
    links: Vec<HashMap<String, String>>,
    metas: HashMap<String, Vec<HashMap<String, String>>>,
    nav: Vec<(String, HashMap<String, String>, String)>,
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&#x27;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// 속성 `이름`, `이름="값"`, `이름='값'`, `이름=값`. 이름은 작은 글자로.
fn attrs(s: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut rest = s.trim_start_matches('/').trim();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let name = rest[..end].trim_end_matches('/').to_lowercase();
        rest = rest[end..].trim_start();
        let value = if let Some(r) = rest.strip_prefix('=') {
            let r = r.trim_start();
            let (v, tail) = match r.chars().next() {
                Some(q @ ('"' | '\'')) => {
                    let close = r[1..].find(q).map_or(r.len(), |i| i + 1);
                    (&r[1..close], r.get(close + 1..).unwrap_or(""))
                }
                _ => r.split_at(r.find(char::is_whitespace).unwrap_or(r.len())),
            };
            rest = tail.trim_start();
            unescape(v)
        } else {
            String::new()
        };
        if !name.is_empty() {
            out.insert(name, value);
        }
        rest = rest.trim_start_matches('/').trim_start();
    }
    out
}

impl Head {
    fn feed(html: &str) -> Head {
        let mut p = Head::default();
        let (mut in_nav, mut rest) = (false, html);
        while !rest.is_empty() {
            let Some(lt) = rest.find('<') else {
                p.text(in_nav, rest);
                break;
            };
            p.text(in_nav, &rest[..lt]);
            rest = &rest[lt..];
            if rest.starts_with("<!") {
                rest = &rest[rest.find('>').map_or(rest.len(), |i| i + 1)..];
                continue;
            }
            let gt = rest.find('>').unwrap_or(rest.len() - 1);
            let tag = &rest[1..gt];
            rest = &rest[gt + 1..];
            if let Some(end) = tag.strip_prefix('/') {
                if end.trim().eq_ignore_ascii_case("nav") {
                    in_nav = false;
                }
                continue;
            }
            let (name, at) = tag.split_at(tag.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(tag.len()));
            let (name, a) = (name.to_lowercase(), attrs(at));
            // 글자 그대로인 칸(script, style)은 닫는 태그까지 건너뛴다
            if name == "script" || name == "style" {
                let close = format!("</{name}");
                rest = &rest[rest.find(&close).unwrap_or(rest.len())..];
            }
            match name.as_str() {
                "link" => p.links.push(a),
                "meta" if a.contains_key("name") => p.metas.entry(a["name"].clone()).or_default().push(a),
                "nav" => in_nav = true,
                _ if in_nav => p.nav.push((name, a, String::new())),
                _ => {}
            }
        }
        p
    }

    fn text(&mut self, in_nav: bool, data: &str) {
        let t = unescape(data.trim());
        if in_nav && !t.is_empty() {
            self.nav.push(("text".into(), HashMap::new(), t));
        }
    }
}

#[test]
fn test_head_links_and_nav_logo() {
    let site = Site::start(full());
    for path in ["/", "/status", "/no-such-page"] {
        let p = Head::feed(&site.get(path).1);
        let rels: BTreeSet<&str> = p.links.iter().map(|a| a["rel"].as_str()).collect();
        assert!(["icon", "apple-touch-icon", "manifest"].iter().all(|r| rels.contains(r)), "{path}: {rels:?}");
        assert!(p.links.iter().all(|a| a["href"] != "data:,"));
        // 쪽 안을 가리키는 것(첫 그림을 글 칸까지 기다리게 하는 expect)은 받아 올 파일이 아니다
        for link in p.links.iter().filter(|a| !a["href"].starts_with('#')) {
            assert_eq!(fetch(&site, &link["href"], true, &[]).0, 200, "{}", link["href"]);
        }
        assert_eq!(p.metas["apple-mobile-web-app-title"][0]["content"], "Engram");
        assert_eq!(p.metas["apple-mobile-web-app-capable"][0]["content"], "yes"); // 옛 iPhone Safari 용
        // 크롬이 옛 이름만 있으면 화면마다 경고를 찍는다(2026-11-09)
        assert_eq!(p.metas["mobile-web-app-capable"][0]["content"], "yes", "{path}");
        assert!(!p.metas["theme-color"].is_empty());
        let img = &p.nav.iter().find(|t| t.0 == "img").unwrap().1;
        assert_eq!((img["src"].as_str(), img["alt"].as_str()), ("/logo.png", ""));
        let texts: Vec<&str> = p.nav.iter().filter(|t| t.0 == "text").map(|t| t.2.as_str()).collect();
        assert_eq!(texts[0], "Engram", "{path}");
    }
}

#[test]
fn test_fonts_are_served_from_here() {
    let site = Site::start(full());
    for path in ["/pretendard-ks.woff2", "/pretendard-ext.woff2", "/nanum-myeongjo.woff2"] {
        let (code, kind, _, body) = fetch(&site, path, true, &[]);
        assert_eq!((code, kind.as_str(), &body[..4]), (200, "font/woff2", &b"wOF2"[..]), "{path}");
    }
}

/// `re.findall(r'<a>"([a-z0-9-]+)"<b>', s)`.
fn names_between(s: &str, a: &str, b: &str) -> BTreeSet<String> {
    s.match_indices(a)
        .filter_map(|(i, _)| {
            let rest = &s[i + a.len()..];
            let n = rest.find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')).unwrap_or(rest.len());
            (n > 0 && rest[n..].starts_with(b)).then(|| rest[..n].to_owned())
        })
        .collect()
}

fn rs_files(dir: &Path, out: &mut String) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push_str(&std::fs::read_to_string(&p).unwrap());
        }
    }
}

#[test]
fn test_every_icon_in_the_code_is_in_the_sprite() {
    // 스프라이트에 없는 이름은 오류 없이 빈칸으로 그려진다
    let mut code = String::new();
    rs_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut code);
    let mut calls = Calls::new();
    let nav = calls.ok("pages.const", json!(["NAV_ICONS"]));
    let sprite = calls.ok("pages.const", json!(["ICON_SPRITE"]));
    let mut used: BTreeSet<String> = nav.as_object().unwrap().values().map(|v| v.as_str().unwrap().to_owned()).collect();
    used.extend(names_between(&code, "icon(\"", "\")"));
    // 브라우저에서 그리는 화면(assets, static 의 js·html)은 스프라이트 이름을 직접 쓴다
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for dir in [root.join("assets"), root.join("../../engram/static")] {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "js" || x == "html") {
                used.extend(names_between(&std::fs::read_to_string(&p).unwrap(), "href=\"#i-", "\""));
            }
        }
    }
    // 여기서는 안 쓰고 모듈이 공용 부품(engram-ui)으로 쓰는 것
    used.extend(["puzzle", "settings", "chart-column"].map(String::from));
    assert_eq!(used, names_between(sprite.as_str().unwrap(), "id=\"i-", "\""));
}
