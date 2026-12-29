//! 원고 첫 묶음(`/write`, 옛 화면에서 옮김): 원고 목록, 차례, 글 하나와 그 고치기, 새 글(장면, 장, 회차), 옮기기, 파일로 받기.
//! 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다. 원고 자료는 지어낸 것이다.

mod common;

use common::ms::*;
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::Value;

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

/// .json 의 원고 칸(블록 가운데 role 이 ms 인 것).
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

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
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

#[test]
fn the_owner_sees_books_the_outline_and_a_piece() {
    let (api, seen, _) = ms_api();
    let s = site(&api.url(), "");
    // 원고 목록: 요약의 고친 차례, 보관한 원고는 접어 둔다, 원고가 아닌 프로젝트는 없다. 메뉴의 원고 칸이 열렸다
    let r = get(s.served, "/write");
    assert_eq!(r.status, 200, "{}", r.text());
    let html = own(&r.text());
    assert_eq!(attr_all(&html, "ms-book", "data-id"), ids(&[SERIAL, BOOK, KEPT]));
    assert!(html.contains("data-module=\"manuscript\" aria-current=\"page\""), "{html}");
    assert!(html.contains("회차 2") && html.contains("2,100자") && html.contains("12.27 수정"), "{html}");
    assert!(html.contains("보관한 이야기") && !html.contains("가게 일"), "{html}");
    assert!(seen.lock().unwrap().iter().all(|(_, a)| a.as_deref() == Some(&format!("Bearer {OWNER_TOKEN}")[..])));

    // 차례: 시트와 그 아래, 휴지통 글은 없다(휴지통 글은 맨 아래 접힌 휴지통에만). 제외한 글은 배지
    let r = get(s.served, &format!("/write/{BOOK}"));
    assert_eq!(r.status, 200, "{}", r.text());
    let html = own(&r.text());
    assert_eq!(attr_all(&html, "ms-line", "data-id"), ids(&[CH1, SCENE, OUT, CH2, STORM, LONG]));
    assert_eq!(attr_all(&html, "ms-line", "data-depth"), ["0", "1", "1", "0", "1", "1"]);
    assert_eq!(html.matches("버린 장면").count(), 1, "{html}");
    assert!(html.find("버린 장면") > html.find("data-role=\"ms-trash\""), "{html}");
    // 원고 안 시트(선장)는 차례가 아니라 자료집 칸의 「이 원고 안의 시트」에 있다
    assert_eq!(attr_all(&html, "ms-sheet", "data-id"), ids(&[SHEET]));
    assert_eq!(html.matches("data-state=\"warn\">제외<").count(), 1, "{html}");
    // 새 글 양식: 기본은 마지막 장 아래 장면, 넣을 곳은 원고와 장
    assert!(html.contains(&format!("action=\"/write/{BOOK}/add\"")), "{html}");
    assert!(html.contains(&format!("<option value=\"{CH2}\" selected")), "{html}");
    assert!(html.contains("<option value=\"scene\" selected"), "{html}");
    assert_eq!(html.matches("name=\"place\"").count(), 1);
    // 파일로 받기 다섯
    assert_eq!(attr_all(&html, "ms-files", "aria-label").len(), 1);
    for f in ["txt", "docx", "hwpx", "pdf", "epub"] {
        assert!(html.contains(&format!("href=\"/write/{BOOK}/export?format={f}\"")), "{f} {html}");
    }
    // 옛 화면에만 있는 것은 아래 링크
    assert!(html.contains(&format!("https://old.example:8769/write/{BOOK}")), "{html}");

    // 옛 주소 ?at= 는 글 화면으로
    let r = get(s.served, &format!("/write/{BOOK}?at={SCENE}"));
    assert_eq!(r.status, 303);
    assert_eq!(r.header("Location"), Some(&format!("/write/{BOOK}/{SCENE}")[..]));

    // 글 하나: 고치기 양식(제목, 줄거리, 진행, 원고에 넣기, 본문), 다음 글, 옮기기
    let r = get(s.served, &format!("/write/{BOOK}/{SCENE}"));
    assert_eq!(r.status, 200, "{}", r.text());
    let html = own(&r.text());
    assert!(html.contains(&format!("action=\"/write/{BOOK}/{SCENE}\"")), "{html}");
    assert!(html.contains("name=\"v\" value=\"3\""), "{html}");
    assert!(html.contains("배가 떠나기 전 마지막 아침</textarea>"), "{html}");
    assert!(html.contains("<option value=\"초고\" selected"), "{html}");
    assert!(html.contains("<option value=\"포함\" selected"), "{html}");
    // 진행은 양식에 있어 머리에는 글자 수만
    assert!(html.contains("<p class=\"m\"><span class=\"m\"><span>1,200자</span></span></p>"), "{html}");
    assert!(html.contains(&format!("{SCENE_BODY}</textarea>")), "{html}");
    assert!(html.contains(&format!("href=\"/write/{BOOK}/{OUT}\" rel=\"next\"")) && !html.contains("rel=\"prev\""), "{html}");
    // 옮기기: 첫 글이라 앞으로는 없고 뒤로는 장 맨 뒤. 시트 아래로는 못 간다
    assert!(html.contains(&format!("value=\"{CH1}-end\"")) && !html.contains(&format!("value=\"{SHEET}-end\"")), "{html}");
    assert!(html.contains(&format!("<option value=\"{CH1}-{OUT}\" selected")), "{html}");
    assert_eq!(html.matches("data-action=\"ms_move\"").count(), 2, "뒤로 단추와 옮기기 단추 {html}");

    // 긴 본문(다섯 쪽 넘음): 본문은 고치지 않고 읽기만, 제목과 틀 칸은 고친다
    let r = get(s.served, &format!("/write/{BOOK}/{LONG}"));
    assert_eq!(r.status, 200, "{}", r.text());
    let html = own(&r.text());
    assert!(!html.contains("name=\"body\"") && html.contains("본문이 길어 첫 쪽만 보입니다"), "{html}");
    assert!(html.contains("긴 장면 1쪽 글.") && html.contains("data-action=\"ms_save\""), "{html}");

    // 원고가 아닌 것, 이 원고에 없는 글, 없는 원고
    let r = get(s.served, &format!("/write/{NOT_BOOK}"));
    assert_eq!(r.status, 404);
    assert!(r.text().contains("원고가 아닙니다"), "{}", r.text());
    let r = get(s.served, &format!("/write/{BOOK}/{EP1}"));
    assert_eq!(r.status, 404);
    assert!(r.text().contains("이 원고의 글이 아닙니다"), "{}", r.text());
    assert_eq!(get(s.served, "/write/77").status, 404);
    assert_eq!(get(s.served, "/write/0").status, 404);
}

