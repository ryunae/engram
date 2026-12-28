//! 일정 화면(`/events`): 달·주·사흘 보기, 고른 날, 날짜 목록, 고른 날에 일정 넣기, 목록의 할 일 끝내기 뒤 돌아오기.
//! 가짜 API 의 `/period` 는 진짜 API 와 같은 모양이다(시각은 `HH:MM:SS`, 여러 날·되풀이 일정은 날마다 한 줄).

mod common;

use common::*;
use engram_testkit::http::{Resp, request};
use serde_json::{Value, json};

fn post(port: u16, path: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
    request(port, "POST", path, Some(body.as_bytes()), headers)
}

fn get(port: u16, path: &str) -> Resp {
    request(port, "GET", path, None, &served_headers())
}

fn sent(calls: &Calls, method: &str, path: &str) -> Vec<(Option<String>, Value)> {
    calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == method && p.split('?').next() == Some(path))
        .map(|(_, _, a, b)| (a.clone(), b.clone()))
        .collect()
}

fn enc(s: &str) -> String {
    engram_core::py::quote_plus(s)
}

fn location(r: &Resp) -> &str {
    assert_eq!(r.status, 303, "{}", r.text());
    r.header("Location").unwrap()
}

fn cal(port: u16, path: &str) -> Value {
    let mut h = served_headers();
    h.push(("Accept", "application/json"));
    let r = request(port, "GET", path, None, &h);
    assert_eq!(r.status, 200, "{path} {}", r.text());
    let v = r.json();
    assert_eq!(v["blocks"].as_array().unwrap().len(), 1, "{v}");
    v["blocks"][0].clone()
}

fn ids(rows: &Value) -> Vec<&str> {
    rows.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap()).collect()
}

fn day<'a>(v: &'a Value, d: &str) -> &'a Value {
    v["days"].as_array().unwrap().iter().find(|x| x["day"] == d).unwrap_or_else(|| panic!("{d} 없음: {v}"))
}

