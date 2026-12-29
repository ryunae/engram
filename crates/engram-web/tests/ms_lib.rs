//! 원고 둘째 묶음(옛 화면 `/write` 에서 옮김, 2026-12-29): 이어 보기, 자료집 화면과 시트 추가, 원고의 자료집 칸과 자료집 연결,
//! 글 화면의 자료 칸과 자료 연결. 사람은 serve 문의 사람 기기, 봇은 토큰으로 보낸다. 원고 자료는 지어낸 것이다.

mod common;

use common::ms::*;
use common::*;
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
    doc["blocks"].as_array().unwrap().iter().find(|b| b["role"] == "ms").cloned().unwrap_or_else(|| panic!("ms 칸 없음: {doc}"))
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

fn attr_all(html: &str, role: &str, name: &str) -> Vec<String> {
    html.split(&format!("data-role=\"{role}\""))
        .skip(1)
        .filter_map(|part| {
            let tag = &part[..part.find('>').unwrap()];
            tag.split(&format!("{name}=\"")).nth(1).map(|s| s[..s.find('"').unwrap()].to_owned())
        })
        .collect()
}

fn ids(xs: &[i64]) -> Vec<String> {
    xs.iter().map(|x| x.to_string()).collect()
}

/// 켜진 고르기 칸의 값(`name="<이름>" value="<값>" checked`).
fn checked(html: &str, name: &str) -> Vec<String> {
    html.split(&format!("name=\"{name}\" value=\""))
        .skip(1)
        .filter(|part| part[..part.find('>').unwrap()].contains("checked"))
        .map(|part| part[..part.find('"').unwrap()].to_owned())
        .collect()
}

#[test]
fn read_through_joins_counted_pieces_in_order() {
    let (api, _, _) = ms_api();
    let s = site(&api.url(), "");
    let r = get(s.served, &format!("/write/{BOOK}/read"));
    assert_eq!(r.status, 200, "{}", r.text());
    let html = own(&r.text());
    // 제외한 글, 휴지통 글, 시트와 그 아래는 없다. 장은 큰 제목, 장면은 작은 제목
    assert_eq!(attr_all(&html, "ms-piece", "data-id"), ids(&[CH1, SCENE, CH2, STORM, LONG]));
    assert!(html.contains(&format!("<h2><a href=\"/write/{BOOK}/{CH1}\">1장 출발</a></h2>")), "{html}");
    assert!(html.contains(&format!("<h3><a href=\"/write/{BOOK}/{SCENE}\">항구의 아침</a></h3>")), "{html}");
    for want in [SCENE_BODY, STORM_BODY, "긴 장면 1쪽 글.", "긴 장면 7쪽 글.", "글 3 | 2,100자"] {
        assert!(html.contains(want), "{want} {html}");
    }
    assert!(!html.contains(OUT_BODY) && !html.contains("선장"), "{html}");
    assert!(!html.contains("rel=\"next\""), "한 번에 다 싣는다 {html}");

    // 여기부터: 앞 글은 건너뛰고 처음부터 링크
    let html = own(&get(s.served, &format!("/write/{BOOK}/read?from={STORM}")).text());
    assert_eq!(attr_all(&html, "ms-piece", "data-id"), ids(&[STORM, LONG]));
    assert!(html.contains("앞의 글 3개는 건너뛰었습니다.") && html.contains(&format!("href=\"/write/{BOOK}/read\"")), "{html}");
    // 장 하나: 본문 없는 장 자체는 맨 위 제목이 말한다
    let html = own(&get(s.served, &format!("/write/{BOOK}/read?at={CH2}")).text());
    assert_eq!(attr_all(&html, "ms-piece", "data-id"), ids(&[STORM, LONG]));
    assert!(html.contains("<h1>2장 바다</h1>"), "{html}");
    // 제외한 글에서는 이어 볼 수 없다, 없는 원고
    assert_eq!(get(s.served, &format!("/write/{BOOK}/read?from={OUT}")).status, 404);
    assert_eq!(get(s.served, &format!("/write/{BOOK}/read?at=abc")).status, 404);
    assert_eq!(get(s.served, &format!("/write/{NOT_BOOK}/read")).status, 404);
    // 옛 화면 주소
    let r = get(s.served, &format!("/write/{BOOK}?view=read&at={CH2}"));
    assert_eq!(r.status, 303);
    assert_eq!(r.header("Location"), Some(&format!("/write/{BOOK}/read?at={CH2}")[..]));
    // .json, .md
    let v = get_json(s.served, &format!("/write/{BOOK}/read.json?from={SCENE}"));
    assert_eq!(v["page"]["kind"], "read");
    assert_eq!(v["page"]["skipped"], 1);
    assert_eq!(v["page"]["items"].as_array().unwrap().len(), 4);
    let mut h = served_headers();
    h.push(("Accept", "text/markdown"));
    let md = request(s.served, "GET", &format!("/write/{BOOK}/read"), None, &h).text();
    assert!(md.contains("## [1장 출발]") && md.contains("### [항구의 아침]") && md.contains(STORM_BODY), "{md}");

    // 들어가는 길: 차례 아래, 원고에 넣는 글 화면 아래(제외한 글에는 없다). 옛 화면 링크에는 이어 보기가 없다
    let html = own(&get(s.served, &format!("/write/{BOOK}")).text());
    assert_eq!(attr_all(&html, "ms-read-link", "aria-label"), ["이어 보기"]);
    assert!(html.contains(&format!("href=\"/write/{BOOK}/read\"")) && !html.contains("view=read"), "{html}");
    let html = own(&get(s.served, &format!("/write/{BOOK}/{SCENE}")).text());
    assert!(html.contains(&format!("href=\"/write/{BOOK}/read?from={SCENE}\"")), "{html}");
    let html = own(&get(s.served, &format!("/write/{BOOK}/{OUT}")).text());
    assert!(attr_all(&html, "ms-read-link", "aria-label").is_empty(), "{html}");
}

