//! 리베레토 화면(옛 화면, 2026-12-29)을 폰, 패드, PC 폭(360, 768, 1180, 1440, 1920)에서 본다. 가로로 넘치지 않고, 누르는 것(단추,
//! 단추 모양 링크, 줄 링크)은 `--ctl` 높이 이상이며, 단추 줄마다 주 단추는 많아야 하나다. 노트 화면은 곁 칸의 리베레토 칸을
//! `/libretto/side` 로 받아 채운다. 단추를 누르면 `/libretto/act` 로 보내고, 성공하면 답의 화면을 `?did=` 로 열고, 실패하면 단추 줄
//! 아래에 까닭을 적는다.
//!
//! `LIBRETTO_SHOTS=<폴더>` 면 화면을 2배 png 로 남긴다(PR 에 붙이는 앞뒤 그림). 앞 그림은 같은 판에서 리베레토 모듈을 끈 화면이다
//! (모듈을 끄면 리베레토 화면과 노트의 리베레토 칸, 메뉴 칸이 모두 없어 앞 판과 같다).

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common::board::*;
use common::libretto::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

const WIDTHS: [(u32, u32, bool); 5] = [(360, 780, true), (768, 1024, true), (1180, 820, true), (1440, 900, false), (1920, 1080, false)];

fn view(w: u32, h: u32, touch: bool) -> View {
    if touch { View::new(w, h).phone() } else { View::new(w, h) }
}

fn shot(p: &mut Page<'_>, name: &str, (w, h, touch): (u32, u32, bool)) {
    let Ok(dir) = std::env::var("LIBRETTO_SHOTS") else { return };
    use base64::Engine;
    p.call(
        "Emulation.setDeviceMetricsOverride",
        json!({"width": w, "height": h, "deviceScaleFactor": 2, "mobile": touch, "screenWidth": w, "screenHeight": h}),
    );
    p.idle(200);
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": true}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
    p.call(
        "Emulation.setDeviceMetricsOverride",
        json!({"width": w, "height": h, "deviceScaleFactor": 1, "mobile": touch, "screenWidth": w, "screenHeight": h}),
    );
}

/// 가로 넘침, 누르는 것의 높이, 단추 줄의 주 단추 수.
const LOOK: &str = r#"(() => {
  const ctl = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--ctl'));
  const shown = el => el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden';
  const bad = [];
  const over = document.documentElement.scrollWidth - innerWidth;
  if (over > 0) bad.push(`가로로 ${over}px 넘침`);
  for (const el of document.querySelectorAll('main button, main a.btn, main .lrows a.lr, main .crumb a')) {
    if (!shown(el)) continue;
    const r = el.getBoundingClientRect();
    if (r.height < ctl - .5) bad.push(`${el.tagName.toLowerCase()} '${el.textContent.trim().slice(0, 12)}': 높이 ${r.height} < ${ctl}`);
    if (r.right > innerWidth + .5) bad.push(`'${el.textContent.trim().slice(0, 12)}': 화면 밖 ${r.right}`);
  }
  for (const row of document.querySelectorAll('main .btnrow')) {
    const n = row.querySelectorAll(':scope>button.pri').length;
    if (n > 1) bad.push(`주 단추 ${n}개`);
  }
  return {bad};
})()"#;

/// 길 -> 그 화면의 HTML.
type Bodies = Arc<HashMap<String, String>>;

/// 문서는 `bodies` 에서, 곁 칸은 `side` 로 답한다. 그 밖(스크립트·CSS 는 `common::browser` 가 먼저 답한다)은 끊는다.
fn serve(bodies: Bodies, side: String) -> impl Fn(&Req) -> Answer + Send + 'static {
    move |r: &Req| match (r.navigation, r.path()) {
        (true, path) => bodies.get(path).map_or_else(|| Answer::text(404, "없음"), |b| Answer::html(b, "")),
        (false, path) if path.starts_with("/libretto/side?item=") => {
            Answer::Reply(engram_testkit::fake::Reply::bytes(200, "application/json", side.as_str()))
        }
        _ => Answer::Abort,
    }
}

