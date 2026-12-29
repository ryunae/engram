//! 저장소 `bin/engram-merge` 를 가짜 원격(맨 저장소)·가짜 명령(gh, cargo, sleep)·가짜 `bin/engram-check` 로 돌린다.
//! GitHub 머지 모습이 옛 바탕이면 PR 을 다시 읽게 하고 기다렸다 다시 보는지(상한을 넘으면 지금처럼 2 로 멈추는지, 충돌이면 바로 멈추는지),
//! 시험 단계에서 실패한 시험만 한 번 다시 돌리고 그 사실을 상태 설명과 flaky.tsv(30일 요약 줄)에 남기는지, 또 실패하면 멈추는지 본다.
//! GitHub 머지 모습이 옛 바탕이면 여기서 직접 합쳐 검사하는지, 진짜 충돌이면 멈추는지, 머지된 커밋이 검사한 모습과 다르면 상태를 failure 로 바꾸는지 본다.
//! 같은 내용(머지한 모습의 트리)이 통과한 적이 있으면 검사를 다시 돌리지 않고, 내용이 다르거나 껐거나 흔들린 통과면 다시 도는지 본다.
//! 검사 빌드 캐시(target/merge)에 남은 .o 만 치우고(증분 캐시는 bin/engram-check 몫), 그 밖(심볼릭 링크로 이어진 곳 포함)은 건드리지 않는지 본다.
//! 머지한 뒤 그 PR 브랜치를 꺼내 둔 작업 폴더(git worktree)의 `target/` 만 지우고, 저장소의 `target/`·소스·브랜치는 두는지,
//! 그 폴더에서 빌드가 돌고 있으면 두는지, 못 지워도 머지는 0 으로 끝나는지, 다른 작업 폴더는 며칠 빌드가 없던 것의 `target/` 만 지우는지 본다.
//! 의존성 취약점 검사를 건너뛴 통과면 상태 설명 끝에 「의존성 검사 건너뜀」을 붙이는지는 저장소의 진짜 `bin/engram-check` 로 본다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use engram_testkit::Tmp;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/engram-merge");
/// 가짜 cargo 가 `cargo run ... --bin migration-renumber -- <인자>` 를 받으면 진짜 도구를 돌린다
const RENUMBER: &str = env!("CARGO_BIN_EXE_migration-renumber");

fn put(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn git(repo: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

#[derive(Clone, Copy, PartialEq)]
enum Base {
    /// 머지 모습이 처음부터 지금 바탕이다
    Fresh,
    /// 옛 바탕이다가 한 번 기다리면 새로 만들어진다
    StaleOnce,
    /// 끝까지 옛 바탕이다
    StaleForever,
    /// 바탕과 충돌한다(GitHub 가 mergeable false)
    Conflict,
}

#[derive(Clone, Copy, PartialEq)]
enum Check {
    Pass,
    /// 시험 `n` 개가 실패하고 다시 돌리면 `rerun_ok` 대로다
    Flaky {
        n: usize,
        rerun_ok: bool,
    },
}

struct Run {
    /// 시험이 끝날 때까지 임시 폴더를 남긴다
    tmp: Tmp,
    rc: i32,
    err: String,
    /// 가짜 gh·cargo·sleep 이 받은 것
    calls: String,
}

/// GitHub 머지 모습만 쓰는 예전 길(`ENGRAM_MERGE_LOCAL=0`)
const WAIT_ONLY: &[(&str, &str)] = &[("ENGRAM_MERGE_LOCAL", "0")];

fn merge(base: Base, check: Check) -> Run {
    merge_with(base, check, |_, _| {})
}

/// `prep(임시 폴더, 저장소)` 는 머지 스크립트를 돌리기 바로 전에 부른다
fn merge_with(base: Base, check: Check, prep: impl FnOnce(&Path, &Path)) -> Run {
    merge_env(base, check, &[], prep)
}

/// 같은 임시 폴더에서 머지 스크립트를 한 번 더 돌린다(가짜 gh 는 머지하지 않으므로 PR 은 그대로 열려 있다)
fn again(r: Run, env: &[(&str, &str)]) -> Run {
    run(r.tmp, env)
}

fn run(tmp: Tmp, env: &[(&str, &str)]) -> Run {
    let (repo, fake, calls) = (tmp.join("repo"), tmp.join("fake"), tmp.join("calls"));
    let o = Command::new("/bin/sh")
        .arg(repo.join("bin/engram-merge"))
        .arg("1")
        .current_dir(&repo)
        .env_clear()
        .env("HOME", tmp.path())
        .env("TMPDIR", tmp.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("ENGRAM_MERGE_TRIES", "3")
        .env("PATH", format!("{}:/usr/bin:/bin", fake.display()))
        .envs(env.iter().copied())
        .output()
        .unwrap();
    Run {
        tmp,
        rc: o.status.code().unwrap_or(-1),
        err: String::from_utf8_lossy(&o.stderr).into_owned() + &String::from_utf8_lossy(&o.stdout),
        calls: fs::read_to_string(&calls).unwrap_or_default(),
    }
}

fn merge_env(base: Base, check: Check, env: &[(&str, &str)], prep: impl FnOnce(&Path, &Path)) -> Run {
    let tmp = Tmp::new("merge-test");
    let (origin, repo, fake) = (tmp.join("origin.git"), tmp.join("repo"), tmp.join("fake"));
    let calls = tmp.join("calls");
    fs::create_dir_all(&repo).unwrap();
    git(tmp.path(), &["init", "-q", "--bare", origin.to_str().unwrap()]);
    git(&repo, &["init", "-q"]);
    git(&repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
    fs::create_dir_all(repo.join("bin")).unwrap();
    fs::copy(SCRIPT, repo.join("bin/engram-merge")).unwrap();
    // 시험 단계에서 실패한 시험을 ENGRAM_CHECK_FAILED 에 적는 진짜 검사 흉내
    let check_body = match check {
        Check::Pass => format!("#!/bin/sh\necho engram-check >> {}\necho 'engram-check: 모두 통과'\n", calls.display()),
        Check::Flaky { n, .. } => {
            let lines: String = (0..n).map(|i| format!("-p engram-statuspage --test browser_x\\tflaky_{i}\\n")).collect();
            format!(
                "#!/bin/sh\n[ -n \"$ENGRAM_CHECK_FAILED\" ] || exit 9\nprintf '%b' '{lines}' > \"$ENGRAM_CHECK_FAILED\"\necho 'test result: FAILED'\nexit 101\n"
            )
        }
    };
    put(&repo.join("bin/engram-check"), &check_body);
    fs::write(repo.join(".gitignore"), "target/\n").unwrap();
    fs::write(repo.join("a"), "a").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "a"]);
    let a = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "-qb", "pr"]);
    fs::write(repo.join("p"), "p").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "p"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    // 옛 바탕(a) 위 머지 모습
    git(&repo, &["checkout", "-q", "--detach", &a]);
    git(&repo, &["merge", "-q", "--no-ff", "--no-edit", "pr"]);
    let old = git(&repo, &["rev-parse", "HEAD"]);
    // 바탕이 앞으로 간다(b). 새 바탕 위 머지 모습
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("b"), "b").unwrap();
    git(&repo, &["add", "b"]);
    git(&repo, &["commit", "-qm", "b"]);
    git(&repo, &["checkout", "-q", "--detach"]);
    git(&repo, &["merge", "-q", "--no-ff", "--no-edit", "pr"]);
    let new = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["push", "-q", "origin", "main", &format!("{old}:refs/keep/old"), &format!("{new}:refs/keep/new"), "pr:refs/pull/1/head"]);
    let merge_ref = if base == Base::Fresh { &new } else { &old };
    git(&origin, &["update-ref", "refs/pull/1/merge", merge_ref]);

    let log = calls.display();
    let mergeable = if base == Base::Conflict { "false" } else { "true" };
    put(
        &fake.join("gh"),
        &format!(
            "#!/bin/sh\necho \"gh $*\" >> {log}\ncase \"$1 $2\" in\n\
             'pr view') printf 'OPEN\\tfalse\\t{head}\\tmain\\n' ;;\n\
             'api repos/{{owner}}/{{repo}}/pulls/1') echo {mergeable} ;;\n\
             esac\n"
        ),
    );
    // 기다리는 동안 GitHub 가 머지 모습을 새로 만든다(StaleOnce)
    let refresh = if base == Base::StaleOnce {
        format!("git --git-dir={} update-ref refs/pull/1/merge {new}\n", origin.display())
    } else {
        String::new()
    };
    put(&fake.join("sleep"), &format!("#!/bin/sh\necho \"sleep $*\" >> {log}\n{refresh}"));
    let rerun_ok = matches!(check, Check::Flaky { rerun_ok: true, .. });
    put(
        &fake.join("cargo"),
        &format!(
            "#!/bin/sh\necho \"cargo $*\" >> {log}\ncase \"$*\" in *check-boundary*) exit 0 ;;\n\
             *migration-renumber*) while [ \"$1\" != -- ]; do shift; done; shift; exec {renumber} \"$@\" ;;\nesac\n\
             [ {rerun_ok} = true ] || exit 101\n",
            renumber = RENUMBER
        ),
    );

    prep(tmp.path(), &repo);
    run(tmp, env)
}

