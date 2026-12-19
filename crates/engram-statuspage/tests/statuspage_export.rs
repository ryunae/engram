//! 원고 받기(`/write/<원고 id>/export`). 가짜 API 를 쓴다. 파일 안 모양은 `engram-compile` 의 시험이 본다.

mod common;

use common::pages::*;
use engram_testkit::{Value, json};

/// 원고 7: 1장(10) 아래 장면 둘(11, 12 제외), 3화(20), 취소한 4화(30)와 그 아래(31), 인물 시트(40)와 그 아래(41).
fn tree() -> Value {
    let row = |id: i64, parent: i64, depth: i64, title: &str, role: &str, kids: i64, counted: bool| {
        json!({"id": id, "parent": parent, "depth": depth, "title": title, "role": role, "kids": kids, "counted": counted,
               "episode_no": if role == "episode" { json!(id / 10 + 1) } else { Value::Null }})
    };
    json!({"root": {"id": 7, "title": "달의: 뒷면", "version": 1}, "items": [
        row(10, 7, 1, "1장 시작", "chapter", 2, true),
        row(11, 10, 2, "첫 장면", "scene", 0, true),
        row(12, 10, 2, "뺀 장면", "scene", 0, false),
        row(20, 7, 1, "낮은 달", "episode", 0, true),
        row(30, 7, 1, "취소한 화", "episode", 1, false),
        row(31, 30, 2, "그 아래", "scene", 0, false),
        row(40, 7, 1, "서연", "character", 1, true),
        row(41, 40, 2, "서연 메모", "scene", 0, true),
    ]})
}

fn book_routes() -> Routes {
    let item = |id: i64, body: &str, parts: i64| (format!("/item?id={id}"), json!({"id": id, "body": body, "body_parts": parts}));
    let mut r = routes([
        ("/ms/tree?id=7".to_owned(), tree()),
        item(10, "", 1),
        item(11, "그는 **크게** 웃었다.", 1),
        item(20, "앞쪽.\n", 2),
        // 받으면 안 되는 글들. 읽지도 않는다
        item(12, "뺀 글", 1),
        item(30, "취소한 글", 1),
        item(31, "취소한 글 아래", 1),
        item(40, "시트 글", 1),
        item(41, "시트 아래 글", 1),
    ]);
    r.insert("/item?id=20&part=2".to_owned(), (200, json!({"id": 20, "body": "뒤쪽."})));
    r
}

fn txt(s: &Site, path: &str) -> String {
    let r = s.fetch(path);
    assert_eq!(r.status, 200, "{}", r.text());
    r.text()
}

#[test]
fn test_whole_book_has_only_counted_writing_in_binder_order() {
    let s = Site::start(book_routes());
    let got = txt(&s, "/write/7/export?format=txt");
    assert_eq!(got, "\u{feff}달의: 뒷면\n\n\n1장 시작\n\n그는 크게 웃었다.\n\n\n3화 낮은 달\n\n앞쪽.\n뒤쪽.\n");
    // 제외·취소한 글과 시트는 본문을 읽지도 않는다
    let mut seen = s.seen();
    seen.sort();
    assert_eq!(seen, ["/item?id=10", "/item?id=11", "/item?id=20", "/item?id=20&part=2", "/ms/tree?id=7"]);
}

