//! 쓰던 글 기기 보관(2026-11-24). 고치는 칸에 쓰던 글은 이 기기의 localStorage 에 남고, 화면을 다시 열면 「이어 쓰기 / 버리기」를 묻는다.
//! 저장되면 지우고, 저장된 글과 같아진 것·14일 넘은 것은 묻지 않고 치운다. 새 작업일지 칸은 바로 불러온다.

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

const BODY: &str = "form.iedit textarea[name=body]";
const KEY: &str = "engram:draft:cell:42:body";
/// 아이패드가 화면을 버릴 때는 「떠날까요」를 묻지 않는다. 시험에서도 저장하지 않은 채 다시 열 수 있게 그 물음을 끈다.
const NO_ASK: &str = "addEventListener('beforeunload', e => e.stopImmediatePropagation(), true)";

fn stored(key: &str) -> String {
    format!("JSON.parse(localStorage.getItem({key:?}) ?? 'null')")
}

fn seed(key: &str, v: &str, base: &str, days_ago: u32) -> String {
    format!("localStorage.setItem({key:?}, JSON.stringify({{v: {v:?}, base: {base:?}, at: Date.now() - {days_ago} * 864e5}}))")
}

#[test]
fn typed_body_survives_a_lost_page() {
    let was = said()["body"].as_str().unwrap_or_default().to_owned();
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_draft.rs");
    let mut b = common::browser();
    for view in [View::new(1280, 800), View::new(390, 760).phone()] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&html, ""),
            "/edit" if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got.clone());
                Answer::json(200, &json!({"ok": true, "item": {"id": 42, "version": 2, "body": got["body"].clone()}}))
            }
            "/edit" => Answer::json(200, &json!({"ok": true})),
            _ => Answer::Abort,
        });
        p.init_script(NO_ASK);
        p.goto("http://engram.test/item/42");
        p.wait_shown(".val.md");
        p.eval("localStorage.clear()");
        sent.borrow_mut().clear();

        let mut a = Asserts::default();
        a.eq(p.count("form.iedit .draft"), 0, "남은 글이 없으면 묻지 않는다");
        p.click(".val.md");
        p.wait_shown(BODY);
        p.eval(&format!(
            "(() => {{ const t = document.querySelector({BODY:?}); t.setSelectionRange(t.value.length, t.value.length); }})()"
        ));
        p.type_text(" 그래도 끝냈다.");
        let want = format!("{was} 그래도 끝냈다.");
        p.wait_for(&format!("{}?.v === {want:?}", stored(KEY)));
        a.eq(p.eval(&stored(KEY))["base"].clone(), json!(was), "쓰기 시작할 때의 글도 함께 둔다");
        a.eq(sent.borrow().len(), 0, "아직 저장하지 않았다");

        // 화면이 버려진 것처럼 저장 없이 다시 연다
        p.goto("http://engram.test/item/42");
        p.wait_shown("form.iedit .draft");
        let said = p.text("form.iedit .draft span");
        a.ok(said.starts_with("본문 | ") && said.contains("쓰다 만 글이 있어요"), format!("남은 글을 알린다: {said}"));
        a.ok(said.ends_with("그래도 끝냈다.'"), format!("앞이 같으면 끝을 보여 준다: {said}"));
        a.ok(!said.contains("다른 곳에서"), format!("저장된 글이 그대로면 바뀌었다고 하지 않는다: {said}"));
        a.eq(p.value(BODY), was.clone(), "묻기 전에는 칸에 넣지 않는다");
        a.eq(p.count("form.iedit .draft button"), 2, "이어 쓰기와 버리기");
        let r = p.rect("form.iedit .draft");
        let wide = p.eval("innerWidth").as_f64().unwrap_or(0.0);
        let (use_it, drop_it) = (p.rect("form.iedit .draft button[data-draft=use]"), p.rect("form.iedit .draft button[data-draft=drop]"));
        a.ok((use_it.y - drop_it.y).abs() < 1.0, format!("두 단추는 한 줄에 있다 {} {}", use_it.y, drop_it.y));
        a.ok(r.x >= 0.0 && r.x + r.w <= wide + 0.5, format!("안내가 화면 폭을 넘지 않는다 {} {}", r.x, r.w));

        p.click("form.iedit .draft button[data-draft=use]");
        p.wait_for(&format!("document.activeElement === document.querySelector({BODY:?})"));
        a.eq(p.value(BODY), want.clone(), "이어 쓰기를 누르면 칸에 남은 글이 들어간다");
        a.eq(p.count("form.iedit .draft"), 0, "누른 뒤 안내는 사라진다");
        a.eq(sent.borrow().len(), 0, "불러오기만 하고 저장하지 않는다");

        p.blur(BODY);
        p.until("저장 요청", |_| !sent.borrow().is_empty());
        a.eq(sent.borrow()[0]["body"].clone(), json!(want), "칸을 벗어나면 평소처럼 저장한다");
        p.wait_for(&format!("{} === null", stored(KEY)));
        a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
        a.check(&mut c, "쓰던 본문이 남고, 이어 쓴 뒤 저장하면 지운다");
    }
}

