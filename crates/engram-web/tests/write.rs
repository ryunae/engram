//! 새 화면의 쓰기 시험: 적기(할 일, 일정, 기억, 식단), 찾기로 보내기, 끝내기, 그만두기, 되돌리기. 가짜 API 가 받은 부름(방법, 경로, 토큰, 본문)과 화면의 답을 본다.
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

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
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

    // 적지 않는 것은 넣지 않고 까닭을 알린다
    for (text, why) in [
        ("@claude-code 빌드 고치기", "delegate_not_built"),
        ("식단 김밥", "meal_needs_slot"),
        ("   ", "empty_text"),
        ("내일 #집", "empty_text"),
    ] {
        let r = post(s.served, "/items", &format!("text={}&key=zzzzzzzz", enc(text)), &form);
        assert_eq!(location(&r), format!("/now?say={why}"), "{text}");
    }
    let r = post(s.served, "/items", &format!("text={}&key=zzzzzzzz", "a".repeat(301)), &form);
    assert_eq!(location(&r), "/now?say=too_long");
    let r = post(s.served, "/items", "text=x&key=no", &form);
    assert_eq!(location(&r), "/now?say=bad_form");
    let html = request(s.served, "GET", "/now?say=meal_needs_slot", None, &served_headers()).text();
    assert!(html.contains("data-role=\"toast\" data-code=\"meal_needs_slot\" role=\"alert\""));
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
    // 맡기기는 적기 길로 하지 않는다(사람만 하는 따로 된 동작)
    let r = post(s.local, "/items", r#"{"text": "@helper 정리"}"#, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (501, Some("delegate_not_built")));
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
    // 같은 양식을 두 번 누르면 둘째도 첫째의 답을 받는다(되돌리기 단추가 남는다). 다시 고치지 않는다
    let n = sent(&calls, "PUT", "/item").len();
    assert_eq!(location(&post(s.served, "/tasks/201/done", "v=3", &form)), "/now?did=done&item=201&change=201-4");
    assert_eq!(sent(&calls, "PUT", "/item").len(), n);
    // 판 없이 이미 끝낸 것을 다시 끝내면 거절
    assert_eq!(location(&post(s.served, "/tasks/201/done", "", &form)), "/now?say=not_open");
    // 되돌리기: 끝내기 앞의 상태(todo)로, 그 판(4)을 기대 판으로
    let r = post(s.served, "/changes/201-4/revert", "", &form);
    assert_eq!(location(&r), "/now?did=reverted&item=201");
    let (_, body) = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!(body["changes"], json!({"status": "todo"}));
    assert_eq!(body["expected_version"], 4);
    // 되돌리기를 두 번 누르면 둘째도 첫째의 답을 받는다(「그 뒤에 다른 변경이 있다」가 아니라). 다시 고치지 않는다
    let n = sent(&calls, "PUT", "/item").len();
    assert_eq!(location(&post(s.served, "/changes/201-4/revert", "", &form)), "/now?did=reverted&item=201");
    assert_eq!(sent(&calls, "PUT", "/item").len(), n);
    // 그 뒤 판이 생긴 변경은 되돌리지 않는다
    assert_eq!(location(&post(s.served, "/changes/201-3/revert", "", &form)), "/now?say=not_latest");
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
    assert_eq!((v["kind"].as_str(), v["ready"].as_bool(), v["day_offset"].as_i64()), (Some("event"), Some(true), Some(1)));
    // 끼니 없는 식단은 적을 수 없다고 미리 알린다
    let v = request(s.local, "GET", &format!("/say.json?text={}", enc("식단 김밥")), None, &[]).json();
    assert_eq!((v["kind"].as_str(), v["ready"].as_bool(), v["problem"].as_str()), (Some("meal"), Some(false), Some("meal_needs_slot")));
    let html = request(s.local, "GET", &format!("/say?text={}", enc("기억 선호 짧게")), None, &[]).text();
    assert!(html.contains("기억") && html.contains("선호") && !html.contains("Enter로"), "{html}");
    assert_eq!(request(s.local, "GET", "/say", None, &[]).text(), "");
}

