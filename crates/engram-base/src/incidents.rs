//! 장애 기록 `state/incidents.tsv`. 감시·백업·내보내기 스크립트가 DB 와 무관하게 한 줄씩 덧붙인다.
//! 줄: `시각(KST, ISO)<TAB>출처<TAB>fail|ok<TAB>글`. 출처마다 마지막 줄이 fail 이면 열린 장애다.
//! Postgres 가 죽어도 남아야 해서 파일이다. 화면은 읽기만 한다.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use engram_core::json::Value;

use crate::date::{Date, Stamp, parse_stamp};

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

/// 한 줄 덧붙인다. 규칙은 스크립트들의 `incident` 와 같다(`bin/engram-dump.sh`): 그 출처의 직전 줄과 종류·글이 같으면 안 쓰고,
/// ok 는 직전이 fail 일 때만 쓴다. 못 써도 부른 쪽 일은 막지 않는다.
pub fn record(state_dir: &Path, source: &str, fail: bool, text: &str) {
    let text = text.replace(['\t', '\n', '\r'], " ");
    let all = read(state_dir);
    let last = all.iter().rev().find(|e| e.source == source);
    if last.is_some_and(|e| e.fail == fail && e.text == text) || (!fail && !last.is_some_and(|e| e.fail)) {
        return;
    }
    let line = format!("{}\t{source}\t{}\t{text}\n", crate::date::now_kst().iso(), if fail { "fail" } else { "ok" });
    if let Ok(mut f) = OpenOptions::new().append(true).create(true).mode(0o600).open(state_dir.join("incidents.tsv")) {
        let _ = f.write_all(line.as_bytes());
    }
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
        "pg-tests" => "DB 업데이트 뒤 시험",
        "structure" => "구조 수치",
        "pg-watchdog" => "Postgres 감시",
        "backup" => "백업",
        "docs-backup" => "문서 백업",
        "brief-export" => "시작 안내 내보내기",
        "remind" => "할 일 알림",
        "export" => "내보내기",
        "restore-drill" => "복원 연습",
        "restore-check" => "복원 점검",
        "extensions" => "확장 판",
        "pg-version" => "Postgres 판",
        "agent-report" => "하루 AI 리포트",
        "agent-models" => "AI 모델 목록 갱신",
        "audit" => "의존성 권고 점검",
        "find-eval" => "찾기 품질",
        "screen-length" => "화면 길이",
        "inbox" => "드라이브 우편함",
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

/// 상태 띠의 날 수.
pub const DAYS: i64 = 30;
/// 띠를 늘 그리는 출처. 기록이 없어도 「장애 없음」 띠가 보인다. 다른 출처는 기록이 있을 때만 뒤에 붙는다.
const ALWAYS: [&str; 3] = ["pg-watchdog", "backup", "export"];
/// 띠 하나를 펼쳤을 때 보이는 기록 줄 수.
const STRIP_LINES: usize = 10;

fn day_of(at: &str) -> Option<Date> {
    parse_stamp(at).map(|(t, aware)| if aware { t.kst().date } else { Stamp { micros: t.micros - 9 * 3600 * 1_000_000 }.kst().date })
}

/// 출처마다 최근 `DAYS` 일(`today` 까지)의 하루 상태. 장애 줄이 있었거나 장애가 열려 있던 날은 `stop` 이다.
/// 끝쪽 줄만 읽으니(`TAIL_LINES`) 그보다 앞서 열린 장애는 모른다.
pub fn days(entries: &[Entry], today: Date) -> Value {
    let first = today.plus(1 - DAYS);
    let mut sources: Vec<&str> = ALWAYS.to_vec();
    for x in entries {
        if !sources.contains(&x.source.as_str()) {
            sources.push(&x.source);
        }
    }
    let strips = sources.iter().map(|src| {
        let mine: Vec<&Entry> = entries.iter().filter(|x| x.source == *src).collect();
        let mut bad = vec![false; DAYS as usize];
        let mut mark = |from: Date, to: Date| {
            for k in 0..DAYS {
                let d = first.plus(k);
                if d >= from && d <= to {
                    bad[k as usize] = true;
                }
            }
        };
        let mut down: Option<Date> = None;
        for x in &mine {
            let Some(d) = day_of(&x.at) else { continue };
            if x.fail {
                mark(d, d);
                down.get_or_insert(d);
            } else if let Some(from) = down.take() {
                mark(from, d);
            }
        }
        if let Some(from) = down {
            mark(from, today);
        }
        let lines: Vec<Value> =
            mine.iter().rev().filter(|x| day_of(&x.at).is_some_and(|d| d >= first)).take(STRIP_LINES).map(|&x| dict(x)).collect();
        Value::dict([
            ("source", Value::str(*src)),
            ("from", Value::str(first.iso())),
            ("days", Value::List(bad.iter().map(|b| Value::str(if *b { "stop" } else { "ok" })).collect())),
            ("open", Value::Bool(down.is_some())),
            ("lines", Value::List(lines)),
        ])
    });
    Value::List(strips.collect())
}

/// `(열린 장애, 최근 기록 최신순, 출처별 최근 날 띠)`.
pub fn values(state_dir: &Path, today: Date) -> (Value, Value, Value) {
    let all = read(state_dir);
    let opened = Value::List(open(&all).into_iter().map(dict).collect());
    let recent = Value::List(all.iter().rev().take(SHOWN).map(dict).collect());
    (opened, recent, days(&all, today))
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

    /// 하루 AI 리포트가 실패하면 `bin/engram-agent` 가 남기는 줄(12/16 실제 실패). 띠에는 「하루 AI 리포트 장애」로 뜬다(`Ops::alarms`).
    #[test]
    fn failing_morning_report_is_open_with_its_label() {
        let all = entries("2026-12-16T07:30:05+09:00\tagent-report\tfail\t실패 rc=1 engram-agent: 문맥이 40000자를 넘어 멈춤\n");
        let open = open(&all);
        assert_eq!(open.iter().map(|x| label(&x.source)).collect::<Vec<_>>(), ["하루 AI 리포트"]);
        assert_eq!(label("audit"), "의존성 권고 점검");
    }

    #[test]
    fn a_later_ok_closes_and_a_later_fail_reopens() {
        let all = entries("t\tbackup\tfail\ta\nt\tbackup\tok\tb\nt\tbackup\tfail\tc\n");
        assert_eq!(open(&all).iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["c"]);
    }

    /// 장애 줄이 있던 날, 장애가 열려 있던 날은 빨간 칸이다. 회복 줄만 있는 날과 창 밖의 날은 칸이 아니다.
    #[test]
    fn days_mark_fail_days_and_days_an_outage_stayed_open() {
        let all = entries(
            "2026-10-01T09:00:00+09:00\tbackup\tfail\t창 밖\n\
             2026-10-01T10:00:00+09:00\tbackup\tok\t회복\n\
             2026-11-28T23:50:00+09:00\tbackup\tfail\t백업 실패\n\
             2026-11-30T01:00:00+09:00\tbackup\tok\t회복\n\
             2026-12-07T02:00:00+09:00\tpg-watchdog\tfail\t응답 없음\n\
             2026-12-01T00:00:00+09:00\tsync\tok\t다른 출처\n",
        );
        let today = Date::of("2026-12-07").unwrap();
        let v = days(&all, today);
        let strips = crate::v::items(&v).unwrap();
        let src: Vec<String> = strips.iter().map(|s| crate::v::str_of(crate::v::at(s, "source").unwrap())).collect();
        assert_eq!(src, ["pg-watchdog", "backup", "export", "sync"], "늘 그리는 셋 다음에 기록 있는 출처");
        let bad = |k: usize| -> Vec<usize> {
            crate::v::items(crate::v::at(&strips[k], "days").unwrap())
                .unwrap()
                .iter()
                .enumerate()
                .filter(|(_, d)| crate::v::is(d, "stop"))
                .map(|(i, _)| i)
                .collect()
        };
        // 창 첫날은 11/8(0번), 11/28 = 20번, 11/30 = 22번, 12/7 = 29번
        assert_eq!(bad(1), [20, 21, 22], "백업은 실패한 날부터 회복한 날까지");
        assert_eq!(bad(0), [29], "열린 장애는 오늘까지");
        assert!(crate::v::truthy(crate::v::at(&strips[0], "open").unwrap()));
        assert!(bad(2).is_empty() && bad(3).is_empty());
        assert_eq!(crate::v::items(crate::v::at(&strips[1], "lines").unwrap()).unwrap().len(), 2, "창 안의 줄만, 최신순");
    }

    /// 2026-12-10·11 복원 점검이 이틀 실패했는데 장애 기록에 없었다. 같은 실패는 한 줄, 회복은 실패 뒤에만 한 줄.
    #[test]
    fn record_writes_a_fail_once_and_an_ok_only_after_a_fail() {
        let dir = std::env::temp_dir().join(format!("engram-incidents-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(dir.join("incidents.tsv"));
        record(&dir, "restore-check", false, "통과");
        assert!(read(&dir).is_empty(), "실패가 없었으면 ok 를 안 쓴다");
        record(&dir, "restore-check", true, "확장 판\t불일치\n");
        record(&dir, "restore-check", true, "확장 판 불일치 ");
        record(&dir, "backup", true, "다른 출처");
        record(&dir, "restore-check", false, "통과");
        record(&dir, "restore-check", false, "통과");
        let got: Vec<(String, bool, String)> = read(&dir).into_iter().map(|e| (e.source, e.fail, e.text)).collect();
        fs::remove_dir_all(&dir).unwrap();
        let rc = |fail, text: &str| ("restore-check".to_owned(), fail, text.to_owned());
        assert_eq!(got, [rc(true, "확장 판 불일치 "), ("backup".to_owned(), true, "다른 출처".to_owned()), rc(false, "통과")]);
        assert_eq!(label("restore-check"), "복원 점검");
    }

    #[test]
    fn broken_lines_are_skipped() {
        let all = entries("가짜\n\tbackup\tfail\tx\nt\tbackup\tmaybe\tx\nt\tbackup\tfail\n");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].text, "");
    }
}
