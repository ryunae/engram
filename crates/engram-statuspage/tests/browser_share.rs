//! 노트 공유 칸(2026-12-07). 노트 한 건의 「⋯」 메뉴 「공유」가 제목 줄 아래 공유 칸(공용 `.panel`)을 연다.
//! 기간을 골라 「링크 만들기」를 누르면 링크를 복사 줄(공용 `.copyrow`)에 한 번만 보이고, 아래 목록(공용 `.irows`)에
//! 그 링크가 붙는다. 줄마다 열어 본 횟수가 보이고 「링크 복사」(다시 복사), 「다시 내보내기」, 「끊기」가 있다. 「끊기」는 두 번 눌러야 끊는다. 폭 360·390·768·1180·1440 에서 가로로 넘치지 않고 누르는 곳은 44px 이상이다(폰·패드).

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

const LOOK: &str = r#"(() => {
  const p = document.querySelector('.panel.share'), r = p.getBoundingClientRect();
  const hits = [...p.querySelectorAll('button, select, input')].filter(x => x.getClientRects().length).map(x => Math.round(x.getBoundingClientRect().height));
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
                    "revoke" => {
                        links.borrow_mut().retain(|l| l["id"] != got["id"]);
                        Answer::json(200, &json!({"ok": true, "revoked": true}))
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
        let fit = p.eval("(() => { const li = document.querySelector('.panel.share .slist li').getBoundingClientRect(); return [...document.querySelectorAll('.panel.share .slist li button')].map(b => b.getBoundingClientRect()).every(r => r.left >= li.left && r.right <= li.right && r.right <= innerWidth && r.bottom <= li.bottom + 1); })()");
        a.eq(fit, json!(true), format!("{at}: 줄의 단추가 줄 밖으로 나가지 않는다"));
        a.eq(
            p.eval("[...document.querySelectorAll('.panel.share .slist li button')].map(b => b.textContent)"),
            json!(["링크 복사", "다시 내보내기", "끊기"]),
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

        p.click(".panel.share .slist button.scut");
        a.eq(p.text(".panel.share .slist button.scut"), "한 번 더 누르면 끊어요".to_owned(), format!("{at}: 한 번 누르면 묻는다"));
        p.click(".panel.share .slist button.scut");
        p.wait_for("document.querySelector('.panel.share .slist').hidden === true");
        a.ok(p.text(".panel.share .said").starts_with("끊었어요"), format!("{at}: 끊었다고 알린다"));
        p.click(".panel.share .px");
        a.eq(p.visible(".panel.share"), false, format!("{at}: 닫기"));
        let ops: Vec<Value> = sent.borrow().iter().map(|s| json!([s["op"], s["item"], s["days"], s["id"]])).collect();
        a.eq(
            json!(ops),
            json!([
                ["list", 42, null, null],
                ["make", 42, 7, null],
                ["list", 42, null, null],
                ["refresh", null, null, 1],
                ["list", 42, null, null],
                ["revoke", null, null, 1],
                ["list", 42, null, null]
            ]),
            format!("{at}: 보낸 동작"),
        );
        a.eq(json!(p.errors(&["Failed to load resource", "fetching the script"])), json!([]), format!("{at}: 스크립트 오류 없음"));
        a.check(&mut c, format!("{at}: 노트 공유 칸"));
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
