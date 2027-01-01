//! 노트 공유 칸(2026-12-07). 노트 한 건의 「⋯」 메뉴 「공유」가 제목 줄 아래 공유 칸(공용 `.panel`)을 연다.
//! 기간을 골라 「링크 만들기」를 누르면 링크를 복사 줄(공용 `.copyrow`)에 한 번만 보이고, 아래 목록(공용 `.irows`)에
//! 그 링크가 붙는다. 줄마다 열어 본 횟수가 보이고 「링크 복사」(다시 복사), 「다시 내보내기」, 「의견 받기」, 「끊기」가 있다. 「끊기」는 두 번 눌러야 끊는다.
//! 「의견 받기」(2026-12-15)는 그 링크의 글 끝에 의견 칸을 켜고, 받은 의견은 본문 아래 받은 줄 함에 모인다. 「의견 닫기」는 한 번에 닫는다. 폭 360·390·768·1180·1440 에서 가로로 넘치지 않고 누르는 곳은 44px 이상이다(폰·패드).

mod common;

use std::cell::RefCell;

use common::board::*;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::{Checks, Value, json};

/// `SHARE_SHOTS=<폴더>` 면 그 순간의 화면을 png 로 남긴다(PR 에 붙이는 캡처).
fn shot(p: &mut Page<'_>, name: &str) {
    let Ok(dir) = std::env::var("SHARE_SHOTS") else { return };
    use base64::Engine;
    let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": false}));
    let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
    std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
}

/// 만들기(`make`·`form`)는 누름마다 지은 열쇠(32자리 소문자 16진수)를 싣는다. 열쇠를 뗀 요청과 열쇠를 돌려준다(없으면 빈 글자)
fn keyed(v: &Value) -> (Value, String) {
    let mut v = v.clone();
    let key = v.as_object_mut().and_then(|m| m.remove("request_id"));
    let key = key.as_ref().and_then(Value::as_str).filter(|k| k.len() == 32 && k.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    let key = key.unwrap_or_default().to_owned();
    (v, key)
}

const LOOK: &str = r#"(() => {
  const p = document.querySelector('.panel.share'), r = p.getBoundingClientRect();
  // 체크 칸은 글자까지 한 덩어리(label)가 누르는 곳이다
  const hits = [...p.querySelectorAll('button, select, input')].filter(x => x.getClientRects().length).map(x => Math.round((x.type === 'checkbox' ? x.closest('label') : x).getBoundingClientRect().height));
  return {wide: document.documentElement.scrollWidth <= innerWidth, inside: r.left >= 0 && r.right <= innerWidth, low: Math.min(...hits),
          row: (() => { const i = p.querySelector('.copyrow input').getBoundingClientRect(), b = p.querySelector('.copyrow button').getBoundingClientRect();
                         return b.left >= i.right && Math.abs(b.top - i.top) < 2 && b.right <= r.right; })(),
          under: p.previousElementSibling.classList.contains('dochead'), pri: getComputedStyle(p.querySelector('button.smake')).backgroundColor !== 'rgba(0, 0, 0, 0)'};
})()"#;

