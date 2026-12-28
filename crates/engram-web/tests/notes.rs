//! 노트 손보기 시험(12/28 옛 화면에서 옮김): 새 노트(`/notes/new`, 없는 링크에서), 긴 노트 고치기(다섯 쪽까지 이어 붙여 저장),
//! 버전 관리(목록, 읽기, 지금 글과 비교, 되돌리기), 태그(거르기, 미리 보기, 바꾸기, 되돌리기), 그림과 파일 올리기(본문 칸, 항목 화면).
//! 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다. 값은 모두 지어낸 것이다.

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

fn sent(calls: &Calls, method: &str, path: &str) -> Vec<Value> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == method && p.split('?').next() == Some(path))
        .map(|(_, _, _, b)| b.clone())
        .collect()
}

fn asked(calls: &Calls, path: &str) -> usize {
    calls.lock().unwrap().iter().filter(|(_, p, _, _)| p.starts_with(path)).count()
}

fn json_form() -> Vec<(&'static str, &'static str)> {
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    h
}

fn bot_post(port: u16, path: &str, body: &Value) -> Resp {
    let auth = format!("Bearer {BOT_TOKEN}");
    let h = [("Authorization", auth.as_str()), ("Content-Type", "application/json"), ("Accept", "application/json")];
    post(port, path, &body.to_string(), &h)
}

const B: &str = "----noteb0undary";

