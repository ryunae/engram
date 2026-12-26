//! 봇(`/bots`, `/bots/{봇}`, 화면 8)과 봇 묶음(`/sets/{id}`) 시험: 세 형식, 상태(하는 중, 나를 기다림), 묶음 줄과 묶음 화면,
//! 묶음째 되돌리기(사람은 아무 묶음, 봇은 제 묶음만), 그 뒤 고친 칸이 남는 되돌리기, 7일 지남·이미 되돌림 거절,
//! 바깥 연결(론도) 스위치(주인 기기만 열고 닫음, 봇과 맥 안 문은 못 함, 꺼진 모듈은 스위치 없음).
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
    // 모듈 줄(설정에 [modules] 가 없으면 모두 켜짐)
    let mods = v["blocks"].as_array().unwrap().iter().find(|b| b["role"] == "modules").unwrap();
    let names: Vec<(&str, bool)> =
        mods["modules"].as_array().unwrap().iter().map(|m| (m["name"].as_str().unwrap(), m["on"] == true)).collect();
    assert_eq!(names.len(), 5);
    assert!(names.iter().all(|(_, on)| *on), "{names:?}");
    // 바깥 연결(론도)만 스위치가 있다. 처음엔 닫힘
    let doors: Vec<&str> =
        mods["modules"].as_array().unwrap().iter().filter(|m| !m["door"].is_null()).map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(doors, ["rondo"]);

    // HTML: 카드, 상태 칩, 묶음 줄, 규칙 한 줄, 봇 탭이 열림
    let html = request(s.served, "GET", "/bots", None, &served_headers()).text();
    assert!(html.contains("data-role=\"bot\" data-actor=\"helper\" data-state=\"live\""), "{html}");
    assert!(html.contains("data-role=\"bot-state\" data-state=\"waiting\""), "{html}");
    assert!(html.contains("href=\"/sets/32\""), "{html}");
    assert!(html.contains("data-action=\"revert_set\""), "{html}");
    assert!(html.contains("data-role=\"modules\""), "{html}");
    assert!(html.contains("<a class=\"tab\" href=\"/bots\" data-role=\"tab\" aria-current=\"page\">"), "{html}");
    // .md: 카드마다 제목과 묶음 줄
    let md = request(s.served, "GET", "/bots.md", None, &served_headers()).text();
    assert!(md.contains("## 정리 봇 | 하는 중"), "{md}");
    assert!(md.contains("#32"), "{md}");
    assert!(md.contains("## 모듈"), "{md}");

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

fn rondo(v: &Value) -> Value {
    let mods = v["blocks"].as_array().unwrap().iter().find(|b| b["role"] == "modules").unwrap();
    mods["modules"].as_array().unwrap().iter().find(|m| m["name"] == "rondo").unwrap().clone()
}

/// API 의 연결 여닫기 부름(Authorization, 본문).
fn switches(calls: &Calls) -> Vec<(Option<String>, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == "POST" && p == "/rondo/switch")
        .map(|(_, _, a, b)| (a.clone(), b.clone()))
        .collect()
}

