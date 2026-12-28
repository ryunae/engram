//! 기억 화면(`/about/_memory`, 옛 화면 `/memory` 에서 옮김): 제안과 확인한 기억, 거르기, 한꺼번에 받아들이기(짐작과 지시처럼 보이는
//! 것은 하나씩), 대체하며 받아들이기, 휴지통과 되살리기, 봇에게 줄 글, 봇마다 읽은 때. 사람은 serve 문의 사람 기기(phone),
//! 봇은 토큰으로 보낸다. 기억 자료는 지어낸 것이다.

mod common;

use common::memory::*;
use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::Value;

const PAGE: &str = "/about/_memory";

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn get_json(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    r.json()["blocks"][1].clone()
}

fn post(port: u16, path: &str, body: &str) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), &served_form())
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

/// 양식 값 하나를 퍼센트로(글자·숫자 말고 모두).
fn enc(v: &str) -> String {
    v.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn ids(v: &Value, k: &str) -> Vec<String> {
    v[k].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap().to_owned()).collect()
}

fn sent(calls: &Calls) -> Vec<(String, String, Value)> {
    calls.lock().unwrap().iter().map(|(m, p, _, b)| (m.clone(), p.clone(), b.clone())).collect()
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

#[test]
fn the_owner_sees_proposals_memories_the_bot_text_and_reads() {
    let (api, seen, _) = memory_api();
    let s = site(&api.url(), "");
    let r = get(s.served, PAGE);
    assert_eq!(r.status, 200, "{}", r.text());
    let html = r.text();
    // 제안은 카드, 확인한 기억은 펼치는 줄. 제안은 새것부터
    assert_eq!(attr_all(&html, "mem-card", "data-id"), [REPLACES, LIKE, GUESSED, ORDERLIKE].map(|i| i.to_string()));
    assert_eq!(attr_all(&html, "fold-row", "data-id"), [PINNED, HIDDEN, OLD].map(|i| i.to_string()));
    // 별자리 머리: 이름, 별자리로 가는 길, 확인 칩(모두, 제안, 확인함)
    assert!(html.contains("<h1>기억</h1>") && html.contains("href=\"/about\""), "{html}");
    assert_eq!(attr_all(&html, "chip", "data-code"), ["all", "proposal", "confirmed"]);
    // 긴 본문은 앞만 보이고 펼친다
    assert!(html.contains("전문 펼치기") && html.contains("details class=\"mbody\""), "{html}");
    // 짐작한 것과 지시처럼 보이는 것은 배지가 있고 「모두 고르기」가 고르지 않는다
    assert_eq!(html.matches("data-state=\"warn\">짐작<").count(), 1);
    assert_eq!(html.matches("data-state=\"warn\">지시처럼 보임<").count(), 1);
    assert!(html.contains("2개 모두 고르기") && html.contains("짐작이나 지시처럼 보이는 2개는 하나씩 골라 주세요"), "{html}");
    // 고르기 칸은 한꺼번에 받아들이는 양식에 딸렸다(양식을 겹치지 않는다)
    assert!(html.contains("<form class=\"mbulk\" id=\"mem-pick\" method=\"post\" action=\"/memory/confirm\""), "{html}");
    assert_eq!(html.matches("form=\"mem-pick\" name=\"m\"").count(), 4);
    assert!(html.contains(&format!("value=\"{LIKE}-3\"")));
    // 비슷한 확인한 기억이 있으면 그것을 대체하며 받아들인다. 이미 대체 연결이 있는 제안에는 없다
    assert!(html.contains(&format!("action=\"/memory/{LIKE}/replace\"")), "{html}");
    assert!(!html.contains(&format!("action=\"/memory/{REPLACES}/replace\"")));
    // 맨 아래: 봇에게 줄 글(화면이 부른 토큰의 이름표 줄은 뺌)과 복사, 봇마다 읽은 때
    assert!(html.contains("id=\"mem-brief-text\"") && html.contains("답은 짧게 #811"), "{html}");
    assert!(!html.contains("- 이름표"), "{html}");
    assert!(html.contains("data-copy=\"mem-brief-text\" data-done=\"복사했습니다\""));
    assert_eq!(attr_all(&html, "mem-read", "data-actor"), ["helper", "otherbot", "oldbot"]);
    assert!(html.contains("7일 넘게 안 읽은 봇 1") && html.contains(">토큰 없음<") && html.contains(">7일 넘게 안 읽음<"), "{html}");
    assert!(html.contains("마지막 07:30") && html.contains("정리 봇"), "{html}");
    // 주인 토큰으로 읽는다. 시작 안내는 밖에서 읽은 것으로(봇 읽은 수에 안 셈)
    let paths: Vec<String> = seen.lock().unwrap().iter().map(|(p, _)| p.clone()).collect();
    assert!(paths.contains(&"/memories?limit=500".to_owned()) && paths.contains(&"/brief?outside=1".to_owned()), "{paths:?}");
    assert!(seen.lock().unwrap().iter().all(|(_, a)| a.as_deref() == Some(&format!("Bearer {OWNER_TOKEN}")[..])));

    let v = get_json(s.served, &format!("{PAGE}.json"));
    assert_eq!(v["role"], "memory");
    assert_eq!((v["total"].as_i64(), v["more"].as_i64()), (Some(7), Some(0)));
    assert_eq!(ids(&v, "proposals"), [REPLACES, LIKE, GUESSED, ORDERLIKE].map(|i| i.to_string()));
    assert_eq!((v["bulk"]["all"].as_i64(), v["bulk"]["solo"].as_i64()), (Some(2), Some(2)));
    assert_eq!(v["bulk"]["act"]["path"], "/memory/confirm");
    let like = &v["proposals"][1];
    assert_eq!((like["kind"].as_str(), like["by_name"].as_str(), like["areas"][0].as_str()), (Some("선호"), Some("정리 봇"), Some("집")));
    assert_eq!(like["like"][0]["replace"]["path"], format!("/memory/{LIKE}/replace"));
    assert_eq!(like["like"][0]["replace"]["fields"]["to"], PINNED.to_string());
    assert_eq!(v["proposals"][2]["solo"][0], "짐작");
    let hidden = &v["confirmed"][1];
    assert_eq!((hidden["hidden"].as_bool(), hidden["project"].as_str()), (Some(true), Some("가게 앱")));
    assert_eq!(v["confirmed"][0]["pinned"], true);
    assert_eq!(v["confirmed"][2]["superseded_by"][0]["id"], REPLACES.to_string());
    let areas: Vec<&str> = v["filters"][1]["options"].as_array().unwrap().iter().map(|o| o.as_str().unwrap()).collect();
    assert_eq!(areas, ["가게", "집"]);
    assert_eq!(v["reads"].as_array().unwrap().len(), 3);
    assert!(v["brief"].as_str().unwrap().contains("## 확인된 기억"));
    let md = get(s.served, &format!("{PAGE}.md")).text();
    assert!(md.contains("## 제안 4") && md.contains("## 확인한 기억 3") && md.contains("**짐작**"), "{md}");
}

#[test]
fn looks_narrow_the_lists_and_pick_all_skips_the_doubtful() {
    let (api, _, _) = memory_api();
    let s = site(&api.url(), "");
    let v = get_json(s.served, &format!("{PAGE}.json?state=proposal"));
    assert_eq!((v["proposals"].as_array().unwrap().len(), v["confirmed"].as_array().unwrap().len()), (4, 0));
    assert!(!get(s.served, &format!("{PAGE}?state=proposal")).text().contains("data-section=\"mem-confirmed\""));
    let v = get_json(s.served, &format!("{PAGE}.json?state=confirmed"));
    assert_eq!((v["proposals"].as_array().unwrap().len(), v["bulk"].is_null()), (0, true));
    let v = get_json(s.served, &format!("{PAGE}.json?kind={}", enc("결정")));
    assert_eq!((ids(&v, "proposals"), ids(&v, "confirmed")), (vec![REPLACES.to_string()], vec![OLD.to_string()]));
    let v = get_json(s.served, &format!("{PAGE}.json?area={}&by=helper", enc("집")));
    assert_eq!((ids(&v, "proposals"), ids(&v, "confirmed")), (vec![LIKE.to_string(), GUESSED.to_string()], vec![]));
    // 모르는 값은 거르지 않는다
    let v = get_json(s.served, &format!("{PAGE}.json?state=nope&kind=x"));
    assert_eq!((v["look"]["query"].as_str(), v["proposals"].as_array().unwrap().len()), (Some(""), 4));
    // 거르면 거르기 칸이 열려 있고 풀기 링크가 있다
    let html = get(s.served, &format!("{PAGE}?area={}", enc("집"))).text();
    assert!(html.contains("<details class=\"mlook\" data-role=\"mem-look\" open"), "{html}");
    assert!(html.contains("href=\"/about/_memory\"><svg"), "{html}");
    // 모두 고르기: 배지 없는 제안만 미리 고른다. 고르기 풀기가 생긴다
    let html = get(s.served, &format!("{PAGE}?pick=1")).text();
    let checked: Vec<&str> =
        html.split("form=\"mem-pick\" name=\"m\" value=\"").skip(1).filter(|p| p[..p.find('>').unwrap()].contains("checked")).collect();
    assert_eq!(checked.iter().map(|p| &p[..p.find('"').unwrap()]).collect::<Vec<_>>(), [format!("{REPLACES}-3"), format!("{LIKE}-3")]);
    assert!(html.contains(">고르기 풀기<") && !html.contains("모두 고르기"), "{html}");
}

#[test]
fn accepting_takes_the_check_tag_off_and_comes_back_to_the_same_look() {
    let (api, _, calls) = memory_api();
    let s = site(&api.url(), "");
    let r = post(s.served, "/memory/confirm", &format!("m={LIKE}-3&look={}", enc("state=proposal")));
    assert_eq!(location(&r), "/about/_memory?state=proposal&did=memory_confirmed&n=1");
    let got = sent(&calls);
    assert_eq!((got[0].0.as_str(), got[0].1.as_str()), ("PUT", "/item"));
    let b = &got[0].2;
    assert_eq!((b["id"].as_i64(), b["expected_version"].as_i64()), (Some(LIKE), Some(3)));
    assert_eq!(b["changes"]["tags"], serde_json::json!(["지식"]));
    assert_eq!((b["said_by"].as_str(), b["actor"].as_str()), (Some("user"), Some("user")));
    let html = get(s.served, "/about/_memory?state=proposal&did=memory_confirmed&n=1").text();
    assert!(html.contains("받아들였습니다."), "{html}");
    let v = get_json(s.served, &format!("{PAGE}.json"));
    assert!(ids(&v, "confirmed").contains(&LIKE.to_string()));

    // 여럿: 그사이 바뀐 것(판이 다름)은 건너뛰고 센다
    let r = post(s.served, "/memory/confirm", &format!("m={GUESSED}-3&m={REPLACES}-3&m={ORDERLIKE}-9"));
    assert_eq!(location(&r), "/about/_memory?did=memory_confirmed&n=2&skip=1");
    assert!(get(s.served, "/about/_memory?did=memory_confirmed&n=2&skip=1").text().contains("2개 받아들였습니다. 1개는 그사이 바뀌어"));
    // 하나만 골랐는데 받아들일 수 없으면 까닭을 알린다
    for (m, say) in [
        (format!("m={PINNED}-3"), "memory_not_proposal"),
        (format!("m={NOT_MEMORY}-1"), "memory_not_proposal"),
        (format!("m={ORDERLIKE}-9"), "version_conflict"),
        ("m=abc".to_owned(), "bad_form"),
        (String::new(), "memory_none"),
    ] {
        assert_eq!(location(&post(s.served, "/memory/confirm", &m)), format!("/about/_memory?say={say}"), "{m}");
    }
    let html = get(s.served, "/about/_memory?say=memory_not_proposal").text();
    assert!(html.contains("이미 받아들였거나 기억 제안이 아닙니다."), "{html}");

    // 동작 JSON
    let mut h = served_form();
    h.retain(|(k, _)| *k != "Accept");
    h.push(("Accept", "application/json"));
    let r = request(s.served, "POST", "/memory/confirm", Some(format!("m={ORDERLIKE}-3").as_bytes()), &h);
    assert_eq!(r.status, 200, "{}", r.text());
    let j = r.json();
    assert_eq!((j["did"].as_str(), j["ids"][0].as_i64(), j["skip"].as_i64()), (Some("memory_confirmed"), Some(ORDERLIKE), Some(0)));
}

#[test]
fn replacing_links_the_old_memory_then_accepts() {
    let (api, _, calls) = memory_api();
    let s = site(&api.url(), "");
    let r = post(s.served, &format!("/memory/{LIKE}/replace"), &format!("v=3&to={PINNED}&look={}", enc("kind=선호")));
    assert_eq!(location(&r), format!("/about/_memory?kind={}&did=memory_replaced&n=1", engram_core::py::quote_plus("선호")));
    let got = sent(&calls);
    assert_eq!((got[0].0.as_str(), got[0].1.as_str()), ("POST", "/link"));
    assert_eq!(
        (got[0].2["from"].as_i64(), got[0].2["to"].as_i64(), got[0].2["kind"].as_str()),
        (Some(LIKE), Some(PINNED), Some("supersedes"))
    );
    assert_eq!((got[1].0.as_str(), got[1].2["id"].as_i64()), ("PUT", Some(LIKE)));
    let v = get_json(s.served, &format!("{PAGE}.json"));
    let pinned = v["confirmed"].as_array().unwrap().iter().find(|c| c["id"].as_str() == Some(PINNED.to_string().as_str())).unwrap().clone();
    assert_eq!(pinned["superseded_by"][0]["id"], LIKE.to_string());
    for (body, say) in [
        (format!("v=3&to={GUESSED}"), "memory_not_confirmed"),
        (format!("v=3&to={ORDERLIKE}"), "memory_self"),
        ("v=3&to=x".to_owned(), "bad_form"),
    ] {
        assert_eq!(location(&post(s.served, &format!("/memory/{ORDERLIKE}/replace"), &body)).split("say=").nth(1), Some(say), "{body}");
    }
    assert_eq!(sent(&calls).len(), 2, "거절한 것은 API 에 쓰지 않는다");
}

#[test]
fn trash_from_the_memory_screen_offers_restore() {
    let (api, _, calls) = memory_api();
    let s = site(&api.url(), "");
    let back = format!("/about/_memory?kind={}", enc("결정"));
    let r = post(s.served, &format!("/items/{OLD}/trash"), &format!("v=3&back={}", enc(&back)));
    let to = location(&r).to_owned();
    assert!(to.starts_with(&format!("/about/_memory?kind={}&did=trashed&item={OLD}", engram_core::py::quote_plus("결정"))), "{to}");
    assert_eq!(sent(&calls)[0].2["changes"]["status"], "cancelled");
    let html = get(s.served, &to).text();
    assert!(html.contains(&format!("action=\"/items/{OLD}/restore\"")), "{html}");
    assert!(!ids(&get_json(s.served, &format!("{PAGE}.json")), "confirmed").contains(&OLD.to_string()));
    // 엉뚱한 돌아갈 곳은 받지 않는다
    let r = post(s.served, &format!("/items/{HIDDEN}/trash"), "v=3&back=https%3A%2F%2Fevil.example%2F");
    assert!(!location(&r).contains("evil"), "{}", location(&r));
}

#[test]
fn bots_read_but_only_people_accept() {
    let (api, seen, calls) = memory_api();
    let s = site(&api.url(), "");
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", &format!("{PAGE}.json"), None, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!(r.status, 200, "{}", r.text());
    let v = &r.json()["blocks"][1];
    assert_eq!(v["proposals"].as_array().unwrap().len(), 4);
    assert!(v["bulk"].is_null() && v["proposals"][0]["acts"].as_array().unwrap().is_empty());
    assert!(v["proposals"][1]["like"][0]["replace"].is_null());
    // 봇은 제 토큰으로 읽는다(화면이 주인 토큰을 빌려주지 않는다)
    assert!(seen.lock().unwrap().iter().filter(|(p, _)| p.starts_with("/memories")).all(|(_, a)| a.as_deref() == Some(&bot[..])));
    for path in ["/memory/confirm".to_owned(), format!("/memory/{LIKE}/replace")] {
        let r = request(
            s.local,
            "POST",
            &path,
            Some(format!("m={LIKE}-3&v=3&to={PINNED}").as_bytes()),
            &[("Authorization", &bot), ("Accept", "application/json"), ("Content-Type", "application/x-www-form-urlencoded")],
        );
        assert_eq!((r.status, r.json()["error"].as_str()), (403, Some("human_only")), "{path} {}", r.text());
    }
    assert!(calls.lock().unwrap().is_empty());
    // 이 맥 안 문: 보기만(받아들이기, 고르기, 휴지통 단추 없음). 봇에게 줄 글과 복사는 있다
    let html = request(s.local, "GET", PAGE, None, &[]).text();
    assert!(html.contains("data-role=\"memory\"") && html.contains("data-copy=\"mem-brief-text\""), "{html}");
    for no in ["data-action=\"memory_", "form=\"mem-pick\"", "data-action=\"item_trash\"", "?edit=1"] {
        assert!(!html.contains(no), "{no}");
    }
}

#[test]
fn the_old_address_moves_here() {
    let (api, _, _) = memory_api();
    let s = site(&api.url(), "");
    for (from, to) in [
        ("/memory", "/about/_memory"),
        ("/memory?state=proposal", "/about/_memory?state=proposal"),
        ("/memory.json", "/about/_memory.json"),
        ("/memory.md?kind=x", "/about/_memory.md?kind=x"),
    ] {
        let r = get(s.served, from);
        assert_eq!((r.status, r.header("Location")), (303, Some(to)), "{from}");
    }
    // 옛 화면 목록에서 빠졌다
    assert!(!get(s.served, "/old").text().contains("href=\"https://old.example:8769/memory\""));
}