#[test]
fn notes_share_panel_makes_lists_and_cuts_links() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": "본문"}));
    let item = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_share.rs");
    let mut b = common::browser();
    for (view, at, touch) in [
        (View::new(360, 760).phone(), "360", true),
        (View::new(390, 844).phone(), "390", true),
        (View::new(768, 1024), "768", true),
        (View::new(1180, 820), "1180", true),
        (View::new(1440, 900), "1440", false),
    ] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let links: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&item, ""),
            "/share/act" if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got.clone());
                match got["op"].as_str().unwrap_or("") {
                    "make" => {
                        let id = links.borrow().len() + 1;
                        let exp = if got["days"] == 0 { Value::Null } else { json!("2026-12-14T15:30:00+09:00") };
                        links.borrow_mut().push(json!({"id": id, "item_id": 42, "created_at": "2026-12-07T15:30:00+09:00", "expires_at": exp, "expired": false, "images": 0, "views": 3, "stale": true, "refreshed_at": null, "url": "https://share.example:8443/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde"}));
                        Answer::json(200, &json!({"ok": true, "id": id, "path": "/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde", "url": "https://share.example:8443/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde", "expires_at": exp}))
                    }
                    "refresh" => {
                        for l in links.borrow_mut().iter_mut() {
                            l["stale"] = json!(false);
                            l["refreshed_at"] = json!("2026-12-08T09:05:00+09:00");
                        }
                        Answer::json(200, &json!({"ok": true}))
                    }
                    "auto" => {
                        for l in links.borrow_mut().iter_mut().filter(|l| l["id"] == got["id"]) {
                            l["auto"] = got["on"].clone();
                        }
                        Answer::json(200, &json!({"ok": true, "auto": got["on"]}))
                    }
                    "revoke" => {
                        links.borrow_mut().retain(|l| l["id"] != got["id"]);
                        Answer::json(200, &json!({"ok": true, "revoked": true}))
                    }
                    // 의견 칸 켜기와 닫기: 켠 링크는 칸 정의가 붙고, 닫으면 closed_at 이 선다
                    "comments" | "close" => {
                        let on = got["op"] == "comments";
                        for l in links.borrow_mut().iter_mut().filter(|l| l["id"] == got["id"]) {
                            l["fields"] = json!([{"name": "의견", "format": "longtext", "required": true}]);
                            l["received"] = json!(1);
                            l["closed_at"] = if on { Value::Null } else { json!("2026-12-08T10:00:00+09:00") };
                        }
                        Answer::json(200, &json!({"ok": true, "closed": !on}))
                    }
                    // 받은 줄 함: 의견 칸을 켠 링크마다 의견 하나
                    "rows" => {
                        let boxes: Vec<Value> = links
                            .borrow()
                            .iter()
                            .filter(|l| l["fields"].is_array())
                            .map(|l| with(l, json!({"kind": "read", "rows": [{"id": 1, "vals": ["좋아요 <b>굵게</b>"], "received_at": "2026-12-08T09:30:00+09:00"}]})))
                            .collect();
                        Answer::json(200, &json!({"ok": true, "list": boxes}))
                    }
                    _ => Answer::json(200, &json!({"ok": true, "list": links.borrow().clone(), "public": true})),
                }
            }
            _ => Answer::Abort,
        });
        // 끝나는 때는 기기 시간대로 적는다. 시험 브라우저는 서울로 둔다
        p.call("Emulation.setTimezoneOverride", json!({"timezoneId": "Asia/Seoul"}));
        p.goto("https://engram.test/item/42");
        p.wait_shown("details.dmenu summary");
        let mut a = Asserts::default();
        a.eq(p.visible(".panel.share"), false, format!("{at}: 공유 칸은 처음에 닫혀 있다"));
        p.click("details.dmenu summary");
        p.wait_shown("details.dmenu button.shr");
        p.click("details.dmenu button.shr");
        p.wait_shown(".panel.share button.smake");
        a.eq(p.eval("document.querySelector('details.dmenu').open"), json!(false), format!("{at}: 메뉴는 닫힌다"));
        p.wait_for("document.querySelector('.panel.share .slist').hidden === true");
        a.eq(p.value(".panel.share select[name=days]"), "7".to_owned(), format!("{at}: 기간은 처음에 7일"));
        shot(&mut p, &format!("share-{at}-open"));

        p.click(".panel.share button.smake");
        p.wait_shown(".panel.share .sgot input");
        p.wait_for("document.querySelectorAll('.panel.share .slist li').length === 1");
        a.ok(p.value(".panel.share .sgot input").starts_with("https://share.example:8443/s/"), format!("{at}: 공개 주소가 칸에 들어간다"));
        a.eq(p.text(".panel.share .slist li b"), "12/14 15:30까지".to_owned(), format!("{at}: 목록에 끝나는 때"));
        let look = p.eval(LOOK);
        a.eq(look["wide"].clone(), json!(true), format!("{at}: 가로로 넘치지 않는다"));
        a.eq(look["inside"].clone(), json!(true), format!("{at}: 칸이 화면 안"));
        a.eq(look["row"].clone(), json!(true), format!("{at}: 복사 단추는 링크 칸 오른쪽 같은 줄"));
        a.eq(look["under"].clone(), json!(true), format!("{at}: 제목 줄 바로 아래"));
        a.eq(look["pri"].clone(), json!(true), format!("{at}: 만들기는 공용 주 단추"));
        if touch {
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {}", look["low"]));
        }
        p.click(".panel.share .copyrow button");
        p.wait_for("/복사했어요|길게 눌러/.test(document.querySelector('.panel.share .said').textContent)");
        shot(&mut p, &format!("share-{at}-made"));
        // 목록 줄: 열어 본 횟수와 노트가 바뀌었다는 표시, 단추 셋이 줄 안에 있다
        let small = p.text(".panel.share .slist li small");
        a.ok(small.contains("3번 열림") && small.contains("노트가 바뀜"), format!("{at}: 열어 본 횟수와 바뀜 표시: {small}"));
        let fit_js = "(() => { const li = document.querySelector('.panel.share .slist li').getBoundingClientRect(); return [...document.querySelectorAll('.panel.share .slist li button')].map(b => b.getBoundingClientRect()).every(r => r.left >= li.left && r.right <= li.right && r.right <= innerWidth && r.bottom <= li.bottom + 1); })()";
        a.eq(p.eval(fit_js), json!(true), format!("{at}: 줄의 단추가 줄 밖으로 나가지 않는다"));
        a.eq(
            p.eval("[...document.querySelectorAll('.panel.share .slist li button')].map(b => b.textContent)"),
            json!(["링크 복사", "다시 내보내기", "자동 반영 켜기", "의견 받기", "공유 중지"]),
            format!("{at}: 줄의 단추"),
        );
        // 다시 복사: 링크 칸을 비운 뒤 목록의 「링크 복사」가 같은 링크를 다시 채운다
        p.eval("document.querySelector('.panel.share .sgot input').value = ''; document.querySelector('.panel.share .sgot').hidden = true; document.querySelector('.panel.share .said').textContent = ''");
        p.click(".panel.share .slist button.scopy");
        p.wait_for("/복사했어요|길게 눌러/.test(document.querySelector('.panel.share .said').textContent)");
        a.ok(
            p.value(".panel.share .sgot input").ends_with("/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde"),
            format!("{at}: 다시 복사한 링크"),
        );
        // 다시 내보내기: 한 번 누르면 되고 바뀜 표시가 사라진다
        p.click(".panel.share .slist button.sre");
        p.wait_for("document.querySelector('.panel.share .said').textContent.startsWith('다시 내보냈어요')");
        let small = p.text(".panel.share .slist li small");
        a.ok(small.contains("다시 내보냄 12/8 09:05") && !small.contains("노트가 바뀜"), format!("{at}: 다시 내보낸 때: {small}"));
        shot(&mut p, &format!("share-{at}-again"));

        // 의견 받기: 단추가 「의견 닫기」로 바뀌고 본문 아래에 받은 의견이 글자로만 보인다. 닫기는 한 번에 된다
        let buttons = "[...document.querySelectorAll('.panel.share .slist li button')].map(b => b.textContent)";
        a.eq(p.visible(".inbox"), false, format!("{at}: 의견 칸을 켜기 전에는 함이 없다"));
        // 폰에서는 목록 줄의 단추가 아래 탭 줄에 가려 있을 수 있다(제목 위에 사는 곳 줄이 생겨 한 줄 내려왔다). 보이게 올린 뒤 누른다
        p.eval("document.querySelector('.panel.share .slist button.scm').scrollIntoView({block: 'center'})");
        p.click(".panel.share .slist button.scm");
        p.wait_for("document.querySelector('.panel.share .said').textContent.startsWith('의견 칸을 켰어요')");
        a.eq(
            p.eval(buttons),
            json!(["링크 복사", "다시 내보내기", "자동 반영 켜기", "의견 닫기", "공유 중지"]),
            format!("{at}: 켠 뒤의 단추"),
        );
        a.ok(p.text(".panel.share .slist li small").ends_with("의견 1개 받음"), format!("{at}: 받은 의견 수"));
        p.wait_shown(".ibx");
        a.eq(p.text(".ibx .ihead b"), "받은 의견 1".to_owned(), format!("{at}: 받은 의견 함"));
        a.eq(p.text(".ibx .ihead .m"), "읽는 링크 | 12/14 15:30까지 | 의견 1개 받음 | 열림".to_owned(), format!("{at}: 함의 머리 줄"));
        a.eq(
            p.eval("[document.querySelector('.ibx thead th:not(.ck)').textContent, document.querySelector('.ibx tbody td:not(.ck)').textContent, !!document.querySelector('.ibx tbody b')]"),
            json!(["의견", "좋아요 <b>굵게</b>", false]),
            format!("{at}: 의견은 글자로만"),
        );
        a.eq(p.eval(fit_js), json!(true), format!("{at}: 단추 넷이 줄 밖으로 나가지 않는다"));
        p.eval("document.querySelector('.ibx').scrollIntoView({block: 'center'})");
        let look = p.eval(INBOX_LOOK);
        a.eq(json!([look["wide"], look["inside"], look["reach"]]), json!([true, true, true]), format!("{at}: 받은 의견 함이 화면 안"));
        if touch {
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 함의 단추 44px 이상 {}", look["low"]));
        }
        shot(&mut p, &format!("share-{at}-comments"));
        p.eval("document.querySelector('.panel.share').scrollIntoView({block: 'start'})");
        p.click(".panel.share .slist button.sclose");
        p.wait_for("document.querySelector('.panel.share .said').textContent.startsWith('의견 칸을 닫았어요')");
        a.eq(
            p.eval(buttons),
            json!(["링크 복사", "다시 내보내기", "자동 반영 켜기", "의견 받기", "공유 중지"]),
            format!("{at}: 닫은 뒤의 단추"),
        );
        a.ok(p.text(".panel.share .slist li small").ends_with("의견 닫음"), format!("{at}: 닫음 표시"));
        a.eq(p.eval("document.querySelector('.panel.share .slist li').dataset.lv"), json!("ok"), format!("{at}: 글은 그대로 열려 있다"));
        // 자동 반영: 확인창 없이 한 번에 켜지고, 켠 뒤 안내 한 줄과 줄의 표시가 보인다. 끄기도 한 번
        p.click(".panel.share .slist button.sauto");
        p.wait_for(
            "document.querySelector('.panel.share .said').textContent.startsWith('자동 반영을 켰어요. 노트를 수정하면 링크에도 바로 반영돼요')",
        );
        a.eq(p.text(".panel.share .slist button.sauto"), "자동 반영 끄기".to_owned(), format!("{at}: 켠 뒤의 단추 이름"));
        a.ok(p.text(".panel.share .slist li small").contains("| 자동 반영 |"), format!("{at}: 줄의 자동 반영 표시"));
        a.eq(p.eval(fit_js), json!(true), format!("{at}: 자동 반영을 켠 줄의 단추도 줄 안"));
        shot(&mut p, &format!("share-{at}-auto"));
        p.click(".panel.share .slist button.sauto");
        p.wait_for("document.querySelector('.panel.share .said').textContent.startsWith('자동 반영을 껐어요')");
        a.eq(p.text(".panel.share .slist button.sauto"), "자동 반영 켜기".to_owned(), format!("{at}: 끈 뒤의 단추 이름"));
        p.wait_for(
            "document.querySelector('.ibx .ihead .m')?.textContent.endsWith('의견 닫음') && !document.querySelector('.ibx .iclose')",
        );

        p.click(".panel.share .slist button.scut");
        a.eq(p.text(".panel.share .slist button.scut"), "한 번 더 누르면 공유를 중지해요".to_owned(), format!("{at}: 한 번 누르면 묻는다"));
        p.click(".panel.share .slist button.scut");
        p.wait_for("document.querySelector('.panel.share .slist').hidden === true");
        a.ok(p.text(".panel.share .said").starts_with("공유를 중지했어요"), format!("{at}: 중지했다고 알린다"));
        // 만들 때 「글 끝에 의견 칸 두기」를 고르면 만든 링크에 바로 켠다
        p.click(".panel.share .scmt input");
        p.click(".panel.share button.smake");
        p.wait_for("/받은 의견은 본문 아래에 모여요/.test(document.querySelector('.panel.share .said').textContent)");
        p.wait_for("document.querySelector('.panel.share .slist button.sclose')?.textContent === '의견 닫기'");
        p.click(".panel.share .px");
        a.eq(p.visible(".panel.share"), false, format!("{at}: 닫기"));
        // 받은 줄 함은 화면을 열 때와 링크를 끊은 뒤에 따로 읽는다(rows). 아래 시험이 본다
        let ops: Vec<Value> =
            sent.borrow().iter().filter(|s| s["op"] != "rows").map(|s| json!([s["op"], s["item"], s["days"], s["id"]])).collect();
        a.eq(
            json!(ops),
            json!([
                ["list", 42, null, null],
                ["make", 42, 7, null],
                ["list", 42, null, null],
                ["refresh", null, null, 1],
                ["list", 42, null, null],
                ["comments", null, null, 1],
                ["list", 42, null, null],
                ["close", null, null, 1],
                ["list", 42, null, null],
                ["auto", null, null, 1],
                ["list", 42, null, null],
                ["auto", null, null, 1],
                ["list", 42, null, null],
                ["revoke", null, null, 1],
                ["list", 42, null, null],
                ["make", 42, 7, null],
                ["comments", null, null, 1],
                ["list", 42, null, null]
            ]),
            format!("{at}: 보낸 동작"),
        );
        let keys: Vec<String> = sent.borrow().iter().filter(|s| s["op"] == "make").map(|s| keyed(s).1).collect();
        a.ok(keys.len() == 2 && keys.iter().all(|k| !k.is_empty()) && keys[0] != keys[1], format!("{at}: 만들 때마다 새 열쇠 {keys:?}"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 노트 공유 칸"));
    }
}