#[test]
fn libretto_pages_fit_every_width() {
    let w = Web::start(routes());
    let paths = ["/libretto", "/libretto/send/42", "/libretto/send/43", "/libretto/sends/9", "/item/42"];
    let bodies: Bodies = Arc::new(paths.iter().map(|p| ((*p).to_owned(), w.body(p))).collect());
    let side = w.body("/libretto/side?item=42");
    // 앞 그림: 리베레토 모듈을 끈 화면(노트와 없는 주소)
    let before = owned(json!({"modules": {"enabled": ["manuscript", "work", "agent", "ledger", "rondo"]}}));
    let before_bodies: Bodies = Arc::new(["/libretto", "/item/42"].iter().map(|p| ((*p).to_owned(), before.get(p).1)).collect());
    let mut c = Checks::new("browser_libretto.rs");
    let mut b = common::browser();
    for at in WIDTHS {
        let name = |k: &str| format!("{}-{k}", at.0);
        if std::env::var("LIBRETTO_SHOTS").is_ok() {
            for (k, path) in [("libretto", "/libretto"), ("note", "/item/42")] {
                let mut p = b.page(view(at.0, at.1, at.2), serve(before_bodies.clone(), String::new()));
                p.goto(&format!("http://engram.test{path}"));
                p.wait_shown("main");
                shot(&mut p, &format!("before-{}", name(k)), at);
            }
        }
        for (k, path) in [
            ("home", "/libretto"),
            ("check", "/libretto/send/42"),
            ("resend", "/libretto/send/43"),
            ("sent", "/libretto/sends/9"),
            ("note", "/item/42"),
        ] {
            let mut p = b.page(view(at.0, at.1, at.2), serve(bodies.clone(), side.clone()));
            p.goto(&format!("http://engram.test{path}"));
            p.wait_shown("main h1");
            let mut a = Asserts::default();
            if k == "note" {
                p.wait_shown("#rail .libside");
                let got = p.eval(r#"({slot: !!document.querySelector('section.libside[hidden]'), send: document.querySelector('.libside a.btn')?.getAttribute('href')})"#);
                a.eq(got, json!({"slot": false, "send": "/libretto/send/42"}), format!("{} 노트: 리베레토 칸을 채움", at.0));
            }
            shot(&mut p, &format!("after-{}", name(k)), at);
            a.eq(p.eval(LOOK)["bad"].clone(), json!([]), format!("{} {path}: 넘침, 누르는 높이, 주 단추", at.0));
            a.check(&mut c, format!("{} {path}: 폭에 맞음", at.0));
        }
    }
}

#[test]
fn libretto_buttons_send_and_show_the_answer() {
    let w = Web::start(routes());
    let paths = ["/libretto", "/libretto?did=lib_off", "/libretto/send/42", "/libretto/send/43", "/libretto/send/43?did=lib_skipped"];
    let bodies: HashMap<String, String> = paths.iter().map(|p| ((*p).to_owned(), w.body(p))).collect();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let got = sent.clone();
    let mut c = Checks::new("browser_libretto.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 844).phone(), move |r: &Req| match (r.navigation, r.path()) {
        (true, path) => bodies.get(path).map_or_else(|| Answer::text(404, "없음"), |b| Answer::html(b, "")),
        (false, "/libretto/act") => {
            let body = r.json();
            got.lock().unwrap().push(body.clone());
            match body["op"].as_str() {
                Some("switch") => Answer::json(200, &json!({"ok": true, "did": "lib_off"})),
                Some("skip") => Answer::json(200, &json!({"ok": true, "did": "lib_skipped", "go": "/libretto/send/43"})),
                _ => Answer::json(409, &json!({"error": "send_changed"})),
            }
        }
        _ => Answer::Abort,
    });
    let mut a = Asserts::default();
    // 끄기: 성공하면 같은 화면을 알림과 함께 다시 연다
    p.goto("http://engram.test/libretto");
    p.wait_shown("main h1");
    p.click(r#"button[data-lib="switch"]"#);
    p.wait_for("location.search === '?did=lib_off' && !!document.querySelector('main .said.note')");
    a.eq(
        p.eval("document.querySelector('main .said.note').textContent"),
        json!("리베레토 연결을 껐어요. 기다리던 보내기도 멈췄어요."),
        "끈 알림",
    );
    // 보내기: 확인한 뒤 글이 바뀌었으면 단추 줄 아래에 까닭을 적고 단추를 다시 쓸 수 있게 한다
    p.goto("http://engram.test/libretto/send/42");
    p.wait_shown("main h1");
    p.eval("document.querySelector('button[data-lib=send]').scrollIntoView({block: 'center'}); true");
    p.click(r#"button[data-lib="send"]"#);
    p.wait_for("document.querySelector('.btnrow + .said')?.textContent.includes('바뀌었어요')");
    a.eq(p.eval("document.querySelector('button[data-lib=send]').disabled"), json!(false), "실패하면 단추가 다시 눌린다");
    a.eq(p.eval("location.pathname + location.search"), json!("/libretto/send/42"), "실패하면 화면에 머문다");
    // 이번에는 안 보냄: 답의 화면(go)을 알림과 함께 연다
    p.goto("http://engram.test/libretto/send/43");
    p.wait_shown("main h1");
    p.eval("document.querySelector('button[data-lib=skip]').scrollIntoView({block: 'center'}); true");
    p.click(r#"button[data-lib="skip"]"#);
    p.wait_for("location.search === '?did=lib_skipped' && !!document.querySelector('main .said.note')");
    a.eq(
        sent.lock().unwrap().clone(),
        vec![
            json!({"op": "switch", "on": false}),
            json!({"op": "send", "item": 42, "version": 4, "print": PRINT}),
            json!({"op": "skip", "item": 43, "version": 4}),
        ],
        "보낸 동작",
    );
    a.check(&mut c, "리베레토 단추가 보내고 답을 보인다");
}
