//! 노트 목록 정렬·촘촘한 줄·더 보기 덧붙이기(2026-12-20, 노트 0-1). 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 정렬: 거르는 줄의 「정렬」 을 펼쳐 고르면 그 순서로 다시 열리고, 고른 것은 기기에 남아 다음에 /notes 를 열 때도 그 순서다(찾는 중에는 빼고).
//! 촘촘한 줄: 「촘촘하게」 를 누르면 줄이 제목만 남고, 새로 열어도 그대로다.
//! 더 보기: 쪽을 옮기지 않고 다음 50줄만 목록 끝에 붙고 주소의 줄 수만 바뀐다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `NOTES_SORT_SHOTS=<폴더>` 를 주면 화면을 PNG 로 남긴다(눈으로 볼 때만).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTES_SORT_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const OVER: &str = "document.documentElement.scrollWidth - innerWidth";
const ROWS: &str = "document.querySelectorAll('main ul.log > li').length";

#[test]
fn notes_list_sorts_goes_dense_and_appends_more_in_place() {
    let rows = |n: i64| -> Vec<Value> {
        (0..n)
            .map(|i| {
                let title = if i == 1 {
                    "제목이 아주 길어서 한 줄에 다 들어가지 않는 노트의 제목이 여기까지 이어진다".to_owned()
                } else {
                    format!("노트 {i}")
                };
                with(
                    &note_row(100 + i, &title, json!(["메모", "꼬리표가긴태그", "셋째태그"]), "본문 첫 줄이 여기에 보인다"),
                    json!({"day": if i % 2 == 0 { "2025-03-04" } else { "2026-10-27" }}),
                )
            })
            .collect()
    };
    let list = |n: i64| with(&notes(), json!({"total": 120, "items": rows(n)}));
    let sorted = with(
        &notes(),
        json!({"total": 2, "items": [note_row(7, "가나다", json!(["메모"]), ""), note_row(8, "라마바", json!(["메모"]), "")]}),
    );
    let web = Web::start(
        board()
            .set("/items?kind=note&limit=50", list(50))
            .set("/items?kind=note&limit=100", list(100))
            .set("/items?kind=note&sort=title&limit=50", sorted)
            .set(
                "/items?kind=note&q=%EC%9E%8E&limit=50",
                with(&notes(), json!({"total": 1, "items": [note_row(9, "잎", json!(["메모"]), "")]})),
            ),
    );
    let mut c = Checks::new("browser_notes_sort.rs");
    let mut b = common::browser();
    for (width, phone) in [(1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&web.body(r.path()), ""),
            _ => Answer::Abort,
        });
        let tap = |p: &mut Page<'_>, sel: &str| if phone { p.tap(sel) } else { p.click(sel) };
        p.goto("https://engram.test/notes");
        p.wait_shown("main ul.log > li");
        p.eval("localStorage.clear()");
        p.goto("https://engram.test/notes");
        p.wait_shown("main .ndense");
        common::note_opts(&mut p);
        let mut a = Asserts::default();
        a.eq(p.eval(OVER), json!(0), "처음 화면 넘침 없음");
        a.eq(p.text("main ul.log > li .badge"), "2025/3/4 | mybot".to_owned(), "올해가 아닌 날짜에는 연도");
        shot(&mut p, &format!("{width}-list"));

        // 촘촘한 줄: 제목만 남고 줄이 낮아진다. 새로 열어도 그대로다
        let tall = p.rect("main ul.log > li").h;
        tap(&mut p, "main .ndense");
        let dense = p.eval(
            "(() => { const li = document.querySelector('main ul.log > li'); return { nd: document.body.classList.contains('nd'), \
            ex: getComputedStyle(li.querySelector('.ex')).display, tag: getComputedStyle(li.querySelector('.tag')).display, \
            on: document.querySelector('.ndense').getAttribute('aria-pressed'), h: li.getBoundingClientRect().height, \
            over: document.documentElement.scrollWidth - innerWidth }; })()",
        );
        a.eq(
            (dense["nd"].clone(), dense["ex"].clone(), dense["tag"].clone(), dense["on"].clone(), dense["over"].clone()),
            (json!(true), json!("none"), json!("none"), json!("true"), json!(0)),
            format!("촘촘하게 {dense}"),
        );
        a.ok(dense["h"].as_f64().is_some_and(|h| h < tall), format!("줄이 낮아진다 {tall} → {}", dense["h"]));
        shot(&mut p, &format!("{width}-dense"));
        p.goto("https://engram.test/notes");
        p.wait_for("document.body.classList.contains('nd')");
        common::note_opts(&mut p);
        tap(&mut p, "main .ndense");
        a.eq(p.eval("document.body.classList.contains('nd') || localStorage.getItem('ndense')"), json!(null), "다시 누르면 풀린다");

        // 더 보기: 쪽을 옮기지 않고 다음 50줄만 붙는다
        p.eval("window.__stay = 1");
        tap(&mut p, "main p.more a");
        p.wait_for(&format!("{ROWS} === 100"));
        let more = p.eval("(() => { const hs = [...document.querySelectorAll('main ul.log > li a[href^=\"/item/\"]')].map(x => x.getAttribute('href')); \
            return { stay: window.__stay === 1, path: location.pathname + location.search, uniq: new Set(hs).size, last: hs[99], \
            next: document.querySelector('main p.more a')?.getAttribute('href'), note: document.querySelector('main p.more .m')?.textContent, \
            from: sessionStorage.getItem('notes-from'), over: document.documentElement.scrollWidth - innerWidth }; })()");
        a.eq(
            more,
            json!({"stay": true, "path": "/notes?n=100", "uniq": 100, "last": "/item/199?in=all", "next": "/notes?n=150", "note": "100/120개 표시",
                   "from": null, "over": 0}),
            "더 보기는 그 자리에서 덧붙는다(목록 주소를 탭에 따로 남기지 않는다)",
        );
        shot(&mut p, &format!("{width}-more"));

        // 정렬: 펼쳐 고르면 그 순서로 열리고 기기에 남는다. 찾는 중에는 남긴 정렬을 따르지 않는다
        tap(&mut p, "main .nbar details.nsort > summary");
        let open = p.eval("(() => { const xs = [...document.querySelectorAll('.nsort .nsorts > .chip')], m = document.querySelector('main').getBoundingClientRect(); \
            return { n: xs.length, seen: xs.every(x => { const r = x.getBoundingClientRect(); return r.width > 0 && r.left >= m.left - 1 && r.right <= m.right + 1; }), \
            over: document.documentElement.scrollWidth - innerWidth }; })()");
        a.eq(open, json!({"n": 4, "seen": true, "over": 0}), "정렬을 펼치면 넷이 화면 안에 보인다");
        shot(&mut p, &format!("{width}-sort"));
        tap(&mut p, ".nsort a[data-sort='title']");
        p.wait_for("new URLSearchParams(location.search).get('sort') === 'title'");
        p.wait_shown("main ul.log > li");
        a.eq(p.text("main ul.log > li a[href^='/item/']"), "가나다".to_owned(), "제목순으로 열린다");
        p.goto("https://engram.test/notes");
        p.wait_for("new URLSearchParams(location.search).get('sort') === 'title'");
        common::note_opts(&mut p);
        a.eq(p.text("main .nsort > summary"), "정렬: 제목순".to_owned(), "다음에 열어도 고른 정렬");
        a.eq(p.eval(OVER), json!(0), "정렬한 화면 넘침 없음");
        p.goto("https://engram.test/notes?q=%EC%9E%8E");
        p.wait_shown("main .ndense");
        a.eq(p.eval("location.search"), json!("?q=%EC%9E%8E"), "찾는 중에는 잘 맞는 순서 그대로");
        // 기본을 고르면 남긴 정렬이 지워진다
        p.goto("https://engram.test/notes?sort=title");
        common::note_opts(&mut p);
        tap(&mut p, "main .nbar details.nsort > summary");
        tap(&mut p, ".nsort a[data-sort='']");
        p.wait_for(&format!("location.search === '' && {ROWS} === 50"));
        a.eq(p.eval("localStorage.getItem('nsort')"), json!(null), "기본으로 돌아가면 남기지 않는다");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{width}: 노트 목록 정렬·촘촘한 줄·더 보기"));
    }
}
