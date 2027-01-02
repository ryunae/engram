//! 저장소 `bin/engram-deploy` 를 가짜 저장소·가짜 `ENGRAM_HOME`·가짜 명령(cargo, launchctl, curl, date, sleep)으로 돌린다.
//! 설치 뒤 확인이나 다시 띄우기가 실패하면 마이그레이션이 없을 때만 직전 릴리스로 되돌리는지,
//! 성공한 배포만 운영 스크립트 사본(`$ENGRAM_HOME/bin`)을 맞추고 없는 운영 스크립트를 새로 넣는지,
//! 저장소 `bin/` 의 스크립트가 모두 운영용·체크아웃용 가운데 하나로 정해졌는지,
//! `bin/engram-merge` 의 맥 검사를 거치지 않은 커밋은 배포하지 않는지 본다. GitHub 은 가짜 `gh` 가 대신한다.
//! 배포 전에 쓰기가 되던 API(`/health?strict=1` 이 200)는 배포 뒤에도 같은 주소로 확인하고, 전부터 막혀 있었으면 `/health` 만 보는지도 본다.
//! 문지기가 지금 릴리스 뒤 커밋 전체를 보는지도 본다. HEAD 가 origin/main(가짜 원격, 맨 저장소)에 없거나, 범위 경계 검사(가짜 `cargo`)에 걸리거나,
//! 의존성 취약점 검사를 건너뛴 통과면 멈추고, HEAD 아래의 검사 기록 없는 머지는 찍기만 하는지.
//! 릴리스에 담는 실행 파일 목록(`BINS`)이 워크스페이스의 실행 파일과 맞는지, 지금 릴리스에 없던 실행 파일도 목록에 있으면 들어가는지,
//! 설치(가짜 `engram-install`)가 실패하면 마이그레이션 유무에 따라 글이 다르고 마이그레이션이 있었으면 릴리스 폴더가 남는지도 본다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use engram_testkit::Tmp;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/engram-deploy");

