//! 최근 연 항목(2026-12-20, 노트 1-8). 번호가 서버 설정에 쌓여 맥과 폰이 같은 줄을 본다. 1440px 와 390px 폰에서 본다.
//! 빠른 열기(⌘K): 창을 열 때 서버의 줄(`/go`)을 읽어 「최근」 으로 보인다. 마지막으로 읽은 줄은 기기에 남아 답이 없을 때도 보인다.
//! 노트 나무: 「최근」 가지를 펴면 최근 연 노트가 나오고 누르면 그 노트로 간다. 어느 단계에서도 가로 넘침이 없다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const OVER: &str = "document.documentElement.scrollWidth - innerWidth";
/// 빠른 열기의 「최근」 줄 `[주소, 아이콘, 제목]` 과 창이 화면 안에 있는지.
const ROWS: &str = r#"(() => { const d = document.querySelector('dialog.go'); if (!d) return null;
  const r = d.getBoundingClientRect(), as = [...d.querySelectorAll('li a')].filter(a => a.querySelector('.m')?.textContent === '최근');
  return {rows: as.map(a => [a.getAttribute('href'), a.querySelector('use').getAttribute('href'), a.querySelector('.n').textContent]),
    fits: r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight, over: document.documentElement.scrollWidth - innerWidth,
    inside: as.every(a => { const b = a.getBoundingClientRect(); return b.left >= r.left && b.right <= r.right; })}; })()"#;

#[test]
fn quick_open_reads_recent_from_the_server() {
    let w = Web::start(board());
    let html = w.body(&format!("/?at={AT}"));
    let long = "아주 긴 제목 ".repeat(20);
    let mut c = Checks::new("browser_recent.rs");
    let mut b = common::browser();
    for (wide, high) in [(1440, 900), (390, 844)] {
        let view = if wide > 700 { View::new(wide, high) } else { View::new(wide, high).phone() };
        let (down, mut asked) = (std::cell::Cell::new(false), 0);
        let mut p = b.page(view, |r: &Req| {
            if r.pathname() == "/go" {
                asked += 1;
                if down.get() {
                    return Answer::json(502, &json!({}));
                }
                return Answer::json(
                    200,
                    &json!({"items": [], "recent": [
                        {"href": "/item/50", "title": long, "kind": "note"}, {"href": "/project/2", "title": "닭 일감", "kind": "project"},
                        {"href": "/item/7", "title": "닭 사기", "kind": "task"}, {"href": "javascript:alert(1)", "title": "나쁜 주소", "kind": "note"}]}),
                );
            }
            if !r.navigation {
                return Answer::Abort;
            }
            Answer::html(&html, "")
        });
        let mut a = Asserts::default();
        let want =
            json!([["/item/50", "#i-file-text", long], ["/project/2", "#i-folder", "닭 일감"], ["/item/7", "#i-list-todo", "닭 사기"]]);
        // 처음 여는 기기: 기기에 남은 것이 없어도 서버의 줄이 온다. 항목 주소가 아닌 줄은 버린다
        p.goto(&format!("http://engram.test/?at={AT}"));
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        p.wait_for("[...document.querySelectorAll('dialog.go .m')].filter(m => m.textContent === '최근').length === 3");
        let got = p.eval(ROWS);
        a.eq(got["rows"].clone(), want.clone(), "서버의 최근 줄이 종류 아이콘과 함께 맨 위에");
        a.eq(
            (got["fits"].clone(), got["over"].clone(), got["inside"].clone()),
            (json!(true), json!(0), json!(true)),
            "긴 제목도 창 안에서 잘리고 가로로 넘치지 않는다",
        );
        a.eq(p.eval("document.querySelector('dialog.go a.on').getAttribute('href')"), json!("/item/50"), "새로 온 맨 위 줄이 골라진다");
        p.press("Escape");
        p.wait_for("!document.querySelector('dialog.go')");

        // 서버가 답하지 않아도 마지막으로 읽은 줄이 바로 보인다. 지금 보는 항목은 줄에서 빠진다
        down.set(true);
        p.goto("http://engram.test/item/50");
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        a.eq(p.eval(ROWS)["rows"].clone(), json!([want[1], want[2]]), "기기에 남은 줄, 지금 화면은 빼고");
        p.type_text("사기");
        a.eq(p.eval(ROWS)["rows"].clone(), json!([want[2]]), "친 말로 최근 줄을 좁힌다");
        drop(p);
        a.eq(asked, 2, "창을 열 때마다 한 번만 읽는다");
        a.check(&mut c, format!("{wide}: 빠른 열기의 최근"));
    }
}

