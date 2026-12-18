//! 그리기 시간 띠(D-7672 노트 목록, D-7736 대시보드). 화면을 그릴 때마다 걸린 시간을 state 폴더 파일에
//! 하루 한 줄로 쌓는다: `날짜 \t 그린 수 \t 기준 넘은 수 \t 끊긴 링크 수(그날 마지막, 노트 목록만)`.

use std::fs;
use std::path::Path;
use std::sync::Mutex;

/// 잴 화면 하나.
pub struct Track {
    file: &'static str,
    /// 이 시간보다 오래 걸린 그리기를 느린 것으로 센다.
    slow_ms: u128,
    /// 기록한 날 중 마지막 이만큼이 모두 느린 날이어야 띠에 올린다.
    slow_days: usize,
    /// 띠 글의 주어(조사까지).
    who: &'static str,
}

/// 전체 노트 목록(`/notes`, 태그·검색 없이).
pub const NOTES: Track = Track { file: "notes-days.tsv", slow_ms: 800, slow_days: 1, who: "노트 목록이" };
/// 오늘 대시보드(`/`, 일간·날짜 없이). 가장 많이 여는 화면이라 기준을 더 빡빡하게 둔다.
pub const BOARD: Track = Track { file: "board-days.tsv", slow_ms: 500, slow_days: 3, who: "대시보드가" };

/// 그날 그린 수가 이만큼은 돼야 느린 날로 친다(첫 그리기 하나만 느린 날은 넘어간다).
const SLOW_MIN_N: u64 = 3;
const KEEP_DAYS: usize = 30;

/// 같은 화면이 동시에 그려져도 줄을 잃지 않게 한 번에 하나만 고친다.
static WRITE: Mutex<()> = Mutex::new(());

#[derive(Debug, PartialEq)]
struct Day {
    day: String,
    n: u64,
    slow: u64,
    broken: u64,
}

impl Day {
    fn slow_day(&self) -> bool {
        self.n >= SLOW_MIN_N && self.slow * 2 > self.n
    }
}

fn parse(line: &str) -> Option<Day> {
    let mut f = line.split('\t');
    let day = f.next()?.to_owned();
    let mut num = || f.next()?.parse::<u64>().ok();
    Some(Day { day, n: num()?, slow: num()?, broken: num()? })
}

fn read(t: &Track, sd: &Path) -> Vec<Day> {
    fs::read_to_string(sd.join(t.file)).map(|s| s.lines().filter_map(parse).collect()).unwrap_or_default()
}

/// 그날 줄을 고치거나 새로 붙인다. 오래된 줄은 KEEP_DAYS 줄만 남긴다.
fn add(t: &Track, mut days: Vec<Day>, day: &str, ms: u128, broken: usize) -> Vec<Day> {
    let slow = u64::from(ms > t.slow_ms);
    match days.last_mut() {
        Some(d) if d.day == day => {
            d.n += 1;
            d.slow += slow;
            d.broken = broken as u64;
        }
        _ => days.push(Day { day: day.to_owned(), n: 1, slow, broken: broken as u64 }),
    }
    let cut = days.len().saturating_sub(KEEP_DAYS);
    days.split_off(cut)
}

/// 기록이 실패해도 화면은 그린다. 끊긴 링크를 세지 않는 화면은 `broken` 에 0 을 준다.
pub fn record(t: &Track, sd: &Path, day: &str, ms: u128, broken: usize) {
    let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let days = add(t, read(t, sd), day, ms, broken);
    let text: String = days.iter().map(|d| format!("{}\t{}\t{}\t{}\n", d.day, d.n, d.slow, d.broken)).collect();
    let tmp = sd.join(format!("{}.tmp", t.file));
    if fs::write(&tmp, text).is_ok() {
        let _ = fs::rename(&tmp, sd.join(t.file));
    }
}

fn alarms_of(t: &Track, days: &[Day], today: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some((last, before)) = days.split_last() else { return out };
    if last.day != today {
        return out;
    }
    let recent = &days[days.len().saturating_sub(t.slow_days)..];
    if recent.len() == t.slow_days && recent.iter().all(Day::slow_day) {
        let streak = if t.slow_days > 1 { format!(" {}일 내리", t.slow_days) } else { String::new() };
        let sec = t.slow_ms as f64 / 1000.0;
        out.push(format!("{}{streak} 느려짐(오늘 {}번 중 {}번이 {sec}초 넘음)", t.who, last.n, last.slow));
    }
    if let Some(prev) = before.last()
        && last.broken > prev.broken
    {
        out.push(format!("끊긴 링크가 늘어남({}개에서 {}개로)", prev.broken, last.broken));
    }
    out
}