const INBOX_LOOK: &str = r#"(() => {
  const s = document.querySelector('.ibx'), r = s.getBoundingClientRect();
  const hits = [...s.querySelectorAll('button')].map(x => x.getBoundingClientRect());
  return {wide: document.documentElement.scrollWidth <= innerWidth, inside: r.left >= 0 && r.right <= innerWidth,
          low: Math.min(...hits.map(h => Math.round(h.height))), reach: hits.every(h => h.left >= 0 && h.right <= innerWidth),
          seen: r.top < innerHeight && r.bottom > 0, raw: s.querySelector('tbody').innerHTML.includes('&lt;b&gt;') && !s.querySelector('tbody b, tbody a, tbody img')};
})()"#;

/// 받는 링크(2026-12-14). 공유 칸에서 종류를 「받는 링크」로 고르면 노트 첫 표의 머리 줄이 칸으로 채워진다.
/// 받은 줄은 본문 아래에 누르지 않아도 보이고 글자로만 그린다. 고른 줄 넣기, 모두 넣기(비밀값이 든 줄은 남음), 버리기, 마감을 차례로 한다.
/// 폭 390(폰)과 1440 에서 가로로 넘치지 않고 받은 줄 함과 단추가 화면 안에 있다.
#[test]
fn form_link_collects_rows_under_the_note() {
    let body = "모임 안내\n\n| 이름 | 참석 | 한마디 |\n| --- | --- | --- |\n| 김하나 | 참석 | 케이크 |";
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body}));
    let item = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_share.rs");
    let mut b = common::browser();
    for (view, at, touch) in [(View::new(390, 844).phone(), "390", true), (View::new(1440, 900), "1440", false)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let link: RefCell<Value> = RefCell::new(Value::Null);
        let rows: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&item, ""),
            "/share/act" if r.method == "POST" => {
                let got = r.json();
                // 읽기만 하는 동작(받은 줄, 목록, 받을 곳에 채울 틀 목록)은 보낸 동작으로 세지 않는다
                if got["op"] != "rows" && got["op"] != "list" && got["op"] != "types" {
                    sent.borrow_mut().push(got.clone());
                }
                let gone = |ids: &Value| rows.borrow_mut().retain(|r| !ids.as_array().unwrap().contains(&r["id"]));
                match got["op"].as_str().unwrap_or("") {
                    "form" => {
                        *link.borrow_mut() = json!({"id": 5, "item_id": 42, "kind": "form", "created_at": "2026-12-14T15:30:00+09:00",
                            "expires_at": "2026-12-21T15:30:00+09:00", "expired": false, "closed_at": null, "images": 0,
                            "fields": got["fields"], "received": 0, "max_rows": 200});
                        Answer::json(200, &json!({"ok": true, "id": 5, "path": "/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde", "url": "https://share.example:8443/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde", "expires_at": "2026-12-21T15:30:00+09:00"}))
                    }
                    "rows" | "list" => {
                        let mut l = link.borrow().clone();
                        if l.is_null() {
                            return Answer::json(200, &json!({"ok": true, "list": [], "public": true}));
                        }
                        l["rows"] = json!(rows.borrow().clone());
                        l["pending"] = json!(rows.borrow().len());
                        Answer::json(200, &json!({"ok": true, "list": [l], "public": true}))
                    }
                    "accept" if got["rows"].is_array() => {
                        gone(&got["rows"]);
                        Answer::json(200, &json!({"ok": true, "accepted": 1, "held": []}))
                    }
                    // 모두 넣기: 3번 줄은 비밀값이라 남는다
                    "accept" => {
                        gone(&json!([2]));
                        Answer::json(200, &json!({"ok": true, "accepted": 1, "held": [{"id": 3, "rule": "password"}]}))
                    }
                    "discard" => {
                        gone(&got["rows"]);
                        Answer::json(200, &json!({"ok": true, "discarded": 1}))
                    }
                    "close" => {
                        link.borrow_mut()["closed_at"] = json!("2026-12-14T16:00:00+09:00");
                        Answer::json(200, &json!({"ok": true, "closed": true}))
                    }
                    _ => Answer::json(400, &json!({"error": "bad_request"})),
                }
            }
            _ => Answer::Abort,
        });
        p.call("Emulation.setTimezoneOverride", json!({"timezoneId": "Asia/Seoul"}));
        p.goto("https://engram.test/item/42");
        p.wait_shown("details.dmenu summary");
        let mut a = Asserts::default();
        a.eq(p.visible(".inbox"), false, format!("{at}: 받는 링크가 없으면 받은 줄 함은 안 보인다"));
        let version = p.eval("+document.querySelector('[data-id=\"42\"][data-version]').dataset.version");

        // ── 만들기: 종류를 바꾸면 표의 머리 줄이 칸이 된다
        p.click("details.dmenu summary");
        p.wait_shown("details.dmenu button.shr");
        p.click("details.dmenu button.shr");
        p.wait_shown(".panel.share button.smake");
        a.eq(p.visible(".panel.share .sform"), false, format!("{at}: 처음은 읽는 링크"));
        // 폰에서는 아래 탭 줄이 화면 아래쪽을 덮는다. 누를 것을 화면 가운데로 올린 뒤 누른다
        let tap = |p: &mut Page<'_>, sel: &str| {
            p.eval(&format!(
                "document.querySelector('{}').scrollIntoView({{block: 'center'}})",
                sel.replace('\\', "").replace('"', "\\\"")
            ));
            p.click(sel);
        };
        let pick = |p: &mut Page<'_>, sel: &str, v: &str| {
            p.eval(&format!("(() => {{ const x = document.querySelector('{sel}'); x.value = '{v}'; x.dispatchEvent(new Event('change', {{bubbles: true}})); }})()"));
        };
        pick(&mut p, ".panel.share select[name=kind]", "form");
        p.wait_shown(".panel.share .sflds li");
        a.eq(
            p.eval("[...document.querySelectorAll('.panel.share .sflds [name=fname]')].map(x => x.value)"),
            json!(["이름", "참석", "한마디"]),
            format!("{at}: 칸 이름은 노트 첫 표의 머리 줄"),
        );
        a.eq(p.text(".panel.share button.smake"), "받는 링크 만들기".to_owned(), format!("{at}: 단추 이름"));
        a.eq(p.visible(".panel.share .sread"), false, format!("{at}: 읽는 링크 설명은 숨는다"));
        tap(&mut p, ".panel.share .sflds li:nth-child(1) [name=freq]");
        pick(&mut p, ".panel.share .sflds li:nth-child(2) [name=ffmt]", "select");
        p.wait_shown(".panel.share .sflds li:nth-child(2) [name=fopts]");
        p.fill(".panel.share .sflds li:nth-child(2) [name=fopts]", "참석, 불참, 참석");
        pick(&mut p, ".panel.share .sflds li:nth-child(3) [name=ffmt]", "longtext");
        tap(&mut p, ".panel.share button.sfadd");
        a.eq(p.count(".panel.share .sflds li"), 4, format!("{at}: 칸 추가"));
        tap(&mut p, ".panel.share button.smake");
        p.wait_for("/칸 이름/.test(document.querySelector('.panel.share .said').textContent)");
        a.eq(sent.borrow().len(), 0, format!("{at}: 이름 없는 칸이 있으면 보내지 않는다"));
        let look = p.eval(LOOK);
        a.eq(look["wide"].clone(), json!(true), format!("{at}: 칸 정의가 열려도 가로로 넘치지 않는다"));
        a.eq(look["inside"].clone(), json!(true), format!("{at}: 칸이 화면 안"));
        if touch {
            // 체크 상자는 그것을 감싼 이름표(label)가 누르는 자리다
            let low = p.eval("Math.min(...[...document.querySelectorAll('.panel.share :is(button, select, input:not([type=checkbox]), .sflds label)')].filter(x => x.getClientRects().length).map(x => Math.round(x.getBoundingClientRect().height)))");
            a.ok(low.as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {low}"));
        }
        shot(&mut p, &format!("form-{at}-fields"));
        tap(&mut p, ".panel.share .sflds li:nth-child(4) .sfdel");
        tap(&mut p, ".panel.share button.smake");
        p.wait_shown(".panel.share .sgot input");
        p.wait_for("document.querySelectorAll('.panel.share .slist li').length === 1");
        a.ok(!keyed(&sent.borrow()[0]).1.is_empty(), format!("{at}: 받는 링크도 열쇠를 싣는다"));
        a.eq(
            keyed(&sent.borrow()[0]).0,
            json!({"op": "form", "item": 42, "days": 7, "fields": [
                {"name": "이름", "format": "text", "required": true},
                {"name": "참석", "format": "select", "options": ["참석", "불참"]},
                {"name": "한마디", "format": "longtext"}]}),
            format!("{at}: 보낸 칸 정의"),
        );
        a.eq(p.text(".panel.share .slist li b"), "받는 링크 | 12/21 15:30까지".to_owned(), format!("{at}: 목록에 종류와 끝나는 때"));
        a.ok(p.text(".panel.share .slist li small").ends_with("0줄 받음 | 열림"), format!("{at}: 받은 줄 수와 열림"));
        a.eq(p.count(".panel.share .slist button.sclose"), 1, format!("{at}: 목록에 마감 단추"));
        let look = p.eval(LOOK);
        a.eq(look["wide"].clone(), json!(true), format!("{at}: 만든 뒤 가로로 넘치지 않는다"));
        shot(&mut p, &format!("form-{at}-made"));
        p.click(".panel.share .px");

        // ── 받은 줄: 누르지 않아도 본문 아래에 보인다. 글자로만 그린다
        p.wait_shown(".ibx");
        a.eq(p.text(".ibx .ihead b"), "받은 줄 0".to_owned(), format!("{at}: 열린 링크는 빈 함도 보인다"));
        *rows.borrow_mut() = vec![
            json!({"id": 1, "vals": ["홍길동", "참석", "조금 늦어요"], "received_at": "2026-12-14T15:40:00+09:00"}),
            json!({"id": 2, "vals": ["이두리", "불참", "<b>굵게</b> [[노트]] <img src=x onerror=alert(1)> https://x.example"], "received_at": "2026-12-14T15:41:00+09:00"}),
            json!({"id": 3, "vals": ["박셋", "참석", "password = hunter2"], "received_at": "2026-12-14T15:42:00+09:00"}),
        ];
        link.borrow_mut()["received"] = json!(3);
        p.eval("document.dispatchEvent(new Event('engram:reloaded'))");
        p.wait_for("document.querySelectorAll('.ibx tbody tr').length === 3");
        a.eq(p.text(".ibx .ihead b"), "받은 줄 3".to_owned(), format!("{at}: 받은 줄 수"));
        if touch {
            // 체크 상자는 18px 이지만 눌리는 자리는 표 안쪽으로 44px 이다(왼쪽은 표 끝이라 오른쪽으로 민다)
            let hit = p.eval(
                "[...document.querySelectorAll('.ibx .ck input')].every(x => { x.scrollIntoView({block: 'center'}); const r = x.getBoundingClientRect(), cx = r.left + 9, cy = r.top + 9; \
                 return [[r.left - 7, cy], [r.left + 35, cy], [cx, cy - 21], [cx, cy + 21]].every(([px, py]) => document.elementFromPoint(px, py) === x); })",
            );
            a.eq(hit, json!(true), format!("{at}: 받은 줄 체크 상자의 눌리는 자리 44px"));
            p.eval("scrollTo(0, 0)");
        }
        a.eq(p.text(".ibx .ihead .m"), "받는 링크 | 12/21 15:30까지 | 3줄 받음 | 열림".to_owned(), format!("{at}: 기한·받은 줄 수·열림"));
        a.eq(
            p.eval("[...document.querySelectorAll('.ibx thead th:not(.ck)')].map(x => x.textContent)"),
            json!(["이름", "참석", "한마디"]),
            format!("{at}: 머리 줄은 칸 이름"),
        );
        p.eval("document.querySelector('.ibx').scrollIntoView({block: 'center'})");
        let look = p.eval(INBOX_LOOK);
        for k in ["wide", "inside", "reach", "seen", "raw"] {
            a.eq(look[k].clone(), json!(true), format!("{at}: 받은 줄 함 {k}"));
        }
        if touch {
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 단추 44px 이상 {}", look["low"]));
        }
        a.eq(p.eval("document.querySelector('.ibx .idrop').disabled"), json!(true), format!("{at}: 고르기 전에는 버리기가 안 눌린다"));
        shot(&mut p, &format!("form-{at}-inbox"));

        // ── 고른 줄 넣기 → 화면을 다시 읽고 결과를 알린다
        tap(&mut p, ".ibx tr[data-row=\"1\"] input");
        a.eq(p.text(".ibx .iput"), "선택한 1줄 표에 넣기".to_owned(), format!("{at}: 고르면 단추 이름이 바뀐다"));
        tap(&mut p, ".ibx .iput");
        p.wait_for("document.querySelectorAll('.ibx tbody tr').length === 2 && /1줄을 표에 넣었어요/.test(document.querySelector('.ibx .said').textContent)");
        a.eq(
            sent.borrow()[1].clone(),
            json!({"op": "accept", "link": 5, "version": version, "rows": [1]}),
            format!("{at}: 고른 줄과 판 번호를 보낸다"),
        );

        // ── 모두 넣기: 비밀값이 든 줄은 남고 이유가 보인다
        a.eq(p.text(".ibx .iput"), "모두 표에 넣기".to_owned(), format!("{at}: 고른 줄이 없으면 모두"));
        tap(&mut p, ".ibx .iput");
        p.wait_for("document.querySelectorAll('.ibx tbody tr').length === 1 && /넣지 않았어요/.test(document.querySelector('.ibx .said').textContent)");
        a.eq(sent.borrow()[2].clone(), json!({"op": "accept", "link": 5, "version": version}), format!("{at}: 모두는 줄 번호 없이"));
        a.eq(p.count(".ibx tr.held[data-row=\"3\"]"), 1, format!("{at}: 남은 줄에 표시"));
        p.eval("document.querySelector('.ibx').scrollIntoView({block: 'center'})");
        shot(&mut p, &format!("form-{at}-held"));

        // ── 버리기는 두 번 눌러야 한다
        tap(&mut p, ".ibx .iall");
        a.eq(p.text(".ibx .idrop"), "선택한 1줄 버리기".to_owned(), format!("{at}: 모두 선택"));
        tap(&mut p, ".ibx .idrop");
        a.eq(p.text(".ibx .idrop"), "한 번 더 누르면 1줄을 버려요".to_owned(), format!("{at}: 한 번 누르면 묻는다"));
        a.eq(sent.borrow().len(), 3, format!("{at}: 묻는 동안은 안 보낸다"));
        tap(&mut p, ".ibx .idrop");
        p.wait_for("document.querySelectorAll('.ibx tbody tr').length === 0 && /1줄을 버렸어요/.test(document.querySelector('.ibx .said').textContent)");
        a.eq(sent.borrow()[3].clone(), json!({"op": "discard", "link": 5, "rows": [3]}), format!("{at}: 버릴 줄"));

        // ── 마감: 더 받지 않는 링크의 빈 함은 사라지고 한 줄로 알린다
        tap(&mut p, ".ibx .iclose");
        a.eq(p.text(".ibx .iclose"), "한 번 더 누르면 마감해요".to_owned(), format!("{at}: 마감도 묻는다"));
        tap(&mut p, ".ibx .iclose");
        p.wait_for("!document.querySelector('.ibx') && /마감했어요/.test(document.querySelector('.inbox .said')?.textContent || '')");
        a.eq(sent.borrow()[4].clone(), json!({"op": "close", "id": 5}), format!("{at}: 마감"));
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 받는 링크와 받은 줄 함"));
    }
}

