//! 일정 구독(`/calendar.ics`). 가짜 API 와 시험 시계(`CAL_NOW`)를 쓴다. 글의 모양은 `src/ics.rs` 의 단위 시험이 본다.

mod common;

use common::pages::*;
use common::with;
use engram_testkit::json;

/// 시계가 2026-11-02 일 때 읽는 아홉 구간의 첫날. 42일씩 이어진다.
const STARTS: [&str; 9] =
    ["2026-09-21", "2026-11-02", "2026-12-14", "2027-01-25", "2027-03-08", "2027-04-19", "2027-05-31", "2027-07-12", "2027-08-23"];
const ENDS: [&str; 9] =
    ["2026-11-01", "2026-12-13", "2027-01-24", "2027-03-07", "2027-04-18", "2027-05-30", "2027-07-11", "2027-08-22", "2027-10-03"];

fn window(k: usize) -> String {
    format!("/period?from={}&to={}", STARTS[k], ENDS[k])
}

fn feed_routes() -> Routes {
    let mut r = routes((0..9).map(|k| (window(k), period(STARTS[k], Some(ENDS[k]), Some("2026-11-02")))));
    let trip = |n: i64, on: &str| {
        with(
            &ev(8, "여행", "2026-12-12", Some("15:00:00"), Some("11:00:00")),
            json!({"end_day": "2026-12-15", "on": on, "nth": n, "of": 4}),
        )
    };
    // 반복 일정(055): 회차마다 한 줄이 오고 구간마다 또 온다
    let weekly = |day: &str| {
        with(
            &ev(9, "운동", day, Some("07:00:00"), Some("08:00:00")),
            json!({"first": "2026-10-28", "repeat": {"every": "week", "days": [1, 3], "until": "2026-12-16", "skip": ["2026-11-04"]}}),
        )
    };
    let nov = with(
        &period(STARTS[1], Some(ENDS[1]), None),
        json!({"events": ([events(), vec![trip(1, "2026-12-12"), trip(2, "2026-12-13"), weekly("2026-11-02"), weekly("2026-11-09")]].concat())}),
    );
    let dec = with(
        &period(STARTS[2], Some(ENDS[2]), None),
        json!({"events": [trip(3, "2026-12-14"), trip(4, "2026-12-15"), weekly("2026-12-14"), weekly("2026-12-16")]}),
    );
    let old =
        with(&period(STARTS[0], Some(ENDS[0]), None), json!({"events": [ev(6, "지난달 끝 일정", "2026-10-28", Some("15:00:00"), None)]}));
    r.insert(window(0), (200, old));
    r.insert(window(1), (200, nov));
    r.insert(window(2), (200, dec));
    r
}

fn site() -> Site {
    let site = Site::start(feed_routes());
    site.clock(CAL_NOW);
    site
}

#[test]
fn test_feed_lists_each_event_once_with_only_title_and_time() {
    let s = site();
    for local in [true, false] {
        s.clear_seen();
        let headers: &[(&str, &str)] = if local { &[] } else { &[("Host", MAGICDNS)] };
        let r = s.send("/calendar.ics", local, "GET", headers);
        assert_eq!(r.status, 200);
        assert_eq!(r.header("Content-Type"), Some("text/calendar; charset=utf-8"));
        assert_eq!(r.header("Cache-Control"), Some("no-store"));
        assert_eq!(r.header("X-Content-Type-Options"), Some("nosniff"));
        let text = r.text();
        assert!(text.starts_with("BEGIN:VCALENDAR\r\n") && text.ends_with("END:VCALENDAR\r\n"));
        // 일정 7개(10/28 것은 두 구간에 걸쳐 와도 한 번)와 여러 날 일정 1개, 반복 일정 1개(회차 4줄이 와도 하나)
        assert_eq!(text.matches("BEGIN:VEVENT").count(), 9, "{text}");
        assert_in(
            &text,
            "UID:engram-9-20261028@engram\r\nDTSTAMP:20261102T030000Z\r\nDTSTART;TZID=Asia/Seoul:20261028T070000\r\nDTEND;TZID=Asia/Seoul:20261028T080000\r\nRRULE:FREQ=WEEKLY;UNTIL=20261216T145959Z;WKST=MO;BYDAY=MO,WE\r\nEXDATE;TZID=Asia/Seoul:20261104T070000\r\nSUMMARY:운동\r\n",
        );
        assert_in(
            &text,
            "UID:engram-1-20261102@engram\r\nDTSTAMP:20261102T030000Z\r\nDTSTART;TZID=Asia/Seoul:20261102T100000\r\nDTEND;TZID=Asia/Seoul:20261102T110000\r\nSUMMARY:주간 회의\r\n",
        );
        assert_in(&text, "DTSTART;VALUE=DATE:20261105\r\nDTEND;VALUE=DATE:20261106\r\nSUMMARY:휴가\r\n");
        assert_in(
            &text,
            "UID:engram-8-20261212@engram\r\nDTSTAMP:20261102T030000Z\r\nDTSTART;TZID=Asia/Seoul:20261212T150000\r\nDTEND;TZID=Asia/Seoul:20261215T110000\r\nSUMMARY:여행\r\n",
        );
        // 읽기는 /period 아홉 번뿐이다
        let mut seen = s.seen();
        seen.sort();
        let mut want: Vec<String> = (0..9).map(window).collect();
        want.sort();
        assert_eq!(seen, want);
    }
}

#[test]
fn test_feed_passes_the_same_gates_as_pages_and_never_writes() {
    let s = site();
    for local in [true, false] {
        assert_eq!(s.send("/calendar.ics", local, "GET", &[("Host", "evil.example")]).status, 403);
        assert_eq!(s.send("/calendar.ics", local, "GET", &[("Origin", "http://evil.example")]).status, 403);
    }
    s.clear_seen();
    assert_eq!(s.send("/calendar.ics", true, "POST", &[]).status, 404);
    assert_eq!(s.send("/calendar.ics", false, "POST", &[]).status, 403);
    assert_eq!(s.send("/calendar.ics", true, "PUT", &[]).status, 501);
    assert!(s.seen().is_empty(), "{:?}", s.seen());
}

#[test]
fn test_api_failure_is_502_not_a_partial_feed() {
    let mut r = feed_routes();
    r.remove(&window(7));
    let s = Site::start(r);
    s.clock(CAL_NOW);
    let got = s.fetch("/calendar.ics");
    assert_eq!((got.status, got.text().as_str()), (502, "api"));
}
