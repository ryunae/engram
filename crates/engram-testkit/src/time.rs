//! 시험 고정값을 만드는 날짜 셈. 시험 대상 코드의 날짜 함수를 쓰지 않으려고 따로 둔다.
//! `Dt` 는 시간대 없는 벽시계다. 초로 더하고 뺀다.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dt(pub i64);

const DAY: i64 = 86400;

fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

impl Dt {
    pub fn new(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> Dt {
        Dt(days(y, mo, d) * DAY + h * 3600 + mi * 60)
    }

    pub fn date(y: i64, mo: i64, d: i64) -> Dt {
        Dt::new(y, mo, d, 0, 0)
    }

    /// 지금 KST 벽시계.
    pub fn now_kst() -> Dt {
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        Dt(unix + 9 * 3600)
    }

    /// DB 가 준 시각 글(`2026-12-03T22:10:05.12+00:00`, `...Z`, `...-10`)의 KST 벽시계.
    /// DB 세션 시간대가 무엇이든 같은 순간이면 같은 값이다. 모양이 다르면 None.
    pub fn kst_of(stamp: &str) -> Option<Dt> {
        let num = |s: &str| s.parse::<i64>().ok().filter(|_| s.bytes().all(|b| b.is_ascii_digit()));
        let (day, rest) = (stamp.get(..10)?, stamp.get(11..)?);
        let d: Vec<i64> = day.split('-').map(num).collect::<Option<_>>()?;
        let cut = rest.find(['Z', '+', '-'])?;
        let (clock, zone) = rest.split_at(cut);
        let t: Vec<i64> = clock.split('.').next()?.split(':').map(num).collect::<Option<_>>()?;
        let off = if zone == "Z" {
            0
        } else {
            let z: Vec<i64> = zone[1..].split(':').map(num).collect::<Option<_>>()?;
            let secs = z.first()? * 3600 + z.get(1).copied().unwrap_or(0) * 60;
            if zone.starts_with('-') { -secs } else { secs }
        };
        match (d.as_slice(), t.as_slice()) {
            ([y, mo, dd], [h, mi, s]) => Some(Dt(days(*y, *mo, *dd) * DAY + h * 3600 + mi * 60 + s - off + 9 * 3600)),
            _ => None,
        }
    }

    /// 오늘 이 기기 시간대의 날짜.
    pub fn today_local() -> Dt {
        // SAFETY: localtime_r 은 넘긴 칸에만 쓴다
        let off = unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&now, &mut tm);
            tm.tm_gmtoff
        };
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        Dt((unix + off).div_euclid(DAY) * DAY)
    }

    pub fn hours(self, n: i64) -> Dt {
        Dt(self.0 + n * 3600)
    }

    pub fn days(self, n: i64) -> Dt {
        Dt(self.0 + n * DAY)
    }

    pub fn ymd(self) -> (i64, i64, i64) {
        civil(self.0.div_euclid(DAY))
    }

    /// `strftime`. `%Y %m %d %H %M %S %%` 만.
    pub fn fmt(self, f: &str) -> String {
        let (y, mo, d) = self.ymd();
        let s = self.0.rem_euclid(DAY);
        let mut out = String::new();
        let mut it = f.chars();
        while let Some(c) = it.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            match it.next() {
                Some('Y') => out.push_str(&format!("{y:04}")),
                Some('m') => out.push_str(&format!("{mo:02}")),
                Some('d') => out.push_str(&format!("{d:02}")),
                Some('H') => out.push_str(&format!("{:02}", s / 3600)),
                Some('M') => out.push_str(&format!("{:02}", s / 60 % 60)),
                Some('S') => out.push_str(&format!("{:02}", s % 60)),
                Some('%') => out.push('%'),
                other => panic!("모르는 형식 %{other:?}"),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Dt;

    #[test]
    fn calendar() {
        assert_eq!(Dt::new(2026, 10, 26, 23, 7).fmt("%Y%m%d-%H%M"), "20261026-2307");
        assert_eq!(Dt::new(2026, 10, 26, 0, 7).hours(-1).fmt("%Y-%m-%d %H:%M"), "2026-10-25 23:07");
        assert_eq!(Dt::date(2026, 1, 1).days(-1).fmt("%Y%m%d"), "20251231");
        assert_eq!(Dt::date(2024, 2, 28).days(1).fmt("%m%d"), "0229");
        assert_eq!(Dt::date(1970, 1, 1).0, 0);
    }

    #[test]
    fn kst_of_stamp() {
        let day = |s: &str| Dt::kst_of(s).map(|d| d.fmt("%Y-%m-%d %H:%M:%S"));
        let want = Some("2026-12-04 07:10:05".to_owned());
        assert_eq!(day("2026-12-03T22:10:05.123456+00:00"), want);
        assert_eq!(day("2026-12-03T22:10:05Z"), want);
        assert_eq!(day("2026-12-04T07:10:05+09:00"), want);
        assert_eq!(day("2026-12-03T12:10:05-10"), want);
        assert_eq!(day("2026-12-04T03:40:05.5+05:30"), want);
        assert_eq!(day("2026-12-04"), None);
        assert_eq!(day("2026-12-04T07:10:05"), None);
    }
}
