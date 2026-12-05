//! 저장소 `bin/engram-check` 의 의존성 취약점 단계를 가짜 `cargo` 로 돌린다.
//! 취약점이면 멈추는지, cargo-audit 이 없거나 권고 DB 를 못 받았으면 건너뛰고 마지막 줄에 적는지,
//! DB 갱신만 실패했으면 받아 둔 DB 로 보는지 본다.
//! 건너뛴 검사가 `bin/engram-merge` 가 찾는 줄을 남기는지도 본다. 그 줄이 있어야 상태 설명에 「의존성 검사 건너뜀」이 붙고 배포가 멈춘다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use engram_testkit::Tmp;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/engram-check");

/// 가짜 cargo. `audit --version` 은 `$VERSION_RC`, DB 를 받는 `audit` 은 `$FETCH_RC`, 받아 둔 DB 로 보는 `audit` 은 `$LOCAL_RC` 로 끝난다.
const CARGO: &str = r#"#!/bin/sh
echo "$*" >>"$CALLS"
[ "$1" = audit ] || exit 0
case " $* " in
  *" --version "*) exit "$VERSION_RC" ;;
  *" --no-fetch "*) echo "local db"; exit "$LOCAL_RC" ;;
  *) echo "fetch db"; exit "$FETCH_RC" ;;
esac
"#;

struct Run {
    rc: i32,
    out: String,
    err: String,
    calls: String,
}

fn check(version_rc: i32, fetch_rc: i32, local_rc: i32, have_db: bool, env: &[(&str, &str)]) -> Run {
    let tmp = Tmp::new("check-audit-test");
    let (repo, fake, home) = (tmp.join("repo"), tmp.join("fake"), tmp.join("cargo-home"));
    fs::create_dir_all(repo.join("bin")).unwrap();
    fs::create_dir_all(&fake).unwrap();
    fs::create_dir_all(&home).unwrap();
    if have_db {
        fs::create_dir_all(home.join("advisory-db")).unwrap();
    }
    fs::copy(SCRIPT, repo.join("bin/engram-check")).unwrap();
    fs::write(fake.join("cargo"), CARGO).unwrap();
    fs::set_permissions(fake.join("cargo"), fs::Permissions::from_mode(0o755)).unwrap();
    let init = Command::new("git").args(["init", "-q"]).current_dir(&repo).env("GIT_CONFIG_GLOBAL", "/dev/null").status().unwrap();
    assert!(init.success());
    let path = format!("{}:{}", fake.display(), std::env::var("PATH").unwrap());
    let o = Command::new("sh")
        .arg("bin/engram-check")
        .current_dir(&repo)
        .env("PATH", path)
        .env("CARGO_HOME", &home)
        .env("CALLS", tmp.join("calls"))
        .env("VERSION_RC", version_rc.to_string())
        .env("FETCH_RC", fetch_rc.to_string())
        .env("LOCAL_RC", local_rc.to_string())
        .env_remove("ENGRAM_CHECK_AUDIT")
        .env_remove("ENGRAM_CHECK_JOBS")
        .env_remove("ENGRAM_CHECK_FAILED")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    Run {
        rc: o.status.code().unwrap(),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
        calls: fs::read_to_string(tmp.join("calls")).unwrap_or_default(),
    }
}

fn last(out: &str) -> &str {
    out.lines().last().unwrap_or("")
}

