//! 새 화면의 쓰기 시험: 적기, 끝내기, 그만두기, 되돌리기. 가짜 API 가 받은 부름(방법, 경로, 토큰, 본문)과 화면의 답을 본다.
//! 사람 쪽은 serve 문의 사람 기기(가짜 tailscale 의 phone)로, 봇은 토큰으로 보낸다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn post(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), headers)
}

/// 가짜 API 가 받은 것 가운데 이 방법과 경로(물음 칸 앞)인 것.
fn sent(calls: &Calls, method: &str, path: &str) -> Vec<(Option<String>, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == method && p.split('?').next() == Some(path))
        .map(|(_, _, a, b)| (a.clone(), b.clone()))
        .collect()
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

#[test]
fn capture_line_becomes_one_task() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    // 내일 + 태그: 제목에서 빼고 날짜와 태그 칸으로
    let r =
        post(s.served, "/items", "text=%EB%82%B4%EC%9D%BC+%EC%9A%B0%EC%B2%B4%EA%B5%AD+%EA%B0%80%EA%B8%B0+%23%EC%A7%91&key=abcdef12", &form);
    assert_eq!(location(&r), "/now?did=added&item=900");
    let got = sent(&calls, "POST", "/capture");
    assert_eq!(got.len(), 1);
    let (auth, body) = &got[0];
    assert_eq!(auth.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()), "사람 기기는 주인 토큰");
    assert_eq!(body["source_key"], "web:abcdef12");
    assert_eq!((body["said_by"].as_str(), body["actor"].as_str()), (Some("user"), Some("user")));
    assert_eq!(body["text"], "내일 우체국 가기 #집");
    assert_eq!(body["items"], json!([{"kind": "task", "title": "우체국 가기", "day": "2026-12-29", "tags": ["집"]}]));
    // 같은 열쇠로 다시 보내면(두 번 누름) 같은 할 일이다
    let r =
        post(s.served, "/items", "text=%EB%82%B4%EC%9D%BC+%EC%9A%B0%EC%B2%B4%EA%B5%AD+%EA%B0%80%EA%B8%B0+%23%EC%A7%91&key=abcdef12", &form);
    assert_eq!(location(&r), "/now?did=added&item=900");
    // 같은 열쇠에 다른 글이면 넣지 않는다
    let r = post(s.served, "/items", "text=other&key=abcdef12", &form);
    assert_eq!(location(&r), "/now?say=key_reused");
    // 돌아온 화면에 알림
    let html = request(s.served, "GET", "/now?did=added&item=900", None, &served_headers()).text();
    assert!(html.contains("data-role=\"toast\" data-code=\"added\""), "{html}");

    // 이 판에서 적지 않는 것은 넣지 않고 까닭을 알린다
    for (text, why) in [
        ("%EC%9D%BC%EC%A0%95+%EB%82%B4%EC%9D%BC+%ED%9A%8C%EC%9D%98", "kind_not_built"),
        ("%3F%EC%97%AC%ED%96%89", "find_not_built"),
        ("%40%EC%A0%95%EB%A6%AC+%ED%95%B4+%EC%A4%98", "delegate_not_built"),
        ("+++", "empty_text"),
        ("%EB%82%B4%EC%9D%BC+%23%EC%A7%91", "empty_text"),
    ] {
        let r = post(s.served, "/items", &format!("text={text}&key=zzzzzzzz"), &form);
        assert_eq!(location(&r), format!("/now?say={why}"), "{text}");
    }
    let r = post(s.served, "/items", &format!("text={}&key=zzzzzzzz", "a".repeat(301)), &form);
    assert_eq!(location(&r), "/now?say=too_long");
    let r = post(s.served, "/items", "text=x&key=no", &form);
    assert_eq!(location(&r), "/now?say=bad_form");
    let html = request(s.served, "GET", "/now?say=kind_not_built", None, &served_headers()).text();
    assert!(html.contains("data-role=\"toast\" data-code=\"kind_not_built\" role=\"alert\""));
    // 모르는 코드는 보이지 않는다(주소의 글을 그대로 보이지 않는다)
    let html = request(s.served, "GET", "/now?say=%3Cb%3E&did=x", None, &served_headers()).text();
    assert!(!html.contains("data-role=\"toast\""));
    assert_eq!(sent(&calls, "POST", "/capture").len(), 3, "넣지 않은 것은 API 를 부르지 않는다");

    // 봇: JSON, 토큰 그대로, said_by bot, 이름표는 토큰이 정한다(actor 를 보내지 않는다), 열쇠는 화면이 만든다
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = post(s.local, "/items", r#"{"text": "시험 다시 돌리기"}"#, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    assert_eq!((v["did"].as_str(), v["item"]["id"].as_str(), v["undo"].is_null()), (Some("added"), Some("901"), true));
    let (auth, body) = sent(&calls, "POST", "/capture").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(bot.as_str()));
    assert_eq!(body["said_by"], "bot");
    assert!(body.get("actor").is_none());
    assert!(body["source_key"].as_str().unwrap().starts_with("web:") && body["source_key"].as_str().unwrap().len() == 36);
    let r = post(s.local, "/items", r#"{"text": "일정 내일 회의"}"#, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (501, Some("kind_not_built")));
    let r = post(s.local, "/items", "[1]", &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("bad_form")));
}

