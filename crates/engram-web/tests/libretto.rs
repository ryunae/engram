//! 리베레토로 보내기 시험: 노트 화면의 칸, 보내기 전 확인(나갈 글 그대로, 바꾼 것, 막는 까닭), 보내기(주인 기기만, 본 판과 지문),
//! 손볼 글(다시 보낼 차례, 꺼져서 멈춤, 멈춤)과 다시 보내기, 보내기 취소, 보낸 글, 봇과 설정 밖. 고친 노트 다시 보내기(달라진 곳,
//! 이번에는 안 보냄, 곁에 둠, 버린 글 되살리기). 리베레토에서 읽어 온 글 목록
//! (손볼 글, 나온 글과 읽음, 버린 글, 못 읽음, 읽는 중). 가짜 API 와 가짜 리베레토 답이다.
//! 실제 리베레토 주소로는 보내지 않는다. 예시 자료는 지어낸 것이다.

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
    let r = request(port, "GET", path, None, &served_headers());
    assert_eq!(r.status, 200, "{path}: {}", r.text());
    r.json()
}

fn html(port: u16, path: &str) -> String {
    request(port, "GET", path, None, &served_headers()).text()
}

fn blocks(v: &Value) -> &Vec<Value> {
    v["blocks"].as_array().unwrap()
}

fn block<'a>(v: &'a Value, role: &str) -> &'a Value {
    blocks(v).iter().find(|b| b["role"] == role).unwrap_or_else(|| panic!("{role} 없음: {v}"))
}

fn section<'a>(v: &'a Value, name: &str) -> &'a Value {
    blocks(v).iter().find(|b| b["section"] == name).unwrap_or_else(|| panic!("{name} 없음: {v}"))
}

fn rows(sec: &Value) -> Vec<Value> {
    sec["groups"].as_array().unwrap().iter().flat_map(|g| g["rows"].as_array().unwrap().clone()).collect()
}

fn fields(b: &Value) -> Vec<(String, String)> {
    b["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["name"].as_str().unwrap().to_owned(), f["value"].as_str().unwrap().to_owned()))
        .collect()
}

fn field(b: &Value, name: &str) -> Option<String> {
    fields(b).into_iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

fn codes(list: &Value) -> Vec<String> {
    list.as_array().unwrap().iter().map(|n| n["code"].as_str().unwrap().to_owned()).collect()
}

fn names(list: &Value) -> Vec<String> {
    list.as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap().to_owned()).collect()
}

/// 가짜 API 의 시험 길(주인 토큰).
fn hook(api: u16, path: &str, body: &str) {
    let owner = format!("Bearer {OWNER_TOKEN}");
    let r = request(api, "POST", path, Some(body.as_bytes()), &[("Authorization", owner.as_str()), ("Content-Type", "application/json")]);
    assert_eq!(r.status, 200, "{}", r.text());
}

/// API 의 리베레토 쓰기 부름(경로, Authorization, 본문).
fn lib_calls(calls: &Calls) -> Vec<(String, Option<String>, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == "POST" && p.starts_with("/libretto/") && !p.contains("/_"))
        .map(|(_, p, a, b)| (p.clone(), a.clone(), b.clone()))
        .collect()
}

fn turn_on(port: u16) {
    let r = post(port, "/modules/libretto", "on=1", &served_form());
    assert_eq!(location(&r), "/modules?did=door_open&module=libretto");
}

fn send_form() -> String {
    format!("v=1&print={LIB_PRINT}")
}

const NOTE: &str = "/items/301";
const CHECK: &str = "/modules/libretto/send/301";
/// 기본 설정은 안쪽 모듈(회계, 원고)이 다 켜져 모듈 칸이 셋이라, 폰에서는 첫 칸 뒤가 접힌다(`fold`).
const LIB_TAB: &str = "href=\"/modules/libretto\" data-role=\"tab\" data-module=\"libretto\"";

