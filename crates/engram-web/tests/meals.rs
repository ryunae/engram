//! 식단 표(`/about/_meals`, 옛 화면 틀 표 `/types/items?type=식단` 과 첫 화면 식단 칸에서 옮김): 날마다 끼니 칸, 50일씩 더보기,
//! 식단에서 찾기, 적기 칸, 별자리 지도 칩. 사람은 serve 문의 사람 기기(phone), 봇은 토큰으로 보낸다. 식단 자료는 지어낸 것이다.

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

const PAGE: &str = "/about/_meals";

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

/// 식단 표 블록(.json 의 둘째 블록, 첫째는 별 머리).
fn table(port: u16, path: &str) -> Value {
    let r = get(port, path);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    let v = r.json();
    assert_eq!(v["blocks"][0]["role"], "star");
    v["blocks"][1].clone()
}

fn post(port: u16, body: &str) -> Resp {
    request(port, "POST", "/items", Some(body.as_bytes()), &served_form())
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

fn days(t: &Value) -> Vec<String> {
    t["days"].as_array().unwrap().iter().map(|d| d["day"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_table_shows_meals_by_day_and_pages_by_fifty() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let t = table(s.served, &format!("{PAGE}.json"));
    assert_eq!(t["role"], "meals");
    assert_eq!(t["slots"], json!(["아침", "점심", "저녁"]), "칸은 틀의 칸 차례");
    let d = days(&t);
    assert_eq!(d.len(), 50);
    assert_eq!((d[0].as_str(), d[49].as_str()), ("2026-12-27", "2026-11-08"), "새 날부터");
    let first = &t["days"][0];
    assert_eq!(
        (first["label"].as_str(), first["near"].as_str(), first["href"].as_str()),
        (Some("12월 27일 일"), Some("어제"), Some("/items/5000"))
    );
    assert_eq!(first["meals"], json!({"아침": "토스트", "점심": "김밥", "저녁": "카레"}));
    assert_eq!(t["days"][1]["meals"]["저녁"], "", "빈 칸은 빈 글");
    assert_eq!((t["more"].as_i64(), t["more_href"].as_str()), (Some(10), Some("/about/_meals?n=100")));
    assert!(calls.lock().unwrap().iter().any(|(_, p, _, _)| p == "/type/items?type=%EC%8B%9D%EB%8B%A8&limit=50"));
    // 더보기
    let t = table(s.served, &format!("{PAGE}.json?n=100"));
    assert_eq!(days(&t).len(), MEAL_DAYS);
    assert_eq!((t["more"].as_i64(), t["more_href"].as_str()), (Some(0), None));
    // 적기 칸: 사람 쓰기(write + kind=meal)
    assert_eq!((t["add"]["name"].as_str(), t["add"]["path"].as_str()), (Some("write"), Some("/items")));
    assert_eq!(t["add"]["fields"]["kind"], "meal");

    // HTML: 줄 전체가 링크인 표, 적기 칸, 찾기 칸, 별자리 탭
    let html = get(s.served, PAGE).text();
    assert_eq!(html.matches("data-role=\"table-row\"").count(), 50);
    assert!(html.contains(r#"<a class="tr" href="/items/5000" data-role="table-row">"#), "{html}");
    assert!(html.contains("data-role=\"meal-add\"") && html.contains("placeholder=\"점심 비빔밥\""));
    assert!(html.contains("data-role=\"find-bar\"") && html.contains("action=\"/about/_meals\""));
    assert!(html.contains("<a class=\"tab\" href=\"/about\" data-role=\"tab\" aria-current=\"page\""), "별자리 탭");
    assert!(html.contains(r#"<p class="more" data-role="more"><a class="b" href="/about/_meals?n=100">"#), "{html}");
    // 봇은 .md 로 표를 읽는다
    let bot = format!("Bearer {BOT_TOKEN}");
    let md = request(s.local, "GET", &format!("{PAGE}.md"), None, &[("Authorization", &bot)]).text();
    assert!(md.contains("| 날짜 | 아침 | 점심 | 저녁 |"), "{md}");
    assert!(md.contains("| [12월 27일 일 (어제)](/items/5000) | 토스트 | 김밥 | 카레 |"), "{md}");
    assert!(md.contains("- 식단 적기: `POST /items` kind=meal text=\"점심 비빔밥\""), "{md}");
}

#[test]
fn find_in_meals_filters_by_word() {
    let (api, _, _) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let t = table(s.served, &format!("{PAGE}.json?q={}", enc("떡국")));
    let d = days(&t);
    assert_eq!(d.len(), 15, "60일 가운데 저녁 떡국인 날");
    assert!(t["days"].as_array().unwrap().iter().all(|x| x["meals"]["저녁"] == "떡국"));
    assert_eq!(t["find"]["q"], "떡국");
    assert_eq!(t["more"], 0);
    let t = table(s.served, &format!("{PAGE}.json?q=zz"));
    assert_eq!((t["days"].as_array().unwrap().len(), t["empty"].as_str()), (0, Some("그 낱말이 든 식단이 없습니다")));
    assert_eq!(get(s.served, &format!("{PAGE}?q={}", "a".repeat(201))).status, 422);
}

#[test]
fn the_add_line_writes_a_meal_and_comes_back() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let r = post(s.served, &format!("text={}&kind=meal&key=meal0001", enc("점심 비빔밥")));
    assert_eq!(location(&r), "/about/_meals?did=ate&item=900");
    // 두 번 누름: 둘째는 첫째가 적은 것을 다시 읽어 「그 끼니에 이미 같은 것」으로 거절했다. 같은 양식이면 첫째의 답
    let r = post(s.served, &format!("text={}&kind=meal&key=meal0001", enc("점심 비빔밥")));
    assert_eq!(location(&r), "/about/_meals?did=ate&item=900");
    let daily: Vec<Value> =
        calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == "/daily").map(|(_, _, _, b)| b.clone()).collect();
    assert_eq!(daily.len(), 1);
    assert_eq!((daily[0]["day"].as_str(), daily[0]["set"].clone()), (Some("2026-12-28"), json!({"점심": "비빔밥"})));
    assert_eq!(daily[0]["text"], "식단 점심 비빔밥", "입력 칸과 같은 줄로 적는다");
    // 돌아온 표: 오늘 줄이 맨 위, 알림
    let html = get(s.served, "/about/_meals?did=ate&item=900").text();
    assert!(html.contains("data-code=\"ate\""), "{html}");
    let t = table(s.served, &format!("{PAGE}.json"));
    assert_eq!((t["days"][0]["day"].as_str(), t["days"][0]["near"].as_str()), (Some("2026-12-28"), Some("오늘")));
    assert_eq!(t["days"][0]["meals"]["점심"], "비빔밥");
    // 종류 낱말을 붙여 적어도 같다. 끼니가 없으면 거절
    let r = post(s.served, &format!("text={}&kind=meal&key=meal0002", enc("식단 저녁 카레")));
    assert_eq!(location(&r), "/about/_meals?did=ate&item=900");
    let r = post(s.served, &format!("text={}&kind=meal&key=meal0003", enc("비빔밥")));
    assert_eq!(location(&r), "/about/_meals?say=meal_needs_slot");
    let r = post(s.served, "text=&kind=meal&key=meal0004");
    assert_eq!(location(&r), "/about/_meals?say=empty_text");
    // 별자리 지도 칩에서 들어온다
    let v = get(s.served, "/about.json").json();
    let chips = v["blocks"][0]["chips"].as_array().unwrap();
    let meal = chips.iter().find(|c| c["code"] == "meals").expect("식단 칩");
    assert_eq!((meal["label"].as_str(), meal["href"].as_str()), (Some("식단"), Some("/about/_meals")));
}
