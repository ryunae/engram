//! 인박스(옛 화면 `/inbox` 에서 옮김, 2026-12-29, `/tasks/inbox`): 프로젝트도 영역도 없는 할 일, 끝낸 일과 그만둔 일.
//! 줄의 끝내기, 그만두기, 다시 열기 뒤에는 이 화면으로 돌아온다. 할 일은 지어낸 것이다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

const PAGE: &str = "/tasks/inbox";

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn doc(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    r.json()
}

fn section(d: &Value, name: &str) -> Value {
    d["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["role"] == "section" && b["section"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("{name} 없음: {d}"))
}

fn ids(s: &Value) -> Vec<String> {
    s["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["rows"].as_array().unwrap().iter())
        .map(|r| r["id"].as_str().unwrap_or("").to_owned())
        .collect()
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

#[test]
fn inbox_lists_tasks_without_a_home() {
    let (api, seen) = fake_api(200);
    let s = site(&api.url(), "");
    let d = doc(s.served, PAGE);
    assert_eq!(d["title"], "인박스");
    // 인박스(남은 일): 할 일과 막힘을 날 차례로, 날짜 없는 것은 뒤
    let open = section(&d, "inbox-open");
    assert_eq!(ids(&open), ["202", "203", "221", "231"]);
    let rows = open["groups"][0]["rows"].as_array().unwrap();
    assert_eq!(rows[0]["href"], "/items/202", "줄은 항목 화면으로");
    let acts: Vec<&str> = rows[0]["actions"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert!(acts.contains(&"task_done"), "{acts:?}");
    assert!(rows[0]["actions"].as_array().unwrap().iter().all(|a| a["fields"]["back"] == PAGE), "동작 뒤에 인박스로: {open}");
    // 끝낸 일: 최근 것부터, 다시 열기, 보이지 않은 수
    let done = section(&d, "inbox-done");
    assert_eq!(ids(&done), ["111", "101"]);
    assert_eq!(done["more"], 21);
    assert_eq!(done["groups"][0]["rows"][0]["actions"][0]["name"], "task_reopen");
    let dropped = section(&d, "inbox-dropped");
    assert!(ids(&dropped).is_empty());
    // 옛 화면과 같은 API(이름 「(없음)」)를 읽는다
    assert!(seen.lock().unwrap().iter().any(|(p, _)| p == "/project?name=%28%EC%97%86%EC%9D%8C%29"), "{:?}", seen.lock().unwrap());
    // 할 일 다 보기 아래에 인박스 줄, 옛 목록에서는 빠졌다
    let tasks = doc(s.served, "/tasks");
    let links = tasks["blocks"].as_array().unwrap().iter().find(|b| b["role"] == "tasks-links").cloned().unwrap();
    assert_eq!(links["links"], json!([{"text": "인박스", "href": "/tasks/inbox"}]));
    let html = get(s.served, "/old").text();
    assert!(html.contains("8769/people\"") && !html.contains("8769/inbox\""), "인박스는 옛 목록에서 빠졌다");
    // HTML 과 .md
    let html = get(s.served, PAGE).text();
    assert!(html.contains("<title>인박스"), "{html}");
    assert!(html.contains("data-role=\"capture\""), "아래 입력 칸으로 새 할 일을 넣는다: {html}");
    let md = get(s.served, "/tasks/inbox.md").text();
    assert!(md.contains("## 인박스") && md.contains("서류 챙기기"), "{md}");
}

#[test]
fn actions_on_inbox_rows_come_back_to_the_inbox() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let r = request(s.served, "POST", "/tasks/202/done", Some(b"v=2&back=%2Ftasks%2Finbox"), &form);
    assert_eq!(location(&r), "/tasks/inbox?did=done&item=202&change=202-3");
    let html = get(s.served, "/tasks/inbox?did=done&item=202&change=202-3").text();
    assert!(html.contains("data-code=\"done\""), "{html}");
    let r = request(s.served, "POST", "/tasks/101/reopen", Some(b"v=2&back=%2Ftasks%2Finbox"), &form);
    assert_eq!(location(&r), "/tasks/inbox?did=reopened&item=101");
    assert_eq!(calls.lock().unwrap().iter().filter(|c| c.0 == "PUT" && c.1 == "/item").count(), 2);
    // 옛 주소는 이 화면으로
    let r = request(s.local, "GET", "/inbox", None, &[]);
    assert_eq!((r.status, r.header("Location")), (303, Some(PAGE)));
}
