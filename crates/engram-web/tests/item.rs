//! 항목 화면(`/items/{id}`) 시험: 세 형식, 본문 그리기, 고치기(제목, 본문, 날짜, 틀 칸), 거절 뒤 친 글 지키기,
//! 봇과 노트 본문, 긴 본문. 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn post(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), headers)
}

fn puts(calls: &Calls) -> Vec<(Option<String>, Value)> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "PUT" && p == "/item").map(|(_, _, a, b)| (a.clone(), b.clone())).collect()
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

fn bot_json() -> Vec<(&'static str, String)> {
    vec![
        ("Authorization", format!("Bearer {BOT_TOKEN}")),
        ("Content-Type", "application/json".to_owned()),
        ("Accept", "application/json".to_owned()),
    ]
}

fn bot_post(port: u16, path: &str, body: &Value) -> Resp {
    let h = bot_json();
    let h: Vec<(&str, &str)> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
    post(port, path, &body.to_string(), &h)
}

#[test]
fn note_page_in_three_formats() {
    let (api, _, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let html = request(s.served, "GET", "/items/301", None, &served_headers()).text();
    assert!(html.contains("data-role=\"item\" data-id=\"301\" data-kind=\"note\" data-version=\"1\""), "{html}");
    assert!(html.contains("<h1>아침 생각</h1>"), "{html}");
    let body = html.split("data-role=\"item-body\"").nth(1).expect("본문");
    assert!(body.contains("<strong>예시</strong>"), "마크다운을 그린다: {body}");
    assert!(!body.contains("아침 생각"), "제목과 같은 첫 줄은 본문에서 다시 그리지 않는다: {body}");
    assert!(body.contains("href=\"https://old.example:8769/file/3\""), "안쪽 주소는 옛 화면으로: {body}");
    assert!(html.contains("href=\"/items/301?edit=1\" data-role=\"action\" data-action=\"edit\""), "고치기 단추");
    assert!(html.contains("href=\"https://old.example:8769/item/301\""), "옛 화면에서 열기");
    assert!(html.contains("rel=\"alternate\" type=\"text/markdown\" href=\"/items/301.md\""), "{html}");
    assert!(!html.contains("<textarea"), "고치기를 누르기 전에는 글자 칸이 없다");

    let md = request(s.served, "GET", "/items/301.md", None, &served_headers()).text();
    assert!(md.contains("## 노트 | 아침 생각 | #301 | v1"), "{md}");
    assert!(md.contains(NOTE_BODY.trim_end()), "봇에게는 원문: {md}");
    assert!(md.contains("- 고치기: `POST /items/301` v=1"), "{md}");

    let v = request(s.served, "GET", "/items/301.json", None, &served_headers()).json();
    let it = &v["blocks"][0];
    assert_eq!((it["role"].as_str(), it["id"].as_str(), it["kind"].as_str()), (Some("item"), Some("301"), Some("note")));
    assert_eq!(it["body"], NOTE_BODY);
    assert_eq!(it["edit"]["path"], "/items/301");
    assert_eq!(it["edit"]["fields"], json!({"v": "1"}));
    assert_eq!(it["edit"]["send"], json!(["v", "title", "body"]));
    assert_eq!(v["actions"].as_array().unwrap().iter().find(|a| a["name"] == "edit").unwrap()["ready"], true);

    // 이 맥 안 문은 보기만: 고치기 없음
    let html = request(s.local, "GET", "/items/301", None, &[]).text();
    assert!(html.contains("data-role=\"item-body\"") && !html.contains("data-action=\"edit\""), "{html}");
    let v = request(s.local, "GET", "/items/301.json", None, &[]).json();
    assert_eq!(v["blocks"][0]["edit"], Value::Null);

    // 없는 항목, 숫자가 아닌 주소
    let r = request(s.served, "GET", "/items/999", None, &served_headers());
    assert_eq!(r.status, 404, "{}", r.text());
    let r = request(s.served, "GET", "/items/abc", None, &served_headers());
    assert_eq!(r.status, 404);

    // 지금 선과 찾기의 제목은 이 화면으로 잇는다
    let v = request(s.served, "GET", "/now.json", None, &served_headers()).json();
    let rows: Vec<&Value> = v["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["groups"].as_array().into_iter().flatten())
        .flat_map(|g| g["rows"].as_array().unwrap())
        .collect();
    let task = rows.iter().find(|r| r["id"] == "201").expect("할 일 201");
    assert_eq!(task["href"], "/items/201");
    let props: Vec<&&Value> = rows.iter().filter(|r| r["kind"] == "proposal").collect();
    assert!(!props.is_empty() && props.iter().all(|r| r["href"].as_str().unwrap().starts_with("/proposals/")), "제안 줄은 제안 화면으로");
}

#[test]
fn human_edits_a_note_and_keeps_typed_text_on_refusal() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let html = request(s.served, "GET", "/items/301?edit=1", None, &served_headers()).text();
    assert!(html.contains("data-role=\"item-edit\""), "{html}");
    assert!(html.contains("name=\"title\" value=\"아침 생각\""), "{html}");
    assert!(html.contains("<textarea class=\"area\" name=\"body\""), "{html}");

    let r = post(s.served, "/items/301", &format!("v=1&title={}&body={}", enc("새 생각"), enc("# 새 생각\r\n\r\n고친 글")), &form);
    assert_eq!(location(&r), "/items/301?did=saved");
    let (auth, body) = puts(&calls).pop().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(body["changes"], json!({"title": "새 생각", "body": "# 새 생각\n\n고친 글"}), "줄바꿈은 \\n 으로");
    assert_eq!(
        (body["expected_version"].as_i64(), body["whole_body"].as_bool(), body["actor"].as_str()),
        (Some(1), Some(true), Some("user"))
    );
    let html = request(s.served, "GET", "/items/301?did=saved", None, &served_headers()).text();
    assert!(html.contains("data-role=\"toast\" data-code=\"saved\"") && html.contains("data-version=\"2\""), "{html}");

    // 같은 값이면 보내지 않는다
    let n = puts(&calls).len();
    let r = post(s.served, "/items/301", &format!("v=2&title={}&body={}", enc("새 생각"), enc("# 새 생각\n\n고친 글")), &form);
    assert_eq!(location(&r), "/items/301?did=unchanged");
    assert_eq!(puts(&calls).len(), n);

    // 옛 판으로 보내면 거절하고 친 글을 그대로 둔 양식을 다시 그린다
    let r = post(s.served, "/items/301", &format!("v=1&title={}&body={}", enc("새 생각"), enc("잃으면 안 되는 글")), &form);
    assert_eq!(r.status, 409);
    let html = r.text();
    assert!(html.contains("data-code=\"version_conflict\"") && html.contains("잃으면 안 되는 글</textarea>"), "{html}");
    assert!(html.contains("name=\"v\" value=\"2\""), "다시 그린 양식은 새 판");
    assert_eq!(puts(&calls).len(), n);

    // 빈 제목
    let r = post(s.served, "/items/301", "v=2&title=+&body=x", &form);
    assert_eq!(r.status, 422);
    assert!(r.text().contains("data-code=\"empty_title\""));

    // 다른 곳에서 꾸민 양식, 보기만 문
    let mut evil = served_headers();
    evil.push(("Origin", "https://evil.example"));
    assert_eq!(post(s.served, "/items/301", "v=2&title=x", &evil).status, 403);
    assert_eq!(post(s.local, "/items/301", "v=2&title=x", &[("Origin", &format!("http://127.0.0.1:{}", s.local))]).status, 403);
    assert_eq!(puts(&calls).len(), n);
}

#[test]
fn meal_fields_and_task_dates() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    // 식단 노트: 틀 칸이 양식 칸으로
    let html = request(s.served, "GET", "/items/311?edit=1", None, &served_headers()).text();
    assert!(html.contains("name=\"f.점심\" value=\"비빔밥\""), "{html}");
    let html = request(s.served, "GET", "/items/311", None, &served_headers()).text();
    assert!(html.contains("<dt>아침</dt><dd>토스트</dd>"), "{html}");

    let r = post(s.served, "/items/311", &format!("v=2&title={}&f.{}={}", enc("식단 2026-12-28"), enc("점심"), enc("김밥")), &form);
    assert_eq!(location(&r), "/items/311?did=saved");
    let (_, body) = puts(&calls).pop().unwrap();
    assert_eq!(body["changes"], json!({"props": {"아침": "토스트", "점심": "김밥"}}));
    assert!(body.get("whole_body").is_none(), "본문을 안 보내면 whole_body 도 없다");
    // 비우면 그 칸을 뺀다
    let r = post(s.served, "/items/311", &format!("v=3&f.{}=", enc("아침")), &form);
    assert_eq!(location(&r), "/items/311?did=saved");
    assert_eq!(puts(&calls).pop().unwrap().1["changes"], json!({"props": {"점심": "김밥"}}));
    // 없는 칸은 받지 않는다
    let r = post(s.served, "/items/311", &format!("v=4&f.{}=x", enc("간식")), &form);
    assert_eq!(r.status, 422);
    assert!(r.text().contains("data-code=\"bad_field\""));

    // 할 일: 제목과 날짜(낱말도 받는다)
    let html = request(s.served, "GET", "/items/201?edit=1", None, &served_headers()).text();
    assert!(html.contains("name=\"day\" value=\"\""), "{html}");
    let r = post(s.served, "/items/201", &format!("v=3&title={}&day={}", enc("보고서 보내기"), enc("내일")), &form);
    assert_eq!(location(&r), "/items/201?did=saved");
    assert_eq!(puts(&calls).pop().unwrap().1["changes"], json!({"title": "보고서 보내기", "day": "2026-12-29"}));
    let r = post(s.served, "/items/201", &format!("v=4&day={}", enc("언젠가")), &form);
    assert_eq!(r.status, 422);
    assert!(r.text().contains("data-code=\"bad_day\""));
    // 날짜를 비우면 날짜 없음
    let r = post(s.served, "/items/201", "v=4&day=", &form);
    assert_eq!(location(&r), "/items/201?did=saved");
    assert_eq!(puts(&calls).pop().unwrap().1["changes"], json!({"day": null}));
}

