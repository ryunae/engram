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

fn plan_line<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v["blocks"][0]["plan"].as_array().unwrap().iter().find(|p| p["key"] == key)
}

fn names(acts: &Value) -> Vec<(&str, &str)> {
    acts.as_array().unwrap().iter().map(|a| (a["name"].as_str().unwrap(), a["path"].as_str().unwrap())).collect()
}

#[test]
fn one_day_of_a_repeating_event() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let item = |path: &str| {
        let mut h = served_headers();
        h.push(("Accept", "application/json"));
        let r = request(s.served, "GET", path, None, &h);
        assert_eq!(r.status, 200, "{path} {}", r.text());
        r.json()
    };
    // 일정 화면의 되풀이 줄은 그 회차를 연 항목 화면으로 간다
    let v = cal(s.served, "/events.json?m=2026-12&d=2026-12-30");
    assert_eq!(day(&v, "2026-12-30")["events"][0]["href"], "/items/432?on=2026-12-30");
    // 그 회차: 「이 날」 줄과 이 날만 수정, 이 날만 제외
    let v = item("/items/432.json?on=2026-12-30");
    let occ = plan_line(&v, "occ").expect("이 날 줄");
    assert_eq!(occ["value"], "12월 30일 수요일");
    assert_eq!(
        names(&occ["actions"]),
        [("event_detach", "/items/432/days/2026-12-30/detach"), ("event_skip", "/items/432/days/2026-12-30/skip")]
    );
    let html = get(s.served, "/items/432?on=2026-12-30").text();
    assert!(html.contains("data-keep-query=\"on\""), "알림을 닫아도 회차가 남는다: {html}");
    assert!(html.contains("action=\"/items/432/days/2026-12-30/skip\""), "{html}");
    let md = get(s.served, "/items/432.md?on=2026-12-30").text();
    assert!(
        md.contains(
            "- 이 날: 12월 30일 수요일, 이 날만 수정: `POST /items/432/days/2026-12-30/detach`, 이 날만 제외: `POST /items/432/days/2026-12-30/skip`\n"
        ),
        "{md}"
    );
    // 회차가 아닌 날(목요일), 첫 날 앞, 못 읽는 날은 「이 날」 줄이 없다
    for on in ["2026-12-31", "2026-11-25", "2026-12-3"] {
        assert!(plan_line(&item(&format!("/items/432.json?on={on}")), "occ").is_none(), "{on}");
    }

    // 이 날만 제외: 규칙의 skip 에 그 날을 더한다(지금 판). 그 날 없이 항목 화면으로 돌아와 복원 단추를 띄운다
    let r = post(s.served, "/items/432/days/2026-12-30/skip", "", &form);
    assert_eq!(location(&r), "/items/432?day=2026-12-30&did=skipped&item=432");
    let (auth, b) = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!((b["id"].as_i64(), b["expected_version"].as_i64(), b["actor"].as_str()), (Some(432), Some(3), Some("user")));
    assert_eq!(b["changes"], json!({"repeat": {"every": "week", "skip": ["2026-12-30"]}}));
    let html = get(s.served, "/items/432?day=2026-12-30&did=skipped&item=432").text();
    assert!(html.contains("data-code=\"skipped\"") && html.contains("12월 30일 수요일만 제외했습니다."), "{html}");
    assert!(html.contains("action=\"/items/432/days/2026-12-30/unskip\""), "알림의 복원: {html}");
    let v = item("/items/432.json");
    let skipped = plan_line(&v, "skipped").expect("제외한 날");
    assert_eq!(skipped["links"][0]["title"], "12월 30일");
    assert_eq!(skipped["links"][0]["remove"]["path"], "/items/432/days/2026-12-30/unskip");
    assert!(
        day(&cal(s.served, "/events.json?m=2026-12&d=2026-12-30"), "2026-12-30")["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["id"] != "432")
    );
    // 제외한 날은 다시 제외하지 못하고, 그 날을 연 화면에도 「이 날」 줄이 없다
    let r = post(s.served, "/items/432/days/2026-12-30/skip", "", &form);
    assert_eq!(location(&r), "/items/432?on=2026-12-30&say=not_occurrence");
    assert!(plan_line(&item("/items/432.json?on=2026-12-30"), "occ").is_none());

    // 복원: 그 날을 빼고 그 회차를 연 채로 돌아온다. 제외한 날이 아니면 거절
    let r = post(s.served, "/items/432/days/2026-12-30/unskip", "", &form);
    assert_eq!(location(&r), "/items/432?on=2026-12-30&day=2026-12-30&did=unskipped&item=432");
    let b = sent(&calls, "PUT", "/item").pop().unwrap().1;
    assert_eq!((b["expected_version"].as_i64(), &b["changes"]), (Some(4), &json!({"repeat": {"every": "week"}})));
    let html = get(s.served, "/items/432?on=2026-12-30&day=2026-12-30&did=unskipped&item=432").text();
    assert!(html.contains("12월 30일 수요일을 복원했습니다."), "{html}");
    let r = post(s.served, "/items/432/days/2026-12-30/unskip", "", &form);
    assert_eq!(location(&r), "/items/432?say=not_skipped");

    // 이 날만 수정: 그 회차와 같은 한 번짜리 일정을 만들고 그 날을 제외한 뒤 새 일정의 고치기 양식으로
    let n = sent(&calls, "PUT", "/item").len();
    let r = post(s.served, "/items/432/days/2027-01-06/detach", "", &form);
    assert_eq!(location(&r), "/items/900?edit=1&did=detached&day=2027-01-06");
    let (_, c) = sent(&calls, "POST", "/capture").pop().unwrap();
    assert_eq!(c["source_key"], "web:detach-432-2027-01-06-v5");
    assert_eq!(
        c["items"],
        json!([{"kind": "event", "title": "아침 운동", "day": "2027-01-06", "starts_at": "07:00", "ends_at": "08:00",
                "body": "운동화 챙기기", "tags": ["운동"]}])
    );
    let puts = sent(&calls, "PUT", "/item");
    assert_eq!(puts.len(), n + 1);
    assert_eq!(puts[n].1["changes"], json!({"repeat": {"every": "week", "skip": ["2027-01-06"]}}));
    let html = get(s.served, "/items/900?edit=1&did=detached&day=2027-01-06").text();
    assert!(html.contains("1월 6일 수요일만 따로 나눴습니다.") && html.contains("data-role=\"item-edit\""), "{html}");
    // 나눈 일정은 그 날 목록에 한 번짜리로 있고, 되풀이 줄은 없다
    let list = day(&cal(s.served, "/events.json?m=2027-01&d=2027-01-06"), "2027-01-06")["events"].clone();
    assert_eq!(ids(&list), ["900"], "{list}");
    // 이미 나눈 날, 되풀이가 아닌 일정, 일정이 아닌 것, 없는 날은 거절
    for (path, back, code) in [
        ("/items/432/days/2027-01-06/detach", "/items/432?on=2027-01-06", "not_occurrence"),
        ("/items/900/days/2027-01-06/skip", "/items/900?on=2027-01-06", "not_repeat"),
        ("/items/201/days/2027-01-06/skip", "/items/201?on=2027-01-06", "not_event"),
        ("/items/432/days/2027-02-30/skip", "/items/432", "not_found"),
    ] {
        let sep = if back.contains('?') { '&' } else { '?' };
        assert_eq!(location(&post(s.served, path, "", &form)), format!("{back}{sep}say={code}"), "{path}");
    }
    let html = get(s.served, "/items/432?on=2027-01-06&say=not_occurrence").text();
    assert!(html.contains("data-code=\"not_occurrence\""), "{html}");

    // 봇도 한다(JSON). 봇 토큰으로 간다
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = post(s.local, "/items/432/days/2027-01-13/skip", "", &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["did"].as_str()), (200, Some("skipped")), "{}", r.text());
    let (auth, b) = sent(&calls, "PUT", "/item").pop().unwrap();
    assert_eq!((auth.as_deref(), b["said_by"].as_str(), b["actor"].as_str()), (Some(bot.as_str()), Some("bot"), None));
    let r = post(s.local, "/items/432/days/2027-01-13/skip", "", &[("Authorization", &bot), ("Accept", "application/json")]);
    assert_eq!((r.status, r.json()["error"].as_str()), (422, Some("not_occurrence")));
}

