//! 항목 화면(`/items/{id}`) 시험: 세 형식, 본문 그리기, 고치기(제목, 본문, 날짜, 틀 칸), 거절 뒤 친 글 지키기,
//! 봇과 노트 본문, 긴 본문, 할 일·일정 자세히(앞일·뒷일, 끝 시각, 끝 날, 반복, 프로젝트). 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다.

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
    // 본문 뒤에는 넓은 화면 곁(지금 선)이 붙으니 그 앞까지만 본다
    let body = html.split("data-role=\"item-body\"").nth(1).expect("본문").split("data-col=\"line\"").next().unwrap();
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

fn plan_of(v: &Value) -> Vec<(String, String)> {
    v["blocks"][0]["plan"]
        .as_array()
        .expect("자세히 칸")
        .iter()
        .map(|p| (p["key"].as_str().unwrap().to_owned(), p["value"].as_str().unwrap().to_owned()))
        .collect()
}

#[test]
fn task_and_event_details_in_three_formats() {
    let (api, _, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let page = |p: &str| request(s.served, "GET", p, None, &served_headers());

    // 할 일: 상태, 프로젝트, 앞일(이 일이 기다리는 일), 뒷일(이 일을 기다리는 일). 관련 연결은 앞일이 아니다
    let v = page("/items/201.json").json();
    let task = &v["blocks"][0];
    assert_eq!(
        plan_of(&v),
        [("status", "할 일"), ("project", "예시 프로젝트"), ("before", ""), ("after", "")].map(|(k, v)| (k.to_owned(), v.to_owned()))
    );
    assert_eq!(task["plan"][2]["links"], json!([{"title": "서류 챙기기", "href": "/items/202", "done": false}]));
    assert_eq!(task["plan"][3]["links"], json!([{"title": "견적 답 기다리기", "href": "/items/203", "done": false}]));
    assert_eq!(task["meta"], json!([]), "할 일의 날짜와 프로젝트는 둘째 줄에 다시 적지 않는다");
    assert_eq!(task["edit"]["send"], json!(["v", "title", "body", "day", "repeat", "project"]));
    let html = page("/items/201").text();
    let plan = html.split("data-role=\"plan\"").nth(1).expect("자세히 칸").split("</dl>").next().unwrap();
    assert!(plan.contains("data-key=\"before\"") && plan.contains("<a href=\"/items/202\">서류 챙기기</a>"), "{plan}");
    assert!(!plan.contains("/items/301"), "관련 연결은 자세히 칸에 없다: {plan}");
    let md = page("/items/201.md").text();
    assert!(md.contains("- 앞일: [서류 챙기기](/items/202.md)\n") && md.contains("- 뒷일: [견적 답 기다리기](/items/203.md)\n"), "{md}");
    assert!(md.contains("| v, title, body, day, repeat, project"), "{md}");

    // 일정: 날짜, 시각(시작과 끝), 반복, 프로젝트, 함께하는 사람과 장소
    let v = page("/items/401.json").json();
    assert_eq!(
        plan_of(&v),
        [
            ("day", "내일"),
            ("time", "10:00 - 11:00"),
            ("repeat", "매주 화"),
            ("project", "예시 프로젝트"),
            ("with", "예시 사람, 예시 회의실")
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
    );
    assert_eq!(v["blocks"][0]["edit"]["send"], json!(["v", "title", "body", "day", "start", "end", "end_day", "repeat", "project"]));
    let md = page("/items/401.md").text();
    assert!(md.contains("- 시각: 10:00 - 11:00\n- 반복: 매주 화\n"), "{md}");

    // 노트에는 자세히 칸이 없다
    let v = page("/items/301.json").json();
    assert_eq!(v["blocks"][0]["plan"], json!([]));
    assert!(!page("/items/301").text().contains("data-role=\"plan\""));
}

#[test]
fn event_end_repeat_and_project_edits() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let html = request(s.served, "GET", "/items/401?edit=1", None, &served_headers()).text();
    for (k, v) in [("start", "10:00"), ("end", "11:00"), ("end_day", ""), ("repeat", "매주 화"), ("project", "예시 프로젝트")] {
        assert!(html.contains(&format!("name=\"{k}\" value=\"{v}\"")), "{k}: {html}");
    }

    // 끝 시각, 반복(뺀 날은 옮긴다), 프로젝트 비우기(null)
    let r = post(s.served, "/items/401", &format!("v=2&end=11:30&repeat={}&project=", enc("매주 화 목")), &form);
    assert_eq!(location(&r), "/items/401?did=saved");
    assert_eq!(
        puts(&calls).pop().unwrap().1["changes"],
        json!({"ends_at": "11:30", "repeat": {"every": "week", "days": [2, 4], "skip": ["2027-01-05"]}, "project": null})
    );
    // 지금 규칙을 글로 쓴 것과 같으면 보내지 않는다
    let r = post(s.served, "/items/401", &format!("v=3&repeat={}&end=11:30", enc("매주 화목")), &form);
    assert_eq!(location(&r), "/items/401?did=unchanged");

    // 못 읽는 반복, 끝이 시작보다 앞섬: 보내지 않고 친 글을 둔 채 다시 그린다
    let n = puts(&calls).len();
    let r = post(s.served, "/items/401", &format!("v=3&repeat={}", enc("가끔")), &form);
    assert_eq!(r.status, 422);
    let html = r.text();
    assert!(html.contains("data-code=\"bad_repeat\"") && html.contains("name=\"repeat\" value=\"가끔\""), "{html}");
    let r = post(s.served, "/items/401", "v=3&end=09:00", &form);
    assert!(r.status == 422 && r.text().contains("data-code=\"bad_range\""));
    let r = post(s.served, "/items/401", "v=3&end_day=2026-12-28", &form);
    assert!(r.status == 422 && r.text().contains("data-code=\"bad_range\""));
    assert_eq!(puts(&calls).len(), n, "거절한 양식은 API 에 보내지 않는다");

    // 여러 날 일정은 끝 시각이 시작 시각보다 앞서도 된다
    let r = post(s.served, "/items/401", "v=3&end_day=2026-12-30&end=09:00", &form);
    assert_eq!(location(&r), "/items/401?did=saved");
    assert_eq!(puts(&calls).pop().unwrap().1["changes"], json!({"ends_at": "09:00", "end_day": "2026-12-30"}));
    let v = request(s.served, "GET", "/items/401.json", None, &served_headers()).json();
    assert_eq!(
        plan_of(&v)[..2],
        [("day".to_owned(), "내일 - 12월 30일 수요일".to_owned()), ("time".to_owned(), "10:00 - 09:00".to_owned())]
    );

    // 모르는 프로젝트는 API 가 거절한다. 반복을 비우면 반복 없음
    let r = post(s.served, "/items/401", &format!("v=4&project={}", enc("없는 프로젝트")), &form);
    assert!(r.status == 422 && r.text().contains("data-code=\"unknown_project\""));
    let r = post(s.served, "/items/401", &format!("v=4&repeat=&project={}", enc("다른 프로젝트")), &form);
    assert_eq!(location(&r), "/items/401?did=saved");
    assert_eq!(puts(&calls).pop().unwrap().1["changes"], json!({"repeat": null, "project": "다른 프로젝트"}));
}

#[test]
fn task_repeat_has_no_skipped_days() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    // 반복 할 일의 규칙이 칸에 글로 보인다
    let v = request(s.served, "GET", "/items/231.json", None, &served_headers()).json();
    assert!(plan_of(&v).contains(&("repeat".to_owned(), "매일".to_owned())), "{v}");
    // 날짜 없는 할 일도 반복을 단다(끝낸 날이 기준). 회차 수와 끝 날짜는 함께 못 쓴다
    let r = post(s.served, "/items/202", &format!("v=2&repeat={}", enc("매달 | 10번")), &form);
    assert_eq!(location(&r), "/items/202?did=saved");
    assert_eq!(puts(&calls).pop().unwrap().1["changes"], json!({"repeat": {"every": "month", "count": 10}}));
    let v = request(s.served, "GET", "/items/202.json", None, &served_headers()).json();
    assert!(plan_of(&v).contains(&("repeat".to_owned(), "매달 | 10번".to_owned())), "{v}");
    let r = post(s.served, "/items/202", &format!("v=3&repeat={}", enc("매달 | 10번 | 2027-12-31까지")), &form);
    assert!(r.status == 422 && r.text().contains("data-code=\"bad_repeat\""));
    // 봇도 같은 길로 고친다(사람과 같은 검사)
    let r = bot_post(s.local, "/items/202", &json!({"v": "3", "repeat": "격주 금"}));
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(puts(&calls).pop().unwrap().1["changes"], json!({"repeat": {"every": "week", "interval": 2, "days": [5]}}));
}