/// 받은 줄 CSV 내려받기(2026-12-15). 받은 줄 함의 「CSV 내려받기」는 노트 표의 줄과 받은 줄을 파일 하나로 내고, 줄을 고르면 그 줄만 낸다.
/// 파일은 UTF-8 BOM 으로 시작하고, = + - @ 로 시작하는 칸은(앞에 빈칸이 있어도) ' 를 붙여 수식으로 돌지 않는다(숫자는 그대로). 공유 칸 목록의 받는 링크 줄에서도 받는다.
/// 실제 화면의 정책(CSP) 아래에서 Chrome 이 받은 파일을 읽어 본다. 폭 390(폰)과 1280 에서 가로로 넘치지 않고 단추가 화면 안에 있다.
#[test]
fn received_rows_download_as_csv() {
    let body = "모임 안내\n\n| 이름 | 참석 | 한마디 |\n| --- | --- | --- |\n| 김하나 | 참석 | 케이크 |";
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body}));
    let item = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_share.rs");
    let mut b = common::browser();
    const POLICY: &str =
        "default-src 'self'; script-src 'self'; style-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
    const HEAD: &str = "\u{feff}\"이름\",\"참석\",\"한마디\",\"표에 넣음\"\r\n";
    const TWO: &str = "\"'@이두리\",\"불참\",\"쉼표, \"\"따옴표\"\"\n둘째 줄\",\"아니오\"\r\n";
    let all = format!(
        "{HEAD}\"김하나\",\"참석\",\"케이크\",\"예\"\r\n\"홍길동\",\"참석\",\"'=1+1\",\"아니오\"\r\n{TWO}\"' =1+1\",\"-5\",\"'+82 10\",\"아니오\"\r\n"
    );
    for (view, at, touch) in [(View::new(390, 844).phone(), "390", true), (View::new(1280, 800), "1280", false)] {
        let dir = b.dir().join(format!("csv-{at}"));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("회고 받은 줄.csv");
        let link = json!({"id": 5, "item_id": 42, "kind": "form", "created_at": "2026-12-14T15:30:00+09:00",
            "expires_at": "2026-12-21T15:30:00+09:00", "expired": false, "closed_at": null, "images": 0, "received": 3, "max_rows": 200, "pending": 3,
            "url": "https://share.example:8443/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde",
            "fields": [{"name": "이름", "format": "text"}, {"name": "참석", "format": "text"}, {"name": "한마디", "format": "longtext"}],
            "rows": [
                {"id": 1, "vals": ["홍길동", "참석", "=1+1"], "received_at": "2026-12-14T15:40:00+09:00"},
                {"id": 2, "vals": ["@이두리", "불참", "쉼표, \"따옴표\"\n둘째 줄"], "received_at": "2026-12-14T15:41:00+09:00"},
                {"id": 3, "vals": [" =1+1", "-5", "+82 10"], "received_at": "2026-12-14T15:42:00+09:00"}]});
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&item, POLICY),
            "/share/act" if r.method == "POST" => {
                let got = r.json();
                sent.borrow_mut().push(got["op"].clone());
                match got["op"].as_str().unwrap_or("") {
                    "rows" | "list" => Answer::json(200, &json!({"ok": true, "list": [link], "public": true})),
                    "types" => Answer::json(200, &json!({"ok": true, "list": []})),
                    _ => Answer::json(400, &json!({"error": "bad_request"})),
                }
            }
            _ => Answer::Abort,
        });
        p.call("Page.setDownloadBehavior", json!({"behavior": "allow", "downloadPath": dir.to_str().unwrap()}));
        // 화면이 붙인 파일 이름(a.download)을 따로 적어 둔다. Chrome 159(리눅스)는 시험의 가짜 https 주소(가로채 답하는 곳)에서
        // 받은 blob 파일 이름을 무시하고 `download` 로 저장한다(진짜 http 주소에서는 이름을 지킨다, 12/30 확인). 맥 Chrome 은 이름을 지킨다
        p.init_script(
            "(() => { const c = HTMLAnchorElement.prototype.click; HTMLAnchorElement.prototype.click = function () { \
             if (this.download) (window.__named ||= []).push(this.download); return c.call(this); }; })()",
        );
        p.goto("https://engram.test/item/42");
        p.wait_for("document.querySelectorAll('.ibx tbody tr').length === 3");
        let mut a = Asserts::default();
        // 받은 파일을 읽고 지운다(같은 이름으로 다시 받게). Chrome 은 받는 동안 내용을 `.crdownload` 에 쓰고 제 이름으로는 빈 파일을
        // 먼저 만들어 두었다가 다 받으면 덮어쓴다. 파일이 있는 것만 보면 그 빈 파일을 읽을 수 있어 `.crdownload` 가 없어질 때까지 기다린다
        // 이름은 화면이 붙인 이름으로 보고(위), 파일은 제 이름이나 Chrome 이 이름을 버린 `download` 가운데 있는 것을 읽는다
        let plain = dir.join("download");
        let take = |p: &mut Page<'_>| {
            p.until("CSV 파일", |p| {
                p.idle(20);
                (file.exists() || plain.exists())
                    && !std::fs::read_dir(&dir).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".crdownload"))
            });
            let at = if file.exists() { &file } else { &plain };
            let got = std::fs::read_to_string(at).unwrap();
            std::fs::remove_file(at).unwrap();
            let named = p.eval("window.__named?.at(-1) ?? null");
            assert_eq!(named, json!("회고 받은 줄.csv"), "화면이 붙인 파일 이름");
            got
        };
        let tap = |p: &mut Page<'_>, sel: &str| {
            p.eval(&format!("document.querySelector('{sel}').scrollIntoView({{block: 'center'}})"));
            p.click(sel);
        };

        // ── 함의 단추: 고른 줄이 없으면 노트 표의 줄 + 받은 줄 전부
        a.eq(p.text(".ibx .icsv"), "CSV 내려받기".to_owned(), format!("{at}: 단추 이름"));
        p.eval("document.querySelector('.ibx').scrollIntoView({block: 'center'})");
        let look = p.eval(INBOX_LOOK);
        a.eq(json!([look["wide"], look["inside"], look["reach"]]), json!([true, true, true]), format!("{at}: 받은 줄 함과 단추가 화면 안"));
        a.eq(p.eval("document.documentElement.scrollWidth - innerWidth"), json!(0), format!("{at}: 가로 넘침 0"));
        if touch {
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 단추 44px 이상 {}", look["low"]));
        }
        shot(&mut p, &format!("csv-{at}-inbox"));
        tap(&mut p, ".ibx .icsv");
        a.eq(take(&mut p), all.clone(), format!("{at}: 노트 표의 줄과 받은 줄 전부, BOM, 수식 막기"));
        a.eq(p.text(".ibx .said"), "4줄을 CSV 파일로 내려받았어요.".to_owned(), format!("{at}: 받은 줄 수를 알린다"));

        // ── 줄을 고르면 그 줄만
        tap(&mut p, ".ibx tr[data-row=\"2\"] input");
        a.eq(p.text(".ibx .icsv"), "선택한 1줄 CSV 내려받기".to_owned(), format!("{at}: 고르면 단추 이름이 바뀐다"));
        a.eq(p.eval("document.documentElement.scrollWidth - innerWidth"), json!(0), format!("{at}: 긴 단추 이름에도 가로 넘침 0"));
        tap(&mut p, ".ibx .icsv");
        a.eq(take(&mut p), format!("{HEAD}{TWO}"), format!("{at}: 고른 줄만"));
        a.eq(p.count(".ibx tbody tr"), 3, format!("{at}: 내려받아도 받은 줄은 함에 그대로"));

        // ── 공유 칸 목록의 받는 링크 줄에서도 받는다(함이 사라진 끝난 링크에서 쓰는 길)
        p.eval("scrollTo(0, 0)");
        p.click("details.dmenu summary");
        p.wait_shown("details.dmenu button.shr");
        p.click("details.dmenu button.shr");
        p.wait_shown(".panel.share .slist button.scsv");
        let look = p.eval(LOOK);
        a.eq(json!([look["wide"], look["inside"]]), json!([true, true]), format!("{at}: 공유 칸이 화면 안"));
        a.eq(p.eval("document.documentElement.scrollWidth - innerWidth"), json!(0), format!("{at}: 공유 칸 가로 넘침 0"));
        if touch {
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 공유 칸 단추 44px 이상 {}", look["low"]));
        }
        shot(&mut p, &format!("csv-{at}-panel"));
        tap(&mut p, ".panel.share .slist button.scsv");
        a.eq(take(&mut p), all.clone(), format!("{at}: 목록 단추도 같은 파일"));
        a.eq(p.text(".panel.share .said"), "4줄을 CSV 파일로 내려받았어요.".to_owned(), format!("{at}: 목록에서도 알린다"));
        a.ok(
            sent.borrow().iter().all(|op| op == "rows" || op == "list" || op == "types"),
            format!("{at}: 읽기만 한다 {:?}", sent.borrow()),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 받은 줄 CSV 내려받기"));
    }
}

