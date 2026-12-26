//! 별 나누기 시험(사용자 결정 12/26): 사람은 언제든 별을 나누고, 아래 별에 없는 노트가 기준을 넘으면 화면이 권한다.
//! 봇은 나누기 제안만 남기고 사람이 받아들여야 나눈다. 나눈 것은 한 묶음이라 큰 별 판의 알림에서 묶음째 되돌린다.
//! 사람 쪽은 serve 문의 사람 기기(가짜 tailscale 의 phone)로, 봇은 토큰으로 보낸다. 가짜 API 가 받은 부름을 본다.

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

fn bot_json() -> Vec<(&'static str, String)> {
    vec![
        ("Authorization", format!("Bearer {BOT_TOKEN}")),
        ("Content-Type", "application/json".to_owned()),
        ("Accept", "application/json".to_owned()),
    ]
}

#[test]
fn a_big_star_asks_to_split_and_splits_in_one_tap() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let base = base();
    let html = page(s.served, &base);
    // 권하기 카드: 첫 묶음(틀 식단 40개)으로 바로 나누기, 골라서 나누기, 넘기기
    assert!(html.contains("data-role=\"split-card\" data-code=\"due\""), "{html}");
    assert!(html.contains("틀이 식단인 노트 40개를 아래 별 '식단'(으)로 나눌까요?"), "{html}");
    assert!(html.contains("<li>점심 식단</li>"), "옮길 노트 제목 몇 개");
    assert!(html.contains("action=\"/about/701/split\""), "{html}");
    assert!(html.contains("name=\"name\" value=\"식단\"") && html.contains("name=\"g\" value=\"type:식단\""), "{html}");
    assert!(html.contains(&format!("name=\"back\" value=\"{base}\"")));
    assert!(html.contains("action=\"/about/701/split/skip\""));
    assert!(html.contains(&format!("href=\"{base}?split=1&amp;name=%EC%8B%9D%EB%8B%A8&amp;g=type%3A%EC%8B%9D%EB%8B%A8\"")), "{html}");
    // 카드가 있으면 머리의 나누기 여는 길은 따로 두지 않는다
    assert_eq!(html.matches("data-role=\"split-open\"").count(), 1, "카드의 골라서 나누기 하나");

    // 한 번에 나누기: 주인 토큰과 주인 이름표로 API 에 묶음 하나(틀 식단)
    let body = format!("name={}&g={}&back={}", enc("식단"), enc("type:식단"), enc(&base));
    let r = post(s.served, "/about/701/split", &body, &served_form());
    assert_eq!(location(&r), format!("{base}?did=split&set=90&sub=721&moved=40"));
    let got = sent(&calls, "POST", "/stars/split");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(got[0].1, json!({"actor": "user", "id": 701, "name": "식단", "pick": {"types": ["식단"]}}));
    // 돌아온 큰 별 판: 알림과 묶음 되돌리기, 새 아래 별 칩, 권하기는 끝(대신 나누기 여는 길)
    let html = page(s.served, &location(&r));
    assert!(html.contains("data-role=\"toast\" data-code=\"split\""), "{html}");
    assert!(html.contains("노트 40개를 아래 별 '식단'(으)로 나눴습니다."), "{html}");
    assert!(html.contains("action=\"/sets/90/revert\"") && html.contains(&format!("name=\"back\" value=\"{base}\"")), "{html}");
    assert!(html.contains(&format!("href=\"{base}/{}\"", seg("식단"))), "새 아래 별 칩");
    assert!(!html.contains("split-card") && html.contains(&format!("href=\"{base}?split=1\" data-role=\"split-open\"")), "{html}");
    // 알림에서 묶음째 되돌리면 이 별 판으로 돌아오고 아래 별이 빠진다
    let r = post(s.served, "/sets/90/revert", &format!("back={}", enc(&base)), &served_form());
    assert_eq!(location(&r), format!("{base}?did=set_reverted"));
    let html = page(s.served, &location(&r));
    assert!(html.contains("data-code=\"set_reverted\"") && !html.contains(&format!("href=\"{base}/{}\"", seg("식단"))));
    assert_eq!(sent(&calls, "POST", "/sets/revert")[0].1, json!({"id": 90, "actor": "user"}));
}

