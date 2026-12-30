//! `bin/engram-dump.sh` 의 가벼운 덤프(a0): 시간별 덤프는 그림 표(core.images) 내용을 빼고, 하루 첫 덤프·새 그림 뒤·요청 때는 다 뜬다.
//! 가벼운 덤프의 복원 연습과, 매니페스트 images_from 의 전체 덤프로 그림을 채우는 길도 본다.
//! 가짜 HOME·임시 age 키·시험 DB(`rt_dumplight_*`)로만 돌린다. 실제 backups·state·키·knowledge DB 는 안 건드린다.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use engram_testkit::db::{self, TestDb};
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value};

const AGE: &str = "/opt/homebrew/bin/age";

fn keygen(to: &Path) -> String {
    let o = Command::new("/opt/homebrew/bin/age-keygen").arg("-o").arg(to).output().unwrap();
    assert!(o.status.success());
    String::from_utf8_lossy(&o.stderr).split("Public key: ").nth(1).unwrap().trim().to_owned()
}

struct World {
    home: Tmp,
    env: Vec<(String, String)>,
}

impl World {
    fn ops(&self, p: &str) -> PathBuf {
        self.home.join("engram").join(p)
    }

    fn log(&self) -> Vec<String> {
        fs::read_to_string(self.ops("logs/engram-dump.log")).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    fn script(&self, name: &str, extra: &[(&str, &str)], stdin: &[u8]) -> (i32, String) {
        let mut c = Command::new("/bin/bash")
            .arg(format!("{}/bin/{name}", engram_ops::root()))
            .env_clear()
            .envs(self.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .envs(extra.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(stdin).unwrap();
        let o = c.wait_with_output().unwrap();
        (o.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
    }

    /// 덤프 한 번. (rc, 이번에 늘어난 로그 줄, 덤프 파일 이름)
    fn dump(&self, extra: &[(&str, &str)]) -> (i32, Vec<String>, String) {
        let n = self.log().len();
        let (rc, out) = self.script("engram-dump.sh", extra, b"");
        let name = out.lines().find(|l| l.ends_with(".dump.age")).map(|l| Path::new(l).file_name().unwrap().to_string_lossy().into_owned());
        (rc, self.log()[n..].to_vec(), name.unwrap_or_default())
    }

    fn open(&self, file: &str) -> Vec<u8> {
        let o = Command::new(AGE)
            .arg("-d")
            .arg("-i")
            .arg(self.home.join("age-key.txt"))
            .arg(self.ops(&format!("backups/{file}")))
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        o.stdout
    }

    fn manifest(&self, dump: &str) -> Value {
        serde_json::from_slice(&self.open(&dump.replace(".dump.age", ".manifest.json.age"))).unwrap()
    }
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "맥 전용(/opt/homebrew/bin/age-keygen)")]
fn engram_dump_light() {
    let home = Tmp::new("dump-light-test");
    let db = TestDb::empty("dumplight");
    db.admin(
        "create schema core;
         create table core.images(id bigint generated always as identity primary key, bytes bytea not null);
         create table core.notes(id int primary key, body text);
         insert into core.images(bytes) select decode(repeat('ab', 100), 'hex') from generate_series(1, 2);
         insert into core.notes values (1, '![a](/img/1) ![b](/img/2)')",
    );
    let pubf = home.join("age-public.txt");
    fs::write(&pubf, keygen(&home.join("age-key.txt"))).unwrap();
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let env = vec![
        ("HOME".to_owned(), s(home.path())),
        ("TMPDIR".to_owned(), s(home.path())),
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
        ("ENGRAM_DB".to_owned(), db.name.clone()),
        ("ENGRAM_AGE_PUB".to_owned(), s(&pubf)),
    ];
    let w = World { home, env };
    let full_state = || fs::read_to_string(w.ops(&format!("state/last-full-dump-{}.txt", db.name))).unwrap_or_default();
    let has = |lines: &[String], text: &str| lines.iter().any(|l| l.contains(text));
    let today = Dt::now_kst().fmt("%Y%m%d");
    let mut t = Checks::new("test_engram_dump_light");

    let (rc, log, first) = w.dump(&[]);
    let m = w.manifest(&first);
    t.check_d(
        "L1 오늘 첫 덤프 → 다 뜬다(FULL), 매니페스트 뺀 표 없음, 표식에 날짜·그림 번호·파일",
        rc == 0
            && has(&log, "FULL 그림 포함(오늘 첫 덤프)")
            && m["excluded_table_data"] == serde_json::json!([])
            && m["images_from"].is_null()
            && full_state().trim() == format!("{today} 2 {first}"),
        format!("rc={rc} {log:?} {}", full_state()),
    );

    let (rc, log, light) = w.dump(&[]);
    let m = w.manifest(&light);
    t.check_d(
        "L2 같은 날 새 그림 없음 → 가볍게(LIGHT), 매니페스트에 뺀 표와 채울 전체 덤프, 표식 그대로",
        rc == 0
            && has(&log, &format!("LIGHT 그림 표 내용 뺌(core.images), 채울 전체 덤프 {first}"))
            && m["excluded_table_data"] == serde_json::json!(["core.images"])
            && m["images_from"] == serde_json::json!(first)
            && m["row_counts"]["core.images"] == serde_json::json!(2)
            && full_state().trim() == format!("{today} 2 {first}"),
        format!("rc={rc} {log:?}"),
    );

    db.admin("insert into core.images(bytes) values (decode('cdcd', 'hex'))");
    let (rc, log, third) = w.dump(&[]);
    t.check_d(
        "L3 새 그림 뒤 → 다 뜬다, 표식이 새 번호로",
        rc == 0 && has(&log, "FULL 그림 포함(새 그림 2→3)") && full_state().trim() == format!("{today} 3 {third}"),
        format!("rc={rc} {log:?}"),
    );
    let (_, _, light2) = w.dump(&[]);
    t.check("L4 그 뒤는 다시 가볍게, 채울 덤프는 방금 전체 덤프", w.manifest(&light2)["images_from"] == serde_json::json!(third));

    let req = w.ops("state/dump-full-request");
    fs::write(&req, b"").unwrap();
    let (rc, log, _) = w.dump(&[]);
    t.check_d(
        "L5 배포 요청 표식 → 다 뜨고 표식을 지운다",
        rc == 0 && has(&log, "FULL 그림 포함(배포 요청)") && !req.exists(),
        format!("{log:?}"),
    );
    let (rc, log, _) = w.dump(&[("ENGRAM_DUMP_FULL", "1")]);
    t.check_d("L6 ENGRAM_DUMP_FULL(PG 감시) → 다 뜬다", rc == 0 && has(&log, "FULL 그림 포함(ENGRAM_DUMP_FULL)"), format!("{log:?}"));

    // Drive 사본을 아직 못 만든 날은 다 뜬다(Drive 에 가는 덤프가 가볍지 않게)
    let gone = s(&w.home.join("no-mount/engram"));
    let (rc, log, _) = w.dump(&[("ENGRAM_DRIVE_DIR", &gone)]);
    t.check_d(
        "L7 오늘 Drive 사본 전 → 다 뜬다(마운트가 없어 rc 5)",
        rc == 5 && has(&log, "FULL 그림 포함(오늘 Drive 사본 전)"),
        format!("rc={rc} {log:?}"),
    );

    // 복원 연습: 가벼운 덤프는 그림 표를 견주지 않고 알린다
    let key = fs::read(w.home.join("age-key.txt")).unwrap();
    let path = s(&w.ops(&format!("backups/{light2}")));
    let mut c = Command::new("/bin/bash");
    c.arg(format!("{}/bin/engram-restore-drill", engram_ops::root()))
        .arg(&path)
        .env_clear()
        .envs(w.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(&key).unwrap();
    let o = child.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    t.check_d(
        "L8 가벼운 덤프 복원 연습 → 통과, 뺀 표와 채울 전체 덤프를 한 줄로",
        o.status.code() == Some(0)
            && out.contains(&format!("내용을 뺀 표 core.images: 이 덤프에는 없음. 채울 전체 덤프 {third}"))
            && out.contains("통과 tables=2"),
        out.clone(),
    );

    // 채우기: 가벼운 덤프를 되살린 뒤 images_from 의 전체 덤프에서 그림 표 내용만 넣고 번호를 맞춘다
    let bin = db::base().pg_bin();
    let scratch = format!("{}_fill", db.name);
    db::drop_db(&scratch);
    db::admin("postgres", &format!("create database {scratch}")).unwrap();
    let (lp, fp) = (w.home.join("light.dump"), w.home.join("full.dump"));
    fs::write(&lp, w.open(&light2)).unwrap();
    fs::write(&fp, w.open(&third)).unwrap();
    let run = |args: &[&str]| Command::new(bin.join("pg_restore")).args(args).output().unwrap().status.success();
    let restored = run(&["--exit-on-error", "-d", &scratch, &s(&lp)]);
    let empty = db::admin(&scratch, "select count(*) from core.images").unwrap();
    let filled = run(&["--exit-on-error", "--data-only", "-n", "core", "-t", "images", "-d", &scratch, &s(&fp)]);
    let after = db::admin(
        &scratch,
        "select setval(pg_get_serial_sequence('core.images', 'id'), (select max(id) from core.images));
         insert into core.images(bytes) values ('\\x00') returning id",
    );
    let count = db::admin(&scratch, "select count(*) from core.images").unwrap();
    db::drop_db(&scratch);
    t.check_d(
        "L9 가벼운 덤프를 되살리면 그림 표가 비고, 전체 덤프에서 채운 뒤 번호를 맞추면 새 그림이 4번으로 들어간다",
        restored && empty == "0" && filled && after.as_ref().is_ok_and(|v| v.lines().nth(1) == Some("4")) && count == "4",
        format!("restored={restored} empty={empty} filled={filled} after={after:?} count={count}"),
    );
}
