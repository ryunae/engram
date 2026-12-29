//! 별자리(`/about`) 시험. 지도는 고정한 별 먼저 8개, 남은 맨 위 별은 작은 별이다. 별 판은 큰 별이면 아래 별 것까지 싣고
//! 봇이 붙인 노트에 그 봇을 적는다. 넓은 화면의 곁 지도는 조각으로 따로 읽는다. 나누기는 `stars_split.rs` 가 본다.

mod common;

use std::collections::BTreeSet;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::Value;

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &[("Accept", "text/html")])
}

/// 별 이름을 주소 조각으로(화면과 같은 규칙: 글자·숫자·-_. 말고는 퍼센트).
fn seg(name: &str) -> String {
    name.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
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

fn html_rows(html: &str) -> BTreeSet<String> {
    attr_all(html, "row", "data-id").into_iter().collect()
}

fn json_rows(v: &Value) -> BTreeSet<String> {
    v["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["groups"].as_array().into_iter().flatten())
        .flat_map(|g| g["rows"].as_array().unwrap())
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect()
}

fn sections(html: &str) -> Vec<String> {
    html.split("data-section=\"").skip(1).map(|s| s[..s.find('"').unwrap()].to_owned()).collect()
}

#[test]
fn the_map_puts_pinned_stars_first_and_keeps_the_rest_small() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let r = get(s.local, "/about");
    assert_eq!(r.status, 200, "{}", r.text());
    let html = r.text();
    // 고정한 「글쓰기」 먼저, 그다음 수가 많은 차례로 8개. 아래 별(식단 기록, 빵 굽기)은 둘레에 오지 않는다
    assert_eq!(attr_all(&html, "map-star", "data-id"), ["704", "701", "702", "705", "706", "703", "707", "708"]);
    // 오늘 걸린 것이 있는 별(요리 연습, 집안일)만 고리를 두른다
    assert_eq!(html.matches("class=\"lit\"").count(), 2);
    assert!(html.contains("aria-label=\"요리 연습 | 233개 | 오늘 1\""), "고리는 글로도 적는다");
    // 나누기를 권하는 별은 목록 줄에 적는다
    assert_eq!(html.matches("나누기 권함").count(), 1, "{html}");
    // 칩: 프로젝트와 사람(수 없음, 맨 앞), 떠 있는 것(노트 5 + 할 일 2 + 일정 1), 작은 별(사진, 일 공부), 기억, 식단과 루틴, 리뷰
    let codes = attr_all(&html, "chip", "data-code");
    assert_eq!(codes, ["projects", "people", "floating", "small", "memory", "meals", "routines", "review"]);
    assert!(html.contains("href=\"/projects\"") && html.contains("href=\"/people\""), "{html}");
    assert!(html.contains("href=\"/about/_routines\""), "{html}");
    assert!(html.contains("href=\"/about/_review\""), "{html}");
    assert!(html.contains("href=\"/about/_floating\"") && html.contains("<b>8</b>") && html.contains("<b>2</b>"));
    // 별자리 탭이 열렸고 지금 여기다
    assert!(html.contains("<a class=\"tab\" href=\"/about\" data-role=\"tab\" aria-current=\"page\""), "{html}");
    assert!(!html.contains("tab soon"), "준비 중 탭이 남지 않는다");
    // 넓은 화면 배치: 지도 화면은 본문에 지도가 있어 곁 조각을 읽지 않는다
    assert!(html.contains("data-stars=\"map\"") && !html.contains("part=map"));

    // 같은 주소의 .json·.md 가 같은 별을 낸다
    let js = get(s.local, "/about.json").json();
    let roles: Vec<&str> = js["blocks"].as_array().unwrap().iter().map(|b| b["role"].as_str().unwrap()).collect();
    // 노트 손보기(새 노트, 태그)는 아래 막대의 「노트」 칸(노트 목록)에서 간다
    assert_eq!(roles, ["star-map", "section"]);
    assert_eq!(json_rows(&js), html_rows(&html));
    assert_eq!(js["blocks"][0]["stars"].as_array().unwrap().len(), 8);
    assert_eq!(js["blocks"][0]["center"]["href"], "/now");
    let md = get(s.local, "/about.md").text();
    assert!(md.contains(&format!("[요리 연습](/about/{})", seg("요리 연습"))), "{md}");
    assert!(md.contains("[떠 있는 것 8](/about/_floating)"), "{md}");

    // 작은 별
    let small = get(s.local, "/about/_small").text();
    assert_eq!(attr_all(&small, "row", "data-id"), ["709", "710"]);
    assert!(small.contains("data-code=\"small\"") && small.contains("aria-current=\"page\""));
}

#[test]
fn a_big_star_board_shows_its_children_and_who_linked() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let base = format!("/about/{}", seg("요리 연습"));
    let r = get(s.local, &base);
    assert_eq!(r.status, 200, "{}", r.text());
    let html = r.text();
    assert_eq!(attr_all(&html, "star", "data-id"), ["701"]);
    // 프로젝트 구역은 할 일 아래(가짜 API 의 「식단 정리」가 요리 연습 아래 별에 붙어 있다)
    assert_eq!(sections(&html), ["tasks", "star-projects", "events", "notes", "sets"]);
    assert!(html.contains("data-id=\"5807\"") && html.contains("data-id=\"5802\""), "큰 별은 아래 별 것도");
    // 아래 별 칩: 모두(지금), 아래 별 밖, 아래 별 둘. 아래 별은 큰 별 아래 주소
    assert_eq!(attr_all(&html, "chip", "data-code"), ["all", "own", "sub", "sub"]);
    assert!(html.contains(&format!("href=\"{base}/{}\"", seg("식단 기록"))));
    assert!(html.contains(&format!("href=\"{base}?own=1\"")));
    // 아래 별에 없는 노트가 기준(100)을 넘어 나누기를 권한다(보기만인 문에는 단추가 없다)
    assert!(html.contains("나누기를 권합니다(기준 100개)"), "{html}");
    assert!(html.contains("data-role=\"split-card\" data-code=\"due\"") && !html.contains("data-action=\"star_split\""));
    // 노트 줄: 아래 별 이름과 붙인 봇(주인이 붙인 것은 적지 않는다)
    assert!(html.contains("붙임: 정리 봇"));
    assert_eq!(html.matches("붙임:").count(), 1);
    // 지난 할 일은 표시, 막힌 할 일은 막힘
    assert!(html.contains("1일 지남") && html.contains("막힘"));
    // 다음 쪽
    assert!(html.contains(&format!("href=\"{base}?cursor=1766790000000000_802\"")));
    // 봇이 붙인 묶음: 묶음 화면으로 가고 되돌리기 단추는 여기 없다(다른 별 것까지 함께 되돌아가서)
    assert!(html.contains("href=\"/sets/32\"") && html.contains("이 별에 40개"));
    assert!(!html.contains("data-action=\"revert_set\""));
    // 넓은 화면에서만 보이는 곁 지도(그 칸이 보일 때 읽는다)
    assert!(html.contains("data-stars=\"board\"") && html.contains("hx-get=\"/about?part=map&amp;at=701\" hx-trigger=\"revealed\""));
    let js = get(s.local, &format!("{base}.json")).json();
    assert_eq!(json_rows(&js), html_rows(&html));
    assert_eq!(js["blocks"][0]["split"]["code"], "due");
    assert_eq!(js["blocks"][0]["split"]["note"].as_str().map(|x| x.contains("111개")), Some(true));
    let notes = js["blocks"].as_array().unwrap().iter().find(|b| b["section"] == "notes").unwrap().clone();
    assert_eq!(notes["next"], format!("{base}?cursor=1766790000000000_802"));

    // 다음 쪽은 노트만 잇는다
    let two = get(s.local, &format!("{base}?cursor=1766790000000000_802")).text();
    assert_eq!(sections(&two), ["notes"]);
    assert!(two.contains("2025년 11월 2일"), "지난해 노트는 해까지");
    assert!(!two.contains("rel=\"next\""));
    // 아래 별 밖
    let own = get(s.local, &format!("{base}?own=1")).text();
    assert!(own.contains(&format!("href=\"{base}?own=1\" data-role=\"chip\" data-code=\"own\" aria-current=\"page\"")), "{own}");
    assert!(!own.contains("data-id=\"802\""));
    // 프로젝트 구역도 아래 별 밖만(「식단 정리」 5802 는 아래 별 「식단 기록」에, 「마감 지난 일」 5807 은 큰 별에 바로)
    assert!(own.contains("data-id=\"5807\"") && !own.contains("data-id=\"5802\""), "{own}");

    // 아래 별: 위 길에 큰 별, 다른 큰 별 아래 주소는 없다
    let sub = get(s.local, &format!("{base}/{}", seg("식단 기록")));
    assert_eq!(sub.status, 200);
    assert!(sub.text().contains(&format!("href=\"{base}\"")));
    // 아래 별은 더 나누지 않아(두 단계까지) 권하지 않고 나누기 여는 길도 없다
    assert!(!sub.text().contains("split-card") && !sub.text().contains("split-open"));
    assert_eq!(get(s.local, &format!("/about/{}/{}", seg("여행 계획"), seg("식단 기록"))).status, 404);
    let none = get(s.local, &format!("/about/{}", seg("없는 별")));
    assert_eq!(none.status, 404);
    assert!(none.text().contains("data-kind=\"missing\""));
    assert_eq!(get(s.local, "/about/_nope").status, 404);
}

