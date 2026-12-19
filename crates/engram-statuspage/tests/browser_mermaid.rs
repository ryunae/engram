//! 노트 본문의 코드 블록(2026-12-19). 언어를 적은 울타리는 서버가 구문 강조해 색이 입혀지고, `mermaid` 블록은 실제 Chrome 이
//! 틀(`/mermaid`) 안에서 그림으로 그린다. 그리는 스크립트는 mermaid 블록이 있는 화면에서만 받고, 못 그린 블록은 원문 코드 그대로다.
//! 화면의 정책(인라인 스타일 막음)은 그대로고 틀만 제 정책을 갖는다.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::board::*;
use common::{asset, with};
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::fake::Reply;
use engram_testkit::{Checks, json};

const BODY: &str = "첫 문단\n\n```rust\nlet x = 42; // 주석\n```\n\n```mermaid\ngraph TD\n  A[시작] --> B[끝]\n```\n\n```mermaid\n이건 그림 문법이 아니에요 -->\n```\n\n끝 문단";
const PLAIN: &str = "첫 문단\n\n```rust\nlet x = 42;\n```";

const STATE: &str = r#"(() => {
  const all = s => [...document.querySelectorAll(s)], pres = all('.md pre.mermaid'), f = all('.md iframe.mmd');
  const svg = f[0]?.contentDocument?.querySelector('svg'), box = svg?.querySelector('.node rect, .node path');
  const code = document.querySelector('.md pre:not(.mermaid)');
  return {frames: f.length, high: f[0] ? f[0].getBoundingClientRect().height : 0, hidden: pres.map(p => p.hidden),
    after: pres.map(p => p.nextElementSibling?.matches('iframe.mmd') || false), raw: pres[1]?.textContent,
    labels: svg ? svg.textContent.includes('시작') && svg.textContent.includes('끝') : false,
    // 틀 안에서는 그림의 <style> 이 먹는다(막히면 칸이 검게 채워진다)
    fill: box ? getComputedStyle(box).fill : '',
    fits: f[0] ? f[0].getBoundingClientRect().right <= innerWidth : false,
    kw: getComputedStyle(code.querySelector('.hk')).color !== getComputedStyle(code).color,
    note: getComputedStyle(code.querySelector('.hc')).color !== getComputedStyle(code.querySelector('.hk')).color,
    text: code.textContent};
})()"#;

