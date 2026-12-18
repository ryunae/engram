//! `bin/engram-bot-add`: 새 봇 붙이기. 가짜 운영 폴더(`current/` 의 engram-token·engram-cli 는 셸 흉내)로만 돌린다.
//! 실제 설정·토큰·DB 는 안 건드린다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use engram_testkit::{Checks, Tmp};

fn stub(path: &std::path::Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn engram_bot_add() {
    let ops = Tmp::new("bot-add-test");
    let cur = ops.join("current");
    fs::create_dir_all(&cur).unwrap();
    let calls = ops.join("calls.txt");
    let c = calls.display();
    // engram-token 흉내: 인자를 적고 --out 다음 인자에 가짜 토큰을 쓴다
    stub(
        &cur.join("engram-token"),
        &format!("echo \"token $*\" >> {c}\nwhile [ $# -gt 0 ]; do [ \"$1\" = --out ] && echo egt_fake > \"$2\"; shift; done"),
    );
    stub(&cur.join("engram-cli"), &format!("echo \"cli $*\" >> {c}\nexit ${{DOCTOR_RC:-0}}"));
    let conf = ops.join("engram.toml");
    let tokens = ops.join("tokens");
    fs::write(&conf, format!("engram_actors = [\n  \"user\",\n  \"bot1\",\n]\ntoken_dir = \"{}\"\n", tokens.display())).unwrap();
    let run = |args: &[&str], rc: &str| {
        let o = Command::new("/bin/bash")
            .arg(format!("{}/bin/engram-bot-add", engram_ops::root()))
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", ops.path())
            .env("ENGRAM_OPS", ops.path())
            .env("ENGRAM_CONFIG", &conf)
            .env("DOCTOR_RC", rc)
            .output()
            .unwrap();
        (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    let called = || fs::read_to_string(&calls).unwrap_or_default();
    let mut t = Checks::new("test_engram_bot_add");

    let (rc, out) = run(&["bot2", "--scope", "read,work"], "0");
    t.check_d(
        "B1 기본은 할 일만: 없는 이름표를 알려 주고 아무것도 안 부름",
        rc == 0 && out.contains("engram_actors 에 없어요") && out.contains("--apply") && called().is_empty(),
        format!("rc={rc} {out}"),
    );
    let (rc, out) = run(&["bot2", "--scope", "read", "--apply"], "0");
    t.check_d(
        "B2 없는 이름표에 --apply → 2, 토큰 없음",
        rc == 2 && called().is_empty() && !tokens.join("bot2").exists(),
        format!("rc={rc} {out}"),
    );

    let (rc, out) = run(&["bot1", "--scope", "remote", "--apply"], "0");
    let log = called();
    t.check_d(
        "B3 있는 이름표(여러 줄 배열) --apply → 토큰 파일, remote 는 90일, 점검, 줄 글",
        rc == 0
            && log.contains(&format!("--new bot1 --scope remote --days 90 --note engram-bot-add --out {}/bot1", tokens.display()))
            && log.contains("cli doctor --actor bot1")
            && out.contains("봇에게 줄 글")
            && out.contains("도구 brief")
            && !out.contains("egt_fake"),
        format!("rc={rc} {out}\n{log}"),
    );
    let (rc, out) = run(&["bot1", "--scope", "read", "--apply"], "0");
    t.check_d("B4 토큰 파일이 있으면 2", rc == 2 && out.contains("이미 있어요"), format!("rc={rc} {out}"));

    fs::remove_file(tokens.join("bot1")).unwrap();
    let (rc, out) = run(&["bot1", "--scope", "read,work", "--apply"], "1");
    t.check_d(
        "B5 점검이 실패하면 1, 줄 글 없음, 기본 366일",
        rc == 1 && !out.contains("봇에게 줄 글") && called().contains("--scope read,work --days 366"),
        format!("rc={rc} {out}"),
    );
    let (rc, _) = run(&["../x", "--scope", "read"], "0");
    t.check_d("B6 경로를 벗어나는 이름표 → 2", rc == 2, format!("rc={rc}"));
}
