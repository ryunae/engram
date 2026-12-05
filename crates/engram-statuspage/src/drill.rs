//! 복원 연습 기록. `bin/engram-restore-drill` 가 `logs/restore-drill.log` 에 남긴 마지막 통과 줄을 읽는다.
//! 연습은 개인키를 쥔 사람이 가끔 손으로 돈다(자동화에 개인키를 넣지 않는다). 화면은 마지막 통과가 오래됐는지만 알려 준다.
//! 줄: `YYYY-MM-DD HH:MM:SS KST db=<db> 통과 …`.

use std::fs;
use std::path::Path;

use crate::date::{self, parse_stamp};

/// 이만큼 지나면 "주의". 월 1회 연습에 며칠 여유를 둔다.
pub const STALE_DAYS: i64 = 35;

/// 마지막 통과 시각(KST ISO). 로그가 없거나 통과 줄이 없으면 `None`.
pub fn last_pass(log: &Path, db: &str) -> Option<String> {
    let raw = fs::read(log).ok()?;
    let text = String::from_utf8_lossy(&raw);
    let tag = format!(" KST db={db} 통과 ");
    let line = text.lines().rev().find(|l| l.contains(&tag))?;
    let (stamp, _) = line.split_once(" KST ")?;
    let iso = format!("{}+09:00", stamp.trim().replacen(' ', "T", 1));
    parse_stamp(&iso)?;
    Some(iso)
}

/// 통과 기록이 없거나 `STALE_DAYS` 보다 오래됐나.
pub fn stale(at: Option<&str>) -> bool {
    let Some((t, true)) = at.and_then(parse_stamp) else { return true };
    date::now().micros - t.micros > STALE_DAYS * 86400 * 1_000_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_pass_is_the_newest_pass_line_of_this_db() {
        let dir = std::env::temp_dir().join(format!("engram-drill-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("restore-drill.log");
        assert_eq!(last_pass(&log, "knowledge"), None);
        fs::write(
            &log,
            "2026-11-17 10:00:00 KST db=knowledge 통과 tables=3 rows=9\n\
             2026-11-17 11:00:00 KST db=other 통과 tables=1 rows=1\n\
             2026-11-18 09:30:05 KST db=knowledge 실패 step=sha dump=x\n",
        )
        .unwrap();
        let got = last_pass(&log, "knowledge");
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got.as_deref(), Some("2026-11-17T10:00:00+09:00"));
    }

    #[test]
    fn missing_or_old_pass_is_stale() {
        assert!(stale(None));
        assert!(stale(Some("2020-01-01T00:00:00+09:00")));
        assert!(!stale(Some(&date::now_kst().iso())));
    }
}
