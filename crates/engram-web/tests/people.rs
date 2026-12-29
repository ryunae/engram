//! 사람과 장소(옛 화면 `/people` 와 사람 페이지 `/project/N` 에서 옮김, 2026-12-29): 목록(칩 사람, 장소, 최근에 이어진 것 먼저,
//! 보관 접기), 사람 화면(머리, 소속과 메모, 이어진 할 일, 일정, 노트), 만들기, 고치기(소속, 메모), 보관 바꾸기, 아래 입력 칸이
//! 그 사람에게 넣기. 지우기는 없다. 사람과 장소는 지어낸 것이다.

mod common;

use common::people::*;
use common::projects::{CLIENT, MAIN, MAIN_NAME};
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn get_json(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    r.json()
}

/// 칸 하나.
fn block(doc: &Value, role: &str) -> Value {
    doc["blocks"].as_array().unwrap().iter().find(|b| b["role"] == role).cloned().unwrap_or_else(|| panic!("{role} 칸 없음: {doc}"))
}

fn post(port: u16, path: &str, body: &str) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), &served_form())
}

fn location(r: &Resp) -> String {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap().to_owned()
}

fn sent(calls: &Calls, method: &str, path: &str) -> Vec<Value> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == method && p == path).map(|(_, _, _, b)| b.clone()).collect()
}

fn titles(rows: &Value) -> Vec<String> {
    rows.as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap().to_owned()).collect()
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