/// 넓은 화면(1200 이상) 두 칸: 차례 화면은 오른쪽에 맨 위 글(장이 아닌 첫 글)을, 글 화면은 왼쪽에 차례를 싣는다.
/// 1200 아래에서는 실은 칸이 감춰진다(parts.css). .json 은 그대로다.
#[test]
fn wide_screens_pair_the_outline_and_a_piece() {
    let (api, _, _) = ms_api();
    let s = site(&api.url(), "");
    let html = get(s.served, &format!("/write/{BOOK}")).text();
    assert!(html.contains("<body class=\"tri pair\"") && html.contains("data-tri=\"list\""), "{html}");
    let detail = &html[html.find("data-col=\"detail\"").expect("오른쪽 칸")..];
    assert!(detail.contains("data-page=\"piece\"") && detail.contains(&format!("data-id=\"{SCENE}\"")), "{detail}");
    assert!(detail.contains("고른 글") && !detail.contains("data-role=\"old-links\""), "옛 화면 링크는 차례 쪽 하나 {detail}");
    // 맨 위 글 줄에 표시(장 줄이 아니다), 줄 깊이는 그대로
    let own = own(&html);
    assert!(own.contains(&format!("class=\"d1 sel\" data-role=\"ms-line\" data-id=\"{SCENE}\"")), "{own}");
    assert_eq!(own.matches("aria-current=\"true\"").count(), 1, "{own}");

    let html = get(s.served, &format!("/write/{BOOK}/{OUT}")).text();
    assert!(html.contains("data-tri=\"item\""), "{html}");
    let line = &html[html.find("data-col=\"line\"").expect("왼쪽 칸")..];
    assert_eq!(attr_all(line, "ms-line", "data-id"), ids(&[CH1, SCENE, OUT, CH2, STORM, LONG]));
    assert!(line.contains(&format!("class=\"d1 sel\" data-role=\"ms-line\" data-id=\"{OUT}\"")), "{line}");
    // 왼쪽 차례는 줄과 이어 보기만(새 글, 자료집, 파일, 휴지통, 옛 화면은 차례 화면에)
    assert!(!line.contains("data-role=\"ms-add\"") && !line.contains("h-ms-files") && !line.contains("old-links"), "{line}");
    assert!(html.contains(&format!("href=\"/write/{BOOK}\" data-role=\"detail-close\"")), "{html}");
    // 한 쪽에 같은 id 가 둘 없다(차례와 글이 같이 보여도)
    for page in [format!("/write/{BOOK}"), format!("/write/{BOOK}/{SCENE}")] {
        let html = get(s.served, &page).text();
        for id in ["h-ms-toc", "h-ms-files", "h-ms-pfiles", "h-ms-lib", "h-ms-plib"] {
            assert!(html.matches(&format!("id=\"{id}\"")).count() <= 1, "{page} {id}");
        }
    }
    // .json 은 두 칸과 상관없다
    let v = get_json(s.served, &format!("/write/{BOOK}.json"));
    assert_eq!(v["page"]["kind"], "toc");
}

