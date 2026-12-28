//! 잠금·오류·오프라인(화면 31) 시험: 거절 페이지의 갈래(lock, gate, missing, down, other)와 갈 곳, 다시 열기,
//! 세 형식. 브라우저에서 보이는 모양과 서버에 닿지 않을 때의 알림 줄은 browser.rs 가 본다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use engram_testkit::proc::free_port;
use serde_json::{Value, json};

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

fn get(port: u16, path: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "GET", path, None, headers)
}

fn json_of(port: u16, path: &str) -> Value {
    get(port, path, &[("Accept", "application/json")]).json()
}

/// 거절 칸의 (갈래, 갈 곳 [(go, href)]).
fn fail_of(v: &Value) -> (String, Vec<(String, String)>) {
    let f = &v["blocks"][0];
    assert_eq!(f["role"], "fail", "{v}");
    let go = f["go"].as_array().unwrap().iter().map(|g| (g["go"].as_str().unwrap().to_owned(), g["href"].as_str().unwrap().to_owned()));
    (f["kind"].as_str().unwrap().to_owned(), go.collect())
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

#[test]
fn missing_pages_point_to_now_find_and_the_old_screen() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    // 새 화면에 없는 주소는 옛 화면에 있을 수 있다(물음 칸까지 넘긴다)
    let r = get(s.local, "/people?view=week", &[]);
    assert_eq!(r.status, 404);
    let html = r.text();
    assert!(html.contains("data-role=\"fail\" data-kind=\"missing\" data-code=\"not_found\" role=\"status\""), "{html}");
    assert!(html.contains("<h1>찾는 것이 없습니다</h1>"), "{html}");
    assert!(html.contains("class=\"b p\" href=\"/now\" data-go=\"now\""), "첫째 갈 곳이 주 단추: {html}");
    assert!(!html.contains("http-equiv=\"refresh\""), "없는 화면은 다시 열지 않는다");
    let v = json_of(s.local, "/people.json?view=week");
    assert_eq!(v["error"], "not_found");
    assert_eq!(
        fail_of(&v),
        ("missing".into(), pairs(&[("now", "/now"), ("find", "/find"), ("old", "https://old.example:8769/people.json?view=week")]))
    );
    let md = get(s.local, "/people.md", &[]).text();
    assert!(md.contains("- [지금으로](/now)\n- [찾기](/find)\n- [옛 화면에서 열기](https://old.example:8769/people.md)\n"), "{md}");

    // 옛 화면 주소의 모양(기본 주소를 돌린 뒤 남은 북마크, 봇이 붙인 링크)은 같은 것을 보이는 새 화면 주소로 넘긴다
    for (old, new) in [
        ("/item/301", "/items/301"),
        ("/item/301.md", "/items/301.md"),
        ("/item/301/edit", "/items/301?edit=1"),
        ("/day/2026-11-03", "/events?m=2026-11&d=2026-11-03"),
        ("/search?q=%EC%97%AC%ED%96%89&k=note&more=1", "/find?q=%EC%97%AC%ED%96%89&k=note"),
        ("/search?k=project", "/find"),
        ("/notes?new=%EC%9E%A5%EB%B3%B4%EA%B8%B0", "/notes/new?title=%EC%9E%A5%EB%B3%B4%EA%B8%B0"),
        ("/review", "/about/_review"),
        ("/review?at=2026-12-21", "/about/_review?at=2026-12-21"),
        ("/review?at=bad", "/about/_review"),
        ("/inbox", "/tasks/inbox"),
        ("/retro", "/notes?who=all&tag=%ED%9A%8C%EA%B3%A0"),
    ] {
        let r = get(s.local, old, &[]);
        assert_eq!((r.status, r.header("Location")), (303, Some(new)), "{old}");
    }
    // 새 화면에 같은 것이 없는 옛 주소와 틀린 모양은 넘기지 않는다(옛 화면으로 잇는다)
    for old in ["/project/5", "/people", "/day/2026-13-01", "/item/12a"] {
        let r = get(s.local, old, &[("Accept", "application/json")]);
        assert_eq!(r.status, 404, "{old}");
        assert_eq!(fail_of(&r.json()).1.last().map(|g| g.0.as_str()), Some("old"), "{old}");
    }
    // 새 화면의 주소인데 없는 것(지운 항목, 틀린 번호)은 옛 화면으로 보내지 않는다
    for path in ["/items/999", "/items/abc", "/proposals/999", "/sets/999"] {
        let r = get(s.local, path, &[("Accept", "application/json")]);
        assert_eq!(r.status, 404, "{path}");
        assert_eq!(fail_of(&r.json()), ("missing".into(), pairs(&[("now", "/now"), ("find", "/find")])), "{path}");
    }
}