fn lines<'a>(r: &'a Run, prefix: &str) -> Vec<&'a str> {
    r.calls.lines().filter(|l| l.starts_with(prefix)).collect()
}

fn statuses(r: &Run) -> Vec<&str> {
    r.calls.lines().filter(|l| l.contains("/statuses/")).collect()
}

#[test]
fn fresh_merge_view_merges_without_waiting() {
    let r = merge(Base::Fresh, Check::Pass);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(lines(&r, "sleep").is_empty(), "{}", r.calls);
    assert_eq!(lines(&r, "gh pr merge").len(), 1, "{}", r.calls);
    let st = statuses(&r);
    assert!(
        st.last().unwrap().contains("state=success") && st.last().unwrap().ends_with(")"),
        "다시 돌린 것이 없으면 설명은 예전 그대로: {st:?}"
    );
}

#[test]
fn stale_base_asks_github_again_and_waits() {
    let r = merge_env(Base::StaleOnce, Check::Pass, WAIT_ONLY, |_, _| {});
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(lines(&r, "sleep").len(), 1, "{}", r.calls);
    assert!(
        r.calls.contains("gh api repos/{owner}/{repo}/pulls/1 --jq .mergeable"),
        "PR 을 다시 읽어 머지 모습을 새로 만들게 한다: {}",
        r.calls
    );
    assert!(r.err.contains("옛 바탕 브랜치(main)") && r.err.contains("(1/3)"), "{}", r.err);
    assert_eq!(lines(&r, "gh pr merge").len(), 1, "{}", r.calls);
}

#[test]
fn stale_base_stops_after_tries() {
    let r = merge_env(Base::StaleForever, Check::Pass, WAIT_ONLY, |_, _| {});
    assert_eq!(r.rc, 2, "{}", r.err);
    assert_eq!(lines(&r, "sleep").len(), 2, "세 번 보고 두 번 기다린다: {}", r.calls);
    assert!(r.err.contains("3번 기다려도 옛 바탕 브랜치(main)"), "{}", r.err);
    assert!(lines(&r, "gh pr merge").is_empty() && statuses(&r).is_empty(), "{}", r.calls);
}

/// 푸시 바로 뒤처럼 `gh pr view` 가 옛 머리 커밋을 준다. `catches_up` 이면 한 번 기다린 뒤 진짜 머리를 준다.
fn merge_with_old_head_read(catches_up: bool) -> Run {
    merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        let head = git(repo, &["rev-parse", "pr"]);
        let (seen, gh, sleep) = (tmp.join("seen-head"), tmp.join("fake/gh"), tmp.join("fake/sleep"));
        fs::write(&seen, "0".repeat(40)).unwrap();
        let body = fs::read_to_string(&gh).unwrap();
        assert!(body.contains(&head));
        put(&gh, &body.replace(&head, &format!("'\"$(cat {})\"'", seen.display())));
        if catches_up {
            let body = fs::read_to_string(&sleep).unwrap();
            put(&sleep, &format!("{body}printf %s {head} > {}\n", seen.display()));
        }
    })
}

#[test]
fn old_head_read_is_read_again_after_waiting() {
    let r = merge_with_old_head_read(true);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(lines(&r, "sleep").len(), 1, "{}", r.calls);
    let head = git(&r.tmp.join("repo"), &["rev-parse", "pr"]);
    let merges = lines(&r, "gh pr merge");
    assert!(merges.len() == 1 && merges[0].contains(&format!("--match-head-commit {head}")), "검사한 머리만 머지한다: {}", r.calls);
}

#[test]
fn old_head_read_forever_stops_after_tries() {
    let r = merge_with_old_head_read(false);
    assert_eq!(r.rc, 2, "{}", r.err);
    assert!(r.err.contains("3번 기다려도 옛 머리 커밋"), "{}", r.err);
    assert!(lines(&r, "gh pr merge").is_empty() && statuses(&r).is_empty(), "{}", r.calls);
}

#[test]
fn conflict_stops_at_once() {
    let r = merge_env(Base::Conflict, Check::Pass, WAIT_ONLY, |_, _| {});
    assert_eq!(r.rc, 2, "{}", r.err);
    assert!(lines(&r, "sleep").is_empty(), "{}", r.calls);
    assert!(r.err.contains("충돌"), "{}", r.err);
}

