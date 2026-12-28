//! 별 고치기 시험: 잘못 붙은 별을 사람이 고친다(노트 떼기, 다른 별로 옮기기, 별 이름 바꾸기). 고친 것은 한 번이 묶음 하나라
//! 알림의 되돌리기로 묶음째 되돌린다. 봇은 이 길을 쓰지 못한다(화면 앞에서 human_only, API 도 주인만).
//! 사람 쪽은 serve 문의 사람 기기(가짜 tailscale 의 phone)로 보낸다. 가짜 API 가 받은 부름을 본다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn post(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), headers)
}

fn page(port: u16, path: &str) -> String {
    let r = request(port, "GET", path, None, &served_headers());
    assert_eq!(r.status, 200, "{path}: {}", r.text());
    r.text()
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

/// 별 이름을 주소 조각으로(화면과 같은 규칙).
fn seg(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

fn base() -> String {
    format!("/about/{}", seg("요리 연습"))
}

fn location(r: &Resp) -> String {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap().to_owned()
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

fn served_json() -> Vec<(&'static str, &'static str)> {
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    h
}

#[test]
fn the_board_moves_and_detaches_notes_as_one_set_each() {
    let (api, seen, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let base = base();
    // 별 머리: 고치기와 이름 바꾸기 여는 길(사람 기기만)
    let html = page(s.served, &base);
    assert!(html.contains(&format!("href=\"{base}?fix=1\" data-role=\"fix-open\"")), "{html}");
    assert!(html.contains(&format!("href=\"{base}?rename=1\" data-role=\"rename-open\"")), "{html}");
    let local = request(s.local, "GET", &base, None, &[]).text();
    assert!(!local.contains("fix-open") && !local.contains("rename-open"), "보기만인 문에는 쓰는 길이 없다");

    // 양식: 이 판의 노트(아래 별 것도, own 없이)와 옮길 별. 할 일·노트 구역은 없다
    let html = page(s.served, &format!("{base}?fix=1"));
    let read: Vec<String> = seen.lock().unwrap().iter().map(|(p, _)| p.clone()).filter(|p| p.starts_with("/star?")).collect();
    assert!(read.last().is_some_and(|p| !p.contains("own=1")), "{read:?}");
    assert!(html.contains("data-role=\"star-fix\"") && html.contains("action=\"/about/701/fix\""), "{html}");
    assert!(!html.contains("data-section=\"tasks\"") && !html.contains("data-section=\"notes\""), "{html}");
    assert!(!html.contains("split-card") && !html.contains("fix-open"), "양식을 연 동안은 권하기 카드와 여는 길이 없다");
    for v in ["801", "802"] {
        assert!(html.contains(&format!("name=\"n\" value=\"{v}\">")), "{v}: {html}");
    }
    assert!(html.contains("식단 기록") && html.contains("붙임: 정리 봇"), "아래 별과 붙인 봇을 줄에 적는다");
    assert!(html.contains(&format!("href=\"{base}?fix=1&amp;cursor=1766790000000000_802\"")), "다음 쪽");
    // 옮길 별: 큰 별마다 묶음(지금 별은 빠지고 그 아래 별은 남는다), 아래 별 없는 별은 「다른 별」
    assert!(html.contains("<select name=\"to\">") && html.contains("<optgroup label=\"요리 연습\">"), "{html}");
    assert!(html.contains("<option value=\"711\">식단 기록</option>") && html.contains("<option value=\"702\">여행 계획</option>"));
    assert!(html.contains("<optgroup label=\"다른 별\">") && !html.contains("<option value=\"701\""), "{html}");
    assert!(html.contains("name=\"do\" value=\"move\"") && html.contains("name=\"do\" value=\"remove\""), "{html}");
    assert!(html.contains(&format!("name=\"back\" value=\"{base}\"")));
    // 같은 모양의 .json·.md
    let js = request(s.served, "GET", &format!("{base}.json?fix=1"), None, &served_headers()).json();
    let f = &js["blocks"][1];
    assert_eq!(
        (f["role"].as_str(), f["code"].as_str(), f["action"]["path"].as_str()),
        (Some("star-fix"), Some("board"), Some("/about/701/fix"))
    );
    assert_eq!(f["picks"].as_array().unwrap().len(), 2);
    assert_eq!(f["to"][0], json!({"label": "요리 연습", "stars": [{"id": "711", "name": "식단 기록"}, {"id": "712", "name": "빵 굽기"}]}));
    assert_eq!(f["do"], json!(["remove", "move"]));
    let md = request(s.served, "GET", &format!("{base}.md?fix=1"), None, &served_headers()).text();
    assert!(
        md.contains("## 노트 떼기와 옮기기") && md.contains("- [ ] n=801 | 국물 내는 법") && md.contains("- to=702 | 여행 계획"),
        "{md}"
    );

    // 옮기기: 주인 토큰과 주인 이름표로 큰 별과 아래 별에서(deep) 떼고 702 로
    let body = format!("n=801&n=802&n=801&to=702&do=move&back={}", enc(&base));
    let r = post(s.served, "/about/701/fix", &body, &served_form());
    assert_eq!(location(&r), format!("{base}?did=star_moved&set=90&moved=2&skip=0"));
    let got = sent(&calls, "POST", "/stars/fix");
    assert_eq!(got[0].0.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(got[0].1, json!({"actor": "user", "items": [801, 802], "from": [701], "deep": true, "to": 702}));
    let html = page(s.served, &location(&r));
    assert!(html.contains("data-role=\"toast\" data-code=\"star_moved\"") && html.contains("노트 2개를 옮겼습니다."), "{html}");
    // 두 번 누르면 둘째도 첫째의 답(「뗄 연결이 없습니다」가 아니라). 다시 보내지 않는다
    let again = format!("n=801&n=802&n=801&to=702&do=move&back={}", enc(&base));
    assert_eq!(location(&post(s.served, "/about/701/fix", &again, &served_form())), format!("{base}?did=star_moved&set=90&moved=2&skip=0"));
    assert_eq!(sent(&calls, "POST", "/stars/fix").len(), 1);
    assert!(html.contains("action=\"/sets/90/revert\"") && html.contains(&format!("name=\"back\" value=\"{base}\"")), "{html}");

    // 떼기: 옮길 별을 골라 두었어도 떼기면 보내지 않는다. 뗄 연결이 없는 것은 그대로 둔 수로
    let body = format!("n=801&n=803&to=702&do=remove&back={}", enc(&base));
    let r = post(s.served, "/about/701/fix", &body, &served_form());
    assert_eq!(location(&r), format!("{base}?did=star_removed&set=91&moved=1&skip=1"));
    assert_eq!(sent(&calls, "POST", "/stars/fix")[1].1, json!({"actor": "user", "items": [801, 803], "from": [701], "deep": true}));
    let html = page(s.served, &location(&r));
    assert!(html.contains("노트 1개를 뗐습니다. 1개는 뗄 연결이 없어 그대로 두었습니다."), "{html}");

    // 알림에서 되돌리면 이 별 판으로 돌아온다
    let r = post(s.served, "/sets/90/revert", &format!("back={}", enc(&base)), &served_form());
    assert_eq!(location(&r), format!("{base}?did=set_reverted"));
    assert_eq!(sent(&calls, "POST", "/sets/revert")[0].1, json!({"id": 90, "actor": "user"}));

    // .json 으로 물으면 결과와 되돌리는 길을 바로 준다
    let r = post(s.served, "/about/701/fix", &format!("n=802&to=711&back={}", enc(&base)), &served_json());
    let v = r.json();
    assert_eq!((r.status, v["did"].as_str(), v["items"].as_i64()), (200, Some("star_moved"), Some(1)), "{v}");
    assert_eq!(v["undo"], json!({"name": "revert_set", "method": "POST", "path": "/sets/92/revert"}));
    assert_eq!(v["to"], json!({"id": 711, "name": "식단 기록"}));
}

#[test]
fn refused_fixes_return_to_the_form_with_what_was_picked() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let base = base();
    let form = served_form();
    let fix = |body: String| location(&post(s.served, "/about/701/fix", &body, &form));
    let back = enc(&base);
    // 고른 것이 없거나, 옮기는데 옮길 별이 없거나, 번호가 아니면 API 를 부르지 않는다
    assert_eq!(fix(format!("to=702&do=move&back={back}")), format!("{base}?fix=1&say=nothing_chosen&to=702"));
    assert_eq!(fix(format!("n=801&do=move&back={back}")), format!("{base}?fix=1&say=no_target&n=801"));
    assert_eq!(fix(format!("n=x&do=remove&back={back}")), format!("{base}?fix=1&say=bad_pick&n=x"));
    assert_eq!(fix(format!("n=801&do=drop&back={back}")), format!("{base}?fix=1&say=bad_pick&n=801"));
    assert!(sent(&calls, "POST", "/stars/fix").is_empty());
    // API 거절: 보관한 별, 같은 별, 뗄 것이 없음. 고른 것과 옮길 별을 채워 다시 연다
    let to = fix(format!("n=801&to=709&do=move&back={back}"));
    assert_eq!(to, format!("{base}?fix=1&say=star_not_live&n=801&to=709"));
    let html = page(s.served, &to);
    assert!(html.contains("data-role=\"toast\" data-code=\"star_not_live\"") && html.contains("보관한 별로는 옮기지 않습니다."), "{html}");
    assert!(html.contains("value=\"801\" checked") && html.contains("<option value=\"709\" selected>"), "{html}");
    assert!(fix(format!("n=801&to=701&do=move&back={back}")).contains("say=same_star"));
    assert!(fix(format!("n=999&do=remove&back={back}")).contains("say=nothing_to_fix"));
    // 돌아갈 곳은 별 판 꼴만
    assert_eq!(fix("do=remove&back=https%3A%2F%2Fevil.example".to_owned()), "/about?say=nothing_chosen");
    // 사람만: 봇 토큰은 화면 앞에서 막는다(별 판, 항목 화면, 이름 바꾸기)
    let bot = [
        ("Authorization", format!("Bearer {BOT_TOKEN}")),
        ("Content-Type", "application/json".to_owned()),
        ("Accept", "application/json".to_owned()),
    ];
    let bot: Vec<(&str, &str)> = bot.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let n = sent(&calls, "POST", "/stars/fix").len();
    for (path, body) in [
        ("/about/701/fix", json!({"n": "801", "do": "remove"})),
        ("/items/301/stars/fix", json!({"s": "711", "do": "remove"})),
        ("/about/701/rename", json!({"name": "집밥"})),
    ] {
        let r = post(s.local, path, &body.to_string(), &bot);
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{path}");
    }
    assert_eq!(sent(&calls, "POST", "/stars/fix").len(), n);
    assert!(sent(&calls, "POST", "/stars/rename").is_empty());
    // 보기만인 맨 안 문도 막는다
    let r = post(s.local, "/about/701/fix", "n=801&do=remove", &[("Content-Type", "application/x-www-form-urlencoded")]);
    assert_eq!(r.status, 403);
}

#[test]
fn the_item_page_detaches_or_moves_its_own_stars() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let html = page(s.served, "/items/301");
    assert!(html.contains("href=\"/items/301?stars=1\" data-role=\"fix-open\""), "{html}");
    // 양식은 본문 자리에: 붙은 별(영역 연결)을 고르고 옮길 별을 고른다. 본문과 별 칩은 숨긴다
    let html = page(s.served, "/items/301?stars=1");
    assert!(html.contains("data-role=\"star-fix\"") && html.contains("action=\"/items/301/stars/fix\""), "{html}");
    assert!(html.contains("name=\"s\" value=\"711\">") && html.contains("요리 연습"), "{html}");
    assert!(html.contains("<option value=\"701\">요리 연습</option>"), "항목 화면은 별을 빼지 않는다: {html}");
    assert!(
        !html.contains("data-role=\"item-body\"") && !html.contains("data-role=\"item-stars\"") && !html.contains("fix-open"),
        "{html}"
    );
    assert!(html.contains("name=\"back\" value=\"/items/301\"") && html.contains("href=\"/items/301\""), "{html}");
    let js = request(s.served, "GET", "/items/301.json?stars=1", None, &served_headers()).json();
    let f = &js["blocks"][0]["stars_form"];
    assert_eq!((f["role"].as_str(), f["code"].as_str()), (Some("star-fix"), Some("item")), "{js}");
    assert_eq!(f["picks"], json!([{"name": "s", "value": "711", "label": "식단 기록", "meta": ["요리 연습"], "on": false}]));
    let md = request(s.served, "GET", "/items/301.md?stars=1", None, &served_headers()).text();
    assert!(md.contains("## 별 떼기와 옮기기") && md.contains("- [ ] s=711 | 식단 기록"), "{md}");

    // 옮기기: 이 항목 하나를 고른 별에서만(deep 아님) 떼고 702 로
    let r = post(s.served, "/items/301/stars/fix", "s=711&to=702&do=move&back=%2Fitems%2F301", &served_form());
    assert_eq!(location(&r), "/items/301?did=star_moved&set=90&moved=1&skip=0");
    assert_eq!(sent(&calls, "POST", "/stars/fix")[0].1, json!({"actor": "user", "items": [301], "from": [711], "deep": false, "to": 702}));
    let html = page(s.served, &location(&r));
    assert!(html.contains("data-code=\"star_moved\"") && html.contains("별 1개를 떼고 옮겼습니다."), "{html}");
    assert!(html.contains("action=\"/sets/90/revert\"") && html.contains("name=\"back\" value=\"/items/301\""), "{html}");
    // 되돌리면 이 항목 화면으로
    let r = post(s.served, "/sets/90/revert", "back=%2Fitems%2F301", &served_form());
    assert_eq!(location(&r), "/items/301?did=set_reverted");
    assert!(page(s.served, &location(&r)).contains("data-code=\"set_reverted\""));
    // 거절되면 고른 것을 채워 양식으로
    let r = post(s.served, "/items/301/stars/fix", "to=702&do=move", &served_form());
    let to = location(&r);
    assert_eq!(to, "/items/301?stars=1&say=nothing_chosen&to=702");
    let html = page(s.served, &to);
    assert!(html.contains("data-code=\"nothing_chosen\"") && html.contains("<option value=\"702\" selected>"), "{html}");
    let r = post(s.served, "/items/301/stars/fix", "s=711&to=711&do=move", &served_form());
    assert_eq!(location(&r), "/items/301?stars=1&say=same_star&s=711&to=711");
    // 떼기만
    let r = post(s.served, "/items/301/stars/fix", "s=711&do=remove", &served_json());
    assert_eq!((r.status, r.json()["did"].as_str(), r.json()["removed"].as_i64()), (200, Some("star_removed"), Some(1)));
    // 보기만인 문은 여는 길도 양식도 없다
    let local = request(s.local, "GET", "/items/301?stars=1", None, &[]).text();
    assert!(!local.contains("star-fix") && !local.contains("fix-open"));
}

#[test]
fn renaming_a_star_goes_to_its_new_board_with_undo() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let base = base();
    let html = page(s.served, &format!("{base}?rename=1"));
    assert!(html.contains("data-role=\"star-rename\"") && html.contains("action=\"/about/701/rename\""), "{html}");
    assert!(html.contains("name=\"name\" value=\"요리 연습\""), "{html}");
    assert!(html.contains("노션 영역 페이지 이름은 바뀌지 않습니다"), "{html}");
    assert!(!html.contains("data-section=\"notes\"") && !html.contains("fix-open"), "{html}");
    let js = request(s.served, "GET", &format!("{base}.json?rename=1"), None, &served_headers()).json();
    assert_eq!(js["blocks"][1]["role"].as_str(), Some("star-rename"), "{js}");

    // 바꾸면 새 이름의 판으로. 되돌리기는 옛 이름의 판으로 돌아온다
    let r = post(s.served, "/about/701/rename", &format!("name={}&back={}", enc(" 집밥 "), enc(&base)), &served_form());
    assert_eq!(location(&r), format!("/about/{}?did=star_renamed&set=90&old={}", seg("집밥"), enc("요리 연습")));
    assert_eq!(sent(&calls, "POST", "/stars/rename")[0].1, json!({"actor": "user", "id": 701, "name": "집밥"}));
    // (가짜 별 판은 옛 이름만 알아 알림은 그 판에서 본다)
    let html = page(s.served, &format!("{base}?did=star_renamed&set=90&old={}", enc("요리 연습")));
    assert!(html.contains("data-code=\"star_renamed\"") && html.contains("이름을 '요리 연습'(으)로 바꿨습니다."), "{html}");
    assert!(html.contains("action=\"/sets/90/revert\"") && html.contains(&format!("name=\"back\" value=\"{base}\"")), "{html}");
    // 아래 별은 큰 별 아래 주소로
    let sub = format!("{base}/{}", seg("식단 기록"));
    let r = post(s.served, "/about/711/rename", &format!("name={}&back={}", enc("집밥 식단"), enc(&sub)), &served_form());
    assert_eq!(location(&r), format!("{base}/{}?did=star_renamed&set=91&old={}", seg("집밥 식단"), enc("식단 기록")));

    // 거절: 주소와 겹치는 낱말(API 를 부르지 않는다), 다른 별 이름, 같은 이름, 키보드 밖 글자
    let again =
        |name: &str| location(&post(s.served, "/about/701/rename", &format!("name={}&back={}", enc(name), enc(&base)), &served_form()));
    assert_eq!(again("Fix"), format!("{base}?rename=1&say=reserved_name&name=Fix"));
    assert_eq!(sent(&calls, "POST", "/stars/rename").len(), 2);
    assert_eq!(again("여행 계획"), format!("{base}?rename=1&say=alias_taken&name={}", enc("여행 계획")));
    assert!(again("요리 연습").contains("say=same_name"));
    let to = again("요리\u{b7}연습");
    assert!(to.contains("say=bad_star_name"));
    let html = page(s.served, &to);
    assert!(html.contains("data-code=\"bad_star_name\"") && html.contains("value=\"요리\u{b7}연습\""), "{html}");
    assert_eq!(again("  "), format!("{base}?rename=1&say=bad_star_name"));
    // .json 으로 물으면 새 주소와 되돌리는 길
    let r = post(s.served, "/about/702/rename", &format!("name={}", enc("여행")), &served_json());
    let v = r.json();
    assert_eq!(
        (r.status, v["did"].as_str(), v["href"].as_str()),
        (200, Some("star_renamed"), Some(format!("/about/{}", seg("여행")).as_str())),
        "{v}"
    );
    assert_eq!(v["undo"]["path"].as_str(), Some("/sets/92/revert"));
}