#[test]
fn outline_and_piece_come_as_md_and_json_too() {
    let (api, _, _) = ms_api();
    let s = site(&api.url(), "");
    let v = get_json(s.served, "/write");
    assert_eq!(v["page"]["kind"], "books");
    let v = get_json(s.served, &format!("/write/{BOOK}.json"));
    assert_eq!(v["book"]["title"], BOOK_TITLE);
    let lines: Vec<&str> = v["page"]["lines"].as_array().unwrap().iter().map(|l| l["title"].as_str().unwrap()).collect();
    assert_eq!(lines, ["1장 출발", "항구의 아침", "등대지기", "2장 바다", "폭풍 전야", "긴 장면"]);
    let v = get_json(s.served, &format!("/write/{SERIAL}/{EP1}.json"));
    assert_eq!(v["page"]["title"], "1화 떠나는 날");
    assert_eq!(v["page"]["body"], EP1_BODY);
    // 회차 제목이 이미 번호로 시작하면 한 번만
    let v = get_json(s.served, &format!("/write/{SERIAL}.json"));
    let lines: Vec<&str> = v["page"]["lines"].as_array().unwrap().iter().map(|l| l["title"].as_str().unwrap()).collect();
    assert_eq!(lines, ["1화 떠나는 날", "2화 돌아온 편지"]);

    let md = get(s.served, &format!("/write/{BOOK}.md")).text();
    assert!(md.contains(BOOK_TITLE) && md.contains("항구의 아침") && md.contains("등대지기"), "{md}");
    let md = get(s.served, &format!("/write/{BOOK}/{SCENE}.md")).text();
    assert!(md.contains("항구의 아침") && md.contains("새벽 안개가 부두를 덮었다."), "{md}");
}