#[test]
fn event_memory_and_meal_lines() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let owner = format!("Bearer {OWNER_TOKEN}");

    // 일정: 날짜와 시작 시각 칸, 시각 낱말은 제목에서 뺀다
    let r = post(s.served, "/items", &format!("text={}&key=event001", enc("일정 내일 오후 2시 30분 치과 #몸")), &form);
    assert_eq!(location(&r), "/now?did=added_event&item=900");
    let (auth, body) = sent(&calls, "POST", "/capture").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(owner.as_str()));
    assert_eq!(body["items"], json!([{"kind": "event", "title": "치과", "day": "2026-12-29", "starts_at": "14:30", "tags": ["몸"]}]));
    // 날짜 없는 일정은 오늘
    post(s.served, "/items", &format!("text={}&key=event002", enc("일정 독서 모임")), &form);
    assert_eq!(sent(&calls, "POST", "/capture").pop().unwrap().1["items"][0]["day"], "2026-12-28");

    // 기억: POST /remember, 종류 낱말이 없으면 사실, 사람은 출처 사용자가 말함
    let r = post(s.served, "/items", &format!("text={}&key=memory01", enc("기억 선호 보고는 짧게 #팀")), &form);
    assert_eq!(location(&r), "/now?did=remembered&item=902");
    let (auth, body) = sent(&calls, "POST", "/remember").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(owner.as_str()));
    assert_eq!(
        body,
        json!({"source_key": "web:memory01", "kind": "선호", "title": "보고는 짧게 #팀", "source": "사용자가 말함", "actor": "user"})
    );
    post(s.served, "/items", &format!("text={}&key=memory02", enc("기억 회의는 화요일")), &form);
    assert_eq!(sent(&calls, "POST", "/remember").pop().unwrap().1["kind"], "사실");
    assert!(sent(&calls, "POST", "/capture").len() == 2, "기억은 접수가 아니라 기억 길로");

    // 식단: 날마다 노트 하나의 끼니 칸. 이미 있으면 뒤에 잇고, 같은 것이면 넣지 않는다
    let r = post(s.served, "/items", &format!("text={}&key=meal0001", enc("식단 점심 비빔밥")), &form);
    assert_eq!(location(&r), "/now?did=ate&item=904");
    let (_, body) = sent(&calls, "POST", "/daily").pop().unwrap();
    assert_eq!((body["type"].as_str(), body["day"].as_str()), (Some("식단"), Some("2026-12-28")));
    assert_eq!(body["set"], json!({"점심": "비빔밥"}));
    post(s.served, "/items", &format!("text={}&key=meal0002", enc("식단 점심 된장국")), &form);
    assert_eq!(sent(&calls, "POST", "/daily").pop().unwrap().1["set"], json!({"점심": "비빔밥, 된장국"}));
    let r = post(s.served, "/items", &format!("text={}&key=meal0003", enc("식단 점심 된장국")), &form);
    assert_eq!(location(&r), "/now?say=meal_same");
    // 어제 저녁은 어제 노트에
    post(s.served, "/items", &format!("text={}&key=meal0004", enc("식단 어제 저녁 라면")), &form);
    assert_eq!(sent(&calls, "POST", "/daily").pop().unwrap().1["day"], "2026-12-27");
    // 틀에 없는 끼니는 API 가 거절하고 까닭을 알린다
    let r = post(s.served, "/items", &format!("text={}&key=meal0005", enc("식단 간식 귤")), &form);
    assert_eq!(location(&r), "/now?say=meal_slot_unknown");
    assert_eq!(sent(&calls, "POST", "/daily").len(), 4, "같은 것은 API 를 부르지 않는다");
    // 알림 글: 식단은 제목(날짜)을 넣지 않는다
    let html = request(s.served, "GET", "/now?did=ate&item=904", None, &served_headers()).text();
    assert!(html.contains("식단 적었습니다."), "{html}");

    // 봇의 기억은 봇 토큰 그대로, 출처 봇이 짐작함, 이름표는 토큰이 정한다
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = post(s.local, "/items", r#"{"text": "기억 절차 배포 전 검사"}"#, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["did"].as_str()), (200, Some("remembered")), "{}", r.text());
    let (auth, body) = sent(&calls, "POST", "/remember").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(bot.as_str()));
    assert_eq!((body["kind"].as_str(), body["source"].as_str(), body.get("actor")), (Some("절차"), Some("봇이 짐작함"), None));
    // 일정 화면의 넣기 칸처럼 `15:00~16:30` 도 시작과 끝 시각이다(전에는 종일 일정의 제목이 됐다)
    post(s.served, "/items", &format!("text={}&key=event003", enc("일정 내일 15:00~16:30 회의")), &form);
    assert_eq!(
        sent(&calls, "POST", "/capture").pop().unwrap().1["items"],
        json!([{"kind": "event", "title": "회의", "day": "2026-12-29", "starts_at": "15:00", "ends_at": "16:30"}])
    );
    // 못 읽는 시각은 넣지 않는다
    let n = sent(&calls, "POST", "/capture").len();
    let r = post(s.served, "/items", &format!("text={}&key=event004", enc("일정 23:00~01:00 야간")), &form);
    assert_eq!(location(&r), "/now?say=bad_range");
    assert_eq!(sent(&calls, "POST", "/capture").len(), n);
}