#[test]
fn flaky_test_reruns_once_and_says_so() {
    let r = merge(Base::Fresh, Check::Flaky { n: 2, rerun_ok: true });
    assert_eq!(r.rc, 0, "{}", r.err);
    let reruns: Vec<&str> = lines(&r, "cargo test");
    assert_eq!(
        reruns,
        [
            "cargo test -j 4 --locked -p engram-statuspage --test browser_x -- --exact flaky_0",
            "cargo test -j 4 --locked -p engram-statuspage --test browser_x -- --exact flaky_1"
        ],
        "{}",
        r.calls
    );
    let st = statuses(&r);
    assert!(st.last().unwrap().contains("state=success") && st.last().unwrap().contains("다시 돌려 통과 2개"), "{st:?}");
    assert!(r.err.contains("다시 돌려 통과한 시험") && r.err.contains("flaky_1"), "목록을 눈에 띄게 찍는다: {}", r.err);
    assert_eq!(lines(&r, "gh pr merge").len(), 1, "{}", r.calls);
}

/// 기록은 다시 켜도 남는 저장소 `target/merge-logs` 에 있고, 흔들린 시험 이름이 그 안에 있다.
#[test]
fn log_is_kept_under_target_not_tmp() {
    let r = merge(Base::Fresh, Check::Flaky { n: 1, rerun_ok: true });
    assert_eq!(r.rc, 0, "{}", r.err);
    let logs = r.tmp.path().join("repo/target/merge-logs");
    let kept: Vec<_> = fs::read_dir(&logs).unwrap_or_else(|e| panic!("{}: {e}", logs.display())).flatten().map(|e| e.path()).collect();
    let log = kept
        .iter()
        .find(|p| p.file_name().unwrap().to_str().unwrap().starts_with("engram-merge-1.") && p.extension().is_none_or(|x| x != "failed"))
        .expect("기록 파일");
    assert!(fs::read_to_string(log).unwrap().contains("다시 돌려 통과한 시험"), "{log:?}");
    assert!(kept.iter().any(|p| p.extension().is_some_and(|x| x == "failed")), "실패 목록도 함께 남는다: {kept:?}");
}