#[test]
fn new_pieces_land_where_the_outline_shows() {
    let (api, _, calls) = ms_api();
    let s = site(&api.url(), "");
    let add = format!("/write/{BOOK}/add");
    // 장 아래 장면: 새 글 화면으로
    let r = post(s.served, &add, &format!("title={}&kind=scene&place={CH2}&key=k1", enc("새 장면")));
    assert_eq!(location(&r), format!("/write/{BOOK}/{MADE}?did=ms_added"));
    let got = sent(&calls, "POST", "/ms/add");
    assert_eq!(got.len(), 1);
    let b = &got[0];
    assert_eq!((b["parent"].as_i64(), b["role"].as_str(), b["title"].as_str()), (Some(CH2), Some("scene"), Some("새 장면")));
    assert_eq!((b["source_key"].as_str(), b["actor"].as_str(), b["said_by"].as_str()), (Some("web-ms-k1"), Some("user"), Some("user")));
    assert!(b.get("props").is_none());
    // 원고 맨 위의 장: 차례로
    let r = post(s.served, &add, &format!("title={}&kind=chapter&place={BOOK}&key=k2", enc("3장 귀향")));
    assert_eq!(location(&r), format!("/write/{BOOK}?did=ms_added"));
    // 회차: 원고 안 가장 큰 번호 다음
    let r = post(s.served, &format!("/write/{SERIAL}/add"), &format!("title={}&kind=episode&place={SERIAL}&key=k3", enc("새 편지")));
    assert_eq!(location(&r), format!("/write/{SERIAL}/{MADE}?did=ms_added"));
    assert_eq!(sent(&calls, "POST", "/ms/add")[2]["props"]["episode_no"], 3);

    // 받지 않는 것: 장면 아래, 시트 아래, 빈 제목, 모르는 종류, 열쇠 없음. API 까지 가지 않는다
    for (body, say) in [
        (format!("title=a&kind=scene&place={SCENE}&key=k4"), "ms_bad_place"),
        (format!("title=a&kind=scene&place={SHEET}&key=k5"), "ms_bad_place"),
        (format!("title=+&kind=scene&place={CH1}&key=k6"), "ms_need_title"),
        (format!("title=a&kind=lore&place={CH1}&key=k7"), "ms_bad_kind"),
        (format!("title=a&kind=scene&place={CH1}"), "bad_form"),
    ] {
        let r = post(s.served, &add, &body);
        assert_eq!(location(&r), format!("/write/{BOOK}?say={say}"), "{body}");
    }
    assert_eq!(sent(&calls, "POST", "/ms/add").len(), 3);
    // 거절 알림이 차례 위에 뜬다
    let html = own(&get(s.served, &format!("/write/{BOOK}?say=ms_bad_place")).text());
    assert!(html.contains("넣을 곳이나 옮길 곳이 맞지 않습니다"), "{html}");
}

#[test]
fn moving_stays_inside_the_book_and_never_under_itself() {
    let (api, _, calls) = ms_api();
    let s = site(&api.url(), "");
    let mv = |at: i64, to: &str| post(s.served, &format!("/write/{BOOK}/{at}/move"), &format!("to={to}"));
    // 다른 장의 글 앞으로
    let r = mv(SCENE, &format!("{CH2}-{STORM}"));
    assert_eq!(location(&r), format!("/write/{BOOK}/{SCENE}?did=ms_moved"));
    // 원고 맨 뒤로
    let r = mv(CH1, &format!("{BOOK}-end"));
    assert_eq!(location(&r), format!("/write/{BOOK}/{CH1}?did=ms_moved"));
    let got = sent(&calls, "POST", "/ms/move");
    assert_eq!((got[0]["id"].as_i64(), got[0]["parent"].as_i64(), got[0]["before"].as_i64()), (Some(SCENE), Some(CH2), Some(STORM)));
    assert_eq!((got[1]["id"].as_i64(), got[1]["parent"].as_i64(), got[1]["before"].is_null()), (Some(CH1), Some(BOOK), true));
    assert_eq!(got[0]["actor"], "user");
    // 받지 않는 곳: 제 아래, 시트 아래, 장면 아래, 다른 부모의 글 앞, 휴지통 글, 모양이 틀린 값
    for (at, to) in [
        (CH1, format!("{CH1}-end")),
        (SCENE, format!("{SHEET}-end")),
        (OUT, format!("{SCENE}-end")),
        (SCENE, format!("{CH1}-{STORM}")),
        (TRASHED, format!("{BOOK}-end")),
        (SCENE, "end".to_owned()),
    ] {
        let r = mv(at, &to);
        assert_eq!(location(&r), format!("/write/{BOOK}/{at}?say=ms_bad_place"), "{at} {to}");
    }
    assert_eq!(sent(&calls, "POST", "/ms/move").len(), 2);
}