#[test]
fn shelves_sheets_and_links_show_where_they_are_used() {
    let (api, _, _) = ms_api();
    let s = site(&api.url(), "");
    // 원고 목록: 자료집은 원고 아래 따로
    let html = own(&get(s.served, "/write").text());
    assert_eq!(attr_all(&html, "ms-book", "data-id"), ids(&[SERIAL, BOOK, KEPT]));
    assert_eq!(attr_all(&html, "ms-shelf", "data-id"), ids(&[SHELF, SHELF2]));

    // 차례: 이은 자료집(시트 수, 함께 쓰는 원고), 원고 안 시트, 자료집 연결(이은 것만 켜짐)
    let html = own(&get(s.served, &format!("/write/{BOOK}")).text());
    assert_eq!(attr_all(&html, "ms-shelf", "data-id"), ids(&[SHELF]));
    assert!(html.contains("시트 3개") && html.contains("함께 쓰는 원고: 주말 연재"), "{html}");
    assert_eq!(attr_all(&html, "ms-sheet", "data-id"), ids(&[SHEET]));
    assert!(html.contains(&format!("action=\"/write/{BOOK}/shelves\"")), "{html}");
    assert_eq!(checked(&html, "shelf"), ids(&[SHELF]));
    assert_eq!(html.matches("name=\"shelf\"").count(), 2, "자료집 둘, 프로젝트 없음 줄은 없다 {html}");

    // 글 화면: 이 글에 연결한 시트와 자료 연결(종류마다 고르기)
    let html = own(&get(s.served, &format!("/write/{BOOK}/{SCENE}")).text());
    let lib = &html[html.find("data-role=\"ms-lib\"").unwrap()..];
    assert_eq!(attr_all(lib, "ms-sheet", "data-id"), ids(&[MATE]));
    assert!(lib.contains(&format!("href=\"/write/{SHELF}/{MATE}\"")) && lib.contains("늘 웃는다."), "{lib}");
    assert!(lib.contains(&format!("action=\"/write/{BOOK}/{SCENE}/sheets\"")), "{lib}");
    assert_eq!(checked(lib, "sheet"), ids(&[MATE]));
    let legends: Vec<&str> = lib.split("<legend>").skip(1).map(|p| &p[..p.find('<').unwrap()]).collect();
    assert_eq!(legends, ["인물", "장소", "설정"]);
    // 든 곳이 둘(자료집, 원고)이라 든 곳을 적는다
    assert!(lib.contains(SHELF_TITLE) && lib.contains(BOOK_TITLE), "{lib}");

    // 자료집 화면: 시트를 종류마다, 휴지통 시트는 없다, 시트 추가
    let r = get(s.served, &format!("/write/{SHELF}"));
    assert_eq!(r.status, 200, "{}", r.text());
    let html = own(&r.text());
    assert_eq!(attr_all(&html, "ms-shelf", "data-kind"), ["character", "place", "lore"]);
    assert_eq!(attr_all(&html, "ms-sheet", "data-id"), ids(&[MATE, ISLE, RULE]));
    assert!(!html.contains("버린 시트") && !html.contains("data-role=\"ms-line\""), "{html}");
    assert!(html.contains(&format!("action=\"/write/{SHELF}/sheets/add\"")), "{html}");
    assert!(!html.contains("data-role=\"ms-files\"") && !html.contains("data-action=\"ms_add\""), "{html}");
    let v = get_json(s.served, &format!("/write/{SHELF}.json"));
    assert_eq!(v["page"]["kind"], "shelf");
    assert_eq!(v["page"]["sheets"].as_array().unwrap().len(), 3);

    // 시트 하나: 제목과 본문만 고친다. 파일, 자료 칸, 이어 보기, 옮기기는 없다
    let html = own(&get(s.served, &format!("/write/{SHELF}/{MATE}")).text());
    assert!(html.contains("name=\"title\"") && html.contains("name=\"body\""), "{html}");
    for not in [
        "name=\"synopsis\"",
        "name=\"scene_status\"",
        "name=\"include\"",
        "data-role=\"ms-files\"",
        "data-role=\"ms-lib\"",
        "ms-read-link",
        "data-role=\"ms-move\"",
    ] {
        assert!(!html.contains(not), "{not} {html}");
    }
    assert!(html.contains(&format!("href=\"/write/{SHELF}\"")), "올라가는 길은 자료집 {html}");
}

