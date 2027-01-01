//! 노트 한 장 받기(`/item/<노트 id>/export`). 가짜 API 를 쓴다. 파일 안 모양은 `engram-compile` 의 시험이 본다.

mod common;

use common::pages::*;
use engram_testkit::json;

/// 노트 42: 제목 줄, 굵은 글, 그림, 끼운 노트 둘(하나는 있고 하나는 없다), 코드 울타리 안의 `![[…]]`. 노트 43 은 두 쪽이다.
fn note_routes() -> Routes {
    let names = |q: &str| format!("/names?q={q}&exact=1&limit=5");
    let mut r = routes([
        (
            "/item?id=42".to_owned(),
            json!({"id": 42, "kind": "note", "status": "active", "title": "회고: 12월", "body_parts": 1,
                   "body": "# 회고: 12월\n\n그는 **크게** 웃었다.\n![입구](/img/9)\n\n![[곁]]\n\n![[없는 노트]]\n\n```\n![[곁]]\n```\n"}),
        ),
        (names("%EA%B3%81"), json!([{"id": 43, "kind": "note", "title": "곁"}])),
        (names("%EC%97%86%EB%8A%94+%EB%85%B8%ED%8A%B8"), json!([])),
        (
            "/item?id=43".to_owned(),
            json!({"id": 43, "kind": "note", "status": "active", "title": "곁", "body": "# 곁\n앞쪽.\n", "body_parts": 2}),
        ),
        ("/item?id=50".to_owned(), json!({"id": 50, "kind": "task", "status": "todo", "title": "할 일", "body": "", "body_parts": 1})),
    ]);
    r.insert("/item?id=43&part=2".to_owned(), (200, json!({"id": 43, "body": "뒤쪽."})));
    r.insert("/item?id=99".to_owned(), (404, json!({"error": "not_found"})));
    r
}

#[test]
fn test_note_downloads_with_embeds_opened_and_pictures_as_words() {
    let s = Site::start(note_routes());
    let r = s.fetch("/item/42/export?format=txt");
    assert_eq!(r.status, 200, "{}", r.text());
    // 제목은 한 번, 끼운 노트는 굵은 제목과 본문 전체(두 쪽), 못 찾은 이름과 코드 안은 글자 그대로
    assert_eq!(
        r.text(),
        "\u{feff}회고: 12월\n\n그는 크게 웃었다.\n[그림: 입구]\n\n곁\n\n앞쪽.\n뒤쪽.\n\n![[없는 노트]]\n\n```\n![[곁]]\n```\n"
    );
    assert_eq!(
        r.header("Content-Disposition"),
        Some("attachment; filename=\"note.txt\"; filename*=UTF-8''%ED%9A%8C%EA%B3%A0%2012%EC%9B%94.txt")
    );
}

#[test]
fn test_md_is_the_body_as_written() {
    let s = Site::start(note_routes());
    let r = s.fetch("/item/42/export?format=md");
    assert_eq!(r.status, 200);
    assert_eq!(r.header("Content-Type"), Some("text/markdown; charset=utf-8"));
    assert!(r.text().starts_with("# 회고: 12월\n\n그는 **크게** 웃었다.\n![입구](/img/9)\n\n![[곁]]\n"), "{}", r.text());
    // 원문 그대로라 끼운 노트를 읽지 않는다
    assert_eq!(s.seen(), ["/item?id=42"]);
}

#[test]
fn test_each_format_downloads_with_its_type() {
    let s = Site::start(note_routes());
    for (format, ctype, magic) in [
        ("docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", &b"PK\x03\x04"[..]),
        ("pdf", "application/pdf", b"%PDF-"),
        ("epub", "application/epub+zip", b"PK\x03\x04"),
        ("hwpx", "application/hwp+zip", b"PK\x03\x04"),
    ] {
        let r = s.fetch(&format!("/item/42/export?format={format}"));
        assert_eq!(r.status, 200, "{format}");
        assert_eq!(r.header("Content-Type"), Some(ctype));
        assert_eq!(r.header("Cache-Control"), Some("no-store"));
        assert_eq!(r.header("X-Content-Type-Options"), Some("nosniff"));
        assert!(r.body.starts_with(magic), "{format}");
    }
}

#[test]
fn test_only_the_owner_screen_gets_a_file() {
    let s = Site::start(note_routes());
    // tailnet 쪽, 고칠 기기 목록이 비어 있으면 주인 기기가 아니다. 노트를 읽지도 않는다
    let r = s.send("/item/42/export?format=txt", false, "GET", &[("Host", MAGICDNS)]);
    assert_eq!((r.status, r.text().as_str()), (403, "소유자 기기에서만 받을 수 있어요"));
    assert_eq!(r.header("Content-Disposition"), None);
    assert!(s.seen().is_empty(), "{:?}", s.seen());
    // 맥 안이어도 앞에 대리 서버가 있으면 주인 화면이 아니다
    assert_eq!(s.send("/item/42/export?format=txt", true, "GET", &[("X-Forwarded-For", "203.0.113.9")]).status, 403);
    // 다른 GET 과 같은 문을 지난다. 쓰기는 없다
    assert_eq!(s.send("/item/42/export?format=txt", true, "GET", &[("Host", "evil.example")]).status, 403);
    assert_eq!(s.send("/item/42/export?format=txt", true, "PUT", &[]).status, 501);
}

#[test]
fn test_bad_asks_are_refused_without_a_file() {
    let s = Site::start(note_routes());
    for (path, code) in [
        ("/item/42/export", 400),
        ("/item/42/export?format=hwp", 400),
        ("/item/99/export?format=txt", 404),
        ("/item/x/export?format=txt", 404),
        // 노트가 아닌 항목
        ("/item/50/export?format=txt", 404),
    ] {
        let r = s.fetch(path);
        assert_eq!(r.status, code, "{path}");
        assert_eq!(r.header("Content-Disposition"), None, "{path}");
        assert_eq!(r.header("Content-Type"), Some("text/plain; charset=utf-8"), "{path}");
    }
}

#[test]
fn test_api_failure_is_502_not_a_partial_file() {
    let mut r = note_routes();
    r.insert("/item?id=42".to_owned(), (500, json!({"error": "db_error"})));
    let s = Site::start(r);
    let got = s.fetch("/item/42/export?format=pdf");
    assert_eq!((got.status, got.text().as_str()), (502, "api"));
}
