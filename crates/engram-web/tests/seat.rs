//! 맥미니 화면 승인 시험. 이 맥 안 문(보기만)이 요청하고, 사람 기기(serve 문의 phone)가 숫자를 넣어 승인하고,
//! 요청한 화면이 30일 자리 쿠키를 받아 사람으로 쓴다. 봇과 승인받은 자리는 승인하지 못한다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};

fn local_form(port: u16, cookie: Option<&str>) -> Vec<(&'static str, String)> {
    let mut h = vec![
        ("Origin", format!("http://127.0.0.1:{port}")),
        ("Content-Type", "application/x-www-form-urlencoded".to_owned()),
        ("Accept", "text/html".to_owned()),
    ];
    if let Some(c) = cookie {
        h.push(("Cookie", c.to_owned()));
    }
    h
}

fn send(port: u16, method: &str, path: &str, body: &str, headers: &[(&'static str, String)]) -> Resp {
    let h: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
    request(port, method, path, if body.is_empty() { None } else { Some(body.as_bytes()) }, &h)
}

/// `Set-Cookie` 의 `이름=값` 부분.
fn set_cookie(r: &Resp) -> String {
    r.header("Set-Cookie").unwrap().split(';').next().unwrap().to_owned()
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

#[test]
fn mac_mini_screen_gets_a_seat_from_a_human_device() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let port = s.local;

    // 보기만 띠에 승인 받기 링크
    let html = request(port, "GET", "/now", None, &[]).text();
    assert!(html.contains("data-read-only=\"local_read_only\"") && html.contains("href=\"/pair\""), "{html}");
    let v = request(port, "GET", "/pair.json", None, &[]).json();
    assert_eq!(v["blocks"][0]["state"], "start");

    // 요청: 5분 쿠키, 다른 출처는 막는다
    let r = send(port, "POST", "/pair", "", &[("Origin", "https://evil.example".to_owned())]);
    assert_eq!(r.status, 403);
    let r = send(port, "POST", "/pair", "", &local_form(port, None));
    assert_eq!(location(&r), "/pair");
    let set = r.header("Set-Cookie").unwrap().to_owned();
    assert!(set.contains("Max-Age=300; HttpOnly; SameSite=Strict") && !set.contains("Secure"), "{set}");
    let pair = set_cookie(&r);
    let v = request(port, "GET", "/pair.json", None, &[("Cookie", &pair)]).json();
    assert_eq!(v["blocks"][0]["state"], "waiting");
    let code = v["blocks"][0]["code"].as_str().unwrap().to_owned();
    assert_eq!(code.len(), 6);
    let html = request(port, "GET", "/pair", None, &[("Cookie", &pair)]).text();
    assert!(html.contains(&format!("{} {}", &code[..3], &code[3..])), "숫자는 셋씩 띄어 보인다");

    // 승인 전 확인은 기다림
    let r = send(port, "POST", "/pair/finish", "", &local_form(port, Some(&pair)));
    assert_eq!(location(&r), "/pair?say=pair_waiting");

    // 봇과 이 맥 안 문은 승인하지 못한다
    let bot = format!("Bearer {BOT_TOKEN}");
    let body = format!("code={code}");
    let r = request(port, "POST", "/pair/approve", Some(body.as_bytes()), &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")));
    let r = request(port, "POST", "/pair", None, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("bot_no_seat")));
    let r = send(port, "POST", "/pair/approve", &body, &local_form(port, None));
    assert_eq!(r.status, 403);

    // 사람 기기: 지금 화면 아래 칸에 숫자 넣는 칸, 틀린 숫자는 거절, 맞는 숫자(띄어 써도)는 승인
    let html = request(s.served, "GET", "/now", None, &served_headers()).text();
    assert!(html.contains("data-role=\"seat\" data-state=\"approve\""), "{html}");
    let v = request(s.served, "GET", "/pair.json", None, &served_headers()).json();
    assert_eq!((v["blocks"][0]["state"].as_str(), v["blocks"][0]["waiting"].as_i64()), (Some("approve"), Some(1)));
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let r = request(s.served, "POST", "/pair/approve", Some(format!("code={wrong}").as_bytes()), &served_form());
    assert_eq!(location(&r), "/now?say=pair_unknown");
    let spaced = format!("code={}+{}", &code[..3], &code[3..]);
    let r = request(s.served, "POST", "/pair/approve", Some(spaced.as_bytes()), &served_form());
    assert_eq!(location(&r), "/now?did=paired");

    // 요청한 화면: 승인 확인으로 30일 자리 쿠키
    let r = send(port, "POST", "/pair/finish", "", &local_form(port, Some(&pair)));
    assert_eq!(location(&r), "/now?did=seated");
    let set = r.header("Set-Cookie").unwrap().to_owned();
    assert!(set.starts_with("engram_seat=s1.") && set.contains("Max-Age=2592000; HttpOnly; SameSite=Strict"), "{set}");
    let seat = set_cookie(&r);
    // 같은 요청으로 다시 받지 못한다
    let r = send(port, "POST", "/pair/finish", "", &local_form(port, Some(&pair)));
    assert_eq!(location(&r), "/pair");

    // 자리 쿠키가 있으면 사람: 입력 칸이 열리고 주인 토큰으로 쓴다
    let v = request(port, "GET", "/now.json", None, &[("Cookie", &seat)]).json();
    assert_eq!((v["you"]["as"].as_str(), v["you"]["can_write"].as_bool()), (Some("human"), Some(true)));
    let r = send(port, "POST", "/items", "text=seat+task&key=seat0001", &local_form(port, Some(&seat)));
    assert_eq!(location(&r), "/now?did=added&item=900");
    let last = calls.lock().unwrap().last().cloned().unwrap();
    assert_eq!(last.2.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    // 쓰기는 여전히 같은 출처만
    let r = send(port, "POST", "/items", "text=x&key=seat0002", &[("Cookie", seat.clone()), ("Origin", "https://evil.example".to_owned())]);
    assert_eq!(r.status, 403);
    // 승인받은 자리는 다른 기기를 승인하지 못하고, 다시 요청하지도 않는다
    let r = send(port, "POST", "/pair/approve", "code=123456", &local_form(port, Some(&seat)));
    assert_eq!(r.status, 403);
    let r = send(port, "POST", "/pair", "", &local_form(port, Some(&seat)));
    assert_eq!(r.status, 403);
    // 고친 쿠키는 보기만(끝 글자를 다른 글자로. 원래 끝이 0 이면 1)
    let swap = if seat.ends_with('0') { '1' } else { '0' };
    let forged = format!("{}{swap}", &seat[..seat.len() - 1]);
    let v = request(port, "GET", "/now.json", None, &[("Cookie", &forged)]).json();
    assert_eq!(v["you"]["as"], "local");
}
