//! 노트 목록의 쓴 사람 고르기와 거르기 칸(2026-12-20, 노트 0-2). 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 쓴 사람: 기본은 「내 글」 이고, 거르는 줄의 「쓴 사람」 을 펼쳐 「봇 글」 을 고르면 그 목록으로 다시 열린다.
//! 거르기: 「거르기」 를 펼치면 영역·프로젝트·틀·기간 칸이 화면 안에 다 보이고, 골라서 누르면 주소에 실려 다시 열린다. 「지우기」 는 거르기만 뺀다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// `NOTES_FILTER_SHOTS=<폴더>` 를 주면 화면을 PNG 로 남긴다(눈으로 볼 때만).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTES_FILTER_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const OVER: &str = "document.documentElement.scrollWidth - innerWidth";
/// 펼친 칸 안의 것들이 다 보이고 main 밖으로 나가지 않는가.
const INSIDE: &str = r#"(sel => { const xs = [...document.querySelectorAll(sel)], m = document.querySelector('main').getBoundingClientRect();
  return { n: xs.length, seen: xs.every(x => { const r = x.getBoundingClientRect(); return r.width > 0 && r.left >= m.left - 1 && r.right <= m.right + 1; }),
    over: document.documentElement.scrollWidth - innerWidth }; })"#;

#[test]
fn notes_list_picks_who_and_narrows_by_area_and_days() {
    let list = |title: &str| {
        with(
            &notes(),
            json!({"total": 1, "tags": [{"tag": "메모", "n": 60}, {"tag": "꼬리표가아주긴태그이름", "n": 9}],
                   "items": [note_row(7, title, json!(["메모"]), "본문 첫 줄이 여기에 보인다")]}),
        )
    };
    let long = "이름이 아주 길어서 고르는 칸을 넘치게 할 만한 프로젝트 이름이 여기까지 이어진다";
    let web = Web::with(
        board()
            .set("/items?kind=note&by=user&limit=50", list("내가 쓴 노트"))
            .set("/items?kind=note&not_by=user&limit=50", list("봇이 쓴 노트"))
            .set("/items?kind=note&not_by=user&area=21&from=2026-12-01&limit=50", list("거른 노트"))
            .set(
                "/projects?subkind=area",
                json!([sub(20, "큰 영역", "area"), with(&sub(21, "작은 영역", "area"), json!({"parent_id": 20}))]),
            )
            .set("/projects?subkind=client", json!([sub(10, long, "client")]))
            .set("/types", json!([{"name": "양식", "kind": "note"}, {"name": "틀 이름도 꽤 길게 지어 둔 것", "kind": "note"}])),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let mut c = Checks::new("browser_notes_filter.rs");
    let mut b = common::browser();
    for (width, phone) in [(1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&web.body(r.path()), ""),
            _ => Answer::Abort,
        });
        let tap = |p: &mut Page<'_>, sel: &str| if phone { p.tap(sel) } else { p.click(sel) };
        let first = "main ul.log > li a[href^='/item/']";
        p.goto("https://engram.test/notes");
        p.wait_shown("main .ndense");
        let mut a = Asserts::default();
        a.eq(p.text(first), "내가 쓴 노트".to_owned(), "기본은 내 글");
        // 쓴 사람과 거르기는 「정렬/거르기」 안에 접혀 있다. 건 것이 없으면 수가 없다
        a.eq(p.text("main .nopt > summary"), "정렬/거르기".to_owned(), "접힌 칩");
        common::note_opts(&mut p);
        a.eq(p.text("main .nwho > summary"), "쓴 사람: 내 글".to_owned(), "쓴 사람 칩");
        a.eq(p.eval(OVER), json!(0), "처음 화면 넘침 없음");
        shot(&mut p, &format!("{width}-list"));

        // 쓴 사람: 펼치면 셋이 화면 안에 보이고, 「봇 글」 을 고르면 그 목록으로 열린다
        tap(&mut p, "main .nbar details.nwho > summary");
        a.eq(p.eval(&format!("{INSIDE}('.nwho .nsorts > .chip')")), json!({"n": 3, "seen": true, "over": 0}), "쓴 사람 셋이 화면 안에");
        shot(&mut p, &format!("{width}-who"));
        tap(&mut p, ".nwho a[href='/notes?who=bot']");
        p.wait_for("location.search === '?who=bot'");
        p.wait_shown("main .ndense");
        a.eq(p.text(first), "봇이 쓴 노트".to_owned(), "봇 글 목록");
        a.eq(p.text("main .nopt > summary"), "정렬/거르기 1".to_owned(), "접힌 칩에 건 것의 수");
        common::note_opts(&mut p);
        a.eq(p.text("main .nwho > summary"), "쓴 사람: 봇 글".to_owned(), "고른 쪽이 칩에 적힌다");

        // 거르기: 펼치면 칸 다섯과 단추가 화면 안에 보인다. 골라서 누르면 주소에 실려 다시 열린다(쓴 사람은 들고 간다)
        tap(&mut p, "main .nbar details.nfil > summary");
        a.eq(
            p.eval(&format!("{INSIDE}('.nfilf select, .nfilf input[type=date], .nfilf button')")),
            json!({"n": 6, "seen": true, "over": 0}),
            "거르기 칸이 화면 안에",
        );
        shot(&mut p, &format!("{width}-filter"));
        p.eval("document.querySelector('.nfilf select[name=area]').value = '21'; document.querySelector('.nfilf input[name=from]').value = '2026-12-01'");
        tap(&mut p, ".nfilf button");
        p.wait_for("new URLSearchParams(location.search).get('area') === '21'");
        p.wait_shown("main .ndense");
        a.eq(p.text("main .nopt > summary"), "정렬/거르기 3".to_owned(), "쓴 사람 하나와 거르기 둘");
        common::note_opts(&mut p);
        let got = p.eval(
            "(() => { const u = new URLSearchParams(location.search), q = s => document.querySelector(s); \
            return { who: u.get('who'), from: u.get('from'), sum: q('.nfil > summary').textContent, area: q('.nfilf select[name=area]').selectedOptions[0].textContent, \
            day: q('.nfilf input[name=from]').value, wipe: q('.nfilf a.chip')?.getAttribute('href'), over: document.documentElement.scrollWidth - innerWidth }; })()",
        );
        a.eq(
            got,
            json!({"who": "bot", "from": "2026-12-01", "sum": "거르기 2", "area": "큰 영역 > 작은 영역", "day": "2026-12-01", "wipe": "/notes?who=bot", "over": 0}),
            "거른 화면",
        );
        a.eq(p.text(first), "거른 노트".to_owned(), "거른 목록");
        // 거른 채로 펼쳐도 넘치지 않고, 「지우기」 는 거르기만 뺀다
        tap(&mut p, "main .nbar details.nfil > summary");
        a.eq(
            p.eval(&format!("{INSIDE}('.nfilf select, .nfilf input[type=date], .nfilf button, .nfilf a.chip')")),
            json!({"n": 7, "seen": true, "over": 0}),
            "거른 뒤 칸과 지우기가 화면 안에",
        );
        shot(&mut p, &format!("{width}-filtered"));
        tap(&mut p, ".nfilf a.chip");
        p.wait_for("location.search === '?who=bot'");
        p.wait_shown("main .ndense");
        common::note_opts(&mut p);
        a.eq(p.text("main .nfil > summary"), "거르기".to_owned(), "지우면 거르기만 빠진다");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{width}: 노트 목록 쓴 사람·거르기"));
    }
}
