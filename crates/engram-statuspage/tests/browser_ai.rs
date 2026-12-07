//! AI 담당(2026-11-28, `/ai`). 자리마다 담당 AI·모델·effort·API 키 실행·이달 한도를 고르고 `ai` 동작으로 저장한다.
//! 모델은 러너가 채운 공식 목록에서만, effort 는 그 모델이 받는 것만 고른다.

mod common;

use std::cell::RefCell;

use common::board::*;
use engram_testkit::browser::{Answer, Asserts, Req, View};
use engram_testkit::{Checks, Value, json};

pub fn ai_routes() -> Routes {
    board()
        .set(
            "/agent/assign",
            json!([
                {"module": "manuscript", "engine": "claude", "model": "claude-opus-5-5", "effort": "high", "fallback": false, "month_cap_usd": null,
                 "labels": ["claude-code"], "updated_by": "user", "updated_at": "2026-11-28T21:00:00+09:00"},
                {"module": "report", "engine": "off", "model": null, "effort": null, "fallback": false, "month_cap_usd": null, "labels": [], "updated_by": null, "updated_at": null},
                {"module": "work", "engine": "grok", "model": null, "effort": null, "fallback": false, "month_cap_usd": null, "labels": [], "updated_by": "user", "updated_at": "2026-11-28T20:00:00+09:00"},
                {"module": "notes", "engine": "off", "model": null, "effort": null, "fallback": false, "month_cap_usd": null, "labels": [], "updated_by": null, "updated_at": null},
                {"module": "calendar", "engine": "off", "model": null, "effort": null, "fallback": false, "month_cap_usd": null, "labels": [], "updated_by": null, "updated_at": null}
            ]),
        )
        .set(
            "/agent/models",
            json!([
                {"engine": "claude", "slug": "claude-opus-5-5", "title": "Opus 5.5", "efforts": ["low", "medium", "high", "max"], "seen_at": "2026-11-28T03:00:00+09:00"},
                {"engine": "claude", "slug": "claude-sonnet-5-5", "title": "Sonnet 5.5", "efforts": ["low", "medium"], "seen_at": "2026-11-28T03:00:00+09:00"},
                {"engine": "gemini", "slug": "gemini-3-pro", "title": "Gemini 3 Pro", "efforts": ["low", "high"], "seen_at": "2026-11-28T03:00:00+09:00"}
            ]),
        )
        .set(
            "/agent/runs?limit=10",
            json!([
                {"id": 2, "job_id": 7, "module": "manuscript", "engine": "claude", "model": "claude-opus-5-5", "effort": "high", "auth": "local", "ok": true, "error": null,
                 "ms": 41200, "prompt_chars": 5300, "reply_chars": 800, "cost_usd": null, "at": "2026-11-28T21:10:00+09:00"},
                {"id": 1, "job_id": 6, "module": "manuscript", "engine": "claude", "model": "claude-opus-5-5", "effort": "high", "auth": "api", "ok": false, "error": "login_expired",
                 "ms": 900, "prompt_chars": 5300, "reply_chars": 0, "cost_usd": 0.0123, "at": "2026-11-28T21:05:00+09:00"}
            ]),
        )
        .set(
            "/agent/spend",
            json!({"month": "2026-11", "seats": [{"module": "manuscript", "usd": 0.0123, "runs": 1}], "keys": {"claude": true, "gemini": false}, "priced": []}),
        )
}

fn opts(p: &mut engram_testkit::browser::Page<'_>, sel: &str) -> Value {
    p.eval(&format!("[...document.querySelector({sel:?}).options].map(o => o.value)"))
}