/// 양식 본문(multipart): 글 칸 몇 개와 파일 하나(이름, 형식, 바이트).
fn multipart(fields: &[(&str, &str)], file: Option<(&str, &str, &[u8])>) -> Vec<u8> {
    let mut b = Vec::new();
    for (k, v) in fields {
        b.extend_from_slice(format!("--{B}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    if let Some((name, mime, data)) = file {
        b.extend_from_slice(
            format!("--{B}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n")
                .as_bytes(),
        );
        b.extend_from_slice(data);
        b.extend_from_slice(b"\r\n");
    }
    b.extend_from_slice(format!("--{B}--\r\n").as_bytes());
    b
}

fn upload(port: u16, path: &str, body: &[u8], accept: &str) -> Resp {
    let ctype = format!("multipart/form-data; boundary={B}");
    let mut h = served_headers();
    h.push(("Origin", "https://mac.example:8769"));
    h.push(("Content-Type", ctype.as_str()));
    h.push(("Accept", accept));
    request(port, "POST", path, Some(body), &h)
}

#[test]
fn new_notes_put_the_title_on_the_first_line() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 노트 목록 머리에 새 노트와 태그로 가는 길
    let html = request(s.served, "GET", "/notes", None, &served_headers()).text();
    assert!(html.contains("href=\"/notes/new\"") && html.contains("href=\"/tags\""), "{html}");

    // 없는 링크에서 오면 그 이름이 제목 칸에. 본문 칸은 그림과 파일을 받는다
    let html = request(s.served, "GET", &format!("/notes/new?title={}", enc("장보기 목록")), None, &served_headers()).text();
    assert!(html.contains("<form class=\"edit\" method=\"post\" action=\"/notes/new\""), "{html}");
    assert!(html.contains("name=\"title\" value=\"장보기 목록\""), "{html}");
    assert!(html.contains("data-up=\"/files\""), "{html}");
    assert!(html.contains("/assets/up.js"), "올리는 칸이 있는 쪽만 올리기 스크립트를 읽는다");
    let key = html.split("name=\"key\" value=\"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    assert_eq!(key.len(), 32);
    let now = request(s.served, "GET", "/now", None, &served_headers()).text();
    assert!(!now.contains("/assets/up.js"));

    // 만들기: 제목 칸은 본문 첫 줄 # 제목으로, 태그는 띄어 쓴 여럿
    let form = format!("key=abcdefgh12345678&title={}&body={}&tags={}", enc("장보기 목록"), enc("- 우유\r\n- 예시 빵"), enc("#생활 메모"));
    let r = post(s.served, "/notes/new", &form, &served_form());
    let to = location(&r).to_owned();
    assert!(to.starts_with("/items/") && to.ends_with("?did=note_made"), "{to}");
    let b = sent(&calls, "POST", "/capture").pop().unwrap();
    assert_eq!(
        (&b["source_key"], &b["said_by"], &b["actor"], &b["items"][0]["kind"]),
        (&json!("web:abcdefgh12345678"), &json!("user"), &json!("user"), &json!("note"))
    );
    assert_eq!(b["items"][0]["title"], "장보기 목록");
    assert_eq!(b["items"][0]["body"], "# 장보기 목록\n\n- 우유\n- 예시 빵");
    assert_eq!(b["items"][0]["tags"], json!(["생활", "메모"]));
    // 같은 양식을 두 번 보내도 노트는 하나
    assert_eq!(location(&post(s.served, "/notes/new", &form, &served_form())), to);
    let page = request(s.served, "GET", &to, None, &served_headers()).text();
    assert!(page.contains("노트 장보기 목록") || page.contains("data-code=\"note_made\""), "{page}");

    // 본문이 # 제목으로 시작하면 그 줄이 제목이다(제목 칸이 비어도)
    let form = format!("key=abcdefgh12345679&title=&body={}&tags=", enc("# 저녁 생각\n글"));
    let _ = location(&post(s.served, "/notes/new", &form, &served_form()));
    let b = sent(&calls, "POST", "/capture").pop().unwrap();
    assert_eq!((&b["items"][0]["title"], &b["items"][0]["body"]), (&json!("저녁 생각"), &json!("# 저녁 생각\n글")));

    // 제목이 없으면 친 글을 그대로 둔 양식을 다시 그린다
    let n = sent(&calls, "POST", "/capture").len();
    let r = post(s.served, "/notes/new", &format!("key=abcdefgh1234567a&title=&body={}&tags=x", enc("제목 없는 글")), &served_form());
    assert_eq!(r.status, 422);
    let html = r.text();
    assert!(html.contains("data-code=\"empty_title\""), "{html}");
    assert!(html.contains(">제목 없는 글</textarea>") && html.contains("name=\"tags\" value=\"x\""), "{html}");
    assert_eq!(sent(&calls, "POST", "/capture").len(), n);

    // .json 으로도 만든다. 봇은 노트를 만들지 않는다(사람만)
    let r = post(s.served, "/notes/new", &format!("title={}&body=", enc("빈 노트")), &json_form());
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    assert_eq!((v["did"].as_str(), v["item"]["title"].as_str()), (Some("note_made"), Some("빈 노트")));
    assert_eq!(sent(&calls, "POST", "/capture").pop().unwrap()["items"][0]["body"], "# 빈 노트");
    let r = bot_post(s.local, "/notes/new", &json!({"title": "봇 노트", "body": ""}));
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
    let v = request(s.served, "GET", "/notes/new.json", None, &served_headers()).json();
    assert_eq!(v["blocks"][0]["action"]["path"], "/notes/new");
    assert_eq!(v["blocks"][0]["upload"]["path"], "/files");
}

#[test]
fn long_notes_save_the_whole_body() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let whole = LONG_PARTS.concat();
    // 세 쪽을 이어 붙인 본문 전부를 고쳐 저장한다(whole_body)
    let form = format!("v=4&title={}&body={}&tags=", enc("긴 글"), enc(&format!("{whole} 덧붙인 글.")));
    assert_eq!(location(&post(s.served, "/items/302", &form, &served_form())), "/items/302?did=saved");
    let b = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!((&b["changes"]["body"], &b["whole_body"]), (&json!(format!("{whole} 덧붙인 글.")), &json!(true)));
    // 뒤 쪽까지 같으면 본문은 보내지 않는다
    let n = sent(&calls, "PUT", "/item").len();
    let (api2, _, calls2) = fake_api_calls(200);
    let s2 = site(&api2.url(), "");
    let form = format!("v=4&title={}&body={}&tags=", enc("긴 글"), enc(&whole));
    assert_eq!(location(&post(s2.served, "/items/302", &form, &served_form())), "/items/302?did=unchanged");
    assert!(sent(&calls2, "PUT", "/item").is_empty());
    assert_eq!(sent(&calls, "PUT", "/item").len(), n);

    // 읽는 사이 판이 바뀐 본문은 고치지 않는다(양식을 열 때 알리고, 보내면 판이 다르다고 거절한다)
    let v = request(s.served, "GET", "/items/306.json?edit=1", None, &served_headers()).json();
    assert_eq!(v["blocks"][0]["edit"]["body_off"], "body_seam");
    let r = post(s.served, "/items/306", &format!("v=8&title={}&body=x&tags=", enc("바뀐 글")), &served_form());
    assert_eq!(r.status, 409);
    assert!(r.text().contains("data-code=\"version_conflict\""));
}

#[test]
fn versions_list_read_compare_and_restore() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let page = request(s.served, "GET", "/items/307", None, &served_headers()).text();
    assert!(page.contains("href=\"/items/307/versions\" data-role=\"versions-open\""), "{page}");

    // 목록: 새것부터, 같은 사람이 10분 안에 이어 쓴 버전은 접는다. 지금 버전에 표시
    let html = request(s.served, "GET", "/items/307/versions", None, &served_headers()).text();
    assert!(html.contains("<h1>버전 관리</h1>") && html.contains("<a class=\"nm\" href=\"/items/307\">고친 노트</a>"), "{html}");
    let rows: Vec<&str> = html.split("data-role=\"version-row\" data-v=\"").skip(1).map(|r| r.split('"').next().unwrap()).collect();
    assert_eq!(rows, ["5", "4", "2", "1"]);
    assert!(html.contains("10분 안에 이어 쓴 버전 1개"), "{html}");
    assert!(html.contains("<span class=\"now\">지금</span>"), "{html}");
    assert!(html.contains("href=\"/items/307/versions?v=2\""), "{html}");
    assert!(!html.contains("data-role=\"version\""), "고르기 전에는 버전 하나를 그리지 않는다");

    // 옛 버전 읽기: 그때 글, 읽기와 비교 칩, 되돌리기(지금 판을 함께 보낸다)
    let html = request(s.served, "GET", "/items/307/versions?v=2", None, &served_headers()).text();
    assert!(html.contains("data-role=\"version\" data-v=\"2\" data-mode=\"read\""), "{html}");
    assert!(html.contains("둘째 글."), "{html}");
    assert!(html.contains("href=\"/items/307/versions?v=2&amp;cmp=1\""), "{html}");
    assert!(html.contains("action=\"/items/307/versions/2/restore\""), "{html}");
    assert!(html.contains("name=\"cur\" value=\"5\""), "{html}");
    // 본문을 바꾸지 않은 판을 고르면 그 앞의 버전을 보인다
    let v = request(s.served, "GET", "/items/307/versions.json?v=3", None, &served_headers()).json();
    assert_eq!(v["blocks"][0]["shown"]["version"], "2");
    // 지금 버전은 되돌리기도 비교도 없다
    let v = request(s.served, "GET", "/items/307/versions.json?v=5", None, &served_headers()).json();
    let shown = &v["blocks"][0]["shown"];
    assert_eq!(
        (shown["current"].as_bool(), &shown["restore"], shown["tabs"].as_array().map(Vec::len)),
        (Some(true), &Value::Null, Some(0))
    );
    assert_eq!(v["blocks"][0]["versions"][0]["folded"][0]["version"], "4");

    // 지금 글과 비교: 줄 안에서 바뀐 곳만 표시한다
    let html = request(s.served, "GET", "/items/307/versions?v=2&cmp=1", None, &served_headers()).text();
    assert!(html.contains("data-mode=\"compare\""), "{html}");
    assert!(html.contains("<del><span class=\"vh\">"), "{html}");
    assert!(html.contains("둘째</del>") && html.contains("셋째</ins>"), "{html}");
    assert_eq!(asked(&calls, "/item/version/compare?id=307&v=2"), 1);

    // 되돌리기: 본문만 그 버전의 것으로(PUT /item body_from_version, 본 판 검사)
    let r = post(s.served, "/items/307/versions/2/restore", "cur=5", &served_form());
    assert_eq!(location(&r), "/items/307?did=version_restored");
    let b = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!(
        (&b["body_from_version"], &b["expected_version"], &b["changes"], &b["actor"]),
        (&json!(2), &json!(5), &json!({}), &json!("user"))
    );
    let page = request(s.served, "GET", "/items/307?did=version_restored", None, &served_headers()).text();
    assert!(page.contains("옛 버전의 본문으로 되돌렸습니다"), "{page}");
    // 같은 양식을 두 번 누르면 둘째도 첫째의 답(다시 되돌리지 않는다)
    let n = sent(&calls, "PUT", "/item").len();
    let r = post(s.served, "/items/307/versions/2/restore", "cur=5", &served_form());
    assert_eq!(location(&r), "/items/307?did=version_restored");
    assert_eq!(sent(&calls, "PUT", "/item").len(), n);
    // 그사이 바뀌었으면(읽은 판이 낡음) 거절하고 그 버전으로 돌아간다
    let r = post(s.served, "/items/307/versions/2/restore", "cur=4", &served_form());
    assert_eq!(location(&r), "/items/307/versions?v=2&say=version_conflict");
    let html = request(s.served, "GET", "/items/307/versions?v=2&say=version_conflict", None, &served_headers()).text();
    assert!(html.contains("data-code=\"version_conflict\""), "{html}");
    // 없는 버전, 노트가 아닌 항목
    assert_eq!(
        location(&post(s.served, "/items/307/versions/0/restore", "cur=6", &served_form())),
        "/items/307/versions?v=0&say=version_gone"
    );
    assert_eq!(request(s.served, "GET", "/items/202/versions", None, &served_headers()).status, 404);
    assert_eq!(request(s.served, "GET", "/items/307/versions?v=0", None, &served_headers()).status, 404);
    // 봇은 읽기만
    let r = bot_post(s.local, "/items/307/versions/2/restore", &json!({"cur": "6"}));
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
    let md = request(s.served, "GET", "/items/307/versions.md?v=2", None, &served_headers()).text();
    assert!(md.contains("버전 2") && md.contains("POST /items/307/versions/2/restore"), "{md}");
}

