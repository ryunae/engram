//! 노트 목록 머리(2026-12-16, UX 방향 「다」 첫 걸음): 검색, 한 줄 쓰기, 거르는 줄 한 줄. 첫 노트가 화면 위쪽에서 시작한다.
//! 1440px 부터는 목록이 미리 읽기 옆의 420px 칸이라(노트 1-5) 거르는 줄이 한 줄 더 접힌다. 그 폭의 상한은 40% 고, 한 칸으로 보는 1280px 는 35% 그대로다.
//! 태그는 한 줄이고 「태그 더 보기」 를 누르면 전부 나온다. 「끊긴 링크」 는 칩 하나고 누르면 목록이 나온다. 검색과 쓰기는 그대로다.
//! 폰(노트 1-7)에서는 한 줄 쓰기가 머리에서 빠져 [+] 단추 뒤로 간다. 머리는 검색과 거르는 줄이고 첫 노트가 더 위에서 시작한다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

/// `NOTES_HEAD_SHOTS=<폴더>` 를 주면 화면을 PNG 로 남긴다(눈으로 볼 때만).
fn shot(p: &mut engram_testkit::browser::Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTES_HEAD_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const SEEN: &str = r#"(() => { const q = s => document.querySelector(s), top = s => q(s).getBoundingClientRect().top, m = q('main').getBoundingClientRect();
  const row = [...document.querySelectorAll('.nbar > .chips > .chip')].map(x => x.getBoundingClientRect()), write = q('form.note[data-line]').checkVisibility();
  const line = ['form.note[data-line] > textarea', 'form.note[data-line] > .nfull', 'form.note[data-line] > button.pri'].map(s => q(s).getBoundingClientRect());
  return { first: top('main ul.log > li') / innerHeight, over: document.documentElement.scrollWidth - innerWidth, write,
    order: top('form[action="/notes"]') < top('.nbar') && (!write || top('form[action="/notes"]') < top('form.note[data-line]') && top('form.note[data-line]') < top('.nbar')) && top('.nbar') < top('main ul.log'),
    oneRow: new Set(row.map(r => Math.round(r.top))).size, chips: row.length,
    writeRow: new Set(line.map(r => Math.round(r.top))).size, sameShape: Math.round(line[1].height) === Math.round(line[2].height),
    hint: q('form.note[data-line] textarea').scrollHeight <= q('form.note[data-line] textarea').clientHeight,
    inside: [...document.querySelectorAll('.nbar > details > summary, .nbar > a.chip')].every(x => { const r = x.getBoundingClientRect(); return r.left >= m.left - 1 && r.right <= m.right + 1; }) }; })()"#;

