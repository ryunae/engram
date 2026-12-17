//! 저장소 `bin/engram-agent` 입구를 가짜 `current/engram-agent` 로 돌린다.
//! 하루 한 번 도는 리포트가 실패하면 장애 기록(`state/incidents.tsv`)에 한 줄 남아 상태 화면 띠에 뜨고, 다음 성공이 닫는지 본다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use engram_testkit::Tmp;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/engram-agent");

fn put(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// 가짜 실행 파일이 `rc` 로 끝나게 하고 입구를 `args` 로 부른다. (종료 코드, 표준 오류)
fn run(root: &Path, rc: i32, args: &[&str]) -> (i32, String) {
    put(
        &root.join("current/engram-agent"),
        &format!("#!/bin/sh\n[ {rc} = 0 ] || echo 'engram-agent: 문맥이 40000자를 넘어 멈춤' >&2\nexit {rc}\n"),
    );
    let o = Command::new("/bin/sh").arg(root.join("bin/engram-agent")).args(args).env("TMPDIR", root).output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// 장애 기록의 (출처, 종류, 글) 줄들.
fn lines(root: &Path) -> Vec<(String, String, String)> {
    fs::read_to_string(root.join("state/incidents.tsv"))
        .unwrap_or_default()
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.splitn(4, '\t').collect();
            (f[1].to_owned(), f[2].to_owned(), f[3].to_owned())
        })
        .collect()
}

#[test]
fn failing_report_opens_an_incident_and_success_closes_it() {
    let tmp = Tmp::new("agent-incident");
    let root = tmp.path();
    put(&root.join("bin/engram-agent"), &fs::read_to_string(SCRIPT).unwrap());
    fs::create_dir_all(root.join("state")).unwrap();

    let (rc, err) = run(root, 1, &["run", "report", "--day", "today"]);
    assert_eq!(rc, 1, "종료 코드는 그대로 넘긴다");
    assert!(err.contains("40000자를 넘어 멈춤"), "오류는 launchd 로그에도 남는다: {err}");
    let fail = ("agent-report".to_owned(), "fail".to_owned(), "실패 rc=1 engram-agent: 문맥이 40000자를 넘어 멈춤".to_owned());
    assert_eq!(lines(root), std::slice::from_ref(&fail));

    run(root, 1, &["run", "report"]);
    assert_eq!(lines(root).len(), 1, "같은 실패는 다시 안 쓴다");
    let mark = root.join("state/last-ok-agent-report");
    assert!(!mark.exists(), "실패는 성공 표식을 안 쓴다");

    assert_eq!(run(root, 0, &["run", "report"]).0, 0);
    run(root, 0, &["run", "report"]);
    assert_eq!(lines(root), [fail, ("agent-report".to_owned(), "ok".to_owned(), "성공".to_owned())], "성공은 열린 장애를 한 번만 닫는다");
    assert!(fs::read_to_string(&mark).unwrap().ends_with("+09:00 rc=0\n"), "성공 시각 표식(상태 화면 「제때 안 돎」)");

    run(root, 1, &["run", "jobs"]);
    assert_eq!(lines(root).len(), 2, "매분 도는 jobs 는 기록하지 않는다");
    assert!(
        fs::read_dir(root).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with("engram-agent.")),
        "임시 파일을 지운다"
    );
}
