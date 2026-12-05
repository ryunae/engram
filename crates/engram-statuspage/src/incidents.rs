//! 장애 기록 `state/incidents.tsv`. 감시·백업·내보내기 스크립트가 DB 와 무관하게 한 줄씩 덧붙인다.
//! 줄: `시각(KST, ISO)<TAB>출처<TAB>fail|ok<TAB>글`. 출처마다 마지막 줄이 fail 이면 열린 장애다.
//! Postgres 가 죽어도 남아야 해서 파일이다. 화면은 읽기만 한다.

use std::fs;
use std::path::Path;

use engram_core::json::Value;

/// 파일이 커져도 끝쪽 이만큼만 본다(로그 회전은 따로).
const TAIL_LINES: usize = 300;
/// 화면에 보이는 기록 줄 수.
const SHOWN: usize = 20;

pub struct Entry {
    pub at: String,
    pub source: String,
    pub fail: bool,
    pub text: String,
}

/// 끝쪽 줄들을 시간 순으로. 모양이 이상한 줄은 건너뛴다.
pub fn read(state_dir: &Path) -> Vec<Entry> {
    let Ok(raw) = fs::read(state_dir.join("incidents.tsv")) else { return Vec::new() };
    let text = String::from_utf8_lossy(&raw);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].iter().filter_map(|l| parse(l)).collect()
}

fn parse(line: &str) -> Option<Entry> {
    let mut f = line.splitn(4, '\t');
    let (at, source, kind, text) = (f.next()?, f.next()?, f.next()?, f.next().unwrap_or(""));
    if at.is_empty() || source.is_empty() || !matches!(kind, "fail" | "ok") {
        return None;
    }
    Some(Entry { at: at.to_owned(), source: source.to_owned(), fail: kind == "fail", text: text.to_owned() })
}

/// 출처마다 마지막 줄이 fail 인 것. 처음 나온 순서대로.
pub fn open(entries: &[Entry]) -> Vec<&Entry> {
    let mut seen: Vec<&str> = Vec::new();
    for e in entries {
        if !seen.contains(&e.source.as_str()) {
            seen.push(&e.source);
        }
    }
    seen.iter().filter_map(|s| entries.iter().rev().find(|e| e.source == *s)).filter(|e| e.fail).collect()
}

/// 출처 이름을 화면 말로.
pub fn label(source: &str) -> &str {
    match source {
        "pg-watchdog" => "Postgres 감시",
        "backup" => "백업",
        "export" => "내보내기",
        "restore-drill" => "복원 연습",
        other => other,
    }
}

fn dict(e: &Entry) -> Value {
    Value::dict([
        ("at", Value::str(&e.at)),
        ("source", Value::str(&e.source)),
        ("kind", Value::str(if e.fail { "fail" } else { "ok" })),
        ("text", Value::str(&e.text)),
    ])
}

/// `(열린 장애, 최근 기록 최신순)`.
pub fn values(state_dir: &Path) -> (Value, Value) {
    let all = read(state_dir);
    let opened = Value::List(open(&all).into_iter().map(dict).collect());
    let recent = Value::List(all.iter().rev().take(SHOWN).map(dict).collect());
    (opened, recent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(text: &str) -> Vec<Entry> {
        text.lines().filter_map(parse).collect()
    }

    #[test]
    fn open_is_the_sources_whose_last_line_is_fail() {
        let all = entries(
            "2026-11-19T08:25:00+09:00\tpg-watchdog\tfail\tpg_isready 실패\n\
             2026-11-19T08:26:00+09:00\tpg-watchdog\tok\t회복\n\
             2026-11-19T09:00:00+09:00\tbackup\tfail\t백업 실패 rc=1\n",
        );
        let open = open(&all);
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].source, "backup");
        assert_eq!(open[0].text, "백업 실패 rc=1");
    }

    #[test]
    fn a_later_ok_closes_and_a_later_fail_reopens() {
        let all = entries("t\tbackup\tfail\ta\nt\tbackup\tok\tb\nt\tbackup\tfail\tc\n");
        assert_eq!(open(&all).iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["c"]);
    }

    #[test]
    fn broken_lines_are_skipped() {
        let all = entries("가짜\n\tbackup\tfail\tx\nt\tbackup\tmaybe\tx\nt\tbackup\tfail\n");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].text, "");
    }
}
