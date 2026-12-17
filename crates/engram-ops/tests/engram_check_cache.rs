//! 저장소 `bin/engram-check` 의 빌드 캐시 치우기를 가짜 `cargo`·`du` 로 돌린다.
//! 통과하면 최근 통과한 검사 N번 동안 안 쓴 증분 캐시 폴더만 지우는지(기록이 N번이 안 되면 두는지, 실패한 검사는 세지 않는지),
//! 저장소 target(release 뺌)이 상한을 넘으면 다시 만들 수 있는 것부터 비우고 release·검사 체크아웃은 두는지,
//! 검사가 실패했으면 그 검사가 쓰던 캐시는 비우지 않는지, 디스크가 모자라면 경고하는지 본다.
//! 치운 결과는 「모두 통과」 줄 앞에 찍혀야 한다(bin/engram-merge 가 마지막 줄을 본다).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use engram_testkit::Tmp;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/engram-check");

/// 가짜 cargo. clippy 를 부르면 `$BUILD`(줄마다 폴더)를 만들거나 새로 바꾼다(그 크레이트를 다시 컴파일한 흉내).
/// `$FAIL` 이 있으면 clippy 가 실패한다.
const CARGO: &str = r#"#!/bin/sh
[ "$1" = clippy ] || exit 0
[ -z "$FAIL" ] || exit 101
printf '%s\n' "$BUILD" | while IFS= read -r d; do
  [ -n "$d" ] || continue
  mkdir -p "$d/s-new" && touch "$d"
done
exit 0
"#;

/// 가짜 du(-sk). 파일 하나를 1GB 로 센다
const DU: &str = r#"#!/bin/sh
p=$2
n=$(find "$p" -type f 2>/dev/null | wc -l | tr -d ' ')
printf '%s\t%s\n' $((n * 1048576)) "$p"
"#;

struct Run {
    rc: i32,
    out: String,
    err: String,
}

