//! 봇(`/bots`, `/bots/{봇}`, 화면 8)과 봇 묶음(`/sets/{id}`) 시험: 세 형식, 상태(하는 중, 나를 기다림), 묶음 줄과 묶음 화면,
//! 묶음째 되돌리기(사람은 아무 묶음, 봇은 제 묶음만), 그 뒤 고친 칸이 남는 되돌리기, 7일 지남·이미 되돌림 거절.
//! 모듈 목록과 론도 스위치는 「연결」 화면으로 옮겼다(`tests/modules.rs`). 여기서는 그리로 가는 안내만 본다.
//! 예시 자료는 지어낸 것이다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn post(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), headers)
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

fn page(port: u16, path: &str) -> Value {
    request(port, "GET", path, None, &served_headers()).json()
}

/// API 의 되돌리기 부름(Authorization, 본문).
fn reverts(calls: &Calls) -> Vec<(Option<String>, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == "POST" && p == "/sets/revert")
        .map(|(_, _, a, b)| (a.clone(), b.clone()))
        .collect()
}

#[test]
fn bots_page_in_three_formats() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let v = page(s.served, "/bots.json");
    let cards: Vec<&Value> = v["blocks"].as_array().unwrap().iter().filter(|b| b["role"] == "bot").collect();
    // 하는 중이 먼저, 그다음 나를 기다림. 주인(user)은 봇이 아니다
    let order: Vec<(&str, &str)> = cards.iter().map(|c| (c["actor"].as_str().unwrap(), c["state"].as_str().unwrap())).collect();
    assert_eq!(order, [("helper", "live"), ("claude-code", "waiting")]);
    let helper = cards[0];
    assert_eq!(helper["who"]["name"], "정리 봇");
    assert_eq!((helper["today"].as_i64(), helper["last"].as_str(), helper["asks"].as_i64()), (Some(4), Some("13:15"), Some(3)));
    assert_eq!(helper["href"], "/bots/helper");
    // 7일 안 묶음: 지금 쓰는 32, 지난주 34. 최근 것부터
    let ids: Vec<&str> = helper["sets"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["32", "34"]);
    let live = &helper["sets"][0];
    assert_eq!((live["kind"].as_str(), live["href"].as_str()), (Some("changes"), Some("/sets/32")));
    assert_eq!(live["title"], "긴 글", "왜가 없으면 바뀐 항목 제목");
    assert_eq!(live["meta"], json!(["항목 1개, 연결 1개", "하는 중"]));
    assert_eq!(live["actions"][0]["name"], "revert_set");
    assert_eq!(live["actions"][0]["path"], "/sets/32/revert");
    assert_eq!(live["actions"][0]["fields"], json!({"back": "/bots"}));
    // 개발 봇: 되돌린 묶음은 줄만 남고 단추가 없다
    let code = cards[1];
    let rows: Vec<(&str, bool, usize)> = code["sets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["id"].as_str().unwrap(), r["done"] == true, r["actions"].as_array().map_or(0, Vec::len)))
        .collect();
    assert_eq!(rows, [("31", false, 1), ("33", true, 0)]);
    assert_eq!(code["sets"][0]["title"], "빌드 고치고 시험 다시 돌리기");
    assert_eq!(code["sets"][0]["meta"], json!(["항목 2개, 새로 1개"]));
    // 모듈 목록은 연결 화면으로 옮겼고, 그 자리에 안내 한 줄
    assert!(v["blocks"].as_array().unwrap().iter().all(|b| b["role"] != "modules" && b["role"] != "module"));
    let moved = v["blocks"].as_array().unwrap().iter().find(|b| b["code"] == "modules_moved").unwrap();
    assert!(moved["text"].as_str().unwrap().contains("연결 화면으로 옮겼습니다"), "{moved}");

    // HTML: 카드, 상태 칩, 묶음 줄, 규칙 한 줄, 봇 탭이 열림
    let html = request(s.served, "GET", "/bots", None, &served_headers()).text();
    assert!(html.contains("data-role=\"bot\" data-actor=\"helper\" data-state=\"live\""), "{html}");
    assert!(html.contains("data-role=\"bot-state\" data-state=\"waiting\""), "{html}");
    assert!(html.contains("href=\"/sets/32\""), "{html}");
    assert!(html.contains("data-action=\"revert_set\""), "{html}");
    assert!(!html.contains("data-role=\"switch\""), "{html}");
    assert!(html.contains("<a class=\"b\" href=\"/modules\">"), "{html}");
    assert!(html.contains("<a class=\"tab\" href=\"/bots\" data-role=\"tab\" aria-current=\"page\">"), "{html}");
    // .md: 카드마다 제목과 묶음 줄
    let md = request(s.served, "GET", "/bots.md", None, &served_headers()).text();
    assert!(md.contains("## 정리 봇 | 하는 중"), "{md}");
    assert!(md.contains("#32"), "{md}");
    assert!(md.contains("(modules_moved)"), "{md}");

    // 봇 하나: 그 봇의 묶음만, 카드 안 더 보기 링크 없음
    let v = page(s.served, "/bots/claude-code.json");
    let cards: Vec<&Value> = v["blocks"].as_array().unwrap().iter().filter(|b| b["role"] == "bot").collect();
    assert_eq!(cards.len(), 1);
    assert_eq!((cards[0]["actor"].as_str(), cards[0]["href"].is_null()), (Some("claude-code"), true));
    assert_eq!(cards[0]["sets"][0]["actions"][0]["fields"], json!({"back": "/bots/claude-code"}));
    assert!(v["blocks"].as_array().unwrap().iter().all(|b| b["role"] != "modules"));
    // 이름표에 / 가 들어간 주소는 없다
    assert_eq!(request(s.served, "GET", "/bots/a%2Fb", None, &served_headers()).status, 404);
}

