//! 목록 조건을 주소에(2026-12-20, 노트 1-2). 2560px, 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 조건이 걸린 목록에서 노트를 열면 주소에 그 조건이 `in=이름:값` 으로 실려 간다. 1440px 의 노트 한 장 화면은 왼쪽 목록을 그 주소로 읽는다:
//! 같은 목록이 뜨고, 그 안의 다른 노트로 가도, 주소로 바로 열어도(새로 고침·넘겨받은 링크) 같다. 탭에 사본을 남기지 않는다.
//! `in` 이 없는 주소는 기본 목록이고, 목록을 못 받아도 칸은 서 있다(본문이 밀리지 않는다). 폰은 왼쪽 목록이 없고 목록을 읽지도 않는다.
//! 2560px 의 목록은 옆 칸에 미리 읽는다. 조건이 실린 링크도 그대로 미리 읽고, 「한 장으로」 가 조건을 들고 간다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// `NOTES_IN_SHOTS=<폴더>` 를 주면 화면을 PNG 로 남긴다(눈으로 볼 때만).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTES_IN_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const OVER: &str = "document.documentElement.scrollWidth - innerWidth";
/// 왼쪽 목록 칸의 지금 모양.
const SIDE: &str = r#"(() => { const s = document.querySelector('.nlist'), r = s?.getBoundingClientRect(), m = document.querySelector('main').getBoundingClientRect();
  return { on: document.body.classList.contains('nl'), w: r ? r.width : null, clear: r ? m.left >= r.right - 1 : null,
    all: s?.querySelector('.nall')?.getAttribute('href') ?? null,
    rows: [...(s?.querySelectorAll('ul.log > li a[href^="/item/"]') ?? [])].map(a => a.textContent),
    hrefs: [...(s?.querySelectorAll('ul.log > li a[href^="/item/"]') ?? [])].map(a => a.getAttribute('href')),
    cur: [...(s?.querySelectorAll('a[aria-current]') ?? [])].map(a => a.textContent),
    kept: [sessionStorage.getItem('notes-from'), sessionStorage.getItem('notes-list')],
    over: document.documentElement.scrollWidth - innerWidth }; })()"#;

