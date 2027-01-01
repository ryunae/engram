//! 회계를 따로 도는 서버로 옮긴 뒤(설정 `[registro]`)의 옛 화면: `/ledger` 와 그 아래는 새 주소의 같은 화면으로 보낸다.

mod common;

use common::Screen;
use common::board::*;
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::{Tmp, Value, http, json};
use std::sync::{Arc, Mutex};

struct Site {
    screen: Screen,
    asked: Arc<Mutex<Vec<String>>>,
    _fake: Fake,
    _tmp: Tmp,
}

fn site(registro: Value) -> Site {
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = asked.clone();
    let fake = Fake::start(move |r| {
        log.lock().unwrap().push(r.path.clone());
        Some(Reply::json(400, &json!({"error": "bad_request"})))
    });
    let raw = json!({"engram_url": fake.url(), "owner_actor": "user", "registro": registro});
    let Some(toml::Value::Table(raw)) = to_toml(&raw) else { unreachable!() };
    let tmp = Tmp::new("ledger_pages");
    let screen = Screen::start(&raw, Some("{}"), &tmp.join("stderr"), &[]);
    Site { screen, asked, _fake: fake, _tmp: tmp }
}

#[test]
fn ledger_pages_go_to_the_new_server() {
    let s = site(json!({"url": "http://127.0.0.1:8630", "page": "https://room.example:8630/"}));
    for local in [true, false] {
        let at = |path: &str| {
            let r = http::request(s.screen.port(local), "GET", path, None, &[]);
            (r.status, r.header("Location").unwrap_or("").to_owned())
        };
        for (path, to) in [
            ("/ledger", "/"),
            ("/ledger?month=2026-11", "/?month=2026-11"),
            ("/ledger/review", "/review"),
            ("/ledger/txn/42", "/txn/42"),
            ("/ledger/find?q=%EA%B9%80%EB%B0%A5&min=1000", "/find?q=%EA%B9%80%EB%B0%A5&min=1000"),
        ] {
            assert_eq!(at(path), (302, format!("https://room.example:8630{to}")), "{path}");
        }
        assert_eq!(at("/ledger/none").0, 404);
    }
    assert!(!s.asked.lock().unwrap().iter().any(|p| p.starts_with("/ledger")), "옮긴 뒤에는 이 API 의 장부를 읽지 않는다");
}

#[test]
fn ledger_without_a_page_address_says_so() {
    let s = site(json!({"url": "http://127.0.0.1:8630", "page": "http://room.example:8630"}));
    let r = http::request(s.screen.port(true), "GET", "/ledger", None, &[]);
    assert_eq!(r.status, 503);
    has(r.text(), "회계를 새 서버로 옮겼어요.");
}