#[test]
fn refused_splits_return_to_the_form_with_what_was_typed() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let base = base();
    let form = served_form();
    let again = |r: &Resp| location(r);
    // 가운뎃점 같은 키보드 밖 글자는 API 가 bad_star_name 으로 막는다. 친 이름과 고른 것을 그대로 둔 양식으로
    let r =
        post(s.served, "/about/701/split", &format!("name={}&g={}&back={}", enc("식단\u{b7}기록"), enc("type:식단"), enc(&base)), &form);
    let to = again(&r);
    assert_eq!(to, format!("{base}?split=1&say=bad_star_name&name={}&g={}", enc("식단\u{b7}기록"), enc("type:식단")));
    let html = page(s.served, &to);
    assert!(html.contains("data-role=\"toast\" data-code=\"bad_star_name\""), "{html}");
    assert!(html.contains("data-role=\"star-split\"") && html.contains("value=\"type:식단\" checked"), "{html}");
    // 고른 것이 없으면 API 를 부르지 않는다
    let n = sent(&calls, "POST", "/stars/split").len();
    let r = post(s.served, "/about/701/split", &format!("name={}&back={}", enc("국물"), enc(&base)), &form);
    assert_eq!(again(&r), format!("{base}?split=1&say=nothing_picked&name={}", enc("국물")));
    let r = post(s.served, "/about/701/split", &format!("name=+&n=801&back={}", enc(&base)), &form);
    assert_eq!(again(&r), format!("{base}?split=1&say=bad_star_name&n=801"));
    let r = post(s.served, "/about/701/split", &format!("name=x&g=kind:x&back={}", enc(&base)), &form);
    assert_eq!(again(&r), format!("{base}?split=1&say=bad_pick&name=x&g={}", enc("kind:x")));
    assert_eq!(sent(&calls, "POST", "/stars/split").len(), n);
    // 다른 별이 쓰는 이름, 아래 별 밖에 없는 노트, 아래 별 나누기
    let r = post(s.served, "/about/701/split", &format!("name={}&n=801&back={}", enc("여행 계획"), enc(&base)), &form);
    assert!(again(&r).contains("say=alias_taken"));
    let r = post(s.served, "/about/701/split", &format!("name={}&n=999&back={}", enc("국물"), enc(&base)), &form);
    assert!(again(&r).contains("say=nothing_to_split"));
    let sub = format!("{base}/{}", seg("식단 기록"));
    let r = post(s.served, "/about/711/split", &format!("name={}&n=801&back={}", enc("국물"), enc(&sub)), &form);
    assert!(again(&r).starts_with(&format!("{sub}?split=1&say=not_top_star")));
    // 돌아갈 곳은 별 판 꼴만(다른 곳이면 별자리)
    let r = post(s.served, "/about/701/split", "name=x&back=https%3A%2F%2Fevil.example", &form);
    assert_eq!(again(&r), "/about?say=nothing_picked");
    // 사람만: 봇 토큰은 화면 앞에서 막는다. 보기만인 맨 안 문도 막는다
    let bot = bot_json();
    let bot: Vec<(&str, &str)> = bot.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let r = post(s.local, "/about/701/split", &json!({"name": "식단", "g": "type:식단"}).to_string(), &bot);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
    let r = post(s.local, "/about/701/split/skip", "{}", &bot);
    assert_eq!(r.status, 403);
    assert_eq!(sent(&calls, "POST", "/stars/split").len(), n + 3, "봇과 돌아갈 곳이 틀린 것은 API 에 가지 않는다");
}

