//! 해시 주소의 CSS·스크립트를 실제 Chrome 이 싣는다(정책 `'self'` 아래에서 화면이 꾸며지고 스크립트가 돈다).
//! 1분 새로 고침이 받은 페이지의 판(`<meta name="engram-build">`)이 다르면(새 배포·되돌리기) 페이지를 통째로 다시 열고,
//! 같으면 본문만 갈아 끼운다.

mod common;

use std::cell::Cell;
use std::rc::Rc;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::fake::Reply;
use engram_testkit::{Checks, json};

/// 다음 판 페이지: 판 표시만 다르다.
fn next_build(html: &str) -> String {
    let at = html.find(r#"<meta name="engram-build" content=""#).unwrap() + r#"<meta name="engram-build" content=""#.len();
    format!("{}ffffffffffffffff{}", &html[..at], &html[at + 16..])
}

#[test]
fn hashed_files_load_and_a_new_build_reopens_the_page() {
    let r = Web::start(board()).send(&format!("/?at={AT}"), true, "GET", &[]);
    let (html, policy) = (r.text(), r.header("Content-Security-Policy").unwrap().to_owned());
    let mut b = common::browser();
    let mut c = Checks::new("browser_assets.rs");
    let opened = Rc::new(Cell::new(0));
    let newer = Rc::new(Cell::new(false));
    let (o, n) = (opened.clone(), newer.clone());
    let mut p = b.page(View::new(1280, 800), move |r: &Req| match r.pathname() {
        "/" if r.navigation => {
            o.set(o.get() + 1);
            Answer::html(&html, &policy)
        }
        // 1분 새로 고침의 fetch. `newer` 면 새 배포 뒤의 페이지를 준다
        "/" => {
            let body = if n.get() { next_build(&html) } else { html.clone() };
            Answer::Reply(Reply::bytes(200, "text/html; charset=utf-8", body))
        }
        "/seen" => Answer::text(204, ""),
        _ => Answer::Abort,
    });
    p.watch_busy();
    p.goto(&format!("http://engram.test/?at={AT}"));
    p.wait_shown("main");

    let mut a = Asserts::default();
    // 화면 CSS 가 실렸다(꾸민 값이 기본값이 아니다), 스크립트가 돌았다(새로 고침 함수가 있다)
    let got = p.eval(r#"({font: getComputedStyle(document.body).fontFamily, reload: typeof reload, sheets: document.styleSheets.length})"#);
    a.ok(got["font"].as_str().unwrap_or("").contains("Pretendard"), format!("CSS 가 실린다 {got}"));
    a.eq(got["reload"].clone(), json!("function"), "스크립트가 돈다");
    a.eq(got["sheets"].clone(), json!(1), "CSS 파일 하나");
    // 글꼴·아이콘은 이 시험이 답하지 않는다(net::ERR_FAILED). 그 밖의 정책 위반·스크립트 오류는 없어야 한다
    a.eq(p.errors(&["net::ERR_FAILED"]), Vec::<String>::new(), "정책 위반, 오류가 없다");

    // 같은 판: 본문만 갈아 끼우고 페이지는 다시 열지 않는다
    p.eval("reload(1)");
    p.quiet();
    a.eq(opened.get(), 1, "같은 판이면 다시 열지 않는다");

    // 새 판: 통째로 다시 연다
    newer.set(true);
    p.eval("reload(1)");
    p.until("다시 열림", |_| opened.get() == 2);
    p.wait_shown("main");
    a.eq(opened.get(), 2, "판이 바뀌면 다시 연다");
    a.check(&mut c, "해시 주소 파일이 실리고 새 판이면 다시 연다");
}