fn put(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn git(repo: &Path, args: &[&str]) -> String {
    let o = Command::new("git").args(args).current_dir(repo).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

/// 배포 뒤 남은 것.
struct Left {
    /// 새 릴리스 폴더가 남았나
    release: bool,
    /// 지금 릴리스(`current/`)에 없던 실행 파일(engram-cli)이 새 릴리스 폴더에 들어갔나
    new_bin: bool,
    /// 운영 스크립트 사본의 내용
    script: String,
    /// 저장소에 없는 운영 스크립트의 내용
    other: String,
    /// 운영에 없던 운영 스크립트(engram-restore-drill)의 사본. 없으면 None
    added: Option<String>,
    /// 체크아웃에서만 도는 스크립트(engram-install)가 운영에 들어갔나
    dev_copied: bool,
    /// 배포가 찍은 표준 출력
    out: String,
}

/// 배포를 한 번 돌린다. `health` 는 가짜 curl 이 모든 주소에 돌려줄 상태 코드다. `strict` 를 모르고 넘기는 옛 API 와 같다. (종료 코드, 표준 오류, 가짜 명령 기록)
fn deploy(health: &str, migration: bool) -> (i32, String, String) {
    let (rc, err, calls, _) = deploy_with(health, migration, false);
    (rc, err, calls)
}

/// `kick_fails` 면 가짜 launchctl 이 첫 `kickstart -k` 에서 실패한다.
fn deploy_with(health: &str, migration: bool, kick_fails: bool) -> (i32, String, String, Left) {
    deploy_gate(health, migration, kick_fails, Gate::Checked, false)
}

/// 배포할 HEAD 가 맥 검사를 어떻게 거쳤나.
#[derive(Clone, Copy, PartialEq)]
enum Gate {
    /// engram-merge 로 머지: 머지 커밋이고 PR 머리에 첫째 부모를 바탕으로 한 engram-check 성공 기록이 있다
    Checked,
    /// GitHub 화면에서 머지: 머지 커밋이지만 PR 머리에 engram-check 기록이 없다
    NoRecord,
    /// 검사는 통과했지만 다른 바탕에서였다
    OtherBase,
    /// 검사 실패 기록
    Failed,
    /// main 에 바로 올린 커밋(머지 커밋이 아님)
    Direct,
    /// 검사는 통과했지만 의존성 취약점 검사를 건너뛰었다(engram-merge 가 설명 끝에 적는다)
    SkippedDeps,
    /// 검사된 HEAD 지만 지금 릴리스 뒤 커밋이 경계 검사에 걸린다
    Boundary,
    /// 검사된 HEAD 아래에 GitHub 화면에서 머지한 PR(검사 기록 없음)이 있다
    UncheckedBelow,
    /// 위와 같은데 그 머지의 검사 기록을 GitHub 에서 못 읽는다
    UnreadBelow,
    /// 이 맥에서 만든 머지 커밋. 부모와 검사 기록은 맞지만 origin/main 에 없다
    NotOnOrigin,
}

/// `unchecked` 면 ENGRAM_DEPLOY_UNCHECKED=1 로 돈다.
fn deploy_gate(health: &str, migration: bool, kick_fails: bool, gate: Gate, unchecked: bool) -> (i32, String, String, Left) {
    deploy_strict(health, (health, health), migration, kick_fails, gate, unchecked)
}

/// `strict` 는 가짜 curl 이 `strict=1` 주소에 돌려줄 상태 코드 (설치 전, 설치 뒤). 나머지 주소는 `health` 를 받는다.
fn deploy_strict(
    health: &str,
    strict: (&str, &str),
    migration: bool,
    kick_fails: bool,
    gate: Gate,
    unchecked: bool,
) -> (i32, String, String, Left) {
    deploy_mode(health, strict, migration, kick_fails, gate, unchecked, false)
}

/// `check` 면 `--check` 로 돈다(바꾸지 않고 보기만).
fn deploy_mode(
    health: &str,
    strict: (&str, &str),
    migration: bool,
    kick_fails: bool,
    gate: Gate,
    unchecked: bool,
    check: bool,
) -> (i32, String, String, Left) {
    deploy_install(health, strict, migration, kick_fails, gate, unchecked, check, false, "401")
}

/// `install_fails` 면 가짜 engram-install 이 기록을 남기고 실패한다. `mcp` 는 가짜 curl 이 바깥 읽기 문(`/mcp`)에 돌려줄 상태 코드다.
#[allow(clippy::too_many_arguments)] // 위 겹겹의 인자에 하나를 더한 맨 안쪽이다
fn deploy_install(
    health: &str,
    strict: (&str, &str),
    migration: bool,
    kick_fails: bool,
    gate: Gate,
    unchecked: bool,
    check: bool,
    install_fails: bool,
    mcp: &str,
) -> (i32, String, String, Left) {
    let (pre, post) = strict;
    let tmp = Tmp::new("deploy-test");
    let (repo, ops, fake) = (tmp.join("repo"), tmp.join("ops"), tmp.join("fake"));
    let calls = tmp.join("calls");
    fs::create_dir_all(repo.join("crates")).unwrap();
    fs::create_dir_all(repo.join("bin")).unwrap();
    fs::copy(SCRIPT, repo.join("bin/engram-deploy")).unwrap();
    let broken = if install_fails { "echo '서명 실패' >&2\nexit 1\n" } else { "" };
    put(&repo.join("bin/engram-install"), &format!("#!/bin/sh\necho \"install $(basename \"$1\")\" >> {}\n{broken}", calls.display()));
    put(&repo.join("bin/engram-dump.sh"), "new script\n");
    put(&repo.join("bin/engram-restore-drill"), "drill\n");
    fs::write(repo.join("crates/a"), "old").unwrap();
    fs::write(repo.join(".gitignore"), "target/\n").unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    git(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "old"]);
    let cur = git(&repo, &["rev-parse", "--short=7", "HEAD"]);
    // 지금 릴리스와 배포할 HEAD 사이에 GitHub 화면에서 머지한 PR 이 하나 있다. `ui` 는 그 PR 머리
    let mut ui = String::new();
    if matches!(gate, Gate::UncheckedBelow | Gate::UnreadBelow) {
        git(&repo, &["checkout", "-qb", "ui"]);
        fs::write(repo.join("crates/b"), "ui").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "ui"]);
        ui = git(&repo, &["rev-parse", "HEAD"]);
        git(&repo, &["checkout", "-q", "-"]);
        git(
            &repo,
            &["-c", "user.name=t", "-c", "user.email=t@t", "merge", "-q", "--no-ff", "-m", "Merge pull request #7 from someone/ui", "ui"],
        );
    }
    fs::write(repo.join("crates/a"), "new").unwrap();
    if migration {
        put(&repo.join("engram/migrations/999_x.sql"), "select 1;\n");
    }
    // 운영 HEAD 는 PR 브랜치를 --no-ff 로 머지한 커밋이다. 바로 올린 경우만 바탕 브랜치에 커밋한다
    if gate != Gate::Direct {
        git(&repo, &["checkout", "-qb", "pr"]);
    }
    git(&repo, &["add", "."]);
    git(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "new"]);
    if gate != Gate::Direct {
        git(&repo, &["checkout", "-q", "-"]);
        git(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "merge", "-q", "--no-ff", "--no-edit", "pr"]);
    }
    let base = git(&repo, &["rev-parse", "HEAD^1"]);
    // 운영 체크아웃은 origin/main 을 꺼낸 것이다. 이 맥에서 만든 머지 커밋이면 origin/main 은 그 바탕에 머물러 있다
    let origin = tmp.join("origin.git");
    git(tmp.path(), &["init", "-q", "--bare", origin.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
    let pushed = if gate == Gate::NotOnOrigin { "HEAD^1" } else { "HEAD" };
    git(&repo, &["push", "-q", "origin", &format!("{pushed}:refs/heads/main")]);

    put(&ops.join("current/RELEASE"), &format!("{cur}\n"));
    put(&ops.join("current/engram"), "old");
    put(
        &ops.join("config/engram.toml"),
        "engram_url = \"http://api\"   # 값 뒤 \"주석\"\nstatus_url = \"http://screen\"   # 화면\n[mcp]\nurl = \"http://mcp\"\nhost = \"mcp.example.com\"\n[web]\nurl = \"http://web\"\n",
    );
    put(&ops.join("logs/engram-dump.log"), "");
    fs::create_dir_all(ops.join("releases")).unwrap();
    put(&ops.join("bin/engram-dump.sh"), "old script\n");
    put(&ops.join("bin/mine.sh"), "mine\n");

    let log = calls.display();
    // 범위 경계 검사(cargo run … check-boundary)는 걸리면 받은 인자를 찍고 1 로 끝난다. 나머지는 빌드 흉내: BINS 를 모두 만든다.
    // screen-length 에는 진짜처럼 시험 장치의 Chrome 잠금 이름을 넣는다. 배포의 시험용 코드 검사가 이것만 봐줘야 한다
    let bins = listed("BINS").join(" ");
    let boundary = if gate == Gate::Boundary { "echo \"걸림 $*\"; exit 1" } else { "exit 0" };
    put(
        &fake.join("cargo"),
        &format!(
            "#!/bin/sh\ncase \"$*\" in *check-boundary*) {boundary} ;; esac\n\
             mkdir -p target/release\nfor n in {bins}; do printf '#!/bin/sh\\n' > target/release/$n; chmod +x target/release/$n; done\n\
             echo ENGRAM_TEST_CHROME_LOCK ENGRAM_TEST_CHROME_MARK >> target/release/screen-length\n"
        ),
    );
    // 첨부 글자 도우미는 배포가 swiftc 로 만든다. 마지막 인자(-o 뒤)가 만들 파일이다
    put(&fake.join("swiftc"), "#!/bin/sh\nfor out; do :; done\nprintf '#!/bin/sh\\n' > \"$out\"; chmod +x \"$out\"\n");
    put(
        &fake.join("launchctl"),
        &format!(
            "#!/bin/sh\necho \"launchctl $*\" >> {log}\ncase $* in *engram-dump*) echo ' OK dump=x' >> \"$ENGRAM_HOME/logs/engram-dump.log\" ;; esac\n\
             case $* in *'kickstart -k'*) [ {kick_fails} = false ] || [ -e {log}.kicked ] || {{ : > {log}.kicked; exit 1; }} ;; esac\n"
        ),
    );
    // 마지막 인자가 주소다. 부른 주소를 기록에 남기고, strict=1 주소는 설치 전과 뒤(기록에 install 줄이 있나)를 가려 답한다
    put(
        &fake.join("curl"),
        &format!(
            "#!/bin/sh\nfor u; do :; done\necho \"curl $u\" >> {log}\ncase $u in\n\
             */mcp) printf {mcp} ;;\n*strict=1*) if grep -q '^install ' {log}; then printf {post}; else printf {pre}; fi ;;\n*) printf {health} ;;\nesac\n"
        ),
    );
    put(&fake.join("date"), "#!/bin/sh\necho 1200\n");
    put(&fake.join("sleep"), "#!/bin/sh\n");
    // engram-merge 가 PR 머리에 남긴 상태. jq 를 거친 뒤 모양(상태 TAB 설명)으로 찍는다
    let ok = format!("success\t맥 검사 통과 (바탕 {})", &base[..7]);
    let status = match gate {
        Gate::NoRecord => String::new(),
        Gate::OtherBase => "success\t맥 검사 통과 (바탕 0000000)".to_owned(),
        Gate::Failed => "failure\t맥 검사 실패. 기록: x".to_owned(),
        Gate::SkippedDeps => format!("{ok} · 의존성 검사 건너뜀"),
        _ => ok,
    };
    // HEAD 아래 화면 머지의 PR 머리(`ui`)는 기록이 없거나(아무것도 안 찍음) 못 읽는다(실패). `ui` 가 비면 첫 갈래는 안 맞는다
    let below = if gate == Gate::UnreadBelow { "exit 1" } else { ":" };
    put(
        &fake.join("gh"),
        &format!(
            "#!/bin/sh\necho \"gh $*\" >> {log}\ncase \"$*\" in *commits/{ui}/status*) {below} ;; *) printf '%s' '{status}' ;; esac\n"
        ),
    );

    let mut cmd = Command::new("/bin/sh");
    cmd.arg(repo.join("bin/engram-deploy"))
        .current_dir(&repo)
        .env_clear()
        .env("HOME", tmp.path())
        .env("ENGRAM_HOME", &ops)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("PATH", format!("{}:/usr/bin:/bin", fake.display()));
    if migration {
        cmd.arg("--migrate");
    }
    if check {
        cmd.arg("--check");
    }
    if unchecked {
        cmd.env("ENGRAM_DEPLOY_UNCHECKED", "1");
    }
    let o = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    let new = git(&repo, &["rev-parse", "--short=7", "HEAD"]);
    let left = Left {
        release: ops.join("releases").join(&new).exists(),
        new_bin: ops.join("releases").join(&new).join("engram-cli").exists() && ops.join("releases").join(&new).join("engram-ocr").exists(),
        script: fs::read_to_string(ops.join("bin/engram-dump.sh")).unwrap(),
        other: fs::read_to_string(ops.join("bin/mine.sh")).unwrap(),
        added: fs::read_to_string(ops.join("bin/engram-restore-drill")).ok(),
        dev_copied: ops.join("bin/engram-install").exists(),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
    };
    (o.status.code().unwrap_or(-1), err, fs::read_to_string(&calls).unwrap_or_default(), left)
}

#[test]
fn deploy_rolls_back_when_check_fails() {
    let (rc, err, calls) = deploy("500", false);
    let installs: Vec<&str> = calls.lines().filter(|l| l.starts_with("install ")).collect();
    assert_ne!(rc, 0, "{err}");
    assert_eq!(installs.len(), 2, "새 릴리스를 깔고 직전 릴리스로 되돌린다: {calls}");
    assert!(err.contains("되돌렸다"), "{err}");
    // 되돌린 뒤 다시 띄운 서비스가 옛 실행 파일로 돈다
    let lines: Vec<&str> = calls.lines().collect();
    let last_install = lines.iter().rposition(|l| l.starts_with("install ")).unwrap();
    assert!(lines[last_install..].iter().any(|l| l.contains("kickstart -k") && l.ends_with(".engram")), "{calls}");
}

#[test]
fn deploy_with_migration_does_not_roll_back() {
    let (rc, err, calls) = deploy("500", true);
    assert_ne!(rc, 0, "{err}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 1, "{calls}");
    assert!(err.contains("되돌리기: bin/engram-install"), "{err}");
}

#[test]
fn deploy_ok_installs_once() {
    let (rc, err, calls, left) = deploy_with("200", false, false);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 1, "{calls}");
    assert_eq!(left.script, "new script\n", "운영에 있던 스크립트는 이 체크아웃 것으로 바뀐다");
    assert_eq!(left.other, "mine\n", "저장소에 없는 스크립트는 그대로다");
    assert_eq!(left.added.as_deref(), Some("drill\n"), "운영에 없던 운영 스크립트는 새로 넣는다");
    assert!(!left.dev_copied, "체크아웃에서만 도는 스크립트는 운영에 넣지 않는다");
    assert!(err.is_empty(), "{err}");
    assert!(left.release);
    assert!(
        left.new_bin,
        "지금 릴리스(current/)에 없던 실행 파일도 BINS 에 있으면 새 릴리스에 들어간다. 첨부 글자 도우미(engram-ocr)도 든다"
    );
    assert!(calls.contains("curl http://mcp/mcp"), "다시 띄운 바깥 읽기 문도 확인한다: {calls}");
    assert!(!curls(&calls).iter().any(|u| u.contains([' ', '"', '#'])), "설정 값 뒤의 주석은 주소에 안 들어간다: {calls}");
}

#[test]
fn deploy_rolls_back_when_mcp_door_does_not_answer() {
    let (rc, err, calls, left) = deploy_install("200", ("200", "200"), false, false, Gate::Checked, false, false, false, "000");
    assert_ne!(rc, 0, "{err}");
    assert!(err.contains("http://mcp/mcp 이 401 이 아니다") && err.contains("되돌렸다"), "{err}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 2, "{calls}");
    assert!(!left.release);
}

/// 가짜 engram-install 이 실패하는 배포. 문지기와 확인은 모두 지나간다.
fn deploy_install_fails(migration: bool) -> (i32, String, String, Left) {
    deploy_install("200", ("200", "200"), migration, false, Gate::Checked, false, false, true, "401")
}

#[test]
fn install_failure_without_migration_says_ops_is_unchanged() {
    let (rc, err, calls, left) = deploy_install_fails(false);
    assert_ne!(rc, 0, "{err}");
    assert!(err.contains("서명 실패"), "설치가 찍은 것을 보여 준다: {err}");
    assert!(err.contains("설치 실패. 운영은 옛 릴리스 ") && err.contains(" 그대로다"), "{err}");
    assert!(!err.contains("새 스키마") && !err.contains("다시 설치"), "{err}");
    assert!(!left.release, "DB 가 안 바뀌었으니 만들다 만 릴리스 폴더는 치운다");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 1, "{calls}");
    assert!(!calls.contains("kickstart -k"), "설치가 안 됐으니 서비스를 다시 띄우지 않는다: {calls}");
}

#[test]
fn install_failure_after_migration_keeps_release_and_names_backup() {
    let (rc, err, calls, left) = deploy_install_fails(true);
    assert_ne!(rc, 0, "{err}");
    assert!(err.contains("서명 실패"), "설치가 찍은 것을 보여 준다: {err}");
    assert!(err.contains("설치 실패. DB 는 새 스키마, 실행 파일은 옛것이다"), "{err}");
    assert!(err.contains("다시 설치: bin/engram-install ") && err.contains("/ops/releases/"), "다시 설치할 릴리스 폴더를 찍는다: {err}");
    assert!(err.contains("방금 백업: ") && err.contains(" OK dump=x"), "되돌릴 백업 줄을 찍는다: {err}");
    assert!(!err.contains("그대로다"), "{err}");
    assert!(left.release && left.new_bin, "다시 설치에 쓸 릴리스 폴더를 남긴다");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 1, "되돌리기 설치를 하지 않는다: {calls}");
    assert!(!calls.contains("kickstart -k"), "{calls}");
}