#[test]
fn bots_edit_fields_but_not_note_bodies() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let h = bot_json();
    let h: Vec<(&str, &str)> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let v = request(s.local, "GET", "/items/301.json", None, &h).json();
    assert_eq!(v["blocks"][0]["edit"]["body_off"], "bot_note_body");
    assert_eq!(v["blocks"][0]["edit"]["send"], json!(["v", "title"]));

    let r = bot_post(s.local, "/items/301", &json!({"v": "1", "body": "봇이 고친 본문"}));
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("bot_note_body")));
    assert!(puts(&calls).is_empty());
    let r = bot_post(s.local, "/items/301", &json!({"v": "1", "title": "봇이 고친 제목"}));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!((r.json()["did"].as_str(), r.json()["item"]["version"].as_str()), (Some("saved"), Some("2")));
    let (auth, body) = puts(&calls).pop().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {BOT_TOKEN}").as_str()));
    assert_eq!((body["said_by"].as_str(), body.get("actor")), (Some("bot"), None));
    // 할 일 본문은 봇도 고친다
    let r = bot_post(s.local, "/items/202", &json!({"v": "2", "body": "챙길 것: 예시 서류"}));
    assert_eq!(r.status, 200, "{}", r.text());

    // 긴 본문: 앞부분만 보이고 본문은 고치지 않는다
    let html = request(s.served, "GET", "/items/302?edit=1", None, &served_headers()).text();
    assert!(!html.contains("<textarea") && html.contains("name=\"title\""), "{html}");
    let v = request(s.served, "GET", "/items/302.json", None, &served_headers()).json();
    assert_eq!((v["blocks"][0]["long"].as_bool(), v["blocks"][0]["edit"]["body_off"].as_str()), (Some(true), Some("body_long")));
    let r = post(s.served, "/items/302", "v=4&body=x", &served_form());
    assert_eq!(r.status, 422);
    assert!(r.text().contains("data-code=\"body_long\""));
}
