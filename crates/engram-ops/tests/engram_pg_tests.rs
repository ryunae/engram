//! `bin/engram-pg-tests` 를 가짜 postgres·psql·cargo 로 돌린다. 판이 바뀐 때만 main 을 꺼내 DB 시험 둘을 돌고,
//! 도는 서버가 설치본과 다르거나 답이 없으면 미루고, 실패는 incidents.tsv 에 pg-tests fail 한 줄, 다음 통과에 ok 로 닫는지 본다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use engram_testkit::Tmp;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bin/engram-pg-tests");

fn put(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

struct Mac {
    tmp: Tmp,
}

impl Mac {
    fn new() -> Mac {
        let tmp = Tmp::new("pg-tests");
        let (origin, repo, fake) = (tmp.join("origin.git"), tmp.join("repo"), tmp.join("fake"));
        fs::create_dir_all(&repo).unwrap();
        git(tmp.path(), &["init", "-q", "--bare", origin.to_str().unwrap()]);
        git(&repo, &["init", "-q"]);
        git(&repo, &["remote", "add", "origin", origin.to_str().unwrap()]);
        fs::write(repo.join(".gitignore"), "target/\n").unwrap();
        fs::write(repo.join("a"), "a").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "a"]);
        git(&repo, &["push", "-q", "origin", "main"]);
        let (d, calls) = (tmp.join("knobs"), tmp.join("calls"));
        fs::create_dir_all(&d).unwrap();
        let (d, calls) = (d.display(), calls.display());
        put(&fake.join("pg/postgres"), &format!("#!/bin/sh\necho \"postgres (PostgreSQL) $(cat {d}/inst)\"\n"));
        put(
            &fake.join("pg/psql"),
            &format!(
                "#!/bin/sh\n[ -f {d}/down ] && exit 2\n\
                 case \"$*\" in *server_version*) cat {d}/run ;; *pg_available_extensions*) cat {d}/ext ;; *) exit 3 ;; esac\n"
            ),
        );
        put(
            &fake.join("bin/cargo"),
            &format!("#!/bin/sh\necho \"cargo $* @ $PWD $CARGO_TARGET_DIR\" >> {calls}\nexit $(cat {d}/cargo_rc 2>/dev/null || echo 0)\n"),
        );
        let m = Mac { tmp };
        m.knob("inst", "18.1");
        m.knob("run", "18.1 (Homebrew)");
        m.knob("ext", "pgroonga 4.0.1, vector 0.8.0");
        m
    }

    fn knob(&self, name: &str, v: &str) {
        fs::write(self.tmp.join("knobs").join(name), format!("{v}\n")).unwrap();
    }

    /// (종료 코드, 이번 실행에서 가짜 cargo 가 받은 줄)
    fn run(&self) -> (i32, Vec<String>) {
        let calls = self.tmp.join("calls");
        let _ = fs::remove_file(&calls);
        let o = Command::new("/bin/sh")
            .arg(SCRIPT)
            .arg(self.tmp.join("repo"))
            .env_clear()
            .env("HOME", self.tmp.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("PATH", format!("{}:/usr/bin:/bin", self.tmp.join("fake/bin").display()))
            .env("PGBIN", self.tmp.join("fake/pg"))
            .env("STATE_DIR", self.tmp.join("state"))
            .output()
            .unwrap();
        assert!(!self.tmp.join("repo/target/pg-tests-wt").exists(), "작업 폴더를 치운다");
        let got = fs::read_to_string(&calls).unwrap_or_default().lines().map(str::to_owned).collect();
        (o.status.code().unwrap_or(-1), got)
    }

    fn incidents(&self) -> Vec<String> {
        fs::read_to_string(self.tmp.join("state/incidents.tsv")).unwrap_or_default().lines().map(str::to_owned).collect()
    }
}

#[test]
fn runs_db_tests_once_per_version_change_and_reports_to_band() {
    let m = Mac::new();
    let repo = m.tmp.join("repo");
    // 처음: 본 판이 없으니 돈다. 고정 자리 작업 폴더와 빌드 캐시에서 둘 다
    let (rc, calls) = m.run();
    assert_eq!(rc, 0);
    let wt = format!("@ {}/target/pg-tests-wt {}/target/pg-tests", repo.display(), repo.display());
    assert_eq!(
        calls,
        [
            format!("cargo test -j 2 --locked -p engram-ops --test foundation_db {wt}"),
            format!("cargo test -j 2 --locked -p engram-api --test foundation_api {wt}")
        ]
    );
    assert!(m.incidents().is_empty(), "처음 통과는 띠에 쓰지 않는다");
    let mark = m.tmp.join("state/last-ok-pg-tests");
    assert!(fs::read_to_string(&mark).unwrap().ends_with("+09:00 rc=0\n"), "돈 시각 표식(상태 화면 「제때 안 돎」)");
    // 판 그대로면 돌지 않는다. 그래도 돈 것이라 표식은 쓴다
    fs::remove_file(&mark).unwrap();
    assert_eq!(m.run(), (0, vec![]));
    assert!(mark.exists());
    fs::remove_file(&mark).unwrap();
    // 설치본만 올라가고 서버는 옛 판(다시 띄우기 전)이면 미룬다. 답이 없어도 미룬다
    m.knob("inst", "18.2");
    assert_eq!(m.run(), (0, vec![]));
    m.knob("run", "18.2");
    fs::write(m.tmp.join("knobs/down"), "").unwrap();
    assert_eq!(m.run(), (0, vec![]));
    fs::remove_file(m.tmp.join("knobs/down")).unwrap();
    assert!(!mark.exists(), "미룬 것은 돈 것이 아니다");
    // 서버가 새 판으로 뜬 뒤 시험이 깨지면 첫 실패에서 멈추고 띠에 한 줄
    m.knob("cargo_rc", "101");
    let (rc, calls) = m.run();
    assert_eq!((rc, calls.len()), (1, 1), "{calls:?}");
    let inc = m.incidents();
    assert_eq!(inc.len(), 1, "{inc:?}");
    let f: Vec<&str> = inc[0].split('\t').collect();
    assert_eq!(&f[1..3], ["pg-tests", "fail"], "{inc:?}");
    assert!(f[3].contains("postgres 18.2, pgroonga 4.0.1, vector 0.8.0") && f[3].contains("engram-ops foundation_db 실패"), "{inc:?}");
    // 같은 판으로는 다시 돌지 않는다(매시 같은 실패를 되풀이하지 않는다)
    assert_eq!(m.run(), (0, vec![]));
    // 확장 판만 바뀌어도 돈다. 통과하면 열린 실패를 ok 로 닫는다
    m.knob("ext", "pgroonga 4.0.1, vector 0.8.1");
    m.knob("cargo_rc", "0");
    let (rc, calls) = m.run();
    assert_eq!((rc, calls.len()), (0, 2), "{calls:?}");
    let inc = m.incidents();
    assert_eq!(inc.len(), 2, "{inc:?}");
    assert!(inc[1].contains("\tpg-tests\tok\t") && inc[1].contains("vector 0.8.1"), "{inc:?}");
    let logs = fs::read_dir(repo.join("target/pg-tests-logs")).unwrap().count();
    assert_eq!(logs, 3, "도는 때만 기록을 남긴다");
}
