//! 일정 구독(`/calendar.ics`). 폰 캘린더가 읽어 가는 읽기 전용 iCalendar(RFC 5545) 글이다.
//! 화면 크레이트 밖에 있어, 그 주소를 맡은 화면(옛 화면, 뒤에는 새 화면)이 [`calendar`] 하나만 같은 길에 달면 된다.
//! 다는 쪽이 지킬 것: 다른 GET 과 같은 문(Host·Origin, tailnet 대역)을 지난 뒤에만 부르고, 답 머리는 [`CONTENT_TYPE`]·[`DISPOSITION`],
//! 저장하지 않게(no-store) 한다. API 를 못 읽으면(`Stop::Api`) 502 다. 토큰은 받지 않는다(같은 문으로 열리는 /events 가 이미 보여 주는 것뿐).
//!
//! 담는 것은 일정의 제목·날짜·시각뿐이다. 본문·태그·프로젝트·할 일·노트는 넣지 않는다.
//! 일정은 화면 달력과 같은 `/period` 로 읽는다. 여러 날 일정은 걸친 날마다 줄이 오므로 하나로 묶는다.
//! 시각은 그 일정의 시간대(`tz`, 056) 벽시계로 적는다. 값이 없으면 `Asia/Seoul` 이고 그 시간대 정의(VTIMEZONE)를 함께 싣는다.
//! 다른 시간대는 이름(`TZID=America/Los_Angeles`)만 적는다. 이 서버에는 시간대 자료가 없어 정의를 만들 수 없고,
//! 폰·구글 캘린더는 IANA 이름을 자기 자료로 읽는다. 그 일정의 반복 끝(UNTIL)은 API 가 UTC 로 바꿔 준 값(`until_utc`)을 쓴다.
//!
//! 반복 일정(055)은 회차마다 줄이 오지만 일정 하나(VEVENT)에 규칙(RRULE)으로 싣는다. 「이 날만」 뺀 날은 EXDATE 다.
//! 「이 날만 따로 고친」 회차는 저장부터 한 번짜리 일정이라(그 날은 뺀 날) 따로 한 일정으로 나간다.
//! 규칙을 못 읽으면 예전처럼 구간 안의 회차를 하나씩 싣는다.

pub mod repeat;

use std::collections::{HashMap, HashSet};
use std::thread;

use engram_base::date::{Date, Stamp};
use engram_base::v::{R, Value, at, crash, get, int_of, items, s_of, truthy};

use crate::repeat::{Rule, skipped};

/// 답의 Content-Type.
pub const CONTENT_TYPE: &str = "text/calendar; charset=utf-8";
/// 답의 Content-Disposition. 폰이 받는 파일 이름이다.
pub const DISPOSITION: &str = "inline; filename=\"engram.ics\"";

/// API 읽기(`GET` 경로 -> 답). 화면이 자기 API 연결로 넘긴다.
pub type Get<'a> = &'a (dyn Fn(&str) -> R<Value> + Sync);

/// `/period` 가 한 번에 주는 날 수.
const WINDOW_DAYS: i64 = 42;
/// 오늘 앞 한 구간(6주)과 뒤 여덟 구간(48주)을 싣는다.
const WINDOWS_BACK: i64 = 1;
const WINDOWS: i64 = 9;
/// 시각 일정은 30분 전, 종일 일정은 그날 09:00 에 알린다. 폰의 구독 설정에서 「알림 제거」로 끌 수 있다.
const ALARM_TIMED: &str = "-PT30M";
const ALARM_ALL_DAY: &str = "PT9H";
const TZID: &str = engram_base::zone::HOME;
const LINE_OCTETS: usize = 75;

/// 읽을 구간들. 서로 겹치지 않고 이어진다.
pub fn windows(today: Date) -> Vec<(Date, Date)> {
    (0..WINDOWS)
        .map(|k| {
            let lo = today.plus((k - WINDOWS_BACK) * WINDOW_DAYS);
            (lo, lo.plus(WINDOW_DAYS - 1))
        })
        .collect()
}

/// `HH:MM` 또는 `HH:MM:SS…` 의 시와 분.
fn hm(v: &Value) -> Option<(u32, u32)> {
    let Value::Str(s) = v else { return None };
    let b = s.as_bytes();
    if b.len() < 5 || b[2] != b':' || (b.len() > 5 && b[5] != b':') || ![0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit()) {
        return None;
    }
    let n = |i: usize| u32::from(b[i] - b'0') * 10 + u32::from(b[i + 1] - b'0');
    (n(0) < 24 && n(3) < 60).then(|| (n(0), n(3)))
}

fn ymd(d: Date) -> String {
    format!("{:04}{:02}{:02}", d.y, d.m, d.d)
}

fn at_time(d: Date, (h, m): (u32, u32)) -> String {
    format!("{}T{h:02}{m:02}00", ymd(d))
}

