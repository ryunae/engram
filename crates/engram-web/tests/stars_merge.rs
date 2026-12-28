//! 별 합치기 시험: 겹치는 별 둘을 사람이 하나로 합친다. 합칠 별을 고르면 같은 화면에 미리 보기(옮겨 갈 노트, 따라갈 아래 별,
//! 거절 까닭)가 붙고, 합치면 합친 별 판으로 가서 알림의 되돌리기를 띄운다. 봇은 이 길을 쓰지 못한다(화면 앞에서 human_only).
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

fn location(r: &Resp) -> String {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap().to_owned()
}

/// 가짜 API 가 받은 것 가운데 이 방법과 경로(물음 칸 앞)인 것: (토큰, 경로 전체, 본문).
fn sent(calls: &Calls, method: &str, path: &str) -> Vec<(Option<String>, String, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == method && p.split('?').next() == Some(path))
        .map(|(_, p, a, b)| (a.clone(), p.clone(), b.clone()))
        .collect()
}

fn served_json() -> Vec<(&'static str, &'static str)> {
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    h
}

#[test]
fn choosing_a_star_shows_what_moves_before_merging() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let big = format!("/about/{}", seg("요리 연습"));
    // 별 머리: 산 별에만 합치기 여는 길(사람 기기만)
    let html = page(s.served, &big);
    assert!(html.contains(&format!("href=\"{big}?merge=1\" data-role=\"merge-open\"")), "{html}");
    let local = request(s.local, "GET", &big, None, &[]).text();
    assert!(!local.contains("merge-open"), "보기만인 문에는 쓰는 길이 없다");

    // 고르기: 쓰지 않는 GET 양식. 아래 별이 있는 별이라 맨 위 별만(자기와 아래 별은 빠진다)
    let html = page(s.served, &format!("{big}?merge=1"));
    assert!(html.contains("data-role=\"star-merge\"") && html.contains(&format!("method=\"get\" action=\"{big}\"")), "{html}");
    assert!(html.contains("<select name=\"into\">") && html.contains("<option value=\"702\">여행 계획</option>"), "{html}");
    for no in ["701", "711", "712"] {
        assert!(!html.contains(&format!("<option value=\"{no}\"")), "{no}: {html}");
    }
    assert!(html.contains("아래 별이 있는 별이라 큰 별에만 합칩니다"), "{html}");
    assert!(!html.contains("action=\"/about/701/merge\"") && !html.contains("merge-open"), "고르기 전에는 합치기 단추가 없다");
    assert!(!html.contains("data-section=\"notes\"") && !html.contains("split-card"), "양식을 연 동안은 판과 권하기 카드가 없다");
    assert!(sent(&calls, "GET", "/stars/merge").is_empty(), "고르기 전에는 미리 보기를 읽지 않는다");

    // 미리 보기: 요약, 수, 따라갈 아래 별, 옮겨 갈 노트(두 별에 다 있는 것 표시), 합치기와 반대로 합치기
    let html = page(s.served, &format!("{big}?merge=1&into=702"));
    let got = sent(&calls, "GET", "/stars/merge");
    assert_eq!(got.len(), 1);
    assert!(got[0].1.starts_with("/stars/merge?from=701&into=702&limit=20&day=2026-12-28"), "{got:?}");
    assert!(html.contains("<option value=\"702\" selected>"), "{html}");
    assert!(
        html.contains("&#39;요리 연습&#39; 별을 &#39;여행 계획&#39; 별에 합칩니다. 노트 25개가 옮겨 가고")
            || html.contains("'요리 연습' 별을 '여행 계획' 별에 합칩니다. 노트 25개가 옮겨 가고"),
        "{html}"
    );
    assert!(html.contains("노트 25") && html.contains("할 일 1") && html.contains("아래 별 2"), "{html}");
    assert!(html.contains("노트 1개는 이미") && html.contains("아래 별 2개가"), "{html}");
    assert!(html.contains("data-role=\"merge-subs\"") && html.contains(&format!("href=\"{big}/{}\"", seg("식단 기록"))), "{html}");
    assert!(
        html.contains("data-role=\"merge-notes\"") && html.contains("href=\"/items/801\"") && html.contains("두 별에 다 있음"),
        "{html}"
    );
    assert!(html.contains("더 오래된 노트 22개도 함께 갑니다."), "{html}");
    assert!(html.contains("action=\"/about/701/merge\"") && html.contains("name=\"into\" value=\"702\""), "{html}");
    assert!(html.contains(&format!("name=\"back\" value=\"{big}\"")), "{html}");
    assert!(
        html.contains(&format!("href=\"/about/{}?merge=1&amp;into=701\" data-role=\"merge-open\"", seg("여행 계획"))),
        "반대로 합치기 {html}"
    );
    assert!(html.contains("노션 영역 페이지는 그대로 둡니다"), "{html}");
    // 같은 모양의 .json·.md
    let js = request(s.served, "GET", &format!("{big}.json?merge=1&into=702"), None, &served_headers()).json();
    let f = &js["blocks"][1];
    assert_eq!((f["role"].as_str(), f["to_on"].as_str()), (Some("star-merge"), Some("702")), "{js}");
    assert_eq!(f["plan"]["action"]["path"].as_str(), Some("/about/701/merge"));
    assert_eq!(f["plan"]["action"]["fields"], json!({"into": "702", "back": big}));
    assert_eq!(f["plan"]["rows"].as_array().unwrap().len(), 3);
    assert_eq!(f["plan"]["more"], 22);
    assert_eq!(f["plan"]["subs"][0]["label"].as_str(), Some("식단 기록"));
    let md = request(s.served, "GET", &format!("{big}.md?merge=1&into=702"), None, &served_headers()).text();
    assert!(
        md.contains("## 별 합치기") && md.contains("- into=702 | 여행 계획 (*)") && md.contains("`POST /about/701/merge` into=702"),
        "{md}"
    );

    // 아래 별에는 합치지 않는다(주소로 골라도): 까닭과 반대로 합치기만, 합치기 단추는 없다
    let html = page(s.served, &format!("{big}?merge=1&into=711"));
    assert!(html.contains("data-code=\"into_sub_star\"") && html.contains("아래 별이 있는 별은 아래 별에 합치지 않습니다"), "{html}");
    assert!(!html.contains("action=\"/about/701/merge\""), "{html}");
    assert!(html.contains(&format!("href=\"{big}/{}?merge=1&amp;into=701\"", seg("식단 기록"))), "{html}");
    // 지도에 없는 별
    let html = page(s.served, &format!("{big}?merge=1&into=999"));
    assert!(html.contains("data-code=\"not_found\"") && html.contains("합칠 별을 찾지 못했습니다"), "{html}");
    // 아래 별 판에서는 큰 별도 고른다
    let sub = format!("{big}/{}", seg("식단 기록"));
    let html = page(s.served, &format!("{sub}?merge=1"));
    assert!(html.contains("<option value=\"701\">요리 연습</option>") && html.contains("<option value=\"712\">빵 굽기</option>"), "{html}");
}

