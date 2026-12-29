//! 제안 하나(`/proposals/{id}`, 화면 11)와 항목 화면의 봇 제안 여백 시험: 세 형식, 종류마다 바뀔 값, 받아들이기·고쳐서·
//! 그대로 두기·나중에(사람만, 주인 토큰), 판이 다르면 거절, 끝난 제안, 봇이 제안 남기기. 예시 자료는 지어낸 것이다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn post(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), headers)
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

/// API 의 고르기 부름(경로, Authorization, 본문).
fn decides(calls: &Calls) -> Vec<(String, Option<String>, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == "POST" && p.starts_with("/proposals/"))
        .map(|(_, p, a, b)| (p.clone(), a.clone(), b.clone()))
        .collect()
}

fn page(port: u16, path: &str) -> Value {
    request(port, "GET", path, None, &served_headers()).json()
}

fn waiting_ids(v: &Value) -> Vec<String> {
    let w = v["blocks"].as_array().unwrap().iter().find(|b| b["section"] == "waiting").unwrap();
    w["groups"][0]["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn proposal_page_in_three_formats_for_each_kind() {
    let (api, _, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 기억: 그 기억이 곧 제안이다
    let v = page(s.served, "/proposals/501.json");
    let p = &v["blocks"][0];
    assert_eq!((p["role"].as_str(), p["kind"].as_str(), p["live"].as_bool()), (Some("proposal"), Some("memory"), Some(true)));
    assert_eq!(p["change"]["title"], "주간 회의는 화요일 오전");
    assert_eq!(p["who"]["actor"], "helper");
    assert_eq!(p["time"], "12:40");
    assert_eq!(p["item"]["href"], format!("/items/{MEMORY_ID}"));
    let names: Vec<&str> = p["actions"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["accept", "later", "reject"]);
    assert_eq!(p["actions"][0]["fields"], json!({"v": "1", "back": "/proposals/501"}));
    assert_eq!(p["fix"]["send"], json!(["c.title", "c.body"]));
    // 태그: 더할 것, 까닭, 대상
    let p = &page(s.served, "/proposals/502.json")["blocks"][0];
    assert_eq!((p["change"]["add"].clone(), p["why"].as_str()), (json!(["여행"]), Some("지난달 여행 노트와 같은 이야기입니다.")));
    assert_eq!((p["time"].as_str(), p["item"]["title"].as_str()), (Some("어제"), Some("아침 생각")));
    // 본문 한 곳: 앞뒤 글과 지울 글·넣을 글
    let p = &page(s.served, "/proposals/503.json")["blocks"][0];
    assert_eq!((p["change"]["find"].as_str(), p["change"]["replace"].as_str()), (Some("**예시** 글"), Some("**보기** 글")));
    assert!(
        p["change"]["before"].as_str().unwrap().ends_with("오늘은 ") && p["change"]["after"].as_str().unwrap().starts_with("입니다."),
        "{p}"
    );
    // 칸: 지금과 바뀐 뒤
    let p = &page(s.served, "/proposals/504.json")["blocks"][0];
    assert_eq!(p["change"]["fields"], json!([{"name": "날짜", "now": "", "next": "2026-12-30"}]));
    let p = &page(s.served, "/proposals/505.json")["blocks"][0];
    assert_eq!(p["change"]["fields"], json!([{"name": "저녁", "now": "", "next": "국수"}]));
    assert_eq!(p["fix"]["send"], json!(["c.props.저녁"]));

    // HTML: 묻는 것, 바뀔 값, 주 단추, 고쳐서 링크, 나머지 단추
    let html = request(s.served, "GET", "/proposals/503", None, &served_headers()).text();
    assert!(html.contains("data-role=\"proposal\" data-id=\"503\" data-kind=\"text\""), "{html}");
    assert!(html.contains("<h1>본문 한 곳을 바꿀까요?</h1>"), "{html}");
    assert!(html.contains("data-role=\"proposal-change\""));
    assert!(html.contains("<del><span class=\"vh\">지울 글</span>**예시** 글</del>"), "{html}");
    assert!(html.contains("href=\"/proposals/503?edit=1\" data-role=\"proposal-fix-open\""), "{html}");
    for a in ["accept", "later", "reject"] {
        assert!(html.contains(&format!("data-action=\"{a}\"")), "{a}");
    }
    assert!(html.contains("rel=\"alternate\" type=\"application/json\" href=\"/proposals/503.json\""));
    let html = request(s.served, "GET", "/proposals/504", None, &served_headers()).text();
    assert!(html.contains("<th scope=\"row\">날짜</th><td></td><td><b>2026-12-30</b></td>"), "{html}");
    // 고쳐서: 같은 받아들이기 길에 c. 칸
    let html = request(s.served, "GET", "/proposals/502?edit=1", None, &served_headers()).text();
    assert!(html.contains("data-role=\"proposal-fix\""), "{html}");
    assert!(html.contains("action=\"/proposals/502/accept\""), "{html}");
    assert!(html.contains("name=\"c.add\" value=\"여행\""), "{html}");

    // .md: 묻는 것, 대상, 동작
    let md = request(s.served, "GET", "/proposals/502.md", None, &served_headers()).text();
    assert!(md.contains("## 태그를 바꿀까요? | #502"), "{md}");
    assert!(md.contains("대상: [아침 생각](/items/301) v1"), "{md}");
    assert!(md.contains("- #여행 더하기"), "{md}");
    assert!(md.contains("- 받아들이기: `POST /proposals/502/accept` v=1 back=/proposals/502 (사람만)"), "{md}");

    // 봇과 이 맥 안 문은 보기만: 고를 단추가 없다
    let bot = format!("Bearer {BOT_TOKEN}");
    let v = request(s.local, "GET", "/proposals/502.json", None, &[("Authorization", &bot)]).json();
    assert_eq!((v["blocks"][0]["actions"].as_array().map(Vec::len), v["blocks"][0]["fix"].is_null()), (Some(0), true));
    let html = request(s.local, "GET", "/proposals/502", None, &[]).text();
    assert!(!html.contains("data-action=\"accept\"") && !html.contains("proposal-fix-open"), "{html}");
    // 없는 제안
    assert_eq!(request(s.served, "GET", "/proposals/999.json", None, &served_headers()).status, 404);
}

#[test]
fn human_accepts_fixes_rejects_and_defers() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    // 지금 선의 기다림: 오래된 것부터 다섯, 받아들이기는 그 항목의 판을 싣는다
    let v = request(s.served, "GET", "/now.json", None, &served_headers()).json();
    assert_eq!(waiting_ids(&v), ["501", "502", "503", "504", "505"]);
    let w = v["blocks"].as_array().unwrap().iter().find(|b| b["section"] == "waiting").unwrap();
    let first = &w["groups"][0]["rows"][0];
    assert_eq!((first["title"].as_str(), first["href"].as_str()), (Some("주간 회의는 화요일 오전"), Some("/proposals/501")));
    assert_eq!(w["groups"][0]["rows"][1]["title"], "#여행 더하기");
    assert_eq!(w["groups"][0]["rows"][1]["meta"], json!(["아침 생각"]));
    assert_eq!(w["groups"][0]["rows"][3]["actions"][0]["fields"], json!({"v": "3"}));

    // 받아들이기: 주인 토큰, 주인 이름표, 읽은 판. 지금 선으로 돌아가 알린다
    let r = post(s.served, "/proposals/502/accept", "v=1&back=%2Fproposals%2F502", &form);
    assert_eq!(location(&r), "/now?did=accepted&item=301");
    let (path, auth, body) = decides(&calls).pop().unwrap();
    assert_eq!((path.as_str(), auth.as_deref()), ("/proposals/accept", Some(format!("Bearer {OWNER_TOKEN}").as_str())));
    assert_eq!(body, json!({"id": 502, "actor": "user", "version": 1}));
    assert_eq!(page(s.served, "/items/301.json")["blocks"][0]["meta"], json!(["#생각 #여행"]));
    let html = request(s.served, "GET", "/now?did=accepted&item=301", None, &served_headers()).text();
    assert!(html.contains("data-code=\"accepted\"") && html.contains("제안을 받아들였습니다."), "{html}");
    // 끝난 제안은 상태 한 줄만, 다시 고르면 거절
    let v = page(s.served, "/proposals/502.json");
    assert_eq!((v["blocks"][0]["status"].as_str(), v["blocks"][0]["actions"].as_array().map(Vec::len)), (Some("accepted"), Some(0)));
    let r = post(s.served, "/proposals/502/accept", "v=2&back=%2Fproposals%2F502", &form);
    assert_eq!(location(&r), "/proposals/502?say=proposal_closed");
    assert!(
        request(s.served, "GET", "/proposals/502?say=proposal_closed", None, &served_headers()).text().contains("이미 고른 제안입니다.")
    );

    // 그사이 노트가 바뀌었으면(판 1 -> 2) 받아들이지 않고 그 제안 화면으로 돌아간다
    let r = post(s.served, "/proposals/503/accept", "v=1&back=%2Fproposals%2F503", &form);
    assert_eq!(location(&r), "/proposals/503?say=version_conflict");
    // 고쳐서: 넣을 글을 사람이 고친 값으로
    let r = post(s.served, "/proposals/503/accept", &format!("v=2&back=%2Fproposals%2F503&c.replace={}", enc("**고친** 글")), &form);
    assert_eq!(location(&r), "/now?did=accepted&item=301");
    assert_eq!(decides(&calls).pop().unwrap().2["change"], json!({"replace": "**고친** 글"}));
    assert!(page(s.served, "/items/301.json")["blocks"][0]["body"].as_str().unwrap().contains("오늘은 **고친** 글입니다."));

    // 할 일 날짜 고쳐서: 낱말 날짜도 읽는다. 틀린 날짜는 친 글을 둔 채 양식을 다시 그린다
    let r = post(s.served, "/proposals/504/accept", &format!("v=3&back=%2Fproposals%2F504&c.day={}", enc("언젠가")), &form);
    assert_eq!(r.status, 422);
    let html = r.text();
    assert!(html.contains("data-code=\"bad_day\"") && html.contains("name=\"c.day\" value=\"언젠가\""), "{html}");
    let r = post(s.served, "/proposals/504/accept", &format!("v=3&back=%2Fproposals%2F504&c.day={}", enc("2026-12-31")), &form);
    assert_eq!(location(&r), "/now?did=accepted&item=201");
    assert_eq!(decides(&calls).pop().unwrap().2["change"], json!({"day": "2026-12-31"}));
    // 할 일의 날짜는 자세히 칸에 보인다
    let plan = &page(s.served, "/items/201.json")["blocks"][0]["plan"];
    assert_eq!(plan.as_array().unwrap().iter().find(|p| p["key"] == "day").unwrap()["value"], "12월 31일 목요일");

    // 기억 고쳐서 받아들이기: 제목을 바꾸고 확인필요를 뗀다
    let r = post(
        s.served,
        "/proposals/501/accept",
        &format!("v=1&c.title={}&c.body={}", enc("주간 회의는 화요일 10시"), enc("주간 회의가 화요일 오전으로 바뀌었다고 들었습니다.")),
        &form,
    );
    assert_eq!(location(&r), format!("/now?did=accepted&item={MEMORY_ID}"));
    assert_eq!(decides(&calls).pop().unwrap().2["change"], json!({"title": "주간 회의는 화요일 10시"}), "본문은 같아서 보내지 않는다");
    let it = &page(s.served, &format!("/items/{MEMORY_ID}.json"))["blocks"][0];
    assert_eq!((it["title"].as_str(), it["meta"].clone()), (Some("주간 회의는 화요일 10시"), json!(["#지식"])));

    // 나중에: 내일 아침까지 기다림에서 빠진다. 그대로 두기: 항목은 그대로
    let r = post(s.served, "/proposals/505/later", "", &form);
    assert_eq!(location(&r), "/now?did=later&item=311");
    let v = request(s.served, "GET", "/now.json", None, &served_headers()).json();
    assert!(waiting_ids(&v).is_empty(), "{:?}", waiting_ids(&v));
    assert_eq!(v["blocks"][1]["waiting"], 0);
    assert!(page(s.served, "/proposals/505.json")["blocks"][0]["later"].as_bool().unwrap());
    let r = post(s.served, "/proposals/505/reject", "", &form);
    assert_eq!(location(&r), "/now?did=rejected&item=311");
    assert_eq!(page(s.served, "/items/311.json")["blocks"][0]["version"], "2", "그대로 두면 식단은 그대로");

    // 받아들이기는 판이 꼭 있어야 하고, JSON 으로도 답한다
    let mut j = served_headers();
    j.extend([("Origin", "https://mac.example:8769"), ("Accept", "application/json")]);
    let r = post(s.served, "/proposals/505/accept", "", &j);
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("bad_form")));
    // 다른 곳에서 꾸민 양식과 이 맥 안 문은 못 고른다
    let n = decides(&calls).len();
    let mut evil = served_headers();
    evil.push(("Origin", "https://evil.example"));
    assert_eq!(post(s.served, "/proposals/503/reject", "", &evil).status, 403);
    assert_eq!(post(s.local, "/proposals/503/reject", "", &[("Origin", &format!("http://127.0.0.1:{}", s.local))]).status, 403);
    assert_eq!(decides(&calls).len(), n);
}