#[test]
fn owner_opens_and_shuts_the_rondo_door_from_a_person_device() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 사람 기기: 닫힌 스위치와 상태 줄, 여는 동작(on=1)
    let door = rondo(&page(s.served, "/bots.json"))["door"].clone();
    assert_eq!((door["open"].as_bool(), door["tokens"].as_i64(), door["marked"].as_i64()), (Some(false), Some(1), Some(3)));
    assert_eq!(door["last_read"], "12:10", "읽은 때는 서울 시각으로");
    assert!(door["at"].is_null());
    assert_eq!(door["action"]["name"], "module");
    assert_eq!(door["action"]["path"], "/modules/rondo");
    assert_eq!(door["action"]["fields"], json!({"on": "1"}));
    assert!(door["note"].as_str().unwrap().contains("이미 넘어간 글은 돌아오지 않습니다"));
    let html = request(s.served, "GET", "/bots", None, &served_headers()).text();
    assert!(html.contains("<form class=\"act\" method=\"post\" action=\"/modules/rondo\">"), "{html}");
    assert!(html.contains("role=\"switch\" aria-checked=\"false\""), "{html}");
    assert!(html.contains("data-role=\"door\" data-state=\"shut\""), "{html}");
    let md = request(s.served, "GET", "/bots.md", None, &served_headers()).text();
    assert!(md.contains("- 론도 연결 (rondo) | 켜짐 | 닫힘 | 갈 기억 3개 | 토큰 1개 | 마지막으로 읽음 12:10"), "{md}");
    assert!(md.contains("`POST /modules/rondo` on=1"), "{md}");

    // 열기: 주인 토큰, 주인 이름표로 API 를 부르고 봇 화면으로 돌아와 알린다
    let r = post(s.served, "/modules/rondo", "on=1", &served_form());
    assert_eq!(location(&r), "/bots?did=door_open");
    assert_eq!(switches(&calls), [(Some(format!("Bearer {OWNER_TOKEN}")), json!({"on": true, "actor": "user"}))]);
    let html = request(s.served, "GET", "/bots?did=door_open", None, &served_headers()).text();
    assert!(html.contains("연결을 열었습니다."), "{html}");
    assert!(html.contains("role=\"switch\" aria-checked=\"true\""), "{html}");
    let door = rondo(&page(s.served, "/bots.json"))["door"].clone();
    assert_eq!((door["open"].as_bool(), door["at"].as_str()), (Some(true), Some("13:15")));
    assert_eq!(door["action"]["fields"], json!({"on": "0"}), "열려 있으면 닫는 동작");
    // 같은 값을 또 보내면 그대로 둔다
    let r = post(s.served, "/modules/rondo", "on=1", &served_form());
    assert_eq!(location(&r), "/bots?did=door_same");
    // JSON 으로 닫기(참·거짓도 받는다)
    let mut h = served_headers();
    h.extend([("Origin", "https://mac.example:8769"), ("Content-Type", "application/json"), ("Accept", "application/json")]);
    let r = post(s.served, "/modules/rondo", r#"{"on": false}"#, &h);
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    assert_eq!((v["did"].as_str(), v["module"].as_str(), v["open"].as_bool()), (Some("door_shut"), Some("rondo"), Some(false)));
    assert_eq!(rondo(&page(s.served, "/bots.json"))["door"]["open"], false);
    // 틀린 값, 연결이 아닌 모듈
    let mut f = served_headers();
    f.extend([
        ("Origin", "https://mac.example:8769"),
        ("Content-Type", "application/x-www-form-urlencoded"),
        ("Accept", "application/json"),
    ]);
    let r = post(s.served, "/modules/rondo", "on=maybe", &f);
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("bad_form")));
    let r = post(s.served, "/modules/ledger", "on=1", &served_form());
    assert_eq!(location(&r), "/bots?say=not_door");
    let html = request(s.served, "GET", "/bots?say=not_door", None, &served_headers()).text();
    assert!(html.contains("여기서 열고 닫는 연결이 아닙니다."), "{html}");
    assert_eq!(switches(&calls).len(), 3, "틀린 요청은 API 까지 가지 않는다");
}

#[test]
fn bots_and_the_local_door_cannot_switch_the_rondo_door() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 봇: 상태도 보이지 않고(주인만인 읽기) 바꾸지도 못한다
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", "/bots.json", None, &[("Authorization", bot.as_str())]);
    assert_eq!(rondo(&r.json())["door"]["error"], "door_hidden");
    let r = post(s.local, "/modules/rondo", "on=1", &[("Authorization", bot.as_str()), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
    // 이 맥 안 문(토큰 없음)은 상태만 보이고 누르는 동작이 없다
    let v = request(s.local, "GET", "/bots.json", None, &[]).json();
    let door = rondo(&v)["door"].clone();
    assert_eq!((door["open"].as_bool(), door["action"].is_null()), (Some(false), true));
    let html = request(s.local, "GET", "/bots", None, &[]).text();
    assert!(html.contains("role=\"switch\" aria-checked=\"false\" aria-disabled=\"true\""), "{html}");
    assert!(!html.contains("action=\"/modules/rondo\""), "{html}");
    let origin = format!("http://127.0.0.1:{}", s.local);
    let r = post(s.local, "/modules/rondo", "on=1", &[("Origin", origin.as_str()), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("local_read_only")));
    // 사람 기기 목록 밖 기기도 보기만
    let other = site_as(&api.url(), "", "botbox");
    let r = post(other.served, "/modules/rondo", "on=1", &served_form());
    assert_eq!(r.status, 403);
    assert!(switches(&calls).is_empty());
}

#[test]
fn a_rondo_module_left_out_of_the_config_has_no_switch() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "[modules]\nenabled = [\"work\"]\n");
    let m = rondo(&page(s.served, "/bots.json"));
    assert_eq!((m["on"].as_bool(), m["door"].is_null()), (Some(false), true));
    let html = request(s.served, "GET", "/bots", None, &served_headers()).text();
    assert!(!html.contains("data-role=\"switch\""), "{html}");
    let r = post(s.served, "/modules/rondo", "on=1", &served_form());
    assert_eq!(location(&r), "/bots?say=not_door");
    assert!(switches(&calls).is_empty());
}
