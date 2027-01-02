//! 일정 화면(/events) 월 달력. 가짜 API 와 시험 시계(`CAL_NOW`)를 쓴다.
//!
//! Chrome 으로 보는 시험은 `browser_calendar.rs` 에 있다.
//! 그 시험에 넘기던 HTML 은 `common::pages::calendar_fixture` 가 만든다.

mod common;

use common::Calls;
use common::pages::*;
use common::with;
use engram_testkit::{Value, json};

fn site() -> Site {
    let site = Site::start(calendar_routes());
    site.clock(CAL_NOW);
    site
}

fn main_of(body: &str) -> String {
    body.split(r#"<main id="main">"#).nth(1).unwrap().split("</main>").next().unwrap().to_owned()
}

fn page(site: &Site, path: &str) -> String {
    let (code, body) = site.get(path);
    assert_eq!(code, 200, "{path}");
    main_of(&body)
}

/// `re.findall(r'<section class="dayl"><h2>(.*?) <span class="c">(.*?)</span></h2>', main)`.
fn listed(main: &str) -> Vec<(String, String)> {
    caps(main, r#"<section class="dayl"><h2>"#, "</h2>")
        .iter()
        .filter_map(|h| {
            let (day, rest) = h.split_once(r#" <span class="c">"#)?;
            Some((day.to_owned(), rest.strip_suffix("</span>")?.to_owned()))
        })
        .collect()
}

/// `re.findall(r'<div class="cell[^"]*" data-day="([0-9-]+)"', main)`.
fn cell_days(main: &str) -> Vec<String> {
    let a = r#"<div class="cell"#;
    main.match_indices(a)
        .filter_map(|(i, _)| {
            let rest = &main[i + a.len()..];
            let day = rest[rest.find('"')?..].strip_prefix(r#"" data-day=""#)?;
            let day = &day[..day.find('"')?];
            (!day.is_empty() && day.chars().all(|c| c.is_ascii_digit() || c == '-')).then(|| day.to_owned())
        })
        .collect()
}

/// `pages.CSS`: 실행 파일의 화면 CSS(`pages.const` 로 읽는다).
fn page_css() -> String {
    Calls::new().ok("pages.const", engram_testkit::json!(["CSS"])).as_str().unwrap().to_owned()
}

#[test]
fn test_six_weeks_starting_monday() {
    let s = site();
    let main = page(&s, "/events");
    let days = cell_days(&main);
    assert_eq!(days.len(), 42);
    assert_eq!((days[0].as_str(), days[41].as_str()), ("2026-10-26", "2026-12-06"));
    assert_in(&main, r#"<div class="calw" aria-hidden="true"><span>월</span>"#);
    assert_in(&main, r#"<span class="we">일</span></div>"#);
    assert!(s.seen().iter().any(|p| p == NOV));
}

#[test]
fn test_today_marked_and_listed_by_default() {
    let main = page(&site(), "/events");
    assert_in(
        &main,
        r#"<div class="cell today sel" data-day="2026-11-02"><a class="dn" href="/events?m=2026-11&amp;d=2026-11-02" aria-label="11월 2일 월요일, 일정 1개" aria-current="date">"#,
    );
    assert_eq!(main.matches(r#"aria-current="date""#).count(), 1);
    assert_in(&main, r#"<div class="evdays"><section class="dayl"><h2>11월 2일 월요일 <span class="c">오늘 | 1개</span></h2>"#);
    assert_in(&main, r#"<span class="tm">10:00~11:00</span><span>주간 회의</span>"#);
    assert_in(&main, r#"<div class="cell out" data-day="2026-10-28">"#);
}

#[test]
fn test_nav_links() {
    let s = site();
    let main = page(&s, "/events");
    assert_in(&main, &format!(r#"<a class="cb" href="/events?m=2026-10" aria-label="10월">{}"#, icon("chevron-left")));
    assert_in(&main, r#"<a class="cb" href="/events?m=2026-12" aria-label="12월">"#);
    assert_in(&main, r#"<a class="cb now" href="/events">오늘</a>"#);
    assert_in(&main, r#"<span class="cal-lg">2026년 </span>11월</h2>"#);
    let jan = page(&s, "/events?m=2027-01");
    assert_in(&jan, r#"href="/events?m=2026-12" aria-label="12월""#);
    assert_in(&jan, r#"href="/events?m=2027-02" aria-label="2월""#);
}

#[test]
fn test_chips_and_more() {
    let main = page(&site(), "/events");
    let cell = caps(&main, r#"<div class="cell" data-day="2026-11-05">"#, "</div>")[0];
    assert_eq!(cell.matches(r#"<a class="ev""#).count(), 2);
    // re.findall(r'<a class="ev[^"]*" href="[^"]*" title="[^"]*">(.*?)</a>', cell)
    let chips: Vec<&str> = caps(cell, r#"<a class="ev"#, "</a>").iter().map(|a| a.split_once("\">").unwrap().1).collect();
    // 넷이면 둘과 「+2개」로 세 줄(칸 높이를 달마다 같게)
    assert_eq!(chips, ["휴가", r#"<span class="tm">09:00</span>치과"#]);
    assert_in(cell, r#"<a class="cmore" href="/events?m=2026-11&amp;d=2026-11-05">+2개</a>"#);
    assert_in(cell, r#"<span class="dots" aria-hidden="true"><i></i><i></i><i></i><b>+1</b></span>"#);
    assert_not_in(&cut(&main, r#"<form class="evadd fields""#, "</form>"), "<form"); // 더하기 칸만
    assert_not_in(&main, "data-op");
}

#[test]
fn test_day_list_and_read_only_detail() {
    let s = site();
    let main = page(&s, "/events?m=2026-11&d=2026-11-05");
    assert_in(&main, r#"<div class="cell sel" data-day="2026-11-05">"#);
    assert_eq!(caps(&main, r#"<li id="ev-"#, "\""), ["2", "3", "4", "5"]);
    assert_not_in(&main, r#"class="evd""#);
    let main = page(&s, "/events?m=2026-11&d=2026-11-05&e=3");
    assert_in(&main, r#"<li id="ev-3" class="on">"#);
    assert_in(
        &main,
        &format!(
            r#"<dl class="evd"><dt>날짜</dt><dd>11월 5일 목요일</dd><dt>시작</dt><dd>09:00</dd><dt>끝</dt><dd>없음</dd></dl><a class="go" href="/item/3">자세히{}</a>"#,
            icon("chevron-right")
        ),
    );
    assert_in(&main, r#"<a class="ev on""#);
    assert_eq!(main.matches(r#"class="evd""#).count(), 1);
}

#[test]
fn test_empty_month() {
    let s = site();
    let main = page(&s, "/events?m=2026-12");
    assert_eq!(main.matches(r#"<div class="cell"#).count(), 42);
    assert_not_in(&main, r#"<a class="ev"#);
    assert_not_in(&main, "aria-current");
    assert_in(&main, r#"<p class="m hint">날짜를 선택하세요</p>"#);
    let empty_day = page(&s, "/events?m=2026-12&d=2026-12-24");
    assert_in(&empty_day, r#"<p class="m">이날 일정이 없어요</p>"#);
}

fn pairs(want: &[(&str, &str)]) -> Vec<(String, String)> {
    want.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

#[test]
fn test_list_runs_on_from_the_chosen_day() {
    let s = site();
    let main = page(&s, "/events");
    assert_eq!(listed(&main), pairs(&[("11월 2일 월요일", "오늘 | 1개"), ("11월 3일 화요일", "내일 | 1개"), ("11월 5일 목요일", "4개")]));
    assert_eq!(main.matches(r#"<form class="evadd fields""#).count(), 1);
    // 더하기 칸은 달력 위에 하나, 목록 안에는 없다
    assert_in(
        &main,
        r#"<div class="calv"><form class="evadd fields" data-day="2026-11-02" data-today="2026-11-02"><input type="text" name="title" maxlength="200" placeholder="일정 추가 | 15:00 미팅""#,
    );
    assert_not_in(&main, r#"<li id="ev-6""#); // 지난 일정은 그 날짜를 눌러야 보인다
    assert!(s.seen().iter().any(|p| p == "/period?from=2026-11-02&to=2026-12-13"));
}

#[test]
fn test_list_goes_past_the_grid() {
    let main = page(&site(), "/events?m=2026-11&d=2026-11-29");
    assert_eq!(listed(&main), pairs(&[("11월 29일 일요일", "0개"), ("12월 20일 일요일", "1개"), ("1월 3일 일요일", "1개")]));
    assert_in(&main, r#"<p class="m">이날 일정이 없어요</p>"#);
    assert_not_in(&main, r#"data-day="2026-12-20""#); // 달력 6주 밖이어도 목록에는 나온다
}

#[test]
fn test_month_without_a_chosen_day_lists_from_the_first() {
    let main = page(&site(), "/events?m=2027-01");
    assert_eq!(listed(&main), pairs(&[("1월 3일 일요일", "1개")]));
    // 고른 날이 없으면 그달 첫날에 넣고, 어느 날인지 이름에 적는다
    assert_in(
        &main,
        r#"<form class="evadd fields" data-day="2027-01-01" data-today="2026-11-02"><input type="text" name="title" maxlength="200" placeholder="1월 1일 일정 추가 | 15:00 미팅" aria-label="1월 1일 일정 추가">"#,
    );
    assert_eq!(main.matches(r#"<form class="evadd fields""#).count(), 1);
    assert_not_in(&main, r#"class="m hint""#);
}

#[test]
fn test_detail_opens_in_place() {
    let s = site();
    let main = page(&s, "/events");
    assert_in(&main, r#"<a class="evt" href="/events?m=2026-11&amp;d=2026-11-02&amp;e=3#ev-3">"#);
    let main = page(&s, "/events?m=2026-11&d=2026-11-02&e=3");
    assert_in(&main, r#"<div class="cell today sel" data-day="2026-11-02">"#);
    assert_in(&main, r#"<li id="ev-3" class="on">"#);
    assert_in(&main, "<dt>날짜</dt><dd>11월 5일 목요일</dd>");
}

#[test]
fn test_date_tap_keeps_the_calendar_in_view() {
    assert_not_in(&page(&site(), "/events"), "#sel");
}

#[test]
fn test_bad_query_is_404() {
    let s = site();
    for path in [
        "/events?m=2026-13",
        "/events?m=abc",
        "/events?m=2026-1",
        "/events?m=2026-11&d=2026-12-24",
        "/events?m=2026-11&d=nope",
        "/events?m=2026-11&d=2026-11-05&e=x",
    ] {
        assert_eq!(s.get(path).0, 404, "{path}");
    }
}

#[test]
fn test_sidebar_untouched() {
    let body = site().get("/events").1;
    let nav = body.split("<nav>").nth(1).unwrap().split("</nav>").next().unwrap();
    assert_in(nav, r#"href="/events" class="on""#);
    assert_not_in(nav, r#"class="cal"#);
}

#[test]
fn test_css_kept_in_csp() {
    let s = site();
    let r = s.fetch("/events");
    let policy = r.header("Content-Security-Policy").unwrap();
    assert_in(policy, "style-src 'self';");
    assert_in(policy, "script-src 'self';");
    // 정책이 여는 같은 출처의 CSS 가 화면 CSS 그대로다
    let body = r.text();
    let href = body.split(r#"<link rel="stylesheet" href=""#).nth(1).unwrap().split('"').next().unwrap();
    let css = s.fetch(href);
    assert_eq!(css.status, 200);
    assert_eq!(css.text(), page_css());
}

/// 여러 날 일정(054). /period 는 걸친 날마다 줄을 주고 그 줄에 `on`·`nth`·`of`·`end_day` 를 붙인다.
fn stay(on: &str, nth: i64) -> Value {
    json!({"id": 60, "title": "케니스테이", "day": "2026-11-10", "end_day": "2026-11-12", "starts_at": "15:00:00",
           "ends_at": "11:00:00", "on": on, "nth": nth, "of": 3})
}

fn stay_site() -> Site {
    let rows = vec![stay("2026-11-10", 1), stay("2026-11-11", 2), stay("2026-11-12", 3)];
    let mut r = calendar_routes();
    r.extend(routes([
        (NOV, with(&period("2026-10-26", Some("2026-12-06"), None), json!({"events": rows}))),
        ("/period?from=2026-11-02&to=2026-12-13", with(&period("2026-11-02", Some("2026-12-13"), None), json!({"events": rows}))),
        ("/period?from=2026-11-11&to=2026-12-22", with(&period("2026-11-11", Some("2026-12-22"), None), json!({"events": rows[1..]}))),
    ]));
    let site = Site::start(r);
    site.clock(CAL_NOW);
    site
}

#[test]
fn test_multi_day_event_spans_its_cells() {
    let main = page(&stay_site(), "/events");
    let chip = |day: &str| caps(&main, &format!(r#"<div class="cell" data-day="{day}">"#), "</div>")[0].to_owned();
    // 첫날은 오른쪽으로, 가운데 날은 양쪽으로, 끝날은 왼쪽으로 이어진다
    assert_in(
        &chip("2026-11-10"),
        r#"<a class="ev cr" href="/events?m=2026-11&amp;d=2026-11-10&amp;e=60#ev-60" title="15:00~ 케니스테이 (~11/12 11:00)"><span class="tm">15:00~</span>케니스테이</a>"#,
    );
    assert_in(
        &chip("2026-11-11"),
        r#"<a class="ev cl cr" href="/events?m=2026-11&amp;d=2026-11-11&amp;e=60#ev-60-2" title="종일 케니스테이 (2/3일째)">케니스테이</a>"#,
    );
    assert_in(
        &chip("2026-11-12"),
        r#"<a class="ev cl" href="/events?m=2026-11&amp;d=2026-11-12&amp;e=60#ev-60-3" title="~11:00 케니스테이 (끝)"><span class="tm">~11:00</span>케니스테이</a>"#,
    );
    assert!(caps(&main, r#"<div class="cell" data-day="2026-11-13">"#, "</div>")[0].matches("class=\"ev").count() == 0);
    // 목록은 걸친 날마다 한 줄이고 줄 id 가 겹치지 않는다
    assert_eq!(caps(&main, r#"<li id=""#, "\""), ["ev-60", "ev-60-2", "ev-60-3"]);
    assert_in(&main, r#"<span class="tm">종일</span><span>케니스테이<span class="evspan"> (2/3일째)</span></span>"#);
    assert_eq!(listed(&main).iter().filter(|(_, c)| c.ends_with("1개")).count(), 3);
}

#[test]
fn test_multi_day_event_detail_opens_once() {
    let main = page(&stay_site(), "/events?m=2026-11&d=2026-11-11&e=60");
    assert_eq!(main.matches(r#"class="evd""#).count(), 1);
    assert_in(&main, r#"<li id="ev-60-2" class="on"><a class="evt""#);
    assert_in(&main, "<dt>날짜</dt><dd>11월 10일 화요일 ~ 11월 12일 목요일</dd><dt>시작</dt><dd>15:00</dd><dt>끝</dt><dd>11:00</dd>");
}

/// 반복 일정(055). /period 는 회차마다 줄을 주고 그 줄에 `day`(그 회차의 날짜)·`first`·`repeat` 을 붙인다.
fn weekly(day: &str) -> Value {
    json!({"id": 70, "title": "주간 회의", "day": day, "first": "2026-11-03", "starts_at": "10:00:00", "ends_at": "11:00:00",
           "repeat": {"every": "week", "days": [2, 4], "until": "2026-11-12"}})
}

fn weekly_routes() -> Routes {
    let rows = vec![weekly("2026-11-03"), weekly("2026-11-05"), weekly("2026-11-10"), weekly("2026-11-12")];
    let mut r = calendar_routes();
    r.extend(routes([
        (NOV, with(&period("2026-10-26", Some("2026-12-06"), None), json!({"events": rows}))),
        ("/period?from=2026-11-02&to=2026-12-13", with(&period("2026-11-02", Some("2026-12-13"), None), json!({"events": rows}))),
        ("/period?from=2026-11-05&to=2026-12-16", with(&period("2026-11-05", Some("2026-12-16"), None), json!({"events": rows[1..]}))),
    ]));
    r
}

fn weekly_site() -> Site {
    let site = Site::start(weekly_routes());
    site.clock(CAL_NOW);
    site
}

#[test]
fn test_repeat_event_has_a_row_per_occurrence() {
    let main = page(&weekly_site(), "/events");
    // 같은 번호가 회차마다 있어 줄 id 에 그 회차의 날짜를 붙인다
    assert_eq!(caps(&main, r#"<li id=""#, "\""), ["ev-70-20261103", "ev-70-20261105", "ev-70-20261110", "ev-70-20261112"]);
    assert_in(&main, r#"<span>주간 회의<span class="evspan">매주 화목 | 2026-11-12까지</span></span>"#);
    let chip = |day: &str| caps(&main, &format!(r#"<div class="cell" data-day="{day}">"#), "</div>")[0].to_owned();
    assert_in(&chip("2026-11-05"), r#"<a class="ev" href="/events?m=2026-11&amp;d=2026-11-05&amp;e=70#ev-70-20261105""#);
    assert_eq!(chip("2026-11-04").matches("class=\"ev").count(), 0);
    // 고르지 않았으면 펼친 줄도 단추도 없다
    assert_not_in(&main, "data-occ");
}

#[test]
fn test_repeat_event_opens_only_the_picked_occurrence() {
    let main = page(&weekly_site(), "/events?m=2026-11&d=2026-11-05&e=70");
    assert_eq!(main.matches(r#"class="evd""#).count(), 1);
    assert_eq!(main.matches(r#"<li id="ev-70-"#).count(), 3);
    assert_in(&main, r#"<li id="ev-70-20261105" class="on"><a class="evt""#);
    assert_in(
        &main,
        "<dt>날짜</dt><dd>11월 5일 목요일</dd><dt>시작</dt><dd>10:00</dd><dt>끝</dt><dd>11:00</dd><dt>반복</dt><dd>매주 화목 | 2026-11-12까지</dd></dl>",
    );
    // 그 회차만 빼거나 따로 떼는 단추는 번호와 그 회차의 날짜를 싣는다
    assert_in(
        &main,
        r#"<div class="occ"><button type="button" data-occ="skip" data-id="70" data-day="2026-11-05">이 날만 제외</button> <button type="button" data-occ="detach" data-id="70" data-day="2026-11-05">이 날만 수정</button><p class="occsaid" role="status"></p></div>"#,
    );
    // 달력 칸도 고른 회차만 고른 모양이다
    let chip = |cls: &str, day: &str| caps(&main, &format!(r#"<div class="{cls}" data-day="{day}">"#), "</div>")[0].to_owned();
    assert_in(&chip("cell sel", "2026-11-05"), r#"<a class="ev on" "#);
    assert_in(&chip("cell", "2026-11-03"), r#"<a class="ev" "#);
}

/// 주간 회의(70)의 본문·연결과, 목록 구간의 할 일을 함께 주는 가짜 API.
fn memo_site(body: &str) -> Site {
    memo_site_with(body, &[])
}

/// `more`: 목록 구간에 더 넣을 할 일.
fn memo_site_with(body: &str, more: &[Value]) -> Site {
    let rows = vec![weekly("2026-11-03"), weekly("2026-11-05"), weekly("2026-11-10"), weekly("2026-11-12")];
    let ev = json!({"id": 70, "kind": "event", "title": "주간 회의", "body": body, "tags": [], "version": 4, "status": "active",
                    "day": "2026-11-03", "body_part": 1, "body_parts": 1});
    let linked =
        |id: i64, title: &str, status: &str| json!({"label": "관련", "item": {"id": id, "kind": "task", "title": title, "status": status}});
    let links = json!({"out": [json!({"label": "관련", "item": {"id": 45, "kind": "note", "title": "회의록", "status": "active"}})],
                       "in": [linked(81, "자료 인쇄", "todo"), linked(82, "회의실 예약", "done"), linked(83, "취소한 일", "cancelled")]});
    let tasks = json!([
        {"id": 81, "title": "자료 인쇄", "status": "todo", "day": "2026-11-05", "done_at": null, "moves": 0, "left": [], "project": null},
        {"id": 90, "title": "장보기", "status": "done", "day": "2026-11-07", "done_at": "2026-11-07T01:00:00Z", "moves": 0, "left": [], "project": null},
        {"id": 91, "title": "밀린 일", "status": "todo", "day": "2026-11-01", "done_at": null, "moves": 2, "left": [], "project": null},
        {"id": 92, "title": "접은 일", "status": "cancelled", "day": "2026-11-06", "done_at": null, "moves": 0, "left": [], "project": null},
    ]);
    let mut all = tasks.as_array().unwrap().clone();
    all.extend_from_slice(more);
    let tasks = Value::Array(all);
    let mut r = calendar_routes();
    r.extend(routes([
        (NOV.to_owned(), with(&period("2026-10-26", Some("2026-12-06"), None), json!({"events": rows}))),
        (
            "/period?from=2026-11-05&to=2026-12-16".to_owned(),
            with(&period("2026-11-05", Some("2026-12-16"), None), json!({"events": rows[1..], "tasks": tasks})),
        ),
        ("/item?id=70".to_owned(), ev),
        ("/links?id=70".to_owned(), links),
    ]));
    let site = Site::start(r);
    site.clock(CAL_NOW);
    site
}

#[test]
fn test_picked_event_shows_its_memo_and_linked_tasks() {
    let main = page(&memo_site("장소: 3층 회의실\n\n[[회의록]] 참고"), "/events?m=2026-11&d=2026-11-05&e=70");
    // 메모는 일정 본문이다. 읽기 모양 아래에 접어 둔 칸이 판 번호를 들고 그 자리에서 고친다
    assert_in(
        &main,
        r#"<div class="card evk evm"><div class="md"><p>장소: 3층 회의실</p><p><a href="/item/45">회의록</a> 참고</p></div><details><summary>메모 수정</summary><form class="evmemo" data-id="70" data-version="4"><textarea name="body" rows="4" maxlength="10000""#,
    );
    assert_in(&main, "aria-label=\"일정 메모\">\n장소: 3층 회의실\n\n[[회의록]] 참고</textarea>");
    // 반복 일정은 본문이 하나라 모든 회차가 같은 메모를 본다
    assert_in(&main, "반복 일정은 모든 회차가 이 메모를 함께 써요");
    // 이어진 할 일만(노트와 취소한 일은 빼고) 완료 표시와 함께 보이고, 더하기 칸의 날짜는 그 회차의 날짜다
    let card = caps(&main, r#"<div class="card evk"><ul"#, "</details>")[0].to_owned();
    assert_eq!(caps(&card, r#"<li class=""#, "\""), ["open", "done"]);
    assert_eq!(caps(&card, r#" data-id=""#, "\""), ["81", "82"]);
    assert_in(&card, r#"<summary>할 일 추가</summary><form class="evtask" data-ev="70">"#);
    assert_in(&card, r#"<input type="date" name="day" value="2026-11-05" aria-label="할 일 날짜">"#);
    // 메모와 할 일은 고른 회차의 줄 하나에만 있다
    assert_eq!(main.matches(r#"class="evmemo""#).count(), 1);
    assert_eq!(main.matches(r#"class="evtask""#).count(), 1);
    // 달력 칸은 일정만 그려 높이가 그대로다
    let cells = caps(&main, r#"<div class="cal" data-today="#, r#"<div class="evdays">"#)[0].to_owned();
    assert_not_in(&cells, "evk");
    assert_not_in(&cells, "자료 인쇄");
}

#[test]
fn test_empty_memo_offers_to_write_one() {
    let main = page(&memo_site(""), "/events?m=2026-11&d=2026-11-05&e=70");
    assert_in(&main, r#"<div class="card evk evm"><details><summary>메모 쓰기</summary><form class="evmemo""#);
    // 본문과 연결을 못 읽은 일정(가짜 API 에 없는 번호)은 예전처럼 날짜·시각만 펼친다
    let main = page(&weekly_site(), "/events?m=2026-11&d=2026-11-05&e=70");
    assert_eq!(main.matches(r#"class="evd""#).count(), 1);
    assert_not_in(&main, "evmemo");
    assert_not_in(&main, "evtask");
}

#[test]
fn test_day_list_shows_that_days_tasks() {
    let main = page(&memo_site(""), "/events?m=2026-11&d=2026-11-05&e=70");
    // 할 일만 있는 날(11/7)도 목록에 선다. 구간 앞의 밀린 일과 취소한 일은 두지 않는다
    assert_eq!(
        listed(&main),
        [
            ("11월 5일 목요일", "1개 | 할 일 1"),
            ("11월 7일 토요일", "0개 | 할 일 1"),
            ("11월 10일 화요일", "1개"),
            ("11월 12일 목요일", "1개")
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    let day = caps(&main, r#"<section class="dayl"><h2>11월 7일 토요일"#, "</section>")[0].to_owned();
    assert_in(
        &day,
        r#"<div class="card evk"><details id="done-2026-11-07"><summary>완료 1</summary><ul class="log"><li class="done" data-id="90" tabindex="0"><button type="button" class="tick" data-op="reopen" aria-pressed="true" aria-label="다시 열기"></button><span>장보기</span><span></span></li></ul></details>"#,
    );
    // 남은 일은 접지 않고 그대로 보인다
    let open = caps(&main, r#"<section class="dayl"><h2>11월 5일 목요일"#, "</section>")[0].to_owned();
    assert_in(&open, r#"<ul class="log"><li class="open""#);
    assert_not_in(&open, "<summary>완료");
    assert_not_in(&day, "이날 일정이 없어요");
    assert_not_in(&main, "밀린 일");
    assert_not_in(&main, "접은 일");
}

/// 같은 날에 남은 일과 끝난 일이 섞여 와도(끝난 일이 먼저 와도) 남은 일이 위, 끝난 일은 그 아래 「완료 N」 안이다.
#[test]
fn test_day_list_puts_open_tasks_above_the_done_fold() {
    let task = |id: i64, title: &str, status: &str| {
        json!({"id": id, "title": title, "status": status, "day": "2026-11-07", "done_at": if status == "done" { json!("2026-11-07T02:00:00Z") } else { Value::Null },
               "moves": 0, "left": [], "project": null})
    };
    let more = [task(93, "우유 사기", "todo"), task(94, "빨래", "done"), task(95, "청소", "todo")];
    let main = page(&memo_site_with("", &more), "/events?m=2026-11&d=2026-11-05&e=70");
    let day = caps(&main, r#"<section class="dayl"><h2>11월 7일 토요일"#, "</section>")[0].to_owned();
    assert_in_order(
        &day,
        &[
            r#"<div class="card evk"><ul class="log"><li class="open" data-id="93""#,
            r#"<li class="open" data-id="95""#,
            r#"</ul><details id="done-2026-11-07"><summary>완료 2</summary><ul class="log"><li class="done" data-id="90""#,
            r#"<li class="done" data-id="94""#,
            "</ul></details>",
        ],
    );
    assert_eq!(day.matches(r#"<li class="open""#).count(), 2);
    assert_eq!(day.matches(r#"<li class="done""#).count(), 2);
}

// ---- 주간 보기(시간축)와 달력에서 바로 고치기 ----

fn week_site() -> Site {
    let site = Site::start(week_routes());
    site.clock(CAL_NOW);
    site
}

#[test]
fn test_week_view_has_seven_days_and_a_time_axis() {
    let s = week_site();
    // 주(w)는 그 주의 아무 날이나 받는다. 칸은 월요일부터 일요일까지다
    let main = page(&s, "/events?w=2026-11-05");
    assert_eq!(cell_days(&main), ["2026-11-02", "2026-11-03", "2026-11-04", "2026-11-05", "2026-11-06", "2026-11-07", "2026-11-08"]);
    assert!(s.seen().iter().any(|p| p == "/period?from=2026-11-02&to=2026-11-08"));
    assert_in(&main, r#"<div class="calw wk" aria-hidden="true"><span></span><span>월</span>"#);
    assert_in(&main, r#"<a class="cb" href="/events?w=2026-10-26" aria-label="이전 주">"#);
    assert_in(&main, r#"<h2 class="cm"><span class="cal-lg">2026년 </span>11월 2일 ~ 8일</h2>"#);
    assert_in(&main, r#"<a class="cb" href="/events?w=2026-11-09" aria-label="다음 주">"#);
    assert_in(&main, r#"<a class="cb now" href="/events?w=2026-11-02">오늘</a>"#);
    // 「월」「주」 고르기: 고른 날(오늘)을 그대로 들고 간다
    assert_in(
        &main,
        r#"<span class="calts" role="group" aria-label="보기"><a class="calt" href="/events?m=2026-11&amp;d=2026-11-02">월</a><a class="calt on" href="/events?w=2026-11-02&amp;d=2026-11-02">주</a><a class="calt d3" href="/events?t=2026-11-02&amp;d=2026-11-02">3일</a></span>"#,
    );
    // 시간축은 7시부터 22시 앞까지 열다섯 칸이고, 오늘이 든 주라 오늘이 골라져 있다
    assert_in(&main, r#"<div class="cal wk" data-today="2026-11-02" data-lo="7" data-hi="22"><span class="wkg">종일</span>"#);
    assert_eq!(caps(&main, r#"<div class="wkg hrs" aria-hidden="true">"#, "</div>")[0].matches("<span>").count(), 15);
    assert_in(&main, r#"<div class="wkc today sel" data-day="2026-11-02">"#);
    assert_in(&main, r#"<div class="wkc we" data-day="2026-11-08"></div>"#);
    // 종일 일정은 위 줄의 칸에, 시각 있는 일정은 그날 시간축에 분으로 적혀 놓인다(끝이 없으면 한 시간)
    let top = caps(&main, r#"<div class="cell" data-day="2026-11-05">"#, "</div>")[0].to_owned();
    assert_in(&top, r#"aria-label="11월 5일 목요일, 일정 5개""#);
    assert_in(&top, r#"<a class="ev" href="/events?w=2026-11-02&amp;d=2026-11-05&amp;e=2#ev-2" title="종일 휴가">휴가</a>"#);
    assert_not_in(&top, "치과");
    let col = caps(&main, r#"<div class="wkc" data-day="2026-11-05">"#, "</div>")[0].to_owned();
    assert_not_in(&col, "휴가");
    assert_in(
        &col,
        r#"<a class="ev tv" href="/events?w=2026-11-02&amp;d=2026-11-05&amp;e=3#ev-3" title="09:00 치과" data-s="540" data-e="600" data-c="0" data-n="1"><span class="tm">09:00</span>치과</a>"#,
    );
    // 겹치는 둘은 두 줄로 나란히, 겹치지 않는 일정은 온 너비다
    let lanes: Vec<(String, String)> = caps(&col, r#"data-c=""#, r#"">"#)
        .iter()
        .map(|x| x.split_once(r#"" data-n=""#).unwrap())
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect();
    assert_eq!(lanes, pairs(&[("0", "1"), ("0", "2"), ("1", "2"), ("0", "1")]));
    // 목록은 달 보기와 같고, 줄의 주소는 주 틀을 지킨다
    assert_in(&main, r#"<a class="evt" href="/events?w=2026-11-02&amp;d=2026-11-02&amp;e=1#ev-1">"#);
    assert_eq!(listed(&main)[0], ("11월 2일 월요일".to_owned(), "오늘 | 1개".to_owned()));
    // 달 보기에서는 「주」로 건너간다
    let month = page(&s, "/events?m=2026-11&d=2026-11-05");
    assert_in(
        &month,
        r#"<a class="calt on" href="/events?m=2026-11&amp;d=2026-11-05">월</a><a class="calt" href="/events?w=2026-11-02&amp;d=2026-11-05">주</a>"#,
    );
}

/// 사흘 보기(t)는 주간 보기와 같은 시간축에 그 날부터 사흘만 놓는다. 폰에서 쓰는 틀이고 앞뒤로 사흘씩 넘긴다.
#[test]
fn test_three_day_view_shows_three_days_from_the_given_day() {
    let s = week_site();
    let main = page(&s, "/events?t=2026-11-04&d=2026-11-05");
    assert_eq!(cell_days(&main), ["2026-11-04", "2026-11-05", "2026-11-06"]);
    assert!(s.seen().iter().any(|p| p == "/period?from=2026-11-04&to=2026-11-06"));
    assert_in(&main, r#"<div class="calw wk d3" aria-hidden="true"><span></span><span>수</span><span>목</span><span>금</span></div>"#);
    assert_in(&main, r#"<a class="cb" href="/events?t=2026-11-01" aria-label="이전 3일">"#);
    assert_in(&main, r#"<h2 class="cm"><span class="cal-lg">2026년 </span>11월 4일 ~ 6일</h2>"#);
    assert_in(&main, r#"<a class="cb" href="/events?t=2026-11-07" aria-label="다음 3일">"#);
    assert_in(&main, r#"<a class="cb now" href="/events?t=2026-11-02">오늘</a>"#);
    assert_in(&main, r#"<a class="calt d3 on" href="/events?t=2026-11-04&amp;d=2026-11-05">3일</a>"#);
    assert_in(&main, r#"<div class="cal wk d3" data-today="2026-11-02" data-lo="7" data-hi="22"><span class="wkg">종일</span>"#);
    assert_in(&main, r#"<div class="wkc sel" data-day="2026-11-05">"#);
    assert_in(&main, r#"<a class="ev tv" href="/events?t=2026-11-04&amp;d=2026-11-05&amp;e=3#ev-3" title="09:00 치과""#);
    // 주말에 걸치면 요일 줄도 그 사흘을 따른다
    assert_in(&page(&s, "/events?t=2026-11-07"), r#"<span class="we">토</span><span class="we">일</span><span>월</span></div>"#);
    // 틀은 하나만 고른다. 고른 날은 그 사흘 안이어야 한다
    assert_eq!(s.get("/events?t=2026-11-04&w=2026-11-02").0, 404);
    assert_eq!(s.get("/events?t=2026-11-04&d=2026-11-08").0, 404);
    assert_eq!(s.get("/events?t=nope").0, 404);
}

#[test]
fn test_week_time_axis_grows_only_for_early_or_late_events() {
    let rows = vec![
        ev(21, "새벽 비행기", "2026-11-03", Some("05:30:00"), Some("06:10:00")),
        ev(22, "야간 작업", "2026-11-04", Some("22:30:00"), None),
        ev(23, "짧은 통화", "2026-11-04", Some("10:00:00"), Some("10:05:00")),
    ];
    let mut r = week_routes();
    r.extend(routes([(
        "/period?from=2026-11-02&to=2026-11-08",
        with(&period("2026-11-02", Some("2026-11-08"), None), json!({"events": rows})),
    )]));
    let s = Site::start(r);
    s.clock(CAL_NOW);
    let main = page(&s, "/events?w=2026-11-02");
    // 5시 30분 일정이 있어 5시부터, 22시 30분에 시작해 한 시간이라 24시까지
    assert_in(&main, r#"data-lo="5" data-hi="24""#);
    assert_in(&main, r#"data-s="1350" data-e="1410""#);
    // 아주 짧은 일정은 30분 높이로 그려 글이 보인다
    assert_in(&main, r#"data-s="600" data-e="630""#);
}

#[test]
fn test_week_query_is_checked() {
    let s = week_site();
    // 틀은 하나만, 날짜는 온전해야 하고, 고른 날은 그 주 안이어야 한다
    for path in ["/events?w=2026-11", "/events?w=2026-13-01", "/events?m=2026-11&w=2026-11-02", "/events?w=2026-11-02&d=2026-11-09"] {
        assert_eq!(s.get(path).0, 404, "{path}");
    }
    // 오늘이 없는 주는 고른 날 없이 그 주 월요일부터 잇는다
    let main = page(&s, "/events?w=2026-11-09");
    assert_not_in(&main, r#"class="cell sel""#);
    assert!(s.seen().iter().any(|p| p == "/period?from=2026-11-09&to=2026-12-20"));
}

#[test]
fn test_open_event_is_edited_in_place_with_its_version() {
    let s = week_site();
    for path in ["/events?m=2026-11&d=2026-11-05&e=3", "/events?w=2026-11-02&d=2026-11-05&e=3"] {
        let main = page(&s, path);
        assert!(s.seen().iter().any(|p| p == "/item?id=3"));
        // 펼친 줄은 읽기 전용 줄 대신 항목 화면과 같은 고치는 칸이다. 읽은 판을 실어 다른 곳에서 먼저 바뀌면 서버가 거절한다
        assert_not_in(&main, r#"class="evd""#);
        assert_eq!(main.matches("<form class=\"iedit").count(), 1, "{path}");
        let form = caps(&main, r#"<li id="ev-3" class="on">"#, "</li>")[0].to_owned();
        assert_in(&form, r#"<form class="iedit evq fields" data-id="3" data-version="4" aria-label="일정 수정">"#);
        assert_in(
            &form,
            r#"<label>제목 <button type="button" class="val">치과</button><input type="text" name="title" maxlength="200" value="치과" hidden></label>"#,
        );
        assert_in(
            &form,
            r#"<label>날짜 <button type="button" class="val">11/5(목)</button><input type="date" name="day" value="2026-11-05" hidden></label>"#,
        );
        assert_in(&form, r#"<input type="date" name="end_day" value=""><button type="button" class="clear">비우기</button>"#);
        assert_in(
            &form,
            r#"<label>시작 <button type="button" class="val">09:00</button><input type="time" name="starts" value="09:00" hidden></label>"#,
        );
        assert_in(
            &form,
            r#"<label>끝 <button type="button" class="val empty">없음</button><input type="time" name="ends" value="" hidden></label>"#,
        );
        // 고치는 칸 아래로 메모·할 일 더하기(PR 393)와 「자세히」가 이어진다
        assert_in_order(
            &form,
            &["</form>", r#"<form class="evmemo" data-id="3" data-version="4">"#, r#"<a class="go" href="/item/3">자세히"#],
        );
    }
}

#[test]
fn test_unreadable_or_dropped_event_stays_read_only() {
    for over in [json!({"status": "cancelled"}), json!({"version": null}), json!({"kind": "note"}), json!({"id": 4})] {
        let s = Site::start(put(week_routes(), "/item?id=3", event_item(3, "치과", "2026-11-05", Some("09:00:00"), over.clone())));
        s.clock(CAL_NOW);
        let main = page(&s, "/events?m=2026-11&d=2026-11-05&e=3");
        assert_not_in(&main, "<form class=\"iedit");
        assert_in(&main, r#"<dl class="evd"><dt>날짜</dt><dd>11월 5일 목요일</dd>"#);
    }
    // 항목을 못 읽어도(지워졌거나 API 거절) 달력은 그대로 뜬다
    let main = page(&site(), "/events?m=2026-11&d=2026-11-05&e=3");
    assert_not_in(&main, "<form class=\"iedit");
}

#[test]
fn test_repeat_occurrence_edits_only_title_and_times_in_place() {
    let mut r = weekly_routes();
    let rule = json!({"every": "week", "days": [2, 4], "until": "2026-11-12"});
    r.extend(routes([
        ("/item?id=70", event_item(70, "주간 회의", "2026-11-03", Some("10:00:00"), json!({"ends_at": "11:00:00", "repeat": rule}))),
        ("/links?id=70", json!({"out": [], "in": []})),
    ]));
    let s = Site::start(r);
    s.clock(CAL_NOW);
    let main = page(&s, "/events?m=2026-11&d=2026-11-05&e=70");
    let row = caps(&main, r#"<li id="ev-70-20261105" class="on">"#, "</li>")[0].to_owned();
    // 회차에서는 제목과 시각만 고친다(모든 회차). 날짜 칸은 없다: 규칙의 첫 날짜(11/3)를 옮기면 모든 회차가 밀린다
    assert_in(&row, r#"<form class="iedit evq fields" data-id="70" data-version="4""#);
    assert_in(&row, r#"name="title""#);
    assert_in(&row, r#"<input type="time" name="starts" value="10:00" hidden>"#);
    assert_in(&row, r#"<input type="time" name="ends" value="11:00" hidden>"#);
    assert_not_in(row.split("</form>").next().unwrap(), r#"type="date""#);
    assert_in(&row, r#"<p class="m">제목과 시각은 모든 회차에 적용돼요</p>"#);
    // 규칙은 읽기 전용 줄로 남고, 이 날만 바꾸는 단추가 그대로 있다
    assert_in(&row, r#"</form><dl class="evd"><dt>반복</dt><dd>매주 화목 | 2026-11-12까지</dd></dl><div class="card evk evm">"#);
    assert_in(&row, r#"data-occ="detach" data-id="70" data-day="2026-11-05">이 날만 수정</button>"#);
}

/// `engram-calendar pull` 이 남기는 파일을 둔 화면. 시계는 11월 2일 12시다.
fn outside_site(read_at: &str) -> Site {
    let seventh = json!({"events": [ev(7, "병원 예약", "2026-11-03", Some("14:00:00"), None)]});
    let ahead = with(&period("2026-11-03", Some("2026-12-14"), None), seventh);
    let s = Site::start(put(week_routes(), "/period?from=2026-11-03&to=2026-12-14", ahead));
    s.clock(CAL_NOW);
    let one = |calendar: &str, title: &str, day: &str, end_day: Value, starts: Value, ends: Value| json!({"calendar": calendar, "title": title, "day": day, "end_day": end_day, "starts_at": starts, "ends_at": ends});
    let no = || Value::Null;
    let file = json!({"v": 1, "read_at": read_at, "timezone": "Asia/Seoul", "calendars": ["가족", "개인 | 구글"], "events": [
        one("개인 | 구글", "강의 <1>", "2026-11-03", no(), json!("09:00:00"), json!("10:00:00")),
        one("개인 | 구글", "늦은 회의", "2026-11-04", no(), json!("22:00:00"), json!("24:00:00")),
        one("가족", "여행", "2026-11-05", json!("2026-11-07"), no(), no()),
        one("가족", "지난여름", "2026-08-01", no(), no(), no()),
        // Engram 에도 있는 일정(7번). Engram 것만 한 번 보인다
        one("가족", "병원 예약", "2026-11-03", no(), json!("14:00:00"), json!("15:00:00")),
    ]});
    let state = s.screen.work.join("state");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("calendar.json"), file.to_string()).unwrap();
    s
}

#[test]
fn test_outside_events_show_in_the_month_and_the_list() {
    let s = outside_site("2026-11-02T11:50:00+09:00");
    let main = page(&s, "/events?m=2026-11&d=2026-11-03");
    // 그날 칸에 시작 시각 차례로 섞이고, 누르면 그날 목록으로만 간다
    let cell = caps(&main, r#"<div class="cell sel" data-day="2026-11-03">"#, "</div>")[0];
    assert_in(
        cell,
        r#"<a class="ev ca2" href="/events?m=2026-11&amp;d=2026-11-03" title="09:00~10:00 강의 &lt;1&gt; | 개인 | 구글"><span class="tm">09:00</span>강의 &lt;1&gt;</a><a class="ev" "#,
    );
    assert_in(cell, r#"<span class="dots" aria-hidden="true"><i class="ca2"></i><i></i></span>"#);
    // 목록 줄은 읽기만 한다: 달력 이름과 점이 있고 링크, 고치는 칸, 번호가 없다
    assert_in(
        &main,
        r#"<li><div class="evt ro"><span class="tm">09:00~10:00</span><span>강의 &lt;1&gt;<span class="evspan evc"><i class="ca2"></i>개인 | 구글</span></span></div></li><li id="ev-7">"#,
    );
    assert!(listed(&main).contains(&("11월 3일 화요일".to_owned(), "내일 | 2개".to_owned())), "{:?}", listed(&main));
    assert_not_in(&main, "병원 예약<span class=\"evspan evc\">");
    // 여러 날 일정은 걸친 칸마다 이어진다
    assert_in(&main, r#"<a class="ev ca1 cr" href="/events?m=2026-11&amp;d=2026-11-05""#);
    assert_in(&main, r#"<a class="ev ca1 cl cr" href="/events?m=2026-11&amp;d=2026-11-06""#);
    assert_in(&main, r#"<a class="ev ca1 cl" href="/events?m=2026-11&amp;d=2026-11-07""#);
    assert_not_in(&main, "지난여름");
    assert_not_in(&main, "외부 달력");
}

#[test]
fn test_outside_event_until_midnight_fills_the_time_axis() {
    let s = outside_site("2026-11-02T11:50:00+09:00");
    let week = page(&s, "/events?w=2026-11-02");
    assert_in(
        &week,
        r#"<a class="ev tv ca2" href="/events?w=2026-11-02&amp;d=2026-11-04" title="22:00~24:00 늦은 회의 | 개인 | 구글" data-s="1320" data-e="1440""#,
    );
}

#[test]
fn test_outside_calendar_says_when_it_is_late() {
    let s = outside_site("2026-11-02T08:30:00+09:00");
    let main = page(&s, "/events");
    assert_in(
        &main,
        r#"<p class="unread" role="status">외부 달력을 11월 2일 08:30부터 읽지 못했어요. <a href="/schedule">예약 작업</a></p>"#,
    );
    std::fs::write(s.screen.work.join("state").join("calendar.json"), "{").unwrap();
    let main = page(&s, "/events");
    assert_in(&main, r#"<p class="unread" role="status">외부 달력을 읽지 못했어요. <a href="/schedule">예약 작업</a></p>"#);
    assert_in(&main, r#"<span>주간 회의</span>"#);
}
