//! 연결을 기다려 저장(2026-11-28). 저장 요청이 맥에 닿지 않으면(오프라인, Tailscale 끊김) 칸은 「연결되면 저장할게요」를 보이고 기다렸다가,
//! 연결이 돌아오면 다시 누르지 않아도 저장한다. 화면을 닫았다 열어도 기기 보관에 남은 글을 다시 보낸다. 그사이 다른 곳에서 바뀌었으면 보내지 않고 묻는다.

mod common;

use std::cell::{Cell, RefCell};

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

const BODY: &str = "form.iedit textarea[name=body]";
const KEY: &str = "engram:draft:cell:42:body";
const WAIT_SAID: &str = "연결이 끊겼어요. 연결되면 저장할게요.";
const NO_ASK: &str = "addEventListener('beforeunload', e => e.stopImmediatePropagation(), true)";

fn stored(key: &str) -> String {
    format!("JSON.parse(localStorage.getItem({key:?}) ?? 'null')")
}

fn said_is(t: &str) -> String {
    format!("document.querySelector('form.iedit .said')?.textContent === {t:?}")
}

fn page_html() -> (String, String) {
    let was = said()["body"].as_str().unwrap_or_default().to_owned();
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1}));
    let html = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    (was, html)
}

/// 끊긴 동안 고친 본문: 기다린다고 알리고, 연결이 돌아오면 저절로 저장한다. 닫았다 열어도 다시 보낸다.
#[test]
fn body_waits_for_connection_and_saves() {
    let (was, html) = page_html();
    let online = Cell::new(false);
    let (tries, sent) = (Cell::new(0), RefCell::new(Vec::<Value>::new()));
    let mut c = Checks::new("browser_offline_save.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            tries.set(tries.get() + 1);
            if !online.get() {
                return Answer::Abort;
            }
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

    // 1. 화면이 떠 있는 동안 연결이 돌아온다(30초 안의 다시 보내기로)
    let mut a = Asserts::default();
    p.click(".val.md");
    p.wait_shown(BODY);
    p.eval(&format!("(() => {{ const t = document.querySelector({BODY:?}); t.setSelectionRange(t.value.length, t.value.length); }})()"));
    p.type_text(" 끊긴 채로 씀.");
    let want = format!("{was} 끊긴 채로 씀.");
    p.blur(BODY);
    p.wait_for(&said_is(WAIT_SAID));
    a.ok(p.eval("document.querySelector('form.iedit .said').classList.contains('note')") == json!(true), "문제가 아닌 말의 차분한 색");
    a.eq(p.eval(&stored(KEY))["q"].clone(), json!(1), "기기 보관에 보낼 글이라고 적는다");
    a.eq(p.value(BODY), want.clone(), "쓴 글은 칸에 그대로");
    a.eq(p.count("form.iedit .fixes button[data-cell=again]"), 0, "다시 저장을 누르라고 하지 않는다");
    a.eq(p.count("form.iedit .fixes button[data-cell=back]"), 1, "취소는 남긴다");
    online.set(true);
    p.until("저절로 저장", |_| !sent.borrow().is_empty());
    a.eq(sent.borrow()[0]["body"].clone(), json!(want), "연결되면 쓴 글을 보낸다");
    p.wait_for(&format!("{} === null", stored(KEY)));
    p.wait_shown(".val.md");
    a.ok(p.text("form.iedit .said").is_empty(), "기다린다는 말을 지운다");
    a.eq(p.count("form.iedit .fixes"), 0, "취소 단추도 치운다");
    a.check(&mut c, "화면이 떠 있는 동안 연결이 돌아오면 저절로 저장한다");

    // 2. 끊긴 채로 앱을 닫았다 연다. 저장된 글이 그대로면 다시 보낸다
    let mut a = Asserts::default();
    online.set(false);
    sent.borrow_mut().clear();
    p.click(".val.md");
    p.wait_shown(BODY);
    p.eval(&format!("(() => {{ const t = document.querySelector({BODY:?}); t.value = {:?}; t.dispatchEvent(new Event('input', {{bubbles: true}})); }})()", "닫기 전에 쓴 글"));
    p.blur(BODY);
    p.wait_for(&said_is(WAIT_SAID));
    p.goto("http://engram.test/item/42");
    p.wait_for(&said_is(WAIT_SAID));
    a.eq(p.value(BODY), "닫기 전에 쓴 글".to_owned(), "남은 글을 칸에 다시 넣는다");
    a.ok(p.visible(BODY), "칸을 펼쳐 보인다");
    a.eq(p.count("form.iedit .draft"), 0, "이어 쓰기를 묻지 않는다");
    let before = tries.get();
    online.set(true);
    p.eval("dispatchEvent(new Event('online'))");
    p.until("열자마자 저장", |_| !sent.borrow().is_empty());
    a.ok(tries.get() > before, "online 이면 바로 보낸다");
    a.eq(sent.borrow()[0]["body"].clone(), json!("닫기 전에 쓴 글"), "남은 글을 보낸다");
    p.wait_for(&format!("{} === null", stored(KEY)));
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "닫았다 열어도 연결되면 저장한다");
}