#[test]
fn clean_lockfile_passes_and_runs_the_rest() {
    let r = check(0, 0, 0, true, &[]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(last(&r.out), "engram-check: 모두 통과");
    assert!(!r.calls.contains("--no-fetch"), "{}", r.calls);
    // 경계 검사 뒤, clippy 앞에서 돈다
    let pos = |needle: &str| r.calls.find(needle).unwrap_or_else(|| panic!("{needle} 없음: {}", r.calls));
    assert!(pos("check-boundary") < pos("audit -q") && pos("audit -q") < pos("clippy"), "{}", r.calls);
    assert!(r.calls.contains("check-tests"), "{}", r.calls);
}

#[test]
fn vulnerability_stops_before_clippy() {
    // DB 를 받았든 못 받았든 받아 둔 DB 로도 실패하면 취약점이다
    let r = check(0, 1, 1, true, &[]);
    assert_eq!(r.rc, 1);
    assert!(r.err.contains("의존성 취약점 검사 실패"), "{}", r.err);
    assert!(!r.calls.contains("clippy"), "{}", r.calls);
    assert!(!r.out.contains("모두 통과"), "{}", r.out);
}

#[test]
fn missing_tool_is_skipped_and_named_in_the_last_line() {
    let r = check(101, 0, 0, true, &[]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(last(&r.out).starts_with("engram-check: 모두 통과(의존성 취약점 검사는 건너뜀: cargo-audit 없음"), "{}", r.out);
    assert!(r.err.contains("cargo install cargo-audit --locked"), "{}", r.err);
    assert!(!r.calls.contains("audit -q"), "{}", r.calls);
    assert!(r.calls.contains("clippy"), "{}", r.calls);
}

#[test]
fn stale_db_is_used_when_refresh_fails() {
    let r = check(0, 1, 0, true, &[]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(last(&r.out), "engram-check: 모두 통과");
    assert!(r.err.contains("받아 둔 DB 로"), "{}", r.err);
    assert!(r.calls.contains("audit -q --no-fetch --stale"), "{}", r.calls);
}

#[test]
fn no_db_and_no_network_is_skipped() {
    let r = check(0, 1, 1, false, &[]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(last(&r.out), "engram-check: 모두 통과(의존성 취약점 검사는 건너뜀: 권고 DB 를 받지 못함)");
    assert!(!r.calls.contains("--no-fetch"), "{}", r.calls);
}

#[test]
fn switch_off_skips_without_calling_audit() {
    let r = check(0, 1, 1, true, &[("ENGRAM_CHECK_AUDIT", "0")]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(last(&r.out), "engram-check: 모두 통과(의존성 취약점 검사는 건너뜀: ENGRAM_CHECK_AUDIT=0)");
    assert!(!r.calls.contains("audit"), "{}", r.calls);
}

/// `bin/engram-merge` 가 검사 기록에서 찾는 줄(`^engram-check: .*의존성 취약점 검사.*건너`).
/// 있으면 상태 설명 끝에 「의존성 검사 건너뜀」을 붙이고, `bin/engram-deploy` 는 그 통과를 배포하지 않는다.
fn says_skipped(line: &str) -> bool {
    line.strip_prefix("engram-check: ").and_then(|l| l.split_once("의존성 취약점 검사")).is_some_and(|(_, rest)| rest.contains("건너"))
}

#[test]
fn every_skip_leaves_the_lines_engram_merge_looks_for() {
    // 까닭이 무엇이든 주의 줄(표준 오류)과 마지막 줄(표준 출력)에 남는다. 다시 돌려 통과한 검사는 마지막 줄이 없어 주의 줄만 남는다
    for r in [check(101, 0, 0, true, &[]), check(0, 1, 1, false, &[]), check(0, 1, 1, true, &[("ENGRAM_CHECK_AUDIT", "0")])] {
        assert_eq!(r.rc, 0, "{}", r.err);
        assert!(says_skipped(last(&r.out)), "{}", r.out);
        assert!(r.err.lines().any(says_skipped), "{}", r.err);
    }
    // 검사를 돈 통과(받아 둔 DB 로 본 것 포함)에는 없다
    for r in [check(0, 0, 0, true, &[]), check(0, 1, 0, true, &[])] {
        assert_eq!(r.rc, 0, "{}", r.err);
        assert!(!r.out.lines().chain(r.err.lines()).any(says_skipped), "{}{}", r.out, r.err);
    }
}