#[test]
fn link_writes_reach_the_api() {
    let (api, _, calls) = ms_api();
    let s = site(&api.url(), "");
    // 자료 연결: 항해사는 끊고 등대섬(장소), 바다 규칙(설정)은 잇는다
    let at = format!("/write/{BOOK}/{SCENE}/sheets");
    let r = post(s.served, &at, &format!("sheet={ISLE}&sheet={RULE}"));
    assert_eq!(location(&r), format!("/write/{BOOK}/{SCENE}?did=ms_sheets_saved"));
    assert_eq!(sent(&calls, "POST", "/link/remove")[0]["id"], MATE_LINK);
    let made = sent(&calls, "POST", "/link");
    assert_eq!(made.len(), 2);
    assert_eq!((made[0]["from"].as_i64(), made[0]["to"].as_i64(), made[0]["kind"].as_str()), (Some(SCENE), Some(ISLE), Some("setting")));
    assert_eq!((made[1]["to"].as_i64(), made[1]["kind"].as_str(), made[1]["actor"].as_str()), (Some(RULE), Some("bookmark"), Some("user")));
    let html = own(&get(s.served, &format!("/write/{BOOK}/{SCENE}")).text());
    let lib = &html[html.find("data-role=\"ms-lib\"").unwrap()..];
    assert_eq!(attr_all(lib, "ms-sheet", "data-id"), ids(&[ISLE, RULE]));
    // 그대로 보내면 바뀐 것이 없다. 화면에 없는 시트는 받지 않는다. 시트 자신에서는 잇지 않는다
    let r = post(s.served, &at, &format!("sheet={ISLE}&sheet={RULE}"));
    assert_eq!(location(&r), format!("/write/{BOOK}/{SCENE}?did=ms_unchanged"));
    let r = post(s.served, &at, "sheet=999");
    assert_eq!(location(&r), format!("/write/{BOOK}/{SCENE}?say=ms_bad_sheet"));
    let r = post(s.served, &format!("/write/{BOOK}/{SHEET}/sheets"), "");
    assert_eq!(location(&r), format!("/write/{BOOK}/{SHEET}?say=ms_not_in_book"));
    assert_eq!(sent(&calls, "POST", "/link").len() + sent(&calls, "POST", "/link/remove").len(), 3);

    // 자료집 연결: 바다 세계를 끊고 도시 자료를 잇는다
    let r = post(s.served, &format!("/write/{BOOK}/shelves"), &format!("shelf={SHELF2}"));
    assert_eq!(location(&r), format!("/write/{BOOK}?did=ms_shelves_saved"));
    assert_eq!(sent(&calls, "POST", "/link/remove")[1]["id"], SHELF_LINK);
    let last = sent(&calls, "POST", "/link").pop().unwrap();
    assert_eq!((last["from"].as_i64(), last["to"].as_i64(), last["kind"].as_str()), (Some(BOOK), Some(SHELF2), Some("bookmark")));
    let html = own(&get(s.served, &format!("/write/{BOOK}")).text());
    assert_eq!(checked(&html, "shelf"), ids(&[SHELF2]));
    // 자료집에는 자료집을 잇지 않는다, 원고가 아닌 값은 받지 않는다
    let r = post(s.served, &format!("/write/{SHELF}/shelves"), &format!("shelf={SHELF2}"));
    assert_eq!(location(&r), format!("/write/{SHELF}?say=not_found"));
    let r = post(s.served, &format!("/write/{BOOK}/shelves"), &format!("shelf={SERIAL}"));
    assert_eq!(location(&r), format!("/write/{BOOK}?say=ms_bad_sheet"));

    // 시트 추가: 자료집 맨 뒤에, 그 시트 화면으로
    let r = post(s.served, &format!("/write/{SHELF}/sheets/add"), "title=%EC%A1%B0%ED%83%80%EC%88%98&role=item&key=k1");
    assert_eq!(location(&r), format!("/write/{SHELF}/{MADE}?did=ms_added"));
    let add = &sent(&calls, "POST", "/ms/add")[0];
    assert_eq!((add["parent"].as_i64(), add["role"].as_str(), add["title"].as_str()), (Some(SHELF), Some("item"), Some("조타수")));
    assert_eq!(add["source_key"], "web-ms-k1");
    // 종류가 시트가 아니면, 원고에는(자료집만), 제목이 없으면
    let r = post(s.served, &format!("/write/{SHELF}/sheets/add"), "title=a&role=scene&key=k2");
    assert_eq!(location(&r), format!("/write/{SHELF}?say=ms_bad_role"));
    let r = post(s.served, &format!("/write/{BOOK}/sheets/add"), "title=a&role=place&key=k3");
    assert_eq!(location(&r), format!("/write/{BOOK}?say=not_found"));
    let r = post(s.served, &format!("/write/{SHELF}/sheets/add"), "title=&role=place&key=k4");
    assert_eq!(location(&r), format!("/write/{SHELF}?say=ms_need_title"));
    assert_eq!(sent(&calls, "POST", "/ms/add").len(), 1);

    // 봇은 human_only, 맥 안 문은 양식이 없다
    let bot = format!("Bearer {BOT_TOKEN}");
    for (path, body) in [
        (format!("/write/{BOOK}/{SCENE}/sheets"), format!("sheet={ISLE}")),
        (format!("/write/{BOOK}/shelves"), format!("shelf={SHELF}")),
        (format!("/write/{SHELF}/sheets/add"), "title=a&role=place&key=k5".to_owned()),
    ] {
        let r = request(
            s.local,
            "POST",
            &path,
            Some(body.as_bytes()),
            &[("Authorization", &bot), ("Accept", "application/json"), ("Content-Type", "application/x-www-form-urlencoded")],
        );
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{path} {}", r.text());
    }
    let html = own(&request(s.local, "GET", &format!("/write/{BOOK}/{SCENE}"), None, &[]).text());
    assert!(html.contains("data-role=\"ms-lib\"") && !html.contains("data-action=\"ms_sheets\""), "{html}");
    let html = own(&request(s.local, "GET", &format!("/write/{SHELF}"), None, &[]).text());
    assert!(!html.contains("data-action=\"ms_sheet_add\""), "{html}");
}
