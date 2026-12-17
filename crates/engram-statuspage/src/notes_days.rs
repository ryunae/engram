//! 노트 목록 띠(D-7672). 전체 노트 목록(`/notes`, 태그·검색 없이)을 그릴 때마다 걸린 시간과 끊긴 링크 수를
//! state 폴더 `notes-days.tsv` 에 하루 한 줄로 쌓는다: `날짜 \t 그린 수 \t 0.8초 넘은 수 \t 끊긴 링크 수(그날 마지막)`.

use std::fs;
use std::path::Path;
use std::sync::Mutex;

const FILE: &str = "notes-days.tsv";
/// 이 시간보다 오래 걸린 그리기를 느린 것으로 센다.
pub const SLOW_MS: u128 = 800;
/// 그날 그린 수가 이만큼은 돼야 느려짐을 판단한다(첫 그리기 하나만 느린 날은 넘어간다).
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

fn parse(line: &str) -> Option<Day> {
    let mut f = line.split('\t');
    let day = f.next()?.to_owned();
    let mut num = || f.next()?.parse::<u64>().ok();
    Some(Day { day, n: num()?, slow: num()?, broken: num()? })
}

fn read(sd: &Path) -> Vec<Day> {
    fs::read_to_string(sd.join(FILE)).map(|t| t.lines().filter_map(parse).collect()).unwrap_or_default()
}

/// 그날 줄을 고치거나 새로 붙인다. 오래된 줄은 KEEP_DAYS 줄만 남긴다.
fn add(mut days: Vec<Day>, day: &str, ms: u128, broken: usize) -> Vec<Day> {
    let slow = u64::from(ms > SLOW_MS);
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

/// 기록이 실패해도 화면은 그린다.
pub fn record(sd: &Path, day: &str, ms: u128, broken: usize) {
    let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let days = add(read(sd), day, ms, broken);
    let text: String = days.iter().map(|d| format!("{}\t{}\t{}\t{}\n", d.day, d.n, d.slow, d.broken)).collect();
    let tmp = sd.join(format!("{FILE}.tmp"));
    if fs::write(&tmp, text).is_ok() {
        let _ = fs::rename(&tmp, sd.join(FILE));
    }
}

fn alarms_of(days: &[Day], today: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some((last, before)) = days.split_last() else { return out };
    if last.day != today {
        return out;
    }
    if last.n >= SLOW_MIN_N && last.slow * 2 > last.n {
        out.push(format!("노트 목록이 느려짐(오늘 {}번 중 {}번이 0.8초 넘음)", last.n, last.slow));
    }
    if let Some(prev) = before.last()
        && last.broken > prev.broken
    {
        out.push(format!("끊긴 링크가 늘어남({}개에서 {}개로)", prev.broken, last.broken));
    }
    out
}

/// 띠에 적을 줄. 오늘 줄이 없으면(오늘 목록을 안 열었으면) 적지 않는다.
pub fn alarms(sd: &Path, today: &str) -> Vec<String> {
    alarms_of(&read(sd), today)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day: &str, n: u64, slow: u64, broken: u64) -> Day {
        Day { day: day.to_owned(), n, slow, broken }
    }

    #[test]
    fn one_line_a_day_keeps_last_broken_and_counts_slow() {
        let d = add(Vec::new(), "2026-12-17", 400, 24);
        let d = add(d, "2026-12-18", 900, 24);
        let d = add(d, "2026-12-18", 300, 26);
        assert_eq!(d, [day("2026-12-17", 1, 0, 24), day("2026-12-18", 2, 1, 26)]);
        let many = (0..40).fold(Vec::new(), |d, i| add(d, &format!("d{i:02}"), 1, 0));
        assert_eq!((many.len(), many[0].day.as_str()), (KEEP_DAYS, "d10"));
    }

    #[test]
    fn alarms_when_most_draws_are_slow_or_links_grow() {
        let today = "2026-12-18";
        assert_eq!(alarms_of(&[day(today, 4, 3, 0)], today), ["노트 목록이 느려짐(오늘 4번 중 3번이 0.8초 넘음)"]);
        assert!(alarms_of(&[day(today, 4, 2, 0)], today).is_empty(), "반이면 안 띄운다");
        assert!(alarms_of(&[day(today, 2, 2, 0)], today).is_empty(), "두 번뿐이면 안 띄운다");
        assert_eq!(alarms_of(&[day("2026-12-16", 5, 0, 24), day(today, 1, 0, 25)], today), ["끊긴 링크가 늘어남(24개에서 25개로)"]);
        assert!(alarms_of(&[day("2026-12-17", 5, 0, 24), day(today, 1, 0, 24)], today).is_empty());
        assert!(alarms_of(&[day("2026-12-17", 5, 5, 0), day("2026-12-16", 5, 0, 1)][..1], today).is_empty(), "오늘 줄이 없으면 안 띄운다");
    }

    #[test]
    fn record_writes_the_file_and_alarms_read_it() {
        let dir = std::env::temp_dir().join(format!("notes-days-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        record(&dir, "2026-12-17", 100, 24);
        record(&dir, "2026-12-18", 100, 25);
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), "2026-12-17\t1\t0\t24\n2026-12-18\t1\t0\t25\n");
        assert_eq!(alarms(&dir, "2026-12-18"), ["끊긴 링크가 늘어남(24개에서 25개로)"]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