#[test]
fn test_one_episode_or_chapter_by_at() {
    let s = Site::start(book_routes());
    // 회차 하나: 그 회차 제목이 맨 위고 원고 이름은 파일 이름에만 든다
    let r = s.fetch("/write/7/export?format=txt&at=20");
    assert_eq!((r.status, r.text().as_str()), (200, "\u{feff}3화 낮은 달\n\n앞쪽.\n뒤쪽.\n"));
    assert_eq!(
        r.header("Content-Disposition"),
        Some(
            "attachment; filename=\"manuscript.txt\"; filename*=UTF-8''%EB%8B%AC%EC%9D%98%20%EB%92%B7%EB%A9%B4%20-%203%ED%99%94%20%EB%82%AE%EC%9D%80%20%EB%8B%AC.txt"
        )
    );
    assert_eq!(txt(&s, "/write/7/export?format=txt&at=10"), "\u{feff}1장 시작\n\n그는 크게 웃었다.\n");
    // 장면 하나: 제목 줄이 없는 글이라 그 이름을 맨 위에 적는다
    assert_eq!(txt(&s, "/write/7/export?format=txt&at=11"), "\u{feff}첫 장면\n\n그는 크게 웃었다.\n");
    // 원고 자신을 가리키면 전체다
    assert!(txt(&s, "/write/7/export?format=txt&at=7").starts_with("\u{feff}달의: 뒷면\n"));
}

#[test]
fn test_each_format_downloads_with_its_type() {
    let s = Site::start(book_routes());
    for (format, ctype, magic) in [
        ("txt", "text/plain; charset=utf-8", &b"\xEF\xBB\xBF"[..]),
        ("docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", b"PK\x03\x04"),
        ("hwpx", "application/hwp+zip", b"PK\x03\x04"),
        ("pdf", "application/pdf", b"%PDF-"),
        ("epub", "application/epub+zip", b"PK\x03\x04"),
    ] {
        for local in [true, false] {
            let headers: &[(&str, &str)] = if local { &[] } else { &[("Host", MAGICDNS)] };
            let r = s.send(&format!("/write/7/export?format={format}"), local, "GET", headers);
            assert_eq!(r.status, 200, "{format}");
            assert_eq!(r.header("Content-Type"), Some(ctype));
            assert_eq!(r.header("Cache-Control"), Some("no-store"));
            assert_eq!(r.header("X-Content-Type-Options"), Some("nosniff"));
            assert_eq!(
                r.header("Content-Disposition").map(str::to_owned),
                Some(format!(
                    "attachment; filename=\"manuscript.{format}\"; filename*=UTF-8''%EB%8B%AC%EC%9D%98%20%EB%92%B7%EB%A9%B4.{format}"
                ))
            );
            assert!(r.body.starts_with(magic), "{format}");
        }
    }
}

#[test]
fn test_bad_asks_are_refused_without_a_file() {
    let s = Site::start(book_routes());
    for (path, code) in [
        ("/write/7/export", 400),
        ("/write/7/export?format=hwp", 400),
        ("/write/7/export?format=txt&at=999", 404),
        ("/write/7/export?format=txt&at=x", 404),
        // 받을 글이 없는 가지: 제외한 장면, 취소한 화, 시트
        ("/write/7/export?format=txt&at=12", 404),
        ("/write/7/export?format=txt&at=30", 404),
        ("/write/7/export?format=txt&at=40", 404),
        // 원고가 아니거나 없는 id(API 가 400·404 로 답한다)
        ("/write/8/export?format=txt", 404),
        ("/write/x/export?format=txt", 404),
    ] {
        let r = s.fetch(path);
        assert_eq!(r.status, code, "{path}");
        assert_eq!(r.header("Content-Disposition"), None, "{path}");
        assert_eq!(r.header("Content-Type"), Some("text/plain; charset=utf-8"), "{path}");
    }
    // 다른 GET 과 같은 문을 지난다. 쓰기는 없다
    for local in [true, false] {
        assert_eq!(s.send("/write/7/export?format=txt", local, "GET", &[("Host", "evil.example")]).status, 403);
    }
    assert_eq!(s.send("/write/7/export?format=txt", true, "PUT", &[]).status, 501);
}

#[test]
fn test_api_failure_is_502_not_a_partial_file() {
    let mut r = book_routes();
    r.remove("/item?id=20&part=2");
    let s = Site::start(r);
    let got = s.fetch("/write/7/export?format=pdf");
    assert_eq!((got.status, got.text().as_str()), (502, "api"));
}
