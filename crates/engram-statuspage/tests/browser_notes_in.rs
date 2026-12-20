//! 목록 조건을 주소에(2026-12-20, 노트 1-2)와 노트 한 장 화면의 틀(노트 1-3). 2560px, 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 조건이 걸린 목록에서 노트를 열면 주소에 그 조건이 `in=이름:값` 으로 실려 간다. 1440px 의 노트 한 장 화면은 `/notes` 와 같은 틀이다:
//! 왼쪽에 나무(220px), 그 옆에 그 조건의 목록(280px), 나머지가 본문이고 서버가 같이 그린다(목록을 따로 받지 않는다).
//! 나무는 그 목록의 가지를 표시하고, 목록 안의 다른 노트로 가도, 주소로 바로 열어도(새로 고침·넘겨받은 링크) 같다. 탭에 사본을 남기지 않는다.
//! `in` 이 없는 주소는 기본 목록이고, 목록을 못 읽어도 칸은 서 있다. 「목록」 단추로 목록 칸만 접고 접은 것은 기기에 남는다.
//! 폰은 나무도 목록도 보이지 않는다(노트 화면 그대로). 2560px 의 목록은 옆 칸에 미리 읽는다. 조건이 실린 링크도 그대로 미리 읽고, 「한 장으로」 가 조건을 들고 간다.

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
/// 왼쪽 틀(나무와 목록 칸)의 지금 모양. `tree`·`list` 는 [왼쪽, 폭, 높이], `body` 는 본문 칸의 [왼쪽, 폭]이다.
const SIDE: &str = r#"(() => { const q = x => document.querySelector(x), box = (x, h) => { const e = q(x); if (!e?.checkVisibility()) return null;
    const r = e.getBoundingClientRect(); return h ? [r.left - q('main').getBoundingClientRect().left, r.width, r.height] : [r.left - q('main').getBoundingClientRect().left, r.width]; },
  s = q('.nlist');
  return { tree: box('main > details.ntree', 1), list: box('.nlist', 1), body: box('.sheet.doc'), shut: document.body.classList.contains('lshut'),
    here: q('.ntr [aria-current]')?.textContent ?? null, all: s?.querySelector('.nall')?.getAttribute('href') ?? null,
    rows: [...(s?.querySelectorAll('ul.log > li a[href^="/item/"]') ?? [])].map(a => a.textContent),
    hrefs: [...(s?.querySelectorAll('ul.log > li a[href^="/item/"]') ?? [])].map(a => a.getAttribute('href')),
    cur: [...(s?.querySelectorAll('a[aria-current]') ?? [])].map(a => a.textContent),
    kept: [sessionStorage.getItem('notes-from'), sessionStorage.getItem('notes-list')],
    over: document.documentElement.scrollWidth - innerWidth }; })()"#;

