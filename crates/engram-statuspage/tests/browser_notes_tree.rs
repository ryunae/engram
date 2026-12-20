//! 노트 화면의 왼쪽 나무(2026-12-20, 노트 1-1). 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 넓은 화면: 나무가 목록 왼쪽 칸에 늘 펴져 있다. 폰: 나무가 한 단계다(노트 1-7). 목록 위 「< 목록 이름」 을 누르면 나무만 보이고, 가지를 누르면 그 목록이 열린다.
//! 가지를 펴면 기기에 남아 다시 열어도 펴져 있고, 가지를 누르면 그 조건의 목록이 열리며 그 줄이 표시된다.
//! 「이 가지만」 은 그 가지를 뿌리로 세우고 「전체 나무」 로 돌아온다. 넓은 화면의 나무 스크롤 자리는 가지를 눌러 다시 열려도 그대로다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// `NOTES_TREE_SHOTS=<폴더>` 를 주면 화면을 PNG 로 남긴다(눈으로 볼 때만).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTES_TREE_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const OVER: &str = "document.documentElement.scrollWidth - innerWidth";
/// 지금 가지로 표시된 줄의 글(이름과 수).
const HERE: &str = "document.querySelector('.ntr [aria-current]')?.textContent";
/// 나무의 보이는 줄이 모두 화면 폭 안에 있고 글이 줄 밖으로 넘치지 않는가.
const ROWS: &str = r#"(() => { const xs = [...document.querySelectorAll('.ntr .tl')].filter(x => x.checkVisibility());
  return { n: xs.length, inside: xs.every(x => { const r = x.getBoundingClientRect(); return r.width > 0 && r.left >= 0 && r.right <= innerWidth + 1; }),
    over: document.documentElement.scrollWidth - innerWidth }; })()"#;

/// 가지의 접는 표시(줄 맨 앞)를 누른다. 줄 가운데는 그 가지의 목록으로 가는 링크다.
fn fold(p: &mut Page<'_>, key: &str, phone: bool) {
    let sel = format!(".ntr details[data-k='{key}'] > summary");
    p.eval(&format!("document.querySelector(\"{sel}\").scrollIntoView({{block: 'center'}})"));
    let r = p.rect(&sel);
    // 손가락 기기에서는 접는 표시의 자리가 줄 높이만큼 넓다
    let (x, y) = (r.x + if phone { r.h / 2.0 } else { 9.0 }, r.y + r.h / 2.0);
    if phone {
        p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
        p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
    } else {
        p.click_at(x, y);
    }
}

