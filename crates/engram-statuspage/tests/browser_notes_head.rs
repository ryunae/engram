//! 노트 목록 머리(2026-12-16, UX 방향 「다」 첫 걸음. 2026-12-21 에 줄임): 검색, 거르는 줄 한 줄. 첫 노트가 화면 위쪽에서 시작한다.
//! 거르는 줄은 어느 폭에서나 한 줄이다: 태그 + 「태그 더 보기」 + 「정렬/거르기」. 정렬, 쓴 사람, 거르기, 끊긴 링크, 기억, 틀 관리는 「정렬/거르기」 를 펴면 나온다.
//! 한 줄 쓰기는 어느 폭에서나 접혀 있고 [+] 단추로 편다(폰은 노트 1-7 부터, 넓은 화면은 2026-12-21 부터. 편집기는 ⌥N).
//! 첫 노트 높이의 상한(화면 높이에 대한 몫, 900px·폰 844px): 1440px 와 1280px 는 22%, 폰은 25%. 예전 상한은 1440px 40%, 1280px 35%, 폰 40% 였다.
//! 태그는 한 줄이고 「태그 더 보기」 를 누르면 전부 나온다. 「끊긴 링크」 는 칩 하나고 누르면 목록이 나온다. 검색과 쓰기는 그대로다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

/// 첫 노트가 시작하는 높이의 상한(화면 높이에 대한 몫). 넓은 화면은 900px, 폰은 844px 높이다.
const MOST_WIDE: f64 = 0.22;
const MOST_PHONE: f64 = 0.25;

