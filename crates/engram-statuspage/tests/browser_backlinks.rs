//! 노트 아래 백링크(2026-12-15). 이 노트를 `[[ ]]` 로 부른 노트가 「연결」 칸에 제목, 종류, 날짜, 부른 블록으로 나온다.
//! 1280px 에서는 본문 오른쪽 칼럼, 390px 폰에서는 본문 아래다. 두 폭 모두 가로 넘침이 없고 제목을 누르면 그 노트로 간다.

mod common;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, json};

fn routes() -> Routes {
    let note = with(&said(), json!({"body": "본문 한 줄\n\n둘째 문단", "body_parts": 1, "body_part": 1, "project_id": null}));
    let long = "아주긴제목".repeat(12);
    let back = |id: i64, title: &str, day: Option<&str>, text: &str, hit: (usize, usize)| {
        let mut v = json!({"id": id, "kind": "mention", "label": "언급됨", "props": {}, "ctx": [{"text": text, "hits": [[hit.0, hit.1]]}], "ctx_count": 1,
                           "item": {"id": id, "kind": "note", "title": title, "status": "active", "aliases": []}});
        if let Some(d) = day {
            v["day"] = json!(d);
        }
        v
    };
    board().set("/item?id=42", note).set(
        "/links?id=42",
        json!({"out": [], "in": [back(7, "부른 노트", Some("2026-12-04"), "- 회의에서 [[회고]] 를 정함", (7, 13)),
                                  back(8, &long, Some("2026-11-30"), &format!("{} [[회고]]", "띄어쓰기없는긴글".repeat(20)), (161, 167)),
                                  back(9, "날짜 없는 노트", None, "[[회고]] 만", (0, 6))]}),
    )
}

const SEEN: &str = r#"(() => { const c = document.querySelector('.sheet.doc .card'), r = c.getBoundingClientRect(),
  d = document.querySelector('.docbody').getBoundingClientRect(), li = [...c.querySelectorAll('ul:not(.wait) > li')];
  return {over: document.documentElement.scrollWidth - innerWidth, left: r.left, right: r.right, below: r.top >= d.bottom, beside: r.left >= d.right,
    rows: li.map(x => x.querySelector('.m').textContent), marks: li.map(x => x.querySelector('.ctx mark')?.textContent ?? null),
    wide: li.filter(x => x.getBoundingClientRect().right > innerWidth + .5 || x.scrollWidth > x.clientWidth + 1).length,
    tall: Math.min(...li.map(x => x.querySelector('a').getBoundingClientRect().height))}; })()"#;

#[test]
fn backlinks_show_under_the_note_on_desktop_and_phone() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_backlinks.rs");
    let mut b = common::browser();
    for (view, phone) in [(View::new(1280, 800), false), (View::new(390, 844).phone(), true)] {
        let name = if phone { "390px 폰" } else { "1280px" };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" | "/item/7" if r.navigation => Answer::html(&w.body("/item/42"), ""),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/item/42");
        p.wait_shown(".sheet.doc .card a[href=\"/item/7\"]");
        let mut a = Asserts::default();
        let got = p.eval(SEEN);
        a.eq(got["rows"].clone(), json!(["메모 | 12/4", "메모 | 11/30", "메모"]), "종류와 날짜, 날짜 없는 노트는 종류만");
        a.eq(got["marks"].clone(), json!(["회고", "회고", "회고"]), "부른 자리 표시");
        a.eq((got["over"].clone(), got["wide"].clone()), (json!(0), json!(0)), format!("가로 넘침 없음 {got}"));
        a.ok(
            got["left"].as_f64().is_some_and(|x| x >= 0.0)
                && got["right"].as_f64().is_some_and(|x| x <= if phone { 390.0 } else { 1280.0 }),
            format!("칸이 화면 안 {got}"),
        );
        a.eq(got[if phone { "below" } else { "beside" }].clone(), json!(true), format!("폰은 본문 아래, 넓은 화면은 본문 옆 {got}"));
        p.eval("document.querySelector('.sheet.doc .card a[href=\"/item/7\"]').scrollIntoView({block: 'center'})");
        if phone {
            p.tap(".sheet.doc .card a[href=\"/item/7\"]")
        } else {
            p.click(".sheet.doc .card a[href=\"/item/7\"]")
        }
        p.wait_for("location.pathname === '/item/7'");
        drop(p);
        a.check(&mut c, name);
    }
}