#[test]
fn merging_goes_to_the_kept_star_with_undo() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let big = format!("/about/{}", seg("요리 연습"));
    let sub = format!("{big}/{}", seg("식단 기록"));
    let r = post(s.served, "/about/711/merge", &format!("into=701&back={}", enc(&sub)), &served_form());
    assert_eq!(location(&r), format!("{big}?did=star_merged&set=90&moved=2&old={}", enc("식단 기록")));
    let got = sent(&calls, "POST", "/stars/merge");
    assert_eq!(got[0].0.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(got[0].2, json!({"actor": "user", "from": 711, "into": 701}));
    let html = page(s.served, &location(&r));
    assert!(html.contains("data-role=\"toast\" data-code=\"star_merged\""), "{html}");
    assert!(html.contains("별을 합쳤습니다. 노트 2개가 이 별로 왔고"), "{html}");
    assert!(html.contains("action=\"/sets/90/revert\"") && html.contains(&format!("name=\"back\" value=\"{big}\"")), "{html}");
    // 두 번 누르면 둘째도 첫째의 답(「보관한 별과는 합치지 않습니다」가 아니라). 다시 보내지 않는다
    let r = post(s.served, "/about/711/merge", &format!("into=701&back={}", enc(&sub)), &served_form());
    assert_eq!(location(&r), format!("{big}?did=star_merged&set=90&moved=2&old={}", enc("식단 기록")));
    assert_eq!(sent(&calls, "POST", "/stars/merge").len(), 1);

    // 그 뒤에 또 합쳤으면 늦은 것부터 되돌린다
    let r = post(s.served, "/about/712/merge", &format!("into=701&back={}", enc(&big)), &served_form());
    assert!(location(&r).contains("set=91"));
    let r = post(s.served, "/sets/90/revert", &format!("back={}", enc(&big)), &served_form());
    let to = location(&r);
    assert_eq!(to, format!("{big}?say=merge_later"));
    assert!(page(s.served, &to).contains("늦은 묶음부터 되돌려 주세요"));
    let r = post(s.served, "/sets/91/revert", &format!("back={}", enc(&big)), &served_form());
    assert_eq!(location(&r), format!("{big}?did=set_reverted"));
    let r = post(s.served, "/sets/90/revert", &format!("back={}", enc(&big)), &served_form());
    assert_eq!(location(&r), format!("{big}?did=set_reverted"));

    // .json 으로 물으면 결과와 되돌리는 길
    let r = post(s.served, "/about/702/merge", "into=703", &served_json());
    let v = r.json();
    assert_eq!((r.status, v["did"].as_str()), (200, Some("star_merged")), "{v}");
    assert_eq!(v["href"].as_str(), Some(format!("/about/{}", seg("집안일")).as_str()));
    assert_eq!(v["undo"]["path"].as_str(), Some("/sets/92/revert"));
    assert_eq!(v["into"], json!({"id": 703, "name": "집안일", "parent": null}));

    // 합쳐 보관한 별 판: 합친 별로 가는 길, 합치기는 없다
    let old = format!("/about/{}", seg("옛 요리"));
    let html = page(s.served, &old);
    assert!(html.contains("요리 연습&#39; 별에 합쳐 보관한 별입니다") || html.contains("요리 연습' 별에 합쳐 보관한 별입니다"), "{html}");
    assert!(html.contains(&format!("href=\"{big}\" data-role=\"star-merged\"")), "{html}");
    assert!(!html.contains("merge-open") && !html.contains("보관한 별입니다. 지도에는"), "{html}");
    for no in ["fix-open", "split-open", "rename-open"] {
        assert!(!html.contains(&format!("data-role=\"{no}\"")), "합친 별은 고치는 길을 감춘다 {no}");
    }
    let html = page(s.served, &format!("{old}?merge=1&into=702"));
    assert!(!html.contains("data-role=\"star-merge\""), "보관한 별은 양식을 열지 않는다");
    let js = request(s.served, "GET", &format!("{old}.json"), None, &served_headers()).json();
    assert_eq!(js["blocks"][0]["merged"]["href"].as_str(), Some(big.as_str()), "{js}");
}