#[test]
fn notes_tree_opens_branches_and_remembers() {
    let list = |title: &str| {
        with(
            &notes(),
            json!({"total": 1, "tags": [{"tag": "메모", "n": 60}], "items": [note_row(7, title, json!(["메모"]), "본문 첫 줄")]}),
        )
    };
    let long = "이름이 아주 길어서 나무 칸을 넘치게 할 만한 프로젝트 이름이 여기까지 이어진다";
    let tags: Vec<_> = (0..26).map(|i| json!({"tag": format!("태그{i}"), "n": if i < 23 { 30 - i } else { 1 }})).collect();
    let tree = json!({
        "total": 993, "bot": 133, "pinned": 2, "loose": 812,
        "areas": [{"id": 21, "name": "부엌", "parent_id": 20, "n": 24}, {"id": 20, "name": "집", "parent_id": null, "n": 124},
                  {"id": 30, "name": "일터", "parent_id": null, "n": 125}],
        "projects": [{"id": 10, "name": long, "subkind": "client", "n": 3, "areas": [21]}, {"id": 11, "name": "요리", "subkind": "project", "n": 111, "areas": [20]}],
        "types": [{"name": "레시피", "n": 111}, {"name": "틀 이름도 꽤 길게 지어 둔 것이라서 줄을 넘친다", "n": 2}],
        "tags": tags,
        "today": [{"id": 99, "title": "오늘 일기"}]
    });
    let day = now_day();
    let web = Web::with(
        board()
            .set("/items?kind=note&by=user&limit=50", list("내가 쓴 노트"))
            .set("/items?kind=note&by=user&area=20&limit=50", list("집 노트"))
            .set("/items?kind=note&tag=%ED%83%9C%EA%B7%B819&by=user&limit=50", list("태그 노트"))
            .set("/items?kind=note&not_by=user&limit=50", list("봇이 쓴 노트"))
            .set(format!("/note_tree?day={day}"), tree.clone())
            .set(format!("/note_tree?day={day}&who=bot"), with(&tree, json!({"total": 133, "areas": [], "projects": []}))),
        Opts { owner: Some("user"), ..Opts::default() },
    );
    let mut c = Checks::new("browser_notes_tree.rs");
    let mut b = common::browser();
    for (width, phone) in [(1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&web.body(r.path()), ""),
            _ => Answer::Abort,
        });
        let tap = |p: &mut Page<'_>, sel: &str| if phone { p.tap(sel) } else { p.click(sel) };
        let first = "main ul.log > li a[href^='/item/']";
        let ready = |p: &mut Page<'_>| p.wait_shown("main .ndense");
        // 폰에서는 화면이 열릴 때마다 목록 단계다. 「< 목록 이름」 으로 나무 단계에 가서 본다
        let unfold = |p: &mut Page<'_>| {
            if phone {
                p.tap("main > .nup");
                p.wait_for("document.body.classList.contains('nt1') && document.querySelector('main > details.ntree').open");
                p.wait_animations();
            }
        };
        p.goto("https://engram.test/notes");
        ready(&mut p);
        let mut a = Asserts::default();
        a.eq(p.text(first), "내가 쓴 노트".to_owned(), "기본은 내 글");
        a.eq(p.eval(OVER), json!(0), "처음 화면 넘침 없음");
        if phone {
            a.ok(!p.visible("main > details.ntree"), "폰의 목록 단계에는 나무가 없다");
            a.ok(p.visible("main > .nup") && !p.visible("main > .head"), "제목 자리에 「< 목록 이름」 이 선다");
        } else {
            // 넓은 화면: 나무는 목록 왼쪽 칸에 펴져 있고 칩은 없다
            let (t, l) = (p.rect("main > details.ntree"), p.rect("main .sheet"));
            a.ok(t.w == 220.0 && t.x + t.w <= l.x && t.y == 0.0 && t.h == 900.0, format!("나무 칸 {t:?}, 목록 {l:?}"));
            a.ok(!p.visible("main > details.ntree > summary"), "넓은 화면에는 칩이 없다");
        }
        shot(&mut p, &format!("{width}-1-first"));
        unfold(&mut p);
        // 맨 위 줄들과 접힌 가지: 전체·고정·오늘·최근, 영역 둘, 태그·틀, 정리 안 됨·봇이 쓴 글
        a.eq(p.eval(ROWS), json!({"n": 10, "inside": true, "over": 0}), "접힌 나무의 줄이 화면 안에");
        a.eq(p.eval(HERE), json!("전체993"), "거르지 않은 화면은 「전체」");
        shot(&mut p, &format!("{width}-2-tree"));

        // 가지를 편다: 영역 안의 작은 영역과 프로젝트, 태그. 긴 이름은 줄 안에서 잘린다
        for key in ["a20", "a21", "tags", "types", "today"] {
            fold(&mut p, key, phone);
            p.wait_for(&format!("document.querySelector(\".ntr details[data-k='{key}']\").open"));
        }
        p.wait_animations();
        a.eq(p.eval(ROWS), json!({"n": 38, "inside": true, "over": 0}), "편 나무의 줄이 화면 안에");
        a.eq(
            p.eval("JSON.parse(localStorage.getItem('ntree'))"),
            json!({"a20": 1, "a21": 1, "tags": 1, "types": 1, "today": 1}),
            "편 가지가 기기에 남는다",
        );
        a.eq(p.attr(".ntr details[data-k='today'] a.tl", "href"), Some("/item/99".to_owned()), "오늘 가지는 그날 노트로");
        shot(&mut p, &format!("{width}-3-open"));

        // 넓은 화면: 나무를 내려 두고 가지를 누르면, 다시 열린 화면에서도 그 자리다
        if !phone {
            p.eval("document.querySelector('main > details.ntree').scrollTop = 150");
            p.wait_for("document.querySelector('main > details.ntree').scrollTop === 150");
        }
        // 태그 가지를 누른다: 그 태그의 목록이 열리고 그 줄이 표시된다. 편 가지는 그대로 펴져 있다
        p.eval("document.querySelector(\".ntr a.tl[href='/notes?tag=%ED%83%9C%EA%B7%B819']\").scrollIntoView({block: 'center'})");
        tap(&mut p, ".ntr a.tl[href='/notes?tag=%ED%83%9C%EA%B7%B819']");
        p.wait_for("new URLSearchParams(location.search).get('tag') === '태그19'");
        ready(&mut p);
        a.eq(p.text(first), "태그 노트".to_owned(), "태그 가지의 목록");
        if phone {
            a.ok(!p.visible("main > details.ntree") && p.visible(first), "가지를 누르면 그 목록 단계다(나무는 숨는다)");
        } else {
            a.ok(p.eval("document.querySelector('main > details.ntree').scrollTop").as_f64().unwrap() > 100.0, "나무 스크롤 자리가 남는다");
        }
        unfold(&mut p);
        a.eq(p.eval(HERE), json!("태그1911"), "지금 가지 표시");
        a.eq(
            p.eval("[...document.querySelectorAll('.ntr details[data-k]')].filter(d => d.open).map(d => d.dataset.k).sort()"),
            json!(["a20", "a21", "tags", "today", "types"]),
            "편 가지가 다시 열어도 펴져 있다",
        );
        a.eq(p.eval(OVER), json!(0), "태그 목록 넘침 없음");
        shot(&mut p, &format!("{width}-4-tag"));

        // 가지를 접으면 그것도 남는다. 영역 가지를 누르면 그 영역의 목록이다
        fold(&mut p, "tags", phone);
        p.wait_for("!document.querySelector(\".ntr details[data-k='tags']\").open");
        a.eq(p.eval("JSON.parse(localStorage.getItem('ntree')).tags"), json!(0), "접은 것도 남는다");
        p.eval("document.querySelector(\".ntr a.tl[href='/notes?area=20']\").scrollIntoView({block: 'center'})");
        tap(&mut p, ".ntr a.tl[href='/notes?area=20']");
        p.wait_for("location.search === '?area=20'");
        ready(&mut p);
        a.eq(p.text(first), "집 노트".to_owned(), "영역 가지의 목록");
        // 거르기 칸은 「정렬/거르기」 안에 접혀 있다. 접힌 칩에 건 것의 수가 보인다
        a.eq(
            (p.text("main .nopt > summary"), p.eval("document.querySelector('main .nfil > summary').textContent")),
            ("정렬/거르기 1".to_owned(), json!("거르기 1")),
            "거르기 칸도 같은 조건을 안다",
        );
        unfold(&mut p);
        a.eq(p.eval(HERE), json!("집124"), "영역 줄 표시");

        // 「이 가지만」: 그 가지가 뿌리로 서고 다른 가지는 없다. 보던 조건은 그대로다. 「전체 나무」 로 돌아온다
        if !phone {
            p.hover(".ntr details[data-k='a20'] > summary");
        }
        tap(&mut p, ".ntr details[data-k='a20'] > summary > .th");
        p.wait_for("new URLSearchParams(location.search).get('root') === '20'");
        ready(&mut p);
        unfold(&mut p);
        a.eq(p.text(first), "집 노트".to_owned(), "뿌리를 바꿔도 목록은 그대로");
        a.eq(
            p.eval("({ up: document.querySelector('.ntr .tup')?.getAttribute('href'), tags: !!document.querySelector(\".ntr details[data-k='tags']\"), \
                    kept: [...document.querySelectorAll('main .nbar a.chip, .ntr a.tl')].filter(x => x.pathname === '/notes').every(x => x.search.includes('root=20') || x.matches('.tup')) })"),
            json!({"up": "/notes?area=20", "tags": false, "kept": true}),
            "뿌리 나무",
        );
        a.eq(p.eval(ROWS), json!({"n": 5, "inside": true, "over": 0}), "뿌리 나무의 줄이 화면 안에");
        shot(&mut p, &format!("{width}-5-root"));
        tap(&mut p, ".ntr .tup");
        p.wait_for("location.search === '?area=20'");
        ready(&mut p);
        unfold(&mut p);

        // 봇이 쓴 글: 쓴 사람이 바뀌고 나무의 수도 봇 글 기준이다
        p.eval("document.querySelector(\".ntr a.tl[href='/notes?who=bot']\").scrollIntoView({block: 'center'})");
        tap(&mut p, ".ntr a.tl[href='/notes?who=bot']");
        p.wait_for("location.search === '?who=bot'");
        ready(&mut p);
        a.eq(p.text(first), "봇이 쓴 노트".to_owned(), "봇 글 목록");
        a.eq(
            (p.text("main .nopt > summary"), p.eval("document.querySelector('main .nwho > summary').textContent")),
            ("정렬/거르기 1".to_owned(), json!("쓴 사람: 봇 글")),
            "쓴 사람 칩도 따라간다",
        );
        unfold(&mut p);
        a.eq(p.eval(HERE), json!("봇이 쓴 글133"), "봇 줄 표시");
        a.eq(p.eval(OVER), json!(0), "봇 글 화면 넘침 없음");
        shot(&mut p, &format!("{width}-6-bot"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{width}: 노트 나무"));
    }
    // 나무 칸이 서는 가장 좁은 폭(1200)과, 미리 읽기 칸까지 세 칸이 서는 폭(1800)에서도 넘치지 않는다
    for width in [1200, 1800] {
        let mut p = b.page(View::new(width, 900), |r: &Req| match r.pathname() {
            "/notes" => Answer::html(&web.body(r.path()), ""),
            _ => Answer::Abort,
        });
        p.goto("https://engram.test/notes");
        p.wait_shown("main .ndense");
        let mut a = Asserts::default();
        let (t, l) = (p.rect("main > details.ntree"), p.rect("main .sheet"));
        a.ok(t.w == 220.0 && t.x + t.w <= l.x && l.x + l.w <= f64::from(width), format!("나무 칸 {t:?}, 목록 {l:?}"));
        a.eq(p.eval(OVER), json!(0), "넘침 없음");
        if width == 1800 {
            let pane = p.rect("aside.npane");
            a.ok(l.x + l.w <= pane.x && pane.x + pane.w <= 1800.0, format!("미리 읽기 칸 {pane:?}, 목록 {l:?}"));
        }
        shot(&mut p, &format!("{width}-first"));
        a.check(&mut c, format!("{width}: 노트 나무 칸"));
    }
}