#[test]
fn the_side_map_is_a_fragment_inside_the_big_star() {
    let (api, seen) = fake_api(200);
    let s = site(&api.url(), "");
    // 아래 별에서 열면 그 큰 별 안 지도: 가운데 큰 별, 둘레 아래 별, 지금 별은 채워 그린다
    let r = get(s.local, &format!("/about?part=map&at={STAR_SUB}"));
    assert_eq!(r.status, 200);
    let html = r.text();
    assert!(!html.contains("<html"), "조각이다");
    assert_eq!(attr_all(&html, "map-star", "data-id"), ["711", "712"]);
    assert!(html.contains(&format!("aria-current=\"page\" data-role=\"map-star\" data-id=\"{STAR_SUB}\"")), "{html}");
    assert!(html.contains("href=\"/about\" data-role=\"chip\" data-code=\"map\""));
    // 별 판 자체는 지도 조각을 읽지 않는다(폰이 쓰지 않는 자료를 받지 않게)
    seen.lock().unwrap().clear();
    get(s.local, &format!("/about/{}", seg("요리 연습")));
    // 메뉴의 바깥 모듈 칸 읽기와 장애 띠 재료는 어느 화면이나 따로 있다
    let paths: Vec<String> = seen.lock().unwrap().iter().map(|(p, _)| p.clone()).filter(|p| !beside_page(p)).collect();
    assert!(paths.iter().all(|p| !p.starts_with("/stars")), "{paths:?}");
    // 별 판 하나와 그 별의 프로젝트를 고르는 목록 하나(둘은 같이 읽어 차례가 바뀔 수 있다)
    assert_eq!(paths.len(), 2, "{paths:?}");
    assert_eq!(paths.iter().filter(|p| p.starts_with("/star?")).count(), 1, "{paths:?}");
    assert_eq!(paths.iter().filter(|p| p.starts_with("/projects?")).count(), 1, "{paths:?}");
}

