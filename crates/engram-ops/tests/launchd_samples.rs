//! launchd 견본: 정해진 때에 도는 작업은 `~/engram/current/` 실행 파일을 바로 띄우지 않는다.
//! 배포로 실행 파일이 바뀐 뒤 첫 실행이 "Launch Constraint Violation" 으로 막히고 launchd 가 작업을 내리기 때문이다
//! (2026-11-30 engram-prune·engram-agent-jobs). 대신 `/bin/sh ~/engram/bin/<입구>` 로 부른다.
//! 맥 전용(plutil).

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn sample(path: &Path) -> Value {
    let o = Command::new("/usr/bin/plutil").args(["-convert", "json", "-o", "-"]).arg(path).output().unwrap();
    assert!(o.status.success(), "{} 를 plutil 이 읽지 못한다", path.display());
    serde_json::from_slice(&o.stdout).unwrap()
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "맥 전용(plutil)")]
fn scheduled_jobs_go_through_sh() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../launchd");
    let mut bad = Vec::new();
    let mut seen = 0;
    for e in fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        let job = sample(&p);
        if job.get("StartInterval").is_none() && job.get("StartCalendarInterval").is_none() {
            continue;
        }
        seen += 1;
        let args: Vec<&str> = job["ProgramArguments"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        let ok = matches!(args.first(), Some(&"/bin/sh") | Some(&"/bin/bash"))
            && args.get(1).is_some_and(|a| a.starts_with("/Users/YOURNAME/engram/bin/"));
        if !ok {
            bad.push(format!("{}: {args:?}", p.file_name().unwrap().to_string_lossy()));
        }
    }
    assert!(seen >= 5, "정해진 때에 도는 견본이 너무 적다: {seen}");
    assert!(bad.is_empty(), "/bin/sh 입구를 거치지 않는 견본: {bad:?}");
}

#[test]
fn agent_entry_passes_args_and_rc() {
    let root = std::env::temp_dir().join(format!("engram-agent-entry-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bin")).unwrap();
    let entry = root.join("bin/engram-agent");
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bin/engram-agent"), &entry).unwrap();
    let run = |args: &[&str]| Command::new("/bin/sh").arg(&entry).args(args).output().unwrap();

    let o = run(&["jobs"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("실행 파일이 없습니다"));

    fs::create_dir_all(root.join("current")).unwrap();
    let tool = root.join("current/engram-agent");
    fs::write(&tool, "#!/bin/sh\necho \"got:$*\"\nexit 3\n").unwrap();
    Command::new("/bin/chmod").arg("+x").arg(&tool).status().unwrap();
    let o = run(&["run", "report", "--day", "today"]);
    assert_eq!(o.status.code(), Some(3));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "got:run report --day today");
    let _ = fs::remove_dir_all(&root);
}
