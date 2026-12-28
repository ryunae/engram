//! 루틴(옛 화면 `/routines` 에서 옮김, 2026-12-29, 별자리 안 `/about/_routines`): 오늘 할 루틴과 했음 표시, 모든 루틴,
//! 새 루틴, 이름과 요일 고치기, 쉬기와 다시 하기. 지우기는 없다. 사람은 serve 문의 사람 기기, 봇은 토큰으로 보낸다. 루틴은 지어낸 것이다.

mod common;

use common::routines::*;
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

const PAGE: &str = "/about/_routines";

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn get_json(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    let doc = r.json();
    doc["blocks"].as_array().unwrap().iter().find(|b| b["role"] == "routines").cloned().unwrap_or_else(|| panic!("routines 칸 없음: {doc}"))
}

fn post(port: u16, path: &str, body: &str) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), &served_form())
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

fn sent(calls: &Calls, path: &str) -> Vec<Value> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == path).map(|(_, _, _, b)| b.clone()).collect()
}

fn attr_all(html: &str, role: &str, name: &str) -> Vec<String> {
    html.split(&format!("data-role=\"{role}\""))
        .skip(1)
        .filter_map(|part| {
            let tag = &part[..part.find('>').unwrap()];
            tag.split(&format!("{name}=\"")).nth(1).map(|s| s[..s.find('"').unwrap()].to_owned())
        })
        .collect()
}

#[test]
fn page_shows_today_and_every_live_routine() {
    let (api, _, calls) = routines_api();
    let s = site(&api.url(), "");
    let html = get(s.served, PAGE).text();
    // 오늘: 했음(물), 쉬는 날(산책). 쉬는 중과 끝난 루틴은 없다
    assert_eq!(attr_all(&html, "routine-check", "data-key"), ["r1", "r2"]);
    assert_eq!(attr_all(&html, "routine-check", "data-cell"), ["done", "free"]);
    assert!(html.contains("<span class=\"t\">산책</span><span class=\"m\"><span>쉬는 날</span></span>"), "{html}");
    assert!(html.contains("aria-pressed=\"true\""), "{html}");
    // 모든 루틴: 끝난 루틴은 없고 쉬는 중은 이름만 고친다(요일 칸 없음)
    assert_eq!(attr_all(&html, "routine", "data-key"), ["r1", "r2", "r3"]);
    assert_eq!(attr_all(&html, "routine", "data-state"), ["active", "active", "paused"]);
    assert_eq!(html.matches("data-role=\"routine-set\"").count(), 3, "{html}");
    assert_eq!(html.matches("data-role=\"day-picks\"").count(), 3, "새 루틴과 하는 루틴 둘: {html}");
    assert!(html.contains("<span>매일</span><span class=\"sep\" aria-hidden=\"true\"> | </span><span>12월 1일부터</span>"), "{html}");
    assert!(html.contains("<span>쉬는 중</span>"), "{html}");
    assert!(!html.contains(OLD) && !html.contains("/routines/remove"), "지우기는 없다: {html}");
    assert!(html.contains("action=\"/routines/add\"") && html.contains("action=\"/routines/resume\""), "{html}");
    // 별자리 안이다(위 길과 칸)
    assert!(html.contains("href=\"/about\""), "{html}");

    let v = get_json(s.served, &format!("{PAGE}.json"));
    assert_eq!(v["today"], TODAY);
    assert_eq!(v["checks"][0]["act"]["fields"], json!({"key": "r1", "day": TODAY, "done": "0"}));
    assert_eq!(v["routines"][1]["days"], json!([6, 7]));
    assert_eq!(v["add"]["path"], "/routines/add");
    let md = get(s.served, &format!("{PAGE}.md")).text();
    assert!(md.contains(&format!("- [x] {WATER}\n- [ ] {WALK} (쉬는 날)\n")), "{md}");
    assert!(md.contains(&format!("- {PIANO} (쉬는 중, 12월 20일부터, r3)\n")), "{md}");

    // 옛 화면 주소는 이 화면으로
    assert_eq!(location(&get(s.served, "/routines")), PAGE);
    // 봇 토큰은 읽기만(양식이 없다)
    let bot = format!("Bearer {BOT_TOKEN}");
    let html = request(s.local, "GET", PAGE, None, &[("Authorization", &bot)]).text();
    assert!(html.contains("data-role=\"routine-check\"") && !html.contains("action=\"/routines/"), "{html}");
    assert!(calls.lock().unwrap().is_empty(), "보기만 했다");
}

