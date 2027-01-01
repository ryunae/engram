//! 서버 자동 저장(2026-12-21, 노트 4-2). 1440px 와 390px 폰에서 본다. 어느 단계에서도 가로 넘침이 없다.
//! 있는 노트 편집기는 손댄 뒤 쉬면(data-idle 초) 저절로 저장하고, 저장해도 편집기에 머문다. ⌘Enter 와 「저장」 도 머문다.
//! 「노트」·Esc 로 떠날 때는 먼저 저장하고 간다. 화면이 가려질 때도 보낸다. 바뀐 것이 없으면 보내지 않는다.
//! 다른 곳에서 먼저 바뀌었으면 덮어쓰지 않고 자동 저장을 멈춘 뒤 알리고, 「저장」 을 직접 눌러야 보낸다. 기기에 남은 쓰던 글이 그런 글일 때도 같다.
//! 「자동 반영」 공유를 켠 노트는 저절로 보내지 않고 「저장」 을 누를 때만 보낸다(결정 11).
//! 넓은 화면의 노트 화면에서는 편집기를 쪽 이동 없이 가운데 칸에 바꿔 끼워 열고 닫는다.

mod common;

use std::cell::{Cell, RefCell};

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `NOTE_AUTOSAVE_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("NOTE_AUTOSAVE_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

const BODY: &str = "첫 노트의 본문\n\n## 재료\n\n닭";
const DRAFT: &str = "engram:draft:note:/item/7/edit";
const COND: &str = "in=tag%3A%EB%A9%94%EB%AA%A8&in=who%3Abot";
/// 지금 편집기. `over` 는 가로 넘침(px), `sel` 은 글 칸의 커서 자리가 글 끝인가.
const NOW: &str = r#"(() => { const f = document.querySelector('form.ned'), t = f.querySelector('textarea'), s = f.querySelector('.said');
  return { at: location.pathname, state: f.querySelector('.nstate').textContent, said: s.textContent, calm: s.classList.contains('note'),
    version: f.dataset.version, hold: f.dataset.hold ?? null, text: t.value, draft: localStorage.getItem('engram:draft:note:' + location.pathname) !== null,
    sel: t.selectionStart === t.value.length, focus: document.activeElement === t,
    over: document.documentElement.scrollWidth - innerWidth, tall: document.documentElement.scrollHeight - innerHeight }; })()"#;

fn tree() -> Value {
    json!({"total": 993, "bot": 133, "pinned": 2, "loose": 812, "types": [], "areas": [], "projects": [],
           "tags": [{"tag": "메모", "n": 2}], "today": []})
}

fn note(id: i64, title: &str) -> Value {
    with(
        &said(),
        json!({"id": id, "title": title, "body": BODY, "body_parts": 1, "body_part": 1, "project_id": null, "tags": ["메모"], "version": 3}),
    )
}

/// 노트 7 은 공유가 없고, 노트 9 는 「자동 반영」 을 켠 읽는 링크가 있다. 노트 8 은 공유 목록을 못 읽는다(길을 안 둔다).
fn web() -> Web {
    let day = now_day();
    let narrowed = with(
        &notes(),
        json!({"total": 2, "items": [note_row(7, "첫 노트", json!(["메모"]), ""), note_row(8, "둘째 노트", json!(["메모"]), "")]}),
    );
    let mut routes = board()
        .set(format!("/note_tree?day={day}"), tree())
        .set(format!("/note_tree?day={day}&who=bot"), tree())
        .set("/items?kind=note&tag=%EB%A9%94%EB%AA%A8&not_by=user&limit=50", narrowed)
        .set("/shares?item=7", json!([]))
        .set("/shares?item=9", json!([{"id": 3, "item_id": 9, "kind": "read", "auto": true, "expired": false}]));
    for (id, title) in [(7, "첫 노트"), (8, "둘째 노트"), (9, "나간 노트")] {
        routes = routes.set(format!("/item?id={id}"), note(id, title)).set(format!("/links?id={id}"), json!({"out": [], "in": []}));
    }
    Web::with(routes, Opts { owner: Some("user"), ..Opts::default() })
}

/// 쉬는 시간을 짧게 잡는다(서버가 적어 보낸 30초를 화면에서 줄인다).
fn quick(p: &mut Page<'_>, secs: &str) {
    p.eval(&format!("document.querySelector('form.ned').dataset.idle = '{secs}'"));
}

#[test]
fn editor_saves_by_itself_and_stays() {
    let web = web();
    let mut c = Checks::new("browser_note_autosave.rs");
    let mut b = common::browser();
    for (width, wide) in [(1440, true), (390, false)] {
        let view = if wide { View::new(width, 900) } else { View::new(width, 844).phone() };
        let (sent, loads): (RefCell<Vec<Value>>, _) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        // clash 가 켜져 있으면 다음 저장 한 번을 「다른 곳에서 먼저 바뀜」(판 9)으로 답한다
        let (clash, version) = (Cell::new(false), Cell::new(3));
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            x if x.starts_with("/item/") => {
                if r.navigation {
                    loads.borrow_mut().push(r.path().to_owned());
                }
                Answer::html(&web.body(r.path()), "")
            }
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                if clash.replace(false) {
                    version.set(9);
                    let item = json!({"id": 7, "version": 9, "title": "첫 노트", "body": "남이 고친 글", "day": null, "project_id": null, "tags": ["메모"]});
                    return Answer::json(409, &json!({"error": "version_conflict", "item": item}));
                }
                version.set(version.get() + 1);
                Answer::json(200, &json!({"ok": true, "item": {"id": r.json()["id"], "version": version.get()}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            "/preview" => Answer::json(200, &json!({"html": "<p>미리보기</p>"})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        let n = || sent.borrow().len();
        let last = || sent.borrow().last().cloned().unwrap_or(Value::Null);

        // 손댄 뒤 쉬면 저절로 저장하고 편집기에 머문다. 커서와 초점은 그대로고, 쓰던 글 보관은 지운다
        p.goto("https://engram.test/item/7/edit");
        p.wait_shown("form.ned .ntools .pvb");
        let got = p.eval(NOW);
        a.eq((got["said"].clone(), got["hold"].clone()), (json!(""), json!(null)), format!("공유가 없는 노트는 안내가 없다 {got}"));
        a.eq(p.attr("form.ned", "data-idle"), Some("30".to_owned()), "쉬는 시간은 서버가 30초로 적어 보낸다");
        quick(&mut p, "0.4");
        p.click("form.ned textarea");
        p.type_text(" 덧붙임");
        p.until("쉬면 저장한다", |_| n() == 1);
        p.wait_for("/^저장됨 \\d\\d:\\d\\d$/.test(document.querySelector('form.ned .nstate').textContent)");
        a.eq(last(), json!({"op": "iset", "id": 7, "version": 3, "body": format!("{BODY} 덧붙임")}), "바뀐 칸만 지금 판으로 보낸다");
        let got = p.eval(NOW);
        a.eq(
            (got["at"].clone(), got["version"].clone(), got["text"].clone(), got["draft"].clone()),
            (json!("/item/7/edit"), json!("4"), json!(format!("{BODY} 덧붙임")), json!(false)),
            format!("편집기에 머물고 판을 새로 맞추고 쓰던 글 보관을 지운다 {got}"),
        );
        a.eq(
            (got["sel"].clone(), got["focus"].clone(), got["over"].clone(), got["tall"].clone()),
            (json!(true), json!(true), json!(0), json!(0)),
            format!("커서와 초점이 그대로고 넘치지 않는다 {got}"),
        );
        a.eq(loads.borrow().len(), 1, "쪽을 다시 받지 않는다");
        shot(&mut p, &format!("{width}-저장됨"));

        // 바뀐 것이 없으면 보내지 않는다(쉬어도, 화면이 가려져도)
        p.press("ArrowLeft");
        p.idle(700);
        p.eval("(() => { Object.defineProperty(document, 'hidden', {get: () => true, configurable: true}); document.dispatchEvent(new Event('visibilitychange')); })()");
        p.idle(200);
        a.eq(n(), 1, "바뀐 것이 없으면 보내지 않는다");

        // 화면이 가려지면 쉬는 시간을 기다리지 않고 보낸다
        quick(&mut p, "30");
        p.press("ArrowRight");
        p.type_text(" 둘");
        p.eval("document.dispatchEvent(new Event('visibilitychange'))");
        p.until("가려질 때 저장한다", |_| n() == 2);
        p.eval("delete document.hidden");
        a.eq(last(), json!({"op": "iset", "id": 7, "version": 4, "body": format!("{BODY} 덧붙임 둘")}), "가려질 때 새 판으로 보낸다");

        // ⌘Enter 와 「저장」 도 편집기에 머문다
        p.type_text(" 셋");
        p.press("Meta+Enter");
        p.until("⌘Enter 로 저장한다", |_| n() == 3);
        p.wait_for("document.querySelector('form.ned').dataset.version === '6'");
        p.click("form.ned .nbar button.pri");
        p.idle(300);
        let got = p.eval(NOW);
        a.eq(
            (got["at"].clone(), json!(n()), json!(loads.borrow().len())),
            (json!("/item/7/edit"), json!(3), json!(1)),
            format!("손으로 저장해도 머물고, 바뀐 것이 없으면 「저장」 은 보내지 않는다 {got}"),
        );
        a.ok(got["state"].as_str().is_some_and(|s| s.starts_with("저장됨 ")), format!("위 막대에 저장된 시각 {got}"));

        // 「노트」 로 떠날 때는 먼저 저장하고 간다. Esc 도 같다
        p.click("form.ned textarea");
        p.type_text(" 넷");
        if wide {
            p.click("form.ned .nback");
        } else {
            p.tap("form.ned .nback");
        }
        p.wait_for("location.pathname === '/item/7'");
        a.eq(
            (json!(n()), last()["body"].clone(), last()["version"].clone()),
            (json!(4), json!(format!("{BODY} 덧붙임 둘 셋 넷")), json!(6)),
            "떠날 때 쓰던 글을 먼저 저장한다",
        );
        a.eq(p.eval(&format!("localStorage.getItem('{DRAFT}')")), json!(null), "저장하고 떠나면 쓰던 글 보관이 남지 않는다");
        p.goto("https://engram.test/item/7/edit");
        p.wait_shown("form.ned .ntools .pvb");
        p.click("form.ned textarea");
        p.type_text(" 다섯");
        p.press("Escape");
        p.wait_for("location.pathname === '/item/7'");
        a.eq((n(), last()["body"].clone()), (5, json!(format!("{BODY} 다섯"))), "Esc 도 저장하고 간다");

        // 다른 곳에서 먼저 바뀌었으면 덮어쓰지 않는다: 알리고 자동 저장을 멈춘다. 쓴 글은 칸과 기기에 남는다
        p.goto("https://engram.test/item/7/edit");
        p.wait_shown("form.ned .ntools .pvb");
        quick(&mut p, "0.4");
        clash.set(true);
        p.click("form.ned textarea");
        p.type_text(" 여섯");
        p.wait_for("document.querySelector('form.ned .said').textContent.startsWith('다른 곳에서 먼저 바뀌었어요.')");
        p.type_text(" 일곱");
        p.wait_for(&format!("JSON.parse(localStorage.getItem('{DRAFT}') ?? '{{}}').v?.endsWith('일곱')"));
        p.idle(800);
        let got = p.eval(NOW);
        a.eq(
            (json!(n()), got["at"].clone(), got["text"].clone(), got["calm"].clone()),
            (json!(6), json!("/item/7/edit"), json!(format!("{BODY} 여섯 일곱")), json!(false)),
            format!("겹치면 그 뒤로는 저절로 보내지 않고 쓴 글이 남는다 {got}"),
        );
        a.eq(
            (p.attr("form.ned .said a", "href"), p.attr("form.ned .said a", "target"), got["over"].clone(), got["tall"].clone()),
            (Some("/item/7".to_owned()), Some("_blank".to_owned()), json!(0), json!(0)),
            format!("지금 저장된 글을 새 창으로 볼 수 있고, 안내가 떠도 넘치지 않는다 {got}"),
        );
        shot(&mut p, &format!("{width}-겹침"));
        // 「저장」 을 직접 누르면 그때 이 글로 저장하고(새 판), 자동 저장이 다시 돈다
        p.click("form.ned .nbar button.pri");
        p.until("손으로 저장한다", |_| n() == 7);
        p.wait_for("document.querySelector('form.ned .said').textContent === ''");
        a.eq(
            (last()["version"].clone(), last()["body"].clone()),
            (json!(9), json!(format!("{BODY} 여섯 일곱"))),
            "확인하고 누르면 새 판으로 보낸다",
        );
        p.click("form.ned textarea");
        p.type_text(" 여덟");
        p.until("자동 저장이 다시 돈다", |_| n() == 8);
        p.wait_for("document.querySelector('form.ned').dataset.version === '11'");

        // 기기에 남아 있던 쓰던 글이 「그 뒤 다른 곳에서 바뀐」 글이면 되살리기만 하고 저절로 보내지 않는다. 떠나도 그 글은 기기에 남는다
        p.eval(&format!("localStorage.setItem('{DRAFT}', JSON.stringify({{v: '옛 기기에서 쓰던 글', base: '옛 본문', at: Date.now()}}))"));
        p.goto("https://engram.test/item/7/edit");
        p.wait_shown("form.ned .ntools .pvb");
        quick(&mut p, "0.3");
        let got = p.eval(NOW);
        a.eq(
            (got["text"].clone(), got["state"].clone()),
            (json!("옛 기기에서 쓰던 글"), json!("쓰던 글을 불러왔어요 | 그 뒤 다른 곳에서 바뀌었어요")),
            format!("쓰던 글을 되살린다 {got}"),
        );
        a.ok(
            got["said"].as_str().is_some_and(|s| s.starts_with("다른 곳에서 먼저 바뀌었어요.")),
            format!("덮어쓰지 않는다고 알린다 {got}"),
        );
        p.click("form.ned textarea");
        p.type_text("!");
        p.idle(700);
        p.press("Escape");
        p.wait_for("location.pathname === '/item/7'");
        a.eq(
            (json!(n()), p.eval(&format!("JSON.parse(localStorage.getItem('{DRAFT}')).v"))),
            (json!(8), json!("옛 기기에서 쓰던 글!")),
            "저절로도 떠날 때도 보내지 않고, 글은 기기에 남는다",
        );
        p.eval("localStorage.clear()");

        // 「자동 반영」 공유를 켠 노트: 저절로 보내지 않고 「저장」 을 누를 때만 보낸다(쓰다 만 글이 바깥 사본으로 나가지 않게)
        p.goto("https://engram.test/item/9/edit");
        p.wait_shown("form.ned .ntools .pvb");
        quick(&mut p, "0.3");
        let got = p.eval(NOW);
        a.eq(
            (got["said"].clone(), got["calm"].clone(), got["hold"].clone(), got["over"].clone(), got["tall"].clone()),
            (
                json!("공유 링크에 바로 반영되는 노트라 자동 저장을 껐어요. 저장을 눌러 주세요"),
                json!(true),
                json!("share"),
                json!(0),
                json!(0),
            ),
            format!("자동 반영을 켠 노트의 안내 {got}"),
        );
        shot(&mut p, &format!("{width}-자동반영"));
        p.click("form.ned textarea");
        p.type_text(" 밖으로");
        p.idle(700);
        p.eval("(() => { Object.defineProperty(document, 'hidden', {get: () => true, configurable: true}); document.dispatchEvent(new Event('visibilitychange')); delete document.hidden; })()");
        p.idle(200);
        a.eq(n(), 8, "자동 반영을 켠 노트는 쉬어도, 가려져도 보내지 않는다");
        p.press("Meta+Enter");
        p.until("손으로 저장한다", |_| n() == 9);
        p.wait_for("/^저장됨 /.test(document.querySelector('form.ned .nstate').textContent)");
        let got = p.eval(NOW);
        a.eq(
            (last()["id"].clone(), got["at"].clone(), got["said"].clone()),
            (json!(9), json!("/item/9/edit"), json!("공유 링크에 바로 반영되는 노트라 자동 저장을 껐어요. 저장을 눌러 주세요")),
            format!("손으로 저장하면 보내고 안내는 그대로 둔다 {got}"),
        );
        // 공유 목록을 못 읽은 노트도 저절로 보내지 않는다(켰는지 알 수 없다)
        p.goto("https://engram.test/item/8/edit");
        p.wait_shown("form.ned .ntools .pvb");
        let got = p.eval(NOW);
        a.eq(
            (got["hold"].clone(), got["said"].clone(), got["over"].clone()),
            (json!("unknown"), json!("공유 상태를 불러오지 못해 자동 저장을 껐어요. 저장을 눌러 주세요"), json!(0)),
            format!("공유 상태를 못 읽은 노트 {got}"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 자동 저장"));
    }
}

/// 넓은 화면(1200px~)의 노트 화면에서 「편집기」 를 누르면 쪽을 옮기지 않고 가운데 칸만 편집기로 바뀐다. 「노트」·Esc 는 저장하고 가운데 칸만 노트로 되돌린다.
/// 뒤로·앞으로도 같은 방법으로 오간다. 좁은 화면은 예전처럼 쪽을 옮긴다.
#[test]
fn editor_swaps_into_the_middle_column() {
    let web = web();
    let mut c = Checks::new("browser_note_autosave.rs");
    let mut b = common::browser();
    for (width, wide) in [(1440, true), (390, false)] {
        let view = if wide { View::new(width, 900) } else { View::new(width, 844).phone() };
        let (sent, loads): (RefCell<Vec<Value>>, _) = (RefCell::new(Vec::new()), RefCell::new(Vec::new()));
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            x if x.starts_with("/item/") => {
                if r.navigation {
                    loads.borrow_mut().push(r.path().to_owned());
                }
                Answer::html(&web.body(r.path()), "")
            }
            "/edit" if r.method == "POST" => {
                sent.borrow_mut().push(r.json());
                Answer::json(200, &json!({"ok": true, "item": {"id": 7, "version": 4}}))
            }
            "/edit" | "/seen" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        let mut a = Asserts::default();
        let (view_at, edit_at) = (format!("/item/7?{COND}"), format!("/item/7/edit?{COND}"));
        let here = "location.pathname + location.search";
        p.goto(&format!("https://engram.test{view_at}"));
        p.wait_shown(".dochead a.nedit");
        p.wait_for("document.querySelector('.dochead a.nedit').search !== ''");
        // 나무에 표시를 해 두고, 바꿔 끼운 뒤에도 같은 나무인지 본다
        p.eval("document.querySelector('main > details.ntree').dataset.same = '1'");
        p.click(".dochead a.nedit");
        p.wait_shown("form.ned .ntools .pvb");
        let kept = "document.querySelector('main > details.ntree')?.dataset.same ?? null";
        a.eq(p.eval(here), json!(edit_at), "편집기 주소가 된다");
        if !wide {
            a.eq((loads.borrow().len(), p.eval(kept)), (2, json!(null)), "좁은 화면은 예전처럼 쪽을 옮긴다");
            drop(p);
            a.check(&mut c, format!("{width}: 편집기 열기"));
            continue;
        }
        let got = p.eval(
            r#"(() => { const q = x => document.querySelector(x), w = x => Math.round(q(x)?.getBoundingClientRect().width ?? 0), b = q('form.ned').getBoundingClientRect();
  return { tree: w('main > details.ntree'), list: w('main > aside.nlist'), left: Math.round(b.left), doc: !!q('main > .sheet.doc'), foc: !!q('form.ned .nfoc'),
    tools: [...document.querySelectorAll('form.ned .nbar button')].map(x => x.textContent), cur: q('.nlist a[aria-current]')?.textContent,
    sort: q('.nlist .nsort a[data-sort=title]')?.getAttribute('href') ?? null, focus: document.activeElement === q('form.ned textarea'),
    title: document.title, over: document.documentElement.scrollWidth - innerWidth, tall: document.documentElement.scrollHeight - innerHeight }; })()"#,
        );
        a.eq((loads.borrow().len(), p.eval(kept)), (1, json!("1")), "쪽을 옮기지 않고 나무와 목록은 그대로다");
        a.eq(
            (got["tree"].clone(), got["list"].clone(), got["left"].clone(), got["doc"].clone(), got["over"].clone(), got["tall"].clone()),
            (json!(220), json!(300), json!(64 + 220 + 300), json!(false), json!(0), json!(0)),
            format!("가운데 칸만 편집기로 바뀐다 {got}"),
        );
        a.eq(
            (got["foc"].clone(), got["cur"].clone(), got["sort"].clone(), got["focus"].clone()),
            (json!(true), json!("첫 노트"), json!("/item/7/edit?in=tag%3A%EB%A9%94%EB%AA%A8&in=sort%3Atitle&in=who%3Abot"), json!(true)),
            format!("바꿔 끼운 편집기도 단추를 갖추고, 목록의 정렬은 편집기에 머문다 {got}"),
        );
        a.ok(got["tools"].to_string().contains("글만 보기") && got["tools"].to_string().contains("나란히"), format!("위 막대 단추 {got}"));
        shot(&mut p, &format!("{width}-끼운편집기"));

        // 쓰고 Esc: 먼저 저장하고, 쪽을 옮기지 않고 가운데 칸만 노트로 돌아온다
        p.type_text(" 덧붙임");
        p.wait_for(&format!("localStorage.getItem('{DRAFT}') !== null"));
        p.press("Escape");
        p.wait_shown(".dochead a.nedit");
        a.eq(
            (p.eval(here), json!(sent.borrow().clone()), loads.borrow().len(), p.eval(kept)),
            (json!(view_at), json!([{"op": "iset", "id": 7, "version": 3, "body": format!("{BODY} 덧붙임")}]), 1, json!("1")),
            "저장하고 쪽 이동 없이 노트로 돌아온다",
        );
        a.eq(
            (
                p.count("form.ned"),
                p.eval("document.body.classList.contains('nfocus')"),
                p.eval(&format!("localStorage.getItem('{DRAFT}')")),
            ),
            (0, json!(false), json!(null)),
            "편집기가 빠지고 쓰던 글 보관도 없다",
        );
        a.ok(p.count(".dochead .nlt") == 1 && p.count(".dochead .rlt") == 1, "돌아온 노트 화면에 「목록」·「정보」 단추가 다시 선다");

        // 「글만 보기」 로 쓰다가 「노트」 로 나오면 틀이 돌아온다. 뒤로·앞으로도 쪽을 옮기지 않는다
        p.click(".dochead a.nedit");
        p.wait_shown("form.ned .ntools .pvb");
        p.press("Meta+\\");
        a.eq(p.eval("document.body.classList.contains('nfocus')"), json!(true), "바꿔 끼운 편집기에서도 ⌘\\ 는 글만 보기");
        p.click("form.ned .nback");
        p.wait_shown(".dochead a.nedit");
        let got = p.eval("[document.body.classList.contains('nfocus'), Math.round(document.querySelector('main > details.ntree').getBoundingClientRect().width), document.documentElement.scrollWidth - innerWidth]");
        a.eq(got, json!([false, 220, 0]), "노트로 나오면 글만 보기 표시를 걷는다");
        p.eval("localStorage.removeItem('nfocus')");
        p.eval("history.back()");
        p.wait_shown("form.ned .ntools .pvb");
        a.eq(p.eval(here), json!(edit_at), "뒤로 가면 편집기");
        p.eval("history.back()");
        p.wait_shown(".dochead a.nedit");
        a.eq(
            (p.eval(here), loads.borrow().len(), sent.borrow().len()),
            (json!(view_at), 1, 1),
            "다시 뒤로 가면 노트. 쪽 이동도 보낸 것도 없다",
        );

        // 편집기에서 목록의 다른 노트를 누르면 가운데 칸만 그 노트로 바뀐다
        p.click(".dochead a.nedit");
        p.wait_shown("form.ned .ntools .pvb");
        p.click(".nlist ul.log a[href^='/item/8?']");
        p.wait_for("document.querySelector('.dochead h1')?.textContent === '둘째 노트'");
        a.eq((p.eval("location.pathname"), p.count("form.ned"), loads.borrow().len()), (json!("/item/8"), 0, 1), "편집기에서 다른 노트로");
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
        drop(p);
        a.check(&mut c, format!("{width}: 편집기 바꿔 끼우기"));
    }
}

/// 틀에 늘 붙는 태그(일기의 민감)는 떼고 저장해도 서버가 남긴다(`core.with_type_tags`). 편집기는 그 칩을 다시 누르고 알리고, 같은 것을 또 보내지 않는다.
#[test]
fn tag_kept_by_the_type_is_pressed_again() {
    let routes = board()
        .set("/item?id=7", with(&note(7, "첫 노트"), json!({"type": "일기", "tags": ["메모", "민감"]})))
        .set("/links?id=7", json!({"out": [], "in": []}))
        .set("/shares?item=7", json!([]));
    let web = Web::with(routes, Opts { owner: Some("user"), ..Opts::default() });
    let mut c = Checks::new("browser_note_autosave.rs K");
    let mut b = common::browser();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut p = b.page(View::new(1440, 900), |r: &Req| match r.pathname() {
        x if x.starts_with("/item/") => Answer::html(&web.body(r.path()), ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            // 「메모」 는 떼어지고 「민감」 만 남는다
            let v = 3 + sent.borrow().len();
            Answer::json(200, &json!({"ok": true, "item": {"id": 7, "version": v, "tags": ["민감"]}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    let mut a = Asserts::default();
    let pressed = "[...document.querySelectorAll('form.ned .nt[aria-pressed=true]')].map(x => x.dataset.tag)";
    p.goto("https://engram.test/item/7/edit");
    p.wait_shown("form.ned .ntools .pvb");
    a.eq(p.eval(pressed), json!(["메모", "민감"]), "처음 태그");
    p.click("form.ned .nt[data-tag='메모']");
    p.click("form.ned .nt[data-tag='민감']");
    p.click("form.ned button.pri");
    p.wait_for("document.querySelector('form.ned .said').textContent !== ''");
    a.eq(json!(sent.borrow()[0]), json!({"op": "iset", "id": 7, "version": 3, "tag_list": []}), "뗀 대로 보낸다");
    a.eq(
        (p.eval(pressed), p.text("form.ned .said")),
        (json!(["민감"]), "이 양식에는 '민감' 태그가 항상 붙어요".to_owned()),
        "남은 태그만 다시 눌리고 까닭을 알린다",
    );
    p.click("form.ned button.pri");
    p.idle(200);
    a.eq(sent.borrow().len(), 1, "바뀐 것이 없으면 또 보내지 않는다");
    drop(p);
    a.check(&mut c, "틀에 늘 붙는 태그");
}