#[test]
fn notes_tree_recent_branch_lists_opened_notes() {
    let long = "최근에 연 노트인데 제목이 아주 길어서 나무 칸을 넘치게 할 만한 제목이 여기까지 이어진다";
    let tree = json!({
        "total": 3, "bot": 0, "pinned": 0, "loose": 3, "areas": [], "projects": [], "types": [], "tags": [], "today": [],
        "recent": [{"id": 7, "kind": "note", "title": long}, {"id": 8, "kind": "note", "title": "둘째 노트"}]
    });
    let list = with(&notes(), json!({"total": 1, "tags": [], "items": [note_row(7, "내가 쓴 노트", json!([]), "본문 첫 줄")]}));
    let day = now_day();
    let web = Web::with(
        board().set("/items?kind=note&by=user&limit=50", list).set(format!("/note_tree?day={day}"), tree),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let mut c = Checks::new("browser_recent.rs");
    let mut b = common::browser();
    for (width, phone) in [(1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut opened: Vec<String> = Vec::new();
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&web.body(r.path()), ""),
            path if r.navigation => {
                opened.push(path.to_owned());
                Answer::html("<!doctype html><title>노트</title><main>노트</main>", "")
            }
            _ => Answer::Abort,
        });
        p.goto("https://engram.test/notes");
        p.wait_shown("main .ndense");
        let mut a = Asserts::default();
        if phone {
            // 폰의 나무는 한 단계다(노트 1-7): 목록 위 「< 목록 이름」 으로 간다
            p.tap("main > .nup");
            p.wait_for("document.body.classList.contains('nt1') && document.querySelector('main > details.ntree').open");
            p.wait_animations();
        }
        let branch = ".ntr details[data-k='recent']";
        a.eq(p.eval(&format!("document.querySelector(\"{branch}\").open")), json!(false), "처음에는 접혀 있다");
        a.eq(p.attr(&format!("{branch} > summary > a.tl"), "href"), Some("/notes?sort=edited".to_owned()), "줄은 최근 고친 순 목록으로");
        // 접는 표시(줄 맨 앞)를 눌러 편다. 손가락 기기에서는 그 자리가 줄 높이만큼 넓다
        let r = p.rect(&format!("{branch} > summary"));
        let (x, y) = (r.x + if phone { r.h / 2.0 } else { 9.0 }, r.y + r.h / 2.0);
        if phone {
            p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
            p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
        } else {
            p.click_at(x, y);
        }
        p.wait_for(&format!("document.querySelector(\"{branch}\").open"));
        p.wait_animations();
        a.eq(
            p.eval(&format!(
                "(() => {{ const xs = [...document.querySelectorAll(\"{branch} ul a.tl\")]; return {{ rows: xs.map(x => [x.getAttribute('href'), x.textContent]), \
                 inside: xs.every(x => {{ const r = x.getBoundingClientRect(); return r.width > 0 && r.left >= 0 && r.right <= innerWidth + 1; }}), \
                 cut: xs[0].querySelector('.tn').scrollWidth > xs[0].querySelector('.tn').clientWidth }}; }})()"
            )),
            json!({"rows": [["/item/7", long], ["/item/8", "둘째 노트"]], "inside": true, "cut": true}),
            "가지 밑에 최근 연 노트, 긴 제목은 줄 안에서 잘린다",
        );
        a.eq(p.eval(OVER), json!(0), "편 가지 넘침 없음");
        a.eq(p.eval("JSON.parse(localStorage.getItem('ntree')).recent"), json!(1), "편 것이 기기에 남는다");
        let second = format!("{branch} ul a.tl[href='/item/8']");
        if phone {
            p.tap(&second);
        } else {
            p.click(&second);
        }
        p.until("노트를 누르면 그 노트로 간다", |p| p.held() == 0 && p.eval("location.pathname").as_str() == Some("/item/8"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.eq(opened, vec!["/item/8".to_owned()], "노트 화면이 한 번 열렸다");
        a.check(&mut c, format!("{width}: 나무의 최근 가지"));
    }
}
