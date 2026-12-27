//! 화면 저장 실패 띠(D-7737). 화면 고치기(`POST /edit`)가 API 5xx·시간 초과·연결 실패·화면 안 오류로 끝난 수를
//! state 폴더 `save-fails.tsv` 에 하루 한 줄로 센다: `날짜 \t 실패 수`. 입력 거절(4xx)은 세지 않는다.

use std::fs;
use std::path::Path;
use std::sync::Mutex;

const FILE: &str = "save-fails.tsv";
/// 하루 실패가 이 수를 넘으면 띠에 적는다.
const MAX: u64 = 3;
const KEEP_DAYS: usize = 30;

static WRITE: Mutex<()> = Mutex::new(());

fn read(sd: &Path) -> Vec<(String, u64)> {
    let text = fs::read_to_string(sd.join(FILE)).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(d, n)| Some((d.to_owned(), n.parse().ok()?))).collect()
}

fn add(mut days: Vec<(String, u64)>, day: &str) -> Vec<(String, u64)> {
    match days.last_mut() {
        Some((d, n)) if d == day => *n += 1,
        _ => days.push((day.to_owned(), 1)),
    }
    let cut = days.len().saturating_sub(KEEP_DAYS);
    days.split_off(cut)
}

/// 실패 하나를 그날 줄에 더한다. 기록이 실패해도 답은 나간다.
pub fn record(sd: &Path, day: &str) {
    let _one = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let text: String = add(read(sd), day).iter().map(|(d, n)| format!("{d}\t{n}\n")).collect();
    let tmp = sd.join(format!("{FILE}.tmp"));
    if fs::write(&tmp, text).is_ok() {
        let _ = fs::rename(&tmp, sd.join(FILE));
    }
}

fn alarm_of(days: &[(String, u64)], today: &str) -> Option<String> {
    days.last().filter(|(d, n)| d == today && *n > MAX).map(|(_, n)| format!("화면 저장 실패 {n}건"))
}

/// 띠에 적을 줄. 오늘 실패가 `MAX` 건을 넘었을 때만.
pub fn alarm(sd: &Path, today: &str) -> Option<String> {
    alarm_of(&read(sd), today)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: &str, n: u64) -> (String, u64) {
        (day.to_owned(), n)
    }

    #[test]
    fn counts_a_day_and_alarms_only_over_max_today() {
        let days = (0..4).fold(add(Vec::new(), "2026-12-17"), |v, _| add(v, "2026-12-18"));
        assert_eq!(days, [d("2026-12-17", 1), d("2026-12-18", 4)]);
        assert_eq!(alarm_of(&days, "2026-12-18").as_deref(), Some("화면 저장 실패 4건"));
        assert_eq!(alarm_of(&[d("2026-12-18", 3)], "2026-12-18"), None, "3건까지는 안 띄운다");
        assert_eq!(alarm_of(&[d("2026-12-17", 9)], "2026-12-18"), None, "어제 것은 안 띄운다");
        let many = (0..40).fold(Vec::new(), |v, i| add(v, &format!("d{i:02}")));
        assert_eq!((many.len(), many[0].0.as_str()), (KEEP_DAYS, "d10"));
    }
}