/// 띠에 적을 줄. 오늘 줄이 없으면(오늘 그 화면을 안 열었으면) 적지 않는다.
pub fn alarms(sd: &Path, today: &str) -> Vec<String> {
    [NOTES, BOARD].iter().flat_map(|t| alarms_of(t, &read(t, sd), today)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day: &str, n: u64, slow: u64, broken: u64) -> Day {
        Day { day: day.to_owned(), n, slow, broken }
    }

    #[test]
    fn one_line_a_day_keeps_last_broken_and_counts_slow() {
        let d = add(&NOTES, Vec::new(), "2026-12-17", 400, 24);
        let d = add(&NOTES, d, "2026-12-18", 900, 24);
        let d = add(&NOTES, d, "2026-12-18", 300, 26);
        assert_eq!(d, [day("2026-12-17", 1, 0, 24), day("2026-12-18", 2, 1, 26)]);
        let many = (0..40).fold(Vec::new(), |d, i| add(&NOTES, d, &format!("d{i:02}"), 1, 0));
        assert_eq!((many.len(), many[0].day.as_str()), (KEEP_DAYS, "d10"));
        let b = add(&BOARD, Vec::new(), "2026-12-18", 600, 0);
        assert_eq!(b, [day("2026-12-18", 1, 1, 0)], "대시보드는 0.5초가 기준");
    }

    #[test]
    fn alarms_when_most_draws_are_slow_or_links_grow() {
        let today = "2026-12-18";
        let a = |d: &[Day]| alarms_of(&NOTES, d, today);
        assert_eq!(a(&[day(today, 4, 3, 0)]), ["노트 목록이 느려짐(오늘 4번 중 3번이 0.8초 넘음)"]);
        assert!(a(&[day(today, 4, 2, 0)]).is_empty(), "반이면 안 띄운다");
        assert!(a(&[day(today, 2, 2, 0)]).is_empty(), "두 번뿐이면 안 띄운다");
        assert_eq!(a(&[day("2026-12-16", 5, 0, 24), day(today, 1, 0, 25)]), ["끊긴 링크가 늘어남(24개에서 25개로)"]);
        assert!(a(&[day("2026-12-17", 5, 0, 24), day(today, 1, 0, 24)]).is_empty());
        assert!(a(&[day("2026-12-17", 5, 5, 0)]).is_empty(), "오늘 줄이 없으면 안 띄운다");
    }

    #[test]
    fn board_alarms_only_after_three_slow_days_in_a_row() {
        let today = "2026-12-18";
        let a = |d: &[Day]| alarms_of(&BOARD, d, today);
        let slow3 = [day("2026-12-15", 9, 1, 0), day("2026-12-16", 9, 6, 0), day("2026-12-17", 4, 3, 0), day(today, 3, 2, 0)];
        assert_eq!(a(&slow3), ["대시보드가 3일 내리 느려짐(오늘 3번 중 2번이 0.5초 넘음)"]);
        assert!(a(&slow3[..3]).is_empty(), "오늘 줄이 없으면 안 띄운다");
        assert!(a(&slow3[2..]).is_empty(), "이틀뿐이면 안 띄운다");
        let gap = [day("2026-12-16", 9, 6, 0), day("2026-12-17", 9, 1, 0), day(today, 3, 2, 0)];
        assert!(a(&gap).is_empty(), "가운데 빠른 날이 있으면 안 띄운다");
    }

    #[test]
    fn record_writes_the_file_and_alarms_read_it() {
        let dir = std::env::temp_dir().join(format!("draw-days-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        record(&NOTES, &dir, "2026-12-17", 100, 24);
        record(&NOTES, &dir, "2026-12-18", 100, 25);
        assert_eq!(fs::read_to_string(dir.join(NOTES.file)).unwrap(), "2026-12-17\t1\t0\t24\n2026-12-18\t1\t0\t25\n");
        for d in ["2026-12-16", "2026-12-17", "2026-12-18"] {
            (0..3).for_each(|_| record(&BOARD, &dir, d, 700, 0));
        }
        assert_eq!(
            alarms(&dir, "2026-12-18"),
            ["끊긴 링크가 늘어남(24개에서 25개로)", "대시보드가 3일 내리 느려짐(오늘 3번 중 3번이 0.5초 넘음)"]
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
