//! `screen-length` 을 가짜 서버에 돌린다. 폰 폭과 넓은 화면 두 벌로 재고 8 화면 넘는 화면을 폭별로 잡는지, 200 이 아닌 화면은 재지 않는지,
//! 화면 스크립트가 보낸 POST·`/seen`·BASE 밖 요청이 서버에 닿지 않는지(GET 만) 본다.

use std::process::Command;
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};

const SHORT: &str = "<!doctype html><meta name=viewport content='width=device-width'><p>짧음";
/// 화면 스크립트가 쓰기 요청을 보내는 화면. 모두 막혀야 한다
const WRITES: &str = "<!doctype html><meta name=viewport content='width=device-width'><p>대시보드<script>\
  fetch('/seen', {method: 'POST'}).catch(() => {}); fetch('/api/x', {method: 'POST', body: '{}'}).catch(() => {});\
  fetch('/seen').catch(() => {}); fetch('http://example.com/').catch(() => {});</script>";
/// 폰 화면 높이 844 의 약 10.7 배
const TALL: &str =
    "<!doctype html><meta name=viewport content='width=device-width'><style>body{margin:0}</style><div style='height:9000px'>긺</div>";
/// 넓은 화면(1440)에서만 9000px. 넓은 화면 높이 900 의 10 배
const WIDE_TALL: &str = "<!doctype html><meta name=viewport content='width=device-width'>\
  <style>body{margin:0}@media (min-width:1000px){div{height:9000px}}</style><div>넓을 때만 긺</div>";

#[test]
fn flags_long_screens_with_get_only() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let fake = Fake::start(move |r| {
        log.lock().unwrap().push(format!("{} {}", r.method, r.path));
        let html = |b: &str| Reply::bytes(200, "text/html; charset=utf-8", b.to_owned());
        Some(match r.path.as_str() {
            "/" => html(WRITES),
            "/notes" => html(TALL),
            "/ai" => html(WIDE_TALL),
            "/events" => Reply::bytes(500, "text/plain", "망가짐"),
            _ => html(SHORT),
        })
    });
    let o = Command::new(env!("CARGO_BIN_EXE_screen-length")).arg(fake.url()).output().unwrap();
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert_eq!(o.status.code(), Some(1), "넘는 화면이 있으면 1\n{stdout}\n{}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["over"], serde_json::json!(["/notes 390 10.7", "/notes 1440 10", "/ai 1440 10"]), "{stdout}");
    assert!(stdout.rfind("\"over\"") > stdout.rfind("\"path\""), "over 가 맨 끝: {stdout}");
    let views = v["views"].as_array().unwrap();
    let sizes: Vec<_> = views.iter().map(|w| (w["width"].as_u64().unwrap(), w["height"].as_u64().unwrap())).collect();
    assert_eq!(sizes, [(390, 844), (1440, 900)]);
    for w in views {
        let pages = w["pages"].as_array().unwrap();
        assert_eq!(pages.len(), 15);
        let events = pages.iter().find(|p| p["path"] == "/events").unwrap();
        assert_eq!(events["error"], "상태 500", "200 이 아니면 재지 않는다");
        assert!(pages.iter().find(|p| p["path"] == "/").unwrap()["screens"].as_f64().unwrap() <= 1.0);
    }
    let reqs = seen.lock().unwrap().clone();
    // 넘기는 쪽은 늘 GET 으로 묻는다. 화면의 POST 가 GET 으로 바뀌어 닿지도 않아야 한다
    assert!(
        reqs.iter().all(|r| r.starts_with("GET ") && !r.contains("/seen") && !r.contains("/api/x")),
        "GET 만, /seen·POST 없음: {reqs:?}"
    );
    assert!(reqs.contains(&"GET /?view=week".to_owned()), "{reqs:?}");
}
