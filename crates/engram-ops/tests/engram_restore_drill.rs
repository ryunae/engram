//! `bin/engram-restore-drill`: 암호화 백업을 개인키로 풀어 임시 DB 에 되살려 보는 연습.
//! 가짜 HOME·임시 age 키·시험 DB(`rt_drill_*`)로만 돌린다. 실제 backups·키·knowledge DB 는 안 건드린다.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use engram_testkit::db::{self, TestDb};
use engram_testkit::{Checks, Tmp};

fn keygen(to: &Path) -> String {
    let o = Command::new("/opt/homebrew/bin/age-keygen").arg("-o").arg(to).output().unwrap();
    assert!(o.status.success());
    String::from_utf8_lossy(&o.stderr).split("Public key: ").nth(1).unwrap().trim().to_owned()
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "맥 전용(/opt/homebrew/bin/age-keygen)")]
fn engram_restore_drill() {
    let home = Tmp::new("restore-drill-test");
    let db = TestDb::empty("drill");
    db.run("create table t(id int primary key, body text); insert into t select g, 'row '||g from generate_series(1,7) g").unwrap();
    let pubf = home.join("age-public.txt");
    fs::write(&pubf, keygen(&home.join("age-key.txt"))).unwrap();
    keygen(&home.join("other-key.txt"));
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let env =
        [("HOME", s(home.path())), ("PATH", "/usr/bin:/bin".to_owned()), ("ENGRAM_DB", db.name.clone()), ("ENGRAM_AGE_PUB", s(&pubf))];
    let root = engram_ops::root();
    let dump = Command::new("/bin/bash").arg(format!("{root}/bin/engram-dump.sh")).env_clear().envs(env.iter().cloned()).output().unwrap();
    assert!(dump.status.success(), "{}", String::from_utf8_lossy(&dump.stderr));
    let backups = home.join("engram/backups");
    let scratch = format!("{}_drill", db.name);
    let drill = |key: &str| -> (i32, String) {
        let mut c = Command::new("/bin/bash")
            .arg(format!("{root}/bin/engram-restore-drill"))
            .env_clear()
            .envs(env.iter().cloned())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(fs::read(home.join(key)).unwrap().as_slice()).unwrap();
        let o = c.wait_with_output().unwrap();
        (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    };
    // 평문 덤프와 임시 DB 가 남지 않았는지
    let clean = || {
        let plain: Vec<_> = fs::read_dir(&backups)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.ends_with(".age"))
            .collect();
        let left = db::admin("postgres", &format!("select count(*) from pg_database where datname='{scratch}'")).unwrap();
        (plain, left.trim().to_owned())
    };
    let mut t = Checks::new("test_engram_restore_drill");

    let (rc, out) = drill("age-key.txt");
    t.check_d("R1 맞는 키 → rc 0, 통과 줄에 표 1개 행 7개", rc == 0 && out.contains("통과 tables=1 rows=7"), format!("rc={rc} {out}"));
    let (plain, left) = clean();
    t.check_d("R2 끝나면 평문과 임시 DB 가 없다", plain.is_empty() && left == "0", format!("{plain:?} db={left}"));

    let (rc, out) = drill("other-key.txt");
    t.check_d("R3 다른 키 → rc 1, 실패 줄", rc == 1 && out.contains("실패 step=decrypt"), format!("rc={rc} {out}"));
    let (plain, left) = clean();
    t.check_d("R4 실패해도 평문과 임시 DB 가 없다", plain.is_empty() && left == "0", format!("{plain:?} db={left}"));

    // 덤프 뒤에 본 DB 가 달라져도 연습은 매니페스트(덤프 시점)와 견준다
    db.run("delete from t where id > 3").unwrap();
    let (rc, out) = drill("age-key.txt");
    t.check_d("R5 본 DB 가 바뀌어도 덤프 시점 행 수로 통과", rc == 0 && out.contains("rows=7"), format!("rc={rc} {out}"));
}
