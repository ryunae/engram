//! 평문 HTTP 의 tailnet 주소에는 브라우저가 Sec-Fetch-* 를 보내지 않아서, 그 머리로는 휴대폰에서 연 것을 하나도 못 센다.

use std::collections::HashMap;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::Mutex;

use indexmap::IndexMap;

use crate::date::{Date, Stamp, Wall, parse_stamp};
use crate::v::{R, Value, crash};

pub const GAP_SECS: i64 = 30 * 60;
pub const ROWS: i64 = 60;
/// 시스템 화면의 「지난 7일 많이 연 화면」 기간(오늘 포함)과 줄 수.
pub const PAGE_DAYS: i64 = 7;
pub const PAGE_ROWS: usize = 10;
const HOW: [&str; 2] = ["load", "back"];
const WHERE: [&str; 2] = ["local", "tailnet"];
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub at: Stamp,
    pub place: String,
    pub client: String,
    pub page: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub all: i64,
    pub local: i64,
    pub tailnet: i64,
}

pub type Marks = IndexMap<String, Vec<String>>;

/// `how(headers)`. `v` 는 `X-Engram-Seen` 머리다.
pub fn how(v: Option<&str>) -> Option<&str> {
    v.filter(|v| HOW.contains(v))
}

pub fn record(path: &Path, at: Wall, place: &str, client: &str, how: &str, page: &str) {
    let stamp = at.iso();
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let wrote = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .and_then(|mut f| f.write_all(format!("{stamp}\t{place}\t{client}\t{how}\t{page}\n").as_bytes()));
    if let Err(ex) = wrote {
        // Rust 글자는 strerror 뒤에 " (os error N)" 을 붙인다
        let text = ex.to_string();
        let why = text.split(" (os error").next().unwrap_or("");
        let _ = writeln!(std::io::stderr(), "{stamp} 연 기록 못 남김 {} {why}", path.display());
    }
}

/// `# 표시 (\d{4}-\d{2}-\d{2}) (.+)` 에 맞고 날짜가 있는 날이면 `(날, 글)`.
/// 틀린 날짜와 ASCII 밖 숫자는 `None` 이다. 그 줄은 시각으로도 못 읽혀 버려진다.
fn mark_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("# 표시 ")?;
    let (day, text) = rest.split_at_checked(10)?;
    let text = text.strip_prefix(' ').filter(|t| !t.is_empty())?;
    let b = day.as_bytes();
    let shape = b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() });
    (shape && Date::parse(day).is_some()).then_some((day, text))
}

pub fn read(path: &Path) -> R<(Vec<Load>, Marks)> {
    let (mut loads, mut marks) = (Vec::new(), Marks::new());
    let text = match std::fs::read(path) {
        Ok(raw) => String::from_utf8_lossy(&raw).into_owned(),
        Err(ex) if ex.kind() == ErrorKind::NotFound => return Ok((loads, marks)),
        Err(ex) => return Err(crash(format!("OSError: {ex}"))),
    };
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some((day, shown)) = mark_line(line) {
            marks.entry(day.to_owned()).or_default().push(shown.to_owned());
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 5 || !WHERE.contains(&f[1]) || !HOW.contains(&f[3]) {
            continue;
        }
        if let Some((at, true)) = parse_stamp(f[0]) {
            loads.push(Load { at, place: f[1].to_owned(), client: f[2].to_owned(), page: f[4].to_owned() });
        }
    }
    Ok((loads, marks))
}

pub fn visits(loads: &[Load], gap_secs: i64) -> R<IndexMap<String, Counts>> {
    let mut sorted: Vec<&Load> = loads.iter().collect();
    sorted.sort_by(|a, b| (a.at, &a.place, &a.client).cmp(&(b.at, &b.place, &b.client)));
    let (mut last, mut out) = (HashMap::new(), IndexMap::<String, Counts>::new());
    for x in sorted {
        let who = (x.place.as_str(), x.client.as_str());
        if last.get(&who).is_none_or(|prev: &Stamp| x.at.micros - prev.micros > gap_secs * 1_000_000) {
            let date = x.at.kst().date;
            if !(1..=9999).contains(&date.y) {
                return Err(crash("OverflowError: 날짜 범위"));
            }
            let day = out.entry(date.iso()).or_default();
            day.all += 1;
            match x.place.as_str() {
                "local" => day.local += 1,
                "tailnet" => day.tailnet += 1,
                other => return Err(crash(format!("KeyError: {other}"))),
            }
        }
        last.insert(who, x.at);
    }
    Ok(out)
}

fn counted(n: i64) -> Value {
    Value::int(n.into())
}

/// 숫자뿐인 마디를 뺀 화면 이름. `/item/12/edit` 은 `/item/edit`, `/write/5208` 은 `/write`.
fn screen_of(page: &str) -> String {
    let kept: Vec<&str> = page.split('/').filter(|s| !s.is_empty() && !s.bytes().all(|b| b.is_ascii_digit())).collect();
    format!("/{}", kept.join("/"))
}

