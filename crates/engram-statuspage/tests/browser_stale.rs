//! 낡은 지식 노트(D-7960). 띠의 「30일 넘게 안 고친 지식 노트 N개」 줄은 시스템 화면으로 가고, 거기 목록의 줄마다
//! 「아직 맞음」 단추가 있다. 누르면 화면이 fresh 를 보내고 다시 읽는다. 1440 과 폰(390)에서 가로로 넘치지 않고 단추가 눌린다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `STALE_SHOTS=<폴더>` 면 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("STALE_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": true}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

fn drift(notes: Value) -> Value {
    let n = notes.as_array().map_or(0, Vec::len);
    json!({"days": 8, "old_knowledge": n, "old_notes": notes, "rows": [{"day": "2026-12-19", "fills": 0, "cuts": 0}]})
}

#[test]
fn stale_notes_are_listed_and_marked_still_ok() {
    let notes = json!([
        {"id": 7, "title": "배포는 맥에서 bin/engram-deploy 로 하고, 마이그레이션이 바뀌었으면 --migrate 를 붙인다", "version": 3, "last": "2026-10-02"},
        {"id": 8, "title": "백업 복원 연습", "version": 1, "last": "2026-11-11"},
    ]);
    let before = Web::start(board().set("/drift?days=8", drift(notes.clone())));
    // 띠는 다른 화면에서 시스템 화면의 이 목록으로 바로 간다
    let home = before.body("/");
    assert!(
        home.contains(
            r#"<a class="alarm" href="/status#stale" role="status"><b>시스템 확인 필요</b><span>30일 넘게 수정 안 한 지식 노트 2개</span></a>"#
        ),
        "{home}"
    );
    let html = before.body("/status");
    let after = Web::start(board().set("/drift?days=8", drift(json!([notes[1].clone()])))).body("/status");

    let mut c = Checks::new("browser_stale.rs");
    let mut b = common::browser();
    for (view, at) in [(View::new(1440, 900), "1440"), (View::new(390, 844).phone(), "390")] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/status" => Answer::html(if sent.borrow().is_empty() { &html } else { &after }, ""),
            "/edit" if r.method == "POST" => {
                let body = r.json();
                sent.borrow_mut().push(body.clone());
                Answer::json(200, &json!({"ok": true, "item": {"id": body["id"], "version": 4}}))
            }
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/status");
        p.wait_shown("#stale li[data-pid]");
        let mut a = Asserts::default();
        let look = p.eval(
            r#"(() => { const bs = [...document.querySelectorAll('#stale button[data-rv]')];
  return { rows: document.querySelectorAll('#stale li[data-pid]').length, wide: document.documentElement.scrollWidth <= innerWidth,
           // 누르는 자리: 단추 가운데에서 위아래로 몇 px 까지가 그 단추인지(보이는 상자는 작고 ::after 가 누르는 자리를 넓힌다)
           reach: Math.min(...bs.map(b => { b.scrollIntoView({block: 'center'}); const r = b.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
             let k = 0; while (k < 30 && document.elementFromPoint(x, y - k)?.closest('button') === b && document.elementFromPoint(x, y + k)?.closest('button') === b) k++; return 2 * k; })),
           inside: [...document.querySelectorAll('#stale li')].every(li => [...li.querySelectorAll('*')].every(x => x.getBoundingClientRect().right <= li.getBoundingClientRect().right + 1)) }; })()"#,
        );
        a.eq(look["rows"].clone(), json!(2), "줄 둘");
        a.eq((look["wide"].clone(), look["inside"].clone()), (json!(true), json!(true)), format!("{at}: 가로로 넘치지 않는다 {look}"));
        let reach = look["reach"].as_f64().unwrap_or(0.0);
        // 폰은 44px. 큰 화면은 프로젝트 검토 단추와 같은 공용 모양(24px)이라 그만큼이다
        a.ok(if at == "390" { reach >= 44.0 } else { reach >= 24.0 }, format!("{at}: 누르는 자리 높이 {reach}"));
        shot(&mut p, &format!("stale-{at}"));

        p.eval("document.querySelector(\"#stale li[data-pid='7'] button\").scrollIntoView({block: 'center'}); true");
        p.click("#stale li[data-pid='7'] button[data-rv='fresh']");
        p.until("보낸다", |_| !sent.borrow().is_empty());
        p.wait_for("document.querySelectorAll('#stale li[data-pid]').length === 1");
        let got = sent.borrow()[0].clone();
        let rid = got["request_id"].as_str().unwrap_or("");
        a.eq((got["op"].clone(), got["id"].clone()), (json!("fresh"), json!(7)), "fresh 를 그 노트 번호로 보낸다");
        a.ok(rid.len() >= 16 && rid.chars().all(|ch| ch.is_ascii_hexdigit()), format!("요청 번호를 붙인다 {got}"));
        a.ok(got.get("version").is_none() && got.get("title").is_none(), "판과 제목은 서버가 읽어 채운다");
        a.eq(p.eval("document.querySelector(\"#stale li[data-pid='8']\") !== null"), json!(true), "다시 읽으면 누른 줄만 빠진다");
        a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "errors");
        drop(p);
        a.check(&mut c, format!("오래된 지식 노트 {at}"));
    }
}
