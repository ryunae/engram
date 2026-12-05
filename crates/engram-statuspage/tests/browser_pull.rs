//! 당겨서 새로고침(2026-11-29, `assets/pull.js`). 폰·아이패드에서 화면 맨 위를 손가락으로 아래로 당겼다 놓으면 main 만 새로 읽는다.
//! 짧게 당기거나, 옆으로 밀거나, 아래로 스크롤된 채이거나, 쓰는 중이면 새로 읽지 않는다. 실제 아이폰·아이패드 확인은 따로 해야 한다.

mod common;

use std::cell::Cell;

use common::pages::calendar_fixture;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, json};

/// main 첫 칸 가운데에서 손가락을 `dx`·`dy` 만큼 끈다. 손가락은 아직 떼지 않는다.
fn drag(p: &mut Page<'_>, dx: f64, dy: f64) {
    let r = p.eval("(r => [r.left + r.width / 2, Math.max(120, r.top + r.height / 2)])(document.querySelector('main').firstElementChild.getBoundingClientRect())");
    let (x, y) = (r[0].as_f64().unwrap(), r[1].as_f64().unwrap());
    p.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
    for k in 1..=10 {
        let f = f64::from(k) / 10.0;
        p.call("Input.dispatchTouchEvent", json!({"type": "touchMove", "touchPoints": [{"x": x + dx * f, "y": y + dy * f}]}));
        p.idle(16);
    }
}

fn lift(p: &mut Page<'_>) {
    p.idle(150);
    p.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
    p.idle(300);
}

const PILL: &str = "(b => b ? { cls: b.className, text: b.textContent, shown: getComputedStyle(b).opacity !== '0' } : null)(document.querySelector('#pull'))";

/// `PULL_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("PULL_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

#[test]
fn pull_down_at_top_reloads_main() {
    let documents = calendar_fixture();
    let docs = documents.as_object().unwrap();
    let mut c = Checks::new("browser_pull.rs");
    let mut b = common::browser();
    for view in [View::new(390, 844).phone(), View::new(1024, 1366).phone()] {
        let at = if view.width > 600 { "아이패드" } else { "폰" };
        let reads = Cell::new(0);
        let mut p = b.page(view, |r: &Req| match docs.get(r.path()) {
            // 달력은 이웃 달(`?m=`)을 미리 읽는다. 세는 것은 지금 주소만이다
            Some(html) if r.path() == "/events" => {
                reads.set(reads.get() + 1);
                let html = html.as_str().unwrap();
                // 두 번째 읽기부터는 새 글이 하나 더 있다
                if reads.get() > 1 {
                    Answer::html(&html.replacen("</main>", r#"<p id="pulled">새 글</p></main>"#, 1), "")
                } else {
                    Answer::html(html, "")
                }
            }
            Some(html) => Answer::html(html.as_str().unwrap(), ""),
            None => Answer::Abort,
        });
        let mut a = Asserts::default();
        p.goto("http://engram.test/events");
        p.wait_shown(".cal");
        p.eval("document.fonts.ready.then(() => { window.sameDoc = 1; return true })");

        // 짧게 당기면 그대로다
        drag(&mut p, 0.0, 60.0);
        a.eq(p.eval(PILL)["text"].clone(), json!("당겨서 새로고침"), "당기는 동안 위에 안내가 내려온다");
        lift(&mut p);
        a.eq(reads.get(), 1, "짧게 당기면 새로 읽지 않는다");
        a.eq(p.eval(PILL)["shown"].clone(), json!(false), "놓으면 안내가 사라진다");

        // 옆으로 밀면 그대로다
        drag(&mut p, 90.0, 40.0);
        lift(&mut p);
        a.eq(reads.get(), 1, "옆으로 밀면 새로 읽지 않는다");

        // 끝까지 당기면 main 만 새로 읽는다
        drag(&mut p, 0.0, 220.0);
        let s = p.eval(PILL);
        a.eq(json!([s["cls"].clone(), s["text"].clone()]), json!(["pulling ready", "놓으면 새로고침"]), "충분히 당기면 놓으라고 바뀐다");
        shot(&mut p, &format!("{}-pulling", if at == "폰" { "phone" } else { "ipad" }));
        lift(&mut p);
        p.wait_for("!!document.querySelector('main #pulled')");
        a.eq(reads.get(), 2, "놓으면 지금 주소를 한 번 새로 읽는다");
        a.eq(
            p.eval("window.sameDoc === 1 && location.pathname").clone(),
            json!("/events"),
            "페이지를 통째로 다시 열지 않고 main 만 바꾼다",
        );
        p.wait_for("getComputedStyle(document.querySelector('#pull')).opacity === '0'");

        // 쓰는 중이면 새로 읽지 않는다
        p.eval("(i => { i.value = '치과'; return true })(document.querySelector('main form.evadd input'))");
        drag(&mut p, 0.0, 220.0);
        lift(&mut p);
        p.wait_for("document.querySelector('#pull').classList.contains('said')");
        a.eq(p.eval(PILL)["text"].clone(), json!("쓰는 중이라 새로고침하지 않았어요"), "쓰는 중이면 그렇다고 알린다");
        shot(&mut p, &format!("{}-writing", if at == "폰" { "phone" } else { "ipad" }));
        a.eq(reads.get(), 2, "쓰는 중이면 새로 읽지 않는다");
        a.eq(p.eval("document.querySelector('main form.evadd input').value").clone(), json!("치과"), "쓰던 글은 그대로다");
        p.eval("(i => { i.value = ''; return true })(document.querySelector('main form.evadd input'))");

        // 아래로 스크롤된 채면 브라우저 스크롤에 맡긴다
        p.eval("(d => { d.style.height = '3000px'; document.querySelector('main').append(d); scrollTo(0, 400); return true })(document.createElement('div'))");
        p.idle(100);
        drag(&mut p, 0.0, 220.0);
        lift(&mut p);
        a.eq(reads.get(), 2, "맨 위가 아니면 새로 읽지 않는다");

        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, format!("{at}: 맨 위에서 당기면 새로고침"));
    }
}