/// 바깥에서 여는 주소(share_public_url)가 설정에 없으면 받은 사람이 열 수 없는 링크라 만들지 않는다.
/// 칸을 열면 「링크 만들기」가 눌리지 않고 왜 그런지 한 줄로 알린다.
#[test]
fn notes_share_panel_waits_for_the_public_address() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": "본문"}));
    let item = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_share.rs");
    let mut b = common::browser();
    let made = RefCell::new(0);
    let mut p = b.page(View::new(360, 760).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&item, ""),
        "/share/act" if r.method == "POST" => {
            if r.json()["op"] == "make" {
                *made.borrow_mut() += 1;
            }
            Answer::json(200, &json!({"ok": true, "list": [], "public": false}))
        }
        _ => Answer::Abort,
    });
    p.goto("https://engram.test/item/42");
    p.wait_shown("details.dmenu summary");
    p.click("details.dmenu summary");
    p.wait_shown("details.dmenu button.shr");
    p.click("details.dmenu button.shr");
    p.wait_for("document.querySelector('.panel.share button.smake').disabled === true");
    let mut a = Asserts::default();
    a.ok(p.text(".panel.share .said").contains("주소가 아직 설정되지 않아 링크를 만들 수 없어요"), "왜 못 만드는지 알린다");
    p.click(".panel.share button.smake");
    p.idle(200);
    a.eq(*made.borrow(), 0, "만들기 요청을 보내지 않는다");
    a.eq(p.visible(".panel.share .sgot"), false, "링크 칸은 숨긴 채");
    shot(&mut p, "share-360-nopublic");
    a.check(&mut c, "바깥 주소 없음");
}