/// TEXT 값. 줄바꿈은 `\n`, 나머지 제어 글자는 뺀다.
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// 한 줄을 75옥텟에서 접어 CRLF 로 끝낸다. 글자 가운데서 끊지 않는다.
fn push(out: &mut String, line: &str) {
    let mut used = 0;
    for c in line.chars() {
        if used + c.len_utf8() > LINE_OCTETS {
            out.push_str("\r\n ");
            used = 1;
        }
        out.push(c);
        used += c.len_utf8();
    }
    out.push_str("\r\n");
}

/// 일정 하나의 시작·끝 줄과 종일 여부. 끝이 시작보다 늦지 않은 옛 값은 끝을 적지 않는다.
fn span(day: Date, end_day: Date, start: Option<(u32, u32)>, end: Option<(u32, u32)>, tz: &str) -> (Vec<String>, bool) {
    let many = end_day > day;
    if start.is_none() && !(many && end.is_some()) {
        return (vec![format!("DTSTART;VALUE=DATE:{}", ymd(day)), format!("DTEND;VALUE=DATE:{}", ymd(end_day.plus(1)))], true);
    }
    let from = at_time(day, start.unwrap_or((0, 0)));
    let to = match end {
        Some(t) => at_time(end_day, t),
        // 끝 시각이 없는 여러 날 일정은 끝 날을 다 쓴다
        None if many => at_time(end_day.plus(1), (0, 0)),
        None => String::new(),
    };
    let mut lines = vec![format!("DTSTART;TZID={tz}:{from}")];
    if to > from {
        lines.push(format!("DTEND;TZID={tz}:{to}"));
    }
    (lines, false)
}

/// `/period` 줄의 `repeat` 을 규칙으로. 모르는 모양이면 None(회차를 하나씩 싣는다).
fn rule_of(v: &Value) -> Option<Rule> {
    let Value::Dict(m) = v else { return None };
    let num = |k: &str, max: u32| match m.get(k) {
        None | Some(Value::Null) => Some(None),
        Some(Value::Int(n)) => n.parse::<u32>().ok().filter(|n| (1..=max).contains(n)).map(Some),
        Some(_) => None,
    };
    let every = match m.get("every") {
        Some(Value::Str(s)) => ["day", "week", "month", "year"].into_iter().find(|e| e == s)?,
        _ => return None,
    };
    let days = match m.get("days") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::List(l)) => l
            .iter()
            .map(|d| if let Value::Int(n) = d { n.parse::<u32>().ok().filter(|n| (1..=7).contains(n)) } else { None })
            .collect::<Option<_>>()?,
        Some(_) => return None,
    };
    let until = match m.get("until") {
        None | Some(Value::Null) => None,
        Some(Value::Str(s)) => Some(Date::parse(s)?),
        Some(_) => return None,
    };
    let (interval, count) = (num("interval", 99)?.unwrap_or(1), num("count", 999)?);
    if (every != "week" && !days.is_empty()) || (until.is_some() && count.is_some()) {
        return None;
    }
    Some(Rule { every, interval, days, until, count })
}

/// 첫 회차의 날. 요일을 고른 매주 반복은 첫 날짜가 그 요일이 아닐 수 있고, 그때 첫 날짜는 회차가 아니다.
/// 주는 월요일에 시작하고 첫 날짜가 든 주부터 `interval` 주마다 센다(`core.event_starts` 와 같다).
fn first_start(first: Date, r: &Rule) -> Date {
    if r.days.is_empty() {
        return first;
    }
    let dow = i64::from(first.weekday());
    (0..7 * (i64::from(r.interval) + 1))
        .find(|k| ((k + dow) / 7) % i64::from(r.interval) == 0 && r.days.contains(&(((k + dow) % 7) as u32 + 1)))
        .map_or(first, |k| first.plus(k))
}

