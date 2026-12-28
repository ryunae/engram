//! 노트 틀(옛 화면 `/types` 에서 옮김, 2026-12-29): 틀 목록과 새 틀, 틀 하나의 칸 목록, 칸 추가, 선택지 추가, 보이는 이름 바꾸기,
//! 본문 틀. 사람은 serve 문의 사람 기기, 봇은 토큰으로 보낸다. 틀과 칸은 지어낸 것이다.

mod common;

use common::types::*;
use common::*;
use engram_core::py::quote_plus;
use engram_testkit::http::{Resp, request};
use serde_json::Value;

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn get_json(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    let doc = r.json();
    doc["blocks"].as_array().unwrap().iter().find(|b| b["role"] == "types").cloned().unwrap_or_else(|| panic!("types 칸 없음: {doc}"))
}

fn post(port: u16, path: &str, body: &str) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), &served_form())
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

fn sent(calls: &Calls, method: &str, path: &str) -> Vec<Value> {
    calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == method && p == path).map(|(_, _, _, b)| b.clone()).collect()
}

fn href(name: &str) -> String {
    format!("/types/{}", quote_plus(name).replace('.', "%2E"))
}

fn attr_all(html: &str, role: &str, name: &str) -> Vec<String> {
    html.split(&format!("data-role=\"{role}\""))
        .skip(1)
        .filter_map(|part| {
            let tag = &part[..part.find('>').unwrap()];
            tag.split(&format!("{name}=\"")).nth(1).map(|s| s[..s.find('"').unwrap()].to_owned())
        })
        .collect()
}

#[test]
fn list_puts_editable_note_types_first() {
    let (api, _, _) = types_api();
    let s = site(&api.url(), "");
    let html = get(s.served, "/types").text();
    assert_eq!(attr_all(&html, "type", "data-name"), [EMPTY, BOOK, DOTTED, STRICT, CLIENT, ROUTINE]);
    assert!(html.contains(&format!("href=\"{}\"", href(BOOK))) && html.contains(&format!("href=\"{}\"", href(DOTTED))), "{html}");
    assert!(html.contains("data-role=\"type-new\"") && html.contains("action=\"/types\""), "{html}");
    // 둘째 줄: 노트가 아닌 틀만 종류, 칸 수, 본문 틀
    assert!(html.contains("<span>칸 3개</span><span class=\"sep\" aria-hidden=\"true\"> | </span><span>본문 틀 있음</span>"), "{html}");
    assert!(html.contains("<span>프로젝트</span>"), "{html}");
    let v = get_json(s.served, "/types.json");
    assert_eq!(v["types"].as_array().unwrap().len(), 6);
    assert_eq!(v["types"][1]["href"], href(BOOK));
    assert_eq!(v["new"]["path"], "/types");
    let md = get(s.served, "/types.md").text();
    assert!(md.contains("## 틀 6\n") && md.contains(&format!("- [{BOOK}]({}.md) | 칸 3개 | 본문 틀 있음\n", href(BOOK))), "{md}");
}

#[test]
fn one_type_shows_props_and_forms_only_when_editable() {
    let (api, _, _) = types_api();
    let s = site(&api.url(), "");
    let html = get(s.served, &href(BOOK)).text();
    assert_eq!(attr_all(&html, "type-prop", "data-name"), ["state", "쪽", "아무"]);
    // 칸 줄은 누르면 펼친다. 선택지 추가는 선택지가 있는 고르기 칸에만
    assert_eq!(html.matches("data-role=\"type-label\"").count(), 3, "{html}");
    assert_eq!(html.matches("data-role=\"type-option\"").count(), 1, "{html}");
    assert!(html.contains("<span>고르기</span><span class=\"sep\" aria-hidden=\"true\"> | </span><span>읽는 중, 다 읽음</span>"), "{html}");
    assert!(html.contains("<span>꼭 채움</span>"), "{html}");
    assert!(html.contains("data-role=\"type-add\"") && html.contains("data-role=\"type-body\""), "{html}");
    assert!(html.contains("name=\"type\" value=\"독서 기록\"") && html.contains("name=\"v\" value=\"3\""), "{html}");
    assert!(html.contains("{{title}}\n{{date}}</textarea>"), "{html}");
    assert!(html.contains("href=\"/types\""), "올라가는 길 {html}");
    let v = get_json(s.served, &format!("{}.json", href(BOOK)));
    assert_eq!((v["name"].as_str(), v["version"].as_i64(), v["editable"].as_bool()), (Some(BOOK), Some(3), Some(true)));
    assert_eq!(v["props"][0]["label"], "상태");
    assert!(v["props"][0]["add_option"].is_object() && v["props"][1]["add_option"].is_null());
    // 점과 빈칸이 있는 이름도 같은 주소로 열린다(.md 끝말과 헷갈리지 않는다)
    let html = get(s.served, &href(DOTTED)).text();
    assert!(html.contains("<h1>책.md 메모</h1>") && html.contains("칸이 없습니다."), "{html}");
    assert_eq!(get_json(s.served, &format!("{}.json", href(DOTTED)))["name"], DOTTED);
    // 루틴, 프로젝트 틀은 보기만
    for name in [ROUTINE, CLIENT] {
        let html = get(s.served, &href(name)).text();
        assert!(html.contains("여기서 고치지 않는 틀입니다."), "{name} {html}");
        for not in ["data-role=\"type-label\"", "data-role=\"type-add\"", "data-role=\"type-body\""] {
            assert!(!html.contains(not), "{name} {not}");
        }
    }
    assert_eq!(get(s.served, "/types/%EC%97%86%EC%9D%8C").status, 404);
    // 봇 토큰은 읽기만(양식이 없다)
    let bot = format!("Bearer {BOT_TOKEN}");
    let html = request(s.local, "GET", &href(BOOK), None, &[("Authorization", &bot)]).text();
    assert!(html.contains("data-role=\"type-prop\"") && !html.contains("data-role=\"type-add\"") && !html.contains("type-label"), "{html}");
}

