//! `date`, `datetime` 의 쓰는 부분. 기록(로그·운영 파일)은 KST 고정이고, 화면의 「오늘」과 시각은 보는 기기의 시간대를 따른다(`here`).

use crate::v::{R, crash};

pub const KST_SECS: i64 = 9 * 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

fn month_days(y: i32, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn digits(s: &str) -> Option<u32> {
    (s.bytes().all(|b| b.is_ascii_digit()) && !s.is_empty()).then(|| s.parse().ok())?
}

impl Date {
    pub fn new(y: i32, m: u32, d: u32) -> Option<Date> {
        ((1..=9999).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= month_days(y, m)).then_some(Date { y, m, d })
    }

    /// `date.fromisoformat`, `YYYY-MM-DD` 와 `YYYYMMDD` 만. API 는 앞의 모양만 준다.
    pub fn parse(s: &str) -> Option<Date> {
        let (y, m, d) = match s.len() {
            10 if s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' && s.is_ascii() => (&s[..4], &s[5..7], &s[8..]),
            8 if s.is_ascii() => (&s[..4], &s[4..6], &s[6..]),
            _ => return None,
        };
        Date::new(digits(y)? as i32, digits(m)?, digits(d)?)
    }

    /// `date.fromisoformat`, 틀리면 ValueError 자리.
    pub fn of(s: &str) -> R<Date> {
        Date::parse(s).ok_or_else(|| crash("ValueError: 날짜"))
    }

    pub fn ordinal(self) -> i64 {
        days_from_civil(self.y as i64, self.m as i64, self.d as i64)
    }

    pub fn from_ordinal(n: i64) -> Date {
        let (y, m, d) = civil_from_days(n);
        Date { y: y as i32, m: m as u32, d: d as u32 }
    }

    /// `d + timedelta(days=n)`.
    pub fn plus(self, n: i64) -> Date {
        Date::from_ordinal(self.ordinal() + n)
    }

    /// `(self - other).days`.
    pub fn since(self, other: Date) -> i64 {
        self.ordinal() - other.ordinal()
    }

    /// `d.weekday()`. 월요일이 0.
    pub fn weekday(self) -> u32 {
        (self.ordinal() + 3).rem_euclid(7) as u32
    }

    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.iso())
    }
}

/// 유닉스 초와 마이크로초. 시간대가 없는 값은 `local` 이 거짓이다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stamp {
    pub micros: i64,
}

/// KST 벽시계.
#[derive(Clone, Copy, Debug)]
pub struct Wall {
    pub date: Date,
    pub h: u32,
    pub mi: u32,
    pub s: u32,
}

impl Stamp {
    pub fn kst(self) -> Wall {
        self.wall(KST_SECS)
    }

    /// UTC 보다 `east` 초 앞선 곳의 벽시계.
    pub fn wall(self, east: i64) -> Wall {
        let secs = self.micros.div_euclid(1_000_000) + east;
        let (day, rest) = (secs.div_euclid(86400), secs.rem_euclid(86400) as u32);
        Wall { date: Date::from_ordinal(day), h: rest / 3600, mi: rest / 60 % 60, s: rest % 60 }
    }

    /// 이 요청을 보낸 기기의 벽시계. 기기가 알려 주지 않았으면 KST 다.
    pub fn here(self) -> Wall {
        self.wall(here_secs())
    }
}

