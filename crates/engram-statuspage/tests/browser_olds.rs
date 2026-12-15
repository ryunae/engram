//! 노트 옛 판(2026-11-27). 판 목록에서 옛 판을 골라 그때 글을 보고 「이 판으로 되돌리기」를 누른다.
//! 단추는 고른 판(`to`)과 지금 판(`version`)을 함께 보내고, 되돌린 뒤에는 지금 글 화면으로 간다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

fn routes() -> Routes {
    let note = with(
        &said(),
        json!({"id": 7, "title": "옛 판 노트", "project_id": null, "body_parts": 1, "body_part": 1, "body": "둘째 글", "version": 3}),
    );
    board()
        .set("/item?id=7", note)
        .set("/links?id=7", no_links())
        .set(
            "/item/versions?id=7&limit=200",
            json!([{"version": 2, "actor": "mybot", "at": TS, "chars": 4}, {"version": 1, "actor": "user", "at": TS, "chars": 3}]),
        )
        .set(
            "/item/version?id=7&v=1",
            json!({"id": 7, "kind": "note", "title": "옛 판 노트", "current": 3, "version": 1, "actor": "user", "at": TS, "body": "첫 글", "body_parts": 1}),
        )
}

#[test]
fn old_version_is_shown_and_brought_back() {
    let w = Web::start(routes());
    let mut c = Checks::new("browser_olds.rs");
    let mut b = common::browser();
    for (wide, high) in [(1280, 800), (390, 844)] {
        let view = if wide > 700 { View::new(wide, high) } else { View::new(wide, high).phone() };
        let (sent, opens): (RefCell<Vec<Value>>, RefCell<Vec<String>>) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/7" if r.navigation => {
                opens.borrow_mut().push(r.path().to_owned());
                Answer::html(&w.body(r.path()), "")
            }
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 7, "version": 4}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.goto("http://engram.test/item/7?old=0");
        p.wait_shown("ul.vers a");
        let mut a = Asserts::default();
        let list = p.eval(
            r#"(() => { const rows = [...document.querySelectorAll('ul.vers > li')], a = rows[1].querySelector('a').getBoundingClientRect();
  return {n: rows.length, back: document.querySelectorAll('[data-iop]').length, tall: a.height, wide: document.documentElement.scrollWidth <= innerWidth,
    oneline: rows.every(r => r.getBoundingClientRect().height < 80)}; })()"#,
        );
        a.eq((list["n"].clone(), list["back"].clone()), (json!(2), json!(0)), "목록은 두 판이고 되돌리기 단추가 없다");
        a.eq((list["wide"].clone(), list["oneline"].clone()), (json!(true), json!(true)), "가로로 넘치지 않고 줄이 무너지지 않는다");
        p.click("ul.vers > li:nth-child(2) a");
        p.wait_shown(".oldhead button[data-iop=back]");
        let shown = p.eval(
            r#"(() => { const b = document.querySelector('.oldhead button'), r = b.getBoundingClientRect(); b.scrollIntoView({block: 'center'});
  const q = b.getBoundingClientRect();
  return {text: document.querySelector('.sheet.olds .md').textContent.trim(), on: document.querySelector('ul.vers > li.on a').textContent,
    tall: r.height, top: document.elementFromPoint(q.x + q.width / 2, q.y + q.height / 2) === b, wide: document.documentElement.scrollWidth <= innerWidth}; })()"#,
        );
        a.eq((shown["text"].clone(), shown["on"].clone()), (json!("첫 글"), json!("버전 1")), "고른 판의 그때 글을 보인다");
        a.eq((shown["top"].clone(), shown["wide"].clone()), (json!(true), json!(true)), "단추가 덮이지 않고 가로로 넘치지 않는다");
        if wide <= 700 {
            a.ok(shown["tall"].as_f64().unwrap_or(0.0) >= 44.0, format!("되돌리기 단추는 44px 이상이다 {shown}"));
        }
        p.click(".oldhead button[data-iop=back]");
        p.until("지금 글로 간다", |_| opens.borrow().last().is_some_and(|o| o == "/item/7"));
        p.wait_shown("a.olds, details.dmenu");
        drop(p);
        a.eq(sent.into_inner(), vec![json!({"op": "back", "id": 7, "version": 3, "to": 1})], "지금 판과 고른 판을 보낸다");
        a.eq(
            opens.into_inner(),
            vec!["/item/7?old=0".to_owned(), "/item/7?old=1".to_owned(), "/item/7".to_owned()],
            "목록, 그때 글, 지금 글 차례로 연다",
        );
        a.check(&mut c, format!("옛 판 {wide}px"));
    }
}