#[test]
fn month_is_the_first_look() {
    let (api, seen) = fake_api(200);
    let s = site(&api.url(), "");
    let html = get(s.served, "/events");
    let md = get(s.served, "/events.md");
    assert_eq!((html.status, md.status), (200, 200), "{}", html.text());
    let (html, md) = (html.text(), md.text());
    let v = cal(s.served, "/events.json");
    // 이번 달, 오늘을 고른 채. 칸은 월요일부터 6주(42칸), 목록은 고른 날부터 42일
    assert_eq!(v["role"], "calendar");
    assert_eq!((v["span"].as_str(), v["from"].as_str(), v["to"].as_str()), (Some("month"), Some("2026-11-30"), Some("2027-01-10")));
    assert_eq!((v["title"].as_str(), v["selected"].as_str()), (Some("2026년 12월"), Some("2026-12-28")));
    assert_eq!(
        (v["prev"].as_str(), v["next"].as_str(), v["now"].as_str()),
        (Some("/events?m=2026-11"), Some("/events?m=2027-01"), Some("/events?m=2026-12"))
    );
    let views: Vec<(&str, &str, bool)> = v["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["code"].as_str().unwrap(), c["href"].as_str().unwrap(), c["on"] == true))
        .collect();
    assert_eq!(
        views,
        [
            ("month", "/events?m=2026-12&d=2026-12-28", true),
            ("week", "/events?w=2026-12-28&d=2026-12-28", false),
            ("days", "/events?t=2026-12-28&d=2026-12-28", false)
        ]
    );
    let paths: Vec<String> = seen.lock().unwrap().iter().map(|(p, _)| p.clone()).filter(|p| p.starts_with("/period")).collect();
    assert!(paths.contains(&"/period?from=2026-11-30&to=2027-01-10".to_owned()), "{paths:?}");
    assert!(paths.contains(&"/period?from=2026-12-28&to=2027-02-07".to_owned()), "{paths:?}");
    // 달 칸: 이번 달 밖의 날, 오늘, 고른 날, 칸마다 세 줄까지(넘으면 두 줄과 수)
    let cells = v["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 42);
    let c = cells.iter().find(|c| c["day"] == "2026-12-28").unwrap();
    assert_eq!((c["today"].as_bool(), c["selected"].as_bool(), c["more"].as_i64()), (Some(true), Some(true), Some(2)));
    assert_eq!(
        c["events"],
        json!([{"id": "403", "title": "정리하는 날", "time": null}, {"id": "401", "title": "팀 회의", "time": "10:00"}])
    );
    assert_eq!(c["href"], "/events?m=2026-12&d=2026-12-28");
    // 여러 날 일정은 첫날 시작 시각, 가운데와 끝날은 시각 없이 이어진다
    let trip: Vec<(&str, Value)> = ["2026-12-30", "2026-12-31", "2027-01-01"]
        .iter()
        .map(|d| (*d, cells.iter().find(|c| c["day"] == *d).unwrap()["events"].clone()))
        .collect();
    assert_eq!(trip[0].1[0], json!({"id": "431", "title": "겨울 여행", "time": "15:00~"}));
    assert_eq!(trip[1].1[0], json!({"id": "431", "title": "겨울 여행", "time": null}));
    assert!(trip[2].1.as_array().unwrap().iter().any(|e| e["id"] == "431"), "{trip:?}");
    // 날짜 목록: 고른 날(넣기 칸), 일정(종일 먼저, 시각 차례), 할 일(막힌 일, 남은 일, 끝낸 일)
    let d = &v["days"][0];
    assert_eq!((d["day"].as_str(), d["near"].as_str(), d["selected"].as_bool()), (Some("2026-12-28"), Some("오늘"), Some(true)));
    assert_eq!(ids(&d["events"]), ["403", "401", "433", "402"]);
    assert_eq!(d["events"][1]["time"], "10:00");
    assert_eq!(d["events"][1]["meta"], json!(["~11:00"]));
    assert_eq!(d["events"][1]["href"], "/items/401");
    assert_eq!(d["events"][0]["time"], "종일");
    assert_eq!(ids(&d["tasks"]), ["203", "201", "101"]);
    assert_eq!(d["add"]["name"], "write");
    assert_eq!(d["add"]["fields"]["day"], "2026-12-28");
    assert_eq!(d["add"]["fields"]["back"], "/events?m=2026-12&d=2026-12-28");
    let next = day(&v, "2026-12-30");
    assert_eq!(next["add"], Value::Null, "넣기 칸은 고른 날에만");
    // 목록은 시각 차례(칸 위 줄은 여러 날 일정이 먼저)
    assert_eq!(ids(&next["events"]), ["432", "431"]);
    assert_eq!(next["events"][1]["meta"], json!(["1월 1일 11:00까지"]));
    assert_eq!(next["events"][0]["meta"][1], "매주");
    assert_eq!(day(&v, "2026-12-31")["events"][0]["meta"], json!(["2/3일째"]));
    // 일정이 없는 날은 목록에 없고, 지난날(12월 24일의 할 일)도 없다
    assert!(v["days"].as_array().unwrap().iter().all(|x| x["day"].as_str().unwrap() >= "2026-12-28"));
    assert_eq!(v["days"].as_array().unwrap().len(), 10, "{}", v["days"]);
    // HTML: 칸 하나가 링크, 오늘 칸, 보기 칩, 넣기 칸(공용 입력 칸), 공용 줄
    assert!(html.contains("data-role=\"calendar\" data-span=\"month\""), "{html}");
    assert_eq!(html.matches("data-role=\"cal-cell\"").count(), 42);
    assert!(html.contains("data-day=\"2026-12-28\" aria-label=\"12월 28일 월요일, 일정 4개\" aria-current=\"date\""), "{html}");
    assert!(html.contains("data-role=\"cal-views\""));
    assert!(html.contains("data-role=\"cal-add\"") && html.contains("placeholder=\"15:00 회의\""), "{html}");
    assert!(html.contains("href=\"/items/433\""));
    assert!(html.contains("aria-current=\"page\"") && html.contains("href=\"/events\""), "일정 탭: {html}");
    // .md: 보기, 앞뒤, 날마다 줄, 넣는 법
    assert!(md.starts_with("# "), "{md}");
    assert!(md.contains("## 2026년 12월\n"), "{md}");
    assert!(md.contains("[이전](/events.md?m=2026-11) | [다음](/events.md?m=2027-01) | [오늘](/events.md?m=2026-12)"), "{md}");
    assert!(md.contains("### 12월 28일 월요일 (오늘)"), "{md}");
    assert!(md.contains("일정 추가: `POST /items` text=\"15:00 회의\" day=2026-12-28 back=/events?m=2026-12&d=2026-12-28"), "{md}");
    assert!(md.contains("### 12월 31일 목요일"), "{md}");
}

#[test]
fn week_and_three_days_put_times_on_a_grid() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let v = cal(s.served, "/events.json?w=2026-12-30");
    assert_eq!((v["span"].as_str(), v["from"].as_str(), v["to"].as_str()), (Some("week"), Some("2026-12-28"), Some("2027-01-03")));
    assert_eq!((v["title"].as_str(), v["selected"].as_str()), (Some("12월 28일 ~ 1월 3일"), Some("2026-12-28")));
    assert_eq!((v["prev"].as_str(), v["next"].as_str()), (Some("/events?w=2026-12-21"), Some("/events?w=2027-01-04")));
    let cols = v["columns"].as_array().unwrap();
    assert_eq!(cols.len(), 7);
    // 시작 시각이 있는 하루 일정은 시간축에, 종일과 여러 날 일정은 위 줄에
    let mon = &cols[0];
    let timed: Vec<(&str, &str, &str)> = mon["timed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["id"].as_str().unwrap(), t["start"].as_str().unwrap(), t["end"].as_str().unwrap()))
        .collect();
    assert_eq!(timed, [("401", "10:00", "11:00"), ("433", "10:30", "12:00"), ("402", "19:30", "21:00")]);
    assert_eq!(ids(&mon["events"]), ["403"]);
    assert_eq!(cols[2]["timed"][0]["id"], "432");
    assert_eq!(ids(&cols[2]["events"]), ["431"]);
    assert_eq!(ids(&cols[3]["events"]), ["431"]);
    // 고른 날은 주 안에서만. 주 밖의 날을 고르면 없는 주소다
    let v = cal(s.served, "/events.json?w=2026-12-28&d=2027-01-01");
    assert_eq!(v["selected"], "2027-01-01");
    assert_eq!(v["days"][0]["day"], "2027-01-01");
    assert_eq!(get(s.served, "/events?w=2026-12-28&d=2027-01-05").status, 404);
    // 사흘: 첫날부터 사흘, 앞뒤는 사흘씩. 오늘이 사흘 밖이면 고른 날이 없고 목록은 첫날부터
    let v = cal(s.served, "/events.json?t=2027-01-02");
    assert_eq!((v["span"].as_str(), v["from"].as_str(), v["to"].as_str()), (Some("days"), Some("2027-01-02"), Some("2027-01-04")));
    assert_eq!((v["title"].as_str(), v["selected"].as_str()), (Some("2027년 1월 2일 ~ 4일"), None));
    assert_eq!(
        (v["prev"].as_str(), v["next"].as_str(), v["now"].as_str()),
        (Some("/events?t=2026-12-30"), Some("/events?t=2027-01-05"), Some("/events?t=2026-12-28"))
    );
    assert_eq!(v["columns"].as_array().unwrap().len(), 3);
    assert_eq!(v["days"][0]["day"], "2027-01-06", "고른 날이 없으면 일정이 있는 날만: {}", v["days"]);
    assert!(v["days"].as_array().unwrap().iter().all(|d| d["add"].is_null()));
    let html = get(s.served, "/events?w=2026-12-30").text();
    assert!(html.contains("data-span=\"week\""), "{html}");
    assert!(html.contains("data-role=\"cal-slot\" data-id=\"433\""), "{html}");
    assert!(html.contains("class=\"slot r"), "{html}");
    let html = get(s.served, "/events?t=2026-12-28").text();
    assert!(html.contains("class=\"calt d3\""), "{html}");
}

#[test]
fn unknown_looks_are_missing() {
    let (api, seen) = fake_api(200);
    let s = site(&api.url(), "");
    for p in [
        "/events?m=2026-13",
        "/events?m=26-12",
        "/events?w=abc",
        "/events?t=2026-02-30",
        "/events?m=2026-12&w=2026-12-01",
        "/events?m=2026-12&d=2027-01-11",
        "/events?m=9999-12",
        "/events.json?d=nope",
    ] {
        assert_eq!(get(s.served, p).status, 404, "{p}");
    }
    assert!(seen.lock().unwrap().iter().all(|(p, _)| !p.starts_with("/period")), "없는 주소는 API 를 부르지 않는다");
}

#[test]
fn add_an_event_on_the_chosen_day() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let back = enc("/events?m=2026-12&d=2026-12-29");
    let body = |text: &str, day: &str, key: &str| format!("text={}&day={day}&back={back}&key={key}", enc(text));
    let r = post(s.served, "/items", &body("15:00~16:30 분기 회의 #일", "2026-12-29", "abcdef34"), &form);
    assert!(location(&r).starts_with("/events?m=2026-12&d=2026-12-29&did=added_event&item=900"), "{}", location(&r));
    let (auth, b) = sent(&calls, "POST", "/capture").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!(b["text"], "15:00~16:30 분기 회의 #일");
    assert_eq!(b["source_key"], "web:abcdef34");
    assert_eq!(
        b["items"],
        json!([{"kind": "event", "title": "분기 회의", "day": "2026-12-29", "starts_at": "15:00", "ends_at": "16:30", "tags": ["일"]}])
    );
    // 시각이 없으면 종일, 오후 시각
    post(s.served, "/items", &body("대청소", "2027-01-02", "abcdef35"), &form);
    assert_eq!(
        sent(&calls, "POST", "/capture").pop().unwrap().1["items"],
        json!([{"kind": "event", "title": "대청소", "day": "2027-01-02"}])
    );
    post(s.served, "/items", &body("오후 3시 치과", "2027-01-02", "abcdef36"), &form);
    assert_eq!(sent(&calls, "POST", "/capture").pop().unwrap().1["items"][0]["starts_at"], "15:00");
    // 돌아온 화면에 알림
    let html = get(s.served, "/events?m=2026-12&d=2026-12-29&did=added_event&item=900").text();
    assert!(html.contains("data-role=\"toast\" data-code=\"added_event\""), "{html}");
    // 넣지 않는 것: 끝이 시작보다 이름, 제목 없음, 없는 날, 빈 글. API 는 부르지 않는다
    let n = sent(&calls, "POST", "/capture").len();
    for (text, d, code) in [
        ("16:00~15:00 회의", "2026-12-29", "bad_range"),
        ("15:00", "2026-12-29", "empty_title"),
        ("회의", "2026-02-30", "bad_day"),
        ("   ", "2026-12-29", "empty_text"),
    ] {
        let r = post(s.served, "/items", &body(text, d, "abcdef40"), &form);
        assert_eq!(location(&r), format!("/events?m=2026-12&d=2026-12-29&say={code}"), "{text}");
    }
    assert_eq!(sent(&calls, "POST", "/capture").len(), n);
    let html = get(s.served, "/events?m=2026-12&d=2026-12-29&say=bad_range").text();
    assert!(html.contains("data-code=\"bad_range\""), "{html}");
    // 돌아갈 곳은 일정 화면의 받는 값만 남긴다
    let r =
        post(s.served, "/items", &format!("text=x&day=2026-12-29&back={}&key=abcdef41", enc("/events?m=2026-12&d=2026-12-29&x=1")), &form);
    assert!(location(&r).starts_with("/events?m=2026-12&d=2026-12-29&did=added_event"), "{}", location(&r));
    let r = post(s.served, "/items", &format!("text=x&day=2026-12-29&back={}&key=abcdef42", enc("https://evil.example/")), &form);
    assert!(location(&r).starts_with("/now?did=added_event"), "{}", location(&r));
    // 봇도 넣는다(JSON)
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = post(
        s.local,
        "/items",
        r#"{"text": "09:30 점검", "day": "2027-01-04"}"#,
        &[("Authorization", &bot), ("Accept", "application/json")],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    let (auth, b) = sent(&calls, "POST", "/capture").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(bot.as_str()));
    assert_eq!((b["said_by"].as_str(), b["items"][0]["starts_at"].as_str()), (Some("bot"), Some("09:30")));
    let r = post(s.local, "/items", r#"{"text": "09:30 점검", "day": "내일"}"#, &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (422, Some("bad_day")));
}

#[test]
fn tasks_in_the_list_come_back_here() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let v = cal(s.served, "/events.json?w=2026-12-28&d=2026-12-28");
    let t = &day(&v, "2026-12-28")["tasks"][1];
    assert_eq!(t["id"], "201");
    let done = t["actions"].as_array().unwrap().iter().find(|a| a["name"] == "task_done").unwrap();
    assert_eq!(done["fields"]["back"], "/events?w=2026-12-28&d=2026-12-28");
    let r = post(s.served, "/tasks/201/done", &format!("back={}", enc("/events?w=2026-12-28&d=2026-12-28")), &form);
    assert!(location(&r).starts_with("/events?w=2026-12-28&d=2026-12-28&did=done&item=201"), "{}", location(&r));
    assert_eq!(sent(&calls, "PUT", "/item").pop().unwrap().1["changes"], json!({"status": "done"}));
    // 끝낸 일은 다시 열기
    let t = &day(&v, "2026-12-28")["tasks"][2];
    assert_eq!((t["id"].as_str(), t["done"].as_bool()), (Some("101"), Some(true)));
    assert_eq!(t["actions"][0]["name"], "task_reopen");
    assert_eq!(t["actions"][0]["fields"]["back"], "/events?w=2026-12-28&d=2026-12-28");
}

#[test]
fn bots_read_the_calendar() {
    let (api, seen) = fake_api(200);
    let s = site(&api.url(), "");
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = request(s.local, "GET", "/events.md?w=2026-12-28", None, &[("Authorization", &bot)]);
    assert_eq!(r.status, 200, "{}", r.text());
    let md = r.text();
    assert!(md.contains("## 12월 28일 ~ 1월 3일"), "{md}");
    assert!(md.contains("팀 회의"), "{md}");
    // 봇의 읽기는 봇 토큰으로 간다
    assert!(seen.lock().unwrap().iter().any(|(p, a)| p.starts_with("/period") && a.as_deref() == Some(bot.as_str())));
    // 안내 글에 일정 화면
    let llms = request(s.local, "GET", "/llms.txt", None, &[("Authorization", &bot)]).text();
    assert!(llms.contains("/events.md"), "{llms}");
}