#[test]
fn api_down_pages_retry_by_themselves() {
    let s = site(&format!("http://127.0.0.1:{}", free_port()), "");
    for path in ["/now", "/items/301?edit=1", "/bots"] {
        let r = get(s.local, path, &[]);
        assert_eq!(r.status, 503, "{path}");
        assert_eq!(r.header("Retry-After"), Some("15"), "{path}");
        let html = r.text();
        assert!(html.contains("data-role=\"fail\" data-kind=\"down\" data-code=\"api_down\" role=\"alert\""), "{html}");
        assert!(html.contains("<meta http-equiv=\"refresh\" content=\"15\">"), "스크립트 없이도 다시 연다: {html}");
        assert!(html.contains(&format!("class=\"b p\" href=\"{}\" data-go=\"retry\"", path.replace('&', "&amp;"))), "{html}");
        assert!(html.contains("15초마다 다시 열어 봅니다."));
    }
    let v = json_of(s.local, "/now.json");
    assert_eq!((v["error"].as_str(), v["blocks"][0]["retry_after"].as_i64()), (Some("api_down"), Some(15)));
    assert_eq!(fail_of(&v), ("down".into(), pairs(&[("retry", "/now.json"), ("now", "/now")])));
    // 쓰기가 닿지 않으면 다시 보내지 않는다(같은 주소를 다시 열면 POST 가 아니다)
    let r = request(s.served, "POST", "/items", Some(b"text=x&key=abcdef12"), &served_form());
    assert_eq!(r.status, 303, "사람의 쓰기는 지금 선으로 돌려보내 알린다");
    assert_eq!(r.header("Location"), Some("/now?say=api_down"));
}

#[test]
fn locked_and_refused_doors_say_where_to_go() {
    let (api, _) = fake_api(200);
    // 사람 기기 목록 밖의 기기: 승인받기가 첫째(승인이 켜져 있다), 옛 화면, 지금으로
    let other = site_as(&api.url(), "", "botbox");
    let r = request(other.served, "POST", "/items", Some(b"text=x&key=abcdef12"), &served_form());
    assert_eq!(r.status, 403);
    let html = r.text();
    assert!(html.contains("data-role=\"fail\" data-kind=\"lock\" data-code=\"device_read_only\" role=\"status\""), "{html}");
    assert!(html.contains("<h1>이 기기에서는 보기만 됩니다</h1>"));
    let go: Vec<&str> = html.split("data-go=\"").skip(1).map(|x| &x[..x.find('"').unwrap()]).collect();
    assert_eq!(go, ["seat", "old", "now"], "{html}");
    assert!(html.contains("class=\"b p\" href=\"/pair\" data-go=\"seat\""));
    // 같은 거절을 봇 형식으로
    let mut h: Vec<(&str, &str)> = served_form().into_iter().filter(|(k, _)| *k != "Accept").collect();
    h.push(("Accept", "application/json"));
    let v = request(other.served, "POST", "/items", Some(b"text=x&key=abcdef12"), &h).json();
    assert_eq!(fail_of(&v).0, "lock");

    // 문 앞 검사(다른 주소 이름): 이 화면 안 어디로 가도 같아 갈 곳이 없다
    let s = site(&api.url(), "");
    let r = get(s.local, "/now", &[("Host", "evil.example"), ("Accept", "application/json")]);
    assert_eq!(r.status, 403);
    assert_eq!(fail_of(&r.json()), ("gate".into(), vec![]));
    // 봇이 사람만 동작을 부르면 gate
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(
        s.local,
        "POST",
        "/proposals/503/accept",
        Some(b"{}"),
        &[("Authorization", bot.as_str()), ("Content-Type", "application/json"), ("Accept", "application/json")],
    );
    assert_eq!((r.status, r.json()["blocks"][0]["kind"].clone()), (403, json!("gate")));
}