#[test]
fn find_line_goes_to_the_find_page() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let r = post(s.served, "/items", &format!("text={}&key=find0001", enc("?여행")), &form);
    assert_eq!(location(&r), "/find?q=%EC%97%AC%ED%96%89");
    let r = request(s.served, "GET", "/find.json?q=%EC%97%AC%ED%96%89", None, &served_headers());
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    // 맨 위 찾기 칸: 지금 찾는 말과 종류 칩(전체가 지금)
    let bar = &v["blocks"][0];
    assert_eq!((bar["role"].as_str(), bar["q"].as_str(), bar["action"].as_str()), (Some("find-bar"), Some("여행"), Some("/find")));
    let chips: Vec<(&str, bool)> =
        bar["chips"].as_array().unwrap().iter().map(|c| (c["code"].as_str().unwrap(), c["here"] == true)).collect();
    assert_eq!(chips, [("all", true), ("task", false), ("event", false), ("note", false)]);
    assert_eq!(bar["chips"][1]["href"], "/find?q=%EC%97%AC%ED%96%89&k=task");
    // 찾은 것: 점수 차례 그대로, 끝낸 일과 그만둔 일은 맨 아래 묶음
    let found = &v["blocks"][1];
    assert_eq!(found["section"], "found");
    let open: Vec<&Value> = found["groups"][0]["rows"].as_array().unwrap().iter().collect();
    let pick = |r: &Value| {
        (r["title"].as_str().unwrap().to_owned(), r["kind"].as_str().unwrap().to_owned(), r["href"].as_str().unwrap().to_owned())
    };
    assert_eq!(
        open.iter().map(|r| pick(r)).collect::<Vec<_>>(),
        [
            ("여행 숙소 알아보기".to_owned(), "task".to_owned(), "/items/702".to_owned()),
            ("여행 준비물".to_owned(), "note".to_owned(), "/items/701".to_owned()),
            ("여행 출발".to_owned(), "event".to_owned(), "/items/705".to_owned()),
        ],
        "제목은 새 화면의 항목으로"
    );
    assert_eq!(open[0]["meta"], json!(["12월 30일"]));
    assert_eq!(open[1]["body"], "여권, 충전기, 예시 우산");
    assert_eq!(open[2]["meta"], json!(["2027년 1월 2일 09:30"]), "일정은 날짜와 시각");
    let closed = &found["groups"][1];
    assert_eq!(closed["label"], "끝낸 일 1 | 그만둔 일 1");
    assert_eq!(closed["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["703", "704"]);
    assert!(closed["rows"].as_array().unwrap().iter().all(|r| r["kind"] == "task_done" && r["done"] == true));
    assert_eq!(found["more_href"], Value::Null, "다 보였다");
    // 뜻이 비슷한 것: 위에 없는 노트 하나(위에 있는 701·702 와 작업일지는 뺀다). .json 은 그 자리에 싣는다
    let near = &v["blocks"][2];
    assert_eq!(near["section"], "near");
    let rows = near["groups"][0]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{near}");
    assert_eq!((rows[0]["id"].as_str(), rows[0]["href"].as_str()), (Some("786"), Some("/items/786")));
    assert_eq!(rows[0]["meta"], json!(["생활 > 여행"]), "키보드에 없는 꺾쇠는 > 로");
    assert_eq!((rows[0]["kind"].as_str(), rows[0]["who"]["actor"].as_str()), (Some("note"), Some(BOT_ACTOR)));
    let md = request(s.served, "GET", "/find.md?q=%EC%97%AC%ED%96%89", None, &served_headers()).text();
    assert!(md.contains("## 뜻이 비슷한 것") && md.contains("[휴가 계획](/items/786)"), "{md}");
    assert!(md.contains("- 찾는 말: `GET /find?q=<찾는 말>` | 지금 찾는 말 여행"), "{md}");

    // 종류 칩: 할 일만(API 의 only). 뜻이 비슷한 것도 할 일만이라 없다
    let v = request(s.served, "GET", "/find.json?q=%EC%97%AC%ED%96%89&k=task", None, &served_headers()).json();
    assert_eq!(v["blocks"][0]["keep"], json!({"k": "task"}), "찾는 말을 바꿔도 고른 종류는 남는다");
    assert_eq!(v["blocks"][1]["groups"][0]["rows"].as_array().unwrap().len(), 1);
    assert_eq!(v["blocks"][1]["groups"][1]["rows"].as_array().unwrap().len(), 2);
    assert_eq!((v["blocks"][2]["section"].as_str(), v["blocks"][2]["empty"].as_str()), (Some("near"), Some("뜻이 비슷한 것이 없습니다")));
    assert!(!sent(&calls, "GET", "/items").is_empty());
    assert!(calls.lock().unwrap().iter().any(|(_, p, _, _)| p.starts_with("/items?kind=all&") && p.ends_with("&only=task")));
    assert!(
        calls.lock().unwrap().iter().any(|(_, p, _, _)| p == "/find?q=%EC%97%AC%ED%96%89+kind%3Atask&limit=20"),
        "뜻으로 찾기에도 종류를 거르기로 붙인다"
    );
    assert_eq!(request(s.served, "GET", "/find.json?q=a&k=log", None, &served_headers()).status, 404, "모르는 종류");

    // 찾은 것이 없을 때, 찾을 글이 없을 때, 거르기를 잘못 썼을 때, 없는 별일 때
    let v = request(s.served, "GET", "/find.json?q=zz", None, &served_headers()).json();
    assert_eq!((v["blocks"][1]["section"].as_str(), v["blocks"][1]["empty"].as_str()), (Some("found"), Some("찾은 것이 없습니다")));
    let v = request(s.served, "GET", "/find.json", None, &served_headers()).json();
    assert_eq!(v["blocks"][0]["chips"], json!([]), "찾을 글이 없으면 칩도 없다");
    assert!(v["blocks"][1]["empty"].as_str().unwrap().contains("tag:태그"), "거르기 쓰는 법");
    assert_eq!(v["blocks"].as_array().unwrap().len(), 2);
    let r = request(s.served, "GET", &format!("/find.json?q={}", enc("kind:log 여행")), None, &served_headers());
    assert_eq!(r.status, 200, "잘못 쓴 거르기는 거절 화면이 아니다");
    let v = r.json();
    assert!(v["blocks"][1]["empty"].as_str().unwrap().starts_with("거르기를 읽지 못했습니다"), "{v}");
    let v = request(s.served, "GET", &format!("/find.json?q={}", enc("area:없는별 여행")), None, &served_headers()).json();
    assert_eq!(v["blocks"][1]["empty"], "그 이름의 별이 없습니다");

    let html = request(s.served, "GET", "/find", None, &served_headers()).text();
    assert!(html.contains("data-role=\"capture\""), "찾기 화면에도 입력 칸");
    assert!(html.contains("data-role=\"find-bar\"") && html.contains("type=\"search\" name=\"q\""), "{html}");
    // 봇도 JSON 으로 받는다
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = post(s.local, "/items", r#"{"text": "?여행"}"#, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["goto"].as_str()), (200, Some("/find?q=%EC%97%AC%ED%96%89")));
}

/// 찾기 화면(HTML)은 뜻이 비슷한 것을 쪽이 뜬 뒤 조각으로 받는다. 줄이 없으면 빈 몸이다.
#[test]
fn find_page_loads_meaning_rows_later() {
    let (api, _, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let html = request(s.served, "GET", "/find?q=%EC%97%AC%ED%96%89", None, &served_headers()).text();
    assert!(html.contains(r#"data-role="find-near-later" hx-get="/find?q=%EC%97%AC%ED%96%89&amp;part=near" hx-trigger="load""#), "{html}");
    assert!(!html.contains("/items/786"), "뜻이 비슷한 것은 쪽에 바로 싣지 않는다");
    let part = request(s.served, "GET", "/find?q=%EC%97%AC%ED%96%89&part=near", None, &served_headers());
    assert_eq!(part.status, 200);
    let body = part.text();
    assert!(body.starts_with("<section") && body.contains("data-section=\"near\"") && body.contains("href=\"/items/786\""), "{body}");
    assert!(!body.contains("/items/701") && !body.contains("/items/787"), "위에 있는 것과 작업일지는 뺀다");
    let none = request(s.served, "GET", "/find?q=%EC%97%AC%ED%96%89&k=event&part=near", None, &served_headers()).text();
    assert_eq!(none, "", "줄이 없으면 빈 몸");
}

/// 찾은 것은 50개씩 더 보이고(API 는 200개씩 이어 받는다) 1000개가 끝이다.
#[test]
fn find_pages_by_fifty_up_to_a_thousand() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let q = enc("메모");
    let v = request(s.served, "GET", &format!("/find.json?q={q}"), None, &served_headers()).json();
    let found = &v["blocks"][1];
    assert_eq!(found["groups"][0]["rows"].as_array().unwrap().len(), 50);
    assert_eq!(found["more_href"].as_str(), Some(format!("/find?q={q}&n=100").as_str()));
    assert!(
        calls.lock().unwrap().iter().any(|(_, p, _, _)| p == &format!("/items?kind=all&q={q}&limit=51")),
        "하나 더 물어 더 있는지 안다"
    );
    let v = request(s.served, "GET", &format!("/find.json?q={q}&n=100"), None, &served_headers()).json();
    assert_eq!(v["blocks"][1]["groups"][0]["rows"].as_array().unwrap().len(), 100);
    calls.lock().unwrap().clear();
    let v = request(s.served, "GET", &format!("/find.json?q={q}&n=1000"), None, &served_headers()).json();
    assert_eq!(v["blocks"][1]["groups"][0]["rows"].as_array().unwrap().len(), 1000);
    assert_eq!(v["blocks"][1]["more_href"], Value::Null);
    assert_eq!(
        (v["blocks"][2]["role"].as_str(), v["blocks"][2]["code"].as_str()),
        (Some("notice"), Some("find_cap")),
        "끝에 닿으면 좁히라는 말"
    );
    let asked: Vec<String> = calls.lock().unwrap().iter().map(|(_, p, _, _)| p.clone()).filter(|p| p.starts_with("/items?")).collect();
    assert_eq!(
        asked,
        [
            format!("/items?kind=all&q={q}&limit=200"),
            format!("/items?kind=all&q={q}&limit=200&offset=200"),
            format!("/items?kind=all&q={q}&limit=200&offset=400"),
            format!("/items?kind=all&q={q}&limit=200&offset=600"),
            format!("/items?kind=all&q={q}&limit=200&offset=800"),
            format!("/items?kind=all&q={q}&limit=1&offset=1000"),
        ]
    );
}
