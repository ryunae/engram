//! 빠른 이동(2026-11-27, `assets/go.js`). ⌘K 로 작은 창을 열어 메뉴의 화면 이름을 글자로 좁히고 Enter 로 간다.
//! 맞는 화면이 없으면 그 말로 검색한다(그 아래 줄은 그 이름의 새 노트). 다시 누르거나 Escape 로 닫힌다.
//! 줄의 모양과 모드(2026-12-20): 종류 아이콘·본문 한 줄·사는 곳, `#태그`, `>`, ⇧Enter 와 ⌥N 의 새 노트 편집기.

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
        // 처음 여는 기기에서는 최근 줄의 답이 올 때까지 막대가 선다. 줄은 그 뒤에 읽는다
        p.wait_for("!document.querySelector('dialog.go li.wait')");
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
        want.push(p.eval(&format!("'/notes/new#title=' + encodeURIComponent({notes:?})")).as_str().unwrap().to_owned());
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
            json!(["/search?q=zzq", "/notes/new#title=zzq"]),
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

const ROWS: &str = r#"(() => { const d = document.querySelector('dialog.go'); if (!d) return null;
  const r = d.getBoundingClientRect(), as = [...d.querySelectorAll('li a')], t = (a, c) => a.querySelector(c)?.textContent ?? '';
  return {rows: as.map(a => [a.getAttribute('href'), a.querySelector('use').getAttribute('href'), t(a, '.n'), t(a, '.l'), t(a, '.m')]),
    fits: r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight, wide: document.documentElement.scrollWidth <= innerWidth,
    inside: as.every(a => { const b = a.getBoundingClientRect(); return b.left >= r.left && b.right <= r.right && [...a.children].every(x => x.getBoundingClientRect().right <= b.right + 0.5); }),
    tall: as.every(a => a.getBoundingClientRect().height >= 44),
    cut: as.map(a => a.querySelector('.n')).some(n => n.scrollWidth > n.clientWidth)}; })()"#;
const HERE: &str = "document.readyState === 'complete' && location.pathname + location.search + location.hash";