/// 다시 돌려 통과한 시험은 flaky.tsv 에 쌓이고, 30일 지우기에 걸리지 않으며, 검사 끝에 30일 요약 한 줄이 나온다.
#[test]
fn flaky_tests_pile_up_and_are_summed_for_30_days() {
    let row = "-p engram-statuspage --test browser_x\tflaky_0";
    let r = merge_with(Base::Fresh, Check::Flaky { n: 2, rerun_ok: true }, |_, repo| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let path = repo.join("target/merge-logs/flaky.tsv");
        // 30일 안 두 번, 31일 전 한 번(세지 않는다)
        let old = now - 31 * 86400;
        let body = format!("{now}\td\t7\t{row}\n{now}\td\t8\t{row}\n{old}\td\t6\t{row}\n");
        file(&path);
        fs::write(&path, body).unwrap();
        age(&path);
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    let kept = fs::read_to_string(r.tmp.join("repo/target/merge-logs/flaky.tsv")).expect("오래된 기록도 지우지 않는다");
    let rows: Vec<&str> = kept.lines().collect();
    assert_eq!(rows.len(), 5, "{kept}");
    assert!(
        rows[3].ends_with(&format!("\t1\t{row}")) && rows[4].ends_with("\t1\t-p engram-statuspage --test browser_x\tflaky_1"),
        "{kept}"
    );
    assert!(r.err.contains("30일 흔들림: 시험 2개, 2번 넘은 것 1개: -p engram-statuspage --test browser_x flaky_0(3번)"), "{}", r.err);
}

/// 다시 돌려도 실패한 시험은 흔들림이 아니라 쌓지 않는다.
#[test]
fn test_failing_twice_is_not_counted_flaky() {
    let r = merge(Base::Fresh, Check::Flaky { n: 1, rerun_ok: false });
    assert_eq!(r.rc, 1, "{}", r.err);
    assert!(!r.tmp.join("repo/target/merge-logs/flaky.tsv").exists());
    assert!(r.err.contains("30일 흔들림: 0개"), "기록이 없어도 장치가 돈 흔적을 찍는다: {}", r.err);
}

/// 기록에 30일 안 흔들림이 0건이어도(31일 전 것만) 「0개」 한 줄을 찍는다.
#[test]
fn no_flaky_in_30_days_still_prints_zero() {
    let r = merge_with(Base::Fresh, Check::Pass, |_, repo| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let path = repo.join("target/merge-logs/flaky.tsv");
        file(&path);
        fs::write(&path, format!("{}\td\t6\t-p engram-statuspage --test browser_x\tflaky_0\n", now - 31 * 86400)).unwrap();
        age(&path);
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(r.err.contains("30일 흔들림: 0개") && !r.err.contains("시험 0개"), "{}", r.err);
}

#[test]
fn test_failing_twice_stops() {
    let r = merge(Base::Fresh, Check::Flaky { n: 1, rerun_ok: false });
    assert_eq!(r.rc, 1, "{}", r.err);
    assert_eq!(lines(&r, "cargo test").len(), 1, "한 번만 다시 돈다: {}", r.calls);
    assert!(statuses(&r).last().unwrap().contains("state=failure"), "{}", r.calls);
    assert!(r.err.contains("다시 돌려도 실패") && r.err.contains("flaky_0"), "{}", r.err);
    assert!(lines(&r, "gh pr merge").is_empty(), "{}", r.calls);
}

#[test]
fn many_failures_are_not_rerun() {
    let r = merge(Base::Fresh, Check::Flaky { n: 6, rerun_ok: true });
    assert_eq!(r.rc, 1, "{}", r.err);
    assert!(lines(&r, "cargo test").is_empty(), "흔들림이 아니라 깨진 것으로 본다: {}", r.calls);
    assert!(lines(&r, "gh pr merge").is_empty(), "{}", r.calls);
}

/// 파일·폴더(링크면 링크 자체)를 오래된 것으로 만든다
fn age(path: &Path) {
    // 2001-01-01 00:00. 기본 7일보다 확실히 옛날이면 된다. -h: 링크 자체의 시각을 바꾼다
    let o = Command::new("touch").args(["-h", "-t", "200101010000"]).arg(path).output().unwrap();
    assert!(o.status.success(), "touch {}: {}", path.display(), String::from_utf8_lossy(&o.stderr));
}

fn file(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "x").unwrap();
}

#[test]
fn prunes_only_objects_and_leaves_incremental_to_check() {
    let r = merge_with(Base::Fresh, Check::Pass, |_, repo| {
        let d = repo.join("target/merge/debug");
        for p in ["deps/old.a.rcgu.o", "deps/new.a.rcgu.o", "deps/libold.rlib", "deps/oldbin-1234"] {
            file(&d.join(p));
        }
        for p in ["incremental/old-1/s-1/x", "incremental/new-2/s-2/x"] {
            file(&d.join(p));
        }
        for p in [
            "deps/old.a.rcgu.o",
            "deps/libold.rlib",
            "deps/oldbin-1234",
            "incremental/old-1/s-1/x",
            "incremental/old-1/s-1",
            "incremental/old-1",
        ] {
            age(&d.join(p));
        }
        // 다른 빌드 캐시(target/debug)의 옛 .o 는 이 스크립트 몫이 아니다
        file(&repo.join("target/debug/deps/other.o"));
        age(&repo.join("target/debug/deps/other.o"));
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    let repo = r.tmp.join("repo");
    let d = repo.join("target/merge/debug");
    assert!(!d.join("deps/old.a.rcgu.o").exists() && !d.join("deps/new.a.rcgu.o").exists(), ".o 는 나이와 상관없이 지운다");
    assert!(d.join("deps/libold.rlib").exists() && d.join("deps/oldbin-1234").exists(), ".o 가 아니면 오래돼도 둔다");
    assert!(
        d.join("incremental/old-1/s-1/x").exists() && d.join("incremental/new-2/s-2/x").exists(),
        "증분 캐시는 나이와 상관없이 두고 bin/engram-check 가 치운다"
    );
    assert!(repo.join("target/debug/deps/other.o").exists(), "target/merge 밖은 건드리지 않는다");
    assert!(r.err.contains(".o 2개 지움, deps 에 남은 파일 2개"), "{}", r.err);
}

#[test]
fn too_many_files_left_in_deps_warns_but_merges() {
    let prep = |_: &Path, repo: &Path| {
        for p in ["liba.rlib", "libb.rlib", "bin-1", "x.rcgu.o"] {
            file(&repo.join("target/merge/debug/deps").join(p));
        }
    };
    let r = merge_env(Base::Fresh, Check::Pass, &[("ENGRAM_MERGE_DEPS_WARN", "2")], prep);
    assert_eq!(r.rc, 0, "경고만 하고 머지는 계속한다: {}", r.err);
    assert!(r.err.contains("deps 에 파일이 3개 있습니다(기준 2개)"), "{}", r.err);
    assert!(r.tmp.join("repo/target/merge/debug/deps/liba.rlib").exists(), ".o 밖의 것은 지우지 않는다");
    let r = merge_env(Base::Fresh, Check::Pass, &[("ENGRAM_MERGE_DEPS_WARN", "3")], prep);
    assert!(r.rc == 0 && !r.err.contains("기준"), "기준 이하면 조용하다: {}", r.err);
}

#[test]
fn prune_does_not_follow_symlinks_out_of_cache() {
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        let out = tmp.join("outside");
        file(&out.join("victim.o"));
        file(&out.join("inc/old-1/x"));
        for p in ["victim.o", "inc/old-1/x", "inc/old-1"] {
            age(&out.join(p));
        }
        let d = repo.join("target/merge/debug");
        fs::create_dir_all(d.join("deps")).unwrap();
        fs::create_dir_all(d.join("incremental")).unwrap();
        // deps 안 링크 파일·링크 폴더, incremental 안 링크 폴더
        std::os::unix::fs::symlink(out.join("victim.o"), d.join("deps/link.o")).unwrap();
        std::os::unix::fs::symlink(&out, d.join("deps/sub")).unwrap();
        std::os::unix::fs::symlink(out.join("inc/old-1"), d.join("incremental/old-1")).unwrap();
        for p in ["deps/link.o", "deps/sub", "incremental/old-1"] {
            age(&d.join(p));
        }
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    let out = r.tmp.join("outside");
    assert!(out.join("victim.o").exists() && out.join("inc/old-1/x").exists(), "링크 너머는 지우지 않는다");
    assert!(r.err.contains(".o 0개 지움"), "{}", r.err);
}

#[test]
fn prune_skips_when_cache_dir_is_a_symlink() {
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        let out = tmp.join("elsewhere");
        file(&out.join("debug/deps/victim.o"));
        age(&out.join("debug/deps/victim.o"));
        fs::create_dir_all(repo.join("target")).unwrap();
        std::os::unix::fs::symlink(&out, repo.join("target/merge")).unwrap();
    });
    assert_eq!(r.rc, 0, "청소를 건너뛰어도 머지는 계속한다: {}", r.err);
    assert!(r.tmp.join("elsewhere/debug/deps/victim.o").exists(), "target/merge 가 링크면 지우지 않는다");
    assert!(r.err.contains("심볼릭 링크가 있어 치우지 않습니다"), "{}", r.err);
}

/// 바탕(main)에 커밋 하나를 더해 원격에 올린다. GitHub 머지 모습은 그대로라 옛 바탕이 된다.
fn move_base(repo: &Path, name: &str, body: &str) {
    fs::write(repo.join(name), body).unwrap();
    git(repo, &["add", name]);
    git(repo, &["commit", "-qm", name]);
    git(repo, &["push", "-q", "origin", "main"]);
}

fn checks(r: &Run) -> usize {
    lines(r, "engram-check").len()
}

#[test]
fn stale_base_is_merged_here_without_waiting() {
    let r = merge(Base::StaleForever, Check::Pass);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(lines(&r, "sleep").is_empty(), "기다리지 않는다: {}", r.calls);
    assert!(r.err.contains("옛 바탕 브랜치(main) 이라 여기서 직접 합쳐"), "{}", r.err);
    let repo = r.tmp.join("repo");
    let main = git(&repo, &["rev-parse", "--short=7", "origin/main"]);
    let st = statuses(&r);
    assert!(
        st.last().unwrap().contains("state=success") && st.last().unwrap().contains(&format!("(바탕 {main})")),
        "지금 바탕으로 적는다: {st:?}"
    );
    assert_eq!((checks(&r), lines(&r, "gh pr merge").len()), (1, 1), "{}", r.calls);
    let left = git(&repo, &["for-each-ref", "refs/engram-merge"]);
    assert!(left.is_empty() && !repo.join("target/merge-wt").exists(), "임시 ref·체크아웃을 치운다: {left}");
}

#[test]
fn real_conflict_stops_without_checking() {
    let r = merge_with(Base::Fresh, Check::Pass, |_, repo| move_base(repo, "p", "다른 내용"));
    assert_eq!(r.rc, 2, "{}", r.err);
    assert!(r.err.contains("충돌"), "{}", r.err);
    assert!(checks(&r) == 0 && lines(&r, "gh pr merge").is_empty() && lines(&r, "sleep").is_empty(), "{}", r.calls);
}

/// `gh pr merge` 가 `tree_of` 의 트리로 머지 커밋을 만들어 main 에 올리게 한다(GitHub 가 머지하는 흉내)
fn gh_really_merges(tmp: &Path, tree_of: &str) {
    let gh = tmp.join("fake/gh");
    let body = fs::read_to_string(&gh).unwrap();
    let origin = tmp.join("origin.git");
    let merged = format!(
        "'pr merge') c=$(GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t git --git-dir={o} commit-tree \
         $(git --git-dir={o} rev-parse '{tree_of}^{{tree}}') -p refs/heads/main -p refs/pull/1/head -m m) && git --git-dir={o} update-ref refs/heads/main $c ;;\nesac\n",
        o = origin.display()
    );
    assert!(body.ends_with("esac\n"));
    put(&gh, &body.replace("esac\n", &merged));
}

#[test]
fn merged_commit_matching_checked_tree_is_confirmed() {
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, _| gh_really_merges(tmp, "refs/keep/new"));
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(r.err.contains("머지 결과가 검사한 모습과 같습니다"), "{}", r.err);
    assert!(statuses(&r).last().unwrap().contains("state=success"), "{}", r.calls);
}