#[test]
fn saving_sends_only_what_changed_and_keeps_typing_on_refusal() {
    let (api, _, calls) = ms_api();
    let s = site(&api.url(), "");
    let at = format!("/write/{BOOK}/{SCENE}");
    let form = |v: &str, syn: &str, status: &str, include: &str, body: &str| {
        format!(
            "v={v}&title={}&synopsis={}&scene_status={}&include={}&body={}",
            enc("항구의 아침"),
            enc(syn),
            enc(status),
            enc(include),
            enc(body)
        )
    };
    // 그대로 보내면 API 에 가지 않는다(화면 양식은 CRLF 로 보낸다)
    let r = post(s.served, &at, &form("3", "배가 떠나기 전 마지막 아침", "초고", "포함", &SCENE_BODY.replace('\n', "\r\n")));
    assert_eq!(location(&r), format!("{at}?did=ms_unchanged"));
    assert!(sent(&calls, "PUT", "/item").is_empty());
    // 줄거리, 진행, 본문을 고친다: 틀 칸은 읽은 칸 위에 바뀐 것만 얹고, 본문은 통째로
    let r = post(s.served, &at, &form("3", "다시 쓴 줄거리", "수정", "포함", "고친 본문.\r\n둘째 줄."));
    assert_eq!(location(&r), format!("{at}?did=ms_saved"));
    let put = sent(&calls, "PUT", "/item");
    assert_eq!(put.len(), 1);
    let b = &put[0];
    assert_eq!((b["id"].as_i64(), b["expected_version"].as_i64(), b["whole_body"].as_bool()), (Some(SCENE), Some(3), Some(true)));
    assert_eq!(b["changes"]["props"], serde_json::json!({"role": "scene", "synopsis": "다시 쓴 줄거리", "scene_status": "수정"}));
    assert_eq!(b["changes"]["body"], "고친 본문.\n둘째 줄.");
    assert!(b["changes"].get("title").is_none());
    assert_eq!((b["actor"].as_str(), b["said_by"].as_str()), (Some("user"), Some("user")));
    // 같은 양식을 두 번 누르면 둘째도 첫째의 답(판이 어긋났다고 다시 그리지 않고, 다시 저장하지 않는다)
    let r = post(s.served, &at, &form("3", "다시 쓴 줄거리", "수정", "포함", "고친 본문.\r\n둘째 줄."));
    assert_eq!(location(&r), format!("{at}?did=ms_saved"));
    assert_eq!(sent(&calls, "PUT", "/item").len(), 1);

    // 원고에서 빼기와 진행 비우기(다른 칸은 그대로)
    let r = post(
        s.served,
        &format!("/write/{BOOK}/{STORM}"),
        &format!("v=3&title={}&synopsis=&scene_status=&include={}&body={}", enc("폭풍 전야"), enc("제외"), enc(STORM_BODY)),
    );
    assert_eq!(location(&r), format!("/write/{BOOK}/{STORM}?did=ms_saved"));
    let b = &sent(&calls, "PUT", "/item")[1];
    assert_eq!(b["changes"]["props"], serde_json::json!({"role": "scene", "pov": "선장", "include": "제외"}));
    assert!(b["changes"].get("body").is_none() && b.get("whole_body").is_none(), "{b}");

    // 판이 다르면(저장해서 이제 4) 친 글을 그대로 둔 양식을 다시 그린다(409)
    let r = post(s.served, &at, &form("3", "또 다른 줄거리", "완성", "포함", "다른 기기에서 친 글"));
    assert_eq!(r.status, 409, "{}", r.text());
    let html = r.text();
    assert!(html.contains("다른 기기에서 친 글</textarea>") && html.contains("또 다른 줄거리</textarea>"), "{html}");
    assert!(html.contains("<option value=\"완성\" selected"), "{html}");
    // 긴 본문은 본문을 받지 않는다
    let r = post(s.served, &format!("/write/{BOOK}/{LONG}"), &format!("v=3&title={}&body=x", enc("긴 장면")));
    assert_eq!(r.status, 409, "{}", r.text());
    assert!(r.text().contains("본문이 길어 여기서는 고치지 못합니다"));
    // 빈 제목, 이 원고에 없는 글
    let r = post(s.served, &at, &format!("v=4&title=+&body={}", enc(SCENE_BODY)));
    assert_eq!(r.status, 400, "{}", r.text());
    let r = post(s.served, &format!("/write/{BOOK}/{EP1}"), "v=3&title=a");
    assert_eq!(r.status, 404, "{}", r.text());
    assert!(r.text().contains("이 원고의 글이 아닙니다"), "{}", r.text());
    assert_eq!(sent(&calls, "PUT", "/item").len(), 2);

    // .json 으로 물으면 결과를 바로 준다
    let mut h = served_headers();
    h.extend([
        ("Origin", "https://mac.example:8769"),
        ("Content-Type", "application/x-www-form-urlencoded"),
        ("Accept", "application/json"),
    ]);
    let r = request(s.served, "POST", &at, Some(b"v=9&title=a"), &h);
    assert_eq!((r.status, r.json()["error"].as_str()), (409, Some("version_conflict")), "{}", r.text());
}