#[test]
fn the_split_form_picks_groups_and_notes() {
    let (api, seen, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let base = base();
    let html = page(s.served, &format!("{base}?split=1"));
    // 아래 별에 없는 노트(own=1)의 첫 쪽을 읽는다
    let read: Vec<String> = seen.lock().unwrap().iter().map(|(p, _)| p.clone()).filter(|p| p.starts_with("/star?")).collect();
    assert!(read.last().is_some_and(|p| p.ends_with("&own=1") && !p.contains("cursor")), "{read:?}");
    // 머리와 양식만(할 일, 노트 구역은 없다). 묶음 둘과 아래 별에 없는 노트, 더 오래된 수
    assert!(html.contains("data-role=\"star-split\"") && !html.contains("data-section=\"tasks\""), "{html}");
    assert!(html.contains("name=\"name\" value=\"\" maxlength=\"100\" autocomplete=\"off\" required"), "{html}");
    for (n, v) in [("g", "type:식단"), ("g", "tag:연습"), ("n", "801")] {
        assert!(html.contains(&format!("name=\"{n}\" value=\"{v}\">")), "{n}={v}: {html}");
    }
    assert!(html.contains("틀 식단") && html.contains("#연습") && html.contains("노트 40개"));
    assert!(html.contains("더 오래된 노트 110개는 여기 없습니다"), "{html}");
    assert!(html.contains(&format!("href=\"{base}\"><svg")), "그만 나누기는 별 판으로");
    assert!(!html.contains("split-card"), "양식에서는 권하기 카드를 두지 않는다");
    // 같은 모양의 .json·.md
    let js = request(s.served, "GET", &format!("{base}.json?split=1"), None, &served_headers()).json();
    let f = &js["blocks"][1];
    assert_eq!((f["role"].as_str(), f["action"]["path"].as_str()), (Some("star-split"), Some("/about/701/split")));
    assert_eq!((f["groups"].as_array().unwrap().len(), f["notes"].as_array().unwrap().len(), f["more"].as_i64()), (2, 1, Some(110)));
    assert_eq!(f["notes"][0], json!({"name": "n", "value": "801", "label": "국물 내는 법", "meta": ["오늘"], "on": false}));
    let md = request(s.served, "GET", &format!("{base}.md?split=1"), None, &served_headers()).text();
    assert!(md.contains("## 별 나누기") && md.contains("- [ ] g=type:식단 | 틀 식단 | 노트 40개"), "{md}");
    // 고른 것을 채워 다시 연다
    let html = page(s.served, &format!("{base}?split=1&name={}&g={}&n=801", enc("국물"), enc("tag:연습")));
    assert!(html.contains("value=\"국물\"") && html.contains("value=\"tag:연습\" checked") && html.contains("value=\"801\" checked"));
    assert!(!html.contains("value=\"type:식단\" checked"));
    // 묶음과 노트를 함께 고르면 하나의 pick 으로
    let body = format!("name={}&g={}&n=801&n=801&back={}", enc("국물"), enc("tag:연습"), enc(&base));
    let r = post(s.served, "/about/701/split", &body, &served_form());
    assert_eq!(location(&r), format!("{base}?did=split&set=90&sub=721&moved=13"));
    assert_eq!(sent(&calls, "POST", "/stars/split")[0].1["pick"], json!({"ids": [801], "tags": ["연습"]}));
    // 아래 별은 나누지 않아 ?split=1 이어도 보통 별 판이다
    let sub = page(s.served, &format!("{base}/{}?split=1", seg("식단 기록")));
    assert!(!sub.contains("star-split") && sub.contains("data-section=\"notes\""));
    // 보기만인 문은 양식을 열어도 나누기 단추가 없다(쓰기는 서버가 막는다)
    let local = request(s.local, "GET", &format!("{base}?split=1"), None, &[]).text();
    assert!(!local.contains("split-open"));
}

#[test]
fn skipping_the_ask_hides_it_until_more_notes() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let base = base();
    let r = post(s.served, "/about/701/split/skip", &format!("back={}", enc(&base)), &served_form());
    assert_eq!(location(&r), format!("{base}?did=split_skip"));
    assert_eq!(sent(&calls, "POST", "/stars/skip")[0].1, json!({"actor": "user", "id": 701}));
    let html = page(s.served, &location(&r));
    assert!(html.contains("data-code=\"split_skip\"") && html.contains("기준만큼 더 늘면 다시 권합니다"), "{html}");
    // 권하기는 사라지고 나누기 여는 길은 남는다(사람은 언제든 나눈다)
    assert!(!html.contains("split-card") && html.contains(&format!("href=\"{base}?split=1\" data-role=\"split-open\"")));
    // .json 으로 물으면 결과를 바로 준다
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    let r = post(s.served, "/about/701/split/skip", "", &h);
    assert_eq!((r.status, r.json()["did"].as_str(), r.json()["again"].as_i64()), (200, Some("split_skip"), Some(212)));
    // 아래 별은 넘길 것이 없다
    let sub = format!("{base}/{}", seg("식단 기록"));
    let r = post(s.served, "/about/711/split/skip", &format!("back={}", enc(&sub)), &served_form());
    assert_eq!(location(&r), format!("{sub}?say=not_top_star"));
}