#[test]
fn list_shows_people_by_last_link() {
    let (api, _, _) = people_api();
    let s = site(&api.url(), "");
    let v = block(&get_json(s.served, "/people.json"), "people");
    assert_eq!(v["kind"], "person");
    assert_eq!(v["live"], 3);
    // 최근에 이어진 것이 위, 이은 적 없는 것은 맨 뒤. 줄: 소속, 열린 일, 마지막으로 이어진 날
    assert_eq!(titles(&v["rows"]), [PERSON_NAME, SECOND, NEVER]);
    assert_eq!(v["rows"][0]["meta"], json!([CLIENT, "열린 일 1", "12월 27일"]));
    assert_eq!(v["rows"][1]["meta"], json!([MAIN_NAME, "열린 일 1", "12월 20일"]));
    assert_eq!(v["rows"][2]["meta"], json!([]));
    assert_eq!(v["rows"][0]["href"], format!("/people/{PERSON}"));
    assert_eq!(v["rows"][0]["kind"], "person");
    // 보관: 접은 묶음, 다시 활성(주 단추 아님)
    assert_eq!(titles(&v["kept"]), [KEPT_NAME]);
    assert_eq!(v["kept"][0]["actions"][0]["name"], "who_stage");
    assert_eq!(v["kept"][0]["actions"][0]["fields"], json!({"to": "live", "back": "/people"}));
    assert_eq!(v["new"]["path"], "/people");
    assert_eq!(v["new"]["fields"]["subkind"], "person");
    assert!(v["new"]["fields"]["key"].as_str().is_some_and(|k| k.len() == 32));
    let chips: Vec<(&str, &str, bool)> = v["chips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["label"].as_str().unwrap(), c["href"].as_str().unwrap(), c["here"].as_bool().unwrap()))
        .collect();
    assert_eq!(chips, [("사람", "/people", true), ("장소", "/people?kind=place", false)]);

    // 장소 칩: 소속은 없다(사람만)
    let p = block(&get_json(s.served, "/people.json?kind=place"), "people");
    assert_eq!(titles(&p["rows"]), [PLACE_NAME]);
    assert_eq!(p["rows"][0]["meta"], json!(["12월 26일"]));
    assert_eq!(p["rows"][0]["kind"], "place");
    assert_eq!(p["new"]["fields"]["subkind"], "place");
    assert_eq!(get(s.served, "/people?kind=client").status, 404);

    // HTML: 머리, 칩, 만들기 줄, 보관 접기. 넓은 화면은 오른쪽에 맨 위 사람을 연다
    let html = get(s.served, "/people").text();
    assert!(html.contains("data-role=\"people-kinds\""), "{html}");
    assert!(html.contains("data-role=\"person-new\"") && html.contains("placeholder=\"새 사람 이름\""), "{html}");
    assert!(html.contains("data-role=\"people-kept\""), "{html}");
    assert!(html.contains("data-role=\"person\" data-id=\"5901\""), "오른쪽 칸: {html}");
    // 지우기는 없다
    assert!(!html.contains("/remove") && !html.contains("/delete"), "{html}");
    let html = get(s.served, "/people?kind=place").text();
    assert!(html.contains("placeholder=\"새 장소 이름\""), "{html}");
    let md = get(s.served, "/people.md").text();
    assert!(md.contains("## 사람 (3)\n\n") && md.contains("### 보관\n\n"), "{md}");
}

#[test]
fn person_page_shows_links_and_facts() {
    let (api, _, _) = people_api();
    let s = site(&api.url(), "");
    let v = block(&get_json(s.served, "/people/5901.json"), "person");
    assert_eq!(v["name"], PERSON_NAME);
    assert_eq!(v["kind"], "person");
    assert_eq!(v["version"], "3");
    assert_eq!(v["meta"], json!(["사람", "열린 일 1", "마지막 이어진 날 어제"]));
    // 소속은 그 프로젝트 화면으로. 활성은 적지 않는다
    assert_eq!(
        v["facts"],
        json!([
            {"label": "소속", "value": CLIENT, "href": "/projects/5811"},
            {"label": "메모", "value": MEMO, "href": null}
        ])
    );
    let secs: Vec<(String, Vec<String>)> = v["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["section"].as_str().unwrap().to_owned(), titles(&x["groups"][0]["rows"])))
        .collect();
    let want: Vec<(&str, Vec<&str>)> = vec![
        // 지난 일정은 없다
        ("person-tasks", vec!["1월 포스팅"]),
        ("person-events", vec!["월간 미팅"]),
        ("person-notes", vec!["통화 메모"]),
        ("person-said", vec!["언급한 노트"]),
    ];
    assert_eq!(
        secs,
        want.into_iter().map(|(a, b)| (a.to_owned(), b.into_iter().map(str::to_owned).collect::<Vec<_>>())).collect::<Vec<_>>()
    );
    // 할 일 줄은 끝내기와 그만두기, 뒤에 이 화면으로 온다
    let task = &v["sections"][0]["groups"][0]["rows"][0];
    assert_eq!(task["actions"][0]["fields"]["back"], "/people/5901");
    assert_eq!(titles(&v["done"]), ["12월 보고"]);
    // 고친 기록: 이 사람의 것과 이어진 항목의 것(프로젝트 화면과 같다)
    assert_eq!(titles(&v["changes"]), ["메모", "1월 포스팅", "만듦"]);
    assert_eq!(v["old"], "https://old.example:8769/project/5901");
    assert_eq!(v["edit"], Value::Null);

    let html = get(s.served, "/people/5901").text();
    assert!(html.contains("<h1>박서연</h1>"), "{html}");
    assert!(html.contains("data-role=\"person-cols\""), "두 줄기: {html}");
    assert!(html.contains("href=\"/people/5901?edit=1\""), "{html}");
    assert!(html.contains("href=\"/projects/5811\""), "소속 링크: {html}");
    // 아래 입력 칸은 이 사람에게 넣는다(프로젝트 칸은 없다)
    assert!(html.contains("<input type=\"hidden\" name=\"with\" value=\"5901\">"), "{html}");
    assert!(!html.contains("name=\"project\" value="), "{html}");
    assert!(html.contains("placeholder=\"이 사람과 이어진 할 일 적기\""), "{html}");
    // 넓은 화면 왼쪽 칸은 같은 목록(이 줄을 고름)
    assert!(html.contains("data-role=\"people\""), "{html}");
    let md = get(s.served, "/people/5901.md").text();
    assert!(md.starts_with("# 박서연 / 사람\n\n사람 | 열린 일 1 | 마지막 이어진 날 어제\n\n"), "{md}");
    assert!(md.contains("- 소속: [예시 거래처](/projects/5811)\n"), "{md}");

    // 장소: 일정이 할 일보다 위, 입력 칸 글이 장소
    let v = block(&get_json(s.served, "/people/5911.json"), "person");
    assert_eq!(v["kind"], "place");
    assert_eq!(v["meta"][0], "장소");
    let html = get(s.served, "/people/5911").text();
    let (ev, tk) = (html.find("data-section=\"person-events\"").unwrap(), html.find("data-section=\"person-tasks\"").unwrap());
    assert!(ev < tk, "장소는 일정 먼저: {html}");
    assert!(html.contains("placeholder=\"이 장소와 이어진 할 일 적기\""), "{html}");
    // 보관한 사람은 상태를 적는다
    let v = block(&get_json(s.served, "/people/5904.json"), "person");
    assert_eq!(v["facts"], json!([{"label": "상태", "value": "보관", "href": null}]));

    // 프로젝트 화면 주소로 온 사람은 사람 화면으로, 사람 화면 주소로 온 프로젝트는 프로젝트 화면으로
    let r = get(s.served, "/projects/5901");
    assert_eq!((r.status, r.header("Location")), (303, Some("/people/5901")));
    let r = get(s.served, "/people/5801");
    assert_eq!((r.status, r.header("Location")), (303, Some("/projects/5801")));
    assert_eq!(get(s.served, "/people/999").status, 404);
    assert_eq!(get(s.served, "/people/x").status, 404);
}

#[test]
fn new_person_goes_to_its_page_once() {
    let (api, _, calls) = people_api();
    let s = site(&api.url(), "");
    let body = "key=0123456789abcdef0123456789abcdef&subkind=person&text=%EC%83%88+%EC%82%AC%EB%9E%8C";
    assert_eq!(location(&post(s.served, "/people", body)), format!("/people/{MADE}?did=who_made"));
    // 같은 양식을 두 번 보내도 한 번만 만든다
    assert_eq!(location(&post(s.served, "/people", body)), format!("/people/{MADE}?did=who_made"));
    let made = sent(&calls, "POST", "/project");
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(
        made[0],
        json!({"actor": "user", "source_key": "web:0123456789abcdef0123456789abcdef", "name": "새 사람", "subkind": "person"})
    );
    // 겹친 이름과 빈 이름은 그 종류 목록으로 알린다
    let taken = format!("key=1123456789abcdef0123456789abcdef&subkind=person&text={}", enc(PERSON_NAME));
    assert_eq!(location(&post(s.served, "/people", &taken)), "/people?say=who_name_taken");
    assert_eq!(location(&post(s.served, "/people", "subkind=place&text=+")), "/people?kind=place&say=who_bad_name");
    assert_eq!(location(&post(s.served, "/people", "subkind=client&text=x")), "/people?say=who_bad");
    let html = get(s.served, "/people?say=who_name_taken").text();
    assert!(html.contains("data-code=\"who_name_taken\""), "{html}");
    // 봇은 쓰지 못한다(사람만)
    let bot = format!("Bearer {BOT_TOKEN}");
    for path in ["/people", "/people/5901", "/people/5901/stage"] {
        let r = request(
            s.local,
            "POST",
            path,
            Some(b"subkind=person&name=x&to=keep&v=3"),
            &[("Authorization", &bot), ("Accept", "application/json"), ("Content-Type", "application/x-www-form-urlencoded")],
        );
        assert_eq!(r.status, 403, "{path} {}", r.text());
    }
    // 만든 것, 겹친 이름
    assert_eq!(sent(&calls, "POST", "/project").len(), 2);
}

#[test]
fn edit_changes_org_and_memo_only() {
    let (api, _, calls) = people_api();
    let s = site(&api.url(), "");
    let v = block(&get_json(s.served, "/people/5901.json?edit=1"), "person");
    let e = &v["edit"];
    assert_eq!(e["action"]["path"], "/people/5901");
    assert_eq!(e["action"]["fields"]["v"], "3");
    assert_eq!(e["statuses"], json!(["활성", "보관"]));
    assert_eq!((e["org"].as_str(), e["memo"].as_str()), (Some("5811"), Some(MEMO)));
    // 소속 고르기: 진행 중인 거래처와 프로젝트(끝난 거래처, 인박스는 없다)
    let html = get(s.served, "/people/5901?edit=1").text();
    assert!(html.contains("data-role=\"person-edit\""), "{html}");
    assert!(html.contains("<option value=\"5811\" selected>예시 거래처</option>"), "{html}");
    assert!(html.contains(&format!("<option value=\"{MAIN}\">{MAIN_NAME}</option>")), "{html}");
    assert!(!html.contains(OLD_CLIENT) && !html.contains("(없음)"), "{html}");
    assert!(html.contains("<optgroup label=\"거래처\">") && html.contains("<option value=\"\">소속 없음</option>"), "{html}");

    // 소속을 프로젝트로, 메모 고치기. 다른 칸(별명)은 그대로 보낸다. 이름과 상태는 그대로라 보내지 않는다
    let form = format!("v=3&name={}&status=%ED%99%9C%EC%84%B1&org={MAIN}&memo=%EC%83%88+%EB%A9%94%EB%AA%A8", enc(PERSON_NAME));
    assert_eq!(location(&post(s.served, "/people/5901", &form)), "/people/5901?did=who_saved");
    let puts = sent(&calls, "PUT", "/item");
    assert_eq!(puts.len(), 1);
    assert_eq!(puts[0]["expected_version"], 3);
    assert_eq!(puts[0]["changes"], json!({"props": {"소속": MAIN, "메모": "새 메모", "별명": "서연"}}));
    // 같은 양식(옛 판)을 다시 보내면 첫째의 답(두 번 누름)
    assert_eq!(location(&post(s.served, "/people/5901", &form)), "/people/5901?did=who_saved");
    assert_eq!(sent(&calls, "PUT", "/item").len(), 1);

    // 소속 없음, 메모 비우기, 이름 바꾸기(판 4)
    let off = "v=4&name=%EB%B0%95%EC%84%9C%EC%97%B0+%EC%9B%90%EC%9E%A5&status=%ED%99%9C%EC%84%B1&org=&memo=";
    assert_eq!(location(&post(s.served, "/people/5901", off)), "/people/5901?did=who_saved");
    assert_eq!(sent(&calls, "PUT", "/item")[1]["changes"], json!({"title": "박서연 원장", "props": {"별명": "서연"}}));
    // 바뀐 것이 없으면, 옛 판이면, 소속이 자기거나 숫자가 아니거나 API 가 받지 않으면, 상태가 틀이 아니면 고치기를 다시 연다
    let same = off.replace("v=4", "v=5");
    assert_eq!(location(&post(s.served, "/people/5901", &same)), "/people/5901?edit=1&say=who_same");
    let stale = same.replace("v=5", "v=2");
    assert_eq!(location(&post(s.served, "/people/5901", &stale)), "/people/5901?edit=1&say=version_conflict");
    let me = same.replace("org=", "org=5901");
    assert_eq!(location(&post(s.served, "/people/5901", &me)), "/people/5901?edit=1&say=who_bad_org");
    let word = same.replace("org=", "org=abc");
    assert_eq!(location(&post(s.served, "/people/5901", &word)), "/people/5901?edit=1&say=who_bad_org");
    let gone = same.replace("org=", "org=4242");
    assert_eq!(location(&post(s.served, "/people/5901", &gone)), "/people/5901?edit=1&say=who_bad_org");
    let bad = same.replace("status=%ED%99%9C%EC%84%B1", "status=x");
    assert_eq!(location(&post(s.served, "/people/5901", &bad)), "/people/5901?edit=1&say=who_bad");
    let taken = same.replace("name=%EB%B0%95%EC%84%9C%EC%97%B0+%EC%9B%90%EC%9E%A5", &format!("name={}", enc(MAIN_NAME)));
    assert_eq!(location(&post(s.served, "/people/5901", &taken)), "/people/5901?edit=1&say=who_name_taken");
    let html = get(s.served, "/people/5901?edit=1&say=who_bad_org").text();
    assert!(html.contains("data-code=\"who_bad_org\""), "{html}");
    // 사람이 아닌 행은 고치지 않는다
    assert_eq!(location(&post(s.served, "/people/5801", &same)), "/people/5801?edit=1&say=who_gone");
}

#[test]
fn stage_keeps_and_resumes() {
    let (api, _, calls) = people_api();
    let s = site(&api.url(), "");
    // 보관한 사람을 다시 활성으로(틀의 상태 이름), 온 곳(장소 목록이면 그쪽)으로
    assert_eq!(location(&post(s.served, "/people/5904/stage", "to=live&back=%2Fpeople")), "/people?did=who_resumed");
    assert_eq!(sent(&calls, "PUT", "/item")[0], json!({"actor": "user", "id": KEPT, "expected_version": 1, "changes": {"status": "활성"}}));
    // 이미 보관이면 보내지 않는다. 돌아갈 곳은 정해 둔 것만
    assert_eq!(location(&post(s.served, "/people/5904/stage", "to=keep&back=https%3A%2F%2Fevil.example")), "/people?did=who_kept");
    assert_eq!(sent(&calls, "PUT", "/item").len(), 1);
    assert_eq!(location(&post(s.served, "/people/5904/stage", "to=x")), "/people?say=who_bad");
    assert_eq!(location(&post(s.served, "/people/5801/stage", "to=keep")), "/people?say=who_gone");
}

#[test]
fn capture_bar_on_person_page_links_the_person() {
    let (api, _, calls) = people_api();
    let s = site(&api.url(), "");
    let body = "key=4123456789abcdef0123456789abcdef&with=5901&text=%EC%9E%90%EB%A3%8C+%EB%B3%B4%EB%82%B4%EA%B8%B0";
    assert_eq!(location(&post(s.served, "/items", body)), "/people/5901?did=added&item=4700");
    let caps = sent(&calls, "POST", "/capture");
    assert_eq!(caps[0]["items"][0]["kind"], "task");
    assert_eq!(caps[0]["items"][0]["with"], json!([PERSON_NAME]));
    assert_eq!(caps[0]["items"][0].get("project_id"), None);
    // 사람, 장소가 아닌 번호로는 넣지 않는다
    let body = "key=5123456789abcdef0123456789abcdef&with=5801&text=x";
    assert_eq!(location(&post(s.served, "/items", body)), "/people/5801?say=who_gone");
    assert_eq!(sent(&calls, "POST", "/capture").len(), 1);
}