fn put(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn exe(path: &Path, body: &str) {
    put(path, body);
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// 파일·폴더를 오래된 것으로 만든다. `when` 은 touch -t 꼴
fn age(path: &Path, when: &str) {
    let o = Command::new("touch").args(["-h", "-t", when]).arg(path).output().unwrap();
    assert!(o.status.success(), "touch {}: {}", path.display(), String::from_utf8_lossy(&o.stderr));
}

fn repo() -> (Tmp, PathBuf) {
    let tmp = Tmp::new("check-cache-test");
    let repo = tmp.join("repo");
    fs::create_dir_all(repo.join("bin")).unwrap();
    fs::copy(SCRIPT, repo.join("bin/engram-check")).unwrap();
    exe(&tmp.join("fake/cargo"), CARGO);
    exe(&tmp.join("fake/du"), DU);
    let init = Command::new("git").args(["init", "-q"]).current_dir(&repo).env("GIT_CONFIG_GLOBAL", "/dev/null").status().unwrap();
    assert!(init.success());
    (tmp, repo)
}

fn check(tmp: &Tmp, build: &[PathBuf], env: &[(&str, &str)]) -> Run {
    let repo = tmp.join("repo");
    let path = format!("{}:{}", tmp.join("fake").display(), std::env::var("PATH").unwrap());
    let build: Vec<String> = build.iter().map(|p| p.display().to_string()).collect();
    let o = Command::new("sh")
        .arg("bin/engram-check")
        .current_dir(&repo)
        .env("PATH", path)
        .env("BUILD", build.join("\n"))
        .env("ENGRAM_CHECK_AUDIT", "0")
        .env("ENGRAM_CHECK_MIN_FREE_GB", "0")
        // 상한 시험에서 검사 기록 파일이 크기(가짜 du)에 섞이지 않게 기본은 끈다
        .env("ENGRAM_CHECK_INC_RUNS", "0")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("ENGRAM_CHECK_JOBS")
        .env_remove("ENGRAM_CHECK_FAILED")
        .env_remove("ENGRAM_CHECK_TARGET_MAX_GB")
        .env_remove("FAIL")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    Run {
        rc: o.status.code().unwrap(),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    }
}

fn last(out: &str) -> &str {
    out.lines().last().unwrap_or("")
}

fn runs(target: &Path) -> usize {
    fs::read_dir(target.join(".engram-check-runs")).map(|d| d.count()).unwrap_or(0)
}

/// 증분 캐시 크레이트 폴더를 만들고 오래된 것으로 만든다
fn inc(dir: &Path) {
    put(&dir.join("s-old/q"), "x");
    for p in [dir.join("s-old/q"), dir.join("s-old"), dir.to_path_buf()] {
        age(&p, "200101010000");
    }
}

#[test]
fn unused_incremental_dirs_go_after_n_passing_runs() {
    let (tmp, repo) = repo();
    let t = repo.join("target");
    let (used, stale) = (t.join("debug/incremental/engram_cli-aaa"), t.join("debug/incremental/engram_cli-bbb"));
    let kit = t.join("testkit-bins/plain/debug/incremental/engram-zzz");
    inc(&used);
    inc(&stale);
    inc(&kit);
    put(&t.join("debug/deps/libkeep.rlib"), "x");
    let env = [("ENGRAM_CHECK_INC_RUNS", "2")];

    // 첫 검사: 통과한 기록이 1번뿐이라 아무것도 지우지 않는다
    let r = check(&tmp, std::slice::from_ref(&used), &env);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(stale.exists() && kit.exists(), "기록이 N번이 안 되면 둔다: {}", r.out);
    assert!(r.out.contains("아직 2번이 안 돼"), "{}", r.out);
    assert!(last(&r.out).starts_with("engram-check: 모두 통과"), "치운 결과는 마지막 줄 앞에 찍는다: {}", r.out);

    // 실패한 검사는 세지 않는다
    let r = check(&tmp, &[], &[("ENGRAM_CHECK_INC_RUNS", "2"), ("FAIL", "1")]);
    assert_ne!(r.rc, 0);
    assert_eq!(runs(&t), 1, "실패한 검사는 자기 기록을 지운다");
    assert!(stale.exists(), "실패하면 증분 캐시를 치우지 않는다");

    // 첫 기록을 오래된 것으로 만든다(첫 검사 뒤에 바뀐 것과 견주게)
    let first = fs::read_dir(t.join(".engram-check-runs")).unwrap().next().unwrap().unwrap().path();
    age(&first, "200501010000");
    age(&used, "201001010000");
    // 둘째 검사: 2번 중 가장 오래된 것(첫 검사) 뒤에 바뀐 used 는 두고, 그 전부터 그대로인 것은 지운다
    let r = check(&tmp, &[], &env);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(used.exists(), "최근 N번 안에 쓴 폴더는 둔다");
    assert!(!stale.exists() && !kit.exists(), "N번 동안 안 쓴 폴더는 지운다(testkit-bins 도): {}", r.out);
    assert!(t.join("debug/deps/libkeep.rlib").exists(), "증분 캐시 밖은 둔다");
    assert!(r.out.contains("증분 캐시 폴더 2개 지움"), "{}", r.out);
    assert_eq!(runs(&t), 2, "기록은 N개만 남긴다");

    // 셋째 검사: 이번에도 안 썼으므로 used 도 지운다
    let r = check(&tmp, &[], &env);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(!used.exists(), "{}", r.out);
    assert!(last(&r.out).starts_with("engram-check: 모두 통과"), "{}", r.out);
}

#[test]
fn incremental_cleanup_can_be_off_and_skips_symlinks() {
    let (tmp, repo) = repo();
    let t = repo.join("target");
    let stale = t.join("debug/incremental/a-1");
    inc(&stale);
    let r = check(&tmp, &[], &[("ENGRAM_CHECK_INC_RUNS", "0")]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(stale.exists() && runs(&t) == 0, "0 이면 끈다");

    // incremental 안 링크 폴더는 고르지 않고, 링크 너머도 지우지 않는다
    let out = tmp.join("outside/inc-x");
    inc(&out);
    std::os::unix::fs::symlink(&out, t.join("debug/incremental/link-1")).unwrap();
    age(&t.join("debug/incremental/link-1"), "200101010000");
    let r = check(&tmp, &[], &[("ENGRAM_CHECK_INC_RUNS", "1")]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(!stale.exists(), "N=1 이면 이번에 안 쓴 폴더는 바로 지운다: {}", r.out);
    assert!(out.join("s-old/q").exists() && t.join("debug/incremental/link-1").is_symlink(), "링크는 둔다");
}

/// 파일 n 개(가짜 du 로 n GB)를 둔다
fn gbs(dir: &Path, n: usize) {
    for i in 0..n {
        put(&dir.join(format!("f{i}")), "x");
    }
}

#[test]
fn target_over_cap_empties_rebuildable_dirs_first() {
    let (tmp, repo) = repo();
    let t = repo.join("target");
    gbs(&t.join("debug/deps"), 5);
    gbs(&t.join("testkit-bins/plain/debug"), 3);
    gbs(&t.join("merge/debug/deps"), 10);
    gbs(&t.join("release"), 40);
    gbs(&t.join("merge-wt/src"), 1);
    // 머지 검사처럼 target/merge 를 쓴다. 18GB+1GB(체크아웃) > 10GB → debug(5), testkit-bins(3) 를 비우면 11GB, 아직 넘어 merge/debug 까지
    let merge = t.join("merge");
    let r = check(&tmp, &[], &[("CARGO_TARGET_DIR", merge.to_str().unwrap()), ("ENGRAM_CHECK_TARGET_MAX_GB", "10")]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(!t.join("debug").exists() && !t.join("testkit-bins").exists(), "{}", r.out);
    assert!(!t.join("merge/debug").exists(), "그래도 넘으면 검사 캐시도 비운다: {}", r.out);
    assert!(t.join("release/f0").exists() && t.join("merge-wt/src/f0").exists(), "release·검사 체크아웃은 둔다");
    assert!(r.out.contains("target 19GB → 1GB(release 뺌, 상한 10GB)"), "{}", r.out);
    assert!(last(&r.out).starts_with("engram-check: 모두 통과"), "{}", r.out);

    // 상한 안이면 크기만 찍는다
    let r = check(&tmp, &[], &[("CARGO_TARGET_DIR", merge.to_str().unwrap()), ("ENGRAM_CHECK_TARGET_MAX_GB", "10")]);
    assert!(r.out.contains("빌드 캐시: target 1GB(release 뺌, 상한 10GB)"), "{}", r.out);
}

#[test]
fn stops_emptying_once_under_cap() {
    let (tmp, repo) = repo();
    let t = repo.join("target");
    gbs(&t.join("debug/deps"), 5);
    gbs(&t.join("testkit-bins/plain/debug"), 3);
    gbs(&t.join("merge/debug/deps"), 10);
    let merge = t.join("merge");
    let r = check(&tmp, &[], &[("CARGO_TARGET_DIR", merge.to_str().unwrap()), ("ENGRAM_CHECK_TARGET_MAX_GB", "13")]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(!t.join("debug").exists(), "{}", r.out);
    assert!(t.join("testkit-bins/plain/debug/f0").exists() && t.join("merge/debug/deps/f0").exists(), "상한 아래로 오면 멈춘다: {}", r.out);
}

#[test]
fn failed_check_keeps_its_own_cache_and_warns() {
    let (tmp, repo) = repo();
    let t = repo.join("target");
    gbs(&t.join("debug/deps"), 2);
    gbs(&t.join("merge/debug/deps"), 10);
    let merge = t.join("merge");
    let r = check(&tmp, &[], &[("CARGO_TARGET_DIR", merge.to_str().unwrap()), ("ENGRAM_CHECK_TARGET_MAX_GB", "5"), ("FAIL", "1")]);
    assert_ne!(r.rc, 0, "검사 결과는 그대로다");
    assert!(!t.join("debug").exists(), "검사가 안 쓰는 캐시는 실패해도 비운다: {}", r.out);
    assert!(t.join("merge/debug/deps/f0").exists(), "실패한 검사가 쓰던 캐시는 다시 돌릴 시험을 위해 둔다");
    assert!(r.err.contains("상한 5GB 를 넘습니다"), "{}", r.err);

    // 사람이 저장소에서 돌린 검사(./target)면 target/merge 가 남의 캐시라 먼저 비운다
    let r = check(&tmp, &[], &[("ENGRAM_CHECK_TARGET_MAX_GB", "5")]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(!t.join("merge/debug").exists(), "{}", r.out);
}

#[test]
fn cap_can_be_turned_off() {
    let (tmp, repo) = repo();
    let t = repo.join("target");
    gbs(&t.join("debug/deps"), 50);
    let r = check(&tmp, &[], &[("ENGRAM_CHECK_TARGET_MAX_GB", "0")]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(t.join("debug/deps/f0").exists() && !r.out.contains("상한"), "{}", r.out);
}

#[test]
fn low_disk_warns_loudly_but_runs() {
    let (tmp, _) = repo();
    let r = check(&tmp, &[], &[("ENGRAM_CHECK_MIN_FREE_GB", "999999999")]);
    assert_eq!(r.rc, 0, "경고만 하고 검사는 돈다: {}", r.err);
    assert!(r.err.contains("!!! 주의: 디스크 남은 공간이"), "{}", r.err);
    let r = check(&tmp, &[], &[]);
    assert!(!r.err.contains("디스크 남은 공간"), "0 이면 끈다: {}", r.err);
}

/// `줄` 줄짜리 Rust 파일을 두고 git 에 올린다(구조 줄은 `git ls-files` 를 센다)
fn rs(repo: &Path, path: &str, lines: usize) {
    put(&repo.join(path), &"x\n".repeat(lines));
    let o = Command::new("git").args(["add", path]).current_dir(repo).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn structure_line(out: &str) -> &str {
    out.lines().find(|l| l.contains("구조:")).unwrap_or("")
}

/// 지난번 통과한 검사와 견줘 3000줄 넘는 새 파일이나 화면 크레이트 몫이 2%p 넘게 오르면 구조 줄 앞에 「주의」를 붙인다.
/// 멈추지 않고, 견줄 값은 통과한 검사만 바꾼다.
#[test]
fn structure_line_warns_when_it_grows_against_the_last_pass() {
    let (tmp, repo) = repo();
    rs(&repo, "crates/engram-statuspage/src/a.rs", 100);
    rs(&repo, "crates/engram-core/src/b.rs", 900);

    // 처음: 견줄 값이 없어 주의 없이 찍고, 통과했으니 값을 남긴다
    let r = check(&tmp, &[], &[]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(
        structure_line(&r.out),
        "engram-check: 구조: 줄 수 상위 5 engram-core/src/b.rs 900, engram-statuspage/src/a.rs 100 | 화면 크레이트 10%(100/1000줄)"
    );
    assert!(repo.join(".git/engram-check-structure").exists());

    // 3000줄 넘는 새 파일. 몫은 그대로(코어 쪽만 늘어 오히려 내려감)
    rs(&repo, "crates/engram-core/src/big.rs", 3001);
    let r = check(&tmp, &[], &[]);
    assert_eq!(r.rc, 0, "주의는 검사를 멈추지 않는다: {}", r.err);
    assert!(structure_line(&r.out).starts_with("engram-check: 주의(3000줄 넘는 새 파일 crates/engram-core/src/big.rs) 구조:"), "{}", r.out);
    assert!(last(&r.out).starts_with("engram-check: 모두 통과"), "{}", r.out);

    // 통과한 값과 같으면 주의가 없다
    let r = check(&tmp, &[], &[]);
    assert!(structure_line(&r.out).starts_with("engram-check: 구조:"), "{}", r.out);

    // 화면 크레이트 몫이 2%p 넘게 오름(100/4001 → 300/4201, 2.4% → 7.1%). 실패한 검사는 값을 바꾸지 않는다
    rs(&repo, "crates/engram-statuspage/src/a.rs", 300);
    let r = check(&tmp, &[], &[("FAIL", "1")]);
    assert_ne!(r.rc, 0);
    assert!(structure_line(&r.out).starts_with("engram-check: 주의(화면 크레이트 몫 +4.7%p) 구조:"), "{}", r.out);
    let r = check(&tmp, &[], &[]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(
        structure_line(&r.out).starts_with("engram-check: 주의(화면 크레이트 몫 +4.7%p) 구조:"),
        "실패한 검사의 값과 견주지 않는다: {}",
        r.out
    );
    let r = check(&tmp, &[], &[]);
    assert!(structure_line(&r.out).starts_with("engram-check: 구조:"), "{}", r.out);

    // 2%p 까지는 주의가 없다(300/4201=71‰ → 380/4281=88‰, +1.7%p)
    rs(&repo, "crates/engram-statuspage/src/a.rs", 380);
    let r = check(&tmp, &[], &[]);
    assert!(structure_line(&r.out).starts_with("engram-check: 구조:"), "{}", r.out);
}