/// 오늘까지 `PAGE_DAYS` 일 동안 화면별로 연 횟수(새로 연 것과 뒤로 온 것 모두), 많은 순 `PAGE_ROWS` 개. 같으면 이름 순.
fn top_pages(loads: &[Load], today: Date) -> Value {
    let from = today.plus(1 - PAGE_DAYS);
    let mut n = IndexMap::<String, i64>::new();
    for x in loads {
        let day = x.at.kst().date;
        if from <= day && day <= today {
            *n.entry(screen_of(&x.page)).or_default() += 1;
        }
    }
    let mut rows: Vec<(String, i64)> = n.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows.truncate(PAGE_ROWS);
    Value::List(rows.into_iter().map(|(p, c)| Value::dict([("page", Value::str(p)), ("opens", counted(c))])).collect())
}

pub fn table(path: &Path, today: Date, rows: i64) -> R<Value> {
    let (loads, marks) = read(path)?;
    let per_day = visits(&loads, GAP_SECS)?;
    let pages = top_pages(&loads, today);
    let Some(since) = per_day.keys().chain(marks.keys()).min() else {
        return Ok(Value::dict([
            ("since", Value::Null),
            ("days", Value::List(Vec::new())),
            ("opened_days", counted(0)),
            ("visits", counted(0)),
            ("pages", pages),
        ]));
    };
    let span = today.since(Date::of(since)?) + 1;
    let mut days = Vec::new();
    for back in 0..span.min(rows) {
        let day = today.plus(-back).iso();
        let n = per_day.get(&day).copied().unwrap_or_default();
        let shown = marks.get(&day).map_or(Vec::new(), |m| m.iter().map(Value::str).collect());
        days.push(Value::dict([
            ("day", Value::str(day)),
            ("all", counted(n.all)),
            ("local", counted(n.local)),
            ("tailnet", counted(n.tailnet)),
            ("marks", Value::List(shown)),
        ]));
    }
    Ok(Value::dict([
        ("since", Value::str(since.as_str())),
        ("days", Value::List(days)),
        ("opened_days", counted(per_day.len() as i64)),
        ("visits", counted(per_day.values().map(|v| v.all).sum())),
        ("pages", pages),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_marks() {
        let path = std::env::temp_dir().join(format!("opens-{}.tsv", std::process::id()));
        std::fs::write(
            &path,
            "2026-10-27T10:00:00+09:00\tlocal\t127.0.0.1\tload\t/\n\
             2026-10-27T10:10:00+09:00\tlocal\t127.0.0.1\tload\t/\n\
             2026-10-27T10:50:00+09:00\ttailnet\t100.1.1.1\tback\t/\r\n\
             깨진 줄\n\
             2026-10-27T11:00:00\tlocal\t1\tload\t/\n\
             # 표시 2026-10-26 이사\n\
             # 표시 2026-02-30 없는 날\n",
        )
        .unwrap();
        let got = table(&path, Date::of("2026-10-27").unwrap(), ROWS).unwrap();
        std::fs::remove_file(&path).unwrap();
        let want = r#"{"since": "2026-10-26", "days": [{"day": "2026-10-27", "all": 2, "local": 1, "tailnet": 1, "marks": []}, {"day": "2026-10-26", "all": 0, "local": 0, "tailnet": 0, "marks": ["이사"]}], "opened_days": 1, "visits": 2, "pages": [{"page": "/", "opens": 3}]}"#;
        assert_eq!(engram_core::json::dumps(&got, false, false), want);
    }

    #[test]
    fn top_pages_last_seven_days_by_screen() {
        let at = |d: &str, page: &str| Load {
            at: parse_stamp(&format!("{d}T10:00:00+09:00")).unwrap().0,
            place: "local".into(),
            client: "1".into(),
            page: page.into(),
        };
        let mut loads = vec![
            at("2026-10-20", "/old"),
            at("2026-10-21", "/item/1"),
            at("2026-10-27", "/item/2/edit"),
            at("2026-10-28", "/future"),
            at("2026-10-27", "/write/5208"),
            at("2026-10-26", "/write"),
            at("2026-10-26", "/item/9"),
        ];
        for i in 0..12 {
            loads.push(at("2026-10-25", &format!("/p{i:02}")));
        }
        let got = engram_core::json::dumps(&top_pages(&loads, Date::of("2026-10-27").unwrap()), false, false);
        assert!(got.starts_with(r#"[{"page": "/item", "opens": 2}, {"page": "/write", "opens": 2}, {"page": "/item/edit", "opens": 1}, {"page": "/p00", "opens": 1}"#), "{got}");
        assert!(!got.contains("/old") && !got.contains("/future") && !got.contains("/p07"), "{got}");
    }
}