/// 「지금 글과 비교」(2026-11-29). 옛 판을 고른 뒤 「읽기 / 지금 글과 비교」에서 비교를 누르면 줄 비교가 보인다.
/// 왼쪽이 그때 글, 오른쪽이 지금 글이고 같은 글이 길면 접는다. 판 목록은 1200px 이상에서 오른쪽 칸, 그 아래 폭에서는 글 밑이다.
#[test]
fn old_version_is_compared_with_now() {
    let then: String = (1..=12).map(|i| format!("{i}번째 줄")).collect::<Vec<_>>().join("\n");
    let now = then.replace("3번째 줄", "3번째 줄을 고침") + "\n새로 쓴 끝줄";
    let note = with(
        &said(),
        json!({"id": 7, "title": "옛 판 노트", "project_id": null, "body_parts": 1, "body_part": 1, "body": now, "version": 3}),
    );
    let pieces = json!([
        {"n": 1, "line": 3, "removed": 1, "added": 1, "before": "3번째 줄", "after": "3번째 줄을 고침"},
        {"n": 2, "line": 13, "removed": 0, "added": 1, "before": "", "after": "새로 쓴 끝줄"}
    ]);
    let w = Web::start(
        board()
            .set("/item?id=7", note)
            .set("/links?id=7", no_links())
            .set(
                "/item/versions?id=7&limit=200",
                json!([{"version": 2, "actor": "mybot", "at": TS, "chars": 40}, {"version": 1, "actor": "user", "at": TS, "chars": 30}]),
            )
            .set(
                "/item/version?id=7&v=1",
                json!({"id": 7, "kind": "note", "title": "옛 판 노트", "current": 3, "version": 1, "actor": "user", "at": TS, "body": then, "body_parts": 1}),
            )
            .set(
                "/item/version?id=7&v=2",
                json!({"id": 7, "kind": "note", "title": "옛 판 노트", "current": 3, "version": 2, "actor": "mybot", "at": TS, "body": now, "body_parts": 1}),
            )
            .set(
                "/item/version/compare?id=7&v=1",
                json!({"id": 7, "kind": "note", "title": "옛 판 노트", "current": 3, "version": 1, "actor": "user", "at": TS, "same": false, "pieces": pieces,
                       "marks": [{"before": [], "after": [[5, 9]]}, null]}),
            ),
    );
    let mut c = Checks::new("browser_olds.rs");
    let mut b = common::browser();
    for (wide, high) in [(1280, 800), (820, 1180), (390, 844)] {
        let view = if wide > 700 { View::new(wide, high) } else { View::new(wide, high).phone() };
        let opens: RefCell<Vec<String>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/7" if r.navigation => {
                opens.borrow_mut().push(r.path().to_owned());
                Answer::html(&w.body(r.path()), "")
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        // 노트 화면에서 곁 칸을 접어 두었어도 이 화면의 버전 목록은 보인다(여기에는 다시 펼 「정보」 단추가 없다)
        p.init_script("try { localStorage.setItem('nside', '0') } catch {}");
        p.goto("http://engram.test/item/7?old=1");
        p.wait_shown(".olds .seg a.on");
        a.eq(p.text(".olds .seg a.on"), "읽기".to_owned(), "처음에는 그때 글을 읽는다");
        p.click(".olds .seg a:not(.on)");
        p.wait_shown(".ocmp .cpiece");
        let got = p.eval(
            r#"(() => { const s = document.querySelector('.sheet.olds'), card = s.querySelector('.rail > .card'), cmp = s.querySelector('.ocmp');
  const sr = s.getBoundingClientRect(), cr = card.getBoundingClientRect(), mr = cmp.getBoundingClientRect();
  return {on: s.querySelector('.seg a.on').textContent, pieces: s.querySelectorAll('.cpiece').length,
    old: [...s.querySelectorAll('.cpiece .cold')].map(x => x.textContent), now: [...s.querySelectorAll('.cpiece .cnew')].map(x => x.textContent),
    fold: s.querySelectorAll('details.cskip').length, back: s.querySelectorAll('.oldhead button[data-iop=back]').length,
    right: cr.left >= sr.right - 1, below: cr.top >= mr.bottom - 1, wide: document.documentElement.scrollWidth <= innerWidth,
    cols: getComputedStyle(s.querySelector('.cpiece')).gridTemplateColumns.split(' ').length,
    label: getComputedStyle(s.querySelector('.cpiece .cnew'), '::before').content,
    marks: [...s.querySelectorAll('.cpiece mark')].map(x => x.textContent),
    plain: getComputedStyle(s.querySelector('.cpiece .cnew.cw')).backgroundColor,
    lit: getComputedStyle(s.querySelector('.cpiece .cnew mark')).backgroundColor !== 'rgba(0, 0, 0, 0)',
    whole: getComputedStyle(s.querySelectorAll('.cpiece .cnew')[1]).backgroundColor !== 'rgba(0, 0, 0, 0)'}; })()"#,
        );
        a.eq(
            (got["on"].clone(), got["pieces"].clone(), got["back"].clone()),
            (json!("지금 글과 비교"), json!(2), json!(1)),
            "비교 보기, 조각 둘, 되돌리기 단추",
        );
        a.eq(
            (got["old"].clone(), got["now"].clone()),
            (json!(["3번째 줄", "없음"]), json!(["3번째 줄을 고침", "새로 쓴 끝줄"])),
            "왼쪽(위)이 그때 글, 오른쪽(아래)이 지금 글",
        );
        a.eq(
            (got["marks"].clone(), got["plain"].clone(), got["lit"].clone(), got["whole"].clone()),
            (json!(["을 고침"]), json!("rgba(0, 0, 0, 0)"), json!(true), json!(true)),
            "한 줄이 한 줄로 바뀐 조각은 바뀐 글자만 칠하고, marks 가 없는 조각은 칸 전체를 칠한다",
        );
        a.eq(got["fold"].clone(), json!(1), "조각 사이의 같은 글 9줄은 접는다");
        a.eq(got["wide"].clone(), json!(true), "가로로 넘치지 않는다");
        if wide > 1000 {
            a.eq((got["right"].clone(), got["cols"].clone()), (json!(true), json!(2)), "넓은 화면: 판 목록은 오른쪽 칸, 비교는 두 칸");
        } else {
            a.eq(got["below"].clone(), json!(true), "좁은 화면: 판 목록은 비교 아래로 펼친다");
        }
        if wide <= 700 {
            a.eq((got["cols"].clone(), got["label"].clone()), (json!(1), json!("\"지금 글\"")), "폰: 위아래로 쌓고 이름표를 단다");
        }
        // 지금 판(2판)은 비교할 것이 없어 보기 단추가 없다
        p.goto("http://engram.test/item/7?old=2&cmp=1");
        p.wait_shown(".oldhead");
        a.eq((p.count(".olds .seg"), p.count(".ocmp")), (0, 0), "지금 판에는 비교 단추가 없다");
        drop(p);
        a.eq(
            opens.into_inner(),
            vec!["/item/7?old=1".to_owned(), "/item/7?old=1&cmp=1".to_owned(), "/item/7?old=2&cmp=1".to_owned()],
            "읽기, 비교, 지금 판 차례로 연다",
        );
        a.check(&mut c, format!("옛 판 비교 {wide}px"));
    }
}