/// 곁 칸(aside.rail): 2560·1440 에서는 화면 오른쪽 끝 칸에 속성·목차·연결이 모이고 본문과 겹치지 않는다. 390 폰에서는 속성·목차가 본문 위, 연결이 본문 아래다.
const RAIL: &str = r#"(() => { const box = s => document.querySelector(s).getBoundingClientRect(), r = box('.rail .card'), d = box('.docbody'),
  p = box('details.props'), t = document.querySelector('details.toc'), side = document.querySelector('.rail').getBoundingClientRect();
  return {over: document.documentElement.scrollWidth - innerWidth, fixed: getComputedStyle(document.querySelector('.rail')).position === 'fixed',
    gap: innerWidth - Math.max(r.right, d.right, side.right), clear: d.right <= Math.min(r.left, p.left, t.getBoundingClientRect().left),
    width: side.width, read: d.width, toc: t.open, above: p.bottom <= d.top && t.getBoundingClientRect().bottom <= d.top, below: r.top >= d.bottom,
    shut: document.body.classList.contains('rshut'), seen: r.width > 0, info: document.querySelector('.rlt')?.getAttribute('aria-expanded') ?? null}; })()"#;

#[test]
fn note_rail_sits_beside_the_body_on_wide_screens_and_folds() {
    let body = format!("# 하나\n\n{}\n\n# 둘\n\n글\n\n# 셋\n\n글", "긴 글 ".repeat(200));
    let note = with(&said(), json!({"body": body, "body_parts": 1, "body_part": 1, "project_id": null}));
    let w = Web::start(routes().set("/item?id=42", note));
    let mut c = Checks::new("browser_backlinks.rs");
    let mut b = common::browser();
    for (width, phone) in [(2560, false), (1440, false), (390, true)] {
        let view = if phone { View::new(width, 844).phone() } else { View::new(width, 900) };
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" if r.navigation => Answer::html(&w.body("/item/42"), ""),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/item/42");
        p.wait_shown(".rail .card a[href=\"/item/7\"]");
        let mut a = Asserts::default();
        let got = p.eval(RAIL);
        a.eq(got["over"].clone(), json!(0), format!("가로 넘침 없음 {got}"));
        if phone {
            a.eq(
                (got["fixed"].clone(), got["above"].clone(), got["below"].clone()),
                (json!(false), json!(true), json!(true)),
                format!("폰은 한 칸 {got}"),
            );
            a.eq(got["toc"].clone(), json!(false), "폰은 목차를 접어 둔다");
            // 보이는 순서는 예전 그대로다: 제목 칸, 속성, 알림 줄, 목차, 본문, 받은 줄 함, 연결
            let order = p.eval(
                r#"(() => { document.querySelector('label.ttl').hidden = false; document.querySelector('.inbox').hidden = false;
  document.querySelector('.inbox').textContent = '받은 줄'; document.querySelector('form.iedit.doc > .said').textContent = '알림';
  const tops = ['label.ttl', 'details.props', 'form.iedit.doc > .said', 'details.toc', '.docbody', '.inbox', '.rail .card'].map(s => document.querySelector(s).getBoundingClientRect().top);
  return tops.every((t, i) => !i || t > tops[i - 1]) || tops; })()"#,
            );
            a.eq(order, json!(true), "좁은 화면의 보이는 순서");
            // 창을 넓히면 곁 칸이 서고 목차가 펼쳐진다
            p.call("Emulation.setDeviceMetricsOverride", json!({"width": 1440, "height": 900, "deviceScaleFactor": 1, "mobile": false}));
            p.wait_for("document.querySelector('details.toc').open");
        } else {
            a.eq(
                (got["fixed"].clone(), got["clear"].clone(), got["width"].clone()),
                (json!(true), json!(true), json!(280)),
                format!("오른쪽 끝 280px 칸, 본문과 안 겹침 {got}"),
            );
            a.ok(got["gap"].as_f64().is_some_and(|x| x < f64::from(width) * 0.15), format!("오른쪽 빈 곳이 화면의 15% 아래 {got}"));
            a.ok(got["read"].as_f64().is_some_and(|x| (600.0..=760.0).contains(&x)), format!("글 읽는 폭 {got}"));
            a.eq((got["toc"].clone(), got["info"].clone()), (json!(true), json!("true")), "목차는 펼쳐 있고 「정보」 단추는 열림");
            // ⌘\ 로 접으면 본문이 가운데로 오고, 기기에 남아 다시 열어도 접혀 있다. 「정보」 단추로 다시 편다
            p.press("Meta+\\");
            let folded = p.eval(RAIL);
            a.eq(
                (folded["shut"].clone(), folded["seen"].clone(), folded["info"].clone()),
                (json!(true), json!(false), json!("false")),
                format!("접힘 {folded}"),
            );
            a.eq(p.eval("localStorage.getItem('nside')"), json!("0"), "편집기 옆 칸과 같은 이름으로 기억");
            p.goto("http://engram.test/item/42");
            p.wait_for("document.body.classList.contains('rshut')");
            p.click(".rlt");
            a.eq(p.eval(RAIL)["seen"].clone(), json!(true), "「정보」 단추로 다시 폄");
        }
        a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("곁 칸 {width}px"));
    }
}