/// 규칙 줄. `start` 는 첫 회차의 날이다. 끝 날짜는 그날까지라, 시각 일정이면 그날 23:59:59 KST 를 UTC 로 적는다.
/// 다른 시간대의 일정이면 그 시간대로 그날 23:59:59 인 `until_utc` 를 적는다.
/// 매달·매년은 날짜를 적어, 그 날이 없는 달(31일, 2월 29일)을 건너뛰게 한다.
fn rrule(r: &Rule, start: Date, all_day: bool, until_utc: Option<&str>) -> String {
    const BYDAY: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    let freq = match r.every {
        "day" => "DAILY",
        "week" => "WEEKLY",
        "month" => "MONTHLY",
        _ => "YEARLY",
    };
    let mut out = format!("RRULE:FREQ={freq}");
    if r.interval > 1 {
        out.push_str(&format!(";INTERVAL={}", r.interval));
    }
    match (r.until, r.count) {
        (Some(u), _) if all_day => out.push_str(&format!(";UNTIL={}", ymd(u))),
        (Some(_), _) if until_utc.is_some() => out.push_str(&format!(";UNTIL={}", until_utc.unwrap_or_default())),
        (Some(u), _) => out.push_str(&format!(";UNTIL={}T145959Z", ymd(u))),
        (None, Some(n)) => out.push_str(&format!(";COUNT={n}")),
        (None, None) => {}
    }
    match r.every {
        "week" => {
            out.push_str(";WKST=MO");
            if !r.days.is_empty() {
                let days: Vec<&str> = r.days.iter().map(|d| BYDAY[*d as usize - 1]).collect();
                out.push_str(&format!(";BYDAY={}", days.join(",")));
            }
        }
        "month" => out.push_str(&format!(";BYMONTHDAY={}", start.d)),
        "year" => out.push_str(&format!(";BYMONTH={};BYMONTHDAY={}", start.m, start.d)),
        _ => {}
    }
    out
}

/// 일정의 시간대 이름. 없거나 모양이 어긋나면 집 시간대다.
fn tz_of(ev: &Value) -> R<&str> {
    Ok(match get(ev, "tz")? {
        Value::Str(z) if engram_base::zone::shaped(z) => z.as_str(),
        _ => TZID,
    })
}

/// `/period` 가 준 `until_utc`(`YYYYMMDDTHHMMSSZ`). 집 시간대 일정에는 없다.
fn until_of(ev: &Value) -> R<Option<&str>> {
    Ok(match get(ev, "until_utc")? {
        Value::Str(u)
            if u.len() == 16
                && u.bytes().enumerate().all(|(i, b)| match i {
                    8 => b == b'T',
                    15 => b == b'Z',
                    _ => b.is_ascii_digit(),
                }) =>
        {
            Some(u.as_str())
        }
        _ => None,
    })
}

/// 싣는 일정 하나. 반복 일정이면 `rule` 이 있고 `day` 는 첫 회차의 날이다.
struct Entry<'a> {
    day: Date,
    id: String,
    uid_day: Date,
    ev: &'a Value,
    /// 걸친 날 수 - 1.
    span: i64,
    rule: Option<(Rule, Vec<Date>)>,
}

/// 구독 글 전체. `today` 부터 [`windows`] 의 구간을 `/period` 로 읽는다. 구간을 셋씩 나눠 함께 읽어 API 에 한꺼번에 몰리지 않게 한다.
/// 셋 중 하나라도 못 읽으면 넣은 순서로 첫 실패를 올린다.
pub fn calendar(get: Get<'_>, today: Date, now: Stamp) -> R<String> {
    let mut got = Vec::new();
    for part in windows(today).chunks(3) {
        let done: Vec<R<Value>> = thread::scope(|s| {
            let running: Vec<_> = part
                .iter()
                .map(|(lo, hi)| thread::Builder::new().spawn_scoped(s, move || get(&format!("/period?from={lo}&to={hi}"))))
                .collect();
            running
                .into_iter()
                .map(|h| {
                    let h = h.map_err(|ex| crash(format!("RuntimeError: {ex}")))?;
                    h.join().map_err(|_| crash("RuntimeError: thread"))?
                })
                .collect()
        });
        for one in done {
            got.push(one?);
        }
    }
    feed(&got.iter().collect::<Vec<_>>(), now)
}