#[test]
fn writes_are_for_people_only() {
    let (api, _, calls) = ms_api();
    let s = site(&api.url(), "");
    // 이 맥 안 문(토큰 없음): 보기만, 양식이 없다
    let html = own(&request(s.local, "GET", &format!("/write/{BOOK}/{SCENE}"), None, &[]).text());
    assert!(html.contains("항구의 아침") && !html.contains("data-action=\"ms_save\""), "{html}");
    assert!(html.contains(SCENE_BODY), "본문은 읽기로 보인다 {html}");
    assert!(html.contains("<span>초고</span><span class=\"sep\" aria-hidden=\"true\"> | </span><span>1,200자</span>"), "{html}");
    let html = own(&request(s.local, "GET", &format!("/write/{BOOK}"), None, &[]).text());
    assert!(!html.contains("data-action=\"ms_add\""), "{html}");
    // 봇은 읽기는 제 토큰으로, 쓰기는 human_only
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", &format!("/write/{BOOK}.json"), None, &[("Authorization", &bot)]);
    assert_eq!(r.status, 200, "{}", r.text());
    for (path, body) in [
        (format!("/write/{BOOK}/add"), "title=a&kind=scene&place=920&key=k"),
        (format!("/write/{BOOK}/{SCENE}"), "v=3&title=a"),
        (format!("/write/{BOOK}/{SCENE}/move"), "to=920-end"),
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
    // 다른 출처의 양식은 받지 않는다
    let mut h = served_headers();
    h.extend([("Origin", "https://evil.example"), ("Content-Type", "application/x-www-form-urlencoded")]);
    let r = request(s.served, "POST", &format!("/write/{BOOK}/{SCENE}/move"), Some(b"to=920-end"), &h);
    assert_eq!(r.status, 403, "{}", r.text());
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn files_bundle_only_counted_pieces() {
    let (api, _, _) = ms_api();
    let s = site(&api.url(), "");
    let r = get(s.served, &format!("/write/{BOOK}/export?format=txt"));
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.header("Content-Type").unwrap().starts_with("text/plain"), "{:?}", r.header("Content-Type"));
    assert!(r.header("Content-Disposition").unwrap().contains("filename*=UTF-8''"), "{:?}", r.header("Content-Disposition"));
    assert_eq!(r.header("Cache-Control"), Some("no-store"));
    let txt = r.text();
    for want in ["1장 출발", "2장 바다", "새벽 안개가 부두를 덮었다.", STORM_BODY, "긴 장면 1쪽 글.", "긴 장면 7쪽 글."]
    {
        assert!(txt.contains(want), "{want} {txt}");
    }
    // 제외한 글, 휴지통 글, 시트와 그 아래는 없다. 장면 제목은 제목 줄이 아니다
    for not in [OUT_BODY, "버린 장면", "선장", "항구의 아침"] {
        assert!(!txt.contains(not), "{not} {txt}");
    }
    assert!(txt.find("1장 출발").unwrap() < txt.find("2장 바다").unwrap());
    // 장 하나
    let txt = get(s.served, &format!("/write/{BOOK}/export?format=txt&at={CH1}")).text();
    assert!(txt.contains("1장 출발") && txt.contains("새벽 안개") && !txt.contains(STORM_BODY), "{txt}");
    // 회차는 번호 붙은 제목 줄
    let txt = get(s.served, &format!("/write/{SERIAL}/export?format=txt")).text();
    assert!(txt.contains("1화 떠나는 날") && txt.contains("2화 돌아온 편지") && !txt.contains("2화 2화"), "{txt}");
    // 다른 형식
    let r = get(s.served, &format!("/write/{BOOK}/export?format=docx"));
    assert_eq!(r.status, 200);
    assert!(r.body.starts_with(b"PK"), "docx 는 zip");
    let r = get(s.served, &format!("/write/{BOOK}/export?format=epub&at={SCENE}"));
    assert_eq!(r.status, 200);
    // 모르는 형식, 묶을 글이 없는 곳, 원고가 아닌 것
    assert_eq!(get(s.served, &format!("/write/{BOOK}/export?format=rtf")).status, 400);
    let r = get(s.served, &format!("/write/{BOOK}/export?format=txt&at={OUT}"));
    assert_eq!(r.status, 404);
    assert!(r.text().contains("묶을 글이 없습니다"), "{}", r.text());
    assert_eq!(get(s.served, &format!("/write/{NOT_BOOK}/export?format=txt")).status, 404);
}

#[test]
fn the_screen_is_gone_when_the_module_is_off() {
    let (api, seen, _) = ms_api();
    let s = site(&api.url(), "[modules]\nenabled = [\"work\"]\n");
    for path in
        ["/write".to_owned(), format!("/write/{BOOK}"), format!("/write/{BOOK}/{SCENE}"), format!("/write/{BOOK}/export?format=txt")]
    {
        assert_eq!(get(s.served, &path).status, 404, "{path}");
    }
    let r = post(s.served, &format!("/write/{BOOK}/add"), "title=a&kind=scene&place=920&key=k");
    assert_eq!(r.status, 404, "{}", r.text());
    assert!(seen.lock().unwrap().iter().all(|(p, _)| !p.starts_with("/ms/")), "{:?}", seen.lock().unwrap());
    let html = get(s.served, "/now").text();
    assert!(!html.contains("data-module=\"manuscript\""), "{html}");
}

/// 휴지통(옛 화면 원고의 「휴지통으로」, 「복원」에서 옮김): 글 화면 아래 「휴지통으로」는 항목 화면과 같은 쓰기로 상태만 `cancelled` 로 바꾸고 차례로 돌아온다.
/// 차례 맨 아래 접힌 「휴지통」에 그 글이 모이고, 휴지통 글 화면 맨 위 「되살리기」가 `active` 로 돌린 뒤 그 글로 돌아온다. 지우기는 없다.
#[test]
fn trash_and_restore_come_back_to_the_book() {
    let (api, _, calls) = ms_api();
    let s = site(&api.url(), "");
    // 차례: 휴지통 글은 차례에서 빠지고 맨 아래 접힌 휴지통에만 있다(시트 아래, 자료집의 버린 시트는 없다)
    let html = own(&get(s.served, &format!("/write/{BOOK}")).text());
    let tail = &html[html.find("data-role=\"ms-trash\"").expect("휴지통 칸")..];
    assert!(tail.contains("<details class=\"grp\"") && !tail.contains(" open"), "접어 둔다 {tail}");
    assert!(tail.contains(&format!("href=\"/write/{BOOK}/{TRASHED}\"")) && tail.contains("버린 장면"), "{tail}");
    assert!(!attr_all(&html, "ms-line", "data-id").contains(&TRASHED.to_string()), "차례 줄에는 없다");
    assert_eq!(attr_all(&html, "ms-trash-line", "data-id"), [TRASHED.to_string()]);
    let v = get_json(s.served, &format!("/write/{BOOK}.json"));
    assert_eq!(
        v["page"]["trash"],
        serde_json::json!([{"id": TRASHED.to_string(), "title": "버린 장면", "href": format!("/write/{BOOK}/{TRASHED}"), "role": "scene"}])
    );
    let md = get(s.served, &format!("/write/{BOOK}.md")).text();
    assert!(md.contains(&format!("## 휴지통 (1)\n\n- [버린 장면](/write/{BOOK}/{TRASHED}.md)")), "{md}");
    // 휴지통이 빈 원고는 그 칸이 없다
    assert!(!own(&get(s.served, &format!("/write/{SERIAL}")).text()).contains("data-role=\"ms-trash\""));

    // 글 화면 아래 「휴지통으로」(읽은 판과 차례로 돌아갈 곳을 같이 보낸다)
    let v = get_json(s.served, &format!("/write/{BOOK}/{SCENE}.json"));
    assert_eq!(v["page"]["in_trash"], false);
    assert_eq!(v["page"]["trash"]["path"], format!("/items/{SCENE}/trash"));
    assert_eq!(v["page"]["trash"]["fields"], serde_json::json!({"v": "3", "back": format!("/write/{BOOK}")}));
    let html = own(&get(s.served, &format!("/write/{BOOK}/{SCENE}")).text());
    assert!(html.contains("data-action=\"item_trash\"") && !html.contains("data-role=\"ms-gone\""), "{html}");
    let r = post(s.served, &format!("/items/{SCENE}/trash"), &format!("v=3&back={}", enc(&format!("/write/{BOOK}"))));
    assert_eq!(location(&r), format!("/write/{BOOK}?did=trashed&item={SCENE}"));
    let put = sent(&calls, "PUT", "/item");
    assert_eq!((put.len(), &put[0]["id"], &put[0]["changes"]), (1, &serde_json::json!(SCENE), &serde_json::json!({"status": "cancelled"})));
    let html = own(&get(s.served, &format!("/write/{BOOK}?did=trashed&item={SCENE}")).text());
    assert!(html.contains("휴지통으로 보냈습니다. 차례 아래 휴지통에서 되살립니다."), "{html}");
    // 이미 휴지통이면 그 자리에서 거절을 알린다
    let r = post(s.served, &format!("/items/{SCENE}/trash"), &format!("v=4&back={}", enc(&format!("/write/{BOOK}"))));
    assert_eq!(location(&r), format!("/write/{BOOK}?say=in_trash"));
    assert!(get(s.served, &format!("/write/{BOOK}?say=in_trash")).text().contains("이미 휴지통에 있습니다."));

    // 휴지통 글 화면: 맨 위에 휴지통에 있음과 되살리기, 아래 「휴지통으로」와 앞뒤 넘기기는 없다
    let html = own(&get(s.served, &format!("/write/{BOOK}/{TRASHED}")).text());
    let gone = &html[html.find("data-role=\"ms-gone\"").expect("휴지통 알림")..];
    assert!(gone.contains("휴지통에 있음") && gone.contains("data-action=\"item_restore\""), "{gone}");
    assert!(!html.contains("data-action=\"item_trash\"") && !html.contains("data-role=\"ms-turn\""), "{html}");
    let v = get_json(s.served, &format!("/write/{BOOK}/{TRASHED}.json"));
    assert_eq!((v["page"]["in_trash"].as_bool(), v["page"]["trash"]["name"].as_str()), (Some(true), Some("item_restore")));
    assert_eq!(v["page"]["trash"]["fields"]["back"], format!("/write/{BOOK}/{TRASHED}"));
    let back = format!("/write/{BOOK}/{TRASHED}");
    let r = post(s.served, &format!("/items/{TRASHED}/restore"), &format!("v=3&back={}", enc(&back)));
    assert_eq!(location(&r), format!("{back}?did=restored&item={TRASHED}"));
    assert_eq!(sent(&calls, "PUT", "/item")[1]["changes"], serde_json::json!({"status": "active"}));
    assert!(get(s.served, &format!("{back}?did=restored&item={TRASHED}")).text().contains("되살렸습니다."));

    // 원고 밖 주소나 모양이 틀린 주소로는 돌아가지 않는다(지금으로)
    for bad in ["/write/abc", "/write/900/x", "/writex/900", "https://evil.example/write/900"] {
        let r = post(s.served, &format!("/items/{STORM}/trash"), &format!("v=3&back={}", enc(bad)));
        assert!(location(&r).starts_with("/now?"), "{bad} {}", location(&r));
    }
    // 이 맥 안 문(토큰 없음)과 봇은 단추가 없다
    let html = own(&request(s.local, "GET", &format!("/write/{BOOK}/{STORM}"), None, &[]).text());
    assert!(!html.contains("data-action=\"item_trash\""), "{html}");
}