#[test]
fn the_owner_checks_the_outgoing_text_then_sends_one_note() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 꺼져 있으면 노트 화면에 칸이 없다
    assert!(page(s.served, &format!("{NOTE}.json"))["blocks"][0]["libretto"].is_null());
    assert!(!html(s.served, NOTE).contains("data-role=\"libretto-go\""));

    turn_on(s.served);
    let h = html(s.served, "/now");
    assert!(h.contains(&format!("<a class=\"tab fold\" {LIB_TAB}>")), "켜면 메뉴 칸이 생긴다: {h}");
    // 노트 화면: 보낸 적 없으니 보내기 전 확인으로 가는 길만
    let it = page(s.served, &format!("{NOTE}.json"))["blocks"][0].clone();
    assert_eq!(
        it["libretto"],
        json!({"state": "new", "text": null, "warn": false, "open": null,
                                       "go": {"text": "리베레토로 보내기", "href": CHECK}})
    );
    let h = html(s.served, NOTE);
    assert!(h.contains(&format!("<a class=\"b\" href=\"{CHECK}\" data-role=\"libretto-go\" data-state=\"new\">")), "{h}");
    // 노트가 아닌 것(할 일)에는 칸이 없다
    assert!(page(s.served, "/items/201.json")["blocks"][0]["libretto"].is_null());

    // 보내기 전 확인: 나갈 글 그대로, 바꾼 것, 막는 까닭 없음, 보내기(본 판과 지문)
    let v = page(s.served, &format!("{CHECK}.json"));
    assert_eq!(v["title"], "보낼 글 확인 | 리베레토");
    let b = block(&v, "send");
    assert_eq!((b["code"].as_str(), b["title"].as_str()), (Some("check"), Some("아침 생각")));
    assert!(b["body"].as_str().unwrap().contains("[주인 확인] 그림: 찻잔"), "{b}");
    assert_eq!(b["note"]["href"], NOTE);
    assert_eq!(codes(&b["notices"]), ["libretto_after"]);
    assert_eq!(field(b, "보내는 곳").as_deref(), Some(LIB_SITE));
    assert_eq!(field(b, "빠진 그림").as_deref(), Some("1개 | 찻잔"));
    assert_eq!(field(b, "푼 링크").as_deref(), Some("1개 | 둘"));
    assert_eq!(field(b, "안쪽 주소").as_deref(), Some("1개"));
    assert!(field(b, "확인 표시").unwrap().starts_with("1곳."), "{b}");
    assert!(field(b, "내린 소제목").unwrap().starts_with("1개. 리베레토는 소제목을 ## 부터"), "{b}");
    assert_eq!(names(&b["actions"]), ["libretto_send"]);
    assert_eq!(b["actions"][0]["fields"], json!({"v": "1", "print": LIB_PRINT}));
    assert_eq!(b["actions"][0]["who"], json!(["human"]));
    let h = html(s.served, CHECK);
    assert!(h.contains("<pre class=\"diff\" data-role=\"send-body\">오늘은 **예시** 글입니다."), "그리지 않고 글자 그대로: {h}");
    assert!(h.contains(&format!("<form class=\"act\" method=\"post\" action=\"{CHECK}\">")), "{h}");
    assert!(h.contains(&format!("<a class=\"tab fold\" {LIB_TAB} aria-current=\"page\">")), "{h}");
    let md = request(s.served, "GET", &format!("{CHECK}.md"), None, &served_headers()).text();
    assert!(md.contains("## 보낼 글 확인 | 아침 생각"), "{md}");
    assert!(md.contains("```text\n오늘은 **예시** 글입니다."), "{md}");
    assert!(md.contains(&format!("`POST {CHECK}` v=1 print={LIB_PRINT}")), "{md}");

    // 확인한 뒤 나갈 글이 바뀌었으면 보내지 않고 확인 화면으로 돌아간다. 칸이 빠지면 API 까지 가지 않는다
    let r = post(s.served, CHECK, "v=1&print=cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34", &served_form());
    assert_eq!(location(&r), format!("{CHECK}?say=send_changed"));
    assert!(html(s.served, &format!("{CHECK}?say=send_changed")).contains("확인한 뒤 나갈 글이 바뀌었습니다."));
    let mut j = served_form();
    j.retain(|(k, _)| *k != "Accept");
    j.push(("Accept", "application/json"));
    let r = post(s.served, CHECK, "v=1", &j);
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("bad_form")));
    assert_eq!(lib_calls(&calls).iter().filter(|(p, _, _)| p == "/libretto/send").count(), 1, "칸이 빠진 것은 API 까지 가지 않는다");

    // 보내기: 주인 토큰, 주인 이름표, 본 판과 지문. 받으면 노트 화면으로 돌아와 알린다
    let r = post(s.served, CHECK, &send_form(), &served_form());
    assert_eq!(location(&r), format!("{NOTE}?did=lib_sent"));
    let sent = lib_calls(&calls).pop().unwrap();
    assert_eq!(
        sent,
        (
            "/libretto/send".to_owned(),
            Some(format!("Bearer {OWNER_TOKEN}")),
            json!({"item": 301, "version": 1, "print": LIB_PRINT, "actor": "user"})
        )
    );
    let h = html(s.served, &format!("{NOTE}?did=lib_sent"));
    assert!(h.contains("리베레토로 보냈습니다. 초안으로 들어갔고 글의 원본은 이제 리베레토입니다."), "{h}");
    // 보낸 노트: 보낸 때, 원본은 리베레토, 리베레토에서 열기(새 창). 다시 보내는 길은 없다
    let it = page(s.served, &format!("{NOTE}.json"))["blocks"][0]["libretto"].clone();
    assert_eq!(it["state"], "sent");
    assert_eq!(it["text"], "리베레토로 보냄 | 13:18 | 글의 원본은 리베레토");
    assert_eq!(it["open"], format!("{LIB_SITE}/admin/drafts/engram-301"));
    assert!(it["go"].is_null());
    let h = html(s.served, NOTE);
    assert!(
        h.contains(&format!(
            "<a class=\"b\" href=\"{LIB_SITE}/admin/drafts/engram-301\" target=\"_blank\" rel=\"noopener noreferrer\" data-role=\"libretto-open\">"
        )),
        "{h}"
    );
    // 다시 확인하면 이미 보냈다고 막고 보내기 단추가 없다
    let b = block(&page(s.served, &format!("{CHECK}.json")), "send").clone();
    assert_eq!(codes(&b["notices"]), ["libretto_after", "already_sent"]);
    assert!(b["actions"].as_array().unwrap().is_empty());
    assert_eq!(b["open"], format!("{LIB_SITE}/admin/drafts/engram-301"));
    // 리베레토 화면: 아직 글 목록을 받지 못함, 손볼 글 없음, 보낸 글 하나(리베레토 주소로 새 창)
    let v = page(s.served, "/modules/libretto.json");
    assert!(blocks(&v).iter().any(|b| b["code"] == "libretto_posts_none"), "{v}");
    assert!(blocks(&v).iter().all(|b| b["section"] != "libretto-posts"), "목록을 받기 전에는 나온 글 구역이 없다");
    assert!(blocks(&v).iter().all(|b| b["code"] != "module_slot"));
    assert!(rows(section(&v, "libretto-fix")).is_empty());
    let done = rows(section(&v, "libretto-sent"));
    assert_eq!(done.len(), 1);
    assert_eq!((done[0]["title"].as_str(), done[0]["away"].as_bool()), (Some("아침 생각"), Some(true)));
    assert_eq!(done[0]["meta"], json!(["13:18", "초안으로 받음"]));
    let h = html(s.served, "/modules/libretto");
    assert!(h.contains("target=\"_blank\" rel=\"noopener noreferrer\">아침 생각</a>"), "{h}");
    // 토큰 값은 어디에도 없다
    for p in [NOTE, CHECK, "/modules/libretto", "/modules"] {
        assert!(!html(s.served, p).contains(OWNER_TOKEN), "{p}");
    }
}