/// `/period` 답들의 일정을 iCalendar 글로. 같은 일정의 줄(여러 날, 구간 경계)은 `(id, 시작 날)` 로 하나만 남긴다.
/// 반복 일정은 회차가 몇 줄이 오든 일정 하나다.
pub fn feed(periods: &[&Value], now: Stamp) -> R<String> {
    let utc = Stamp { micros: now.micros - 9 * 3600 * 1_000_000 }.kst();
    let stamp = format!("{}T{:02}{:02}{:02}Z", ymd(utc.date), utc.h, utc.mi, utc.s);
    let mut seen = HashSet::new();
    let mut series: HashMap<String, Option<Rule>> = HashMap::new();
    let mut rows = Vec::new();
    for p in periods {
        for ev in items(at(p, "events")?)? {
            let (id, day) = (int_of(at(ev, "id")?)?, Date::of(s_of(at(ev, "day")?)?)?);
            let end_day = get(ev, "end_day")?;
            let span = if truthy(end_day) { Date::of(s_of(end_day)?)?.since(day).max(0) } else { 0 };
            let repeat = get(ev, "repeat")?;
            if truthy(repeat) {
                let known = series.contains_key(&id);
                if let Some(rule) = series.entry(id.clone()).or_insert_with(|| rule_of(repeat)) {
                    if !known {
                        let first = get(ev, "first")?;
                        let first = if truthy(first) { Date::of(s_of(first)?)? } else { day };
                        let start = first_start(first, rule);
                        let mut skip: Vec<Date> = skipped(repeat).iter().filter_map(|d| Date::parse(d)).filter(|d| *d >= start).collect();
                        skip.sort_unstable();
                        skip.dedup();
                        rows.push(Entry { day: start, id, uid_day: first, ev, span, rule: Some((rule.clone(), skip)) });
                    }
                    continue;
                }
            }
            if seen.insert((id.clone(), day.ordinal())) {
                rows.push(Entry { day, id, uid_day: day, ev, span, rule: None });
            }
        }
    }
    rows.sort_by(|a, b| (a.day, a.id.len(), &a.id).cmp(&(b.day, b.id.len(), &b.id)));
    let mut out = String::new();
    for line in [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//Engram//statuspage//KO",
        "CALSCALE:GREGORIAN",
        "METHOD:PUBLISH",
        "X-WR-CALNAME:Engram",
        "X-WR-TIMEZONE:Asia/Seoul",
        "REFRESH-INTERVAL;VALUE=DURATION:PT1H",
        "X-PUBLISHED-TTL:PT1H",
        "BEGIN:VTIMEZONE",
        "TZID:Asia/Seoul",
        "BEGIN:STANDARD",
        "DTSTART:19700101T000000",
        "TZOFFSETFROM:+0900",
        "TZOFFSETTO:+0900",
        "TZNAME:KST",
        "END:STANDARD",
        "END:VTIMEZONE",
    ] {
        push(&mut out, line);
    }
    for Entry { day, id, uid_day, ev, span: days, rule } in rows {
        let start = hm(get(ev, "starts_at")?);
        let tz = tz_of(ev)?;
        let (lines, all_day) = span(day, day.plus(days), start, hm(get(ev, "ends_at")?), tz);
        let title = text(s_of(at(ev, "title")?)?);
        push(&mut out, "BEGIN:VEVENT");
        push(&mut out, &format!("UID:engram-{id}-{}@engram", ymd(uid_day)));
        push(&mut out, &format!("DTSTAMP:{stamp}"));
        for line in lines {
            push(&mut out, &line);
        }
        if let Some((rule, skip)) = rule {
            push(&mut out, &rrule(&rule, day, all_day, if tz == TZID { None } else { until_of(ev)? }));
            for d in skip {
                push(
                    &mut out,
                    &if all_day {
                        format!("EXDATE;VALUE=DATE:{}", ymd(d))
                    } else {
                        format!("EXDATE;TZID={tz}:{}", at_time(d, start.unwrap_or((0, 0))))
                    },
                );
            }
        }
        push(&mut out, &format!("SUMMARY:{title}"));
        push(&mut out, "TRANSP:OPAQUE");
        push(&mut out, "BEGIN:VALARM");
        push(&mut out, "ACTION:DISPLAY");
        push(&mut out, &format!("DESCRIPTION:{title}"));
        push(&mut out, &format!("TRIGGER:{}", if all_day { ALARM_ALL_DAY } else { ALARM_TIMED }));
        push(&mut out, "END:VALARM");
        push(&mut out, "END:VEVENT");
    }
    push(&mut out, "END:VCALENDAR");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use engram_core::json::loads;

    use super::*;

    fn day(s: &str) -> Date {
        Date::of(s).unwrap()
    }

    fn made(events: &str) -> String {
        let p = loads(&format!(r#"{{"events": {events}}}"#)).unwrap();
        // 2026-11-24T06:00:00Z
        feed(&[&p], Stamp { micros: 1_795_500_000 * 1_000_000 }).unwrap()
    }

    fn event(ics: &str, n: usize) -> Vec<&str> {
        let body = ics.split("BEGIN:VEVENT\r\n").nth(n + 1).unwrap().split("END:VEVENT").next().unwrap();
        body.split("\r\n").filter(|l| l.starts_with("DT") && !l.starts_with("DTSTAMP") || l.starts_with("TRIGGER")).collect()
    }

    /// 반복 일정 하나의 회차 줄들(`days`)로 만든 글에서 UID·시작·끝·규칙·뺀 날·알림 줄.
    fn series(first: &str, days: &[&str], repeat: &str, time: &str, more: &str) -> Vec<String> {
        let rows: Vec<String> = days
            .iter()
            .map(|d| format!(r#"{{"id": 7, "title": "반복", "day": "{d}", "first": "{first}", "repeat": {repeat}, {time}{more}}}"#))
            .collect();
        let ics = made(&format!("[{}]", rows.join(",")));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 1, "{ics}");
        assert_eq!(ics.matches("BEGIN:VALARM").count(), 1, "{ics}");
        let keep = ["UID", "DTSTART", "DTEND", "RRULE", "EXDATE", "TRIGGER"];
        ics.split("\r\n")
            .skip_while(|l| *l != "BEGIN:VEVENT")
            .filter(|l| keep.iter().any(|k| l.starts_with(k)))
            .map(str::to_owned)
            .collect()
    }

    const TIMED: &str = r#""starts_at": "10:00:00", "ends_at": "11:00:00""#;
    const ALL_DAY: &str = r#""starts_at": null, "ends_at": null"#;

    #[test]
    fn repeating_event_is_one_event_with_a_rule() {
        // 회차가 몇 줄이 오든, 어느 회차가 먼저 오든 첫 날짜에서 시작하는 일정 하나다
        assert_eq!(
            series("2026-11-02", &["2026-11-16", "2026-11-09", "2026-11-23"], r#"{"every": "week"}"#, TIMED, ""),
            [
                "UID:engram-7-20261102@engram",
                "DTSTART;TZID=Asia/Seoul:20261102T100000",
                "DTEND;TZID=Asia/Seoul:20261102T110000",
                "RRULE:FREQ=WEEKLY;WKST=MO",
                "TRIGGER:-PT30M",
            ]
        );
    }

    #[test]
    fn rule_strings_by_kind() {
        let rule = |first: &str, repeat: &str, time: &str| {
            series(first, &[first], repeat, time, "").into_iter().find(|l| l.starts_with("RRULE")).unwrap()
        };
        assert_eq!(rule("2026-11-02", r#"{"every": "day"}"#, ALL_DAY), "RRULE:FREQ=DAILY");
        assert_eq!(rule("2026-11-02", r#"{"every": "day", "interval": 3, "count": 10}"#, TIMED), "RRULE:FREQ=DAILY;INTERVAL=3;COUNT=10");
        assert_eq!(
            rule("2026-11-02", r#"{"every": "week", "interval": 2, "days": [1, 3, 7]}"#, TIMED),
            "RRULE:FREQ=WEEKLY;INTERVAL=2;WKST=MO;BYDAY=MO,WE,SU"
        );
        // 끝 날짜는 그날까지다. 시각 일정은 그날 23:59:59 KST 를 UTC 로, 종일 일정은 날짜로 적는다
        assert_eq!(
            rule("2026-11-02", r#"{"every": "week", "until": "2026-12-31"}"#, TIMED),
            "RRULE:FREQ=WEEKLY;UNTIL=20261231T145959Z;WKST=MO"
        );
        assert_eq!(rule("2026-11-02", r#"{"every": "week", "until": "2026-12-31"}"#, ALL_DAY), "RRULE:FREQ=WEEKLY;UNTIL=20261231;WKST=MO");
        // 매달·매년은 날짜를 적어 그 날이 없는 달을 건너뛴다
        assert_eq!(rule("2026-01-31", r#"{"every": "month"}"#, TIMED), "RRULE:FREQ=MONTHLY;BYMONTHDAY=31");
        assert_eq!(
            rule("2026-01-31", r#"{"every": "month", "interval": 2, "count": 5}"#, ALL_DAY),
            "RRULE:FREQ=MONTHLY;INTERVAL=2;COUNT=5;BYMONTHDAY=31"
        );
        assert_eq!(rule("2024-02-29", r#"{"every": "year"}"#, ALL_DAY), "RRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=29");
        assert_eq!(
            rule("2024-12-25", r#"{"every": "year", "interval": 2}"#, TIMED),
            "RRULE:FREQ=YEARLY;INTERVAL=2;BYMONTH=12;BYMONTHDAY=25"
        );
    }

    #[test]
    fn skipped_days_become_exdates_in_the_shape_of_the_start() {
        let skip = r#"{"every": "day", "skip": ["2026-11-05", "2026-11-03", "2026-11-03"]}"#;
        assert_eq!(
            series("2026-11-02", &["2026-11-02"], skip, TIMED, "")[4..6],
            ["EXDATE;TZID=Asia/Seoul:20261103T100000", "EXDATE;TZID=Asia/Seoul:20261105T100000"]
        );
        assert_eq!(
            series("2026-11-02", &["2026-11-02"], skip, ALL_DAY, ""),
            [
                "UID:engram-7-20261102@engram",
                "DTSTART;VALUE=DATE:20261102",
                "DTEND;VALUE=DATE:20261103",
                "RRULE:FREQ=DAILY",
                "EXDATE;VALUE=DATE:20261103",
                "EXDATE;VALUE=DATE:20261105",
                "TRIGGER:PT9H",
            ]
        );
    }

    #[test]
    fn weekly_days_start_on_the_first_real_occurrence() {
        // 2026-11-05 는 목요일. 월·수 반복이면 첫 회차는 다음 주 월요일이고, 격주면 그 주는 쉬는 주라 2주 뒤 월요일이다
        let start = |repeat: &str| series("2026-11-05", &["2026-11-23"], repeat, ALL_DAY, "")[..2].to_vec();
        assert_eq!(
            start(r#"{"every": "week", "days": [1, 3], "count": 4}"#),
            ["UID:engram-7-20261105@engram", "DTSTART;VALUE=DATE:20261109"]
        );
        assert_eq!(start(r#"{"every": "week", "interval": 2, "days": [1, 3]}"#)[1], "DTSTART;VALUE=DATE:20261116");
        // 같은 주의 뒤 요일은 그 주에 온다
        assert_eq!(start(r#"{"every": "week", "interval": 2, "days": [1, 6]}"#)[1], "DTSTART;VALUE=DATE:20261107");
        assert_eq!(start(r#"{"every": "week", "days": [4]}"#)[1], "DTSTART;VALUE=DATE:20261105");
        // 첫 회차보다 앞선 뺀 날은 적지 않는다
        let got =
            series("2026-11-05", &["2026-11-09"], r#"{"every": "week", "days": [1], "skip": ["2026-11-05", "2026-11-16"]}"#, ALL_DAY, "");
        assert_eq!(got.iter().filter(|l| l.starts_with("EXDATE")).collect::<Vec<_>>(), ["EXDATE;VALUE=DATE:20261116"]);
    }

    #[test]
    fn event_in_another_zone_keeps_its_wall_clock() {
        // 시간대가 있는 일정은 그 시간대 이름으로 벽시계 그대로 싣는다. 종일 일정은 시간대와 상관없다
        let ics = made(
            r#"[{"id": 1, "title": "LA 저녁", "day": "2026-12-01", "starts_at": "19:00:00", "ends_at": "21:00:00", "tz": "America/Los_Angeles"},
            {"id": 2, "title": "종일", "day": "2026-12-01", "starts_at": null, "ends_at": null, "tz": "America/Los_Angeles"},
            {"id": 3, "title": "서울", "day": "2026-12-01", "starts_at": "10:00:00", "ends_at": null},
            {"id": 4, "title": "틀린 이름", "day": "2026-12-01", "starts_at": "11:00:00", "ends_at": null, "tz": "x:\r\nBEGIN"}]"#,
        );
        assert_eq!(
            event(&ics, 0),
            ["DTSTART;TZID=America/Los_Angeles:20261201T190000", "DTEND;TZID=America/Los_Angeles:20261201T210000", "TRIGGER:-PT30M"]
        );
        assert_eq!(event(&ics, 1), ["DTSTART;VALUE=DATE:20261201", "DTEND;VALUE=DATE:20261202", "TRIGGER:PT9H"]);
        assert_eq!(event(&ics, 2), ["DTSTART;TZID=Asia/Seoul:20261201T100000", "TRIGGER:-PT30M"]);
        assert_eq!(event(&ics, 3), ["DTSTART;TZID=Asia/Seoul:20261201T110000", "TRIGGER:-PT30M"]);
        // 정의(VTIMEZONE)는 집 시간대 하나뿐이다
        assert_eq!(ics.matches("BEGIN:VTIMEZONE").count(), 1);

        // 반복의 끝은 API 가 준 UTC 값, 뺀 날은 그 시간대 벽시계다. 값이 없거나 어긋나면 예전 계산으로 돌아간다
        let la = r#", "tz": "America/Los_Angeles", "until_utc": "20261206T075959Z""#;
        let rule = r#"{"every": "day", "until": "2026-12-05", "skip": ["2026-12-03"]}"#;
        assert_eq!(
            series("2026-12-01", &["2026-12-01", "2026-12-02"], rule, TIMED, la),
            [
                "UID:engram-7-20261201@engram",
                "DTSTART;TZID=America/Los_Angeles:20261201T100000",
                "DTEND;TZID=America/Los_Angeles:20261201T110000",
                "RRULE:FREQ=DAILY;UNTIL=20261206T075959Z",
                "EXDATE;TZID=America/Los_Angeles:20261203T100000",
                "TRIGGER:-PT30M",
            ]
        );
        let odd = r#", "tz": "America/Los_Angeles", "until_utc": "20261206T075959Z\r\nX""#;
        assert_eq!(series("2026-12-01", &["2026-12-01"], rule, TIMED, odd)[3], "RRULE:FREQ=DAILY;UNTIL=20261205T145959Z");
        // 집 시간대 일정에 딸려 온 값은 쓰지 않는다
        let home = r#", "until_utc": "20261206T075959Z""#;
        assert_eq!(series("2026-12-01", &["2026-12-01"], rule, TIMED, home)[3], "RRULE:FREQ=DAILY;UNTIL=20261205T145959Z");
        assert_eq!(series("2026-12-01", &["2026-12-01"], rule, ALL_DAY, la)[3], "RRULE:FREQ=DAILY;UNTIL=20261205");
    }

    #[test]
    fn repeating_many_day_event_keeps_its_length() {
        // 회차 줄의 end_day 는 그 회차 기준이다. 걸친 날 줄(on)이 여러 개 와도 하나다
        let rows = ["2026-12-05", "2026-12-06", "2026-12-07"].map(|on| {
            format!(
                r#"{{"id": 7, "title": "출장", "day": "2026-12-05", "first": "2026-11-05", "repeat": {{"every": "month"}}, "starts_at": "15:00:00", "ends_at": "11:00:00", "end_day": "2026-12-07", "on": "{on}"}}"#
            )
        });
        let ics = made(&format!("[{}]", rows.join(",")));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 1);
        assert_eq!(event(&ics, 0), ["DTSTART;TZID=Asia/Seoul:20261105T150000", "DTEND;TZID=Asia/Seoul:20261107T110000", "TRIGGER:-PT30M"]);
        assert!(ics.contains("RRULE:FREQ=MONTHLY;BYMONTHDAY=5\r\n"));
    }

    #[test]
    fn detached_occurrence_is_its_own_event_beside_the_series() {
        // 「이 날만 수정」: 그 날은 뺀 날이고 고친 것은 한 번짜리 일정(다른 id)이다
        let ics = made(
            r#"[
            {"id": 7, "title": "반복", "day": "2026-11-02", "first": "2026-11-02", "repeat": {"every": "week", "skip": ["2026-11-09"]}, "starts_at": "10:00:00", "ends_at": null},
            {"id": 8, "title": "고친 회차", "day": "2026-11-09", "starts_at": "14:00:00", "ends_at": null},
            {"id": 7, "title": "반복", "day": "2026-11-16", "first": "2026-11-02", "repeat": {"every": "week", "skip": ["2026-11-09"]}, "starts_at": "10:00:00", "ends_at": null}]"#,
        );
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 2);
        assert_eq!(ics.matches("RECURRENCE-ID").count(), 0);
        assert!(ics.contains("EXDATE;TZID=Asia/Seoul:20261109T100000\r\n"));
        assert!(ics.contains("UID:engram-8-20261109@engram\r\nDTSTAMP:20261124T060000Z\r\nDTSTART;TZID=Asia/Seoul:20261109T140000\r\n"));
    }

    #[test]
    fn unknown_rule_falls_back_to_one_event_per_occurrence() {
        for repeat in [
            r#"{"every": "hour"}"#,
            r#"{"every": "day", "interval": 0}"#,
            r#"{"every": "month", "days": [1]}"#,
            r#"{"every": "week", "days": [8]}"#,
            r#"{"every": "day", "until": "x"}"#,
        ] {
            let rows = ["2026-11-02", "2026-11-03"].map(|d| {
                format!(r#"{{"id": 7, "title": "t", "day": "{d}", "first": "2026-11-02", "repeat": {repeat}, "starts_at": null, "ends_at": null}}"#)
            });
            let ics = made(&format!("[{}]", rows.join(",")));
            assert_eq!(ics.matches("BEGIN:VEVENT").count(), 2, "{repeat}");
            assert!(!ics.contains("RRULE"), "{repeat}");
            assert!(ics.contains("UID:engram-7-20261103@engram"), "{repeat}");
        }
    }

    #[test]
    fn windows_cover_six_weeks_back_and_join() {
        let w = windows(day("2026-11-24"));
        assert_eq!(w.len(), 9);
        assert_eq!((w[0].0.iso(), w[0].1.iso()), ("2026-10-13".to_owned(), "2026-11-23".to_owned()));
        assert_eq!(w[1].0.iso(), "2026-11-24");
        assert!(w.windows(2).all(|p| p[0].1.plus(1) == p[1].0 && p[0].1.since(p[0].0) == 41));
    }

    #[test]
    fn spans_by_kind() {
        let ics = made(
            r#"[
            {"id": 1, "title": "회의", "day": "2026-11-02", "starts_at": "10:00:00", "ends_at": "11:30:00"},
            {"id": 2, "title": "휴가", "day": "2026-11-03", "starts_at": null, "ends_at": null},
            {"id": 3, "title": "치과", "day": "2026-11-04", "starts_at": "09:00:00", "ends_at": null},
            {"id": 4, "title": "옛 값", "day": "2026-11-05", "starts_at": "09:00:00", "ends_at": "09:00:00"},
            {"id": 5, "title": "끝만", "day": "2026-11-06", "starts_at": null, "ends_at": "09:00:00"}]"#,
        );
        assert_eq!(event(&ics, 0), ["DTSTART;TZID=Asia/Seoul:20261102T100000", "DTEND;TZID=Asia/Seoul:20261102T113000", "TRIGGER:-PT30M"]);
        assert_eq!(event(&ics, 1), ["DTSTART;VALUE=DATE:20261103", "DTEND;VALUE=DATE:20261104", "TRIGGER:PT9H"]);
        assert_eq!(event(&ics, 2), ["DTSTART;TZID=Asia/Seoul:20261104T090000", "TRIGGER:-PT30M"]);
        assert_eq!(event(&ics, 3), ["DTSTART;TZID=Asia/Seoul:20261105T090000", "TRIGGER:-PT30M"]);
        assert_eq!(event(&ics, 4), ["DTSTART;VALUE=DATE:20261106", "DTEND;VALUE=DATE:20261107", "TRIGGER:PT9H"]);
        assert!(ics.contains("DTSTAMP:20261124T060000Z\r\n"));
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n") && ics.ends_with("END:VCALENDAR\r\n"));
        assert!(ics.contains("BEGIN:VTIMEZONE\r\nTZID:Asia/Seoul\r\n"));
    }

    #[test]
    fn many_days_become_one_event() {
        let row = |id: u32, n: u32, s: &str, e: &str| {
            format!(
                r#"{{"id": {id}, "title": "여행", "day": "2026-11-30", "starts_at": {s}, "ends_at": {e}, "end_day": "2026-12-02", "on": "2026-12-0{n}", "nth": {n}, "of": 3}}"#
            )
        };
        let all = |id, s, e| [1, 2, 3].map(|n| row(id, n, s, e)).join(",");
        let ics = made(&format!(
            "[{},{},{},{}]",
            all(1, "null", "null"),
            all(2, "\"15:00:00\"", "\"11:00:00\""),
            all(3, "\"15:00:00\"", "null"),
            all(4, "null", "\"11:00:00\"")
        ));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 4);
        assert_eq!(event(&ics, 0), ["DTSTART;VALUE=DATE:20261130", "DTEND;VALUE=DATE:20261203", "TRIGGER:PT9H"]);
        assert_eq!(event(&ics, 1), ["DTSTART;TZID=Asia/Seoul:20261130T150000", "DTEND;TZID=Asia/Seoul:20261202T110000", "TRIGGER:-PT30M"]);
        assert_eq!(event(&ics, 2), ["DTSTART;TZID=Asia/Seoul:20261130T150000", "DTEND;TZID=Asia/Seoul:20261203T000000", "TRIGGER:-PT30M"]);
        assert_eq!(event(&ics, 3), ["DTSTART;TZID=Asia/Seoul:20261130T000000", "DTEND;TZID=Asia/Seoul:20261202T110000", "TRIGGER:-PT30M"]);
    }

    #[test]
    fn same_event_in_two_windows_is_listed_once_and_other_days_stay() {
        let a = loads(r#"{"events": [{"id": 9, "title": "a", "day": "2026-11-02", "starts_at": null, "ends_at": null}]}"#).unwrap();
        let b = loads(
            r#"{"events": [{"id": 9, "title": "a", "day": "2026-11-02", "starts_at": null, "ends_at": null},
                           {"id": 9, "title": "a", "day": "2026-11-09", "starts_at": null, "ends_at": null}]}"#,
        )
        .unwrap();
        let ics = feed(&[&b, &a], Stamp { micros: 0 }).unwrap();
        let uids: Vec<&str> = ics.split("\r\n").filter(|l| l.starts_with("UID:")).collect();
        assert_eq!(uids, ["UID:engram-9-20261102@engram", "UID:engram-9-20261109@engram"]);
    }

    #[test]
    fn titles_are_escaped_and_long_lines_fold_on_characters() {
        let title = format!("a;b,c\\\\d\\n\\u0007{}", "가".repeat(40));
        let ics = made(&format!(r#"[{{"id": 1, "title": "{title}", "day": "2026-11-02", "starts_at": null, "ends_at": null}}]"#));
        assert!(ics.contains("SUMMARY:a\\;b\\,c\\\\d\\n가"));
        assert!(ics.split("\r\n").all(|l| l.len() <= 75), "{ics}");
        let joined = ics.replace("\r\n ", "");
        assert!(joined.contains(&format!("SUMMARY:a\\;b\\,c\\\\d\\n{}\r\n", "가".repeat(40))));
        // 본문 같은 다른 칸은 와도 싣지 않는다
        let ics =
            made(r#"[{"id": 1, "title": "t", "body": "비밀", "tags": ["x"], "day": "2026-11-02", "starts_at": null, "ends_at": null}]"#);
        assert!(!ics.contains("비밀") && !ics.contains("DESCRIPTION:비") && !ics.contains("CATEGORIES"));
    }

    #[test]
    fn odd_times_are_read_as_none() {
        for t in ["24:00:00", "9:00", "09-00", "09:60", "aa:bb", ""] {
            assert_eq!(hm(&Value::str(t)), None, "{t}");
        }
        assert_eq!(hm(&Value::str("09:05")), Some((9, 5)));
        assert_eq!(hm(&Value::str("23:59:59.5")), Some((23, 59)));
    }
}