#[test]
fn item_page_shows_open_proposals_in_the_margin() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let v = page(s.served, "/items/301.json");
    let rows = v["blocks"][0]["proposals"].as_array().unwrap();
    let ids: Vec<&str> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["502", "503"]);
    let names: Vec<&str> = rows[0]["actions"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["accept", "reject"], "여백에는 나중에가 없다");
    assert_eq!(rows[0]["actions"][0]["fields"], json!({"v": "1", "back": "/items/301"}));
    assert!(rows[0]["meta"].as_array().unwrap().is_empty(), "여백은 대상 이름을 다시 쓰지 않는다");
    let html = request(s.served, "GET", "/items/301", None, &served_headers()).text();
    // 넓은 화면은 노트 목록 | 노트 두 칸이 맡는다(여백은 내용 칸 안에서, 칸이 넓으면 본문 옆)
    assert!(html.contains("<body class=\"tri pair\""), "{html}");
    assert!(html.contains("data-role=\"margin\""), "{html}");
    assert!(html.contains("href=\"/proposals/502\""), "{html}");
    let md = request(s.served, "GET", "/items/301.md", None, &served_headers()).text();
    assert!(md.contains("### 봇 제안") && md.contains("#여행 더하기"), "{md}");
    // 고치는 중에는 여백을 접는다. 제안이 없는 항목은 넓히지 않는다
    assert!(!request(s.served, "GET", "/items/301?edit=1", None, &served_headers()).text().contains("data-role=\"margin\""));
    let html = request(s.served, "GET", "/items/302", None, &served_headers()).text();
    assert!(!html.contains("data-role=\"margin\"") && !html.contains("class=\"wide\""), "{html}");

    // 여백에서 받아들이면 그 항목 화면으로 돌아온다
    let r = post(s.served, "/proposals/502/accept", "v=1&back=%2Fitems%2F301", &served_form());
    assert_eq!(location(&r), "/items/301?did=accepted");
    assert_eq!(decides(&calls).pop().unwrap().2["version"], 1);
    let html = request(s.served, "GET", "/items/301?did=accepted", None, &served_headers()).text();
    assert!(html.contains("data-code=\"accepted\""), "{html}");
    let v = page(s.served, "/items/301.json");
    assert_eq!(v["blocks"][0]["proposals"].as_array().unwrap().len(), 1);
    // 여백에서 거절되면 그 항목 화면으로 알림
    let r = post(s.served, "/proposals/503/accept", "v=1&back=%2Fitems%2F301", &served_form());
    assert_eq!(location(&r), "/items/301?say=version_conflict");
    // 돌아갈 곳은 그 항목·제안 화면만(다른 곳은 지금 선)
    let r = post(s.served, "/proposals/503/accept", "v=1&back=https%3A%2F%2Fevil.example", &served_form());
    assert_eq!(location(&r), "/now?say=version_conflict");
}