#[test]
fn code_is_coloured_and_mermaid_blocks_are_drawn_in_a_frame() {
    let note = |body: &str| with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body}));
    let routes = board()
        .set("/item?id=42", note(BODY))
        .set("/links?id=42", json!({"out": [], "in": []}))
        .set("/item?id=43", with(&note(PLAIN), json!({"id": 43})))
        .set("/links?id=43", json!({"out": [], "in": []}));
    let w = Web::start(routes);
    let page = |path: &str| {
        let r = w.send(path, true, "GET", &[]);
        assert_eq!(r.status, 200, "{path}");
        (r.text(), r.header("Content-Security-Policy").unwrap().to_owned())
    };
    let (html, policy) = page("/item/42");
    let (plain, _) = page("/item/43");
    let (frame, frame_policy) = page("/mermaid");

    // 서버가 낸 글: 강조는 서버에서, mermaid 는 표시만. 화면 정책은 인라인 스타일을 열지 않고 틀만 연다
    has(&html, r#"<span class="hk">let</span> x = <span class="hn">42</span>; <span class="hc">// 주석</span>"#);
    has(&html, r#"class="mermaid"><code>graph TD"#);
    assert!(!html.contains("/a/mermaid.") && !policy.contains("unsafe-inline"), "{policy}");
    assert_eq!(
        frame_policy,
        "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'self'"
    );
    let src = between(&frame, r#"<script src=""#, r#"">"#).unwrap();
    let (js, ctype, now) = asset(src).unwrap();
    assert!(now && ctype.starts_with("text/javascript") && js.len() > 1_000_000, "{src} {}", js.len());
    let r = w.send(src, true, "GET", &[]);
    assert_eq!((r.status, r.header("Cache-Control")), (200, Some("private, max-age=31536000, immutable")));

    let mut c = Checks::new("browser_mermaid.rs");
    let mut b = common::browser();
    for view in [View::new(1280, 800), View::new(390, 760).phone()] {
        let asked = Rc::new(RefCell::new(Vec::new()));
        let seen = asked.clone();
        let width = view.width;
        let mut p = b.page(view, |r: &Req| {
            seen.borrow_mut().push(r.pathname().to_owned());
            match r.pathname() {
                "/item/42" if r.navigation => Answer::html(&html, &policy),
                "/item/42" => Answer::Reply(Reply::bytes(200, "text/html; charset=utf-8", html.clone())),
                "/item/43" => Answer::html(&plain, &policy),
                "/mermaid" => Answer::html(&frame, &frame_policy),
                "/seen" => Answer::text(204, ""),
                _ => Answer::Abort,
            }
        });
        let frames = |asked: &Rc<RefCell<Vec<String>>>| asked.borrow().iter().filter(|p| *p == "/mermaid").count();

        // mermaid 블록이 없는 화면은 틀도 그리는 스크립트도 받지 않는다
        p.goto("http://engram.test/item/43");
        p.wait_shown(".md pre .hk");
        p.idle(300);
        let mut a = Asserts::default();
        a.eq(frames(&asked), 0, "mermaid 블록이 없으면 틀을 열지 않는다");
        a.eq(p.count("iframe"), 0, "틀이 없다");
        a.check(&mut c, "mermaid 블록이 없는 화면은 그리는 스크립트를 받지 않는다");

        p.goto("http://engram.test/item/42");
        p.wait_for("document.querySelector('.md pre.mermaid').hidden && document.querySelectorAll('.md iframe.mmd').length === 1");
        let mut a = Asserts::default();
        let got = p.eval(STATE);
        a.eq(got["kw"].clone(), json!(true), "예약어에 색");
        a.eq(got["note"].clone(), json!(true), "주석은 예약어와 다른 색");
        a.eq(got["text"].clone(), json!("let x = 42; // 주석"), "코드 글자는 그대로");
        a.eq(got["hidden"].clone(), json!([true, false]), "그린 블록은 원문을 숨기고, 못 그린 블록은 원문 그대로");
        a.eq(got["after"].clone(), json!([true, false]), "못 그린 블록의 틀은 지운다");
        a.eq(got["raw"].clone(), json!("이건 그림 문법이 아니에요 -->"), "못 그린 블록의 글");
        a.ok(got["high"].as_f64().unwrap_or(0.0) > 40.0, format!("틀이 그림 높이로 펴진다 {got}"));
        a.eq(got["labels"].clone(), json!(true), "그림에 칸 글이 있다");
        a.ok(!["", "rgb(0, 0, 0)"].contains(&got["fill"].as_str().unwrap_or("")), format!("틀 안에서 그림 스타일이 먹는다 {got}"));
        a.eq(got["fits"].clone(), json!(true), "틀이 화면 폭 안에 있다");
        a.eq(frames(&asked), 2, "블록마다 틀 하나");
        a.eq(p.errors(&["net::ERR_FAILED", "Failed to load resource"]), Vec::<String>::new(), "화면에 정책 위반·오류가 없다");
        a.check(&mut c, "코드에 색이 입혀지고 mermaid 블록이 그림이 된다");
        // `MERMAID_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처)
        if let Ok(dir) = std::env::var("MERMAID_SHOTS") {
            use base64::Engine;
            let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": true}));
            let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
            std::fs::write(format!("{dir}/mermaid-{width}.png"), png).unwrap();
        }

        // 1분 새로 고침이 본문을 갈아 끼워도 다시 그린다. 그렸던 높이를 바로 잡아 자리가 출렁이지 않는다
        let mut a = Asserts::default();
        let high = got["high"].clone();
        p.eval("reload(1).then(() => 0)");
        let at_once = p.eval("(() => { const f = document.querySelector('.md iframe.mmd'); return f ? [f.getBoundingClientRect().height, document.querySelector('.md pre.mermaid').hidden] : null })()");
        a.eq(at_once, json!([high, true]), "갈아 끼운 바로 뒤에도 그림 자리 그대로");
        p.wait_for("document.querySelector('.md iframe.mmd')?.contentDocument?.querySelector('svg .node')");
        a.eq(p.eval(STATE)["hidden"].clone(), json!([true, false]), "다시 그린 뒤에도 같다");
        a.check(&mut c, "화면을 다시 읽어도 그림이 남는다");
    }
}