/// `NOTES_HEAD_SHOTS=<폴더>` 를 주면 화면을 PNG 로 남긴다(눈으로 볼 때만).
fn shot(p: &mut engram_testkit::browser::Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTES_HEAD_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const SEEN: &str = r#"(() => { const q = s => document.querySelector(s), all = s => [...document.querySelectorAll(s)], top = s => q(s).getBoundingClientRect().top, m = q('main').getBoundingClientRect();
  const row = all('.nbar > .chips > .chip').map(x => x.getBoundingClientRect()), write = q('form.note[data-line]').checkVisibility();
  const line = ['form.note[data-line] > textarea', 'form.note[data-line] > .nfull'].map(s => q(s).getBoundingClientRect());
  const b = q('.nplus')?.getBoundingClientRect(), h = q('main > .head').getBoundingClientRect(), t = q('.npt')?.checkVisibility() ? q('.npt').getBoundingClientRect() : null;
  return { first: top('main ul.log > li') / innerHeight, over: document.documentElement.scrollWidth - innerWidth, write,
    order: top('form[action="/notes"]') < top('.nbar') && (!write || top('form[action="/notes"]') < top('form.note[data-line]') && top('form.note[data-line]') < top('.nbar')) && top('.nbar') < top('main ul.log'),
    oneRow: new Set(row.map(r => Math.round(r.top))).size, chips: row.length,
    barRow: new Set(all('.nbar > .chips > .chip, .nbar > details > summary').map(x => Math.round(x.getBoundingClientRect().top))).size,
    tools: all('.nopts > *').filter(x => x.checkVisibility()).length,
    plus: !!b && b.width > 0 && b.right <= m.right + 1 && document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2)?.closest('.nplus') === q('.nplus'),
    inHead: !!b && b.top >= h.top - 1 && b.bottom <= h.bottom + 1 && (!t || b.right <= t.left),
    writeRow: new Set(line.map(r => Math.round(r.top))).size,
    hint: q('form.note[data-line] textarea').scrollHeight <= q('form.note[data-line] textarea').clientHeight,
    inside: all('.nbar > details > summary, .nopts > details > summary, .nopts > a.chip, .nopts > button').filter(x => x.checkVisibility()).every(x => { const r = x.getBoundingClientRect(); return r.left >= m.left - 1 && r.right <= m.right + 1; }) }; })()"#;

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
    let broken = web.body("/notes/broken");
    let mut c = Checks::new("browser_notes_head.rs");
    let mut b = common::browser();
    for (width, phone, scheme, most) in [
        (1440, false, "light", MOST_WIDE),
        (1280, false, "light", MOST_WIDE),
        (1280, false, "dark", MOST_WIDE),
        (390, true, "light", MOST_PHONE),
        (390, true, "dark", MOST_PHONE),
    ] {
        let at = format!("{width} {scheme}");
        let mut view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        view.color_scheme = scheme;
        let posts = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/notes" if r.navigation => Answer::html(&html, ""),
            "/notes/broken" => Answer::json(200, &serde_json::from_str::<Value>(&broken).unwrap()),
            _ if r.method != "GET" => {
                posts.borrow_mut().push((r.pathname().to_owned(), r.json()));
                Answer::json(200, &json!({"ok": true, "id": 900}))
            }
            _ => Answer::Abort,
        });
        let tap = |p: &mut engram_testkit::browser::Page<'_>, sel: &str| if phone { p.tap(sel) } else { p.click(sel) };
        p.goto("https://engram.test/notes");
        p.wait_shown("main ul.log > li");
        p.wait_shown(".nplus");
        let mut a = Asserts::default();
        let m = p.eval(SEEN);
        a.ok(m["first"].as_f64().is_some_and(|y| y <= most), format!("첫 노트가 화면 높이의 {} 지점(상한 {most})", m["first"]));
        // 머리는 검색과 거르는 줄 한 줄이다: 태그, 「태그 더 보기」, 「정렬/거르기」 가 한 줄에 서고 한 줄 쓰기와 도구는 접혀 있다
        a.eq(
            (m["order"].clone(), m["oneRow"].clone(), m["chips"].clone(), m["barRow"].clone(), m["write"].clone(), m["tools"].clone()),
            (json!(true), json!(1), json!(15), json!(1), json!(false), json!(0)),
            format!("검색, 거르는 줄 한 줄 순서 {m}"),
        );
        a.eq((m["over"].clone(), m["inside"].clone()), (json!(0), json!(true)), format!("넘침 없음 {m}"));
        // [+]: 넓은 화면은 제목 줄 오른쪽(「미리 읽기」 앞), 폰은 「< 목록 이름」 줄 오른쪽(browser_notes_steps 가 본다)
        a.eq((m["plus"].clone(), m["inHead"].clone()), (json!(true), json!(!phone)), format!("[+] 자리 {m}"));
        shot(&mut p, &format!("notes-{width}-{scheme}"));

        // [+] 를 누르면 한 줄 쓰기가 검색 아래에 펴지고 글 칸에 커서가 간다
        tap(&mut p, ".nplus");
        p.wait_shown("form.note[data-line] textarea");
        p.wait_animations();
        a.eq(p.eval("document.activeElement === document.querySelector('form.note[data-line] textarea')"), json!(true), "글 칸에 커서");
        p.eval("document.activeElement.blur()");
        // 글 칸과 「편집기」 가 한 줄이다. 칸을 열면서 글 칸에 커서가 가 도구 줄(미리보기, 그림, 파일, 남기기)이 둘째 줄에 선다(폰의 모양은 browser_notes_steps 가 본다)
        let w = p.eval(SEEN);
        a.eq(
            (w["write"].clone(), w["order"].clone(), w["hint"].clone(), w["over"].clone(), w["plus"].clone(), w["writeRow"].clone()),
            (json!(true), json!(true), json!(true), json!(0), json!(true), json!(1)),
            format!("쓰기 칸이 검색 아래에 보이고 안내 글 안 잘림 {w}"),
        );
        shot(&mut p, &format!("notes-{width}-{scheme}-plus"));
        tap(&mut p, ".nplus");
        p.wait_for("!document.body.classList.contains('npl')");
        a.eq(p.eval(SEEN)["write"].clone(), json!(false), "[+] 를 다시 누르면 접힌다");

        // 창 폭이 바뀌면 [+] 가 자리를 옮긴다: 1200px 아래는 머리 줄 앞(main 바로 아래), 그 위는 제목 줄 안
        if !phone {
            let head = "document.querySelector('.nplus').parentElement === document.querySelector('main > .head')";
            p.call("Emulation.setDeviceMetricsOverride", json!({"width": 1000, "height": 900, "deviceScaleFactor": 1, "mobile": false}));
            p.wait_for(&format!("!({head})"));
            a.eq(p.eval(SEEN)["plus"].clone(), json!(true), "좁히면 [+] 는 머리 줄 앞");
            p.call("Emulation.setDeviceMetricsOverride", json!({"width": width, "height": 900, "deviceScaleFactor": 1, "mobile": false}));
            p.wait_for(head);
            a.eq(p.count(".nplus"), 1, "[+] 는 하나");
        }

        // 「태그 더 보기」: 접힌 태그까지 전부 나오고 줄이 바뀐다. 다시 누르면 한 줄로 돌아간다
        tap(&mut p, ".nbar details.tags > summary");
        let open = p.eval("(() => { const xs = [...document.querySelectorAll('.nbar .chips > .chip')], m = document.querySelector('main').getBoundingClientRect(); \
            return { n: xs.length, seen: xs.every(x => { const r = x.getBoundingClientRect(); return r.width > 0 && r.left >= m.left - 1 && r.right <= m.right + 1; }), \
            over: document.documentElement.scrollWidth - innerWidth }; })()");
        a.eq(open, json!({"n": 43, "seen": true, "over": 0}), "태그 더 보기를 펼치면 전부 화면 안에 보인다");
        shot(&mut p, &format!("notes-{width}-{scheme}-tags"));
        tap(&mut p, ".nbar details.tags > summary");
        a.eq(p.eval(SEEN)["barRow"].clone(), json!(1), "접으면 다시 한 줄");

        // 「정렬/거르기」: 정렬, 촘촘하게, 거르기, 끊긴 링크, 기억, 틀 관리가 그 아래에 나온다
        tap(&mut p, ".nbar details.nopt > summary");
        p.wait_shown(".nopts .nsort > summary");
        // 끊긴 링크 칸은 목록을 그린 뒤 따로 읽어 자리(data-part)를 바꾼다
        p.wait_shown(".nopts > details.dangle > summary");
        a.eq(p.count("[data-part]"), 0, "늦게 채우는 자리가 다 바뀐다");
        let tools = p.eval("['.nsort > summary', '.ndense', '.nfil > summary', '.dangle > summary', 'a[href=\"/memory\"]', 'a[href=\"/types\"]'].filter(s => !document.querySelector('.nopts > ' + s)?.checkVisibility())");
        let o = p.eval(SEEN);
        a.eq(
            (tools, o["inside"].clone(), o["over"].clone()),
            (json!([]), json!(true), json!(0)),
            format!("정렬/거르기를 펴면 도구가 다 보인다 {o}"),
        );
        shot(&mut p, &format!("notes-{width}-{scheme}-opts"));

        // 「끊긴 링크」 칩: 누르면 목록이 도구 줄 아래에 나온다
        tap(&mut p, ".nopts details.dangle > summary");
        a.eq(p.visible(".nopts details.dangle a[href^='/open?name=']"), true, "끊긴 링크 목록");
        a.eq(p.eval("document.documentElement.scrollWidth - innerWidth"), json!(0), "끊긴 링크를 펼쳐도 넘치지 않는다");
        tap(&mut p, ".nopts details.dangle > summary");
        tap(&mut p, ".nbar details.nopt > summary");
        let shut = p.eval(SEEN);
        a.eq((shut["barRow"].clone(), shut["tools"].clone()), (json!(1), json!(0)), "정렬/거르기를 접으면 다시 한 줄");

        // 쓰기: [+] 로 칸을 열고 한 줄 쓰고 Enter 면 남긴다. 쓰던 글이 있는 동안은 칸 밖을 눌러도 닫히지 않고, 남긴 뒤(빈 칸)에는 닫힌다
        tap(&mut p, ".nplus");
        p.wait_shown("form.note[data-line] textarea");
        p.type_text("새로 남기는 글");
        let outside = "document.querySelector('main ul.log').dispatchEvent(new MouseEvent('click', {bubbles: true}))";
        p.eval(outside);
        a.eq(p.eval(SEEN)["write"].clone(), json!(true), "쓰던 글이 있으면 밖을 눌러도 칸이 남는다");
        p.press("Enter");
        p.until("남기기 요청", |_| !posts.borrow().is_empty());
        a.ok(posts.borrow().iter().any(|(_, body)| body.to_string().contains("새로 남기는 글")), format!("남긴 글 {:?}", posts.borrow()));
        p.wait_for("document.querySelector('form.note[data-line] textarea').value === ''");
        p.eval(outside);
        p.wait_for("!document.body.classList.contains('npl')");

        // 검색: 칸에 쓰고 Enter 면 /notes?q= 로 간다
        p.goto("https://engram.test/notes");
        p.wait_shown("form[action='/notes'] input[type=search]");
        p.focus("form[action='/notes'] input[type=search]");
        p.type_text("찾을말");
        p.press("Enter");
        p.wait_for("new URLSearchParams(location.search).get('q') === '찾을말'");

        // 없는 [[이름]] 을 눌러 온 화면(/notes?new=이름)은 칸이 펴진 채로 뜨고 제목이 채워져 있다
        p.goto("https://engram.test/notes?new=%EC%83%88%20%EC%A0%9C%EB%AA%A9");
        p.wait_shown("form.note[data-line] textarea");
        a.eq(p.value("form.note[data-line] textarea"), "# 새 제목\n\n".to_owned(), "채울 제목을 들고 온 화면은 칸이 열려 있다");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{at}: 노트 목록 머리"));
    }
}