#[test]
fn a_bot_proposes_a_split_and_the_owner_decides_on_the_board() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let base = base();
    let h = bot_json();
    let h: Vec<(&str, &str)> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
    // 봇은 나누기 제안만 남긴다(이름과 고를 틀)
    let body = json!({"item_id": "701", "kind": "split", "change": {"name": "식단", "types": ["식단"]}, "why": "식단 노트가 많습니다."});
    let r = post(s.local, "/proposals", &body.to_string(), &h);
    assert_eq!(r.status, 200, "{}", r.text());
    let pid = r.json()["proposal"]["id"].as_str().unwrap().to_owned();
    let r = post(s.local, "/proposals", &body.to_string(), &h);
    assert_eq!((r.status, r.json()["error"].as_str()), (409, Some("split_open")), "열린 나누기 제안은 별마다 하나");
    let r = post(s.local, "/proposals", &json!({"item_id": "711", "kind": "split", "change": {"name": "x", "ids": [1]}}).to_string(), &h);
    assert_eq!((r.status, r.json()["error"].as_str()), (409, Some("not_top_star")));

    // 별 판: 봇 제안 카드(받아들이기, 고쳐서, 나중에, 그대로 두기). 화면 권하기보다 먼저다
    let html = page(s.served, &base);
    assert!(html.contains("data-role=\"split-card\" data-code=\"proposal\""), "{html}");
    assert!(html.contains("노트 40개를 아래 별 '식단'(으)로 나눌까요?") && html.contains("식단 노트가 많습니다."), "{html}");
    assert!(html.contains(&format!("action=\"/proposals/{pid}/accept\"")) && html.contains(&format!("href=\"/proposals/{pid}?edit=1\"")));
    assert!(html.contains(&format!("action=\"/proposals/{pid}/reject\"")) && html.contains(&format!("action=\"/proposals/{pid}/later\"")));
    // 제안 화면: 대상은 큰 별 판, 바뀔 값은 새 아래 별 이름과 옮길 노트
    let js = request(s.served, "GET", &format!("/proposals/{pid}.json"), None, &served_headers()).json();
    let p = &js["blocks"][0];
    assert_eq!(
        (p["kind"].as_str(), p["item"]["href"].as_str(), p["item"]["kind"].as_str()),
        (Some("split"), Some(base.as_str()), Some("star"))
    );
    assert_eq!(p["change"], json!({"name": "식단", "count": 40, "titles": ["점심 식단", "아침 식단"]}));
    assert_eq!(p["fix"]["send"], json!(["c.name"]));
    let now = page(s.served, "/now");
    assert!(now.contains("'식단' 아래 별로 나누기"), "지금 선의 기다림 줄");

    // 고쳐서 받아들이기(이름만): 본 판이 없어도 받는다. 받아들이면 큰 별 판에서 되돌리기를 띄운다
    let r =
        post(s.served, &format!("/proposals/{pid}/accept"), &format!("c.name={}&back={}", enc("집밥 식단"), enc(&base)), &served_form());
    assert_eq!(location(&r), format!("{base}?did=split&set=90&sub=721&moved=40"));
    let acc = sent(&calls, "POST", "/proposals/accept");
    assert_eq!(acc[0].1, json!({"id": pid.parse::<i64>().unwrap(), "actor": "user", "change": {"name": "집밥 식단"}}));
    let html = page(s.served, &location(&r));
    assert!(html.contains("노트 40개를 아래 별 '집밥 식단'(으)로 나눴습니다.") && html.contains("action=\"/sets/90/revert\""), "{html}");

    // 다시 제안하고 그대로 두면 권하기를 넘긴 것과 같다
    let r = post(s.local, "/proposals", &body.to_string(), &h);
    let pid = r.json()["proposal"]["id"].as_str().unwrap().to_owned();
    let r = post(s.served, &format!("/proposals/{pid}/reject"), &format!("back={}", enc(&base)), &served_form());
    assert_eq!(location(&r), format!("{base}?did=rejected"));
    assert!(page(s.served, &format!("{base}?did=rejected")).contains("data-code=\"rejected\""));
    // 고친 이름이 별 이름으로 못 쓰는 글자면 제안 화면의 양식으로 돌아간다
    let r = post(s.local, "/proposals", &body.to_string(), &h);
    let pid = r.json()["proposal"]["id"].as_str().unwrap().to_owned();
    let r =
        post(s.served, &format!("/proposals/{pid}/accept"), &format!("c.name={}&back={}", enc("식단/기록"), enc(&base)), &served_form());
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(r.text().contains("data-role=\"proposal-fix\"") && r.text().contains("value=\"식단/기록\""));
}
