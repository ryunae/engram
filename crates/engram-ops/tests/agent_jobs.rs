//! `engram-agent jobs`: 화면이 맡긴 일(agent.jobs)을 집어 돌리고 닫는다. 담당이 없거나 모르는 일은 실패로 닫고 다음 일로 간다.
//! AI CLI 는 띄우지 않는다(돌릴 수 없는 일만 넣는다). 모델 목록이 비었으면 `jobs` 가 하루 한 번 채운다(망에는 나가지 않는다:
//! 키 폴더는 비우고 agy 는 가짜를 쓴다).

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use engram_testkit::Tmp;
use engram_testkit::db::{TestDb, base};

#[test]
fn jobs_are_taken_and_closed() {
    let db = TestDb::migrated("agent_jobs");
    let tmp = Tmp::new("agent_jobs");
    let bin = tmp.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let agy = bin.join("agy");
    std::fs::write(&agy, "#!/bin/sh\n[ \"$1\" = models ] || exit 9\nprintf 'gemini-3-flash\\tGemini 3 Flash\\n'\n").unwrap();
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let state = tmp.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let mut agent = toml::Table::new();
    agent.insert("key_dir".into(), toml::Value::String(tmp.join("no-keys").to_string_lossy().into_owned()));
    let conf = base().write(
        &tmp.join("engram.toml"),
        &[
            ("db.name", toml::Value::String(db.name.clone())),
            ("agent", toml::Value::Table(agent)),
            ("paths.state_dir", toml::Value::String(state.to_string_lossy().into_owned())),
        ],
    );
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let run = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_engram-agent"))
            .args(["jobs", "--config", &conf.to_string_lossy()])
            .args(extra)
            .env("PATH", &path)
            .output()
            .unwrap();
        (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    let add = |module: &str, kind: &str| {
        db.scalar(&format!(
            "with x as (insert into agent.jobs (module, kind, target, asked_by) values ('{module}', '{kind}', 1, 'user') returning id) select id from x"
        ))
        .unwrap()
    };

    let (code, out, err) = run(&["--dry-run"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(db.scalar("select count(*) from agent.models").unwrap(), "0", "미리 보기는 모델 목록을 채우지 않는다");

    let (code, out, err) = run(&[]);
    assert_eq!(code, Some(0), "할 일이 없으면 조용히 끝난다 {out}{err}");
    assert!(out.contains("claude 3개를 넣음") && out.contains("gemini 1개를 넣음"), "빈 모델 목록은 jobs 가 채운다 {out}{err}");
    assert!(state.join("agent-models.stamp").is_file(), "시도한 시각을 남긴다");
    db.scalar("delete from agent.models").unwrap();
    let (code, out, _) = run(&[]);
    assert_eq!(code, Some(0));
    assert!(!out.contains("를 넣음"), "하루 안에는 다시 시도하지 않는다 {out}");
    assert_eq!(db.scalar("select count(*) from agent.models").unwrap(), "0");

    // 원고 자리는 끔(처음 값): 맡긴 뒤 담당을 끈 것과 같다. 모르는 일도 실패로 닫는다
    let off = add("manuscript", "check");
    let odd = add("report", "dance");
    let (code, out, _) = run(&["--dry-run"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("기다리는 일 2개") && out.contains(&format!("#{off} manuscript/check")), "{out}");
    assert_eq!(db.scalar("select count(*) from agent.jobs where state = 'queued'").unwrap(), "2", "미리 보기는 집지 않는다");

    let (code, out, err) = run(&[]);
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(err.contains("실행기가 맡을 AI 가 없다") && err.contains("모르는 일 report/dance"), "{err}");
    assert_eq!(
        db.scalar(&format!("select string_agg(state, ',' order by id) from agent.jobs where id in ({off}, {odd})")).unwrap(),
        "failed,failed"
    );
    assert_eq!(db.scalar("select count(*) from agent.jobs where finished_at is null").unwrap(), "0");
}