#[test]
fn tags_preview_apply_and_undo() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let html = request(s.served, "GET", "/tags", None, &served_headers()).text();
    // 거르기 칩, 작업 칸, 고를 태그, 최근 작업(되돌린 것은 되돌리기 없음), 합친 이름
    assert!(html.contains("href=\"/tags?max=1\"") && html.contains("href=\"/tags?max=4\""), "{html}");
    assert!(html.contains("<form class=\"edit tagf\" method=\"get\" action=\"/tags\""), "{html}");
    assert!(html.contains("name=\"t\" value=\"요리법\""), "{html}");
    assert!(html.contains("action=\"/tags/ops/71/undo\"") && !html.contains("action=\"/tags/ops/70/undo\""), "{html}");
    assert!(html.contains("합치기 요리법 -&gt; 요리"), "{html}");
    assert!(html.contains("레시피 -&gt; 요리법"), "{html}");
    assert!(!html.contains("data-role=\"tag-preview\""));
    // 한 번 쓴 태그만
    let v = request(s.served, "GET", "/tags.json?max=1", None, &served_headers()).json();
    let tags: Vec<&str> = v["blocks"][0]["tags"].as_array().unwrap().iter().map(|t| t["tag"].as_str().unwrap()).collect();
    assert_eq!(tags, ["요리법"]);
    assert_eq!(asked(&calls, "/tags?max=1"), 1);

    // 미리 보기: 바뀔 항목 수와 예시, 바꾸기 단추(고른 것 그대로). API 에는 apply 없이 묻는다
    let q = format!("/tags?look=1&op=merge&to={}&t={}&t={}", enc("요리"), enc("요리법"), enc("생각"));
    let html = request(s.served, "GET", &q, None, &served_headers()).text();
    assert!(html.contains("data-role=\"tag-preview\""), "{html}");
    assert!(html.contains("항목 4개의 태그가 바뀝니다."), "{html}");
    assert!(html.contains("<li>아침 생각</li>"), "{html}");
    assert!(html.contains("action=\"/tags/change\""), "{html}");
    assert!(html.contains("name=\"t\" value=\"요리법\" checked"), "고른 태그는 고른 채로: {html}");
    let b = sent(&calls, "POST", "/tags").pop().unwrap();
    assert_eq!((&b["op"], &b["tags"], &b["target"], b.get("apply")), (&json!("merge"), &json!(["요리법", "생각"]), &json!("요리"), None));
    // 보호하는 태그는 API 가 거절한다. 이름 바꾸기에 둘을 고르면 묻지 않고 거절한다
    let html = request(s.served, "GET", &format!("/tags?look=1&op=delete&t={}", enc("고정")), None, &served_headers()).text();
    assert!(html.contains("보호하는 태그라 바꾸지 않습니다.") && !html.contains("action=\"/tags/change\""), "{html}");
    let n = sent(&calls, "POST", "/tags").len();
    let html =
        request(s.served, "GET", &format!("/tags?look=1&op=rename&to=x&t={}&t={}", enc("요리"), enc("생각")), None, &served_headers())
            .text();
    assert!(html.contains("이름 바꾸기는 태그를 하나만 고릅니다."), "{html}");
    assert_eq!(sent(&calls, "POST", "/tags").len(), n);

    // 바꾸기: apply 로 보내고 태그 화면으로(되돌리기 알림)
    let form = format!("op=merge&to={}&t={}&t={}", enc("요리"), enc("요리법"), enc("생각"));
    assert_eq!(location(&post(s.served, "/tags/change", &form, &served_form())), "/tags?did=tag_changed&n=4&undo=72");
    let b = sent(&calls, "POST", "/tags").pop().unwrap();
    assert_eq!((&b["apply"], &b["actor"], &b["target"]), (&json!(true), &json!("user"), &json!("요리")));
    let html = request(s.served, "GET", "/tags?did=tag_changed&n=4&undo=72", None, &served_headers()).text();
    assert!(html.contains("태그를 바꿨습니다. 항목 4개") && html.contains("action=\"/tags/ops/72/undo\""), "{html}");
    // 같은 양식을 두 번 누르면 둘째도 첫째의 답(바꾼 수와 되돌리기)을 받는다. 다시 보내지 않는다(빈 작업을 남기지 않게)
    let n = sent(&calls, "POST", "/tags").len();
    assert_eq!(location(&post(s.served, "/tags/change", &form, &served_form())), "/tags?did=tag_changed&n=4&undo=72");
    assert_eq!(sent(&calls, "POST", "/tags").len(), n);
    // 거르기를 지킨다
    let form = format!("op=delete&t={}&max=1", enc("요리법"));
    assert_eq!(location(&post(s.served, "/tags/change", &form, &served_form())), "/tags?max=1&did=tag_changed&n=2&undo=72");
    assert_eq!(location(&post(s.served, "/tags/change", "op=merge&to=&t=a", &served_form())), "/tags?say=tag_target");
    assert_eq!(
        location(&post(s.served, "/tags/change", &format!("op=delete&t={}", enc("고정")), &served_form())),
        "/tags?say=tag_protected"
    );

    // 되돌리기
    assert_eq!(location(&post(s.served, "/tags/ops/71/undo", "", &served_form())), "/tags?did=tag_undone&n=3");
    assert_eq!(sent(&calls, "POST", "/tags/undo").pop().unwrap(), json!({"op_id": 71, "actor": "user"}));
    assert_eq!(location(&post(s.served, "/tags/ops/70/undo", "max=4", &served_form())), "/tags?max=4&say=tag_op_gone");

    // 봇은 보기만(작업 칸 없음), 바꾸기는 사람만
    let auth = format!("Bearer {BOT_TOKEN}");
    let html = request(s.local, "GET", "/tags", None, &[("Authorization", auth.as_str())]).text();
    assert!(!html.contains("tagf") && html.contains("요리법"), "{html}");
    let r = bot_post(s.local, "/tags/change", &json!({"op": "delete", "t": "요리법"}));
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
}