#[test]
fn merged_commit_differing_from_checked_tree_marks_failure() {
    // 옛 바탕 위 머지 모습의 트리(b 가 없다)로 머지된다
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, _| gh_really_merges(tmp, "refs/keep/old"));
    assert_eq!(r.rc, 1, "{}", r.err);
    assert!(r.err.contains("검사한 트리") && r.err.contains("배포하지 말고"), "{}", r.err);
    let st = statuses(&r);
    assert!(
        st.last().unwrap().contains("state=failure") && st.last().unwrap().contains("머지 결과가 검사한 모습과 다름"),
        "배포 관문이 막게 한다: {st:?}"
    );
}

#[test]
fn same_content_pass_is_reused() {
    let r = merge(Base::Fresh, Check::Pass);
    assert_eq!((r.rc, checks(&r)), (0, 1), "{}", r.err);
    let passed = fs::read_to_string(r.tmp.join("repo/target/merge-logs/passed.tsv")).unwrap();
    assert_eq!(passed.lines().count(), 1, "{passed}");
    let r = again(r, &[]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(checks(&r), 1, "두 번째에는 검사를 돌리지 않는다: {}", r.calls);
    assert!(r.err.contains("검사를 다시 돌리지 않습니다") && r.err.contains("PR #1"), "{}", r.err);
    let st = statuses(&r);
    let last = st.last().unwrap();
    assert!(
        last.contains("state=success") && last.contains("(바탕 ") && last.contains("통과 재사용"),
        "배포 관문이 읽는 모양은 그대로: {st:?}"
    );
    assert_eq!(lines(&r, "cargo run").len(), 4, "PR 커밋과 PR 글 경계 검사는 매번 돈다: {}", r.calls);
    assert_eq!(r.calls.lines().filter(|l| l.starts_with("cargo run") && l.ends_with("-- --pr-text")).count(), 2, "{}", r.calls);
    assert_eq!(lines(&r, "gh pr view 1 --json title,body").len(), 2, "{}", r.calls);
    assert_eq!(lines(&r, "gh pr merge").len(), 2, "{}", r.calls);
}

#[test]
fn different_content_is_checked_again() {
    let r = merge(Base::Fresh, Check::Pass);
    assert_eq!((r.rc, checks(&r)), (0, 1), "{}", r.err);
    // 바탕이 움직여 머지한 모습이 달라진다
    move_base(&r.tmp.join("repo"), "c", "c");
    let r = again(r, &[]);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(checks(&r), 2, "트리가 다르면 전체 검사를 돈다: {}", r.calls);
    assert!(!statuses(&r).last().unwrap().contains("통과 재사용"), "{}", r.calls);
}

#[test]
fn reuse_can_be_turned_off_and_expires() {
    let off = &[("ENGRAM_MERGE_REUSE_HOURS", "0")];
    let r = again(merge(Base::Fresh, Check::Pass), off);
    assert_eq!((r.rc, checks(&r)), (0, 2), "0 이면 재사용하지 않는다: {}", r.err);
    // 기록을 이틀 전으로 돌린다
    let passed = r.tmp.join("repo/target/merge-logs/passed.tsv");
    let old: String = fs::read_to_string(&passed)
        .unwrap()
        .lines()
        .map(|l| {
            let mut f: Vec<String> = l.split('\t').map(str::to_owned).collect();
            f[1] = (f[1].parse::<u64>().unwrap() - 48 * 3600).to_string();
            f.join("\t") + "\n"
        })
        .collect();
    fs::write(&passed, old).unwrap();
    let r = again(r, &[]);
    assert_eq!((r.rc, checks(&r)), (0, 3), "24시간 넘은 통과는 재사용하지 않는다: {}", r.err);
    let r = again(r, &[("ENGRAM_CHECK_JOBS", "1")]);
    assert_eq!((r.rc, checks(&r)), (0, 4), "검사 환경변수가 다르면 다른 열쇠다: {}", r.err);
}

#[test]
fn flaky_pass_is_not_recorded() {
    let r = merge(Base::Fresh, Check::Flaky { n: 1, rerun_ok: true });
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(!r.tmp.join("repo/target/merge-logs/passed.tsv").exists(), "다시 돌려 통과한 검사는 재사용하지 않는다");
    let r = again(r, &[]);
    assert_eq!(lines(&r, "cargo test").len(), 2, "다음에도 처음부터 돈다: {}", r.calls);
}

/// 가짜 검사 대신 저장소의 진짜 `bin/engram-check` 를 돌린다. 가짜 cargo 는 모든 단계를 통과시키고,
/// `flaky` 면 시험 단계(check-tests)에서 시험 하나를 실패로 적고 실패한다(다시 돌리면 통과).
fn real_check(tmp: &Path, repo: &Path, flaky: bool) {
    fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/engram-check"), repo.join("bin/engram-check")).unwrap();
    let fail =
        if flaky { "printf -- '-p engram-statuspage --test browser_x\\tflaky_0\\n' > \"$ENGRAM_CHECK_FAILED\"; exit 101" } else { ":" };
    put(
        &tmp.join("fake/cargo"),
        &format!("#!/bin/sh\necho \"cargo $*\" >> {}\ncase \"$*\" in *check-tests*) {fail} ;; esac\n", tmp.join("calls").display()),
    );
}

#[test]
fn skipped_dependency_audit_is_noted_in_status() {
    const AUDIT_OFF: &[(&str, &str)] = &[("ENGRAM_CHECK_AUDIT", "0")];
    let passed = |r: &Run| r.tmp.join("repo/target/merge-logs/passed.tsv").exists();
    // 의존성 검사까지 돈 통과는 설명이 예전 그대로다
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| real_check(tmp, repo, false));
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(lines(&r, "cargo audit").len() == 2 && passed(&r), "{}", r.calls);
    assert!(statuses(&r).last().unwrap().ends_with(")"), "{}", r.calls);
    // 건너뛴 통과는 머지하되 설명 끝에 남긴다. bin/engram-deploy 가 이 글을 보고 배포를 멈춘다
    let r = merge_env(Base::Fresh, Check::Pass, AUDIT_OFF, |tmp, repo| real_check(tmp, repo, false));
    assert_eq!(r.rc, 0, "{}", r.err);
    let st = statuses(&r);
    let last = st.last().unwrap();
    assert!(last.contains("state=success") && last.contains("(바탕 ") && last.ends_with(") · 의존성 검사 건너뜀"), "{st:?}");
    assert!(lines(&r, "cargo audit").is_empty() && lines(&r, "gh pr merge").len() == 1 && !passed(&r), "{}", r.calls);
    assert!(r.err.contains("의존성 취약점 검사를 건너뛴 통과입니다") && !r.err.contains("흔들린 시험"), "{}", r.err);
    // 다시 돌려 통과한 검사는 마지막 줄("모두 통과(… 건너뜀 …)")이 없다. 그래도 남긴다
    let r = merge_env(Base::Fresh, Check::Pass, AUDIT_OFF, |tmp, repo| real_check(tmp, repo, true));
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(statuses(&r).last().unwrap().ends_with(") · 다시 돌려 통과 1개 · 의존성 검사 건너뜀"), "{}", r.calls);
    assert!(r.err.contains("흔들린 시험을 다시 돌려 통과시켰습니다"), "{}", r.err);
}