#[test]
fn stuck_sends_wait_for_the_owner_and_can_be_cancelled() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    turn_on(s.served);
    // 리베레토에 닿지 않음: 다시 보낼 차례에 두고 그 줄 화면으로
    hook(api.port, "/libretto/_next", r#"{"state": "retry", "error": "unreachable"}"#);
    let r = post(s.served, CHECK, &send_form(), &served_form());
    assert_eq!(location(&r), "/modules/libretto/sends/1?did=lib_retry");
    let v = page(s.served, "/modules/libretto/sends/1.json");
    let b = block(&v, "send");
    assert_eq!((b["code"].as_str(), b["state"].as_str(), b["id"].as_str()), (Some("sent"), Some("retry"), Some("1")));
    assert_eq!(names(&b["actions"]), ["libretto_again", "libretto_cancel"]);
    assert_eq!(b["actions"][1]["fields"], json!({"back": "/modules/libretto/sends/1"}));
    assert_eq!(codes(&b["notices"]), ["lib_state_retry", "lib_cancel_note"]);
    assert_eq!(field(b, "상태").as_deref(), Some("다시 보낼 차례"));
    assert_eq!(field(b, "까닭").as_deref(), Some("리베레토에 닿지 않았습니다. | HTTP 503"));
    assert_eq!(field(b, "다음 시도").as_deref(), Some("13:19"));
    assert!(b["body"].as_str().unwrap().starts_with("오늘은"), "그 줄이 보낼 글 그대로");
    // 노트 화면은 그 상태와 보낼 글 확인, 메뉴 칸은 경고 그림
    let it = page(s.served, &format!("{NOTE}.json"))["blocks"][0]["libretto"].clone();
    assert_eq!((it["state"].as_str(), it["warn"].as_bool()), (Some("open"), Some(true)));
    assert_eq!(it["go"], json!({"text": "보낼 글 확인", "href": "/modules/libretto/sends/1"}));
    let h = html(s.served, "/now");
    assert!(h.contains(&format!("<a class=\"tab wn fold\" {LIB_TAB}>")), "{h}");
    // 리베레토 화면의 손볼 글: 제목은 보낼 글 확인으로, 보내기 취소는 이 화면으로 돌아온다
    let v = page(s.served, "/modules/libretto.json");
    let fix = rows(section(&v, "libretto-fix"));
    assert_eq!(fix.len(), 1);
    assert_eq!((fix[0]["href"].as_str(), fix[0]["flagged"].as_bool()), (Some("/modules/libretto/sends/1"), Some(true)));
    assert_eq!(fix[0]["meta"].as_array().unwrap()[..2], [json!("다시 보낼 차례"), json!("닿지 않음")]);
    assert_eq!(fix[0]["actions"][0]["name"], "libretto_cancel");
    assert_eq!(fix[0]["actions"][0]["fields"], json!({"back": "/modules/libretto"}));

    // 끄고 다시 켜면 꺼져서 멈추고, 저절로 나가지 않는다
    let r = post(s.served, "/modules/libretto", "on=0", &served_form());
    assert_eq!(location(&r), "/modules?did=door_shut&module=libretto");
    let v = page(s.served, "/modules/libretto.json");
    assert!(blocks(&v).iter().all(|b| b["section"] != "libretto-fix"), "꺼지면 목록을 보이지 않는다");
    turn_on(s.served);
    let b = block(&page(s.served, "/modules/libretto/sends/1.json"), "send").clone();
    assert_eq!(b["state"], "off");
    assert_eq!(codes(&b["notices"]), ["lib_state_off", "lib_cancel_note"]);

    // 손볼 글에서 취소: 리베레토 화면으로 돌아와 알린다(이미 도착했을 수 있다고)
    let n = lib_calls(&calls).len();
    let r = post(s.served, "/modules/libretto/sends/1/cancel", "back=%2Fmodules%2Flibretto", &served_form());
    assert_eq!(location(&r), "/modules/libretto?did=lib_cancelled");
    assert_eq!(
        lib_calls(&calls)[n],
        ("/libretto/cancel".to_owned(), Some(format!("Bearer {OWNER_TOKEN}")), json!({"id": 1, "actor": "user"}))
    );
    assert!(html(s.served, "/modules/libretto?did=lib_cancelled").contains("앞서 보낸 것이 이미 도착했을 수 있습니다."));
    let b = block(&page(s.served, "/modules/libretto/sends/1.json"), "send").clone();
    assert_eq!((b["state"].as_str(), b["actions"].as_array().unwrap().len()), (Some("cancelled"), 0));
    assert_eq!(page(s.served, "/modules/libretto/sends/1.json")["title"], "보낸 글 하나 | 리베레토");
    // 끝난 줄은 다시 취소하지 못한다. 아는 화면 밖의 back 은 받지 않는다
    let r = post(s.served, "/modules/libretto/sends/1/cancel", "back=https%3A%2F%2Fevil.example%2F", &served_form());
    assert_eq!(location(&r), "/modules/libretto/sends/1?say=send_closed");

    // 다시 보내면(새 줄) 리베레토가 토큰을 받지 않아 멈춤. 까닭을 글로
    hook(api.port, "/libretto/_next", r#"{"state": "stopped", "error": "bad_token"}"#);
    let r = post(s.served, CHECK, &send_form(), &served_form());
    assert_eq!(location(&r), "/modules/libretto/sends/2?did=lib_stopped");
    let b = block(&page(s.served, "/modules/libretto/sends/2.json"), "send").clone();
    assert!(field(&b, "까닭").unwrap().starts_with("리베레토가 토큰을 받지 않았습니다."), "{b}");
    assert_eq!(codes(&b["notices"])[0], "lib_state_stopped");
    // 토큰을 고친 뒤 다시 보내기: 같은 줄, 받음
    hook(api.port, "/libretto/_next", r#"{"state": "done"}"#);
    let r = post(s.served, "/modules/libretto/sends/2/again", "", &served_form());
    assert_eq!(location(&r), "/modules/libretto/sends/2?did=lib_sent");
    let b = block(&page(s.served, "/modules/libretto/sends/2.json"), "send").clone();
    assert_eq!((b["state"].as_str(), b["open"].as_str()), (Some("done"), Some(&*format!("{LIB_SITE}/admin/drafts/engram-301"))));
    assert_eq!(codes(&b["notices"]), ["lib_state_done"]);
    assert_eq!(field(&b, "받은 답").as_deref(), Some("초안으로 받음"));
    let r = post(s.served, "/modules/libretto/sends/2/again", "", &served_form());
    assert_eq!(location(&r), "/modules/libretto/sends/2?say=send_closed");
    let h = html(s.served, "/now");
    assert!(h.contains(&format!("<a class=\"tab fold\" {LIB_TAB}>")), "손볼 글이 없으면 경고 그림도 없다: {h}");
}

/// 가짜 API 에서 노트 301 을 고친다(판이 오른다).
fn edit_note(api: u16, version: i64, changes: Value) {
    let owner = format!("Bearer {OWNER_TOKEN}");
    let body = json!({"id": 301, "expected_version": version, "changes": changes}).to_string();
    let r = request(api, "PUT", "/item", Some(body.as_bytes()), &[("Authorization", owner.as_str()), ("Content-Type", "application/json")]);
    assert_eq!(r.status, 200, "{}", r.text());
}

fn side_of(port: u16) -> Value {
    page(port, &format!("{NOTE}.json"))["blocks"][0]["libretto"].clone()
}

#[test]
fn an_edited_note_shows_what_changed_and_is_sent_again_or_skipped() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    turn_on(s.served);
    assert_eq!(location(&post(s.served, CHECK, &send_form(), &served_form())), format!("{NOTE}?did=lib_sent"));

    // 태그만 바꾸면 나갈 글이 같다: 노트 칸에 가는 길이 없고, 확인 화면은 지난번 글과 같다고 막는다
    edit_note(api.port, 1, json!({"tags": ["차"]}));
    let it = side_of(s.served);
    assert_eq!((it["state"].as_str(), it["warn"].as_bool()), (Some("sent"), Some(false)));
    assert!(it["go"].is_null(), "{it}");
    let b = block(&page(s.served, &format!("{CHECK}.json")), "send").clone();
    assert_eq!(b["code"], "check");
    assert_eq!(codes(&b["notices"]), ["libretto_after", "already_sent"]);
    assert!(b["notices"][1]["text"].as_str().unwrap().starts_with("지난번에 보낸 글과 제목, 본문이 같아"), "{b}");
    assert!(b["diff"].is_null());
    assert!(rows(section(&page(s.served, "/modules/libretto.json"), "libretto-fix")).is_empty());

    // 본문을 고치면: 노트 칸은 보낸 뒤 고침과 「달라진 곳 보기」(경고), 리베레토 화면의 손볼 글에 그 노트
    edit_note(api.port, 2, json!({"body": format!("{NOTE_BODY}\n고친 문단.\n")}));
    let it = side_of(s.served);
    assert_eq!(it["text"], "리베레토로 보냄 | 13:18 | 글의 원본은 리베레토 | 보낸 뒤 고침");
    assert_eq!(it["warn"], true);
    assert_eq!(it["go"], json!({"text": "달라진 곳 보기", "href": CHECK}));
    let h = html(s.served, NOTE);
    assert!(h.contains(&format!("<a class=\"b\" href=\"{CHECK}\" data-role=\"libretto-go\" data-state=\"sent\">")), "{h}");
    let v = page(s.served, "/modules/libretto.json");
    let fix = rows(section(&v, "libretto-fix"));
    assert_eq!(fix.len(), 1, "{v}");
    assert_eq!(
        (fix[0]["title"].as_str(), fix[0]["href"].as_str(), fix[0]["flagged"].as_bool()),
        (Some("아침 생각"), Some(CHECK), Some(true))
    );
    assert_eq!(fix[0]["meta"], json!(["보낸 뒤 고침", "14:02", "달라진 곳 보기"]));
    assert_eq!(rows(section(&v, "libretto-sent"))[0]["meta"], json!(["13:18", "초안으로 받음", "보낸 뒤 고침"]));

    // 고친 글 다시 보내기: 지난번에 보낸 글과 견준 달라진 곳, 리베레토에서 일어날 일, 고친 글 보내기와 이번에는 안 보냄
    let v = page(s.served, &format!("{CHECK}.json"));
    assert_eq!(v["title"], "고친 글 다시 보내기 | 리베레토");
    let b = block(&v, "send");
    assert_eq!(b["code"], "resend");
    assert_eq!(codes(&b["notices"]), ["lib_resend_post", "lib_resend_keep"]);
    assert!(b["notices"][0]["text"].as_str().unwrap().starts_with("공개한 글은 그대로 있습니다."), "{b}");
    let d = &b["diff"];
    assert_eq!((d["role"].as_str(), d["note"].as_str()), (Some("send-diff"), Some("지난번에 보낸 글과 견줌, 3곳")));
    assert!(d["title"].is_null());
    assert_eq!(
        d["pieces"][0],
        json!([{"mark": "cx", "text": "오늘은 **"}, {"mark": "ins", "text": "고친 "}, {"mark": "cx", "text": "예시** 글입니다."}])
    );
    assert_eq!(d["pieces"][2], json!([{"mark": "del", "text": "- 셋"}]));
    assert_eq!(d["all"], false);
    let views: Vec<(String, String, bool)> = d["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["label"].as_str().unwrap().to_owned(), c["href"].as_str().unwrap().to_owned(), c["here"].as_bool().unwrap()))
        .collect();
    assert_eq!(views, [("달라진 곳".to_owned(), CHECK.to_owned(), true), ("글 전체".to_owned(), format!("{CHECK}?all=1"), false)]);
    assert_eq!(b["hint"], "안 보내면 노트를 또 고칠 때까지 묻지 않습니다.");
    assert_eq!(names(&b["actions"]), ["libretto_send", "libretto_skip"]);
    assert_eq!(b["actions"][0]["label"], "고친 글 보내기");
    assert_eq!(b["actions"][0]["fields"], json!({"v": "3", "print": LIB_PRINT_EDITED, "resend": "1"}));
    assert_eq!(
        (b["actions"][1]["label"].as_str(), b["actions"][1]["path"].as_str()),
        (Some("이번에는 안 보냄"), Some(&*format!("{CHECK}/skip")))
    );
    assert_eq!(b["actions"][1]["fields"], json!({"v": "3"}));
    assert!(b["body"].as_str().unwrap().ends_with("고친 문단."), "나갈 본문은 그대로 실린다");
    let h = html(s.served, CHECK);
    assert!(h.contains("<section class=\"chg\" data-role=\"send-diff\""), "{h}");
    assert!(h.contains("<span class=\"cx\">오늘은 **</span><ins><span class=\"vh\">"), "{h}");
    assert!(h.contains("<del><span class=\"vh\">"), "{h}");
    assert!(!h.contains("data-role=\"send-body\""), "달라진 곳을 볼 때는 글 전체를 싣지 않는다");
    assert!(h.contains("<span>고친 글 보내기</span>") && h.contains("<span>이번에는 안 보냄</span>"), "{h}");
    assert!(h.contains(&format!("href=\"{CHECK}\" data-role=\"chip\" data-code=\"diff\" aria-current=\"page\"")), "{h}");
    for bad in ["\u{b7}", "\u{300c}", "\u{2026}", "\u{2192}"] {
        assert!(!h.contains(bad), "키보드에 없는 글자 {bad}");
    }
    // 글 전체: 나갈 본문 그대로, 칩은 글 전체가 지금
    let h = html(s.served, &format!("{CHECK}?all=1"));
    assert!(h.contains("<pre class=\"diff\" data-role=\"send-body\">오늘은 **고친 예시** 글입니다."), "{h}");
    assert!(h.contains("data-code=\"all\" aria-current=\"page\""), "{h}");
    let md = request(s.served, "GET", &format!("{CHECK}.md"), None, &served_headers()).text();
    assert!(md.contains("## 고친 글 다시 보내기 | 아침 생각"), "{md}");
    assert!(md.contains("### 달라진 곳 | 지난번에 보낸 글과 견줌, 3곳"), "{md}");
    assert!(md.contains("~~- 셋~~"), "{md}");
    assert!(md.contains(&format!("- 고친 글 보내기: `POST {CHECK}` v=3 print={LIB_PRINT_EDITED} resend=1")), "{md}");

    // 이번에는 안 보냄: 본 판을 API 에 넘기고 노트 화면으로 돌아와 알린다. 손볼 글에서 빠지고 경고가 없어진다
    let r = post(s.served, &format!("{CHECK}/skip"), "v=3", &served_form());
    assert_eq!(location(&r), format!("{NOTE}?did=lib_skipped"));
    assert_eq!(
        lib_calls(&calls).pop().unwrap(),
        ("/libretto/skip".to_owned(), Some(format!("Bearer {OWNER_TOKEN}")), json!({"item": 301, "version": 3, "actor": "user"}))
    );
    assert!(html(s.served, &format!("{NOTE}?did=lib_skipped")).contains("이번 고침은 리베레토로 보내지 않습니다."));
    assert!(rows(section(&page(s.served, "/modules/libretto.json"), "libretto-fix")).is_empty());
    let it = side_of(s.served);
    assert_eq!(
        (it["warn"].as_bool(), it["go"]["text"].as_str()),
        (Some(false), Some("달라진 곳 보기")),
        "안 보내기로 해도 가는 길은 남는다"
    );
    let b = block(&page(s.served, &format!("{CHECK}.json")), "send").clone();
    assert_eq!(codes(&b["notices"]), ["lib_resend_post", "lib_resend_keep", "lib_skipped"]);
    assert_eq!(names(&b["actions"]), ["libretto_send"]);
    assert!(b["hint"].is_null());
    // 안 보냄의 거절: 판이 맞지 않음, 노트가 아님. 판이 빠지면 API 까지 가지 않는다
    let r = post(s.served, &format!("{CHECK}/skip"), "v=99", &served_form());
    assert_eq!(location(&r), format!("{CHECK}?say=version_conflict"));
    let r = post(s.served, "/modules/libretto/send/201/skip", "v=1", &served_form());
    assert_eq!(location(&r), "/modules/libretto/send/201?say=not_found");
    let n = lib_calls(&calls).len();
    let mut j = served_form();
    j.retain(|(k, _)| *k != "Accept");
    j.push(("Accept", "application/json"));
    let r = post(s.served, &format!("{CHECK}/skip"), "", &j);
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("bad_form")));
    assert_eq!(lib_calls(&calls).len(), n);

    // 또 고치면 다시 묻는다. 보내면 리베레토에서도 고친 글이 있어 곁에 둠(다시 보낸 글은 대개 이렇다)
    edit_note(api.port, 3, json!({"title": "아침 생각"}));
    assert_eq!(rows(section(&page(s.served, "/modules/libretto.json"), "libretto-fix")).len(), 1);
    hook(api.port, "/libretto/_next", r#"{"state": "done", "answer": "held"}"#);
    let r = post(s.served, CHECK, &format!("v=4&print={LIB_PRINT_EDITED}&resend=1"), &served_form());
    assert_eq!(location(&r), format!("{NOTE}?did=lib_held"));
    assert_eq!(
        lib_calls(&calls).pop().unwrap().2,
        json!({"item": 301, "version": 4, "print": LIB_PRINT_EDITED, "actor": "user"}),
        "보내는 칸은 처음 보낼 때와 같다"
    );
    assert!(
        html(s.served, &format!("{NOTE}?did=lib_held"))
            .contains("새 글을 곁에 뒀습니다. 리베레토에서 열기로 가서 두 글을 견주어 골라 주세요.")
    );
    let it = side_of(s.served);
    assert_eq!(it["text"], "리베레토로 보냄 | 13:18 | 글의 원본은 리베레토 | 곁에 둔 새 글이 있음");
    assert_eq!((it["warn"].as_bool(), it["open"].as_str()), (Some(true), Some(&*format!("{LIB_SITE}/admin/drafts/engram-301"))));
    assert!(it["go"].is_null());
    let b = block(&page(s.served, &format!("{CHECK}.json")), "send").clone();
    assert_eq!(codes(&b["notices"]), ["libretto_after", "already_sent"], "받은 글과 같으면 다시 막는다");

    // 리베레토 목록이 그 rev 를 버렸다고 하면 같은 글도 다시 간다(초안으로 되살아남). 받으면 고친 글을 보냈다고 알린다
    let dropped = json!({"read_at": "2026-12-28T03:05:00Z", "error": null,
                         "answer": {"posts": [{"doc": "engram-301", "rev": 2, "state": "dropped", "title": "아침 생각"}]}});
    hook(api.port, "/libretto/_posts", &dropped.to_string());
    let b = block(&page(s.served, &format!("{CHECK}.json")), "send").clone();
    assert_eq!((b["code"].as_str(), b["diff"]["note"].as_str()), (Some("resend"), Some("지난번에 보낸 글과 견줌, 0곳")));
    assert!(html(s.served, CHECK).contains("제목과 본문이 지난번에 보낸 글과 같습니다."));
    hook(api.port, "/libretto/_next", r#"{"state": "done"}"#);
    let r = post(s.served, CHECK, &format!("v=4&print={LIB_PRINT_EDITED}&resend=1"), &served_form());
    assert_eq!(location(&r), format!("{NOTE}?did=lib_resent"));
    assert!(html(s.served, &format!("{NOTE}?did=lib_resent")).contains("고친 글을 리베레토로 보냈습니다."));
}

#[test]
fn bots_cannot_send_and_waiting_says_what_is_missing() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    turn_on(s.served);
    // 봇: 보내기 셋 모두 사람만(403), 확인 화면과 보낸 줄은 주인만인 읽기라 API 가 막는다, 노트 화면에 칸이 없다
    let bot = format!("Bearer {BOT_TOKEN}");
    let a = [("Authorization", bot.as_str()), ("Accept", "application/json")];
    for p in [CHECK.to_owned(), "/modules/libretto/sends/1/again".to_owned(), "/modules/libretto/sends/1/cancel".to_owned()] {
        let r = post(s.local, &p, &send_form(), &a);
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{p}");
    }
    let r = request(s.local, "GET", &format!("{CHECK}.json"), None, &[("Authorization", bot.as_str())]);
    assert_eq!(r.status, 403, "{}", r.text());
    let r = request(s.local, "GET", "/items/301.json", None, &[("Authorization", bot.as_str())]);
    assert!(r.json()["blocks"][0]["libretto"].is_null());
    // 이 맥 안 문(토큰 없이)은 나갈 글은 보이지만 보내는 단추가 없다
    let h = request(s.local, "GET", CHECK, None, &[]).text();
    assert!(h.contains("data-role=\"send-body\""), "{h}");
    assert!(!h.contains(&format!("action=\"{CHECK}\"")), "{h}");
    let origin = format!("http://127.0.0.1:{}", s.local);
    let r = post(s.local, CHECK, &send_form(), &[("Origin", origin.as_str()), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("local_read_only")));
    // 사람 기기 목록 밖 기기도 보기만
    let other = site_as(&api.url(), "", "botbox");
    assert_eq!(post(other.served, CHECK, &send_form(), &served_form()).status, 403);
    assert!(lib_calls(&calls).iter().all(|(p, _, _)| p != "/libretto/send"), "API 까지 가지 않는다");

    // 받는 주소와 토큰 파일이 없으면: 켜져도 연결 전, 무엇이 빠졌는지, 확인 화면은 막는다
    hook(api.port, "/libretto/_ready", r#"{"ready": false}"#);
    let v = page(s.served, "/modules.json");
    let c = blocks(&v).iter().find(|b| b["name"] == "libretto").unwrap();
    assert_eq!((c["state"].as_str(), c["in_menu"].as_bool()), (Some("waiting"), Some(true)));
    assert_eq!(field(c, "보내는 곳").as_deref(), Some("설정에 없음"));
    assert_eq!(field(c, "토큰").as_deref(), Some("없음"));
    let v = page(s.served, "/modules/libretto.json");
    let note = blocks(&v).iter().find(|b| b["code"] == "link_waiting").unwrap();
    assert!(note["text"].as_str().unwrap().contains("받는 주소와 토큰 파일이 없습니다"), "{note}");
    assert!(note["text"].as_str().unwrap().contains("[libretto] 에 url 과 token_file"), "{note}");
    assert!(html(s.served, "/now").contains(&format!("<a class=\"tab wn fold\" {LIB_TAB}>")));
    let b = block(&page(s.served, &format!("{CHECK}.json")), "send").clone();
    assert_eq!(codes(&b["notices"]), ["libretto_after", "link_not_ready"]);
    assert!(b["actions"].as_array().unwrap().is_empty());
    // 노트가 아닌 것은 확인 화면에서도 막는다
    let b = block(&page(s.served, "/modules/libretto/send/201.json"), "send").clone();
    assert!(codes(&b["notices"]).contains(&"link_not_note".to_owned()), "{b}");
}

#[test]
fn left_out_of_the_config_there_is_nothing_to_send() {
    let (api, seen, calls) = fake_api_calls(200);
    let s = site(&api.url(), "[modules]\nenabled = [\"work\"]\n");
    assert!(page(s.served, &format!("{NOTE}.json"))["blocks"][0]["libretto"].is_null());
    assert_eq!(request(s.served, "GET", CHECK, None, &served_headers()).status, 404);
    assert_eq!(request(s.served, "GET", "/modules/libretto/sends/1", None, &served_headers()).status, 404);
    let r = post(s.served, CHECK, &send_form(), &served_form());
    assert_eq!(location(&r), format!("{CHECK}?say=not_found"));
    assert!(lib_calls(&calls).is_empty());
    assert!(seen.lock().unwrap().iter().all(|(p, _)| !p.starts_with("/libretto")), "설정에 없으면 리베레토를 묻지 않는다");
}

/// 고친 노트의 확인 화면은 그 글이 지금 리베레토에서 어떤 상태인지에 맞는 말을 하고, 손볼 글에는 한 줄만 있다.
#[test]
fn an_edited_note_is_listed_once_and_the_notice_fits_the_post() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    turn_on(s.served);
    // 노트 화면을 사람이 열 때 목록을 먼저 묻는 것은 보낸 노트뿐이다(.json 은 묻지 않는다)
    let asked = |calls: &Calls| calls.lock().unwrap().iter().filter(|(_, p, _, _)| p == "/libretto/posts?item=301&fresh=1").count();
    html(s.served, NOTE);
    assert_eq!(asked(&calls), 0, "보낸 적 없는 노트");
    assert_eq!(location(&post(s.served, CHECK, &send_form(), &served_form())), format!("{NOTE}?did=lib_sent"));
    side_of(s.served);
    assert_eq!(asked(&calls), 0, ".json");
    html(s.served, NOTE);
    assert_eq!(asked(&calls), 1);

    edit_note(api.port, 1, json!({"body": format!("{NOTE_BODY}\n고친 문단.\n")}));
    let list = |state: &str, held: bool| {
        let mut l = lib_posts_example();
        l["posts"][0]["state"] = json!(state);
        l["posts"][0]["held"] = json!(held);
        hook(api.port, "/libretto/_posts", &json!({"read_at": "2026-12-28T03:05:00Z", "error": null, "answer": l}).to_string());
    };
    let says = || {
        let b = block(&page(s.served, &format!("{CHECK}.json")), "send").clone();
        assert_eq!(codes(&b["notices"]), ["lib_resend_post", "lib_resend_keep"], "{b}");
        b["notices"][0]["text"].as_str().unwrap().to_owned()
    };
    // 목록을 아직 못 받았으면 초안이어도 공개한 글이어도 맞는 말
    let t = says();
    assert!(t.starts_with("공개한 글은 그대로 있습니다.") && t.contains("아직 초안이면 초안이 고친 글로 바뀝니다."), "{t}");
    list("draft", false);
    let t = says();
    assert!(t.starts_with("리베레토의 초안이 고친 글로 바뀝니다.") && !t.contains("공개한 글"), "공개한 적 없는 초안: {t}");
    for state in ["going", "published", "editing"] {
        list(state, false);
        let t = says();
        assert!(t.starts_with("공개한 글은 그대로 있습니다. 리베레토에 고치는 글이 하나 생기고"), "{state}: {t}");
    }
    list("dropped", false);
    let t = says();
    assert!(t.starts_with("리베레토에서 버린 글입니다. 보내면 초안으로 돌아옵니다."), "{t}");
    let n = asked(&calls);
    html(s.served, CHECK);
    assert_eq!(asked(&calls), n + 1, "사람이 확인 화면을 열면 먼저 묻는다");

    // 손볼 글: 고친 노트는 한 줄(남은 칸이나 곁에 둔 새 글도 그 줄에), 다른 글은 그대로
    list("draft", false);
    let fix = rows(section(&page(s.served, "/modules/libretto.json"), "libretto-fix"));
    assert_eq!(titles(&fix), ["아침 생각", "겨울 산책 전에 볼 것"]);
    assert_eq!(metas(&fix[0]), ["초안", "책등 제목, 주소 남음", "보낸 뒤 고침", "14:02", "달라진 곳 보기"]);
    assert_eq!(fix[0]["href"], CHECK);
    list("draft", true);
    let fix = rows(section(&page(s.served, "/modules/libretto.json"), "libretto-fix"));
    assert_eq!(titles(&fix), ["아침 생각", "겨울 산책 전에 볼 것"]);
    assert_eq!(metas(&fix[0]), ["초안", "곁에 둔 새 글이 있음", "보낸 뒤 고침", "14:02", "달라진 곳 보기"]);
    // 이번에는 안 보냄: 리베레토에서 할 것으로 돌아온다
    let r = post(s.served, &format!("{CHECK}/skip"), "v=2", &served_form());
    assert_eq!(location(&r), format!("{NOTE}?did=lib_skipped"));
    let fix = rows(section(&page(s.served, "/modules/libretto.json"), "libretto-fix"));
    assert_eq!(titles(&fix), ["아침 생각", "겨울 산책 전에 볼 것"]);
    assert_eq!(metas(&fix[0]), ["초안", "곁에 둔 새 글이 있음", "리베레토에서 고르기", "13:18 고침"]);
    assert_eq!(fix[0]["href"], format!("{LIB_SITE}/admin/drafts/7/"));
}

fn metas(r: &Value) -> Vec<String> {
    r["meta"].as_array().unwrap().iter().map(|m| m.as_str().unwrap().to_owned()).collect()
}

fn titles(rows: &[Value]) -> Vec<String> {
    rows.iter().map(|r| r["title"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_list_shows_states_and_reads_and_opens_only_libretto_addresses() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    turn_on(s.served);
    let r = post(s.served, CHECK, &send_form(), &served_form());
    assert_eq!(location(&r), "/items/301?did=lib_sent");
    let list = lib_posts_example();
    hook(api.port, "/libretto/_posts", &json!({"read_at": "2026-12-28T03:05:00Z", "error": null, "answer": list}).to_string());

    let v = page(s.served, "/modules/libretto.json");
    assert!(blocks(&v).iter().all(|b| !b["code"].as_str().unwrap_or("").starts_with("libretto_posts")), "다 읽었으면 알림이 없다 {v}");
    assert_eq!(field(&blocks(&v)[0], "글 목록").as_deref(), Some("6편 | 12:05에 받음"));
    assert_eq!(field(&blocks(&v)[0], "손볼 글").as_deref(), Some("1개"), "곁에 둔 새 글은 손볼 글");

    // 손볼 글: 곁에 둔 새 글(고르기)이 먼저, 그다음 초안(마무리). 제목은 어드민 주소를 새 창으로
    let fix = rows(section(&v, "libretto-fix"));
    assert_eq!(titles(&fix), ["겨울 산책 전에 볼 것", "아침 생각"]);
    assert_eq!(metas(&fix[0]), ["고치는 중", "곁에 둔 새 글이 있음", "리베레토에서 고르기", "어제 고침"]);
    assert_eq!(
        (fix[0]["href"].as_str(), fix[0]["away"].as_bool(), fix[0]["flagged"].as_bool()),
        (Some(&*format!("{LIB_SITE}/admin/posts/walk/")), Some(true), Some(true))
    );
    assert_eq!(metas(&fix[1]), ["초안", "책등 제목, 주소 남음", "리베레토에서 마무리", "13:18 고침"]);
    assert_eq!(fix[1]["href"], format!("{LIB_SITE}/admin/drafts/7/"));

    // 나온 글: 올라가는 중이 먼저, 그다음 공개한 때가 새것부터. 읽음은 센 날과 함께
    let out = section(&v, "libretto-posts");
    assert_eq!(out["groups"][0]["label"], "읽음은 12월 22일부터 12월 28일까지");
    let out = rows(out);
    assert_eq!(titles(&out), ["막 올린 글", "제목 없음", "아주 긴 제목은 리베레토가 줄입니다...", "겨울 산책 전에 볼 것"]);
    assert_eq!(metas(&out[0]), ["올라가는 중", "리베레토에서 씀"]);
    assert_eq!(metas(&out[1]), ["12월 26일 공개", "31번 읽음", "리베레토에서 씀"]);
    assert_eq!(out[1]["href"], format!("{LIB_SITE}/home/"), "공개한 글은 공개 주소");
    assert!(out[2]["href"].is_null(), "https 가 아닌 주소는 링크로 두지 않는다");
    assert_eq!(metas(&out[3]), ["12월 20일 공개", "12번 읽음", "노트에서 보냄", "고치는 중"]);
    assert_eq!(out[3]["href"], format!("{LIB_SITE}/walk/"));

    // 버린 글. 보낸 노트는 목록에 있으니 「보낸 글」 구역이 없다
    let dropped = rows(section(&v, "libretto-dropped"));
    assert_eq!((titles(&dropped), dropped[0]["href"].is_null()), (vec!["제목 없음".to_owned()], true));
    assert_eq!(metas(&dropped[0]), ["12월 26일 토요일 버림", "노트에서 보냄"]);
    assert!(blocks(&v).iter().all(|b| b["section"] != "libretto-sent"), "{v}");

    // HTML: 리베레토 주소만 새 창 링크, 말줄임표 없음, 메뉴 칸은 경고 그림(곁에 둔 새 글)
    let h = html(s.served, "/modules/libretto");
    assert!(h.contains(&format!("href=\"{LIB_SITE}/home/\" target=\"_blank\" rel=\"noopener noreferrer\">제목 없음</a>")), "{h}");
    assert!(!h.contains("javascript:") && !h.contains('\u{2026}'), "{h}");
    assert!(!h.contains("hx-trigger=\"every"), "읽는 중이 아니면 다시 읽지 않는다");
    assert!(html(s.served, "/now").contains(&format!("<a class=\"tab wn fold\" {LIB_TAB}>")));

    // 사람이 HTML 을 열 때만 먼저 묻는다(fresh=1). .json, 다시 읽기(htmx)는 묻지 않는다
    let fresh = |calls: &Calls| calls.lock().unwrap().iter().filter(|(_, p, _, _)| p == "/libretto/posts?fresh=1").count();
    let n = fresh(&calls);
    assert!(n >= 1);
    page(s.served, "/modules/libretto.json");
    let mut hx = served_headers();
    hx.push(("HX-Request", "true"));
    assert_eq!(request(s.served, "GET", "/modules/libretto", None, &hx).status, 200);
    assert_eq!(fresh(&calls), n);

    // 노트 화면의 칸: 목록의 그 글 상태와 남은 칸, 여는 곳은 목록의 어드민 주소
    let it = page(s.served, &format!("{NOTE}.json"))["blocks"][0]["libretto"].clone();
    assert_eq!(it["text"], "리베레토 초안 | 책등 제목, 주소 남음 | 글의 원본은 리베레토");
    assert_eq!((it["state"].as_str(), it["open"].as_str()), (Some("sent"), Some(&*format!("{LIB_SITE}/admin/drafts/7/"))));

    // 못 읽으면 경고하고 마지막 목록을 그대로 보인다. 메뉴 칸도 경고 그림
    hook(api.port, "/libretto/_posts", &json!({"read_at": "2026-12-28T03:05:00Z", "error": "connection_off", "answer": list}).to_string());
    let v = page(s.served, "/modules/libretto.json");
    let warn = blocks(&v).iter().find(|b| b["code"] == "libretto_posts_failed").unwrap_or_else(|| panic!("{v}"));
    assert_eq!(
        warn["text"],
        "리베레토 쪽 연결이 꺼져 있습니다. 아래는 마지막으로 받은 목록입니다(받은 때 12:05). 이 화면을 열 때와 한 시간마다 다시 묻습니다."
    );
    assert_eq!(rows(section(&v, "libretto-posts")).len(), 4);

    // 처음 읽는 중: 알림과 잠시 뒤 다시 읽기. 받기 전 보낸 글은 「보낸 글」에
    hook(api.port, "/libretto/_posts", r#"{"read_at": null, "error": null, "reading": true, "answer": null}"#);
    let v = page(s.served, "/modules/libretto.json");
    assert!(blocks(&v).iter().any(|b| b["code"] == "libretto_posts_reading"), "{v}");
    assert_eq!(rows(section(&v, "libretto-sent")).len(), 1);
    let h = html(s.served, "/modules/libretto");
    assert!(h.contains("hx-trigger=\"every 5s\""), "{h}");
    let h = html(s.served, "/now");
    assert!(h.contains(&format!("<a class=\"tab fold\" {LIB_TAB}>")), "읽는 중은 경고가 아니다 {h}");

    // 끄면 목록을 묻지도 보이지도 않는다
    let r = post(s.served, "/modules/libretto", "on=0", &served_form());
    assert_eq!(location(&r), "/modules?did=door_shut&module=libretto");
    let n = calls.lock().unwrap().iter().filter(|(_, p, _, _)| p.starts_with("/libretto/posts")).count();
    let v = page(s.served, "/modules/libretto.json");
    html(s.served, "/modules/libretto");
    assert!(blocks(&v).iter().all(|b| b["section"] != "libretto-posts" && b["section"] != "libretto-fix"));
    assert_eq!(calls.lock().unwrap().iter().filter(|(_, p, _, _)| p.starts_with("/libretto/posts")).count(), n);
}

/// 론도까지 켜면 모듈 칸이 넷(회계, 원고, 론도, 리베레토)이라 넷째인 리베레토는 `.tfold` 다: 768~1199 위 막대에서는 접혀
/// 「연결」로 가고, 1200 부터는 위 막대를 넓혀 보인다(parts.css, 보이는 것은 browser.rs 의 libretto_pages_fit_every_width).
#[test]
fn the_fourth_module_tab_folds_only_on_the_narrow_top_bar() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    turn_on(s.served);
    let r = post(s.served, "/modules/rondo", "on=1", &served_form());
    assert_eq!(r.status, 303, "{}", r.text());
    let h = html(s.served, "/now");
    assert!(h.contains("<a class=\"tab fold\" href=\"/modules/rondo\" data-role=\"tab\" data-module=\"rondo\">"), "{h}");
    assert!(h.contains(&format!("<a class=\"tab fold tfold\" {LIB_TAB}>")), "{h}");
}
