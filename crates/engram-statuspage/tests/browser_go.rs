//! 빠른 이동(2026-11-27, `assets/go.js`). ⌘K 로 작은 창을 열어 메뉴의 화면 이름을 글자로 좁히고 Enter 로 간다.
//! 맞는 화면이 없으면 그 말로 검색한다(그 아래 줄은 그 이름의 새 노트). 다시 누르거나 Escape 로 닫힌다.

mod common;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

const STATE: &str = r#"(() => { const d = document.querySelector('dialog.go'); if (!d) return {open: false};
  const r = d.getBoundingClientRect(), as = [...d.querySelectorAll('li a')];
  return {open: d.open, focus: document.activeElement === d.querySelector('input'), hrefs: as.map(a => a.getAttribute('href')),
    on: as.findIndex(a => a.className === 'on'), fits: r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight && r.width > 200,
    wide: document.documentElement.scrollWidth <= innerWidth, rows: as.every(a => a.getBoundingClientRect().height >= 44)}; })()"#;

#[test]
fn shortcut_opens_a_jump_box() {
    let w = Web::start(board());
    let html = w.body(&format!("/?at={AT}"));
    let mut c = Checks::new("browser_go.rs");
    let mut b = common::browser();
    for (wide, high) in [(1280, 800), (390, 844)] {
        let view = if wide > 700 { View::new(wide, high) } else { View::new(wide, high).phone() };
        let mut opens: Vec<String> = Vec::new();
        let mut p = b.page(view, |r: &Req| {
            if !r.navigation {
                return Answer::Abort;
            }
            opens.push(r.path().to_owned());
            Answer::html(&html, "")
        });
        let home = format!("http://engram.test/?at={AT}");
        p.goto(&home);
        let mut a = Asserts::default();
        let nav = p.eval(
            r#"(() => { const seen = new Set(), out = []; for (const x of document.querySelectorAll('nav a[href]')) { const h = x.getAttribute('href'), t = x.textContent.trim();
  if (!t || seen.has(h)) continue; seen.add(h); out.push([h, t]); } return out; })()"#,
        );
        let nav: Vec<(String, String)> =
            nav.as_array().unwrap().iter().map(|x| (x[0].as_str().unwrap().to_owned(), x[1].as_str().unwrap().to_owned())).collect();
        let (_, notes) = nav.iter().find(|(h, _)| h == "/notes").expect("메뉴에 노트가 있다").clone();
        let hits: Vec<String> =
            nav.iter().filter(|(_, t)| t.to_lowercase().contains(&notes.to_lowercase())).map(|(h, _)| h.clone()).collect();

        a.eq(p.eval(STATE)["open"].clone(), json!(false), "누르기 전에는 창이 없다");
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        let got = p.eval(STATE);
        a.eq(got["hrefs"].clone(), json!(nav.iter().map(|(h, _)| h.clone()).collect::<Vec<_>>()), "메뉴의 화면이 모두 보인다");
        a.eq((got["focus"].clone(), got["on"].clone()), (json!(true), json!(0)), "입력 칸에 커서가 있고 첫 줄이 골라져 있다");
        a.eq((got["fits"].clone(), got["wide"].clone()), (json!(true), json!(true)), "화면 안에 들어가고 가로로 넘치지 않는다");
        if wide <= 700 {
            a.eq(got["rows"].clone(), json!(true), "폰에서 줄은 44px 이상이다");
        }

        p.type_text(&notes);
        let got = p.eval(STATE);
        let mut want = hits.clone();
        want.push(p.eval(&format!("'/search?q=' + encodeURIComponent({notes:?})")).as_str().unwrap().to_owned());
        want.push(p.eval(&format!("'/open?name=' + encodeURIComponent({notes:?})")).as_str().unwrap().to_owned());
        a.eq(got["hrefs"].clone(), json!(want), "글자로 좁히고 그 아래는 검색, 같은 제목이 없으면 맨 끝은 새 노트다");
        p.press("ArrowDown");
        a.eq(p.eval(STATE)["on"].clone(), json!(1), "아래 화살표로 다음 줄");
        p.press("ArrowUp");
        p.press("ArrowUp");
        a.eq(p.eval(STATE)["on"].clone(), json!(want.len() - 1), "위로 넘어가면 마지막 줄");
        p.press("ArrowDown");
        a.eq(p.eval(STATE)["on"].clone(), json!(0), "아래로 넘어가면 첫 줄");
        let first = hits[0].clone();
        p.press("Enter");
        p.until("고른 화면으로 간다", |p| {
            p.held() == 0 && p.eval("document.readyState === 'complete' && location.pathname").as_str() == Some(first.as_str())
        });

        // 맞는 화면이 없으면 검색으로
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        p.type_text("zzq");
        a.eq(
            p.eval(STATE)["hrefs"].clone(),
            json!(["/search?q=zzq", "/open?name=zzq"]),
            "맞는 화면이 없으면 검색이 첫 줄이고 새 노트가 그 아래",
        );
        p.press("Enter");
        p.until("검색으로 간다", |p| {
            p.held() == 0
                && p.eval("document.readyState === 'complete' && location.pathname + location.search").as_str() == Some("/search?q=zzq")
        });

        // 닫기: 다시 누르기, Escape
        p.press("Control+k");
        p.wait_shown("dialog.go");
        p.press("Control+k");
        a.eq(p.eval(STATE)["open"].clone(), json!(false), "다시 누르면 닫힌다");
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        p.press("Escape");
        p.until("Escape 로 닫힌다", |p| p.eval(STATE)["open"] == json!(false));
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        p.click_at(4.0, 4.0);
        p.until("바깥을 누르면 닫힌다", |p| p.eval(STATE)["open"] == json!(false));
        drop(p);
        a.eq(opens.len(), 3, "화면은 두 번만 옮겼다");
        a.check(&mut c, format!("빠른 이동 {wide}px"));
    }
}