#[test]
fn type_writes_send_safe_changes_only() {
    let (api, _, calls) = types_api();
    let s = site(&api.url(), "");
    let book = quote_plus(BOOK);
    // 새 틀: 빈 노트 틀로 만들고 그 틀 화면으로
    let r = post(s.served, "/types", "name=+%EC%97%AC%ED%96%89+");
    assert_eq!(location(&r), format!("{}?did=type_made", href("여행")));
    let put = sent(&calls, "PUT", "/type");
    assert_eq!(serde_json::to_string(&put[0]).unwrap(), r#"{"actor":"user","name":"여행","kind":"note","props":[]}"#);
    // 있는 이름, 루틴, 빈 이름은 보내지 않는다
    for (body, code) in [
        (format!("name={book}"), "type_taken"),
        ("name=%EB%A3%A8%ED%8B%B4".to_owned(), "type_taken"),
        ("name=+".to_owned(), "type_bad_name"),
    ] {
        assert_eq!(location(&post(s.served, "/types", &body)), format!("/types?say={code}"), "{body}");
    }
    assert_eq!(sent(&calls, "PUT", "/type").len(), 1);

    // 칸 추가: 지금 칸 뒤에, 읽은 판으로
    let r =
        post(s.served, "/types/set/props", &format!("type={book}&v=3&name=%EB%B3%84%EC%A0%90&format=select&options=1%2C+2%2C1&required=1"));
    assert_eq!(location(&r), format!("{}?did=type_prop_added", href(BOOK)));
    let put = sent(&calls, "PUT", "/type").pop().unwrap();
    assert_eq!(put["expected_version"], 3);
    assert_eq!(put["props"][3], serde_json::json!({"name": "별점", "format": "select", "options": ["1", "2"], "required": true}));
    assert_eq!((put["kind"].as_str(), put["actor"].as_str()), (Some("note"), Some("user")));
    // 선택지 추가, 보이는 이름 바꾸기(판은 4)
    let r = post(s.served, "/types/set/options", &format!("type={book}&v=4&prop=state&option=%EB%A9%88%EC%B6%A4"));
    assert_eq!(location(&r), format!("{}?did=type_option_added", href(BOOK)));
    assert_eq!(sent(&calls, "PUT", "/type").pop().unwrap()["props"][0]["options"], serde_json::json!(["읽는 중", "다 읽음", "멈춤"]));
    let r = post(s.served, "/types/set/labels", &format!("type={book}&v=5&prop=%EC%AA%BD&label=%EC%AA%BD%EC%88%98"));
    assert_eq!(location(&r), format!("{}?did=type_label_saved", href(BOOK)));
    assert_eq!(sent(&calls, "PUT", "/type").pop().unwrap()["props"][1]["label"], "쪽수");
    let html = get(s.served, &format!("{}?did=type_label_saved", href(BOOK))).text();
    assert!(html.contains("이름을 바꿨습니다."), "{html}");
    // 본문 틀(빈칸뿐이면 뗀다)
    let r = post(s.served, "/types/set/body", &format!("type={book}&body=%23+%7B%7Btitle%7D%7D%0D%0A"));
    assert_eq!(location(&r), format!("{}?did=type_body_saved", href(BOOK)));
    let r = post(s.served, "/types/set/body", &format!("type={book}&body=+%0D%0A"));
    assert_eq!(location(&r), format!("{}?did=type_body_saved", href(BOOK)));
    let bodies = sent(&calls, "POST", "/type/body");
    assert_eq!((bodies[0]["body"].as_str(), bodies[1]["body"].as_str()), (Some("# {{title}}\n"), Some("")));
    let puts = sent(&calls, "PUT", "/type").len();

    // 거절: 옛 판, 겹치는 이름, 선택지 없는 고르기, 고칠 수 없는 틀, 쓰는 노트와 어긋남
    for (path, body, at, code) in [
        ("/types/set/props", format!("type={book}&v=3&name=x&format=text"), href(BOOK), "version_conflict"),
        ("/types/set/props", format!("type={book}&v=6&name=state&format=text"), href(BOOK), "type_bad_name"),
        ("/types/set/props", format!("type={book}&v=6&name=x&format=select"), href(BOOK), "type_bad_options"),
        ("/types/set/options", format!("type={book}&v=6&prop=%EC%AA%BD&option=x"), href(BOOK), "type_bad_prop"),
        ("/types/set/props", "type=%EB%A3%A8%ED%8B%B4&v=1&name=x&format=text".to_owned(), href(ROUTINE), "type_locked"),
        ("/types/set/body", format!("type={}&body=x", quote_plus(CLIENT)), href(CLIENT), "type_locked"),
        ("/types/set/props", format!("type={}&v=1&name=x&format=text", quote_plus(STRICT)), href(STRICT), "type_in_use"),
        ("/types/set/props", "type=%EC%97%86%EC%9D%8C&v=1&name=x&format=text".to_owned(), href("없음"), "not_found"),
    ] {
        assert_eq!(location(&post(s.served, path, &body)), format!("{at}?say={code}"), "{path} {body}");
    }
    assert_eq!(sent(&calls, "PUT", "/type").len(), puts + 1, "쓰는 노트와 어긋나는 것만 API 가 거절한다");
    let html = get(s.served, &format!("{}?say=type_in_use", href(STRICT))).text();
    assert!(html.contains("이 틀을 쓰는 노트와 맞지 않아 바꾸지 않았습니다."), "{html}");

    // .json 답, 봇은 human_only, 맥 안 문은 양식이 없다
    let mut h: Vec<_> = served_form().into_iter().filter(|(k, _)| *k != "Accept").collect();
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", "/types", Some("name=%EC%9D%BC%EA%B8%B0".as_bytes()), &h);
    assert_eq!((r.status, r.json()["did"].as_str(), r.json()["href"].as_str()), (200, Some("type_made"), Some(&href("일기")[..])));
    let bot = format!("Bearer {BOT_TOKEN}");
    for (path, body) in [("/types", "name=x".to_owned()), ("/types/set/body", format!("type={book}&body=x"))] {
        let r = request(
            s.local,
            "POST",
            path,
            Some(body.as_bytes()),
            &[("Authorization", &bot), ("Accept", "application/json"), ("Content-Type", "application/x-www-form-urlencoded")],
        );
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{path} {}", r.text());
    }
    let html = request(s.local, "GET", &href(BOOK), None, &[]).text();
    assert!(html.contains("data-role=\"type-prop\"") && !html.contains("data-role=\"type-add\""), "{html}");
}

#[test]
fn a_double_press_makes_one_type() {
    // 새 틀 양식의 숨은 열쇠: 두 번 오면 둘째는 「같은 이름의 틀」 대신 첫째의 답을 받는다
    let (api, _, calls) = types_api();
    let s = site(&api.url(), "");
    assert!(get(s.served, "/types").text().contains("name=\"key\""));
    for _ in 0..2 {
        assert_eq!(
            location(&post(s.served, "/types", "key=doublepress03&name=%EC%97%AC%ED%96%89")),
            format!("{}?did=type_made", href("여행"))
        );
    }
    assert_eq!(sent(&calls, "PUT", "/type").len(), 1);
}

#[test]
fn api_refusals_are_told() {
    // API 가 받고 거절한 쓰기도 알린다(전에는 알림 없이 틀 화면만 다시 열려 된 줄 알았다)
    let (api, _, _) = types_api();
    let s = site(&api.url(), "");
    assert!(get(s.served, "/types?say=api_refused").text().contains("엔그램 API 가 거절했습니다."));
}