#[test]
fn kept_text_survives_when_the_api_is_down() {
    // 진짜 API 를 끄고 확인: 노트 고치기, 원고 저장, 회계 내역 추가가 503 거절 페이지만 주어 친 글이 사라졌다
    // (홈 화면 앱에는 뒤로 가기도 없다). 양식을 다시 그리지 못하면 거절 페이지에 친 글과 다시 저장 양식을 둔다
    let s = site(&format!("http://127.0.0.1:{}", free_port()), "");
    let body = "# 아침 생각\r\n\r\n끊긴 동안 <친> 글 & 둘째 줄";
    let r = request(
        s.served,
        "POST",
        "/items/301",
        Some(format!("v=4&title={}&body={}&tags={}", enc("아침 생각"), enc(body), enc("생각")).as_bytes()),
        &served_form(),
    );
    assert_eq!(r.status, 503);
    let html = r.text();
    assert!(html.contains("data-code=\"api_down\""), "{html}");
    assert!(html.contains("<form class=\"edit\" method=\"post\" action=\"/items/301\" data-role=\"kept\">"), "{html}");
    assert!(html.contains("<input type=\"hidden\" name=\"v\" value=\"4\">"), "{html}");
    assert!(html.contains("name=\"body\" rows=\"10\"># 아침 생각\n\n끊긴 동안 &lt;친&gt; 글 &amp; 둘째 줄</textarea>"), "{html}");
    assert!(html.contains("name=\"title\" value=\"아침 생각\""), "{html}");
    assert!(!html.contains("http-equiv=\"refresh\""), "쓰기 거절 페이지는 저절로 다시 열지 않는다(친 글이 사라진다)");
    // 원고 저장
    let r = request(
        s.served,
        "POST",
        "/write/5208/5210",
        Some(format!("v=3&title={}&synopsis=&body={}", enc("장면"), enc("원고 본문 한 줄")).as_bytes()),
        &served_form(),
    );
    assert_eq!(r.status, 503);
    let html = r.text();
    assert!(html.contains("action=\"/write/5208/5210\" data-role=\"kept\""), "{html}");
    assert!(html.contains(">원고 본문 한 줄</textarea>"), "{html}");
    // 회계 내역 추가: 고른 칸은 숨은 칸, 친 칸은 보이게
    let r = request(
        s.served,
        "POST",
        "/ledger/txns/add",
        Some(
            format!("key=keptledger01&amount=5000&date=2026-12-13&account=AST.BANK.MAIN&category=EXP.FOOD&memo={}", enc("점심")).as_bytes(),
        ),
        &served_form(),
    );
    assert_eq!(r.status, 503);
    let html = r.text();
    assert!(html.contains("action=\"/ledger/txns/add\" data-role=\"kept\""), "{html}");
    assert!(html.contains("<input type=\"hidden\" name=\"category\" value=\"EXP.FOOD\">"), "{html}");
    assert!(html.contains("name=\"memo\" value=\"점심\""), "{html}");
}

#[test]
fn kept_text_survives_on_the_new_write_screens() {
    // 옛 화면에서 옮긴 쓰기(계정, 틀, 루틴, 스냅샷, 시트)도 API 가 꺼지면 친 글을 「다시 저장」 양식으로 남긴다
    let s = site(&format!("http://127.0.0.1:{}", free_port()), "");
    let cases = [
        (
            "/ledger/accounts/add",
            format!("key=keptaccount01&name={}&type=expense&institution={}", enc("새 계정"), enc("예시 은행")),
            "name=\"name\" value=\"새 계정\"",
        ),
        ("/types", format!("key=kepttype0001&name={}", enc("여행")), "name=\"name\" value=\"여행\""),
        ("/types/set/body", format!("type={}&body={}", enc("회의"), enc("## 안건\r\n- 하나")), ">## 안건\n- 하나</textarea>"),
        ("/routines/add", format!("v=4&name={}&days=1&days=3", enc("스트레칭")), "name=\"name\" value=\"스트레칭\""),
        ("/write/5208/5210/snapshots", format!("key=keptsnap0001&label={}", enc("고치기 전")), "name=\"label\" value=\"고치기 전\""),
        ("/write/5208/sheets/add", format!("key=keptsheet001&role=character&title={}", enc("새 인물")), "name=\"title\" value=\"새 인물\""),
    ];
    for (path, body, shown) in cases {
        let r = request(s.served, "POST", path, Some(body.as_bytes()), &served_form());
        assert_eq!(r.status, 503, "{path}");
        let html = r.text();
        assert!(html.contains(&format!("action=\"{path}\" data-role=\"kept\"")), "{path} {html}");
        assert!(html.contains(shown), "{path} {html}");
    }
    // 고른 요일은 숨은 칸으로 함께 간다
    let r = request(s.served, "POST", "/routines/add", Some(b"v=4&name=x&days=1&days=3"), &served_form());
    assert!(r.text().contains("<input type=\"hidden\" name=\"days\" value=\"3\">"), "{}", r.text());
}
