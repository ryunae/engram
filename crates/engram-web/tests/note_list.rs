//! 노트 목록 시험(12/29 옛 화면 `/notes` 에서 옮김): 내 글(기본)과 봇 글, 전체, 정렬(최근 고친 순 등), 태그 칩, 찾기, 거르기
//! (영역, 프로젝트, 정리 안 됨, 틀, 기간), 50개씩 더 보기, 최근 연 노트와 오늘 노트, 끊긴 링크, 옛 화면 주소(`?new=`), 세 형식,
//! 연 항목을 최근 연 항목에 올리기. 사람은 serve 문의 사람 기기, 봇은 토큰으로 연다. 값은 모두 지어낸 것이다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::Value;

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn json_of(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    r.json()
}

/// .json 의 노트 목록 칸.
fn list(v: &Value) -> &Value {
    v["blocks"].as_array().unwrap().iter().find(|b| b["type"] == "note_list").unwrap_or_else(|| panic!("노트 목록 없음: {v}"))
}

fn titles(l: &Value) -> Vec<String> {
    l["rows"].as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap().to_owned()).collect()
}

fn here(chips: &Value) -> Vec<String> {
    chips.as_array().unwrap().iter().filter(|c| c["here"] == true).map(|c| c["label"].as_str().unwrap().to_owned()).collect()
}

/// API 에 간 읽기 주소(경로가 `path` 로 시작하는 것).
fn asked(seen: &Seen, path: &str) -> Vec<String> {
    seen.lock().unwrap().iter().map(|(p, _)| p.clone()).filter(|p| p.starts_with(path)).collect()
}

#[test]
fn my_notes_come_first_and_bots_are_apart() {
    let (api, seen) = fake_api(200);
    let s = site(&api.url(), "");
    // 기본은 내 글: 주인 이름표로 거르고 50개, 「10개 더」
    let v = json_of(s.served, "/notes.json");
    let l = list(&v);
    assert_eq!(l["total"], 60);
    assert_eq!(l["who"], "mine");
    assert_eq!(here(&l["who_chips"]), ["내 글"]);
    assert_eq!(here(&l["sort_chips"]), ["만든 순"]);
    let t = titles(l);
    assert_eq!(t.len(), 50);
    assert_eq!(t[0], "여행 계획", "고정 노트가 맨 위");
    assert!(!t.iter().any(|x| x.starts_with("봇")), "{t:?}");
    assert_eq!(l["more_href"], "/notes?n=100");
    assert!(
        asked(&seen, "/items?kind=note").iter().any(|p| p.contains("&by=user") && p.contains("limit=50")),
        "{:?}",
        asked(&seen, "/items")
    );
    // 줄: 그날, 태그, 발췌, 항목 화면 주소. 다른 해의 날은 해까지, 날이 없으면 「날짜 없음」
    let all = json_of(s.served, "/notes.json?n=100");
    let row = |title: &str| list(&all)["rows"].as_array().unwrap().iter().find(|r| r["title"] == title).unwrap().clone();
    let r = row("장보기 목록");
    assert_eq!(r["href"], "/items/4101?in=all", "기본 목록에서 연다");
    assert_eq!(r["meta"], serde_json::json!(["12월 28일", "#메모 #생활"]));
    assert_eq!(r["body"], "우유, 달걀, 예시 빵");
    assert_eq!(row("책 읽은 것")["meta"][0], "2025년 12월 30일");
    assert!(row("책 읽은 것")["body"].is_null(), "제목과 같은 발췌는 싣지 않는다");
    assert_eq!(row("날짜 없는 생각")["meta"][0], "날짜 없음");

    // 더 보기: 100개까지 물으면 60개가 다 보이고 더는 없다
    assert_eq!(titles(list(&all)).len(), 60);
    assert!(list(&all)["more_href"].is_null());

    // 봇 글: 주인이 아닌 것 전부. 줄에 쓴 봇이 선다
    let v = json_of(s.served, "/notes.json?who=bot");
    let l = list(&v);
    assert_eq!(titles(l), ["봇 요약", "봇 정리 노트"]);
    assert_eq!(l["rows"][0]["who"]["actor"], BOT_ACTOR);
    assert!(asked(&seen, "/items?kind=note").iter().any(|p| p.contains("&not_by=user")));
    assert!(asked(&seen, "/note_tree").iter().any(|p| p.contains("who=bot")), "고르기 재료도 쓴 사람을 따른다");
    // 전체: 가르지 않는다
    let l = json_of(s.served, "/notes.json?who=all&n=100");
    assert_eq!(list(&l)["total"], 62);
    assert_eq!(here(&list(&l)["who_chips"]), ["전체"]);

    // HTML: 아래 막대의 「노트」 칸이 이 화면, 머리의 수, 새 노트와 태그, 칩 줄, 줄 전체 링크
    let html = get(s.served, "/notes").text();
    assert!(html.contains("href=\"/notes\" data-role=\"tab\" aria-current=\"page\""), "{html}");
    assert!(html.contains("<h2 id=\"h-notes\">노트<small>60</small></h2>"), "{html}");
    assert!(html.contains("href=\"/notes/new\" data-role=\"note-new\""));
    assert!(html.contains("href=\"/tags\""));
    assert!(html.contains("href=\"/types\" data-role=\"types\""), "틀 화면으로 {html}");
    assert!(html.contains("data-role=\"note-who\"") && html.contains("data-role=\"note-sort\""));
    assert!(html.contains("data-keep-query=\"q n who sort tag area project type from to\""));
    assert!(html.contains("class=\"row go\" data-role=\"row\" data-id=\"4101\""), "{html}");
    assert!(html.contains("href=\"/notes?n=100\""));
}

