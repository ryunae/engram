//! 틀 화면(/types, 2026-12-14). 폭 1280 과 휴대폰 390 에서 가로로 넘치지 않고, 새 틀 폼과 펼친 「칸 더하기」 폼이
//! 뷰포트 안에 가려지지 않고 보인다. 거절 안내도 화면 안에 보이고, 폼 하나는 `/types/act` 로 동작 하나를 보낸다.
//! 「노트」 화면의 「틀 관리」 칩도 두 폭에서 화면 안에 있다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// 고른 것들이 뷰포트 안에 다 들어 있고 다른 것에 가려지지 않았는지(가운데 점을 짚어 본다)와 가장 낮은 높이, 입력 글자 크기.
fn seen(p: &mut Page<'_>, sel: &str) -> Value {
    let sel = json!(sel);
    p.eval(&format!(
        r#"(() => {{
  const els = [...document.querySelectorAll({sel})];
  const rs = els.map(x => x.getBoundingClientRect());
  return {{n: els.length,
    inside: rs.every(r => r.width > 0 && r.height > 0 && r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight),
    bare: els.every((x, i) => {{ const t = document.elementFromPoint(rs[i].left + rs[i].width / 2, rs[i].top + rs[i].height / 2); return !!t && (x === t || x.contains(t) || t.contains(x)); }}),
    low: Math.min(...rs.map(r => Math.round(r.height))),
    font: Math.min(...els.filter(x => x.matches('input:not([type=checkbox]),select')).map(x => parseFloat(getComputedStyle(x).fontSize)))}};
}})()"#
    ))
}

/// `TYPES_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다.
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("TYPES_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 가로로 넘치지 않고, 본문 안에 뷰포트 옆으로 삐져나간 보이는 요소가 없다.
const FITS: &str = r#"(() => {
  const out = [...document.querySelectorAll('main *')].filter(x => { const r = x.getBoundingClientRect(); return r.width > 0 && r.height > 0 && (r.left < 0 || r.right > innerWidth + 0.5); });
  return {wide: document.documentElement.scrollWidth <= innerWidth, out: out.map(x => x.tagName + '.' + x.className).slice(0, 5)};
})()"#;

fn types() -> Value {
    json!([
        {"name": "고객", "kind": "project", "subkinds": ["client"], "statuses": [], "version": 2, "props": [{"name": "담당", "format": "text"}]},
        {"name": "독서", "kind": "note", "subkinds": [], "statuses": [], "version": 3, "props": [
            {"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음", "읽다 만 책", "다시 읽을 책"], "required": true},
            {"name": "쪽", "format": "number"},
            {"name": "아주 긴 이름을 가진 칸 하나 더 넣어 보기", "format": "multiselect"},
            {"name": "끝", "format": "check"}]}
    ])
}