/// 앱을 닫은 사이 다른 곳에서 본문이 바뀌었으면 보내지 않고 묻는다. 보낸 요청이 닿았는데 답만 잃었으면 저장된 것으로 본다.
#[test]
fn changed_elsewhere_asks_and_lost_answer_counts_as_saved() {
    let (was, html) = page_html();
    let step = Cell::new(0);
    let sent = RefCell::new(Vec::<Value>::new());
    let mut c = Checks::new("browser_offline_save.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            step.set(step.get() + 1);
            // 첫 요청은 맥에 닿아 저장됐지만 답이 끊긴다. 다음 요청은 판이 올라 겹침으로 온다
            if step.get() == 1 {
                return Answer::Abort;
            }
            Answer::json(409, &json!({"error": "version_conflict", "item": {"id": 42, "version": 2, "body": "답을 잃은 글"}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto("http://engram.test/item/42");
    p.wait_shown(".val.md");

    let mut a = Asserts::default();
    p.eval(&format!(
        "localStorage.clear(); localStorage.setItem({KEY:?}, JSON.stringify({{v: '기기에 남은 글', base: '옛 본문', at: Date.now(), q: 1}}))"
    ));
    p.goto("http://engram.test/item/42");
    p.wait_shown("form.iedit .draft");
    let t = p.text("form.iedit .draft span");
    a.ok(t.contains("그 뒤 다른 곳에서 바뀌었어요"), format!("바뀌었다고 알린다: {t}"));
    a.eq(p.value(BODY), was.clone(), "칸에 넣지 않는다");
    p.idle(300);
    a.eq(sent.borrow().len(), 0, "보내지 않는다");
    p.click("form.iedit .draft button[data-draft=drop]");
    p.wait_for(&format!("{} === null", stored(KEY)));
    a.check(&mut c, "그사이 바뀐 글은 보내지 않고 묻는다");

    let mut a = Asserts::default();
    p.click(".val.md");
    p.wait_shown(BODY);
    p.eval("(() => { const t = document.querySelector('form.iedit textarea[name=body]'); t.value = '답을 잃은 글'; t.dispatchEvent(new Event('input', {bubbles: true})); })()");
    p.blur(BODY);
    p.wait_for(&said_is(WAIT_SAID));
    p.eval("dispatchEvent(new Event('online'))");
    p.until("다시 보냄", |_| sent.borrow().len() >= 2);
    p.wait_for(&format!("{} === null", stored(KEY)));
    p.wait_shown(".val.md");
    a.ok(p.text("form.iedit .said").is_empty(), "겹침이라고 하지 않는다");
    a.eq(p.count("form.iedit .clash"), 0, "지금 값 줄도 없다");
    a.eq(sent.borrow().len(), 2, "한 번만 다시 보낸다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "닿았는데 답만 잃은 저장은 저장된 것으로 본다");
}

/// 새 작업일지도 끊긴 동안 남기면 기다렸다가 같은 request_id 로 보낸다.
#[test]
fn log_waits_and_sends_once() {
    let todo = with(&item(7, "보고서 쓰기", json!({})), json!({"project_id": 1, "body_parts": 1, "body_part": 1}));
    let html = Web::start(board().set("/item?id=7", todo).set("/links?id=7", no_links()).set("/journal?id=7", json!([]))).body("/item/7");
    let online = Cell::new(false);
    let sent = RefCell::new(Vec::<Value>::new());
    let mut c = Checks::new("browser_offline_save.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/item/7" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            if !online.get() {
                return Answer::Abort;
            }
            Answer::json(200, &json!({"ok": true, "item": {"id": 7, "version": 2}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    let log = "form.log textarea";
    p.init_script(NO_ASK);
    p.goto("http://engram.test/item/7");
    p.wait_shown(log);
    p.eval("localStorage.clear()");
    let mut a = Asserts::default();
    p.click(log);
    p.type_text("끊긴 채 남긴 일지");
    p.click("form.log button:not([type=button])");
    p.wait_for(&format!("document.querySelector('form.log .said')?.textContent === {WAIT_SAID:?}"));
    a.eq(p.value(log), "끊긴 채 남긴 일지".to_owned(), "글은 칸에 그대로");
    online.set(true);
    p.eval("dispatchEvent(new Event('online'))");
    p.wait_for("document.querySelector('form.log textarea')?.value === ''");
    let s = sent.borrow();
    a.ok(s.len() >= 2, format!("다시 보냈다 {}", s.len()));
    a.eq(s[0]["request_id"].clone(), s[s.len() - 1]["request_id"].clone(), "같은 request_id 로 보낸다");
    a.eq(s[s.len() - 1]["log"].clone(), json!("끊긴 채 남긴 일지"), "쓴 글을 보낸다");
    drop(s);
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "작업일지도 연결되면 남긴다");
}

const OUT_SAID: &str = "연결이 끊겼어요. 연결되면 추가할게요.";
const OUT_KEYS: &str = "Object.keys(localStorage).filter(k => k.startsWith('engram:draft:out:')).length";

fn board_html() -> String {
    Web::start(board()).body("/")
}

/// 할 일 빠른 추가: 끊긴 동안 더한 일은 칸을 비우고 보낼 목록에 쌓인다(둘째 것도 바로 쓴다). 앱을 닫았다 열어도 남아 있다가,
/// 연결되면 쌓인 차례대로 처음과 같은 request_id 로 보낸다. 답만 잃은 첫 요청은 다시 보내도 맥이 같은 항목을 돌려준다(replayed).
#[test]
fn quick_task_waits_and_sends_in_order() {
    let html = board_html();
    let online = Cell::new(false);
    let sent = RefCell::new(Vec::<Value>::new());
    let mut c = Checks::new("browser_offline_save.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(390, 760).phone(), |r: &Req| match r.pathname() {
        "/" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            let got = r.json();
            sent.borrow_mut().push(got.clone());
            if !online.get() {
                return Answer::Abort;
            }
            Answer::json(200, &json!({"ok": true, "item": {"id": 900, "version": 1, "title": got["title"].clone()}}))
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto("http://engram.test/");
    p.wait_shown(".qadd");
    p.eval("localStorage.clear()");
    p.click(".qadd button[data-q=task]");
    let input = ".qadd form.add input[name=title]";
    p.wait_shown(input);

    let mut a = Asserts::default();
    p.click(input);
    p.type_text("끊긴 채 더한 일");
    p.press("Enter");
    p.wait_for(&format!("{OUT_KEYS} === 1"));
    a.eq(p.value(input), String::new(), "칸을 비워 다음 것을 쓰게 한다");
    let said = p.text(".qadd form.add .said");
    a.ok(said.starts_with(OUT_SAID) && said.contains("'끊긴 채 더한 일'"), format!("기다린다고 알린다: {said}"));
    a.ok(p.eval("document.querySelector('.qadd form.add .said').classList.contains('note')") == json!(true), "문제가 아닌 말의 차분한 색");
    p.type_text("둘째 일");
    p.press("Enter");
    p.wait_for(&format!("{OUT_KEYS} === 2"));
    let said = p.text(".qadd form.add .said");
    a.ok(said.contains("'끊긴 채 더한 일' | '둘째 일'"), format!("둘 다 기다린다: {said}"));
    a.check(&mut c, "끊긴 동안 더한 일은 칸을 비우고 보낼 목록에 쌓는다");

    let mut a = Asserts::default();
    let first: Vec<Value> = sent.borrow().iter().filter(|s| s["op"] == "add").cloned().collect();
    p.goto("http://engram.test/");
    p.wait_shown(".qadd");
    p.click(".qadd button[data-q=task]");
    p.wait_for(&format!("document.querySelector('.qadd form.add .said')?.textContent.startsWith({OUT_SAID:?})"));
    a.eq(p.eval(OUT_KEYS), json!(2), "닫았다 열어도 남아 있다");
    sent.borrow_mut().clear();
    online.set(true);
    p.eval("dispatchEvent(new Event('online'))");
    p.wait_for(&format!("{OUT_KEYS} === 0"));
    let s: Vec<Value> = sent.borrow().iter().filter(|s| s["op"] == "add").cloned().collect();
    a.eq(json!(s.iter().map(|x| x["title"].clone()).collect::<Vec<_>>()), json!(["끊긴 채 더한 일", "둘째 일"]), "쌓인 차례대로 보낸다");
    a.eq(
        json!(s.iter().map(|x| x["request_id"].clone()).collect::<Vec<_>>()),
        json!(first.iter().map(|x| x["request_id"].clone()).collect::<Vec<_>>()),
        "처음 보낸 것과 같은 request_id 다",
    );
    a.ok(first[0]["request_id"] != first[1]["request_id"], "둘은 서로 다른 request_id 다");
    p.wait_for("document.querySelector('.qadd form.add .said')?.textContent.startsWith('추가했어요.')");
    a.eq(p.count(".qadd form.add .said button.odrop"), 0, "버리기 단추를 치운다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "연결되면 쌓인 차례대로 같은 request_id 로 보낸다");
}

/// 일정 추가: 연결된 뒤 맥이 거절하면(여기서는 반복 규칙) 보내기를 멈추고 글을 칸에 되돌려 까닭을 보인다. 「버리기」는 기다리는 것을 지운다.
#[test]
fn event_add_waits_then_refused_comes_back_and_drop_clears() {
    let html = board_html();
    let mode = Cell::new(0);
    let sent = RefCell::new(Vec::<Value>::new());
    let mut c = Checks::new("browser_offline_save.rs");
    let mut b = common::browser();
    let mut p = b.page(View::new(1280, 800), |r: &Req| match r.pathname() {
        "/" => Answer::html(&html, ""),
        "/edit" if r.method == "POST" => {
            sent.borrow_mut().push(r.json());
            match mode.get() {
                0 => Answer::Abort,
                _ => Answer::json(400, &json!({"error": "bad_request", "field": "repeat"})),
            }
        }
        "/edit" => Answer::json(200, &json!({"ok": true})),
        _ => Answer::Abort,
    });
    p.init_script(NO_ASK);
    p.goto("http://engram.test/");
    p.wait_shown(".qadd");
    p.eval("localStorage.clear()");
    p.click(".qadd button[data-q=event]");
    let input = ".qadd form.evadd input[name=title]";
    p.wait_shown(input);

    let mut a = Asserts::default();
    p.click(input);
    p.type_text("15:00 끊긴 채 일정");
    p.press("Enter");
    p.wait_for(&format!("{OUT_KEYS} === 1"));
    a.eq(p.value(input), String::new(), "칸을 비운다");
    p.click(".qadd form.evadd .said button.odrop");
    p.wait_for(&format!("{OUT_KEYS} === 0"));
    a.eq(p.text(".qadd form.evadd .said"), String::new(), "버리면 기다린다는 말도 지운다");
    a.check(&mut c, "버리기는 대기 중인 일정을 지운다");

    let mut a = Asserts::default();
    p.click(input);
    p.type_text("15:00 거절될 일정");
    p.press("Enter");
    p.wait_for(&format!("{OUT_KEYS} === 1"));
    let rid = sent.borrow().last().unwrap()["request_id"].clone();
    a.eq(sent.borrow().last().unwrap()["starts_at"].clone(), json!("15:00"), "시각을 읽어 보낸다");
    mode.set(1);
    p.eval("dispatchEvent(new Event('online'))");
    p.wait_for(&format!("document.querySelector({input:?}).value === '15:00 거절될 일정'"));
    a.eq(sent.borrow().last().unwrap()["request_id"].clone(), rid, "같은 request_id 로 보냈다");
    a.eq(p.text(".qadd form.evadd .said"), "제목이나 날짜가 맞지 않아요. 수정해서 다시 해 주세요.".to_owned(), "거절한 까닭을 보인다");
    a.eq(p.eval(OUT_KEYS), json!(0), "보낼 목록에서 뺀다");
    let n = sent.borrow().len();
    p.idle(400);
    a.eq(sent.borrow().len(), n, "더 보내지 않는다");
    a.eq(json!(p.errors(&["Failed to load resource"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "거절되면 글을 칸에 되돌린다");
}