/// 「링크 만들기」의 답을 못 받으면(폰이 tailnet 에서 끊김) 단추가 다시 눌리고 왜 그런지 알린다. 다시 누르면 같은 열쇠로 보내
/// 화면 서버가 링크를 하나만 만든다(`edits::share_act` 의 `made_once`). 만든 뒤 다시 누르면 새 링크라 새 열쇠다.
#[test]
fn share_make_sent_again_keeps_its_key() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": "본문"}));
    let item = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_share.rs");
    let mut b = common::browser();
    let keys: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let mut p = b.page(View::new(360, 760).phone(), |r: &Req| match r.pathname() {
        "/item/42" => Answer::html(&item, ""),
        "/share/act" if r.method == "POST" => {
            let got = r.json();
            if got["op"] != "make" {
                return Answer::json(200, &json!({"ok": true, "list": [], "public": true}));
            }
            keys.borrow_mut().push(keyed(&got).1);
            // 첫 누름은 답이 끊긴다
            if keys.borrow().len() == 1 {
                return Answer::Abort;
            }
            let n = keys.borrow().len();
            Answer::json(200, &json!({"ok": true, "id": n, "path": "/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde", "url": "https://share.example:8443/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde", "expires_at": null}))
        }
        _ => Answer::Abort,
    });
    p.goto("https://engram.test/item/42");
    p.wait_shown("details.dmenu summary");
    p.click("details.dmenu summary");
    p.wait_shown("details.dmenu button.shr");
    p.click("details.dmenu button.shr");
    p.wait_shown(".panel.share button.smake");
    let mut a = Asserts::default();
    p.click(".panel.share button.smake");
    p.wait_for("document.querySelector('.panel.share button.smake').disabled === false && /연결할 수 없어요/.test(document.querySelector('.panel.share .said').textContent)");
    a.eq(p.visible(".panel.share .sgot"), false, "답을 못 받으면 링크 칸은 숨긴 채");
    p.click(".panel.share button.smake");
    p.wait_shown(".panel.share .sgot input");
    p.wait_for("document.querySelector('.panel.share button.smake').disabled === false");
    p.eval("document.querySelector('.panel.share .said').textContent = ''");
    p.click(".panel.share button.smake");
    p.wait_for("document.querySelector('.panel.share button.smake').disabled === false && document.querySelector('.panel.share .said').textContent.startsWith('링크를 만들었어요')");
    let keys = keys.borrow().clone();
    a.ok(keys.len() == 3 && keys.iter().all(|k| !k.is_empty()), format!("만들 때마다 열쇠를 싣는다 {keys:?}"));
    a.ok(keys.len() == 3 && keys[0] == keys[1], format!("답을 못 받고 다시 누르면 같은 열쇠 {keys:?}"));
    a.ok(keys.len() == 3 && keys[1] != keys[2], format!("만든 뒤 다시 누르면 새 열쇠 {keys:?}"));
    a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), "스크립트 오류 없음");
    a.check(&mut c, "다시 누른 링크 만들기");
}