#[test]
fn set_page_shows_items_links_and_state() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let v = page(s.served, "/sets/32.json");
    let b = &v["blocks"][0];
    assert_eq!((b["role"].as_str(), b["id"].as_str(), b["actor"].as_str()), (Some("set"), Some("32"), Some("helper")));
    assert_eq!(b["when"], "오늘 13:12 - 13:15");
    assert_eq!(b["live"], true);
    assert_eq!(b["state"], "봇이 아직 쓰는 중입니다. 되돌리면 그 뒤에 쓰는 것은 새 묶음이 됩니다.");
    assert_eq!(b["items"][0]["href"], format!("/items/{LONG_NOTE_ID}"));
    assert_eq!(b["items"][0]["meta"], json!(["태그, 틀 칸"]));
    assert_eq!(b["links"][0]["title"], "긴 글 | 아침 생각");
    assert_eq!(b["links"][0]["meta"], json!(["연결 더함", "관련"]));
    assert_eq!(b["actions"][0]["name"], "revert_set");
    assert_eq!(b["bot_href"], "/bots/helper");
    // 새로 만든 항목과 바꾼 칸
    let b = &page(s.served, "/sets/31.json")["blocks"][0];
    assert_eq!(b["why"], "빌드 고치고 시험 다시 돌리기");
    assert_eq!(b["source"], "예시 저장소");
    let metas: Vec<&Value> = b["items"].as_array().unwrap().iter().map(|r| &r["meta"]).collect();
    assert_eq!(metas, [&json!(["상태"]), &json!(["새로 만듦"])]);
    // 되돌린 묶음: 상태 한 줄, 단추 없음
    let b = &page(s.served, "/sets/33.json")["blocks"][0];
    assert_eq!(b["reverted"], true);
    assert_eq!(b["state"], "되돌림 | 어제 22:30 | 나");
    assert_eq!(b["actions"], json!([]));
    // HTML 과 .md
    let html = request(s.served, "GET", "/sets/32", None, &served_headers()).text();
    assert!(html.contains("data-role=\"set\" data-id=\"32\""), "{html}");
    assert!(html.contains("data-role=\"set-part\" data-part=\"links\""), "{html}");
    assert!(html.contains("class=\"b p\" type=\"submit\" data-role=\"action\" data-action=\"revert_set\""), "되돌리기가 주 단추: {html}");
    let md = request(s.served, "GET", "/sets/31.md", None, &served_headers()).text();
    assert!(md.contains("## 빌드 고치고 시험 다시 돌리기 | #31"), "{md}");
    assert!(md.contains("POST /sets/31/revert"), "{md}");
    assert_eq!(request(s.served, "GET", "/sets/99", None, &served_headers()).status, 404);
    assert_eq!(request(s.served, "GET", "/sets/x", None, &served_headers()).status, 404);
}