#[test]
fn floating_and_memory_boards() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let f = get(s.local, "/about/_floating").text();
    assert_eq!(sections(&f), ["tasks", "notes"]);
    assert_eq!(html_rows(&f), BTreeSet::from(["851".to_owned(), "852".to_owned()]));
    // 기억은 따로 된 화면이다(제안과 확인한 기억, 거르기, 받아들이기는 memory.rs 가 본다). 별자리 머리와 지도 곁 칸은 같다
    let m = get(s.local, "/about/_memory").text();
    assert_eq!(sections(&m), ["mem-proposals", "mem-confirmed", "mem-reads"]);
    assert!(m.contains("data-role=\"memory\"") && m.contains("hx-get=\"/about?part=map\""), "{m}");
    let js = get(s.local, "/about/_memory.json").json();
    assert_eq!((js["blocks"][0]["role"].as_str(), js["blocks"][1]["role"].as_str()), (Some("star"), Some("memory")));
}

#[test]
fn the_item_page_shows_its_stars() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let html = get(s.local, &format!("/items/{NOTE_ID}")).text();
    assert!(
        html.contains(&format!("href=\"/about/{}/{}\" data-role=\"chip\" data-code=\"star\"", seg("요리 연습"), seg("식단 기록"))),
        "{html}"
    );
    let js = get(s.local, &format!("/items/{NOTE_ID}.json")).json();
    assert_eq!(js["blocks"][0]["stars"][0]["name"], "식단 기록");
}