#[test]
fn done_drop_and_revert_a_task() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    // 끝내기: 읽은 판(v=3)과 지금 판이 같으면 상태만 done 으로
    let r = post(s.served, "/tasks/201/done", "v=3", &form);
    assert_eq!(location(&r), "/now?did=done&item=201&change=201-4");
    let (auth, body) = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(body, json!({"id": 201, "expected_version": 3, "changes": {"status": "done"}, "said_by": "user", "actor": "user"}));
    // 돌아온 화면: 알림과 되돌리기 단추(그 변경 하나)
    let html = request(s.served, "GET", "/now?did=done&item=201&change=201-4", None, &served_headers()).text();
    assert!(html.contains("data-code=\"done\""));
    assert!(html.contains("action=\"/changes/201-4/revert\""), "{html}");
    // 다른 할 일의 변경을 붙이면 되돌리기를 그리지 않는다
    let html = request(s.served, "GET", "/now?did=done&item=202&change=201-4", None, &served_headers()).text();
    assert!(!html.contains("/changes/201-4/revert"));
    // 이미 끝낸 것을 다시 끝내면 거절(두 번 누름)
    assert_eq!(location(&post(s.served, "/tasks/201/done", "", &form)), "/now?say=not_open");
    // 되돌리기: 끝내기 앞의 상태(todo)로, 그 판(4)을 기대 판으로
    let r = post(s.served, "/changes/201-4/revert", "", &form);
    assert_eq!(location(&r), "/now?did=reverted&item=201");
    let (_, body) = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!(body["changes"], json!({"status": "todo"}));
    assert_eq!(body["expected_version"], 4);
    // 그 뒤 판이 생겼으니 같은 되돌리기는 다시 안 된다
    assert_eq!(location(&post(s.served, "/changes/201-4/revert", "", &form)), "/now?say=not_latest");
    // 상태가 아닌 변경(제목)은 되돌리지 않는다
    assert_eq!(location(&post(s.served, "/changes/202-2/revert", "", &form)), "/now?say=cannot_revert");

    // 읽은 판이 낡았으면 고치지 않는다
    let puts = sent(&calls, "PUT", "/item").len();
    assert_eq!(location(&post(s.served, "/tasks/202/done", "v=1", &form)), "/now?say=version_conflict");
    assert_eq!(sent(&calls, "PUT", "/item").len(), puts);
    // 할 일이 아니거나 없는 것
    assert_eq!(location(&post(s.served, "/tasks/301/done", "", &form)), "/now?say=not_task");
    assert_eq!(location(&post(s.served, "/tasks/777/done", "", &form)), "/now?say=not_found");

    // 그만두기는 cancelled, 되돌리면 앞 상태(blocked)로
    assert_eq!(location(&post(s.served, "/tasks/203/drop", "v=2", &form)), "/now?did=dropped&item=203&change=203-3");
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["changes"], json!({"status": "cancelled"}));
    assert_eq!(location(&post(s.served, "/changes/203-3/revert", "", &form)), "/now?did=reverted&item=203");
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["changes"], json!({"status": "blocked"}));

    // 반복 할 일은 끝내면 다음 회차가 생겨 되돌리기를 주지 않는다
    assert_eq!(location(&post(s.served, "/tasks/231/done", "", &form)), "/now?did=done_next&item=231");
    assert_eq!(location(&post(s.served, "/changes/231-2/revert", "", &form)), "/now?say=repeat_no_undo");
}

#[test]
fn bots_finish_tasks_and_revert_only_their_own() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let bot = format!("Bearer {BOT_TOKEN}");
    let h = [("Authorization", bot.as_str()), ("Accept", "application/json")];
    let r = post(s.local, "/tasks/202/done", "", &h);
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    assert_eq!(v["undo"], json!({"name": "revert_change", "method": "POST", "path": "/changes/202-3/revert"}));
    assert_eq!(v["item"]["status"], "done");
    let (auth, body) = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(bot.as_str()));
    assert_eq!(body, json!({"id": 202, "expected_version": 2, "changes": {"status": "done"}, "said_by": "bot"}));
    // 자기가 한 것은 되돌린다(그 변경의 이름표를 함께 보내 API 가 토큰과 맞춰 본다)
    let r = post(s.local, "/changes/202-3/revert", "", &h);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["actor"], BOT_ACTOR);
    // 사람이 끝낸 것은 봇이 되돌리지 못한다
    assert_eq!(location(&post(s.served, "/tasks/201/done", "", &served_form())), "/now?did=done&item=201&change=201-4");
    let r = post(s.local, "/changes/201-4/revert", "", &h);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("own_only")));
    // .md 로 물어도 답한다
    let r = post(s.local, "/tasks/203/drop", "", &[("Authorization", bot.as_str()), ("Accept", "text/markdown")]);
    assert_eq!(r.status, 200);
    assert!(r.text().contains("`POST /changes/203-3/revert`"), "{}", r.text());
}

#[test]
fn say_shows_the_parsed_line() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let html = request(s.local, "GET", "/say?text=%EB%82%B4%EC%9D%BC+%EC%9A%B0%EC%B2%B4%EA%B5%AD+%23%EC%A7%91", None, &[]).text();
    assert_eq!(html.matches("data-role=\"chip\"").count(), 3, "{html}");
    assert!(html.contains("내일") && html.contains("#집"));
    let v = request(s.local, "GET", "/say.json?text=%EC%9D%BC%EC%A0%95+%EB%82%B4%EC%9D%BC+%ED%9A%8C%EC%9D%98", None, &[]).json();
    assert_eq!((v["kind"].as_str(), v["ready"].as_bool(), v["day_offset"].as_i64()), (Some("event"), Some(false), Some(1)));
    assert_eq!(request(s.local, "GET", "/say", None, &[]).text(), "");
}
