//! `engram-agent models`: 공식 모델 목록을 agent.models 에 채운다. 키가 없으면 Claude 는 별칭, Gemini 는 로그인된 `agy models`(effort 접미사는 바탕 모델로 묶음).
//! 망에는 나가지 않는다(키 폴더를 비워 두고 agy 는 가짜를 쓴다).

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use engram_testkit::Tmp;
use engram_testkit::db::{TestDb, base};

#[test]
fn models_fill_from_aliases_and_agy() {
    let db = TestDb::migrated("agent_models");
    let tmp = Tmp::new("agent_models");
    let bin = tmp.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let agy = bin.join("agy");
    std::fs::write(&agy, "#!/bin/sh\n[ \"$1\" = models ] || exit 9\nprintf 'Fetching available models...\\ngemini-3.1-pro-low\\tGemini 3.1 Pro (Low)\\ngemini-3.1-pro-high\\tGemini 3.1 Pro (High)\\ngemini-3-flash\\tGemini 3 Flash\\nclaude-opus-5-5\\tClaude Opus 5.5\\n'\n")
        .unwrap();
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut agent = toml::Table::new();
    agent.insert("key_dir".into(), toml::Value::String(tmp.join("no-keys").to_string_lossy().into_owned()));
    let conf =
        base().write(&tmp.join("engram.toml"), &[("db.name", toml::Value::String(db.name.clone())), ("agent", toml::Value::Table(agent))]);
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let run = |extra: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_engram-agent"))
            .args(["models", "--config", &conf.to_string_lossy()])
            .args(extra)
            .env("PATH", &path)
            .output()
            .unwrap();
        (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    };

    // 미리 보기는 넣지 않는다
    let (code, out, err) = run(&["--dry-run"]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains("claude 3개: opus, sonnet, haiku") && out.contains("gemini 2개: gemini-3.1-pro, gemini-3-flash"), "{out}");
    assert_eq!(db.scalar("select count(*) from agent.models").unwrap(), "0");

    let (code, out, err) = run(&[]);
    assert_eq!(code, Some(0), "{out}{err}");
    let rows = db.scalar("select agent.model_list(null)").unwrap();
    let rows: serde_json::Value = serde_json::from_str(&rows).unwrap();
    let got: Vec<(String, String, usize)> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["engine"].as_str().unwrap().to_owned(), r["slug"].as_str().unwrap().to_owned(), r["efforts"].as_array().unwrap().len()))
        .collect();
    assert_eq!(got.len(), 5, "{rows}");
    assert!(
        got.contains(&("claude".into(), "opus".into(), 4))
            && got.contains(&("gemini".into(), "gemini-3-flash".into(), 0))
            && got.contains(&("gemini".into(), "gemini-3.1-pro".into(), 2)),
        "{got:?}"
    );

    // 다시 돌리면 줄은 그대로이고 본 때만 바뀐다. 목록에서 빠진 모델은 지우지 않는다
    db.scalar("with x as (update agent.models set seen_at = now() - interval '3 days' returning 1) select count(*) from x").unwrap();
    db.scalar("with x as (insert into agent.models (engine, slug, seen_at) values ('gemini', 'gemini-old', now() - interval '9 days') returning 1) select count(*) from x").unwrap();
    let (code, _, _) = run(&[]);
    assert_eq!(code, Some(0));
    assert_eq!(db.scalar("select count(*) from agent.models").unwrap(), "6");
    assert_eq!(db.scalar("select count(*) from agent.models where seen_at > now() - interval '1 hour'").unwrap(), "5");
}