/// 틀로 받기(2026-12-15). 받는 링크의 「받을 곳」을 틀로 고르면 칸 줄 대신 그 틀로 받을 질문이 보이고, 만들 때 칸 대신 틀 이름을 보낸다.
/// 받은 줄 함의 단추는 「항목으로 넣기」이고 판 번호를 보내지 않는다. 틀에 안 맞아 남은 줄은 표시한다. 폭 390(폰)과 1280 에서 잰다.
#[test]
fn form_link_for_a_type_makes_items() {
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": "안내"}));
    let item = Web::start(board().set("/item?id=42", note).set("/links?id=42", no_links())).body("/item/42");
    let mut c = Checks::new("browser_share.rs");
    let mut b = common::browser();
    for (view, at, touch) in [(View::new(390, 844).phone(), "390", true), (View::new(1280, 800), "1280", false)] {
        let sent: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let link: RefCell<Value> = RefCell::new(Value::Null);
        let rows: RefCell<Vec<Value>> = RefCell::new(vec![
            json!({"id": 1, "vals": ["코스모스", "칼 세이건", "719"], "received_at": "2026-12-15T10:00:00+09:00"}),
            json!({"id": 2, "vals": ["주소가 아주 긴 책 https://example.com/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "아무개", ""], "received_at": "2026-12-15T10:01:00+09:00"}),
        ]);
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/item/42" => Answer::html(&item, ""),
            "/share/act" if r.method == "POST" => {
                let got = r.json();
                if !["rows", "list", "types"].contains(&got["op"].as_str().unwrap_or("")) {
                    sent.borrow_mut().push(got.clone());
                }
                match got["op"].as_str().unwrap_or("") {
                    "types" => Answer::json(200, &json!({"ok": true, "list": [{"name": "독서", "fields": ["저자", "쪽수"]}, {"name": "이름이 아주 긴 틀 하나 둘 셋 넷 다섯 여섯 일곱 여덟 아홉 열", "fields": []}]})),
                    "form" => {
                        *link.borrow_mut() = json!({"id": 5, "item_id": 42, "kind": "form", "type": got["type"], "created_at": "2026-12-14T15:30:00+09:00",
                            "expires_at": "2026-12-21T15:30:00+09:00", "expired": false, "closed_at": null, "images": 0,
                            "fields": [{"name": "제목", "format": "text"}, {"name": "저자", "format": "text"}, {"name": "쪽수", "format": "number"}], "received": 2, "max_rows": 200});
                        Answer::json(200, &json!({"ok": true, "id": 5, "path": "/s/x", "url": "https://share.example:8443/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde", "expires_at": "2026-12-21T15:30:00+09:00"}))
                    }
                    "rows" | "list" => {
                        let mut l = link.borrow().clone();
                        if l.is_null() {
                            return Answer::json(200, &json!({"ok": true, "list": [], "public": true}));
                        }
                        l["rows"] = json!(rows.borrow().clone());
                        Answer::json(200, &json!({"ok": true, "list": [l], "public": true}))
                    }
                    // 1번 줄은 항목이 되고 2번 줄은 틀에 안 맞아 남는다
                    "accept" => {
                        rows.borrow_mut().retain(|r| r["id"] != 1);
                        Answer::json(200, &json!({"ok": true, "accepted": 1, "held": [], "failed": [2]}))
                    }
                    _ => Answer::json(400, &json!({"error": "bad_request"})),
                }
            }
            _ => Answer::Abort,
        });
        p.call("Emulation.setTimezoneOverride", json!({"timezoneId": "Asia/Seoul"}));
        p.goto("https://engram.test/item/42");
        p.wait_shown("details.dmenu summary");
        let mut a = Asserts::default();
        let pick = |p: &mut Page<'_>, sel: &str, v: &str| {
            p.eval(&format!("(() => {{ const x = document.querySelector('{sel}'); x.value = '{v}'; x.dispatchEvent(new Event('change', {{bubbles: true}})); }})()"));
        };
        let tap = |p: &mut Page<'_>, sel: &str| {
            p.eval(&format!("document.querySelector('{sel}').scrollIntoView({{block: 'center'}})"));
            p.click(sel);
        };
        p.click("details.dmenu summary");
        p.wait_shown("details.dmenu button.shr");
        p.click("details.dmenu button.shr");
        p.wait_shown(".panel.share button.smake");
        pick(&mut p, ".panel.share select[name=kind]", "form");
        p.wait_for("document.querySelectorAll('.panel.share select[name=stype] option').length === 3");
        a.eq(p.visible(".panel.share .sflds"), true, format!("{at}: 처음은 이 노트의 표(칸 줄이 보인다)"));
        // 긴 이름의 틀을 골라도 넘치지 않는다
        pick(&mut p, ".panel.share select[name=stype]", "이름이 아주 긴 틀 하나 둘 셋 넷 다섯 여섯 일곱 여덟 아홉 열");
        let look = p.eval(LOOK);
        a.eq(json!([look["wide"], look["inside"]]), json!([true, true]), format!("{at}: 긴 틀 이름에도 넘치지 않는다"));
        pick(&mut p, ".panel.share select[name=stype]", "독서");
        a.eq(
            json!([p.visible(".panel.share .sflds"), p.visible(".panel.share .sfadd")]),
            json!([false, false]),
            format!("{at}: 틀을 고르면 칸 줄이 숨는다"),
        );
        a.ok(
            p.text(".panel.share .stq").starts_with("질문: 제목, 저자, 쪽수."),
            format!("{at}: 받을 질문: {}", p.text(".panel.share .stq")),
        );
        let look = p.eval(LOOK);
        a.eq(json!([look["wide"], look["inside"]]), json!([true, true]), format!("{at}: 공유 칸이 화면 안"));
        if touch {
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 누르는 곳 44px 이상 {}", look["low"]));
        }
        shot(&mut p, &format!("sharetype-{at}-pick"));
        tap(&mut p, ".panel.share button.smake");
        p.wait_shown(".ibx");
        a.ok(p.text(".panel.share .slist li b").starts_with("받는 링크 | 양식 독서 | "), format!("{at}: 목록에 틀 이름"));
        a.eq(
            p.text(".ibx .ihead .m"),
            "받는 링크 | 양식 독서 | 12/21 15:30까지 | 2줄 받음 | 열림".to_owned(),
            format!("{at}: 함의 머리 줄"),
        );
        a.eq(p.text(".ibx .iput"), "모두 항목으로 넣기".to_owned(), format!("{at}: 단추 이름"));
        tap(&mut p, ".ibx tr[data-row=\"1\"] input");
        a.eq(p.text(".ibx .iput"), "선택한 1줄 항목으로 넣기".to_owned(), format!("{at}: 고르면 단추 이름이 바뀐다"));
        tap(&mut p, ".ibx tr[data-row=\"1\"] input");
        tap(&mut p, ".ibx .iput");
        p.wait_for("document.querySelectorAll('.ibx tbody tr').length === 1 && /항목으로 넣었어요/.test(document.querySelector('.ibx .said').textContent)");
        a.eq(
            p.text(".ibx .said"),
            "1줄을 '독서' 항목으로 넣었어요. 1줄은 양식의 칸에 맞지 않아 넣지 못했어요. 값을 확인한 뒤 버려 주세요.".to_owned(),
            format!("{at}: 넣은 줄과 남은 줄"),
        );
        a.eq(p.count(".ibx tr.held[data-row=\"2\"]"), 1, format!("{at}: 남은 줄에 표시"));
        p.eval("document.querySelector('.ibx').scrollIntoView({block: 'center'})");
        let look = p.eval(INBOX_LOOK);
        a.eq(json!([look["wide"], look["inside"], look["reach"]]), json!([true, true, true]), format!("{at}: 받은 줄 함이 화면 안"));
        if touch {
            a.ok(look["low"].as_i64().unwrap_or(0) >= 44, format!("{at}: 함의 단추 44px 이상 {}", look["low"]));
        }
        shot(&mut p, &format!("sharetype-{at}-inbox"));
        a.eq(
            json!(sent.borrow().iter().map(|s| keyed(s).0).collect::<Vec<_>>()),
            json!([{"op": "form", "item": 42, "days": 7, "type": "독서"}, {"op": "accept", "link": 5}]),
            format!("{at}: 칸 대신 틀 이름을 보내고, 넣을 때 판 번호는 보내지 않는다"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 틀로 받는 링크"));
    }
}

/// 받은 줄 알림(2026-12-15). 오늘 화면 맨 위의 글 한 줄은 폭 390(폰)과 1280 에서 가로로 넘치지 않고(긴 노트 이름은 줄을 바꾼다),
/// 누르면 그 노트로 가서 받은 줄 함이 그려진 뒤 화면 안에 온다.
#[test]
fn today_line_goes_to_the_received_rows() {
    let long =
        "이름이 아주 긴 노트 ".repeat(12) + "https://example.com/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let shares = json!([
        {"id": 5, "item_id": 42, "kind": "form", "title": long, "pending": 2},
        {"id": 6, "item_id": 43, "kind": "read", "title": "의견만", "pending": 1},
    ]);
    let body = "안내\n\n".to_owned() + &"긴 본문 한 줄\n\n".repeat(60);
    let note = with(&said(), json!({"project_id": null, "body_parts": 1, "body_part": 1, "body": body}));
    let w = Web::start(board().set("/shares", shares).set("/item?id=42", note).set("/links?id=42", no_links()));
    let (home, item) = (w.body("/"), w.body("/item/42"));
    let mut c = Checks::new("browser_share.rs");
    let mut b = common::browser();
    for (view, at, touch) in [(View::new(390, 844).phone(), "390", true), (View::new(1280, 800), "1280", false)] {
        let mut p = b.page(view, |r: &Req| match r.pathname() {
            "/" => Answer::html(&home, ""),
            "/item/42" => Answer::html(&item, ""),
            "/share/act" if r.method == "POST" => match r.json()["op"].as_str().unwrap_or("") {
                "rows" => Answer::json(200, &json!({"ok": true, "public": true, "list": [{"id": 5, "item_id": 42, "kind": "form",
                    "created_at": "2026-12-14T15:30:00+09:00", "expires_at": null, "expired": false, "closed_at": null,
                    "fields": [{"name": "이름", "format": "text"}], "received": 2, "max_rows": 200,
                    "rows": [{"id": 1, "vals": ["김하나"], "received_at": "2026-12-15T10:00:00+09:00"}, {"id": 2, "vals": ["이두리"], "received_at": "2026-12-15T10:01:00+09:00"}]}]})),
                _ => Answer::json(200, &json!({"ok": true, "list": [], "public": true})),
            },
            _ => Answer::Abort,
        });
        p.call("Emulation.setTimezoneOverride", json!({"timezoneId": "Asia/Seoul"}));
        p.goto("https://engram.test/");
        p.wait_shown(".fold.attn a.got");
        let mut a = Asserts::default();
        let look = p.eval(r#"(() => { const ls = [...document.querySelectorAll('.fold.attn a.got')], rs = ls.map(x => x.getBoundingClientRect());
          return {over: document.documentElement.scrollWidth - innerWidth, inside: rs.every(r => r.left >= 0 && r.right <= innerWidth),
                  low: Math.min(...rs.map(r => Math.round(r.height))), text: ls.map(x => x.textContent.slice(0, 12)), href: ls.map(x => x.getAttribute('href')),
                  tiles: document.querySelectorAll('.tiles').length, pill: ls.every(x => getComputedStyle(x).backgroundColor !== 'rgba(0, 0, 0, 0)' && getComputedStyle(x).textDecorationLine === 'none'),
                  one: rs.every(r => r.height < 60), cut: (s => s.scrollWidth > s.clientWidth)(ls[0].querySelector('span')), top: rs[0].top < document.querySelector('.grid').getBoundingClientRect().top}; })()"#);
        a.eq(json!([look["over"], look["inside"]]), json!([0, true]), format!("{at}: 긴 노트 이름에도 가로로 넘치지 않는다"));
        a.eq(look["text"].clone(), json!(["받은 줄 2 | 이름이", "의견 1 | 의견만"]), format!("{at}: 노트마다 칩 하나"));
        a.eq(look["href"].clone(), json!(["/item/42#inbox", "/item/43#inbox"]), format!("{at}: 그 노트의 받은 줄로"));
        a.eq(json!([look["tiles"], look["top"]]), json!([0, true]), format!("{at}: 숫자 칸이 아니라 목록 위의 칩 줄"));
        a.eq(
            json!([look["pill"], look["one"], look["cut"]]),
            json!([true, true, true]),
            format!("{at}: 밑줄 글이 아니라 칩이고, 긴 이름은 한 줄에서 말줄임"),
        );
        if touch {
            a.ok(look["low"].as_i64().unwrap() >= 44, format!("{at}: 누르는 곳 44px 이상: {}", look["low"]));
        }
        shot(&mut p, &format!("gotchip-{at}"));
        p.eval("document.querySelector('.fold.attn a.got').scrollIntoView({block: 'center'})");
        p.click(".fold.attn a.got");
        p.wait_shown(".inbox .ibx");
        p.wait_for(
            "(() => { const r = document.querySelector('.inbox').getBoundingClientRect(); return r.top >= 0 && r.top < innerHeight; })()",
        );
        let there =
            p.eval("({path: location.pathname + location.hash, over: document.documentElement.scrollWidth - innerWidth, y: scrollY > 0})");
        a.eq(there, json!({"path": "/item/42#inbox", "over": 0, "y": true}), format!("{at}: 긴 글 아래의 받은 줄 함까지 내려간다"));
        shot(&mut p, &format!("gotchip-{at}-inbox"));
        a.check(&mut c, format!("받은 줄 알림 {at}"));
    }
}