#[test]
fn rolled_back_deploy_leaves_no_release_and_old_scripts() {
    let (rc, err, _, left) = deploy_with("500", false, false);
    assert_ne!(rc, 0, "{err}");
    assert!(!left.release, "되돌린 릴리스 폴더가 남으면 같은 커밋을 다시 배포하지 못한다");
    assert_eq!(left.script, "old script\n");
    assert_eq!(left.added, None, "되돌린 배포는 새 스크립트도 넣지 않는다");
}

#[test]
fn deploy_rolls_back_when_restart_fails() {
    let (rc, err, calls, left) = deploy_with("200", false, true);
    assert_ne!(rc, 0, "{err}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 2, "{calls}");
    assert!(err.contains("다시 띄우지 못했다") && err.contains("되돌렸다"), "{err}");
    assert!(!left.release);
}

/// 가짜 curl 이 받은 주소들.
fn curls(calls: &str) -> Vec<&str> {
    calls.lines().filter_map(|l| l.strip_prefix("curl ")).collect()
}

#[test]
fn deploy_rolls_back_when_only_strict_health_fails() {
    // 배포 전에는 쓰기가 됐는데 새 릴리스에서 막혔다. /health 는 200 이라 strict 를 안 보면 지나간다
    let (rc, err, calls, left) = deploy_strict("200", ("200", "503"), false, false, Gate::Checked, false);
    assert_ne!(rc, 0, "{err}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 2, "새 릴리스를 깔고 직전 릴리스로 되돌린다: {calls}");
    assert!(err.contains("http://api/health?strict=1 이 200 이 아니다") && err.contains("되돌렸다"), "{err}");
    assert!(!err.contains("배포 전부터"), "{err}");
    assert!(!left.release);
    // 미리 읽기는 빌드·백업 전에 한 번이다
    let lines: Vec<&str> = calls.lines().collect();
    assert_eq!(lines.iter().position(|l| *l == "curl http://api/health?strict=1"), Some(1), "gh 다음, launchctl 앞: {calls}");
}

#[test]
fn deploy_keeps_release_when_writes_were_blocked_before() {
    // 정비 중(read_only)이거나 고장 난 API 를 고치는 배포. 전부터 503 이던 strict 로 되돌리지 않는다
    let (rc, err, calls, left) = deploy_strict("200", ("503", "503"), false, false, Gate::Checked, false);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 1, "{calls}");
    assert!(err.contains("배포 전부터 쓰기가 막혀 있었다"), "약하게 본 사실을 남긴다: {err}");
    assert!(left.release);
    assert_eq!(
        curls(&calls),
        [
            "http://api/health?strict=1",
            "http://api/health",
            "http://screen/",
            "http://screen/dev",
            "http://screen/memory",
            "http://screen/notes",
            "http://mcp/mcp",
            "http://web/assets/web.js"
        ],
        "strict 는 미리 읽기 한 번뿐이다"
    );
}

#[test]
fn deploy_still_rolls_back_when_plain_health_fails_after_blocked_writes() {
    // 전부터 쓰기가 막혀 있었어도 /health 자체가 죽으면 지금처럼 되돌린다
    let (rc, err, calls, left) = deploy_strict("500", ("503", "503"), false, false, Gate::Checked, false);
    assert_ne!(rc, 0, "{err}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 2, "{calls}");
    assert!(err.contains("http://api/health 이 200 이 아니다") && err.contains("되돌렸다"), "{err}");
    assert!(!left.release);
}

#[test]
fn deploy_refuses_commits_that_skipped_mac_check() {
    for (gate, why) in [
        (Gate::NoRecord, "engram-check 기록이 없다"),
        (Gate::OtherBase, "다른 바탕에서 검사했다"),
        (Gate::Failed, "engram-check 가 failure"),
        (Gate::Direct, "머지 커밋이 아니다"),
        (Gate::SkippedDeps, "의존성 취약점 검사를 건너뛰고 통과했다"),
    ] {
        let (rc, err, calls, left) = deploy_gate("200", false, false, gate, false);
        assert_ne!(rc, 0, "{why}: {err}");
        assert!(err.contains("맥 검사를 거치지 않은 커밋") && err.contains(why), "{why}: {err}");
        assert!(
            !calls.lines().any(|l| l.starts_with("install ") || l.starts_with("launchctl") || l.starts_with("curl ")),
            "미리 읽기·빌드·백업·설치 전에 멈춘다: {calls}"
        );
        assert!(!left.release);
    }
}

#[test]
fn deploy_reads_status_of_pr_head() {
    let (rc, err, calls, _) = deploy_gate("200", false, false, Gate::Checked, false);
    assert_eq!(rc, 0, "{err}");
    let gh: Vec<&str> = calls.lines().filter(|l| l.starts_with("gh ")).collect();
    assert_eq!(gh.len(), 1, "{calls}");
    assert!(gh[0].contains("api repos/{owner}/{repo}/commits/") && gh[0].contains("/status"), "{calls}");
}

#[test]
fn unchecked_deploy_needs_explicit_override() {
    let (rc, err, calls, left) = deploy_gate("200", false, false, Gate::NoRecord, true);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("ENGRAM_DEPLOY_UNCHECKED=1 로 배포한다"), "넘긴 사실을 남긴다: {err}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 1, "{calls}");
    assert!(left.release);
}

fn stopped_early(calls: &str) -> bool {
    !calls.lines().any(|l| l.starts_with("install ") || l.starts_with("launchctl") || l.starts_with("curl "))
}

#[test]
fn deploy_refuses_head_off_origin_main_and_range_failing_boundary() {
    for (gate, why, skipped) in [
        (Gate::NotOnOrigin, "HEAD 가 origin/main 에 없다", "origin/main 에 없는 커밋을 ENGRAM_DEPLOY_UNCHECKED=1 로 배포한다"),
        (Gate::Boundary, "경계 검사에 걸렸다", "경계 검사에 걸린 커밋("),
    ] {
        let (rc, err, calls, left) = deploy_gate("200", false, false, gate, false);
        assert_ne!(rc, 0, "{why}: {err}");
        assert!(err.contains(why), "{why}: {err}");
        assert!(stopped_early(&calls), "미리 읽기·빌드·백업·설치 전에 멈춘다: {calls}");
        assert!(!left.release, "{why}: 릴리스 폴더가 남지 않는다");
        if gate == Gate::Boundary {
            // engram-merge 와 같은 모양으로 지금 릴리스 뒤 범위를 넘기고, 검사가 찍은 것을 보여 준다
            assert!(
                err.contains("걸림 run -q --locked -p engram-ops --bin check-boundary -- --commits ") && err.contains("..HEAD"),
                "{err}"
            );
        }
        // 넘기는 길은 ENGRAM_DEPLOY_UNCHECKED=1 하나다. 무엇을 넘겼는지 남긴다
        let (rc, err, calls, left) = deploy_gate("200", false, false, gate, true);
        assert_eq!(rc, 0, "{why}: {err}");
        assert!(err.contains(skipped) && err.contains("ENGRAM_DEPLOY_UNCHECKED=1 로 배포한다"), "{why}: {err}");
        assert_eq!(calls.lines().filter(|l| l.starts_with("install ")).count(), 1, "{calls}");
        assert!(left.release);
    }
}

#[test]
fn unchecked_merge_below_checked_head_is_listed_not_refused() {
    // 그 머지의 코드는 HEAD 를 검사할 때 같이 검사됐다. 멈추지 않고 찍기만 한다
    let (rc, err, calls, left) = deploy_gate("200", false, false, Gate::UncheckedBelow, false);
    assert_eq!(rc, 0, "{err}");
    assert!(left.release && err.is_empty(), "{err}");
    let line = left.out.lines().find(|l| l.starts_with("HEAD 아래 머지: ")).unwrap_or_else(|| panic!("{}", left.out));
    assert!(line.contains("1개. 검사 기록 없는 머지 1개: ") && line.ends_with(" (#7)"), "{line}");
    assert_eq!(calls.lines().filter(|l| l.starts_with("gh ")).count(), 2, "HEAD 와 그 아래 머지를 한 번씩 읽는다: {calls}");
}

#[test]
fn unreadable_merge_below_does_not_stop_deploy() {
    let (rc, err, _, left) = deploy_gate("200", false, false, Gate::UnreadBelow, false);
    assert_eq!(rc, 0, "{err}");
    assert!(left.release);
    assert!(left.out.contains("HEAD 아래 머지: 1개. 검사 기록 못 읽음 1개: ") && left.out.contains(" (#7)"), "{}", left.out);
}

#[test]
fn check_shows_origin_boundary_and_merges_below() {
    let (rc, err, calls, left) = deploy_mode("200", ("200", "200"), false, false, Gate::UncheckedBelow, false, true);
    assert_eq!(rc, 0, "{err}");
    assert!(stopped_early(&calls) && !left.release, "--check 는 아무것도 바꾸지 않는다: {calls}");
    let has = |start: &str, end: &str| left.out.lines().any(|l| l.starts_with(start) && l.ends_with(end));
    assert!(has("맥 검사: 거침", ""), "{}", left.out);
    assert!(has("origin/main: HEAD 가 들어 있다", ""), "{}", left.out);
    assert!(has("범위 경계 검사(", "): 통과"), "{}", left.out);
    assert!(has("HEAD 아래 머지: 1개. 검사 기록 없는 머지 1개: ", " (#7)"), "{}", left.out);
    // 멈출 까닭은 줄마다 찍는다
    for (gate, line) in [
        (Gate::NotOnOrigin, "origin/main: 배포는 멈춘다. HEAD 가 origin/main 에 없다"),
        (Gate::Boundary, "): 걸림. 배포는 멈춘다"),
        (Gate::SkippedDeps, "맥 검사: 안 거침. 배포는 멈춘다. "),
    ] {
        let (rc, err, _, left) = deploy_mode("200", ("200", "200"), false, false, gate, false, true);
        assert_eq!(rc, 0, "{err}");
        assert!(left.out.contains(line), "{line}: {}", left.out);
        assert!(left.out.contains("HEAD 아래 머지: 없음"), "{}", left.out);
    }
}

/// engram-deploy 의 `이름="a b c"` 줄에 적힌 것들.
fn listed(name: &str) -> Vec<String> {
    let script = fs::read_to_string(SCRIPT).unwrap();
    let line =
        script.lines().find_map(|l| l.strip_prefix(&format!("{name}=\""))).unwrap_or_else(|| panic!("engram-deploy 에 {name} 가 없다"));
    line.trim_end_matches('"').split_whitespace().map(str::to_owned).collect()
}

/// 체크아웃에서만 도는 스크립트. 운영(`$ENGRAM_HOME/bin`)에 넣지 않는다.
/// engram-merge 는 다른 PR(#312)에서 들어온다. 여기 미리 적어 두므로 CHECKOUT_ONLY 는 bin/ 에 없어도 된다.
const CHECKOUT_ONLY: &[&str] = &["engram-check", "engram-deploy", "engram-install", "engram-install-models", "engram-merge"];

#[test]
fn every_bin_script_is_ops_or_checkout_only() {
    let ops = listed("OPS_SCRIPTS");
    let bin = Path::new(SCRIPT).parent().unwrap();
    let mut names: Vec<String> = fs::read_dir(bin).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    for n in &names {
        let (in_ops, in_dev) = (ops.contains(n), CHECKOUT_ONLY.contains(&n.as_str()));
        assert!(in_ops != in_dev, "bin/{n} 를 engram-deploy 의 OPS_SCRIPTS 나 이 시험의 CHECKOUT_ONLY 가운데 한 곳에만 넣는다");
    }
    for n in &ops {
        assert!(names.iter().any(|m| m == n), "bin/{n} 이 없다. 목록에서 뺀다");
    }
}

/// 운영 릴리스에 담지 않는 실행 파일과 그 까닭.
const NOT_DEPLOYED: &[(&str, &str)] = &[
    ("check-audit", "bin/engram-check 와 bin/engram-audit-daily 가 체크아웃에서 cargo run 으로 돌린다. 운영에서 돌 일이 없다"),
    ("check-tests", "bin/engram-check 가 체크아웃에서 cargo run 으로 돌리는 시험 실행기다. 운영에서 돌 일이 없다"),
    ("engram-ledger-migrate", "옛 원장을 장부로 한 번 옮기는 도구다. 체크아웃의 target/release 에서 돌린다"),
    ("migration-renumber", "bin/engram-merge 가 머지 전에 체크아웃에서 cargo run 으로 돌린다. 운영에서 돌 일이 없다"),
];

#[test]
fn every_workspace_bin_is_deployed_or_excluded() {
    let deployed = listed("BINS");
    let o = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1", "--manifest-path"])
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml"))
        .output()
        .unwrap();
    assert!(o.status.success(), "cargo metadata: {}", String::from_utf8_lossy(&o.stderr));
    let meta: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let mut bins: Vec<&str> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["targets"].as_array().unwrap())
        .filter(|t| t["kind"].as_array().unwrap().iter().any(|k| k == "bin"))
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    bins.sort_unstable();
    assert!(bins.contains(&"engram"), "워크스페이스 실행 파일을 못 읽었다: {bins:?}");
    for n in &bins {
        let (yes, no) = (deployed.iter().any(|d| d == n), NOT_DEPLOYED.iter().any(|(x, _)| x == n));
        assert!(yes != no, "실행 파일 {n} 을 engram-deploy 의 BINS 나 이 시험의 NOT_DEPLOYED(까닭과 함께) 가운데 한 곳에만 넣는다");
    }
    for n in deployed.iter().map(String::as_str).chain(NOT_DEPLOYED.iter().map(|(x, _)| *x)) {
        assert!(bins.contains(&n), "워크스페이스에 실행 파일 {n} 이 없다. 목록에서 뺀다");
    }
}