#[test]
fn attach_a_task_to_an_event() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let form = served_form();
    let item = |path: &str| {
        let mut h = served_headers();
        h.push(("Accept", "application/json"));
        request(s.served, "GET", path, None, &h).json()
    };
    // 일정 화면은 단 할 일 줄과 넣는 칸을 둔다. 날은 연 회차, 돌아올 곳은 그 회차
    let v = item("/items/432.json?on=2026-12-30");
    let tasks = plan_line(&v, "tasks").expect("할 일 줄");
    assert_eq!(tasks["links"], json!([]));
    let put = &tasks["put"];
    assert_eq!(
        (put["name"].as_str(), put["path"].as_str(), put["label"].as_str()),
        (Some("task_attach"), Some("/items/432/tasks"), Some("추가"))
    );
    assert_eq!(put["fields"], json!({"day": "2026-12-30", "back": "/items/432?on=2026-12-30"}));
    assert_eq!(put["send"], json!(["text"]));
    let html = get(s.served, "/items/432?on=2026-12-30").text();
    assert!(html.contains("data-role=\"plan-put\"") && html.contains("placeholder=\"12월 30일 할 일\""), "{html}");
    let md = get(s.served, "/items/432.md?on=2026-12-30").text();
    assert!(md.contains("  - 할 일 추가: `POST /items/432/tasks` text=\"자료 인쇄\" day=2026-12-30 back=/items/432?on=2026-12-30"), "{md}");
    // 회차 없이 연 되풀이 일정은 오늘, 한 번짜리 일정은 그 날이 기본이다
    assert_eq!(plan_line(&item("/items/432.json"), "tasks").unwrap()["put"]["fields"]["day"], "2026-12-28");

    // 넣기: 할 일을 만들고(적기 칸과 같은 풀이) 할 일에서 일정으로 잇는다
    let back = enc("/items/432?on=2026-12-30");
    let body = |text: &str, key: &str| format!("text={}&day=2026-12-30&back={back}&key={key}", enc(text));
    let r = post(s.served, "/items/432/tasks", &body("자료 인쇄 #준비", "abcdef50"), &form);
    assert_eq!(location(&r), "/items/432?on=2026-12-30&did=attached&item=900");
    let (auth, c) = sent(&calls, "POST", "/capture").pop().unwrap();
    assert_eq!(auth.as_deref(), Some(format!("Bearer {OWNER_TOKEN}").as_str()));
    assert_eq!((c["source_key"].as_str(), c["text"].as_str()), (Some("web:abcdef50"), Some("자료 인쇄 #준비")));
    assert_eq!(c["items"], json!([{"kind": "task", "title": "자료 인쇄", "day": "2026-12-30", "tags": ["준비"]}]));
    let (_, l) = sent(&calls, "POST", "/link").pop().unwrap();
    assert_eq!(l, json!({"from": 900, "to": 432, "kind": "related", "actor": "user"}));
    let html = get(s.served, "/items/432?on=2026-12-30&did=attached&item=900").text();
    assert!(html.contains("data-code=\"attached\"") && html.contains("할 일 넣고 일정에 달았습니다."), "{html}");
    // 같은 칸을 다시 보내도 하나다
    post(s.served, "/items/432/tasks", &body("자료 인쇄 #준비", "abcdef50"), &form);
    let v = item("/items/432.json?on=2026-12-30");
    let rows = &plan_line(&v, "tasks").unwrap()["links"];
    assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
    assert_eq!((rows[0]["title"].as_str(), rows[0]["href"].as_str()), (Some("자료 인쇄"), Some("/items/900")));
    let remove = rows[0]["remove"]["path"].as_str().unwrap().to_owned();
    // 할 일 쪽에서는 그 할 일이 달린 일정이 보인다
    let t = item("/items/900.json");
    let evs = plan_line(&t, "events").expect("일정 줄");
    assert_eq!((evs["links"][0]["title"].as_str(), evs["links"][0]["href"].as_str()), (Some("아침 운동"), Some("/items/432")));
    assert_eq!(evs["put"], Value::Null, "할 일에는 넣는 칸이 없다");
    // 날짜 낱말이 있으면 그 날
    post(s.served, "/items/432/tasks", &body("내일 우유 사기", "abcdef51"), &form);
    assert_eq!(
        sent(&calls, "POST", "/capture").pop().unwrap().1["items"],
        json!([{"kind": "task", "title": "우유 사기", "day": "2026-12-29"}])
    );
    // 떼기는 그 회차로 돌아온다
    let r = post(s.served, &remove, &format!("back={back}"), &form);
    assert_eq!(location(&r), "/items/432?on=2026-12-30&did=unlinked&item=432");

    // 넣지 않는 것: 빈 글, 없는 날, 일정이 아닌 것(API 는 부르지 않는다, 링크도 없다)
    let n = sent(&calls, "POST", "/capture").len();
    for (path, text, d, code) in [
        ("/items/432/tasks", "  ", "2026-12-30", "empty_text"),
        ("/items/432/tasks", "자료", "2026-02-30", "bad_day"),
        ("/items/301/tasks", "자료", "2026-12-30", "not_event"),
    ] {
        let r = post(s.served, path, &format!("text={}&day={d}&back={back}&key=abcdef60", enc(text)), &form);
        assert_eq!(location(&r), format!("/items/432?on=2026-12-30&say={code}"), "{text}");
    }
    assert_eq!(sent(&calls, "POST", "/capture").len(), n);
    // 돌아갈 곳은 항목 화면과 그 회차만
    let r = post(s.served, "/items/432/tasks", &format!("text=x&back={}&key=abcdef61", enc("/items/432?on=2026-12-30&x=1")), &form);
    assert!(location(&r).starts_with("/now?did=attached"), "{}", location(&r));

    // 봇도 단다(JSON)
    let bot = format!("Bearer {BOT_TOKEN}");
    let r = post(
        s.local,
        "/items/432/tasks",
        r#"{"text": "장비 확인", "day": "2027-01-06"}"#,
        &[("Authorization", &bot), ("Accept", "application/json"), ("Content-Type", "application/json")],
    );
    assert_eq!((r.status, r.json()["did"].as_str()), (200, Some("attached")), "{}", r.text());
    let (auth, l) = sent(&calls, "POST", "/link").pop().unwrap();
    assert_eq!((auth.as_deref(), l["actor"].is_null(), l["kind"].as_str()), (Some(bot.as_str()), true, Some("related")));
}