/// `gh pr view` 가 PR 머리 브랜치 이름도 주게 한다(진짜 gh 는 늘 준다)
fn gh_tells_branch(tmp: &Path, branch: &str) {
    let gh = tmp.join("fake/gh");
    let body = fs::read_to_string(&gh).unwrap();
    assert!(body.contains("\\tmain\\n"), "{body}");
    put(&gh, &body.replace("\\tmain\\n", &format!("\\tmain\\t{branch}\\n")));
}

/// PR 머리 브랜치(`pr`)를 `<임시>/prwt` 에 따로 꺼내고 빌드 결과와 커밋 안 한 소스를 넣는다. 저장소 쪽 `target/` 에도 파일을 둔다.
fn pr_worktree(tmp: &Path, repo: &Path) -> PathBuf {
    let wt = tmp.join("prwt");
    git(repo, &["worktree", "add", "-q", wt.to_str().unwrap(), "pr"]);
    file(&wt.join("target/debug/deps/built.o"));
    file(&wt.join("src/wip.rs"));
    file(&repo.join("target/debug/deps/main.o"));
    file(&repo.join("target/merge/debug/deps/libcheck.rlib"));
    gh_tells_branch(tmp, "pr");
    wt
}

#[test]
fn merged_pr_worktree_loses_only_its_target() {
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        pr_worktree(tmp, repo);
        gh_really_merges(tmp, "refs/keep/new");
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    let (repo, wt) = (r.tmp.join("repo"), r.tmp.join("prwt"));
    assert!(!wt.join("target").exists(), "머지된 PR 작업 폴더의 target 은 지운다: {}", r.err);
    assert!(wt.join("src/wip.rs").exists() && wt.join("p").exists() && wt.join(".git").exists(), "소스와 작업 폴더는 둔다");
    assert!(git(&repo, &["worktree", "list", "--porcelain"]).contains("branch refs/heads/pr"), "작업 폴더 등록과 브랜치는 둔다");
    assert!(repo.join("target/debug/deps/main.o").exists(), "저장소의 target 은 건드리지 않는다");
    assert!(
        repo.join("target/merge/debug/deps/libcheck.rlib").exists() && repo.join("target/merge-logs").is_dir(),
        "검사 캐시·기록도 둔다"
    );
    assert!(r.err.contains("target 을 지웠습니다"), "{}", r.err);
}

#[test]
fn failed_check_keeps_pr_worktree_target() {
    let r = merge_with(Base::Fresh, Check::Flaky { n: 6, rerun_ok: true }, |tmp, repo| {
        pr_worktree(tmp, repo);
    });
    assert_eq!(r.rc, 1, "{}", r.err);
    assert!(r.tmp.join("prwt/target/debug/deps/built.o").exists(), "머지하지 않았으면 지우지 않는다: {}", r.err);
}

#[test]
fn busy_pr_worktree_keeps_target() {
    // 이름이 cargo 인 프로세스가 그 작업 폴더 안에서 돈다(진짜 빌드 흉내). 스크립트는 프로세스 이름과 작업 폴더(cwd)를 본다
    let mut busy: Option<Child> = None;
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        let wt = pr_worktree(tmp, repo);
        let cargo = tmp.join("busy/cargo");
        fs::create_dir_all(cargo.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("/bin/sleep", &cargo).unwrap();
        busy = Some(Command::new(&cargo).arg("120").current_dir(wt.join("src")).spawn().unwrap());
    });
    let mut busy = busy.unwrap();
    busy.kill().unwrap();
    busy.wait().unwrap();
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(r.tmp.join("prwt/target/debug/deps/built.o").exists(), "빌드가 돌고 있으면 지우지 않는다: {}", r.err);
    assert!(r.err.contains("빌드·시험이 돌고 있"), "{}", r.err);
}

#[test]
fn pr_branch_checked_out_in_repo_keeps_repo_target() {
    // PR 브랜치를 따로 꺼내지 않고 머지 스크립트를 도는 저장소에 꺼내 둔 때
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        git(repo, &["checkout", "-q", "pr"]);
        file(&repo.join("target/debug/deps/main.o"));
        gh_tells_branch(tmp, "pr");
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(r.tmp.join("repo/target/debug/deps/main.o").exists(), "저장소의 target 은 지우지 않는다: {}", r.err);
}