#[test]
fn bots_leave_proposals_through_the_web() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let h = [
        ("Authorization", format!("Bearer {BOT_TOKEN}")),
        ("Content-Type", "application/json".to_owned()),
        ("Accept", "application/json".to_owned()),
    ];
    let h: Vec<(&str, &str)> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let body =
        json!({"item_id": "301", "kind": "tags", "change": {"add": ["예시"]}, "why": "비슷한 글에 붙어 있음", "key": "abcdef0123456789"});
    let r = post(s.local, "/proposals", &body.to_string(), &h);
    assert_eq!(r.status, 200, "{}", r.text());
    let out = r.json();
    let pid = out["proposal"]["id"].as_str().unwrap().to_owned();
    assert_eq!((out["did"].as_str(), out["proposal"]["href"].as_str()), (Some("proposed"), Some(format!("/proposals/{pid}").as_str())));
    let (_, _, auth, sent) = calls.lock().unwrap().iter().rev().find(|(m, p, _, _)| m == "POST" && p == "/proposals").cloned().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {BOT_TOKEN}").as_str()), "봇은 자기 토큰으로");
    assert_eq!(
        sent,
        json!({"item_id": 301, "kind": "tags", "change": {"add": ["예시"]}, "source_key": "web:abcdef0123456789", "why": "비슷한 글에 붙어 있음"})
    );
    let v = request(s.local, "GET", &format!("/proposals/{pid}.json"), None, &[("Authorization", h[0].1)]).json();
    assert_eq!(v["blocks"][0]["change"]["add"], json!(["예시"]));
    // 틀린 제안
    for (body, status, why) in [
        (json!({"item_id": "301", "kind": "tags", "change": "x"}), 400, "bad_form"),
        (json!({"item_id": "301", "kind": "memory", "change": {}}), 400, "bad_form"),
        (json!({"item_id": "301", "kind": "text", "change": {"find": "없는 글", "replace": "x"}}), 409, "text_not_found"),
        (json!({"item_id": "999", "kind": "tags", "change": {"add": ["x"]}}), 404, "not_found"),
    ] {
        let r = post(s.local, "/proposals", &body.to_string(), &h);
        assert_eq!((r.status, r.json()["error"].as_str()), (status, Some(why)), "{body}");
    }
}