#[test]
fn notes_list_starts_near_the_top_and_keeps_every_tool() {
    let mut tags: Vec<Value> = [("메모", 334), ("지식", 258)].iter().map(|(t, n)| json!({"tag": t, "n": n})).collect();
    tags.extend((0..40).map(|n| json!({"tag": format!("꼬리표{n}"), "n": 200 - n})));
    let rows: Vec<Value> = (0..30).map(|i| note_row(100 + i, &format!("노트 {i}"), json!(["메모"]), "본문 첫 줄")).collect();
    let dangling = json!([{"name": "없는이름", "n": 1, "items": [{"id": 100, "title": "노트 0"}]}]);
    let web = Web::start(
        board()
            .set("/items?kind=note&limit=50", with(&notes(), json!({"total": 30, "tags": tags, "items": rows})))
            .set("/dangling?limit=100", dangling),
    );
    let html = web.body("/notes");
    let mut c = Checks::new("browser_notes_head.rs");
    let mut b = common::browser();
    for (width, phone, scheme, most) in [
        (1440, false, "light", 0.4),
        (1280, false, "light", 0.35),
        (1280, false, "dark", 0.35),
        (390, true, "light", 0.4),
        (390, true, "dark", 0.4),
    ] {
        let at = format!("{width} {scheme}");
        let mut view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        view.color_scheme = scheme;
        let posts = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" if r.navigation => Answer::html(&html, ""),
            _ if r.method != "GET" => {
                posts.borrow_mut().push((r.pathname().to_owned(), r.json()));
                Answer::json(200, &json!({"ok": true, "id": 900}))
            }
            _ => Answer::Abort,
        });
        p.goto("https://engram.test/notes");
        p.wait_shown("main ul.log > li");
        let mut a = Asserts::default();
        let m = p.eval(SEEN);
        a.ok(m["first"].as_f64().is_some_and(|y| y <= most), format!("첫 노트가 화면 높이의 {} 지점(상한 {most})", m["first"]));
        // 폰은 한 줄 쓰기가 머리에 없다([+] 로 연다). 넓은 화면은 검색, 쓰기 한 줄, 태그 한 줄 순서다
        a.eq(
            (m["order"].clone(), m["oneRow"].clone(), m["chips"].clone(), m["write"].clone()),
            (json!(true), json!(1), json!(15), json!(!phone)),
            format!("검색, 쓰기 한 줄, 태그 한 줄 순서 {m}"),
        );
        a.eq((m["over"].clone(), m["inside"].clone()), (json!(0), json!(true)), format!("넘침 없음 {m}"));
        shot(&mut p, &format!("notes-{width}-{scheme}"));
        if phone {
            p.tap(".nplus");
            p.wait_shown("form.note[data-line] textarea");
            p.wait_animations();
            p.eval("document.activeElement.blur()");
        }
        // 넓은 화면은 글 칸, 편집기, 남기기가 한 줄이고 두 단추가 같은 모양이다. 폰의 칸은 열면서 글 칸에 커서가 가 도구 줄이 둘째 줄에 선다(모양은 browser_notes_steps 가 본다)
        let w = p.eval(SEEN);
        a.eq(
            (w["write"].clone(), w["hint"].clone(), w["over"].clone()),
            (json!(true), json!(true), json!(0)),
            format!("쓰기 칸이 보이고 안내 글 안 잘림 {w}"),
        );
        if !phone {
            a.eq((w["writeRow"].clone(), w["sameShape"].clone()), (json!(1), json!(true)), format!("쓰기 한 줄 {w}"));
        }
        if phone {
            shot(&mut p, &format!("notes-{width}-{scheme}-plus"));
            p.tap(".nplus");
            p.wait_for("!document.body.classList.contains('npl')");
        }

        // 「태그 더 보기」: 접힌 태그까지 전부 나오고 줄이 바뀐다. 다시 누르면 한 줄로 돌아간다
        let tap = |p: &mut engram_testkit::browser::Page<'_>, sel: &str| if phone { p.tap(sel) } else { p.click(sel) };
        tap(&mut p, ".nbar details.tags > summary");
        let open = p.eval("(() => { const xs = [...document.querySelectorAll('.nbar .chips > .chip')], m = document.querySelector('main').getBoundingClientRect(); \
            return { n: xs.length, seen: xs.every(x => { const r = x.getBoundingClientRect(); return r.width > 0 && r.left >= m.left - 1 && r.right <= m.right + 1; }), \
            over: document.documentElement.scrollWidth - innerWidth }; })()");
        a.eq(open, json!({"n": 43, "seen": true, "over": 0}), "태그 더 보기를 펼치면 전부 화면 안에 보인다");
        shot(&mut p, &format!("notes-{width}-{scheme}-tags"));
        tap(&mut p, ".nbar details.tags > summary");
        a.eq(p.eval("new Set([...document.querySelectorAll('.nbar > .chips > .chip')].map(x => Math.round(x.getBoundingClientRect().top))).size"), json!(1), "접으면 다시 한 줄");

        // 「끊긴 링크」 칩: 누르면 목록이 거르는 줄 아래에 나온다
        tap(&mut p, ".nbar details.dangle > summary");
        a.eq(p.visible(".nbar details.dangle a[href^='/open?name=']"), true, "끊긴 링크 목록");
        a.eq(p.eval("document.documentElement.scrollWidth - innerWidth"), json!(0), "끊긴 링크를 펼쳐도 넘치지 않는다");
        tap(&mut p, ".nbar details.dangle > summary");

        // 쓰기: 한 줄 쓰고 Enter 면 남긴다(폰은 [+] 로 칸을 열고)
        if phone {
            p.tap(".nplus");
            p.wait_shown("form.note[data-line] textarea");
        }
        p.focus("form.note[data-line] textarea");
        p.type_text("새로 남기는 글");
        p.press("Enter");
        p.until("남기기 요청", |_| !posts.borrow().is_empty());
        a.ok(posts.borrow().iter().any(|(_, body)| body.to_string().contains("새로 남기는 글")), format!("남긴 글 {:?}", posts.borrow()));

        // 검색: 칸에 쓰고 Enter 면 /notes?q= 로 간다
        p.goto("https://engram.test/notes");
        p.wait_shown("form[action='/notes'] input[type=search]");
        p.focus("form[action='/notes'] input[type=search]");
        p.type_text("찾을말");
        p.press("Enter");
        p.wait_for("new URLSearchParams(location.search).get('q') === '찾을말'");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{at}: 노트 목록 머리"));
    }
}