#[test]
fn pr_worktree_target_symlink_is_left_alone() {
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        let wt = pr_worktree(tmp, repo);
        fs::remove_dir_all(wt.join("target")).unwrap();
        file(&tmp.join("shared/victim.o"));
        std::os::unix::fs::symlink(tmp.join("shared"), wt.join("target")).unwrap();
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(r.tmp.join("shared/victim.o").exists() && r.tmp.join("prwt/target").is_symlink(), "링크와 링크 너머는 두고 간다: {}", r.err);
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "클라우드 시험 상자는 root 라 쓰기 권한 없는 폴더도 지워져 이 경우를 못 만든다")]
fn target_cleanup_failure_does_not_fail_merge() {
    // 쓰기 권한 없는 폴더 안의 파일은 rm 이 지우지 못한다
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        let wt = pr_worktree(tmp, repo);
        file(&wt.join("target/locked/x"));
        fs::set_permissions(wt.join("target/locked"), fs::Permissions::from_mode(0o555)).unwrap();
    });
    let locked = r.tmp.join("prwt/target/locked");
    let left = locked.join("x").exists();
    // 시험 폴더를 치울 수 있게 되돌린다
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(left, "지우기가 실패한 경우여야 한다: {}", r.err);
    assert_eq!(r.rc, 0, "청소가 실패해도 머지 결과는 그대로다: {}", r.err);
    assert_eq!(lines(&r, "gh pr merge").len(), 1, "{}", r.calls);
    assert!(r.err.contains("지우지 못했습니다"), "{}", r.err);
}

/// 폴더 아래 모든 파일·폴더를 오래된 것으로 만든다(안쪽부터. 파일 시각을 바꿔도 폴더 시각은 그대로다)
fn age_tree(dir: &Path) {
    let mut all = vec![dir.to_path_buf()];
    let mut i = 0;
    while i < all.len() {
        if all[i].is_dir() && !all[i].is_symlink() {
            let kids: Vec<PathBuf> = fs::read_dir(&all[i]).unwrap().map(|e| e.unwrap().path()).collect();
            all.extend(kids);
        }
        i += 1;
    }
    for p in all.iter().rev() {
        age(p);
    }
}

/// 다른 작업 폴더 `<임시>/<이름>` 를 바탕 커밋으로 꺼내고 target 에 빌드 결과를 넣는다. `old` 면 target 을 통째로 오래된 것으로 만든다
fn other_worktree(tmp: &Path, repo: &Path, name: &str, old: bool) -> PathBuf {
    let wt = tmp.join(name);
    git(repo, &["worktree", "add", "-q", "--detach", wt.to_str().unwrap(), "main"]);
    for p in ["target/debug/deps/libx.rlib", "target/debug/incremental/x-1/s-1/q", "target/testkit-bins/plain/debug/b"] {
        file(&wt.join(p));
    }
    file(&wt.join("src/wip.rs"));
    if old {
        age_tree(&wt.join("target"));
    }
    wt
}

#[test]
fn idle_worktree_targets_are_removed_after_merge() {
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        other_worktree(tmp, repo, "idle", true);
        other_worktree(tmp, repo, "recent", false);
        // 오래됐어도 머지를 돈 저장소의 target 은 두고, 링크로 된 target 도 둔다
        file(&repo.join("target/debug/deps/main.o"));
        age_tree(&repo.join("target/debug"));
        let linked = other_worktree(tmp, repo, "linked", true);
        fs::rename(linked.join("target"), tmp.join("shared")).unwrap();
        std::os::unix::fs::symlink(tmp.join("shared"), linked.join("target")).unwrap();
        // 등록만 남고 폴더가 사라진 작업 폴더
        let gone = other_worktree(tmp, repo, "gone", true);
        fs::remove_dir_all(gone).unwrap();
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    let t = &r.tmp;
    assert!(!t.join("idle/target").exists(), "3일 빌드가 없던 작업 폴더의 target 은 지운다: {}", r.err);
    assert!(t.join("idle/src/wip.rs").exists() && t.join("idle/.git").exists(), "소스와 작업 폴더는 둔다");
    assert!(t.join("recent/target/debug/deps/libx.rlib").exists(), "최근 빌드한 작업 폴더는 둔다: {}", r.err);
    assert!(t.join("repo/target/debug/deps/main.o").exists(), "머지를 돈 저장소의 target 은 두고 bin/engram-check 가 본다");
    assert!(t.join("shared/debug/deps/libx.rlib").exists() && t.join("linked/target").is_symlink(), "링크와 링크 너머는 둔다");
    assert!(r.err.contains("3일 동안 빌드가 없던 작업 폴더의 target 을 지웠습니다"), "{}", r.err);
    assert_eq!(r.err.matches("빌드가 없던 작업 폴더의 target 을 지웠습니다").count(), 1, "{}", r.err);
}

#[test]
fn idle_worktree_cleanup_can_be_turned_off_and_skips_busy() {
    let r = merge_env(Base::Fresh, Check::Pass, &[("ENGRAM_MERGE_IDLE_DAYS", "0")], |tmp, repo| {
        other_worktree(tmp, repo, "idle", true);
    });
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(r.tmp.join("idle/target/debug/deps/libx.rlib").exists(), "0 이면 끈다: {}", r.err);

    let mut busy: Option<Child> = None;
    let r = merge_with(Base::Fresh, Check::Pass, |tmp, repo| {
        let wt = other_worktree(tmp, repo, "idle", true);
        let cargo = tmp.join("busy/cargo");
        fs::create_dir_all(cargo.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("/bin/sleep", &cargo).unwrap();
        busy = Some(Command::new(&cargo).arg("120").current_dir(wt.join("src")).spawn().unwrap());
    });
    let mut busy = busy.unwrap();
    busy.kill().unwrap();
    busy.wait().unwrap();
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(r.tmp.join("idle/target/debug/deps/libx.rlib").exists(), "빌드가 돌고 있으면 둔다: {}", r.err);
}

#[test]
fn failed_check_keeps_idle_worktree_targets() {
    let r = merge_with(Base::Fresh, Check::Flaky { n: 6, rerun_ok: true }, |tmp, repo| {
        other_worktree(tmp, repo, "idle", true);
    });
    assert_eq!(r.rc, 1, "{}", r.err);
    assert!(r.tmp.join("idle/target/debug/deps/libx.rlib").exists(), "머지하지 않았으면 치우지 않는다: {}", r.err);
}

/// PR 과 바탕이 같은 마이그레이션 번호(001)를 따로 더한 모습을 만든다. 원격의 PR 머리(`refs/pull/1/head`)는 PR 브랜치를 따라가고
/// GitHub 머지 모습은 없다(여기서 직접 합친다). 가짜 gh 는 PR 머리를 원격에서 그때그때 읽는다.
fn twin_migrations(tmp: &Path, repo: &Path) {
    let origin = tmp.join("origin.git");
    let w = |p: &str, body: &str| {
        fs::create_dir_all(repo.join(p).parent().unwrap()).unwrap();
        fs::write(repo.join(p), body).unwrap();
    };
    let head = git(repo, &["rev-parse", "pr"]);
    git(repo, &["checkout", "-q", "pr"]);
    w("engram/migrations/001_pr.sql", "-- 001: PR 쪽\nselect 1;\n");
    w("crates/x/tests/m.rs", "let up = migrate_upto(&db, Some(0)); // 001 앞까지\nassert!(version(&db) >= 1);\nlet n = 1; // 001\n");
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "pr 마이그레이션"]);
    git(repo, &["push", "-q", "origin", "pr:refs/heads/pr"]);
    git(repo, &["checkout", "-q", "main"]);
    w("engram/migrations/001_main.sql", "select 2;\n");
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "main 마이그레이션"]);
    git(repo, &["push", "-q", "origin", "main"]);
    git(&origin, &["update-ref", "-d", "refs/pull/1/merge"]);
    git(&origin, &["update-ref", "-d", "refs/pull/1/head"]);
    git(&origin, &["symbolic-ref", "refs/pull/1/head", "refs/heads/pr"]);
    let gh = tmp.join("fake/gh");
    let body = fs::read_to_string(&gh).unwrap();
    assert!(body.contains(&format!("{head}\\tmain\\n")), "{body}");
    put(
        &gh,
        &body.replace(
            &format!("{head}\\tmain\\n"),
            &format!("%s\\tmain\\tpr\\n' \"$(git --git-dir={} rev-parse refs/heads/pr)\"; : '", origin.display()),
        ),
    );
}

