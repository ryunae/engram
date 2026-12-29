//! 항목 화면(`/items/{id}`) 시험: 세 형식, 본문 그리기, 고치기(제목, 본문, 날짜, 틀 칸), 거절 뒤 친 글 지키기,
//! 봇과 노트 본문, 긴 본문(이어 붙이기, 쪽 넘기기), 본문 링크와 그림·붙인 파일, 할 일·일정 자세히(앞일·뒷일, 끝 시각, 끝 날, 반복, 프로젝트). 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다.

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
    // 노트는 노트 탭을 켠다. 1200 위 세 칸도 왼쪽이 노트 목록이라 그대로 「노트」다(note_list.rs 의 notes_open_beside_their_list)
    assert!(html.contains("<a class=\"tab\" href=\"/notes\" data-role=\"tab\" aria-current=\"page\">"), "{html}");
    assert!(html.contains("<a class=\"tab\" href=\"/now\" data-role=\"tab\">"), "{html}");
    // 1200 위 세 칸: 노트 본문을 고칠 때만 가운데 칸이 오른쪽 칸까지 쓴다(읽을 때와 일정 고치기는 세 칸 그대로)
    assert!(!html.contains("triedit"), "읽을 때는 세 칸");
    let editing = request(s.served, "GET", "/items/301?edit=1", None, &served_headers()).text();
    assert!(editing.contains("<textarea") && editing.contains("triedit"), "{editing}");
    let event = request(s.served, "GET", "/items/401?edit=1", None, &served_headers()).text();
    assert!(event.contains("data-col=\"side\"") && !event.contains("triedit"), "{event}");
    // 본문 뒤에는 넓은 화면 곁(지금 선)이 붙으니 그 앞까지만 본다
    let body = html.split("data-role=\"item-body\"").nth(1).expect("본문").split("data-col=\"line\"").next().unwrap();
    assert!(body.contains("<strong>예시</strong>"), "마크다운을 그린다: {body}");
    assert!(!body.contains("아침 생각"), "제목과 같은 첫 줄은 본문에서 다시 그리지 않는다: {body}");
    assert!(body.contains("<a href=\"/file/3\">둘</a>"), "붙인 파일은 이 화면이 낸다: {body}");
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
    assert_eq!(it["edit"]["send"], json!(["v", "title", "body", "tags"]));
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
    assert_eq!(v["blocks"][0]["edit"]["send"], json!(["v", "title", "tags"]));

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

    // 긴 본문: 다섯 쪽(40000자)까지는 이어 붙인 본문 전부를 고친다
    let html = request(s.served, "GET", "/items/302?edit=1", None, &served_headers()).text();
    assert!(html.contains(&format!("data-up=\"/files\">{}</textarea>", LONG_PARTS.concat())), "{html}");
    let v = request(s.served, "GET", "/items/302.json", None, &served_headers()).json();
    assert_eq!((v["blocks"][0]["long"].as_bool(), v["blocks"][0]["edit"]["body_off"].as_str()), (Some(false), None));
    // 더 길면 본문은 고치지 않는다(옛 화면도 40000자까지)
    let html = request(s.served, "GET", "/items/305?edit=1", None, &served_headers()).text();
    assert!(!html.contains("<textarea") && html.contains("name=\"title\""), "{html}");
    let v = request(s.served, "GET", "/items/305.json", None, &served_headers()).json();
    assert_eq!((v["blocks"][0]["long"].as_bool(), v["blocks"][0]["edit"]["body_off"].as_str()), (Some(true), Some("body_long")));
    let r = post(s.served, "/items/305", "v=6&body=x", &served_form());
    assert_eq!(r.status, 422);
    assert!(r.text().contains("data-code=\"body_long\""));
}

/// 그린 본문(넓은 화면 곁 앞까지).
fn drawn(html: &str) -> &str {
    html.split("data-role=\"item-body\"").nth(1).expect("본문").split("data-col=\"line\"").next().unwrap()
}