#[test]
fn uploads_put_pictures_and_files_into_the_body() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let png: Vec<u8> = (0..PNG_HEX.len()).step_by(2).map(|i| u8::from_str_radix(&PNG_HEX[i..i + 2], 16).unwrap()).collect();
    // 항목 화면: 파일 올리기 링크와 양식(스크립트 없이 된다)
    let html = request(s.served, "GET", "/items/301", None, &served_headers()).text();
    assert!(html.contains("href=\"/items/301?up=1\" data-role=\"upload-open\""), "{html}");
    let html = request(s.served, "GET", "/items/301?up=1", None, &served_headers()).text();
    assert!(html.contains("action=\"/items/301/files\" enctype=\"multipart/form-data\" data-shrink"), "{html}");
    assert!(html.contains("name=\"v\" value=\"1\"") && html.contains("type=\"file\" name=\"file\""), "{html}");

    // 그림은 /image 로, 본문 끝에 넣어 저장한다(본 판 검사)
    let r = upload(s.served, "/items/301/files", &multipart(&[("v", "1")], Some(("사진.png", "image/png", &png))), "text/html");
    assert_eq!(location(&r), "/items/301?did=uploaded");
    let b = sent(&calls, "POST", "/image").pop().unwrap();
    assert_eq!((&b["mime"], &b["hex"], &b["actor"]), (&json!("image/png"), &json!(PNG_HEX), &json!("user")));
    let b = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!((&b["expected_version"], &b["whole_body"]), (&json!(1), &json!(true)));
    assert_eq!(b["changes"]["body"], format!("{}\n\n![그림](/img/21)", NOTE_BODY.trim_end()));
    // 같은 판에 같은 파일을 두 번 누르면 둘째도 첫째의 답(「다른 곳에서 먼저 바뀌었다」가 아니라). 다시 올리지 않는다
    let n = (sent(&calls, "POST", "/image").len(), sent(&calls, "PUT", "/item").len());
    let r = upload(s.served, "/items/301/files", &multipart(&[("v", "1")], Some(("사진.png", "image/png", &png))), "text/html");
    assert_eq!(location(&r), "/items/301?did=uploaded");
    assert_eq!((sent(&calls, "POST", "/image").len(), sent(&calls, "PUT", "/item").len()), n);
    // 그 밖의 파일은 /file 로, 링크 글의 대괄호는 소괄호로
    let r = upload(
        s.served,
        "/items/301/files",
        &multipart(&[("v", "2")], Some(("보고서 [최종].pdf", "application/pdf", b"%PDF-1"))),
        "text/html",
    );
    assert_eq!(location(&r), "/items/301?did=uploaded");
    let b = sent(&calls, "POST", "/file").pop().unwrap();
    assert_eq!((&b["name"], &b["mime"], &b["hex"]), (&json!("보고서 [최종].pdf"), &json!("application/pdf"), &json!("255044462d31")));
    assert!(
        sent(&calls, "PUT", "/item").pop().unwrap()["changes"]["body"].as_str().unwrap().ends_with("\n\n[보고서 (최종).pdf](/file/22)")
    );
    // 옛 판, 빈 파일(고르지 않은 것과 같다), 파일 없음은 양식으로 돌아가 알린다
    let back = |body: Vec<u8>| location(&upload(s.served, "/items/301/files", &body, "text/html")).to_owned();
    assert_eq!(back(multipart(&[("v", "1")], Some(("a.png", "image/png", &png)))), "/items/301?up=1&say=version_conflict");
    assert_eq!(back(multipart(&[("v", "3")], Some(("a.png", "image/png", b"")))), "/items/301?up=1&say=file_none");
    assert_eq!(back(multipart(&[("v", "3")], None)), "/items/301?up=1&say=file_none");
    let html = request(s.served, "GET", "/items/301?up=1&say=file_none", None, &served_headers()).text();
    assert!(html.contains("data-code=\"file_none\"") && html.contains("data-role=\"item-upload\""), "{html}");

    // 긴 노트: 이어 붙인 본문 끝에. 더 긴 노트는 거절
    let r = upload(s.served, "/items/302/files", &multipart(&[("v", "4")], Some(("a.png", "image/png", &png))), "text/html");
    assert_eq!(location(&r), "/items/302?did=uploaded");
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap()["changes"]["body"], format!("{}\n\n![그림](/img/21)", LONG_PARTS.concat()));
    let r = upload(s.served, "/items/305/files", &multipart(&[("v", "6")], Some(("a.png", "image/png", &png))), "text/html");
    assert_eq!(location(&r), "/items/305?up=1&say=body_long");
    // 할 일에는 올리지 않는다
    let r = upload(s.served, "/items/202/files", &multipart(&[("v", "2")], Some(("a.png", "image/png", &png))), "application/json");
    assert_eq!((r.status, r.json()["error"].as_str()), (404, Some("not_found")));

    // 본문 칸의 붙여넣기(스크립트): 넣을 마크다운을 JSON 으로
    let r = upload(s.served, "/files", &multipart(&[], Some(("붙여 넣은 그림.png", "image/png", &png))), "application/json");
    assert_eq!(r.status, 200, "{}", r.text());
    let v = r.json();
    assert_eq!((v["kind"].as_str(), v["markdown"].as_str()), (Some("image"), Some("![그림](/img/21)")));
    let r = upload(s.served, "/files", &multipart(&[], Some(("C:\\fakepath\\표.csv", "text/csv", b"a,b"))), "application/json");
    assert_eq!(r.json()["markdown"], "[표.csv](/file/22)");
    // 2MB 를 넘는 그림은 파일로 붙는다(스크립트가 줄이지 못했을 때)
    let big = vec![0u8; 2 * 1024 * 1024 + 1];
    let r = upload(s.served, "/files", &multipart(&[], Some(("큰 그림.png", "image/png", &big))), "application/json");
    assert_eq!(r.json()["kind"], "file");
    let r = upload(s.served, "/files", &multipart(&[], None), "application/json");
    assert_eq!((r.status, r.json()["error"].as_str()), (400, Some("file_none")));

    // 봇은 올리지 않는다(사람만)
    let auth = format!("Bearer {BOT_TOKEN}");
    let ctype = format!("multipart/form-data; boundary={B}");
    let h = [("Authorization", auth.as_str()), ("Content-Type", ctype.as_str()), ("Accept", "application/json")];
    let r = request(s.local, "POST", "/files", Some(&multipart(&[], Some(("a.png", "image/png", &png)))), &h);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
}