#[test]
fn stale_and_changed_drafts() {
    let was = said()["body"].as_str().unwrap_or_default().to_owned();
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_draft.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md");
    let seeds = [
        "localStorage.clear()".to_owned(),
        // 쓰기 시작한 뒤 다른 곳에서 본문이 바뀌었다
        seed(KEY, "기기에 남은 글", "옛 본문", 1),
        // 이미 저장된 글과 같다
        seed("engram:draft:cell:42:title", "회고", "옛 제목", 1),
        // 14일이 넘었다
        seed("engram:draft:cell:7:body", "오래된 글", "", 15),
        "localStorage.setItem('engram:draft:cell:8:body', '{깨진 글')".to_owned(),
        "localStorage.setItem('other', '남의 값')".to_owned(),
        // 빠른 열기가 마지막으로 읽어 둔 최근 줄(go.js). 화면을 여는 것만으로는 생기지 않아 여기서 넣어 둔다
        r#"localStorage.setItem('engram:recent', '[{"h":"/item/7","t":"연 노트","k":"note"}]')"#.to_owned(),
    ];
    p.eval(&seeds.join(";"));
    p.goto("http://engram.test/item/42");
    p.wait_shown("form.iedit .draft");

    let mut a = Asserts::default();
    a.eq(p.count("form.iedit .draft"), 1, "본문만 묻는다");
    let said = p.text("form.iedit .draft span");
    a.ok(said.contains("'기기에 남은 글'") && said.contains("그 뒤 다른 곳에서 바뀌었어요"), format!("그사이 바뀌었다고 알린다: {said}"));
    let left = p.eval("Object.keys(localStorage).sort()");
    // engram:recent 는 빠른 열기의 최근 줄(go.js)이다. 쓰던 글 치우기는 건드리지 않는다
    a.eq(left, json!([KEY, "engram:recent", "other"]), "저장된 글과 같은 것, 오래된 것, 깨진 것은 치우고 남의 값은 그대로 둔다");
    p.click("form.iedit .draft button[data-draft=drop]");
    p.wait_for(&format!("{} === null", stored(KEY)));
    a.eq(p.count("form.iedit .draft"), 0, "버리면 안내가 사라진다");
    a.eq(p.value(BODY), was, "버리면 칸은 저장된 글 그대로다");
    a.check(&mut c, "바뀐 글은 알리고, 낡은 글은 치운다");

    // Escape 로 취소하면 남기지 않는다
    let mut a = Asserts::default();
    p.click(".val.md");
    p.wait_shown(BODY);
    p.type_text("취소할 글");
    p.wait_for(&format!("{} !== null", stored(KEY)));
    p.press("Escape");
    p.wait_shown(".val.md");
    a.eq(p.eval(&stored(KEY)), Value::Null, "취소하면 지운다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "취소한 글은 남기지 않는다");
}

/// 새 작업일지 칸은 저장된 글이 없으니 묻지 않고 바로 불러온다. 남기면 지운다.
#[test]
fn log_text_comes_back() {
    let todo = with(&item(7, "보고서 쓰기", json!({})), json!({"project_id": 1, "body_parts": 1, "body_part": 1}));
    let html = Web::start(board().set("/item?id=7", todo).set("/links?id=7", no_links()).set("/journal?id=7", json!([]))).body("/item/7");
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let mut c = Checks::new("browser_draft.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/7" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            Answer::json(200, &json!({"ok": true, "item": {"id": 7, "version": 2}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    let (log, key) = ("form.log textarea", "engram:draft:log:7");
    p.init_script(NO_ASK);
    p.goto("http://engram.test/item/7");
    p.wait_shown(log);
    p.eval("localStorage.clear()");
    p.click(log);
    p.type_text("초안 1장");
    // 화면을 떠날 때는 쉬지 않고 바로 적는다. 글을 넣자마자 떠나도 남는다
    let left = p.eval(&format!(
        "(() => {{ const t = document.querySelector({log:?}); t.value = '초안 1장 끝'; t.dispatchEvent(new Event('input', {{bubbles: true}})); dispatchEvent(new Event('pagehide')); return {}?.v; }})()",
        stored(key)
    ));
    assert_eq!(left, json!("초안 1장 끝"), "떠날 때 바로 적는다");

    p.goto("http://engram.test/item/7");
    p.wait_shown(log);
    let mut a = Asserts::default();
    a.eq(p.value(log), "초안 1장 끝".to_owned(), "다시 열면 쓰던 글이 칸에 있다");
    a.ok(p.text("form.log .said").contains("이 기기에 남아 있던 글"), "불러왔다고 알린다");
    p.click("form.log button");
    p.until("남기기 요청", |_| !sent.borrow().is_empty());
    a.eq(sent.borrow()[0]["log"].clone(), json!("초안 1장 끝"), "남은 글을 보낸다");
    p.wait_for(&format!("{} === null", stored(key)));
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "작업일지에 쓰던 글이 돌아온다");
}
