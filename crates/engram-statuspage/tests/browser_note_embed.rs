//! 끼운 노트(`![[노트 이름]]`, 2026-12-15). 노트 화면에서 한 문단이 통째로 `![[이름]]` 이면 그 자리에 그 노트가 읽기 전용 상자로 보인다.
//! 상자는 글 폭 안에 들어오고(안의 넓은 표는 옆으로 민다), 상자를 눌러도 이 노트의 고치는 칸이 열리지 않는다. 제목을 누르면 원본으로 간다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// `NOTE_EMBED_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTE_EMBED_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

#[test]
fn embedded_note_shows_in_a_read_only_box() {
    let note = |id: i64, title: &str, body: &str| {
        with(
            &said(),
            json!({"id": id, "kind": "note", "title": title, "tags": [], "project_id": null, "body_parts": 1, "body_part": 1, "body": body, "version": 3}),
        )
    };
    let wide =
        format!("| {} |\n|{}|\n| {} |", ["아주 긴 칸 이름"; 12].join(" | "), ["---"; 12].join("|"), ["값이 들어 있는 칸"; 12].join(" | "));
    let inner = format!("# 끼울 노트\n\n끼운 글 첫 줄\n\n- [ ] 끼운 할 일\n\n{wide}\n\n![[또 다른 노트]]");
    let w = Web::start(
        board()
            .set("/item?id=7", note(7, "바깥 노트", "앞 글\n\n![[끼울 노트]]\n\n글 중간의 ![[끼울 노트]] 는 글자\n\n뒤 글"))
            .set("/links?id=7", no_links())
            .set("/names?q=%EB%81%BC%EC%9A%B8+%EB%85%B8%ED%8A%B8&exact=1&limit=5", json!([{"id": 8, "kind": "note", "title": "끼울 노트"}]))
            .set("/item?id=8", note(8, "끼울 노트", &inner))
            .set("/links?id=8", no_links()),
    );
    let page = w.body("/item/7");
    let mut c = Checks::new("browser_note_embed.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1440, 900), "1440"), (View::new(390, 844).phone(), "390")] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/7" => Answer::html(&page, ""),
            "/item/8" => Answer::html("<!doctype html><title>끼울 노트</title><main><h1>끼울 노트</h1></main>", ""),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        p.goto("https://engram.test/item/7");
        p.wait_shown(".emb");
        let v = p.eval(
            r#"(() => { const r = x => x.getBoundingClientRect(), box = document.querySelector('.emb'), md = r(box.closest('.md'));
  return {n: document.querySelectorAll('.emb').length, title: box.querySelector('.embh a').textContent, href: box.querySelector('.embh a').getAttribute('href'),
    text: box.querySelector(':scope > .md > p').textContent, h1: box.querySelectorAll('h1,h2,h3').length, check: box.querySelector('input[type=checkbox]').disabled,
    nested: box.textContent.includes('![[또 다른 노트]]'), inline: [...document.querySelectorAll('.md > p')].some(x => x.textContent === '글 중간의 ![[끼울 노트]] 는 글자'),
    inside: r(box).left >= md.left - 1 && r(box).right <= md.right + 1, page: document.documentElement.scrollWidth <= innerWidth,
    table: (s => !!s && r(s).right <= r(box).right + 1)(box.querySelector('.scroll'))}; })()"#,
        );
        a.eq(
            v.clone(),
            json!({"n": 1, "title": "끼울 노트", "href": "/item/8", "text": "끼운 글 첫 줄", "h1": 0, "check": true, "nested": true, "inline": true,
                   "inside": true, "page": true, "table": true}),
            format!("{at}: 상자 하나, 읽기 전용, 한 단계만, 글 폭 안, 넓은 표도 상자를 넘지 않는다"),
        );
        shot(&mut p, &format!("{at}-끼움"));
        // 상자를 눌러도 이 노트의 고치는 칸이 열리지 않는다
        p.click(".emb > .md > p");
        a.eq(
            p.eval("document.querySelectorAll('textarea[name=body]:not([hidden])').length"),
            json!(0),
            format!("{at}: 상자를 눌러도 고치는 칸이 안 열린다"),
        );
        // 제목을 누르면 원본으로 간다
        p.click(".emb .embh a");
        p.wait_for("location.pathname === '/item/8'");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 끼운 노트"));
    }
}