#[test]
fn opened_note_carries_the_list_condition_in_its_address() {
    let note = |id: i64, title: &str| {
        with(
            &said(),
            json!({"id": id, "title": title, "body": "본문", "body_parts": 1, "body_part": 1, "project_id": null, "tags": ["메모"]}),
        )
    };
    let narrowed = "/items?kind=note&tag=%EB%A9%94%EB%AA%A8&not_by=user&limit=50";
    let web = Web::with(
        board()
            .set(
                narrowed,
                with(
                    &notes(),
                    json!({"total": 2, "tags": [{"tag": "메모", "n": 2}],
                           "items": [note_row(7, "거른 첫 노트", json!(["메모"]), "첫 줄"), note_row(8, "거른 둘째 노트", json!(["메모"]), "")]}),
                ),
            )
            .set("/items?kind=note&by=user&limit=50", notes())
            .set("/item?id=7", note(7, "거른 첫 노트"))
            .set("/item?id=8", note(8, "거른 둘째 노트"))
            .set("/links?id=7", json!({"out": [], "in": []}))
            .set("/links?id=8", json!({"out": [], "in": []})),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let cond = "in=tag%3A%EB%A9%94%EB%AA%A8&in=who%3Abot";
    let listed = |seen: &[String]| seen.iter().filter(|p| p.starts_with("/items?kind=note")).cloned().collect::<Vec<_>>();
    let mut c = Checks::new("browser_notes_in.rs");
    let mut b = common::browser();
    for (width, phone) in [(2560, false), (1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            // 찾는 글이 실린 목록은 못 받는 것으로 친다(목록을 못 받아도 칸이 서는지 본다)
            "/notes" if r.param("q").is_some() => Answer::Abort,
            "/notes" | "/item/7" | "/item/8" => Answer::html(&web.body(r.path()), ""),
            _ => Answer::Abort,
        });
        let first = "main ul.log > li a[href^='/item/']";
        p.goto("https://engram.test/notes?tag=%EB%A9%94%EB%AA%A8&who=bot");
        p.wait_shown(first);
        let mut a = Asserts::default();
        a.eq(p.attr(first, "href"), Some(format!("/item/7?{cond}")), "목록 줄의 링크가 조건을 싣는다");
        a.eq(p.eval(OVER), json!(0), "목록 넘침 없음");

        // 노트를 열면 주소에 조건이 그대로 있다
        if width >= 1800 {
            // 미리 읽기: 조건이 실린 링크도 옆 칸에 펼치고, 「한 장으로」 는 그 링크 그대로다
            p.wait_for("document.querySelector('.npane .md')?.textContent.includes('본문')");
            a.eq(
                (
                    p.text(".npane h2"),
                    p.attr(".npfull", "href"),
                    p.eval("document.querySelector('main ul.log a[aria-current]')?.textContent"),
                ),
                ("거른 첫 노트".to_owned(), Some(format!("/item/7?{cond}")), json!("거른 첫 노트")),
                "미리 읽기와 한 장으로",
            );
        }
        web.clear();
        if phone {
            p.tap(first);
        } else if width >= 1800 {
            p.click(".npfull");
        } else {
            p.click(first);
        }
        p.wait_for("location.pathname === '/item/7'");
        p.wait_shown(".sheet.doc");
        a.eq(p.eval("location.search"), json!(format!("?{cond}")), "연 노트의 주소");
        if phone {
            // 폰은 왼쪽 목록이 없다. 목록을 읽지도 않는다
            a.eq((p.count(".nlist"), p.eval(OVER)), (0, json!(0)), "폰은 목록 칸 없음, 넘침 없음");
            a.eq(listed(&web.seen()), Vec::<String>::new(), "폰은 목록을 읽지 않는다");
            shot(&mut p, &format!("{width}-note"));
        } else {
            p.wait_for("document.querySelector('.nlist ul.log')");
            let got = p.eval(SIDE);
            a.eq(
                got,
                json!({"on": true, "w": 280, "clear": true, "all": "/notes?tag=%EB%A9%94%EB%AA%A8&who=bot",
                       "rows": ["거른 첫 노트", "거른 둘째 노트"], "hrefs": [format!("/item/7?{cond}"), format!("/item/8?{cond}")],
                       "cur": ["거른 첫 노트"], "kept": [null, null], "over": 0}),
                "왼쪽 목록은 주소의 조건으로 읽은 그 목록",
            );
            a.eq(listed(&web.seen()), vec![narrowed.to_owned()], "목록은 그 조건으로 한 번 읽는다");
            shot(&mut p, &format!("{width}-note"));

            // 왼쪽 목록에서 다른 노트로 가도 조건이 따라간다
            p.click(".nlist ul.log a[href^='/item/8']");
            p.wait_for("location.pathname === '/item/8'");
            p.wait_for("document.querySelector('.nlist ul.log')");
            let got = p.eval(SIDE);
            a.eq(
                (got["rows"].clone(), got["cur"].clone(), got["all"].clone(), got["over"].clone()),
                (
                    json!(["거른 첫 노트", "거른 둘째 노트"]),
                    json!(["거른 둘째 노트"]),
                    json!("/notes?tag=%EB%A9%94%EB%AA%A8&who=bot"),
                    json!(0),
                ),
                format!("목록 안에서 옮겨도 같은 목록 {got}"),
            );
            a.eq(p.eval("location.search"), json!(format!("?{cond}")), "옮겨 간 노트의 주소");

            // 조건 없는 주소는 기본 목록이다(탭에 남은 것을 따르지 않는다)
            p.goto("https://engram.test/item/7");
            p.wait_for("document.querySelector('.nlist ul.log')");
            let got = p.eval(SIDE);
            a.eq(
                (got["rows"].clone(), got["cur"].clone(), got["all"].clone(), got["hrefs"].clone()),
                (json!(["회고", "작업일지 한 줄"]), json!([]), json!("/notes"), json!(["/item/42", "/item/44"])),
                format!("조건 없이 열면 기본 목록 {got}"),
            );

            // 목록을 못 받아도 칸은 먼저 서 있다(본문이 뒤늦게 밀리지 않는다). 「노트 전체」 는 그 조건의 목록으로 간다
            p.goto("https://engram.test/item/7?in=q%3A%EC%97%86%EC%9D%8C&in=zzz");
            p.wait_shown(".nlist .nall");
            let got = p.eval(SIDE);
            a.eq(
                (got["on"].clone(), got["w"].clone(), got["clear"].clone(), got["all"].clone(), got["rows"].clone(), got["over"].clone()),
                (json!(true), json!(280), json!(true), json!("/notes?q=%EC%97%86%EC%9D%8C"), json!([]), json!(0)),
                format!("못 받은 목록 {got}"),
            );
        }
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 목록 조건을 주소에"));
    }
}