#[test]
fn rows_show_kind_home_and_line_and_keys_open_the_editor() {
    let w = Web::start(board());
    let html = w.body(&format!("/?at={AT}"));
    let mut c = Checks::new("browser_go.rs");
    let mut b = common::browser();
    let long = "아주 긴 제목 ".repeat(20);
    for (wide, high) in [(1440, 900), (390, 844)] {
        let view = if wide > 700 { View::new(wide, high) } else { View::new(wide, high).phone() };
        let (mut opens, mut asked): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        let mut p = b.page(view, |r: &Req| {
            if r.pathname() == "/go" {
                let q = r.param("q").unwrap_or("").to_owned();
                let tag = q.starts_with("%23");
                asked.push(q);
                return Answer::json(
                    200,
                    &if tag {
                        json!({"items": [{"href": "/notes?tag=%EC%9A%94%EB%A6%AC", "title": "#요리", "kind": "tag", "home": "노트 7", "line": ""},
                                         {"href": "/item/60", "title": "닭구이", "kind": "note", "home": "", "line": "닭 한 마리"}]})
                    } else {
                        json!({"items": [{"href": "/item/50", "title": long, "kind": "note", "home": "개인 › 요리 › 아주 긴 사는 곳 이름 아주 긴 사는 곳 이름", "line": long},
                                         {"href": "/project/2", "title": "닭 일감", "kind": "project", "home": "", "line": ""},
                                         {"href": "/item/7", "title": "닭 사기", "kind": "task", "home": "", "line": ""},
                                         {"href": "/item/8", "title": "닭 먹는 날", "kind": "event", "home": "집", "line": ""}]})
                    },
                );
            }
            if !r.navigation {
                return Answer::Abort;
            }
            opens.push(r.path().to_owned());
            Answer::html(&html, "")
        });
        p.goto(&format!("http://engram.test/?at={AT}"));
        let mut a = Asserts::default();
        let rows_of = |p: &mut engram_testkit::browser::Page<'_>, n: usize| {
            p.wait_for(&format!("document.querySelectorAll('dialog.go li a').length === {n}"));
            p.eval(ROWS)
        };

        // 제목 찾기: 종류 아이콘, 본문 한 줄, 사는 곳(없으면 종류 이름)
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        p.type_text("닭");
        let got = rows_of(&mut p, 6);
        a.eq(
            got["rows"].clone(),
            json!([
                ["/item/50", "#i-file-text", long, long, "개인 › 요리 › 아주 긴 사는 곳 이름 아주 긴 사는 곳 이름"],
                ["/project/2", "#i-folder", "닭 일감", "", "프로젝트"],
                ["/item/7", "#i-list-todo", "닭 사기", "", "할 일"],
                ["/item/8", "#i-calendar", "닭 먹는 날", "", "집"],
                ["/search?q=%EB%8B%AD", "#i-search", "'닭' 검색", "", ""],
                ["/notes/new#title=%EB%8B%AD", "#i-plus", "새 노트 '닭'", "", "Shift+Enter"]
            ]),
            "줄마다 아이콘, 제목, 본문 한 줄, 사는 곳",
        );
        a.eq(
            (got["fits"].clone(), got["wide"].clone(), got["inside"].clone(), got["cut"].clone()),
            (json!(true), json!(true), json!(true), json!(true)),
            "긴 제목·본문·사는 곳은 줄 안에서 잘리고 가로로 넘치지 않는다",
        );
        if wide <= 700 {
            a.eq(got["tall"].clone(), json!(true), "폰에서 줄은 44px 이상이다");
        }
        // ⇧Enter: 고른 줄이 아니라 친 말을 제목으로 편집기를 연다
        p.press("Shift+Enter");
        p.until("⇧Enter 는 그 제목의 편집기로 간다", |p| {
            p.held() == 0 && p.eval(HERE).as_str() == Some("/notes/new#title=%EB%8B%AD")
        });

        // #태그: 화면·검색·새 노트 줄 없이 서버가 준 줄만. ⇧Enter 는 그 태그를 고른 편집기
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        p.type_text("#요리 닭");
        let got = rows_of(&mut p, 2);
        a.eq(
            got["rows"].clone(),
            json!([
                ["/notes?tag=%EC%9A%94%EB%A6%AC", "#i-tag", "#요리", "", "노트 7"],
                ["/item/60", "#i-file-text", "닭구이", "닭 한 마리", ""]
            ]),
            "#태그 로 시작하면 태그 줄과 그 태그의 노트만",
        );
        p.press("Shift+Enter");
        p.until("⇧Enter 는 태그를 고른 편집기로 간다", |p| {
            p.held() == 0 && p.eval(HERE).as_str() == Some("/notes/new?tag=%EC%9A%94%EB%A6%AC#title=%EB%8B%AD")
        });

        // > : 화면과 동작만
        p.press("Meta+k");
        p.wait_shown("dialog.go");
        p.type_text(">");
        let all = p.eval(ROWS)["rows"].as_array().unwrap().len();
        p.type_text("새 노");
        a.eq(
            p.eval(ROWS)["rows"].clone(),
            json!([["/notes/new", "#i-plus", "새 노트", "", "Option+N"]]),
            "> 뒤의 말로 화면과 동작을 좁힌다",
        );
        a.eq(all > 2, true, "> 만 치면 메뉴의 화면이 모두 보인다");
        p.press("Meta+k");
        p.wait_for("!document.querySelector('dialog.go')");

        // ⌥N: 어디서나 새 노트 편집기. 이미 편집기면 그대로다
        p.goto(&format!("http://engram.test/?at={AT}"));
        p.press("Alt+n");
        p.until("⌥N 은 편집기로 간다", |p| p.held() == 0 && p.eval(HERE).as_str() == Some("/notes/new"));
        p.press("Alt+n");
        p.idle(200);
        drop(p);
        a.eq(
            opens.iter().map(|o| o.split('?').next().unwrap().to_owned()).collect::<Vec<_>>(),
            ["/", "/notes/new", "/notes/new", "/", "/notes/new"].map(str::to_owned).to_vec(),
            "편집기는 세 번만 열렸다(편집기에서 누른 ⌥N 은 다시 열지 않는다)",
        );
        a.eq(asked.iter().any(|q| q.starts_with("%3E") || q.starts_with('>')), false, "> 는 서버에 묻지 않는다");
        a.check(&mut c, format!("빠른 열기 줄 {wide}px"));
    }
}