#[test]
fn note_links_pictures_and_files_stay_on_this_screen() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let html = request(s.served, "GET", "/items/304", None, &served_headers()).text();
    let body = drawn(&html).split("<div class=\"acts\" data-role=\"item-acts\">").next().unwrap();
    // 이 항목의 연결에서 찾은 이름(제목, 별칭, 다른 글자, 폴더 경로)은 이 화면의 항목으로. 한 줄에 링크 하나면 카드
    assert!(body.contains("<div class=\"wcard\"><a href=\"/items/301\">아침 생각</a></div>"), "{body}");
    assert!(body.contains("<a href=\"/items/301\">아침에 쓴 글</a>"), "{body}");
    assert!(body.contains("<a href=\"/items/301\">새벽</a>"), "{body}");
    assert!(body.contains("<a href=\"/items/301\">아침 생각</a>을"), "폴더 경로는 마지막 조각으로 찾고 보인다: {body}");
    // 프로젝트는 아직 옛 화면에만 있다
    assert!(body.contains("<a href=\"https://old.example:8769/project/501\">예시 프로젝트</a>"), "{body}");
    // 연결에 없는 이름은 누르면 찾는다
    assert!(body.contains("<a class=\"wnew\" href=\"/open?name=") && body.contains("\">없는 노트</a>"), "{body}");
    // 그림과 붙인 파일은 이 화면 주소. 첫 그림은 커버, 그림 둘은 두 칸
    assert!(body.contains("<p class=\"cover\"><img src=\"/img/5\""), "{body}");
    assert!(body.contains("<p class=\"pics n2\"><span class=\"fig\"><img src=\"/img/7\""), "{body}");
    assert!(body.contains("<a href=\"/file/6\">보고서.pdf</a>"), "{body}");
    assert!(
        !body.contains("old.example:8769/img") && !body.contains("old.example:8769/file") && !body.contains("old.example:8769/item"),
        "{body}"
    );
    let ask: Vec<String> = calls.lock().unwrap().iter().map(|c| c.1.clone()).collect();
    assert!(ask.iter().any(|p| p == "/links?id=304"), "{ask:?}");

    // 그림: 넷 가운데 하나로만, 아무것도 싣지 않는 CSP, 다른 사이트가 끌어다 쓰지 못하게, 오래 둔다
    let r = request(s.served, "GET", "/img/5", None, &served_headers());
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.body.starts_with(b"\x89PNG"));
    assert_eq!(r.header("Content-Type"), Some("image/png"));
    assert_eq!(r.header("Content-Security-Policy"), Some("default-src 'none'"));
    assert_eq!(r.header("X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(r.header("Cross-Origin-Resource-Policy"), Some("same-origin"));
    assert_eq!(r.header("Cache-Control"), Some("private, max-age=31536000, immutable"));
    // 붙인 파일: 늘 내려받기, sandbox CSP, 페이지가 될 수 있는 종류는 이름표를 붙이지 않는다
    let r = request(s.served, "GET", "/file/6", None, &served_headers());
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("Content-Type"), Some("application/pdf"));
    assert_eq!(r.header("Content-Security-Policy"), Some("default-src 'none'; sandbox"));
    assert!(
        r.header("Content-Disposition").unwrap().starts_with("attachment; filename=\"___ (__).pdf\"; filename*=UTF-8''"),
        "{:?}",
        r.headers
    );
    let r = request(s.served, "GET", "/file/9", None, &served_headers());
    assert_eq!(r.header("Content-Type"), Some("application/octet-stream"));
    assert!(r.header("Content-Disposition").unwrap().starts_with("attachment;"));
    assert_eq!(r.header("Content-Security-Policy"), Some("default-src 'none'; sandbox"));
    // 장부가 꽂은 파일처럼 API 가 범위로 거절하면 403, 없는 번호와 숫자가 아닌 주소는 404
    assert_eq!(request(s.served, "GET", "/file/10", None, &served_headers()).status, 403);
    for path in ["/img/999", "/file/999", "/img/x5", "/file/1234567890123456789", "/img/"] {
        assert_eq!(request(s.served, "GET", path, None, &served_headers()).status, 404, "{path}");
    }

    // 누가 묻는지는 화면 읽기와 같다: 사람 기기는 주인 토큰, 봇은 제 토큰
    let auth_of = |path: &str| calls.lock().unwrap().iter().rev().find(|c| c.1 == path).and_then(|c| c.2.clone());
    assert_eq!(auth_of("/image?id=5").as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", "/file/6", None, &[("Authorization", bot.as_str())]);
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(auth_of("/file?id=6").as_deref(), Some(bot.as_str()));
    // 사람 기기 목록에 없는 기기는 토큰 없이 묻는다(API 가 거절하면 403)
    let other = site_as(&api.url(), "", "botbox");
    let _ = request(other.served, "GET", "/img/7", None, &served_headers());
    assert_eq!(auth_of("/image?id=7"), None);

    // 없는 링크를 누르면: 하나면 그 항목(프로젝트는 옛 화면), 여럿이면 찾기, 없으면 그 이름으로 새 노트(폴더 경로는 마지막 조각)
    let open = |name: &str| request(s.served, "GET", &format!("/open?name={}", enc(name)), None, &served_headers());
    assert_eq!(location(&open("아침 생각")), "/items/301");
    assert_eq!(location(&open("예시 프로젝트")), "https://old.example:8769/project/501");
    assert_eq!(location(&open("없는 노트")), format!("/notes/new?title={}", enc("없는 노트")));
    assert_eq!(location(&open("폴더/없는 노트")), format!("/notes/new?title={}", enc("없는 노트")));
    // 노트를 만들 수 없는 봇은 찾기로
    let r = request(s.local, "GET", &format!("/open?name={}", enc("없는 노트")), None, &[("Authorization", bot.as_str())]);
    assert_eq!(location(&r), format!("/find?q={}", enc("없는 노트")));
    assert_eq!(location(&open("둘")), format!("/find?q={}", enc("둘")));
    assert_eq!(open("").status, 404);
    assert_eq!(open(&"가".repeat(201)).status, 404);
}

#[test]
fn long_notes_join_parts_or_turn_pages() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 다섯 쪽까지는 이어 붙여 한 화면에(쪽 넘기기 없음)
    let v = request(s.served, "GET", "/items/302.json", None, &served_headers()).json();
    let it = &v["blocks"][0];
    assert_eq!(it["body"], LONG_PARTS.concat());
    assert_eq!((&it["page"], it["seam_fail"].as_bool(), it["long"].as_bool()), (&Value::Null, Some(false), Some(false)));
    let html = request(s.served, "GET", "/items/302", None, &served_headers()).text();
    assert!(drawn(&html).contains("앞쪽 글. 가운데 글. 뒤쪽 글."), "{html}");
    assert!(!html.contains("data-role=\"turn\""), "{html}");

    // 더 길면 쪽으로 넘긴다. n 쪽은 1~n+1 쪽만 읽는다
    let html = request(s.served, "GET", "/items/305", None, &served_headers()).text();
    let body = drawn(&html);
    assert!(body.contains("1쪽 글입니다") && !body.contains("2쪽 글입니다"), "{body}");
    assert!(html.contains("data-role=\"turn\" data-page=\"1\" data-pages=\"7\""), "{html}");
    assert!(html.contains("href=\"/items/305?part=2\" rel=\"next\"") && !html.contains("rel=\"prev\""), "{html}");
    calls.lock().unwrap().clear();
    let html = request(s.served, "GET", "/items/305?part=3", None, &served_headers()).text();
    let body = drawn(&html);
    assert!(body.contains(">3쪽</h") && body.contains("3쪽 글입니다") && !body.contains("4쪽 글입니다"), "{body}");
    assert!(html.contains("href=\"/items/305?part=2\" rel=\"prev\"") && html.contains("href=\"/items/305?part=4\" rel=\"next\""), "{html}");
    let parts: Vec<String> =
        calls.lock().unwrap().iter().filter_map(|c| c.1.strip_prefix("/item?id=305&part=").map(str::to_owned)).collect();
    assert_eq!(parts.iter().max().map(String::as_str), Some("4"), "{parts:?}");
    let html = request(s.served, "GET", "/items/305?part=7", None, &served_headers()).text();
    assert!(html.contains("7쪽 글입니다") && html.contains("href=\"/items/305?part=6\" rel=\"prev\"") && !html.contains("rel=\"next\""));
    // 봇에게도 같은 쪽: 마크다운은 앞뒤 쪽 주소, JSON 은 쪽 칸
    let md = request(s.served, "GET", "/items/305.md?part=2", None, &served_headers()).text();
    assert!(md.contains("## 2쪽") && md.contains("2/7쪽 | [앞 쪽](/items/305.md) | [다음 쪽](/items/305.md?part=3)"), "{md}");
    let v = request(s.served, "GET", "/items/305.json?part=2", None, &served_headers()).json();
    assert_eq!(v["blocks"][0]["page"], json!({"role": "turn", "page": 2, "pages": 7, "prev": "/items/305", "next": "/items/305?part=3"}));
    // 없는 쪽은 404, 숫자가 아니면 첫 쪽
    assert_eq!(request(s.served, "GET", "/items/305?part=8", None, &served_headers()).status, 404);
    assert_eq!(request(s.served, "GET", "/items/305?part=0", None, &served_headers()).status, 404);
    assert!(request(s.served, "GET", "/items/305?part=x", None, &served_headers()).text().contains("data-page=\"1\""));

    // 읽는 사이 판이 바뀌면 첫 쪽만 보이고 다시 열라고 알린다
    let html = request(s.served, "GET", "/items/306", None, &served_headers()).text();
    assert!(drawn(&html).contains("첫 쪽 글.") && !html.contains("둘째 쪽 글."), "{html}");
    assert!(html.contains("data-role=\"seam-fail\""), "{html}");
    let v = request(s.served, "GET", "/items/306.json", None, &served_headers()).json();
    assert_eq!(v["blocks"][0]["seam_fail"], true);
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

    // 할 일: 상태(열린 할 일은 줄 없음), 프로젝트, 사람과 장소(아직 없어도 쓸 수 있으면 연결 추가가 있다), 앞일(이 일이 기다리는 일),
    // 뒷일(이 일을 기다리는 일). 관련 연결은 앞일이 아니다
    let v = page("/items/201.json").json();
    let task = &v["blocks"][0];
    assert_eq!(
        plan_of(&v),
        [("project", "예시 프로젝트"), ("with", ""), ("before", ""), ("after", "")].map(|(k, v)| (k.to_owned(), v.to_owned()))
    );
    let link = |n: usize| {
        let l = &task["plan"][n]["links"][0];
        (l["title"].as_str().unwrap().to_owned(), l["href"].as_str().unwrap().to_owned(), l["remove"]["path"].as_str().unwrap().to_owned())
    };
    assert_eq!(task["plan"][1]["links"], json!([]));
    assert_eq!(task["plan"][1]["add"], "/items/201?link=with");
    assert_eq!(link(2), ("서류 챙기기".into(), "/items/202".into(), "/items/201/links/2020/remove".into()));
    assert_eq!(task["plan"][2]["add"], "/items/201?link=before");
    assert_eq!(link(3), ("견적 답 기다리기".into(), "/items/203".into(), "/items/201/links/2030/remove".into()));
    assert_eq!(task["plan"][3]["add"], Value::Null, "뒷일은 그 일 쪽에서 잇는다");
    assert_eq!(task["meta"], json!([]), "할 일의 날짜와 프로젝트는 둘째 줄에 다시 적지 않는다");
    assert_eq!(task["edit"]["send"], json!(["v", "title", "body", "day", "repeat", "project", "tags"]));
    let html = page("/items/201").text();
    let plan = html.split("data-role=\"plan\"").nth(1).expect("자세히 칸").split("</dl>").next().unwrap();
    assert!(plan.contains("data-key=\"before\"") && plan.contains("<a href=\"/items/202\">서류 챙기기</a>"), "{plan}");
    assert!(!plan.contains("/items/301"), "관련 연결은 자세히 칸에 없다: {plan}");
    let md = page("/items/201.md").text();
    assert!(
        md.contains(
            "- 앞일: [서류 챙기기](/items/202.md) (떼기: `POST /items/201/links/2020/remove`), [연결 추가](/items/201?link=before)\n"
        ),
        "{md}"
    );
    assert!(md.contains("- 뒷일: [견적 답 기다리기](/items/203.md) (떼기: `POST /items/201/links/2030/remove`)\n"), "{md}");
    assert!(md.contains("| v, title, body, day, repeat, project, tags"), "{md}");

    // 일정: 날짜, 시각(시작과 끝), 반복, 제외한 날, 프로젝트, 함께하는 사람과 장소, 단 할 일(넣는 칸)
    let v = page("/items/401.json").json();
    assert_eq!(
        plan_of(&v),
        [
            ("day", "내일"),
            ("time", "10:00 - 11:00"),
            ("repeat", "매주 화"),
            ("skipped", ""),
            ("project", "예시 프로젝트"),
            ("with", ""),
            ("tasks", "")
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
    );
    // 회차를 고르지 않고 열었으면 「이 날」 줄이 없다. 제외한 날은 줄마다 복원
    let skipped = &v["blocks"][0]["plan"][3]["links"];
    assert_eq!(skipped[0]["title"], "2027년 1월 5일");
    assert_eq!(skipped[0]["remove"]["path"], "/items/401/days/2027-01-05/unskip");
    // 사람과 장소는 새 화면에 없어 옛 화면으로 간다. 연결 번호를 모르면 떼기가 없다
    let with = &v["blocks"][0]["plan"][5]["links"];
    assert_eq!(with[0]["title"], "예시 사람");
    assert_eq!(with[0]["href"], "https://old.example:8769/project/601");
    assert_eq!(with[1]["title"], "예시 회의실");
    assert_eq!(with[0]["remove"], Value::Null);
    assert_eq!(
        v["blocks"][0]["edit"]["send"],
        json!(["v", "title", "body", "day", "start", "end", "end_day", "repeat", "project", "tags"])
    );
    let ev = page("/items/401").text();
    assert!(ev.contains("<a class=\"tab nwh\" href=\"/events\" data-role=\"tab\" aria-current=\"page\">"), "일정은 일정 탭: {ev}");
    assert!(html.contains("<a class=\"tab\" href=\"/now\" data-role=\"tab\" aria-current=\"page\">"), "할 일은 지금 탭: {html}");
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

#[test]
fn note_title_field_wins_over_the_old_heading_line() {
    // 틀 없는 노트는 본문 첫 줄 `# 제목` 이 제목이다. 제목과 본문이 같이 가면 DB 는 본문 첫 줄을 따른다.
    // 그래서 제목 칸을 바꾸고 본문도 고치면 바꾼 제목이 말없이 사라졌다(진짜 API 에서 확인). 첫 줄을 새 제목으로 바꿔 보낸다
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let body = format!("{NOTE_BODY}덧붙인 줄\n");
    let r = post(s.served, "/items/301", &format!("v=1&title={}&body={}", enc("저녁 생각"), enc(&body)), &form);
    assert_eq!(location(&r), "/items/301?did=saved");
    let (_, sent) = puts(&calls).pop().unwrap();
    assert_eq!(sent["changes"]["title"], "저녁 생각");
    assert_eq!(sent["changes"]["body"], body.replacen("# 아침 생각", "# 저녁 생각", 1));

    // 본문 첫 줄을 직접 바꿨으면 본문을 따른다(DB 그대로): 첫 줄은 건드리지 않는다
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let typed = NOTE_BODY.replacen("# 아침 생각", "# 낮 생각", 1);
    let r = post(s.served, "/items/301", &format!("v=1&title={}&body={}", enc("저녁 생각"), enc(&typed)), &form);
    assert_eq!(r.status, 303, "{}", r.text());
    let (_, sent) = puts(&calls).pop().unwrap();
    assert_eq!(sent["changes"]["body"], typed);
}

#[test]
fn same_save_pressed_twice_saves_once() {
    // 저장을 두 번 누르면 둘째는 판이 어긋나 「다른 곳에서 먼저 바뀌었다」가 떴다(진짜 API 에서 확인, 실은 제 첫 저장).
    // 같은 판의 같은 양식은 첫 저장의 답을 준다
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let f = format!("v=1&title={}&body={}", enc("아침 생각"), enc(&format!("{NOTE_BODY}두 번 누름\n")));
    let a = post(s.served, "/items/301", &f, &form);
    let b = post(s.served, "/items/301", &f, &form);
    assert_eq!((location(&a), location(&b)), ("/items/301?did=saved", "/items/301?did=saved"));
    assert_eq!(puts(&calls).len(), 1, "한 번만 저장");
    // 글이 다르면 다른 저장이다(가짜 API 도 저장하면 판이 2가 된다)
    let g = f.replace("%EB%91%90+%EB%B2%88", "%EC%84%B8+%EB%B2%88").replacen("v=1", "v=2", 1);
    assert_ne!(g.replacen("v=2", "v=1", 1), f);
    assert_eq!(location(&post(s.served, "/items/301", &g, &form)), "/items/301?did=saved");
    assert_eq!(puts(&calls).len(), 2);
}