#[test]
fn sorting_edited_shows_when_and_links_count() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let l = json_of(s.served, "/notes.json?sort=edited");
    let l = list(&l);
    assert_eq!(here(&l["sort_chips"]), ["최근 고친 순"]);
    let t = titles(l);
    assert_eq!(t[..3], ["여행 계획", "회의 메모", "장보기 목록"], "고정 다음 최근 고친 순");
    assert_eq!(l["rows"][1]["meta"], serde_json::json!(["12월 27일", "고침 12월 29일", "#메모 #일"]));
    let l = json_of(s.served, "/notes.json?sort=links");
    assert_eq!(list(&l)["rows"][1]["meta"][1], "연결 3");
    // 찾는 중이면 첫 칩이 관련 순이고, 만든 순은 주소에 적는다
    let l = json_of(s.served, "/notes.json?q=%ED%9A%8C%EC%9D%98");
    let l = list(&l);
    assert_eq!(titles(l), ["회의 메모"]);
    assert_eq!(here(&l["sort_chips"]), ["관련 순"]);
    assert_eq!(l["sort_chips"][1]["href"], "/notes?q=%ED%9A%8C%EC%9D%98&sort=made");
    assert_eq!(json_of(s.served, "/notes.json?q=%ED%9A%8C%EC%9D%98")["title"], "노트 | 회의");
    // 찾는 말이 너무 길면 422
    let r = get(s.served, &format!("/notes?q={}", "a".repeat(201)));
    assert_eq!(r.status, 422);
}

