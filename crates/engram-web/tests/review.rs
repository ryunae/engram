//! 주간 리뷰(옛 화면 `/review` 에서 옮김, 2026-12-29, 별자리 안 `/about/_review`): 한 주의 끝낸 일, 밀린 일(이번 주만), 회고,
//! 앞뒤 주로 넘기기, 회고 쓰기. 읽기만 한다. 할 일과 노트는 지어낸 것이다.

mod common;

use common::review::*;
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

const PAGE: &str = "/about/_review";

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn doc(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    r.json()
}

fn block(d: &Value, role: &str) -> Option<Value> {
    d["blocks"].as_array().unwrap().iter().find(|b| b["role"] == role).cloned()
}

fn section(d: &Value, name: &str) -> Option<Value> {
    d["blocks"].as_array().unwrap().iter().find(|b| b["role"] == "section" && b["section"] == name).cloned()
}

/// 구역 줄의 (번호, 제목, 앞 칸, 주소).
fn rows(s: &Value) -> Vec<(String, String, String, String)> {
    s["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["rows"].as_array().unwrap().iter())
        .map(|r| {
            let t = |k: &str| r[k].as_str().unwrap_or("").to_owned();
            (t("id"), t("title"), t("time"), t("href"))
        })
        .collect()
}

fn row(id: &str, title: &str, time: &str) -> (String, String, String, String) {
    (id.to_owned(), title.to_owned(), time.to_owned(), format!("/items/{id}"))
}

#[test]
fn this_week_shows_done_late_and_retro() {
    let (api, seen) = review_api();
    let s = site(&api.url(), "");
    let d = doc(s.served, PAGE);
    let head = block(&d, "review").expect("머리");
    assert_eq!((head["from"].as_str(), head["to"].as_str()), (Some(THIS_FROM), Some(THIS_TO)));
    assert_eq!(head["range"], "12월 28일 ~ 2027년 1월 3일");
    assert_eq!(head["prev"]["href"], "/about/_review?at=2026-12-21");
    assert_eq!((head["next"].clone(), head["this_week"].clone()), (Value::Null, Value::Null), "앞날의 주는 없다");
    assert_eq!(
        head["sums"],
        json!([{"label": "끝낸 일", "value": "1"}, {"label": "밀린 일", "value": "2"}, {"label": "회고", "value": "1"}])
    );
    // 끝낸 일: 끝낸 날이 이번 주인 것만(402 는 지난주에 끝냈다)
    assert_eq!(rows(&section(&d, "review-done").unwrap()), [row("401", "보고서 마무리", "28일")]);
    // 밀린 일: 날이 오늘 앞인 안 끝난 일, 날 차례(앞날의 404 는 없다). 줄에 동작이 없다
    let late = section(&d, "review-late").unwrap();
    assert_eq!(rows(&late).iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["403", "405"]);
    assert!(rows(&late).iter().all(|r| r.3.starts_with("/items/")), "{late}");
    let late_rows = &late["groups"][0]["rows"];
    assert!(late_rows.as_array().unwrap().iter().all(|r| r["acts"].as_array().is_none_or(Vec::is_empty)), "{late}");
    // 회고: 날이 이번 주인 것, 제목이 없으면 「회고」
    assert_eq!(rows(&section(&d, "review-retro").unwrap()), [row("502", "회고", "28일")]);
    // 아래 링크: 회고 쓰기(새 노트에 회고 태그), 모든 회고(노트 목록을 회고 태그로), 검토할 프로젝트(옛 화면)
    let links = block(&d, "review-links").expect("링크 줄");
    assert_eq!(
        links["links"],
        json!([
            {"text": "회고 쓰기", "href": "/notes/new?tags=%ED%9A%8C%EA%B3%A0"},
            {"text": "모든 회고", "href": "/notes?who=all&tag=%ED%9A%8C%EA%B3%A0"},
            {"text": "검토할 프로젝트", "href": "https://old.example:8769/projects"}
        ])
    );
    // 옛 화면과 같은 API 를 주인 토큰으로 읽는다
    let paths: Vec<String> = seen.lock().unwrap().iter().map(|(p, _)| p.clone()).collect();
    assert!(paths.contains(&format!("/period?from={THIS_FROM}&to={THIS_TO}")), "{paths:?}");
    assert!(paths.iter().any(|p| p.starts_with("/items?kind=note&tag=%ED%9A%8C%EA%B3%A0&limit=200")), "{paths:?}");
    assert!(seen.lock().unwrap().iter().all(|(_, a)| a.as_deref() == Some(&format!("Bearer {OWNER_TOKEN}")[..])));

    // HTML: 앞뒤 줄(이번 주는 다음 단추 없음), 요약, 줄 전체가 항목 링크, 회고 쓰기 줄
    let html = get(s.served, PAGE).text();
    assert!(html.contains("data-role=\"review\" data-from=\"2026-12-28\" data-to=\"2027-01-03\""), "{html}");
    assert!(html.contains("href=\"/about/_review?at=2026-12-21\" rel=\"prev\" aria-label=\"지난주\""), "{html}");
    assert!(!html.contains("rel=\"next\""), "{html}");
    assert!(html.contains("<dt>밀린 일</dt><dd>2</dd>"), "{html}");
    assert!(html.contains("href=\"/items/401\""), "{html}");
    assert!(html.contains("href=\"/notes/new?tags=%ED%9A%8C%EA%B3%A0\""), "{html}");
    // 회고 쓰기로 연 새 노트는 회고 태그가 들어 있다(노트는 쓴 날이 붙어 이번 주 회고에 든다)
    let html = get(s.served, "/notes/new?tags=%ED%9A%8C%EA%B3%A0").text();
    assert!(html.contains("value=\"회고\""), "{html}");
    // .md
    let md = get(s.served, "/about/_review.md").text();
    assert!(md.contains("## 12월 28일 ~ 2027년 1월 3일\n\n끝낸 일 1 | 밀린 일 2 | 회고 1\n"), "{md}");
    assert!(md.contains("- [회고 쓰기](/notes/new?tags=%ED%9A%8C%EA%B3%A0)"), "{md}");
}

#[test]
fn past_weeks_step_back_and_forth_without_late_work() {
    let (api, _) = review_api();
    let s = site(&api.url(), "");
    // 주 안의 아무 날이나 그 주(월~일)를 연다
    let d = doc(s.served, "/about/_review?at=2026-12-23");
    let head = block(&d, "review").unwrap();
    assert_eq!((head["from"].as_str(), head["to"].as_str()), (Some(LAST_FROM), Some(LAST_TO)));
    assert_eq!(head["range"], "12월 21일 ~ 12월 27일");
    assert_eq!(head["prev"]["href"], "/about/_review?at=2026-12-14");
    assert_eq!(head["next"], json!({"text": "다음 주", "href": "/about/_review"}), "다음 주가 이번 주면 at 없이");
    assert_eq!(head["this_week"], "/about/_review");
    assert_eq!(head["sums"], json!([{"label": "끝낸 일", "value": "2"}, {"label": "회고", "value": "1"}]), "지난 주는 밀린 일이 없다");
    // 끝낸 날 차례: 끝낸 때가 없는 옛 답(406)은 할 일의 날, 402 는 끝낸 날(27일)
    assert_eq!(rows(&section(&d, "review-done").unwrap()), [row("406", "옛 일", "23일"), row("402", "장보기", "27일")]);
    assert!(section(&d, "review-late").is_none(), "밀린 일은 지금의 상태라 이번 주만");
    assert_eq!(rows(&section(&d, "review-retro").unwrap()), [row("501", "넷째 주 회고", "27일")]);
    let links = block(&d, "review-links").unwrap();
    assert_eq!(
        links["links"],
        json!([
            {"text": "회고 쓰기", "href": "/notes/new?tags=%ED%9A%8C%EA%B3%A0"},
            {"text": "모든 회고", "href": "/notes?who=all&tag=%ED%9A%8C%EA%B3%A0"}
        ]),
        "검토할 프로젝트는 이번 주만"
    );
    // 더 앞 주는 다음 주 링크가 그 주 날을 단다
    let d = doc(s.served, "/about/_review?at=2026-12-14");
    assert_eq!(block(&d, "review").unwrap()["next"]["href"], "/about/_review?at=2026-12-21");
    let html = get(s.served, "/about/_review?at=2026-12-23").text();
    assert!(html.contains("rel=\"next\" aria-label=\"다음 주\""), "{html}");
    assert!(html.contains("<a class=\"b\" href=\"/about/_review\">이번 주</a>"), "{html}");
    // 앞날의 주와 틀린 날은 없는 화면
    for bad in ["/about/_review?at=2027-01-04", "/about/_review?at=2026-13-01", "/about/_review?at=xyz"] {
        assert_eq!(get(s.served, bad).status, 404, "{bad}");
    }
}

#[test]
fn bots_read_the_week_without_the_write_link() {
    let (api, seen) = review_api();
    let s = site(&api.url(), "");
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", PAGE, None, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!(r.status, 200, "{}", r.text());
    let d = r.json();
    assert_eq!(rows(&section(&d, "review-done").unwrap()).len(), 1);
    let links = block(&d, "review-links").map(|l| l["links"].clone()).unwrap_or(json!([]));
    assert!(!links.to_string().contains("/notes/new"), "봇은 새 노트를 쓰지 않는다: {links}");
    assert!(seen.lock().unwrap().iter().all(|(_, a)| a.as_deref() == Some(&bot[..])), "봇은 제 토큰으로 읽는다");
}