#[test]
fn twin_migration_number_is_renumbered_on_pr_branch() {
    let r = merge_with(Base::Fresh, Check::Pass, twin_migrations);
    assert_eq!(r.rc, 0, "{}", r.err);
    let origin = r.tmp.join("origin.git");
    let tree = git(&origin, &["ls-tree", "-r", "--name-only", "refs/heads/pr"]);
    assert!(tree.contains("engram/migrations/002_pr.sql") && !tree.contains("001_pr.sql"), "PR 쪽 번호를 바탕 끝 다음으로: {tree}");
    let sql = git(&origin, &["show", "refs/heads/pr:engram/migrations/002_pr.sql"]);
    assert!(sql.starts_with("-- 002: PR 쪽"), "{sql}");
    let t = git(&origin, &["show", "refs/heads/pr:crates/x/tests/m.rs"]);
    assert_eq!(
        t, "let up = migrate_upto(&db, Some(1)); // 002 앞까지\nassert!(version(&db) >= 2);\nlet n = 1; // 002",
        "시험의 앞까지 번호도 따라 옮긴다"
    );
    let main_tree = git(&origin, &["ls-tree", "-r", "--name-only", "refs/heads/main"]);
    assert!(main_tree.contains("001_main.sql") && !main_tree.contains("002_pr.sql"), "바탕은 건드리지 않는다: {main_tree}");
    let (author, parent) =
        (git(&origin, &["log", "-1", "--format=%ae %s", "refs/heads/pr"]), git(&origin, &["rev-parse", "refs/heads/pr^"]));
    assert!(author.starts_with("t@t chore(migrations):"), "PR 머리 작성자 그대로, 커밋 하나: {author}");
    assert_eq!(parent, git(&r.tmp.join("repo"), &["rev-parse", "pr"]), "앞으로 감기만 한다");
    assert!(r.err.contains("다시 매깁니다") && r.err.contains("처음부터 다시 돕니다"), "{}", r.err);
    let new_head = git(&origin, &["rev-parse", "refs/heads/pr"]);
    let merges = lines(&r, "gh pr merge");
    assert!(merges.len() == 1 && merges[0].contains(&new_head), "고친 머리를 검사하고 머지한다: {}", r.calls);
    assert_eq!(checks(&r), 1, "{}", r.calls);
    assert!(!r.tmp.join("repo/target/merge-renumber").exists(), "번호 작업 폴더를 치운다");
}

#[test]
fn renumber_can_be_turned_off() {
    let r = merge_env(Base::Fresh, Check::Pass, &[("ENGRAM_MERGE_RENUMBER", "0")], twin_migrations);
    assert_eq!(r.rc, 0, "끄면 지금처럼 그대로 검사로 간다: {}", r.err);
    let tree = git(&r.tmp.join("origin.git"), &["ls-tree", "-r", "--name-only", "refs/heads/pr"]);
    assert!(tree.contains("001_pr.sql"), "{tree}");
}

#[test]
fn pr_without_new_migration_skips_renumber() {
    let r = merge(Base::Fresh, Check::Pass);
    assert_eq!(r.rc, 0, "{}", r.err);
    assert!(!r.calls.contains("migration-renumber"), "마이그레이션을 더하지 않은 PR 은 도구를 돌리지 않는다: {}", r.calls);
}

/// 가짜 검사가 구조 줄 `line` 을 찍고 통과하게 바꾼다
fn structure_check(repo: &Path, line: &str) {
    put(&repo.join("bin/engram-check"), &format!("#!/bin/sh\necho '{line}'\necho 'engram-check: 모두 통과'\n"));
}

/// 구조 줄에 「주의」가 있으면 incidents.tsv 에 structure fail, 다음 깨끗한 머지에 ok 로 닫고, 열린 fail 이 없으면 ok 를 쓰지 않는다
#[test]
fn structure_warning_opens_and_clean_merge_closes_incident() {
    let off = &[("ENGRAM_MERGE_REUSE_HOURS", "0")];
    let warn = "engram-check: 주의(3000줄 넘는 새 파일 crates/x.rs) 구조: 줄 수 상위 5 x.rs 3100 | 화면 크레이트 30%(3/10줄)";
    let clean = "engram-check: 구조: 줄 수 상위 5 x.rs 2900 | 화면 크레이트 30%(3/10줄)";
    let tsv = |r: &Run| fs::read_to_string(r.tmp.join("engram/state/incidents.tsv")).unwrap_or_default();
    let cols = |t: &str| t.lines().map(|l| l.split('\t').skip(1).take(3).collect::<Vec<_>>().join("|")).collect::<Vec<_>>();

    let r = merge_with(Base::Fresh, Check::Pass, |_, repo| structure_check(repo, clean));
    assert_eq!(r.rc, 0, "{}", r.err);
    assert_eq!(tsv(&r), "", "열린 fail 이 없으면 ok 를 쓰지 않는다");

    structure_check(&r.tmp.join("repo"), warn);
    let r = again(r, off);
    assert_eq!(r.rc, 0, "주의가 있어도 머지는 한다: {}", r.err);
    assert_eq!(cols(&tsv(&r)), ["structure|fail|PR #1 머지에서 구조 수치 주의: 3000줄 넘는 새 파일 crates/x.rs"]);

    structure_check(&r.tmp.join("repo"), clean);
    let r = again(r, off);
    let r = again(r, off);
    assert_eq!(r.rc, 0, "{}", r.err);
    let t = tsv(&r);
    assert_eq!(cols(&t)[1..], ["structure|ok|PR #1 머지에서 구조 수치 주의 없음"], "ok 는 한 번만: {t}");
}