#[test]
fn seats_can_be_chosen_and_saved() {
    let w = Web::start(ai_routes());
    let (code, html) = w.get("/ai");
    assert_eq!(code, 200, "{html}");
    let mut c = Checks::new("browser_ai.rs");
    let mut b = common::browser();
    let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
    let answer: RefCell<(u16, Value)> = RefCell::new((200, json!({"ok": true, "assign": {}})));
    let mut p = b.page(View::new(390, 844).phone(), |r: &Req| match r.pathname() {
        "/ai" if r.navigation => Answer::html(&html, ""),
        "/edit" => {
            sent.borrow_mut().push(r.json());
            let (code, v) = answer.borrow().clone();
            Answer::json(code, &v)
        }
        _ => Answer::Abort,
    });
    p.watch_busy();
    p.goto("http://engram.test/ai");
    p.wait_shown("form.aiset");
    let mut a = Asserts::default();
    let ms = r#"form.aiset .aiseat[data-module=manuscript]"#;
    let msg = "form.aiset .msg";
    let save = "form.aiset button[type=submit]";
    let set = |p: &mut engram_testkit::browser::Page<'_>, sel: &str, v: &str| {
        p.eval(&format!(
            "(() => {{ const s = document.querySelector({sel:?}); s.value = {v:?}; s.dispatchEvent(new Event('change', {{bubbles: true}})); }})()"
        ));
    };
    a.eq(p.count("form.aiset .aiseat"), 5, "자리 다섯이 한 양식 안의 줄");
    a.eq(p.count("form.aiset button[type=submit]"), 1, "저장 단추는 하나");
    a.eq(opts(&mut p, &format!("{ms} select[name=model]")), json!(["", "claude-opus-5-5", "claude-sonnet-5-5"]), "Claude 모델만");
    a.eq(opts(&mut p, &format!("{ms} select[name=effort]")), json!(["", "low", "medium", "high", "max"]), "Opus 의 effort");
    a.eq(p.text(r#"form.aiset .aiseat[data-module=work] .aino"#), "Grok이 맡아요. 모델은 Grok 쪽 설정을 따라요.".to_owned(), "Grok 설명");
    a.eq(
        p.eval(r#"[...document.querySelector('form.aiset .aiseat select[name=engine]').options].map(o => o.text)"#),
        json!(["끔", "Grok", "Claude", "Gemini"]),
        "담당 이름은 영문으로 맞춘다",
    );
    let got = p.eval(
        r#"(() => { const tabs = document.querySelector('.tabs').getBoundingClientRect(), b = document.querySelector('form.aiset button[type=submit]');
  b.scrollIntoView({block: 'center'});
  const all = [...document.querySelectorAll('form.aiset select, form.aiset button, form.aiset summary')].filter(x => x.offsetParent);
  return {tall: all.every(x => x.getBoundingClientRect().height >= 44), wide: document.documentElement.scrollWidth <= innerWidth,
    clear: b.getBoundingClientRect().bottom <= tabs.top,
    off: getComputedStyle(document.querySelector('form.aiset .aiseat[data-module=report] fieldset')).display,
    api: document.querySelector('form.aiset .aiseat[data-module=manuscript] details.aiapi').open}; })()"#,
    );
    a.eq((got["tall"].clone(), got["wide"].clone()), (json!(true), json!(true)), "누르는 것은 44px 이상이고 가로로 넘치지 않는다");
    a.eq(
        (got["clear"].clone(), got["off"].clone(), got["api"].clone()),
        (json!(true), json!("none"), json!(false)),
        "저장 단추가 탭 막대에 가리지 않고, 끈 자리는 모델 칸이 숨고, API 키 실행은 접혀 있다",
    );
    let look = p.eval(common::FIELDS_LOOK);
    a.eq(look["bad"].clone(), json!([]), "드롭다운, 숫자 칸, 주 단추가 공용 모양이다");
    a.eq(look["n"].as_u64().is_some_and(|n| n >= 5), true, "자리마다 칸을 쟀다");

    // 아무것도 안 바꾸고 저장하면 보내지 않는다
    p.click(save);
    p.until("바뀐 것 없음", |p| p.text(msg) == "바뀐 것이 없어요.");
    a.eq(sent.borrow().len(), 0, "바뀐 줄이 없으면 보내지 않는다");

    // 모델을 바꾸면 그 모델이 받는 effort 만 남고, 받지 않는 값은 「기본」으로 돌아간다. 기본 모델이면 effort 칸은 잠긴다
    set(&mut p, &format!("{ms} select[name=model]"), "claude-sonnet-5-5");
    a.eq(opts(&mut p, &format!("{ms} select[name=effort]")), json!(["", "low", "medium"]), "Sonnet 의 effort");
    a.eq(p.value(&format!("{ms} select[name=effort]")), String::new(), "받지 않는 high 는 기본으로");
    set(&mut p, &format!("{ms} select[name=model]"), "");
    a.eq(p.eval(&format!("document.querySelector('{ms} select[name=effort]').disabled")), json!(true), "기본 모델이면 effort 를 못 고른다");

    // 담당을 Gemini 로 바꾸면 모델 칸이 Gemini 목록이 된다
    set(&mut p, &format!("{ms} select[name=engine]"), "gemini");
    a.eq(opts(&mut p, &format!("{ms} select[name=model]")), json!(["", "gemini-3-pro"]), "Gemini 모델만");

    // API 키 실행을 켜고 한도를 비우면 보내지 않고, 접힌 칸을 펼쳐 알린다
    set(&mut p, &format!("{ms} select[name=model]"), "gemini-3-pro");
    set(&mut p, &format!("{ms} select[name=effort]"), "low");
    p.eval(&format!(
        "(() => {{ const f = document.querySelector('{ms}'), x = f.querySelector('input[name=fallback]'); x.checked = true; x.dispatchEvent(new Event('change', {{bubbles: true}})); }})()"
    ));
    a.eq(p.text(&format!("{ms} .aist")), "켜짐".to_owned(), "접힌 제목에 켜짐이 보인다");
    p.click(save);
    p.until("한도 알림", |p| p.text(msg) == "원고: API 키로 실행하려면 이달 한도를 넣어 주세요.");
    a.eq(sent.borrow().len(), 0, "한도 없이는 보내지 않는다");
    a.eq(p.eval(&format!("document.querySelector('{ms} details.aiapi').open")), json!(true), "한도 칸이 보이게 펼친다");

    p.fill(&format!("{ms} input[name=month_cap_usd]"), "5");
    p.click(save);
    p.until("저장", |_| sent.borrow().len() == 1);
    a.eq(
        sent.borrow()[0].clone(),
        json!({"op": "ai", "module": "manuscript", "engine": "gemini", "labels": ["claude-code"], "model": "gemini-3-pro", "effort": "low", "fallback": true, "month_cap_usd": 5}),
        "바꾼 줄만, 고른 값과 이름표를 보낸다",
    );
    p.quiet(); // 답을 받아 적을 때까지
    p.until("저장했어요", |p| p.text(msg) == "저장했어요.");

    // 끄면 모델 칸은 보내지 않는다. 거절은 그 자리 이름과 까닭을 적는다
    *answer.borrow_mut() = (403, json!({"error": "not_owner"}));
    set(&mut p, &format!("{ms} select[name=engine]"), "off");
    p.click(save);
    p.quiet();
    p.until("거절", |p| p.text(msg) == "원고: 소유자만 바꿀 수 있어요.");
    a.eq(sent.borrow().len(), 2, "저장된 줄은 다시 보내지 않는다");
    a.eq(
        sent.borrow()[1].clone(),
        json!({"op": "ai", "module": "manuscript", "engine": "off", "labels": ["claude-code"]}),
        "끔은 모델 칸 없이",
    );
    a.eq(p.text(&format!("{ms} .aino")), "AI가 맡지 않아요.".to_owned(), "끔의 설명");
    a.eq(p.errors(&["Failed to load resource"]), Vec::<String>::new(), "스크립트 오류가 없다");
    drop(p);
    a.check(&mut c, "AI 담당 390px");

    // 최근 실행 표와 메뉴
    let main = w.main("/ai");
    assert!(main.contains("login_expired") && main.contains("41.2초") && main.contains("$0.0123") && main.contains("API 키"), "{main}");
    assert!(main.contains("이달 API $0.01 (어림)"), "이달 쓴 돈 {main}");
    assert!(w.body("/ai").contains(r#"<a href="/ai" class="on" aria-current="page">"#), "메뉴에 AI 담당이 있고 켜져 있다");
}