#[test]
fn checks_and_edits_call_the_same_api_as_the_old_screen() {
    let (api, _, calls) = routines_api();
    let s = site(&api.url(), "");
    // 오늘 했음 표시와 풀기: 그날 노트의 칸(POST /daily)
    assert_eq!(location(&post(s.served, "/routines/check", &format!("key=r2&day={TODAY}&done=1"))), format!("{PAGE}?did=routine_checked"));
    assert_eq!(
        location(&post(s.served, "/routines/check", &format!("key=r1&day={TODAY}&done=0"))),
        format!("{PAGE}?did=routine_unchecked")
    );
    let daily = sent(&calls, "/daily");
    assert_eq!(daily[0]["set"], json!({"r2": "했음"}));
    assert_eq!(
        (daily[0]["type"].as_str(), daily[0]["day"].as_str(), daily[0]["text"].as_str()),
        (Some("루틴"), Some(TODAY), Some("산책 했음"))
    );
    assert_eq!((daily[1]["set"].clone(), daily[1]["text"].as_str()), (json!({"r1": ""}), Some("물 마시기 체크 풀기")));
    let html = get(s.served, PAGE).text();
    assert_eq!(attr_all(&html, "routine-check", "data-cell"), ["due", "done"]);
    // 앞날, 끝난 루틴, 없는 루틴은 보내지 않는다
    for body in ["key=r2&day=2026-12-30&done=1", "key=r4&day=2026-12-29&done=1", "key=r9&day=2026-12-29&done=1"] {
        let to = location(&post(s.served, "/routines/check", body)).to_owned();
        assert!(to.starts_with(&format!("{PAGE}?say=routine_")), "{body} {to}");
    }
    assert_eq!(sent(&calls, "/daily").len(), 2);

    // 새 루틴: 이름 앞뒤 빈칸을 떼고 요일은 차례대로, 읽은 판과 함께
    let to = location(&post(s.served, "/routines/add", "v=4&name=+%EC%8A%A4%ED%8A%B8%EB%A0%88%EC%B9%AD+&days=5&days=1&days=3")).to_owned();
    assert_eq!(to, format!("{PAGE}?did=routine_added"));
    let added = sent(&calls, "/routine");
    assert_eq!(added[0], json!({"actor": "user", "op": "add", "name": "스트레칭", "days": [1, 3, 5], "expected_version": 4}));
    // 같은 이름, 요일 없음, 빈 이름, 지난 판
    for (body, say) in [
        ("v=5&name=%EB%AC%BC+%EB%A7%88%EC%8B%9C%EA%B8%B0&days=1", "routine_exists"),
        ("v=5&name=x", "routine_no_days"),
        ("v=5&name=+&days=1", "routine_bad_name"),
        ("v=4&name=y&days=1", "version_conflict"),
    ] {
        assert_eq!(location(&post(s.served, "/routines/add", body)), format!("{PAGE}?say={say}"), "{body}");
    }
    // 고치기: 바뀐 것만 보낸다. 쉬는 루틴은 요일을 보내지 않는다
    assert_eq!(
        location(&post(
            s.served,
            "/routines/set",
            "v=5&key=r1&name=%EB%AC%BC+%EB%A7%88%EC%8B%9C%EA%B8%B0&days=1&days=2&days=3&days=4&days=5&days=6&days=7"
        )),
        format!("{PAGE}?say=routine_same")
    );
    assert_eq!(
        location(&post(s.served, "/routines/set", "v=5&key=r1&name=%EB%AC%BC&days=1&days=2&days=3&days=4&days=5&days=6&days=7")),
        format!("{PAGE}?did=routine_saved")
    );
    assert_eq!(
        location(&post(s.served, "/routines/set", "v=6&key=r2&name=%EC%82%B0%EC%B1%85&days=2")),
        format!("{PAGE}?did=routine_saved")
    );
    assert_eq!(
        location(&post(s.served, "/routines/set", "v=7&key=r3&name=%ED%94%BC%EC%95%84%EB%85%B8+%EC%97%B0%EC%8A%B5&days=1")),
        format!("{PAGE}?did=routine_saved")
    );
    // 쉬기와 다시 하기
    assert_eq!(location(&post(s.served, "/routines/pause", "v=8&key=r2")), format!("{PAGE}?did=routine_paused"));
    assert_eq!(location(&post(s.served, "/routines/resume", "v=9&key=r3")), format!("{PAGE}?did=routine_resumed"));
    assert_eq!(location(&post(s.served, "/routines/pause", "v=10&key=r4")), format!("{PAGE}?say=routine_gone"));
    let edits: Vec<Value> = sent(&calls, "/routine").into_iter().skip(1).collect();
    assert_eq!(
        edits,
        [
            json!({"actor": "user", "op": "add", "name": "물 마시기", "days": [1], "expected_version": 5}),
            json!({"actor": "user", "op": "add", "name": "y", "days": [1], "expected_version": 4}),
            json!({"actor": "user", "op": "set", "key": "r1", "new_name": "물", "expected_version": 5}),
            json!({"actor": "user", "op": "set", "key": "r2", "days": [2], "expected_version": 6}),
            json!({"actor": "user", "op": "set", "key": "r3", "new_name": "피아노 연습", "expected_version": 7}),
            json!({"actor": "user", "op": "pause", "key": "r2", "expected_version": 8}),
            json!({"actor": "user", "op": "resume", "key": "r3", "expected_version": 9}),
        ]
    );
    let html = get(s.served, PAGE).text();
    assert_eq!(attr_all(&html, "routine", "data-state"), ["active", "paused", "active", "active"]);
    assert!(html.contains("<span class=\"t\">물</span>") && html.contains("<span class=\"t\">피아노 연습</span>"), "{html}");

    // .json 답, 봇은 human_only
    let mut h: Vec<_> = served_form().into_iter().filter(|(k, _)| *k != "Accept").collect();
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", "/routines/pause", Some(b"v=10&key=r1"), &h);
    assert_eq!((r.status, r.json()["did"].as_str(), r.json()["href"].as_str()), (200, Some("routine_paused"), Some(PAGE)));
    let bot = format!("Bearer {BOT_TOKEN}");
    for path in ["/routines/check", "/routines/add", "/routines/set", "/routines/pause", "/routines/resume"] {
        let r = request(
            s.local,
            "POST",
            path,
            Some(b"key=r1&v=11&name=x&days=1&day=2026-12-29&done=1"),
            &[("Authorization", &bot), ("Accept", "application/json"), ("Content-Type", "application/x-www-form-urlencoded")],
        );
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{path} {}", r.text());
    }
}

#[test]
fn a_double_press_adds_one_routine() {
    // 같은 판의 같은 양식이 두 번 오면 둘째는 「판이 바뀜」 대신 첫째의 답을 받는다
    let (api, _, calls) = routines_api();
    let s = site(&api.url(), "");
    for _ in 0..2 {
        assert_eq!(location(&post(s.served, "/routines/add", "v=4&name=x&days=1")), format!("{PAGE}?did=routine_added"));
    }
    assert_eq!(sent(&calls, "/routine").len(), 1);
}

#[test]
fn api_refusals_are_told() {
    // API 가 받고 거절한 쓰기도 알린다(전에는 알림 없이 루틴 화면만 다시 열려 된 줄 알았다)
    let (api, _, _) = routines_api();
    let s = site(&api.url(), "");
    assert!(get(s.served, &format!("{PAGE}?say=api_refused")).text().contains("엔그램 API 가 거절했습니다."));
}