#[test]
fn opened_note_carries_the_list_condition_in_its_address() {
    // 본문에는 넓은 표와 끊을 데 없는 긴 주소를 둔다(좁아진 본문 칸에서 화면 밖으로 넘치지 않는지 본다)
    let wide = format!(
        "본문\n\n| 이름 | 하나 | 둘 | 셋 | 넷 | 다섯 | 여섯 |\n|---|---|---|---|---|---|---|\n| 줄 | {0} | {0} | {0} | {0} | {0} | {0} |\n\nhttps://example.com/{1}",
        "넓은 칸의 글",
        "a".repeat(200)
    );
    let note = |id: i64, title: &str| {
        with(
            &said(),
            json!({"id": id, "title": title, "body": wide, "body_parts": 1, "body_part": 1, "project_id": null, "tags": ["메모"]}),
        )
    };
    let narrowed = "/items?kind=note&tag=%EB%A9%94%EB%AA%A8&not_by=user&limit=50";
    let tree = json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "areas": [], "projects": [], "types": [],
                      "tags": [{"tag": "메모", "n": 2}, {"tag": "요리", "n": 1}], "today": []});
    let day = now_day();
    let web = Web::with(
        board()
            .set(format!("/note_tree?day={day}"), tree.clone())
            .set(format!("/note_tree?day={day}&who=bot"), tree)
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
            .set("/links?id=8", json!({"out": [], "in": []}))
            .set("/item/versions?id=7&limit=200", json!([]))
            // 긴 목록: 지금 노트(7)가 36번째 줄이다
            .set("/items?kind=note&by=user&type=%EA%B8%B4&limit=50", {
                let rows: Vec<_> = (0..40).map(|i| note_row(if i == 35 { 7 } else { 100 + i }, &format!("줄 {i}"), json!(["메모"]), "")).collect();
                with(&notes(), json!({"total": 40, "items": rows}))
            }),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let cond = "in=tag%3A%EB%A9%94%EB%AA%A8&in=who%3Abot";
    let listed = |seen: &[String]| seen.iter().filter(|p| p.starts_with("/items?kind=note")).cloned().collect::<Vec<_>>();
    let mut c = Checks::new("browser_notes_in.rs");
    let mut b = common::browser();
    for (width, phone) in [(2560, false), (1440, false), (1200, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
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
        p.wait_for("document.querySelector('.dochead .nlt')");
        let got = p.eval(SIDE);
        // 서버가 틀을 같이 그린다. 목록은 그 조건으로 한 번만 읽고, 브라우저가 따로 받지 않는다(`/notes` 는 위에서 한 번 열었을 뿐이다)
        a.eq(listed(&web.seen()), vec![narrowed.to_owned()], "목록은 그 조건으로 한 번 읽는다");
        if phone {
            // 폰은 나무도 목록도 보이지 않는다
            a.eq(
                (got["tree"].clone(), got["list"].clone(), got["over"].clone()),
                (json!(null), json!(null), json!(0)),
                format!("폰 {got}"),
            );
            shot(&mut p, &format!("{width}-note"));
        } else {
            let main = f64::from(width) - p.rect("main").w;
            a.eq(
                with(&got, json!({"body": null})),
                json!({"tree": [0, 220, 900], "list": [220, 280, 900], "body": null, "shut": false, "here": "메모2",
                       "all": "/notes?tag=%EB%A9%94%EB%AA%A8&who=bot",
                       "rows": ["거른 첫 노트", "거른 둘째 노트"], "hrefs": [format!("/item/7?{cond}"), format!("/item/8?{cond}")],
                       "cur": ["거른 첫 노트"], "kept": [null, null], "over": 0}),
                "나무 옆에 주소의 조건으로 읽은 그 목록",
            );
            // 본문은 목록 칸 오른쪽에서 시작하고 읽는 폭(680px)을 넘지 않는다
            let (x, w) = (got["body"][0].as_f64().unwrap(), got["body"][1].as_f64().unwrap());
            a.ok(x >= 500.0 && w > 300.0 && w <= 680.0 && main + x + w <= f64::from(width), format!("본문 칸 {got}"));
            // 「목록」 단추가 서고, 정보 칸은 1600px 아래에서 접혀 있다(손으로 편 적이 없는 기기). 「정보」 로 편 것은 남는다
            a.eq((p.visible(".dochead .nlt"), p.visible(".rail")), (true, width >= 1600), "「목록」 단추와 정보 칸");
            shot(&mut p, &format!("{width}-note"));
            if width < 1600 {
                p.click(".dochead .rlt");
                a.eq((p.visible(".rail"), p.eval(OVER)), (true, json!(0)), "정보 칸을 펴도 넘침 없음");
                shot(&mut p, &format!("{width}-info"));
            }

            // 목록에서 다른 노트로 가도 조건이 따라간다
            p.click(".nlist ul.log a[href^='/item/8']");
            p.wait_for("location.pathname === '/item/8'");
            p.wait_shown(".nlist ul.log");
            let got = p.eval(SIDE);
            a.eq(
                (got["rows"].clone(), got["cur"].clone(), got["all"].clone(), got["here"].clone(), got["over"].clone()),
                (
                    json!(["거른 첫 노트", "거른 둘째 노트"]),
                    json!(["거른 둘째 노트"]),
                    json!("/notes?tag=%EB%A9%94%EB%AA%A8&who=bot"),
                    json!("메모2"),
                    json!(0),
                ),
                format!("목록 안에서 옮겨도 같은 목록 {got}"),
            );
            a.eq(p.eval("location.search"), json!(format!("?{cond}")), "옮겨 간 노트의 주소");

            // 「목록」 단추는 목록 칸만 접는다. 나무는 남고 본문이 그 옆으로 온다. 접은 것은 다시 열어도 그대로다
            p.click(".dochead .nlt");
            let got = p.eval(SIDE);
            a.eq(
                (got["tree"].clone(), got["list"].clone(), got["shut"].clone(), got["over"].clone()),
                (json!([0, 220, 900]), json!(null), json!(true), json!(0)),
                format!("목록 칸 접기 {got}"),
            );
            a.ok(got["body"][0].as_f64().unwrap() >= 220.0, format!("접으면 본문이 나무 옆 {got}"));
            shot(&mut p, &format!("{width}-shut"));
            p.goto(&format!("https://engram.test/item/8?{cond}"));
            p.wait_shown(".dochead .nlt");
            a.eq(
                (p.eval(SIDE)["list"].clone(), p.attr(".nlt", "aria-pressed")),
                (json!(null), Some("false".to_owned())),
                "접은 것이 남는다",
            );
            p.click(".dochead .nlt");
            a.eq(p.eval(SIDE)["list"].clone(), json!([220, 280, 900]), "다시 펴기");

            // 조건 없는 주소는 기본 목록이다(탭에 남은 것을 따르지 않는다). 나무는 「전체」 를 표시한다
            p.goto("https://engram.test/item/7");
            p.wait_shown(".nlist ul.log");
            let got = p.eval(SIDE);
            a.eq(
                (got["rows"].clone(), got["cur"].clone(), got["all"].clone(), got["hrefs"].clone(), got["here"].clone()),
                (json!(["회고", "작업일지 한 줄"]), json!([]), json!("/notes"), json!(["/item/42", "/item/44"]), json!("전체993")),
                format!("조건 없이 열면 기본 목록 {got}"),
            );

            // 버전 관리 화면도 같은 틀이다
            p.goto(&format!("https://engram.test/item/7?old=0&{cond}"));
            p.wait_shown(".sheet.doc.olds");
            let got = p.eval(SIDE);
            a.eq(
                (got["tree"].clone(), got["list"].clone(), got["cur"].clone(), got["here"].clone(), got["over"].clone()),
                (json!([0, 220, 900]), json!([220, 280, 900]), json!(["거른 첫 노트"]), json!("메모2"), json!(0)),
                format!("버전 관리 화면 {got}"),
            );
            shot(&mut p, &format!("{width}-olds"));

            // 긴 목록의 뒤쪽 노트를 열면 목록 칸이 그 줄까지 내려가 있다(화면 전체는 움직이지 않는다)
            p.goto("https://engram.test/item/7?in=type%3A%EA%B8%B4");
            p.wait_for("document.querySelector('.dochead .nlt')");
            let seen = p.eval(
                r#"(() => { const s = document.querySelector('.nlist'), r = s.querySelector('a[aria-current]').getBoundingClientRect(), v = s.getBoundingClientRect();
                  return [s.querySelectorAll('ul.log > li').length, s.scrollTop > 0, r.top >= v.top && r.bottom <= v.bottom, scrollY]; })()"#,
            );
            a.eq(seen, json!([40, true, true, 0]), "지금 노트의 줄이 목록 칸 안에 보인다");

            // 목록을 못 읽어도 칸은 서 있다. 「노트 전체」 는 그 조건의 목록으로 간다. 모르는 이름은 버린다
            p.goto("https://engram.test/item/7?in=q%3A%EC%97%86%EC%9D%8C&in=zzz");
            p.wait_shown(".nlist .nall");
            let got = p.eval(SIDE);
            a.eq(
                (
                    got["tree"].clone(),
                    got["list"].clone(),
                    got["all"].clone(),
                    got["rows"].clone(),
                    got["here"].clone(),
                    got["over"].clone(),
                ),
                (json!([0, 220, 900]), json!([220, 280, 900]), json!("/notes?q=%EC%97%86%EC%9D%8C"), json!([]), json!(null), json!(0)),
                format!("못 읽은 목록 {got}"),
            );
        }
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 목록 조건을 주소에"));
    }
}