thread_local! {
    /// 이 요청을 보낸 기기가 UTC 보다 앞선 초(`zone.rs` 가 쿠키에서 읽어 넣는다). 요청마다 스레드가 새로 생겨 다른 요청에 남지 않는다.
    static HERE: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

pub fn set_here(east: Option<i64>) {
    HERE.with(|h| h.set(east));
}

pub fn here_secs() -> i64 {
    HERE.with(|h| h.get()).unwrap_or(KST_SECS)
}

impl Wall {
    /// `datetime.now(KST).strftime("%Y-%m-%dT%H:%M:%S+09:00")`.
    pub fn iso(self) -> String {
        format!("{}T{:02}:{:02}:{:02}+09:00", self.date, self.h, self.mi, self.s)
    }

    /// `"%H:%M"`.
    pub fn hm(self) -> String {
        format!("{:02}:{:02}", self.h, self.mi)
    }
}

/// `datetime.fromisoformat`. 날짜, `T` 나 공백, 시각, 소수, `Z` 나 `+HH[:MM[:SS]]`.
/// 시간대가 없으면 `(값, false)` 다. 초 없는 `HH:MM` 도 받는다.
pub fn parse_stamp(s: &str) -> Option<(Stamp, bool)> {
    let s = s.trim_end_matches('\n');
    if !s.is_ascii() || s.len() < 10 {
        return None;
    }
    let date = Date::parse(&s[..10])?;
    let mut rest = &s[10..];
    let mut secs = date.ordinal() * 86400;
    let mut micro = 0i64;
    let mut zone = None;
    if !rest.is_empty() {
        rest = rest.strip_prefix(['T', ' '])?;
        let cut = rest.find(['+', '-', 'Z']).unwrap_or(rest.len());
        let (time, tail) = rest.split_at(cut);
        let (clock, frac) = match time.split_once(['.', ',']) {
            Some((c, f)) => (c, Some(f)),
            None => (time, None),
        };
        let mut parts = clock.split(':');
        let h = digits(parts.next()?)?;
        let mi = parts.next().map(digits).unwrap_or(Some(0))?;
        let sec = parts.next().map(digits).unwrap_or(Some(0))?;
        if parts.next().is_some() || h > 23 || mi > 59 || sec > 59 {
            return None;
        }
        secs += (h * 3600 + mi * 60 + sec) as i64;
        if let Some(f) = frac {
            digits(f)?;
            let mut f = f.to_owned();
            f.truncate(6);
            micro = format!("{f:0<6}").parse().ok()?;
        }
        if tail == "Z" {
            zone = Some(0);
        } else if !tail.is_empty() {
            let (sign, body) = (if tail.starts_with('-') { -1 } else { 1 }, &tail[1..]);
            let mut bits = body.split(':');
            let oh = digits(bits.next()?)? as i64;
            let om = bits.next().map(digits).unwrap_or(Some(0))? as i64;
            let os = bits.next().map(digits).unwrap_or(Some(0))? as i64;
            zone = Some(sign * (oh * 3600 + om * 60 + os));
        }
    }
    Some((Stamp { micros: (secs - zone.unwrap_or(0)) * 1_000_000 + micro }, zone.is_some()))
}

/// 지금. `testing` 기능에서는 `ENGRAM_TEST_CLOCK` 이 가리키는 파일을 요청마다 읽는다.
pub fn now() -> Stamp {
    #[cfg(feature = "testing")]
    if let Some(t) = std::env::var_os("ENGRAM_TEST_CLOCK").and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| parse_stamp(s.trim()))
    {
        return t.0;
    }
    let got = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    Stamp { micros: got.as_micros() as i64 }
}

/// `datetime.now(KST)`.
pub fn now_kst() -> Wall {
    now().kst()
}

/// `datetime.fromisoformat(s).astimezone(...)` 를 보는 기기의 벽시계로(기기가 알려 주지 않았으면 KST).
/// 시간대가 없는 값은 시스템 시간대로 보지만 이 맥은 KST 다.
pub fn here_of(s: &str) -> Option<Wall> {
    let (t, aware) = parse_stamp(s)?;
    Some(if aware { t.here() } else { Stamp { micros: t.micros - KST_SECS * 1_000_000 }.here() })
}

/// 보는 기기의 지금.
pub fn now_here() -> Wall {
    now().here()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_like_python() {
        let d = Date::of("2026-11-07").unwrap();
        assert_eq!(d.weekday(), 5);
        assert_eq!(d.plus(24).iso(), "2026-12-01");
        assert_eq!(Date::of("2024-02-29").unwrap().plus(366).iso(), "2025-03-01");
        assert!(Date::parse("2026-02-30").is_none());
        assert_eq!(here_of("2026-10-27T12:30:00+00:00").unwrap().iso(), "2026-10-27T21:30:00+09:00");
        // 기기가 알려 주지 않으면 KST, 알려 주면 그 시간대다. 시간대 없는 값은 어느 쪽이든 KST 벽시계로 읽는다
        assert_eq!(here_of("2026-10-27T12:30:00+00:00").unwrap().hm(), "21:30");
        set_here(Some(-8 * 3600));
        let w = here_of("2026-10-27T03:30:00+00:00").unwrap();
        assert_eq!((w.date.iso(), w.hm()), ("2026-10-26".to_owned(), "19:30".to_owned()));
        assert_eq!(here_of("2026-10-27T12:30:00").unwrap().hm(), "19:30");
        assert_eq!(parse_stamp("2026-10-27T03:30:00+00:00").unwrap().0.kst().hm(), "12:30");
        set_here(None);
        assert_eq!(here_of("2026-10-27T23:30:00.5-01:00").unwrap().date.iso(), "2026-10-28");
    }
}