#[test]
fn people_revert_any_set_and_see_what_was_kept() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 개발 봇 묶음을 사람이 되돌림: 주인 토큰, 주인 이름표. 봇 화면으로 돌아간다
    let r = post(s.served, "/sets/31/revert", "back=%2Fbots", &served_form());
    assert_eq!(location(&r), "/bots?did=set_reverted");
    let sent = reverts(&calls);
    assert_eq!(sent[0].0.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(sent[0].1, json!({"id": 31, "actor": "user"}));
    let html = request(s.served, "GET", "/bots?did=set_reverted", None, &served_headers()).text();
    assert!(html.contains("묶음을 되돌렸습니다."), "{html}");
    // 다시 누르면 이미 되돌림
    let r = post(s.served, "/sets/31/revert", "back=%2Fbots", &served_form());
    assert_eq!(location(&r), "/bots?say=set_reverted");
    // 그 뒤 고친 칸이 남으면 묶음 화면에서 두 값을 보인다
    let r = post(s.served, "/sets/32/revert", "back=%2Fbots", &served_form());
    assert_eq!(location(&r), "/sets/32?did=set_partly");
    let b = &page(s.served, "/sets/32.json")["blocks"][0];
    assert_eq!(b["kept"][0]["meta"], json!(["태그", "지금: 정리 글", "묶음 앞: 글"]));
    assert_eq!(b["kept"][0]["flagged"], true);
    let html = request(s.served, "GET", "/sets/32?did=set_partly", None, &served_headers()).text();
    assert!(html.contains("data-part=\"kept\""), "{html}");
    assert!(html.contains("그 뒤 다른 쓰기가 고친 칸은 두었습니다."), "{html}");
    // 7일이 지난 묶음은 API 가 거절한다
    let r = post(s.served, "/sets/34/revert", "back=%2Fsets%2F34", &served_form());
    assert_eq!(location(&r), "/sets/34?say=set_too_old");
    // 돌아갈 곳은 봇 화면, 묶음 화면, 지금만
    let r = post(s.served, "/sets/34/revert", "back=https%3A%2F%2Fexample.com", &served_form());
    assert_eq!(location(&r), "/sets/34?say=set_too_old");
}

#[test]
fn bots_revert_only_their_own_sets() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let bot = format!("Bearer {BOT_TOKEN}");
    let h = [("Authorization", bot.as_str()), ("Accept", "application/json")];
    // 다른 봇의 묶음: 그 묶음의 이름표로 보내 API 가 막는다
    let r = post(s.local, "/sets/32/revert", "", &h);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("own_only")));
    // 제 묶음은 되돌린다
    let r = post(s.local, "/sets/31/revert", "", &h);
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    assert_eq!((v["did"].as_str(), v["set"]["id"].as_i64(), v["kept"].clone()), (Some("set_reverted"), Some(31), json!([])));
    let sent = reverts(&calls);
    assert_eq!(
        sent,
        [(Some(bot.clone()), json!({"id": 32, "actor": "helper"})), (Some(bot.clone()), json!({"id": 31, "actor": BOT_ACTOR}))]
    );
    // .md 도 거절을 글로 준다
    let r = post(s.local, "/sets/31/revert", "", &[("Authorization", bot.as_str()), ("Accept", "text/markdown")]);
    assert_eq!(r.status, 409, "{}", r.text());
    assert!(r.text().contains("(set_reverted)"), "{}", r.text());
    // 이 맥 안 문(토큰 없음)은 보기만
    let r = post(s.local, "/sets/33/revert", "", &[("Content-Type", "application/x-www-form-urlencoded")]);
    assert_eq!(r.status, 403, "{}", r.text());
}