#[test]
fn types_page_fits_and_sends_one_action() {
    let web = Web::start(board().set("/types", types()));
    let (page, notes) = (web.body("/types"), web.body("/notes"));
    let mut c = Checks::new("browser_types.rs");
    let mut b = common::browser();
    for (view, at, phone) in [(View::new(1280, 800), "1280", false), (View::new(390, 844).phone(), "390", true)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/types" => Answer::html(&page, ""),
            "/notes" => Answer::html(&notes, ""),
            "/types/act" if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got.clone());
                if got["format"] == "select" && got.get("options").is_none() {
                    Answer::json(400, &json!({"error": "bad_request", "field": "options"}))
                } else {
                    Answer::json(200, &json!({"ok": true}))
                }
            }
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        p.goto("https://engram.test/types");
        p.wait_shown("form.tact[data-op=new]");
        let fits = p.eval(FITS);
        a.eq(fits.clone(), json!({"wide": true, "out": []}), format!("{at}: 가로로 넘치지 않는다"));
        a.eq(
            p.eval("[...document.querySelectorAll('.tframe h2')].map(x => x.textContent.trim())"),
            json!(["새 틀", "독서", "고객"]),
            format!("{at}: 틀 카드"),
        );
        // 열자마자: 새 틀 폼의 입력과 단추가 화면 안에 가려지지 않고 보인다
        let new = seen(&mut p, "form.tact[data-op=new] :is(input, button)");
        a.eq(
            (new["n"].clone(), new["inside"].clone(), new["bare"].clone()),
            (json!(2), json!(true), json!(true)),
            format!("{at}: 새 틀 폼이 화면 안 {new}"),
        );
        if phone {
            a.ok(new["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {new}"));
            a.ok(new["font"].as_f64().unwrap_or(0.0) >= 16.0, format!("{at}: 입력 글자 16px 이상(누를 때 확대되지 않게) {new}"));
        }

        shot(&mut p, &format!("types-{at}"));

        // 「칸 더하기」를 펼치면 폼의 칸과 단추가 모두 화면 안에 보인다
        let add = "section.tframe:has(form[data-op=prop])";
        p.eval(&format!("document.querySelector({}).scrollIntoView({{block: 'start'}})", json!(format!("{add} > details.tmore"))));
        p.click(&format!("{add} > details.tmore > summary"));
        p.wait_shown("form.tact[data-op=prop] button.save");
        let form = seen(&mut p, "form.tact[data-op=prop] :is(input, select, button)");
        a.eq(
            (form["n"].clone(), form["inside"].clone(), form["bare"].clone()),
            (json!(5), json!(true), json!(true)),
            format!("{at}: 칸 더하기 폼이 화면 안 {form}"),
        );
        if phone {
            a.ok(form["font"].as_f64().unwrap_or(0.0) >= 16.0, format!("{at}: 칸 더하기 입력 글자 16px 이상 {form}"));
            let hit = seen(&mut p, "form.tact[data-op=prop] :is(input:not([type=checkbox]), select, button, label.tchk)");
            a.ok(hit["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 칸 더하기 누르는 곳 44px 이상 {hit}"));
        }
        a.eq(p.eval(FITS), json!({"wide": true, "out": []}), format!("{at}: 펼쳐도 가로로 넘치지 않는다"));

        // 선택지 없이 고르기 칸을 더하면 안내가 화면 안에 가려지지 않고 보인다
        p.fill("form.tact[data-op=prop] input[name=name]", "장르");
        p.eval("(() => { const s = document.querySelector('form.tact[data-op=prop] select[name=format]'); s.value = 'select'; s.dispatchEvent(new Event('change', {bubbles: true})); })()");
        p.click("form.tact[data-op=prop] button.save");
        p.wait_for("/선택지를 하나 이상/.test(document.querySelector('form.tact[data-op=prop] .said').textContent)");
        let said = seen(&mut p, "form.tact[data-op=prop] .said");
        a.eq((said["inside"].clone(), said["bare"].clone()), (json!(true), json!(true)), format!("{at}: 거절 안내가 화면 안 {said}"));
        a.eq(p.eval(FITS), json!({"wide": true, "out": []}), format!("{at}: 안내가 떠도 가로로 넘치지 않는다"));

        shot(&mut p, &format!("types-{at}-refused"));

        // 선택지를 적으면 저장되고 화면을 다시 읽는다
        p.eval("window.__kept = 1");
        p.fill("form.tact[data-op=prop] input[name=options]", "소설, 수필 ,");
        p.click("form.tact[data-op=prop] button.save");
        p.wait_for("window.__kept === undefined && !!document.querySelector('form.tact[data-op=new]')");
        a.eq(
            json!(*sent.borrow()),
            json!([
                {"op": "prop", "type": "독서", "version": 3, "name": "장르", "format": "select"},
                {"op": "prop", "type": "독서", "version": 3, "name": "장르", "format": "select", "options": ["소설", "수필"]}
            ]),
            format!("{at}: 보낸 동작"),
        );

        // 칸 목록: 폰에서는 「칸 N개」로 접혀 있다가 눌러 편다. 넓은 화면은 스위치 없이 다 펴 있다
        const SHOWN: &str = "[...document.querySelectorAll('details.tfold, ul.tprops')].map(x => x.getBoundingClientRect().height > 0)";
        a.eq(p.eval(SHOWN), json!([phone, !phone, phone, !phone]), format!("{at}: 칸 목록 접힘"));
        if phone {
            p.eval("document.querySelector('details.tfold').scrollIntoView({block: 'start'})");
            p.click("details.tfold > summary");
            p.wait_shown(".tprops li:first-child");
            a.eq(p.eval(SHOWN), json!([true, true, true, false]), format!("{at}: 누른 틀만 편다"));
        }

        // 「고치기」를 펼치면 이름 바꾸기·선택지 더하기 폼이 화면 안에 보인다
        p.eval("document.querySelector('.tprops li').scrollIntoView({block: 'start'})");
        p.click(".tprops li:first-child details.tmore > summary");
        p.wait_shown(".tprops li:first-child form[data-op=option] button.save");
        let fix = seen(&mut p, ".tprops li:first-child form.tact :is(input, button)");
        a.eq(
            (fix["n"].clone(), fix["inside"].clone(), fix["bare"].clone()),
            (json!(4), json!(true), json!(true)),
            format!("{at}: 고치기 폼이 화면 안 {fix}"),
        );
        a.eq(p.eval(FITS), json!({"wide": true, "out": []}), format!("{at}: 고치기를 펼쳐도 가로로 넘치지 않는다"));

        shot(&mut p, &format!("types-{at}-fix"));

        // 들어오는 곳: 「노트」 화면의 「틀 관리」 칩
        p.goto("https://engram.test/notes");
        p.wait_shown("a.chip[href='/types']");
        let chip = seen(&mut p, "a.chip[href='/types']");
        a.eq(
            (chip["n"].clone(), chip["inside"].clone(), chip["bare"].clone()),
            (json!(1), json!(true), json!(true)),
            format!("{at}: 틀 관리 칩이 화면 안 {chip}"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 틀 화면"));
    }
}