#[test]
fn tags_and_filters_narrow_the_list() {
    let (api, seen) = fake_api(200);
    let s = site(&api.url(), "");
    let v = json_of(s.served, "/notes.json");
    let l = list(&v);
    // 태그 칩: 갈래(메모, 지식)가 앞, 그다음 많이 쓴 것. 수는 지금 목록(내 글)의 수다
    let chips: Vec<String> = l["tag_chips"].as_array().unwrap().iter().map(|c| format!("{} {}", c["label"], c["count"])).collect();
    assert_eq!(chips[..3], ["\"메모\" 2", "\"지식\" 1", "\"모음\" 55"], "{chips:?}");
    assert!(!chips.iter().any(|c| c.contains("정리")), "봇 글의 태그는 내 글 칩에 없다");
    // 태그 하나: 그 태그를 단 것만. 칩을 다시 누르면 뺀다. 거르지 않은 목록이 아니라 끊긴 링크는 없다
    let v = json_of(s.served, "/notes.json?tag=%EB%A9%94%EB%AA%A8");
    let l = list(&v);
    assert_eq!(titles(l), ["회의 메모", "장보기 목록"]);
    assert_eq!(here(&l["tag_chips"]), ["메모"]);
    assert_eq!(l["tag_chips"][0]["href"], "/notes");
    assert!(l["broken"].as_array().unwrap().is_empty());
    assert!(asked(&seen, "/dangling").len() == 1, "끊긴 링크는 거르지 않은 목록에서만 읽는다");

    // 고르기: 영역은 큰 영역 다음 작은 영역, 프로젝트는 정리 안 됨이 맨 앞, 틀
    let v = json_of(s.served, "/notes.json");
    let f = &list(&v)["filter"];
    let opts = |k: &str| f[k].as_array().unwrap().iter().map(|o| o["label"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(opts("areas"), ["생활", "생활 > 여행", "일"]);
    assert_eq!(opts("projects"), ["정리 안 됨", "예시 프로젝트"]);
    assert_eq!(opts("types"), ["회의"]);
    // 정리 안 됨, 프로젝트, 틀, 기간(거꾸로 적으면 바로 놓는다)
    assert_eq!(list(&json_of(s.served, "/notes.json?project=0&n=100"))["total"], 58);
    assert_eq!(titles(list(&json_of(s.served, "/notes.json?project=9"))), ["책 읽은 것", "회의 메모"]);
    assert_eq!(titles(list(&json_of(s.served, "/notes.json?type=%ED%9A%8C%EC%9D%98"))), ["회의 메모"]);
    let v = json_of(s.served, "/notes.json?from=2026-12-31&to=2026-12-27");
    let l = list(&v);
    assert_eq!((l["filter"]["from"].as_str(), l["filter"]["to"].as_str()), (Some("2026-12-27"), Some("2026-12-31")));
    assert_eq!(titles(l), ["회의 메모", "장보기 목록"]);
    assert_eq!(l["filter"]["clear"], "/notes");
    // 못 읽은 날은 빼고 거르며 알린다. 모르는 영역(409)은 빈 목록이다
    let html = get(s.served, "/notes?from=12-01").text();
    assert!(html.contains("날짜는 2026-12-29 처럼 적어 주세요."), "{html}");
    assert!(html.contains("details class=\"grp\" data-role=\"bunch\" data-code=\"filter\" open"), "거르기 묶음이 펴진다");
    let l = json_of(s.served, "/notes.json?area=99");
    assert_eq!((list(&l)["total"].as_u64(), list(&l)["empty"].as_str()), (Some(0), Some("맞는 노트가 없습니다.")));
    // 거르기 양식은 찾는 말, 쓴 사람, 정렬, 태그를 함께 보낸다
    let html = get(s.served, "/notes?who=bot&sort=title&tag=%EC%A0%95%EB%A6%AC").text();
    assert!(html.contains("<input type=\"hidden\" name=\"who\" value=\"bot\"><input type=\"hidden\" name=\"sort\" value=\"title\"><input type=\"hidden\" name=\"tag\" value=\"정리\">"), "{html}");
}

#[test]
fn recent_notes_and_broken_links() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let l = json_of(s.served, "/notes.json");
    let l = list(&l);
    assert_eq!(titles(&serde_json::json!({"rows": l["today"]})), ["장보기 목록"]);
    assert_eq!(titles(&serde_json::json!({"rows": l["recent"]})), ["여행 계획", "회의 메모"]);
    assert_eq!(l["recent"][0]["href"], "/items/4103?in=all");
    // 끊긴 링크: 없는 이름은 /open 으로, `#번호` 는 글자만, 없는 절은 그 노트로. 있는 절(#일정)은 끊긴 것이 아니다
    let b = l["broken"].as_array().unwrap();
    let names: Vec<(&str, &Value)> = b.iter().map(|x| (x["name"].as_str().unwrap(), &x["href"])).collect();
    assert_eq!(names.len(), 3, "{b:?}");
    assert_eq!(names[0], ("없는 노트", &Value::from("/open?name=%EC%97%86%EB%8A%94+%EB%85%B8%ED%8A%B8")));
    assert_eq!(names[1], ("#123", &Value::Null));
    assert_eq!(names[2], ("여행 계획#짐 싸기", &Value::from("/items/4103")));
    assert_eq!(b[2]["callers"][0]["title"], "책 읽은 것");
    assert_eq!(b[0]["n"], 2);
    // 옛 화면에만 있던 파일 가져오기도 새 화면으로 옮겨 옛 화면 링크는 없다
    assert!(l.get("old").is_none());
    // .md 도 같은 내용이다
    let md = get(s.served, "/notes.md").text();
    assert!(md.contains("## 노트 60\n"), "{md}");
    assert!(md.contains("쓴 사람: **내 글** | [봇 글](/notes?who=bot) | [전체](/notes?who=all)\n"), "{md}");
    assert!(md.contains("[장보기 목록](/items/4101?in=all)"), "{md}");
    assert!(md.contains("### 최근 노트") && md.contains("### 끊긴 링크 3"), "{md}");
}

/// 넓은 화면(1200 이상) 노트 화면은 노트 자리에서 연다: 왼쪽 칸이 그 노트를 연 노트 목록(고른 줄에 표시)이고 탭은 「노트」,
/// 가운데 칸 닫기는 그 목록으로 간다. 노트 화면 안에서 옮겨도(고치기) 쿠키로 그 목록에 머문다. 할 일과 작업일지는 그대로 지금 선이다.
#[test]
fn notes_open_beside_their_list() {
    let (api, seen) = fake_api(200);
    let s = site(&api.url(), "");
    // 거른 목록의 줄은 그 물음을 싣는다(줄 수는 뺀다)
    let q = "in=sort%3Aedited&in=tag%3A%EB%A9%94%EB%AA%A8";
    let l = json_of(s.served, "/notes.json?tag=%EB%A9%94%EB%AA%A8&sort=edited&n=100");
    assert_eq!(list(&l)["rows"][1]["href"], format!("/items/4101?{q}").as_str());
    // 그 줄을 열면 왼쪽 칸이 같은 목록이고 고른 노트 줄에 표시, 쿠키에 그 목록을 담는다
    let r = get(s.served, &format!("/items/4101?{q}"));
    assert_eq!(r.status, 200, "{}", r.text());
    let html = r.text();
    let line = html.split("data-col=\"line\"").nth(1).expect("왼쪽 칸");
    let notes = line.split("data-section=\"notes-side\"").nth(1).expect("노트 목록 칸").split("</section>").next().unwrap();
    assert!(notes.contains("class=\"row sel go\" data-role=\"row\" data-id=\"4101\" data-kind=\"note\" aria-current=\"true\""), "{notes}");
    assert!(notes.contains(&format!("href=\"/items/4102?{}\"", q.replace('&', "&amp;"))), "줄 링크도 그 목록: {notes}");
    assert!(!notes.contains("data-id=\"4103\""), "메모 태그가 없는 노트는 없다: {notes}");
    assert!(asked(&seen, "/items?kind=note").iter().any(|p| p.contains("&tag=%EB%A9%94%EB%AA%A8&sort=edited&by=user")));
    assert!(html.contains("<a class=\"tab\" href=\"/notes\" data-role=\"tab\" aria-current=\"page\">"), "{html}");
    let close = "href=\"/notes?sort=edited&amp;tag=%EB%A9%94%EB%AA%A8\" data-role=\"detail-close\"";
    assert!(html.contains(close), "{html}");
    assert_eq!(r.header("Set-Cookie"), Some(format!("engram-notes-in={q}; Path=/items; HttpOnly; SameSite=Strict; Secure").as_str()));

    // 주소에 목록이 없으면(고치기, 본문 링크) 쿠키의 목록에 머물고 쿠키는 그대로 둔다. 쿠키도 없으면 기본 목록이다
    let mut h = served_headers();
    let kept = format!("engram-notes-in={q}");
    h.push(("Cookie", kept.as_str()));
    let r = request(s.served, "GET", "/items/4101?edit=1", None, &h);
    assert!(r.text().contains(close) && r.text().contains("<textarea"), "{}", r.text());
    assert!(r.header("Set-Cookie").is_none());
    let html = get(s.served, "/items/4101").text();
    assert!(html.contains("href=\"/notes\" data-role=\"detail-close\"") && html.contains("<span>목록으로</span>"), "{html}");
    // 이 맥 안은 https 가 아니라 Secure 를 붙이지 않는다
    let r = request(s.local, "GET", "/items/4101?in=all", None, &[]);
    assert_eq!(r.header("Set-Cookie"), Some("engram-notes-in=in=all; Path=/items; HttpOnly; SameSite=Strict"));

    // 할 일과 작업일지는 왼쪽이 지금 선이고 닫기는 지금으로 간다
    for id in [201, NEAR_LOG_ID] {
        let html = get(s.served, &format!("/items/{id}")).text();
        assert!(html.contains("href=\"/now\" data-role=\"detail-close\"") && !html.contains("notes-side"), "{id} {html}");
    }
}

#[test]
fn old_addresses_readers_and_recent_opens() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    // 옛 화면 주소의 새 노트(`?new=`)는 새 노트 양식으로 넘긴다
    let r = get(s.served, "/notes?new=%EC%9E%A5%EB%B3%B4%EA%B8%B0");
    assert_eq!((r.status, r.header("Location")), (303, Some("/notes/new?title=%EC%9E%A5%EB%B3%B4%EA%B8%B0")));
    // 이 맥 안(보기만)은 새 노트 단추가 없다. 봇은 토큰으로 읽는다
    let html = request(s.local, "GET", "/notes", None, &[]).text();
    assert!(html.contains("data-role=\"note-list\"") && !html.contains("data-role=\"note-new\""), "{html}");
    let auth = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", "/notes.json", None, &[("Authorization", auth.as_str()), ("Accept", "application/json")]);
    assert_eq!(r.status, 200, "{}", r.text());
    // 사람 기기에서 연 항목은 최근 연 항목에 올린다(주인 이름표). 이 맥 안과 봇, 항목이 아닌 주소는 올리지 않는다
    let mut h = served_headers();
    h.push(("X-Engram-Seen", "load"));
    assert_eq!(request(s.served, "GET", "/seen?p=%2Fitems%2F4101", None, &h).status, 204);
    assert_eq!(request(s.served, "GET", "/seen?p=%2Fnotes", None, &h).status, 204);
    assert_eq!(request(s.local, "GET", "/seen?p=%2Fitems%2F4102", None, &[("X-Engram-Seen", "load")]).status, 204);
    let pushed = || {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(m, p, _, _)| m == "POST" && p == "/recent")
            .map(|(_, _, a, b)| (a.clone(), b.clone()))
            .collect::<Vec<_>>()
    };
    for _ in 0..50 {
        if !pushed().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    let got = pushed();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].1, serde_json::json!({"actor": "user", "id": 4101}));
    assert_eq!(got[0].0.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
}