#[test]
fn refused_merges_return_to_the_preview() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let big = format!("/about/{}", seg("요리 연습"));
    let back = enc(&big);
    let merge = |body: String| location(&post(s.served, "/about/701/merge", &body, &served_form()));
    // 합칠 별이 없거나 번호가 아니면 API 를 부르지 않는다
    assert_eq!(merge(format!("back={back}")), format!("{big}?merge=1&say=merge_no_target"));
    assert_eq!(merge(format!("into=x&back={back}")), format!("{big}?merge=1&say=bad_pick"));
    assert!(sent(&calls, "POST", "/stars/merge").is_empty());
    // API 거절은 화면 글로 바꿔 미리 보기로 돌아간다
    let to = merge(format!("into=711&back={back}"));
    assert_eq!(to, format!("{big}?merge=1&say=into_sub_star&into=711"));
    let html = page(s.served, &to);
    assert!(html.contains("data-role=\"toast\" data-code=\"into_sub_star\"") && html.contains("<option"), "{html}");
    assert!(merge(format!("into=701&back={back}")).contains("say=merge_same"));
    let to = merge(format!("into=709&back={back}"));
    assert!(to.contains("say=merge_not_live"));
    assert!(page(s.served, &to).contains("보관한 별과는 합치지 않습니다."));
    assert!(location(&post(s.served, "/about/701/merge", &format!("into=999&back={back}"), &served_form())).contains("say=not_found"));
    // 돌아갈 곳은 별 판 꼴만
    assert_eq!(merge("into=711&back=https%3A%2F%2Fevil.example".to_owned()), "/about?say=into_sub_star");
    // 사람만: 봇 토큰은 화면 앞에서 막는다
    let bot = [
        ("Authorization", format!("Bearer {BOT_TOKEN}")),
        ("Content-Type", "application/json".to_owned()),
        ("Accept", "application/json".to_owned()),
    ];
    let bot: Vec<(&str, &str)> = bot.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let n = sent(&calls, "POST", "/stars/merge").len();
    let r = post(s.local, "/about/701/merge", &json!({"into": "702"}).to_string(), &bot);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
    assert_eq!(sent(&calls, "POST", "/stars/merge").len(), n);
    // 보기만인 맨 안 문도 막는다
    let r = post(s.local, "/about/701/merge", "into=702", &[("Content-Type", "application/x-www-form-urlencoded")]);
    assert_eq!(r.status, 403);
}
