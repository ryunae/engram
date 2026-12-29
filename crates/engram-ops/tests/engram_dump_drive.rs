//! `bin/engram-dump.sh` 의 Drive 복사와 정리(D1~D9b), 문서 묶음(D10), 시작 안내 한 장(D11), 바뀐 때만 다시 쓰기(D12), DB 가 그대로면 안 받기(D12j).
//! 저장소 `bin/engram-dump.sh` 를 가짜 HOME·임시 age 키·시험 DB(`rt_dumpfix_*`)로만 돌린다.
//! 스크립트가 부르는 가짜 HOME 의 `engram/current/engram-prune` 자리에 이 크레이트의 Rust `engram-prune` 을 링크로 둔다.
//! 실제 backups·state·logs·키·Drive·knowledge DB 는 안 건드린다.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use engram_testkit::db::TestDb;
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value, json};
use regex::Regex;

const HEADER: &[u8] = b"age-encryption.org/v1";

struct World {
    home: Tmp,
    tool: PathBuf,
    env: Vec<(String, String)>,
}

impl World {
    /// `subprocess.run(["/bin/bash", tool], timeout=40, env={**env, **extra})`. 시간을 넘기면 rc -1 이고 lock 을 치운다.
    fn timed_dump(&self, extra: &[(&str, &str)]) -> (i32, String, f64) {
        let t = Instant::now();
        let mut cmd = Command::new("/bin/bash");
        cmd.arg(&self.tool).env_clear().envs(self.env.iter().map(|(k, v)| (k.as_str(), v.as_str()))).envs(extra.iter().copied());
        let child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let pid = child.id() as libc::pid_t;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait_with_output());
        });
        match rx.recv_timeout(Duration::from_secs(40)) {
            Ok(o) => {
                let o = o.unwrap();
                (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), t.elapsed().as_secs_f64())
            }
            Err(_) => {
                // SAFETY: 이 시험이 띄운 bash 에만 보낸다
                unsafe { libc::kill(pid, libc::SIGKILL) };
                let _ = fs::remove_dir(self.lock());
                (-1, String::new(), t.elapsed().as_secs_f64())
            }
        }
    }

    /// 한 번 돌려 (rc, 이번에 늘어난 로그 줄, 덤프 파일 이름, 걸린 초).
    fn run(&self, extra: &[(&str, &str)]) -> (i32, Vec<String>, String, f64) {
        let n = self.log().len();
        let (rc, out, secs) = self.timed_dump(extra);
        let dumpf = Path::new(out.trim()).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        (rc, self.log()[n..].to_vec(), dumpf, secs)
    }

    /// `engram-dump.sh --brief` 한 번(감시가 1분마다 부르는 길). (rc, 이번에 늘어난 로그 줄).
    fn brief_only(&self, extra: &[(&str, &str)]) -> (i32, Vec<String>) {
        let n = self.log().len();
        let mut cmd = Command::new("/bin/bash");
        cmd.arg(&self.tool)
            .arg("--brief")
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .envs(extra.iter().copied());
        let rc = cmd.output().unwrap().status.code().unwrap_or(-1);
        (rc, self.log()[n..].to_vec())
    }

    fn ops(&self, p: &str) -> PathBuf {
        self.home.join("engram").join(p)
    }

    fn lock(&self) -> PathBuf {
        self.ops("backups/.engram-dump.lock")
    }

    fn log(&self) -> Vec<String> {
        fs::read_to_string(self.ops("logs/engram-dump.log")).unwrap_or_default().lines().map(str::to_owned).collect()
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn ages(dir: &Path) -> Vec<String> {
    names(dir).into_iter().filter(|n| n.ends_with(".age")).collect()
}

fn tail(v: &[String], n: usize) -> &[String] {
    &v[v.len().saturating_sub(n)..]
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "맥 전용(/opt/homebrew/bin/age-keygen)")]
fn engram_dump_drive() {
    let home = Tmp::new("dump-drive-test");
    fs::create_dir_all(home.join("engram/current")).unwrap();
    let prune = Path::new(env!("CARGO_BIN_EXE_engram-prune"));
    let current = home.join("engram/current/engram-prune");
    symlink(prune, &current).unwrap();
    let db = TestDb::empty("dumpfix");
    let keygen = Command::new("/opt/homebrew/bin/age-keygen").arg("-o").arg(home.join("age-key.txt")).output().unwrap();
    assert!(keygen.status.success());
    let pubkey = String::from_utf8_lossy(&keygen.stderr).split("Public key: ").nth(1).unwrap().to_owned();
    let pubf = home.join("age-public.txt");
    fs::write(&pubf, pubkey).unwrap();
    fs::create_dir(home.join("drive")).unwrap(); // 마운트된 Drive 의 부모 폴더 흉내
    let drive = home.join("drive/engram");
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let env = vec![
        ("HOME".to_owned(), s(home.path())),
        ("TMPDIR".to_owned(), s(home.path())),
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        ("ENGRAM_DB".to_owned(), db.name.clone()),
        ("ENGRAM_AGE_PUB".to_owned(), s(&pubf)),
        ("ENGRAM_DRIVE_DIR".to_owned(), s(&drive)),
    ];
    let w = World { tool: format!("{}/bin/engram-dump.sh", engram_ops::root()).into(), env, home };
    let state = w.ops(&format!("state/last-drive-copy-{}.txt", db.name));
    let backups = w.ops("backups");
    let last_dump = || -> Value {
        serde_json::from_str(&fs::read_to_string(w.ops(&format!("state/last-dump-{}.json", db.name))).unwrap_or_default())
            .unwrap_or(Value::Null)
    };
    let mut t = Checks::new("test_engram_dump_drive");

    // 첫 실행이 걸린 시간이 평소 덤프 한 번(시간 초과 시험의 기준)
    let (rc, _, _, base) = w.run(&[]);
    let local = ages(&backups);
    let copied = ages(&drive);
    t.check_d("D1 상태 파일 없는 첫 복사 → rc 0", rc == 0, format!("rc={rc} {:?}", tail(&w.log(), 1)));
    t.check_d(
        "D2 첫 복사 → 로컬 .age 4개(덤프·매니페스트·globals·conf)가 Drive 에 그대로",
        local.len() == 4 && copied == local,
        format!("local={local:?} drive={copied:?}"),
    );
    t.check("D3 첫 복사 → 상태 파일 기록", state.exists());

    let (rc, _, _, _) = w.run(&[]);
    let log = w.log();
    let after = ages(&drive);
    t.check_d(
        "D4 같은 날 두 번째 → rc 0, DRIVE SKIP, 새로 복사한 것 없음",
        rc == 0 && tail(&log, 3).iter().any(|x| x.contains("DRIVE SKIP")) && after == copied,
        format!("rc={rc} drive={after:?}"),
    );

    // D5 test_dump_not_failed_by_prune_failure
    let bad = drive.join("globals-20260231.sql.age");
    fs::write(&bad, [HEADER, b"\nbad date"].concat()).unwrap();
    let _ = fs::remove_file(&state);
    let (rc, new, dumpf, _) = w.run(&[]);
    let manifest = backups.join(dumpf.replace(".dump.age", ".manifest.json.age"));
    t.check_d(
        "D5 test_dump_not_failed_by_prune_failure 정리가 거부돼도 덤프 rc 0, DRIVE OK 뒤 DRIVE PRUNE FAIL rc=2, 덤프 FAIL 없음, 매니페스트·상태 그대로",
        rc == 0
            && new.iter().any(|x| x.contains("DRIVE PRUNE REFUSE"))
            && new.last().is_some_and(|x| x.ends_with(&format!("db={} DRIVE PRUNE FAIL rc=2", db.name)))
            && !new.iter().any(|x| x.contains(" FAIL") && !x.contains("DRIVE PRUNE"))
            && last_dump()["dump_file"] == json!(dumpf)
            && fs::read(&manifest).is_ok_and(|b| b.starts_with(HEADER))
            && drive.join(&dumpf).exists(),
        format!("rc={rc} tail={:?}", tail(&new, 2)),
    );
    fs::remove_file(&bad).unwrap();

    // D6 test_dump_runs_drive_prune_after_copy. 시험 DB 덤프는 knowledge- 이름이 아니라 정리가 안 건드린다. 정리 대상은 가짜 knowledge 세트
    let today = Dt::now_kst();
    let (y, m, _) = today.days(-130).ymd();
    let old = Dt::date(y, m, 10);
    for d in (0..14).map(|i| today.days(-i)).chain([old, Dt::date(y, m, 11)]) {
        let d = d.fmt("%Y%m%d");
        for n in [
            format!("knowledge-{d}-0007.dump.age"),
            format!("knowledge-{d}-0007.manifest.json.age"),
            format!("conf-{d}.tar.age"),
            format!("globals-{d}.sql.age"),
        ] {
            if !drive.join(&n).exists() {
                fs::write(drive.join(&n), [HEADER, b"\nfake ", n.as_bytes()].concat()).unwrap();
            }
        }
    }
    let _ = fs::remove_file(&state);
    let (rc, new, _, _) = w.run(&[]);
    let left = names(&drive);
    let (old_d, old_ym) = (old.fmt("%Y%m%d"), old.fmt("%Y%m"));
    t.check_d(
        "D6 하루 첫 복사 성공 뒤 정리가 --apply 로 돈다: 60일 밖 세트는 지우고 그 달 마지막 세트는 월말본으로, DRIVE PRUNE OK",
        rc == 0
            && new.iter().any(|x| x.ends_with("DRIVE OK"))
            && new.iter().any(|x| x.contains("DRIVE PRUNE OK renamed=4 deleted=4"))
            && !left.iter().any(|n| n.contains(&format!("-{old_d}")))
            && left.contains(&format!("knowledge-{old_ym}-monthend.dump.age"))
            && left.contains(&format!("globals-{old_ym}-monthend.sql.age")),
        format!("rc={rc} tail={:?}", tail(&new, 2)),
    );

    // D7 test_normal_path_lines_unchanged
    let _ = fs::remove_file(&state);
    let (rc, new, _, _) = w.run(&[]);
    let stamp = Regex::new(r"^\S+ \S+ KST db=\S+ ").unwrap();
    let shape = Regex::new(r"^DRIVE (COPY \S+ bytes=\d+|KEEP 이미 있음 \S+|OK)$").unwrap();
    let drive_lines: Vec<String> =
        new.iter().filter(|x| x.contains(" DRIVE ") && !x.contains("DRIVE PRUNE")).map(|x| stamp.replace(x, "").into_owned()).collect();
    t.check_d(
        "D7 test_normal_path_lines_unchanged 평소 경로: DRIVE COPY·KEEP 뒤 DRIVE OK 로 끝나고 시간 초과 줄 없음, 정리 줄은 DRIVE PRUNE",
        rc == 0
            && drive_lines.iter().all(|x| shape.is_match(x))
            && drive_lines.last().is_some_and(|x| x == "DRIVE OK")
            && drive_lines.first().is_some_and(|x| x.starts_with("DRIVE COPY "))
            && new.iter().any(|x| x.contains("DRIVE PRUNE"))
            && !new.iter().any(|x| x.contains("시간 초과")),
        format!("rc={rc} lines={drive_lines:?}"),
    );
    let (rc, _, _, _) = w.run(&[]);
    t.check(
        "D7b 같은 날 두 번째는 DRIVE SKIP 오늘 복사본 있음",
        rc == 0 && w.log().last().is_some_and(|l| l.ends_with("DRIVE SKIP 오늘 복사본 있음")),
    );

    // D8 test_hanging_prune_times_out_dump_succeeds. 멈춘 정리를 current/engram-prune 자리에 잠깐 둔다
    let fake_prune = w.home.join("fakebin/engram-prune");
    fs::create_dir(fake_prune.parent().unwrap()).unwrap();
    fs::write(&fake_prune, "#!/bin/sh\nexec sleep 60\n").unwrap();
    fs::set_permissions(&fake_prune, fs::Permissions::from_mode(0o755)).unwrap();
    let hanging_prune = |on: bool| {
        fs::remove_file(&current).unwrap();
        symlink(if on { fake_prune.as_path() } else { prune }, &current).unwrap();
    };
    let _ = fs::remove_file(&state);
    hanging_prune(true);
    let (rc, new, _, secs) = w.run(&[("ENGRAM_DRIVE_PRUNE_TIMEOUT", "2")]);
    t.check_d(
        "D8 test_hanging_prune_times_out_dump_succeeds 멈춘 정리는 예산 안에 끊기고 덤프는 rc 0, DRIVE OK 뒤 DRIVE PRUNE FAIL 시간 초과, lock 풀림",
        rc == 0
            && secs < base + 2.0 + 10.0
            && new.iter().any(|x| x.ends_with("DRIVE OK"))
            && new.last().is_some_and(|x| x.ends_with(&format!("db={} DRIVE PRUNE FAIL 시간 초과", db.name)))
            && !new.iter().any(|x| x.contains(" FAIL rc=") || x.contains("Terminated"))
            && !w.lock().exists()
            && last_dump()["dump_file"].as_str().is_some_and(|f| drive.join(f).exists()),
        format!("rc={rc} secs={secs:.1} base={base:.1} tail={:?}", tail(&new, 2)),
    );
    let (rc, new, _, _) = w.run(&[("ENGRAM_DRIVE_PRUNE_TIMEOUT", "2")]);
    hanging_prune(false);
    t.check_d(
        "D8b 이어지는 덤프가 lock 에 막히지 않고 돈다",
        rc == 0 && new.iter().any(|x| x.ends_with(" START")) && !new.iter().any(|x| x.contains("rc=75")),
        format!("rc={rc}"),
    );

    // D9 test_hanging_copy_times_out_lock_released
    let fakecp = w.home.join("fakecp");
    fs::create_dir(&fakecp).unwrap();
    fs::write(fakecp.join("cp"), "#!/bin/sh\n: > \"$2\"\nexec sleep 60\n").unwrap(); // .part 를 만들고 멈춤(먹통 마운트 흉내)
    fs::set_permissions(fakecp.join("cp"), fs::Permissions::from_mode(0o755)).unwrap();
    let _ = fs::remove_file(&state);
    let path = format!("{}:/usr/bin:/bin", s(&fakecp));
    let (rc, new, _, secs) = w.run(&[("ENGRAM_DRIVE_COPY_TIMEOUT", "2"), ("PATH", &path)]);
    let parts: Vec<String> = names(&drive).into_iter().filter(|n| n.starts_with('.') && n.ends_with(".part")).collect();
    t.check_d(
        "D9 test_hanging_copy_times_out_lock_released 멈춘 복사는 예산 안에 끊기고 DRIVE FAIL 시간 초과, 복사 실패와 같은 rc 5, .part 없음, 상태·DRIVE OK 없음, lock 풀림",
        rc == 5
            && secs < base + 2.0 + 10.0
            && new.iter().any(|x| x.ends_with(&format!("db={} DRIVE FAIL 시간 초과", db.name)))
            && parts.is_empty()
            && !new.iter().any(|x| x.contains("Terminated"))
            && !state.exists()
            && !new.iter().any(|x| x.ends_with("DRIVE OK"))
            && !w.lock().exists(),
        format!("rc={rc} secs={secs:.1} base={base:.1} part={parts:?} tail={:?}", tail(&new, 3)),
    );
    let (rc, new, _, _) = w.run(&[]);
    t.check_d(
        "D9b 다음 덤프는 lock 없이 돌아 복사를 다시 하고 DRIVE OK",
        rc == 0 && new.iter().any(|x| x.ends_with("DRIVE OK")),
        format!("rc={rc} tail={:?}", tail(&new, 2)),
    );

    // D10 개발 문서 묶음(ENGRAM_DOCS_DIR). 폴더가 없으면 한 줄만 남기고 덤프는 그대로
    let docs = w.home.join("repo/docs");
    let docs_s = s(&docs);
    let docs_age = format!("docs-{}.tar.age", Dt::now_kst().fmt("%Y%m%d"));
    // 장애 기록에서 docs-backup 의 마지막 종류(fail/ok)
    let docs_inc = || {
        fs::read_to_string(w.ops("state/incidents.tsv"))
            .unwrap_or_default()
            .lines()
            .rev()
            .find_map(|l| l.split('\t').collect::<Vec<_>>().get(1..3).filter(|c| c[0] == "docs-backup").map(|c| c[1].to_owned()))
            .unwrap_or_default()
    };
    let (rc, new, _, _) = w.run(&[("ENGRAM_DOCS_DIR", &docs_s)]);
    t.check_d(
        "D10 docs 폴더가 없으면 DOCS SKIP 폴더 없음 한 줄과 docs-backup fail, 덤프 rc 0, 묶음 없음",
        rc == 0 && new.iter().any(|x| x.ends_with("DOCS SKIP 폴더 없음")) && !backups.join(&docs_age).exists() && docs_inc() == "fail",
        format!("rc={rc} inc={} tail={:?}", docs_inc(), tail(&new, 2)),
    );
    fs::create_dir_all(docs.join("research")).unwrap();
    fs::write(docs.join("research/a.md"), "평가").unwrap();
    let _ = fs::remove_file(&state);
    let (rc, new, _, _) = w.run(&[("ENGRAM_DOCS_DIR", &docs_s)]);
    let plain = Command::new("/opt/homebrew/bin/age")
        .arg("-d")
        .arg("-i")
        .arg(w.home.join("age-key.txt"))
        .arg(backups.join(&docs_age))
        .output()
        .unwrap();
    let listed = Command::new("/usr/bin/tar")
        .arg("-tf")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            use std::io::Write;
            c.stdin.take().unwrap().write_all(&plain.stdout)?;
            c.wait_with_output()
        })
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    t.check_d(
        "D10b 하루 첫 덤프가 docs 를 암호 묶음으로 만들고 Drive 에도 복사, 풀면 docs/research/a.md",
        rc == 0
            && new.iter().any(|x| x.contains(&format!("docs 묶음 생성 {docs_age}")))
            && drive.join(&docs_age).exists()
            && fs::read(backups.join(&docs_age)).is_ok_and(|b| b.starts_with(HEADER))
            && !names(&backups).iter().any(|n| n.starts_with(".tmp-docs-"))
            && listed.lines().any(|l| l == "docs/research/a.md")
            && docs_inc() == "ok",
        format!("rc={rc} inc={} listed={listed:?} tail={:?}", docs_inc(), tail(&new, 3)),
    );
    let (rc, new, _, _) = w.run(&[("ENGRAM_DOCS_DIR", &docs_s)]);
    t.check_d(
        "D10c 같은 날 두 번째는 다시 묶지 않는다",
        rc == 0 && !new.iter().any(|x| x.contains("docs 묶음") || x.contains("DOCS ")),
        format!("rc={rc}"),
    );
    // 읽을 수 없는 파일이 있으면 묶기 실패(launchd 가 ~/Documents 를 못 읽을 때와 같은 모양)
    let locked = docs.join("research/locked.md");
    fs::write(&locked, "x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    fs::remove_file(backups.join(&docs_age)).unwrap();
    let (rc, new, _, _) = w.run(&[("ENGRAM_DOCS_DIR", &docs_s)]);
    t.check_d(
        "D10d 묶기에 실패하면 DOCS ERROR 한 줄과 docs-backup fail, 덤프 rc 0",
        rc == 0 && new.iter().any(|x| x.ends_with("DOCS ERROR 묶기 실패")) && !backups.join(&docs_age).exists() && docs_inc() == "fail",
        format!("rc={rc} inc={} tail={:?}", docs_inc(), tail(&new, 2)),
    );
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o600)).unwrap();

    // D11 시작 안내(brief) 한 장. current/engram-cli 자리에 범위 줄만 바꿔 찍는 가짜를 둔다(remote 거르기 자체는 API 시험 몫)
    fs::write(
        w.ops("current/engram-cli"),
        "#!/bin/sh\n[ \"$*\" = \"brief --actor bot-x\" ] || exit 2\n[ -z \"$ENGRAM_TOKEN\" ] || exit 3\n\
         printf '자료 한 줄\\n## 시작 안내 (오늘 %s)\\n- 이름표 bot-x | 범위 %s\\n## 영역 없음\\n%s' \"$FAKE_DAY\" \"$FAKE_SCOPE\" \"$FAKE_MEMORY\"\n",
    )
    .unwrap();
    fs::set_permissions(w.ops("current/engram-cli"), fs::Permissions::from_mode(0o755)).unwrap();
    let brief = w.home.join("drive/bot/brief.txt");
    let brief_s = s(&brief);
    let brief_inc = || {
        fs::read_to_string(w.ops("state/incidents.tsv"))
            .unwrap_or_default()
            .lines()
            .rev()
            .find_map(|l| l.split('\t').collect::<Vec<_>>().get(1..3).filter(|c| c[0] == "brief-export").map(|c| c[1].to_owned()))
            .unwrap_or_default()
    };
    let (rc, new, _, _) = w.run(&[("ENGRAM_BRIEF_FILE", &brief_s)]);
    t.check_d(
        "D11 이름표가 없으면 BRIEF ERROR 한 줄과 brief-export fail, 덤프 rc 0, 파일 없음",
        rc == 0 && new.iter().any(|x| x.ends_with("BRIEF ERROR ENGRAM_BRIEF_ACTOR 없음")) && !brief.exists() && brief_inc() == "fail",
        format!("rc={rc} tail={:?}", tail(&new, 2)),
    );
    let (rc, new, _, _) = w.run(&[("ENGRAM_BRIEF_FILE", &brief_s), ("ENGRAM_BRIEF_ACTOR", "bot-x"), ("FAKE_SCOPE", "read, work")]);
    t.check_d(
        "D11b remote 가 아닌 범위로 읽히면 쓰지 않는다(가린 영역이 섞일 수 있다)",
        rc == 0
            && new.iter().any(|x| x.ends_with("BRIEF ERROR remote 범위 토큰이 아니라 안 씀"))
            && !brief.exists()
            && brief_inc() == "fail",
        format!("rc={rc} tail={:?}", tail(&new, 2)),
    );
    fs::create_dir_all(brief.parent().unwrap()).unwrap();
    fs::write(&brief, "어제 것").unwrap();
    let remote =
        [("ENGRAM_BRIEF_FILE", brief_s.as_str()), ("ENGRAM_BRIEF_ACTOR", "bot-x"), ("FAKE_SCOPE", "remote"), ("ENGRAM_TOKEN", "egt_other")];
    let (rc, new, _, _) = w.run(&remote);
    let got = fs::read_to_string(&brief).unwrap_or_default();
    t.check_d(
        "D11c remote 로 읽히면 그 파일을 덮어쓰고 BRIEF OK, brief-export ok. 환경 변수 토큰은 빼고 이름표 토큰으로 읽는다. 임시 파일·.part 없음, 백업 폴더에 안 섞임",
        rc == 0
            && new.iter().any(|x| x.contains("BRIEF OK bytes="))
            && got.contains("- 이름표 bot-x | 범위 remote")
            && !got.contains("어제 것")
            && brief_inc() == "ok"
            && !names(&w.ops("state")).iter().any(|n| n.starts_with(".brief-"))
            && names(brief.parent().unwrap()) == ["brief.txt"]
            && !names(&drive).iter().any(|n| n.contains("brief")),
        format!("rc={rc} got={got:?} tail={:?}", tail(&new, 2)),
    );
    let (rc, new, _, _) = w.run(&remote);
    t.check_d("D11d 같은 날 두 번째는 다시 쓰지 않는다", rc == 0 && !new.iter().any(|x| x.contains("BRIEF")), format!("rc={rc}"));

    // D12 `--brief`: 덤프 없이, 글이 마지막에 쓴 것과 다를 때만 그 파일을 다시 쓴다
    let before = (ages(&backups), w.log().iter().filter(|l| l.ends_with(" START")).count());
    let no_dump = |w: &World| (ages(&backups), w.log().iter().filter(|l| l.ends_with(" START")).count()) == before && !w.lock().exists();
    fs::write(&brief, "손댐").unwrap();
    let (rc, new) = w.brief_only(&remote);
    let (rc2, new2) = w.brief_only(&[remote[0], remote[1], remote[2], ("FAKE_DAY", "내일")]);
    t.check_d(
        "D12 글이 그대로면(머리 줄의 날짜만 달라도) 파일도 로그도 안 건드린다",
        rc == 0 && rc2 == 0 && new.is_empty() && new2.is_empty() && fs::read_to_string(&brief).unwrap_or_default() == "손댐" && no_dump(&w),
        format!("rc={rc},{rc2} new={new:?} {new2:?}"),
    );
    // 감시 길은 core 스키마에 쓰인 적이 있을 때만 brief 를 받는다. 가짜 engram-cli 의 글을 바꾸는 자리마다 시험 DB 에 한 줄 쓴다
    db.admin("create schema core; create table core.items (n int)");
    let touch = || drop(db.admin("insert into core.items values (1)"));
    touch();
    let changed = [remote[0], remote[1], remote[2], ("FAKE_MEMORY", "- 새 기억\n")];
    fs::create_dir(w.lock()).unwrap();
    let (rc, new) = w.brief_only(&changed);
    fs::remove_dir(w.lock()).unwrap();
    let got = fs::read_to_string(&brief).unwrap_or_default();
    t.check_d(
        "D12b 글이 바뀌면 그 파일만 다시 쓰고 BRIEF OK. 덤프가 도는 중(lock)이어도 쓰고, 덤프는 안 뜬다. 임시 파일·.part 없음",
        rc == 0
            && new.len() == 1
            && new[0].contains("BRIEF OK bytes=")
            && got.ends_with("- 새 기억\n")
            && no_dump(&w)
            && !names(&w.ops("state")).iter().any(|n| n.starts_with(".brief-"))
            && names(brief.parent().unwrap()) == ["brief.txt"],
        format!("rc={rc} got={got:?} new={new:?}"),
    );
    let (rc, new) = w.brief_only(&changed);
    t.check_d("D12c 쓴 뒤 다음 1분은 다시 쓰지 않는다", rc == 0 && new.is_empty(), format!("rc={rc} new={new:?}"));
    let incs =
        || fs::read_to_string(w.ops("state/incidents.tsv")).unwrap_or_default().lines().filter(|l| l.contains("\tbrief-export\t")).count();
    let n = incs();
    touch();
    let (rc, new) = w.brief_only(&[remote[0], ("ENGRAM_BRIEF_ACTOR", "bot-y"), remote[2], ("FAKE_MEMORY", "- 다른 글\n")]);
    t.check_d(
        "D12d 못 읽으면(API 가 잠깐 내려간 때) 아무것도 안 남긴다. 파일은 그대로",
        rc == 0 && new.is_empty() && incs() == n && fs::read_to_string(&brief).unwrap_or_default() == got,
        format!("rc={rc} new={new:?}"),
    );
    let not_remote = [remote[0], remote[1], ("FAKE_SCOPE", "read, work"), ("FAKE_MEMORY", "- 가린 글\n")];
    let (rc, new) = w.brief_only(&not_remote);
    let (rc2, new2) = w.brief_only(&not_remote);
    t.check_d(
        "D12e remote 가 아닌 범위면 쓰지 않고 brief-export fail. 같은 실패가 이어지면 로그·장애 기록을 다시 쓰지 않는다",
        rc == 0
            && rc2 == 0
            && new.len() == 1
            && new[0].ends_with("BRIEF ERROR remote 범위 토큰이 아니라 안 씀")
            && new2.is_empty()
            && incs() == n + 1
            && brief_inc() == "fail"
            && fs::read_to_string(&brief).unwrap_or_default() == got,
        format!("rc={rc},{rc2} new={new:?} {new2:?}"),
    );
    let (rc, new) = w.brief_only(&changed);
    t.check_d(
        "D12f 다시 remote 로 읽히고 글이 그대로면 쓰지 않고 장애만 ok 로 닫는다",
        rc == 0 && new.is_empty() && brief_inc() == "ok" && incs() == n + 2,
        format!("rc={rc} new={new:?} inc={}", brief_inc()),
    );
    let nowhere = s(&w.home.join("no-mount/bot/brief.txt"));
    touch();
    let (rc, new) = w.brief_only(&[("ENGRAM_BRIEF_FILE", nowhere.as_str()), remote[1], remote[2], ("FAKE_MEMORY", "- 또 바뀜\n")]);
    t.check_d(
        "D12g 파일을 못 쓰면 BRIEF ERROR 한 줄과 brief-export fail. 쓴 것으로 치지 않아 다음 1분에 다시 한다",
        rc == 0 && new.len() == 1 && new[0].ends_with("BRIEF ERROR 파일 쓰기 실패") && brief_inc() == "fail",
        format!("rc={rc} new={new:?}"),
    );
    let (rc, new) = w.brief_only(&[remote[0], remote[1], remote[2], ("FAKE_MEMORY", "- 또 바뀜\n")]);
    t.check_d(
        "D12h 쓸 수 있게 되면 그 글을 쓰고 ok 로 닫는다",
        rc == 0
            && new.len() == 1
            && new[0].contains("BRIEF OK")
            && brief_inc() == "ok"
            && fs::read_to_string(&brief).unwrap_or_default().ends_with("- 또 바뀜\n"),
        format!("rc={rc} new={new:?}"),
    );
    let quiet = [remote[0], remote[1], remote[2], ("FAKE_MEMORY", "- DB 는 그대로\n")];
    let (rc, new) = w.brief_only(&quiet);
    touch();
    let (rc2, new2) = w.brief_only(&quiet);
    t.check_d(
        "D12j DB(core)에 쓰인 것이 없으면 brief 를 받지 않는다(가짜의 글이 달라도 그대로). 쓰이면 다음 1분에 받아 쓴다",
        rc == 0
            && rc2 == 0
            && new.is_empty()
            && new2.len() == 1
            && new2[0].contains("BRIEF OK")
            && w.ops("state/last-brief.stamp").exists(),
        format!("rc={rc},{rc2} new={new:?} {new2:?}"),
    );
    let (rc, new) = w.brief_only(&[]);
    t.check_d(
        "D12i ENGRAM_BRIEF_FILE 이 없으면 아무것도 안 한다",
        rc == 0 && new.is_empty() && no_dump(&w),
        format!("rc={rc} new={new:?}"),
    );
}
