use std::fs;
use std::time::Duration;

use engram_base::date::parse_stamp;
use engram_testkit::json;

use super::*;

/// 봇 기억 띠 셋(`/brief/reads`)과 시작 안내 파일 띠. 다 괜찮으면 줄이 없다.
#[test]
fn brief_alarms_say_stale_bots_old_proposals_and_missing_rules() {
    let d = |v: engram_testkit::Value| json::loads(&v.to_string()).unwrap();
    assert_eq!(
        brief_alarms(&d(json!({"rows": [], "stale": ["abot", "bbot"], "old_proposals": 3, "rules": false}))),
        ["시작 안내를 7일 넘게 안 읽은 봇 abot, bbot", "7일 넘게 확인 안 된 기억 제안 3개", "규칙 노트 없음"]
    );
    assert!(brief_alarms(&d(json!({"rows": [], "stale": [], "old_proposals": 0, "rules": true}))).is_empty());
    assert!(brief_alarms(&Value::Null).is_empty(), "옛 API 답(없음)은 띄우지 않는다");

    let dir = std::env::temp_dir().join(format!("brief-file-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(brief_file_alarm(&dir), None, "내보내기를 안 켠 맥");
    let f = fs::File::create(dir.join("last-brief.txt")).unwrap();
    assert_eq!(brief_file_alarm(&dir), None);
    f.set_modified(std::time::SystemTime::now() - Duration::from_secs(49 * 3600)).unwrap();
    assert_eq!(brief_file_alarm(&dir), Some("시작 안내 파일이 이틀 넘게 갱신 안 됨"));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn find_alarm_only_when_p95_doubles_on_a_busy_day() {
    let day = |n: i64, p95: i64| json!({"day": "d", "n": n, "p50": 1, "p95": p95, "rank_p50": 1});
    let d = |rows: Vec<engram_testkit::Value>| json::loads(&json!({"days": 8, "rows": rows}).to_string()).unwrap();
    assert_eq!(
        find_alarm(&d(vec![day(40, 2500), day(30, 1000), day(30, 1200), day(5, 9000)])).as_deref(),
        Some("검색이 느려짐(p95 2500ms, 평소 1000ms)"),
        "견줄 날이 둘이면 빠른 쪽이 평소다"
    );
    assert_eq!(
        find_alarm(&d(vec![day(40, 12000), day(10, 11860), day(145, 2299)])).as_deref(),
        Some("검색이 느려짐(p95 12000ms, 평소 2299ms)"),
        "어제가 느렸어도 평소가 되지 않아, 같은 느림이 이어지면 계속 띄운다"
    );
    assert_eq!(
        find_alarm(&d(vec![day(40, 2500), day(30, 1000), day(30, 1100), day(30, 1200)])).as_deref(),
        Some("검색이 느려짐(p95 2500ms, 평소 1100ms)")
    );
    let on = |today: &str| json::loads(&json!({"days": 8, "today": today, "rows": [day(40, 9000), day(30, 1200)]}).to_string()).unwrap();
    assert!(find_alarm(&on("d")).is_some(), "맨 앞 줄이 오늘이면 띄운다");
    assert_eq!(find_alarm(&on("d+1")), None, "오늘 찾기가 없으면 지난 날의 수로 띄우지 않는다");
    assert_eq!(find_alarm(&d(vec![day(40, 2300), day(30, 1200)])), None, "두 배가 안 되면 안 띄운다");
    assert_eq!(find_alarm(&d(vec![day(3, 9000), day(30, 1200)])), None, "찾기가 적은 날은 안 띄운다");
    assert_eq!(find_alarm(&d(vec![day(40, 9000), day(2, 100)])), None, "견줄 날이 없으면 안 띄운다");
    assert_eq!(find_alarm(&d(vec![])), None);
}

#[test]
fn prune_alarm_reads_start_and_end_marks() {
    let tmp = engram_testkit::Tmp::new("prune-alarm");
    let sd = tmp.path();
    let at = |s: &str| parse_stamp(s).unwrap().0.micros;
    let now = at("2026-11-30T15:00:00+09:00");
    let put = |name: &str, text: &str| fs::write(sd.join(name), text).unwrap();
    assert_eq!(prune_alarm(sd, now), None, "표식이 없으면(옛 판) 적지 않는다");
    put("prune-last-start", "2026-11-30T14:17:05+09:00 pid=1\n");
    put("prune-last-end", "2026-11-30T14:17:06+09:00 rc=0\n");
    assert_eq!(prune_alarm(sd, now), None, "한 시간 안에 돌고 끝남");
    put("prune-last-start", "2026-11-30T11:59:00+09:00 pid=1\n");
    put("prune-last-end", "2026-11-30T11:59:01+09:00 rc=0\n");
    assert_eq!(prune_alarm(sd, now), Some("백업 정리가 3시간 넘게 실행 안 됨"), "launchd 가 안 띄움");
    put("prune-last-start", "2026-11-30T14:17:05+09:00 pid=1\n");
    put("prune-last-end", "2026-11-30T13:17:06+09:00 rc=0\n");
    assert_eq!(prune_alarm(sd, now), Some("백업 정리가 끝나지 않음"), "시작 뒤 43분 끝 표식 없음");
    assert_eq!(prune_alarm(sd, at("2026-11-30T14:40:00+09:00")), None, "30분 안이면 아직 도는 중으로 본다");
    fs::remove_file(sd.join("prune-last-end")).unwrap();
    assert_eq!(prune_alarm(sd, now), Some("백업 정리가 끝나지 않음"), "끝 표식이 아예 없음");
    put("prune-last-start", "깨진 글\n");
    assert_eq!(prune_alarm(sd, now), None, "못 읽으면 적지 않는다");
}

#[test]
fn missed_batches_get_one_line_each() {
    let tmp = engram_testkit::Tmp::new("missed-alarm");
    let sd = tmp.path();
    let at = |s: &str| parse_stamp(s).unwrap().0.micros;
    let now = at("2026-12-18T12:00:00+09:00");
    let put = |src: &str, stamp: &str| fs::write(sd.join(format!("last-ok-{src}")), format!("{stamp} rc=0\n")).unwrap();
    let none = || -> Vec<&'static str> { panic!("오래된 것이 없으면 launchctl 을 부르지 않는다") };
    let on = Vec::new;
    assert!(missed_alarms(sd, now, None, &[], none).is_empty(), "표식이 없으면(옛 판) 적지 않는다");
    put("agent-report", "2026-12-16T13:00:00+09:00");
    put("pg-tests", "2026-12-18T10:30:00+09:00");
    assert!(missed_alarms(sd, now, Some(at("2026-12-17T04:00:00+09:00")), &[], none).is_empty(), "47시간, 1시간 반");
    put("agent-report", "2026-12-16T11:00:00+09:00");
    put("agent-models", "2026-12-15T11:00:00+09:00");
    put("audit", "깨진 글");
    put("pg-tests", "2026-12-18T09:00:00+09:00");
    assert_eq!(
        missed_alarms(sd, now, Some(at("2026-12-16T04:00:00+09:00")), &[], on),
        [
            "하루 AI 리포트 2일 넘게 실행 안 됨",
            "AI 모델 목록 갱신 2일 넘게 실행 안 됨",
            "복원 점검 2일 넘게 실행 안 됨",
            "DB 업데이트 뒤 시험 2시간 넘게 실행 안 됨"
        ],
        "못 읽는 표식(audit)은 적지 않는다"
    );
    assert_eq!(
        missed_alarms(sd, now, None, &["agent-models"], || vec!["engram-pg-tests"]),
        ["하루 AI 리포트 2일 넘게 실행 안 됨"],
        "장애가 이미 떠 있거나 꺼 둔 배치는 겹쳐 적지 않는다"
    );
}
