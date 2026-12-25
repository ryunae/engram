//! `engram-restore-check` 와 상태 화면 버튼(`engram-statuspage`)을 시험한다.
//! R1~R10 은 화면 없이 실행 파일만 돌린다. R11~R14·R16 은 옛 화면의 단추다. 옛 화면 크레이트를 지울 때 그 줄만 뺀다.
//! 원본 DB `rt_rcsrc_*`, 시험 DB `rt_rcscr_*`, 임시 backups·state·tmp·logs·pg_bin 만 쓴다.
//! 실제 DB(knowledge)·운영 시험 DB(engram_restore_check)·실제 ~/engram 은 건드리지 않는다.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use engram_testkit::db::{TestDb, admin, base};
use engram_testkit::proc::{Proc, cargo_bin, free_port, wait_port};
use engram_testkit::{Checks, Tmp, Value, http, json, unique};
use sha2::{Digest, Sha256};

const KEYS: [&str; 11] =
    ["started_at_kst", "ok", "failed_step", "restore", "cleanup_ok", "ledger", "notes", "share", "age_file", "seconds", "finished_at_kst"];
const RKEYS: [&str; 9] = [
    "tables",
    "total_rows",
    "row_counts_match",
    "mismatched_tables",
    "extensions_match",
    "extensions",
    "extensions_restored",
    "schema_migration_match",
    "schema_migration",
];
const BINS: [&str; 6] = ["psql", "pg_dump", "createdb", "dropdb", "pg_isready", "pg_restore"];

struct W {
    root: Tmp,
    state: PathBuf,
    backups: PathBuf,
    tmp: PathBuf,
    logs: PathBuf,
    fakebin: PathBuf,
    src: String,
    scr: String,
    status_port: u16,
}

fn psql(db: &str, sql: &str) -> String {
    admin(db, sql).unwrap()
}

fn dbs() -> BTreeSet<String> {
    psql("postgres", "select datname from pg_database").lines().map(str::to_owned).collect()
}

fn keys(v: &Value) -> Vec<&str> {
    v.as_object().map(|m| m.keys().map(String::as_str).collect()).unwrap_or_default()
}

fn chmod_x(p: &Path) {
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}

/// 다른 실행이 잡은 것처럼 잠금을 쥔다. 값이 사라지면 놓는다.
fn hold(p: &Path) -> File {
    let f = File::create(p).unwrap();
    // SAFETY: f 가 살아 있는 동안의 파일 번호다
    assert_eq!(unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0, "잠금을 못 잡음");
    f
}

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).unwrap().modified().unwrap()
}

impl W {
    /// `base()` 를 덮어쓴 설정. `pg_bin` 과 `scratch_db` 와 덧붙일 값만 바꿔 쓴다.
    fn cfg(&self, name: &str, pg_bin: &Path, scratch: &str, extra: &[(&str, toml::Value)]) -> PathBuf {
        let s = |p: &Path| toml::Value::String(p.to_string_lossy().into_owned());
        let mut paths = toml::Table::new();
        for (k, p) in [("state_dir", &self.state), ("backup_dir", &self.backups), ("tmp_dir", &self.tmp), ("log_dir", &self.logs)] {
            paths.insert(k.into(), s(p));
        }
        let mut rc = toml::Table::new();
        rc.insert("scratch_db".into(), toml::Value::String(scratch.into()));
        let mut over = vec![
            ("db.name", toml::Value::String(self.src.clone())),
            ("db.pg_bin", s(pg_bin)),
            ("paths", toml::Value::Table(paths)),
            ("restore_check", toml::Value::Table(rc)),
            ("status_url", toml::Value::String(format!("http://127.0.0.1:{}", self.status_port))),
            ("engram_url", toml::Value::String("http://127.0.0.1:9".into())), // 없는 곳(상태 화면은 engram down 으로 표시만)
            ("status.tailnet", toml::Value::Boolean(false)),
        ];
        over.extend(extra.iter().cloned());
        base().write(&self.root.join(name), &over)
    }

    fn main_cfg(&self) -> PathBuf {
        self.root.join("engram.toml")
    }

    /// 가짜 pg_restore: real / fail(실패) / mismatch(복원 뒤 시험 DB 에서 한 행 지움).
    fn set_restore(&self, kind: &str) {
        let p = self.fakebin.join("pg_restore");
        fs::remove_file(&p).unwrap();
        let pg = base().pg_bin();
        if kind == "real" {
            symlink(pg.join("pg_restore"), &p).unwrap();
            return;
        }
        let body = match kind {
            "fail" => "exit 1\n".to_owned(),
            _ => format!(
                "{0}/pg_restore \"$@\" || exit $?\n{0}/psql -X -q -d {1} -c \"delete from public.notes where id = 1\" >/dev/null\n",
                pg.display(),
                self.scr
            ),
        };
        fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
        chmod_x(&p);
    }

    fn make_age(&self, good: bool) {
        for e in fs::read_dir(&self.backups).unwrap().flatten() {
            fs::remove_file(e.path()).unwrap();
        }
        let mut data = if good { b"age-encryption.org/v1\n".to_vec() } else { b"PLAINTEXT-NOT-AGE\n".to_vec() };
        let mut noise = [0u8; 256];
        File::open("/dev/urandom").unwrap().read_exact(&mut noise).unwrap();
        data.extend_from_slice(&noise);
        let name = format!("{}-20261026-2207.dump.age", self.src);
        fs::write(self.backups.join(&name), &data).unwrap();
        let sha: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        fs::write(
            self.state.join(format!("last-dump-{}.json", self.src)),
            json!({"dump_file": name, "dump_age_bytes": data.len(), "dump_age_sha256": sha}).to_string(),
        )
        .unwrap();
    }

    fn run_with(&self, cfg: &Path) -> (i32, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_engram-restore-check"))
            .arg("--config")
            .arg(cfg)
            .env("HOME", self.root.join("home"))
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        let all = out.clone() + &String::from_utf8_lossy(&o.stderr);
        let all = all.trim();
        let tail: String = all.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect();
        println!("  $ engram-restore-check -> rc={} | {tail}", o.status.code().unwrap_or(-1));
        (o.status.code().unwrap_or(-1), out)
    }

    fn run(&self) -> i32 {
        self.run_with(&self.main_cfg()).0
    }

    fn alert(&self) -> PathBuf {
        self.state.join("RESTORE-ALERT")
    }

    fn alert_lines(&self) -> Vec<String> {
        fs::read_to_string(self.alert()).map(|t| t.lines().map(str::to_owned).collect()).unwrap_or_default()
    }

    /// 장애 기록의 (종류, 글).
    fn incidents(&self) -> Vec<(String, String)> {
        fs::read_to_string(self.state.join("incidents.tsv"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('\t').collect::<Vec<_>>())
            .filter(|f| f.len() == 4 && f[1] == "restore-check")
            .map(|f| (f[2].to_owned(), f[3].to_owned()))
            .collect()
    }

    fn result(&self) -> PathBuf {
        self.state.join("last-restore-check.json")
    }

    fn res(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.result()).unwrap()).unwrap()
    }

    fn handled(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(self.state.join("handled"))
            .map(|rd| {
                rd.flatten().map(|e| e.path()).filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("RESTORE-ALERT-")).collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    fn src_counts(&self) -> String {
        psql(&self.src, "select count(*) from notes") + "/" + &psql(&self.src, "select count(*) from schema_migrations")
    }

    /// 화면의 버튼을 누를 때와 같은 요청(같은 출처 Origin). 303 의 Location 을 돌려준다.
    fn press(&self, origin: &str) -> (u16, String) {
        let r = http::request(
            self.status_port,
            "POST",
            "/restore-check",
            Some(b""),
            &[("Origin", origin), ("Content-Type", "application/x-www-form-urlencoded")],
        );
        (r.status, r.header("Location").unwrap_or("").to_owned())
    }

    fn status(&self) -> Value {
        http::request(self.status_port, "GET", "/status.json", None, &[]).json()
    }

    /// 버튼이 시작한 점검이 끝나 결과 파일이 바뀔 때까지(60초).
    fn wait_button(&self, old: SystemTime) -> Value {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let s = self.status();
            if (s["restore_running"] == false && mtime(&self.result()) != old) || Instant::now() > end {
                return s;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

#[test]
fn restore_check() {
    let mut t = Checks::new("test_restore_check");
    let root = Tmp::new("rc-test");
    let (state, backups, tmp, logs, fakebin) =
        (root.join("state"), root.join("backups"), root.join("tmp"), root.join("logs"), root.join("fakebin"));
    for d in [&state, &backups, &tmp, &logs, &fakebin, &root.join("home")] {
        fs::create_dir_all(d).unwrap();
    }
    for b in BINS {
        symlink(base().pg_bin().join(b), fakebin.join(b)).unwrap();
    }
    let src_db = TestDb::empty("rcsrc");
    // 확장 없는 원본 DB
    src_db.admin("drop extension vector; drop extension pgroonga");
    let scr = format!("rt_rcscr_{}", unique());
    let scr_guard = TestDb { name: scr.clone() }; // 점검이 남긴 시험 DB 가 있으면 끝에 지운다(만들지는 않는다)
    let w = W { root, state, backups, tmp, logs, fakebin, src: src_db.name.clone(), scr: scr.clone(), status_port: free_port() };
    w.cfg("engram.toml", &w.fakebin, &w.scr, &[]);

    psql(
        &w.src,
        "create table notes(id int primary key, t text); insert into notes select g, 'n'||g from generate_series(1,5) g;\
         create table schema_migrations(version int); insert into schema_migrations values (1),(2),(3),(4);",
    );
    let src_counts_before = w.src_counts();
    w.make_age(true);

    let rc = w.run();
    let r = w.res();
    t.check_d(
        "R1 정상 -> rc 0, ok=true, 결과 JSON 키 형식 그대로",
        rc == 0
            && r["ok"] == true
            && keys(&r) == KEYS
            && keys(&r["restore"]) == RKEYS
            && r["restore"]["tables"] == 2
            && r["restore"]["total_rows"] == 9
            && r["ledger"].is_null()
            && r["notes"].is_null()
            // 공유 역할은 클러스터 전체에 있어 이 맥에 engram_share 가 있으면 잰 값이, 없으면 null 이 온다. 모양만 본다
            && (r["share"].is_null() || ["role", "usage", "execute"].iter().all(|k| !r["share"][k].is_null())),
        &r["failed_step"],
    );
    let leftover_dumps = fs::read_dir(&w.tmp).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("restore-check-"));
    let log = fs::read_to_string(w.logs.join("restore-check.log")).unwrap_or_default();
    t.check(
        "R1b 시험 DB, 임시 덤프 안 남음, RESTORE-ALERT 없음, 로그 OK 한 줄",
        !dbs().contains(&w.scr) && !leftover_dumps && !w.alert().exists() && log.matches('\n').count() == 1 && log.contains(" OK "),
    );

    w.set_restore("fail");
    let rc = w.run();
    let r = w.res();
    let lines = w.alert_lines();
    t.check_d(
        "R2 pg_restore 실패 -> rc 1, failed_step=pg_restore, 시험 DB 정리됨, RESTORE-ALERT 한 줄(날짜, 단계, 사유)",
        rc == 1
            && r["ok"] == false
            && r["failed_step"] == "pg_restore"
            && r["cleanup_ok"] == true
            && !dbs().contains(&w.scr)
            && lines.len() == 1
            && lines[0].contains("KST key=pg_restore 단계=pg_restore 사유="),
        format!("{lines:?}"),
    );
    let rc = w.run();
    t.check_d(
        "R3 같은 사유 반복 -> RESTORE-ALERT 그대로 한 줄(중복 안 씀)",
        rc == 1 && w.alert_lines().len() == 1,
        format!("{:?}", w.alert_lines()),
    );

    t.check_d(
        "R3b 장애 기록: 통과만 있을 때는 없고, 실패는 fail 한 줄(같은 사유는 다시 안 씀)",
        w.incidents() == [("fail".to_owned(), "복원 점검 실패: pg_restore 단계 실패".to_owned())],
        format!("{:?}", w.incidents()),
    );

    w.set_restore("mismatch");
    let rc = w.run();
    let r = w.res();
    let lines = w.alert_lines();
    let last = lines.last().cloned().unwrap_or_default();
    t.check_d(
        "R4 행 수 불일치 -> rc 1, row_counts_match=false, public.notes, 새 사유 compare 한 줄 추가",
        rc == 1
            && r["restore"]["row_counts_match"] == false
            && r["restore"]["mismatched_tables"] == json!(["public.notes"])
            && lines.len() == 2
            && last.contains("key=compare")
            && last.contains("public.notes")
            && !dbs().contains(&w.scr),
        format!("{lines:?}"),
    );

    w.set_restore("real");
    w.make_age(false);
    let rc = w.run();
    let r = w.res();
    let lines = w.alert_lines();
    t.check_d(
        "R5 .age 머리글 깨짐 -> rc 1, age_file.header_ok=false, 사유 age_file 한 줄 추가",
        rc == 1 && r["age_file"]["header_ok"] == false && lines.len() == 3 && lines.last().is_some_and(|l| l.contains("key=age_file")),
        format!("{lines:?}"),
    );
    w.make_age(true);

    let before = fs::read_to_string(w.result()).unwrap();
    let lock = hold(&w.state.join("restore-check.lock"));
    let rc = w.run();
    drop(lock);
    let lines = w.alert_lines();
    t.check_d(
        "R6 lock 잡혀 있음 -> rc 2 시작 안 함, 사유 lock 추가, 결과 JSON 안 바뀜, 시험 DB 안 만듦",
        rc == 2
            && lines.last().is_some_and(|l| l.contains("key=lock"))
            && lines.len() == 4
            && fs::read_to_string(w.result()).unwrap() == before
            && !dbs().contains(&w.scr),
        format!("{:?}", lines.last()),
    );

    let held = TestDb::named(&w.scr);
    psql(&w.scr, "create table keepme(x int); insert into keepme values (42);");
    let rc = w.run();
    let still = dbs().contains(&w.scr) && psql(&w.scr, "select x from keepme") == "42";
    let lines = w.alert_lines();
    t.check_d(
        "R7 시험 DB 이름 이미 있음 -> rc 2 시작 안 함, 사유 scratch_exists 추가, 그 DB 안 지움, 결과 JSON 안 바뀜",
        rc == 2
            && lines.last().is_some_and(|l| l.contains("key=scratch_exists"))
            && still
            && fs::read_to_string(w.result()).unwrap() == before,
        format!("{:?}", lines.last()),
    );
    let rc = w.run();
    t.check("R7b 같은 사유 반복 -> 안 늘어남", rc == 2 && w.alert_lines().len() == 5);
    drop(held);

    let n_alert = w.alert_lines().len();
    let rc = w.run();
    let handled = w.handled();
    t.check(
        "R8 다음 성공 -> rc 0, RESTORE-ALERT 를 handled/ 로 옮김(내용 그대로)",
        rc == 0
            && w.res()["ok"] == true
            && !w.alert().exists()
            && handled.len() == 1
            && fs::read_to_string(&handled[0]).unwrap().lines().count() == n_alert,
    );
    let inc = w.incidents();
    t.check_d(
        "R8c 장애 기록: 사유가 바뀔 때마다 fail 한 줄(시작 안 함은 안 씀), 회복은 ok 한 줄",
        inc.iter().map(|x| x.0.as_str()).collect::<Vec<_>>() == ["fail", "fail", "fail", "ok"]
            && inc[1].1.contains("public.notes")
            && inc[3].1 == "복원 점검 통과",
        format!("{inc:?}"),
    );
    let loglines: Vec<String> = fs::read_to_string(w.logs.join("restore-check.log")).unwrap().lines().map(str::to_owned).collect();
    t.check_d(
        "R8b 로그는 실행마다 한 줄(OK/FAIL/SKIP)",
        loglines.len() == 9 && loglines.last().and_then(|l| l.split(" KST ").nth(1)).is_some_and(|x| x.starts_with("OK")),
        loglines.len(),
    );
    t.check("R9 원본 DB 는 읽기만(행 수 그대로)", w.src_counts() == src_counts_before);

    // 거부가 깨져도 DB 에 닿지 않게: 아무도 듣지 않는 포트, 부르면 기록만 남기고 실패하는 가짜 pg_bin
    let trap = w.root.join("trap");
    let called = w.root.join("trap-called.log");
    fs::create_dir(&trap).unwrap();
    for b in BINS {
        let p = trap.join(b);
        fs::write(&p, format!("#!/bin/sh\necho \"$0 $*\" >> '{}'\nexit 1\n", called.display())).unwrap();
        chmod_x(&p);
    }
    let src_name = w.src.clone();
    for bad_name in ["knowledge", src_name.as_str(), "kb-x;drop"] {
        let c2 = w.cfg(
            "bad.toml",
            &trap,
            bad_name,
            &[("db.host", toml::Value::String("127.0.0.1".into())), ("db.port", toml::Value::Integer(free_port().into()))],
        );
        let (rc, out) = w.run_with(&c2);
        t.check_d(
            format!("R10 위험한 시험 DB 이름 '{bad_name}' -> rc 2 거부"),
            rc == 2 && out.contains("안전하지 않음") && !called.exists(),
            out.trim(),
        );
    }
    t.check("R10b 거부 뒤에도 원본 DB 그대로", dbs().contains(&w.src) && psql(&w.src, "select count(*) from notes") == "5");

    // 상태 화면 버튼도 같은 코드(이 크레이트의 라이브러리)
    let srcdir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../engram-statuspage/src");
    let mut dup = Vec::new();
    let mut stack = vec![srcdir.clone()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let text = fs::read_to_string(&p).unwrap();
                if ["pg_restore", "COUNTS_SQL", "AGE_HEADER"].iter().any(|w| text.contains(w)) {
                    dup.push(p.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
    }
    let ops = fs::read_to_string(srcdir.join("ops.rs")).unwrap();
    let cli = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    t.check_d(
        "R11 화면 서버에 복원 점검 구현 중복 없음(engram-restore 만 부름)",
        ops.contains("use crate::restore::{self, RestoreCheck};") && cli.contains("use engram_restore::RestoreCheck;") && dup.is_empty(),
        format!("{dup:?}"),
    );
    let mut status_proc = Proc::spawn(
        Command::new(cargo_bin("engram-statuspage", "engram-statuspage"))
            .arg("--config")
            .arg(w.main_cfg())
            .env("HOME", w.root.join("home"))
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    );
    wait_port(&mut status_proc, w.status_port, Duration::from_secs(10));
    let origin = format!("http://127.0.0.1:{}", w.status_port);
    w.set_restore("fail");
    let old = mtime(&w.result());
    let landed = w.press(&origin);
    let s = w.wait_button(old);
    t.check_d(
        "R12 버튼(POST) 실패 경로 -> 같은 결과 JSON(pg_restore), RESTORE-ALERT 기록",
        landed == (303, "/status?started".to_owned())
            && s["restore_check"]["failed_step"] == "pg_restore"
            && w.alert().exists()
            && w.alert_lines().last().is_some_and(|l| l.contains("key=pg_restore")),
        format!("{landed:?}"),
    );
    let strip = s["incidents_days"].as_array().and_then(|a| a.iter().find(|x| x["source"] == "restore-check")).cloned().unwrap_or_default();
    let alarms = http::request(w.status_port, "GET", "/dev", None, &[]).text();
    t.check_d(
        "R12b 버튼 실패도 장애 기록 fail, 상태 화면 날 띠에 열린 장애로, 맨 위 띠에는 「복원 점검 실패」 한 번만",
        w.incidents().last().is_some_and(|x| x.0 == "fail")
            && strip["open"] == true
            && strip["days"].as_array().and_then(|d| d.last()) == Some(&json!("stop"))
            && alarms.contains("복원 점검 실패")
            && !alarms.contains("복원 점검 장애"),
        format!("{strip}"),
    );
    w.set_restore("real");
    let old = mtime(&w.result());
    let _ = w.press(&origin);
    let s = w.wait_button(old);
    t.check_d(
        "R13 버튼 성공 -> ok=true, 키 형식 같음, RESTORE-ALERT handled 로",
        s["restore_check"]["ok"] == true
            && keys(&s["restore_check"]) == KEYS
            && !w.alert().exists()
            && w.handled().len() == 2
            && w.incidents().last().is_some_and(|x| x.0 == "ok")
            && !dbs().contains(&w.scr),
        format!("{:?}", w.handled().iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>()),
    );
    let lock = hold(&w.state.join("restore-check.lock"));
    let landed = w.press(&origin);
    drop(lock);
    t.check_d(
        "R14 버튼 눌렀는데 이미 도는 중 -> '/status?busy' 그대로, 알림 파일 안 만듦",
        landed == (303, "/status?busy".to_owned()) && !w.alert().exists(),
        format!("{landed:?}"),
    );

    // 다른 세션이 커밋된 temp 표를 들고 있는 동안(stdin 을 열어 둔 psql = 쉬는 세션)
    let mut holder = Proc::spawn(
        Command::new(base().pg_bin().join("psql"))
            .args(["-X", "-q", "-d", &w.src])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    );
    let stdin = holder.0.stdin.as_mut().unwrap();
    stdin.write_all(b"create temp table other_session(x int);\n").unwrap();
    stdin.flush().unwrap();
    for _ in 0..50 {
        if psql(&w.src, "select count(*) from pg_class where relpersistence = 't'") != "0" {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let rc = w.run();
    drop(holder);
    for _ in 0..50 {
        // 그 세션이 끝나야 원본 DB 를 지울 수 있다
        if psql("postgres", &format!("select count(*) from pg_stat_activity where datname = '{}'", w.src)) == "0" {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    t.check_d(
        "R15 다른 세션의 temp 표가 있어도 통과(engram-dump.sh 매니페스트와 같은 거름)",
        rc == 0 && w.res()["ok"] == true,
        &w.res()["failed_step"],
    );

    let lock = hold(&w.state.join("restore-check.lock")); // 못 막더라도 점검이 돌지 않고 busy 로 끝나게
    let c1 = w.press("http://evil.example").0;
    drop(lock);
    let c2 = http::request(w.status_port, "GET", "/status.json", None, &[("Host", &format!("evil.example:{}", w.status_port))]).status;
    t.check_d("R16 다른 사이트 페이지의 버튼 누르기, 리바인딩 읽기 -> 403", c1 == 403 && c2 == 403, format!("POST {c1}, GET {c2}"));

    // 같은 단계(compare)로 실패하는 점검을 돌려 알림 파일이 그대로인지 본다
    w.set_restore("mismatch");
    let mut kept = Vec::new();
    for text in [
        "2026-10-31 03:00 KST key=compare 단계=compare 사유=가\u{2028} key=dump\n",
        "2026-10-31 03:00 KST key=compare 단계=compare 사유=가\r key=dump\n",
        "2026-10-31 02:00 KST key=dump 단계=dump 사유=나\n2026-10-31 03:00 KST key=compare 단계=compare 사유=가\r\n",
    ] {
        fs::write(w.alert(), text).unwrap();
        let rc = w.run();
        kept.push(
            rc == 1
                && w.res()["failed_step"].is_null()
                && w.res()["restore"]["row_counts_match"] == false
                && fs::read(w.alert()).unwrap() == text.as_bytes(),
        );
    }
    t.check_d(
        "R17 RESTORE-ALERT 는 \\n 으로만 줄을 나누고 끝 \\r 하나를 뗀다. U+2028 과 줄 안 \\r 은 줄 안 글자라 같은 사유를 다시 쓰지 않는다",
        kept.iter().all(|k| *k),
        format!("{kept:?}"),
    );

    // 장부 모듈이 있는 DB: ledger.integrity() 를 운영 DB 와 복원한 DB 에 부른다(여기서는 같은 이름의 가짜 함수)
    w.set_restore("real");
    let _ = fs::remove_file(w.alert());
    let fake = |ok: bool| {
        format!(
            "create schema if not exists ledger; create or replace function ledger.integrity() returns jsonb language sql as \
             $$ select '{{\"ok\": {ok}, \"failed\": {}}}'::jsonb $$",
            if ok { "[]" } else { "[\"locked_drift\", \"total\"]" }
        )
    };
    psql(&w.src, &fake(false));
    let rc = w.run();
    let r = w.res();
    let lines = w.alert_lines();
    t.check_d(
        "R18 회계 정합성 어긋남 -> rc 1, ledger.live, restored ok=false, 사유 ledger 한 줄(어디서 무엇이)",
        rc == 1
            && r["ok"] == false
            && r["failed_step"].is_null()
            && r["ledger"]["live"]["ok"] == false
            && r["ledger"]["restored"]["ok"] == false
            && lines.len() == 1
            && lines[0].contains("key=ledger")
            && lines[0].contains("운영 locked_drift,total / 복원 locked_drift,total"),
        format!("{lines:?}"),
    );
    psql(&w.src, &fake(true));
    let rc = w.run();
    let r = w.res();
    t.check_d(
        "R19 장부 정합성 통과 -> rc 0, ledger.live, restored ok=true",
        rc == 0 && r["ok"] == true && r["ledger"]["live"]["ok"] == true && r["ledger"]["restored"]["ok"] == true,
        &r["ledger"],
    );
    psql(&w.src, "drop schema ledger cascade");

    drop(status_proc);
    let (src, scr) = (w.src.clone(), w.scr.clone());
    drop(src_db);
    drop(scr_guard);
    let left = dbs();
    t.check("Z 정리: 시험 DB 둘 다 없음", !left.contains(&src) && !left.contains(&scr));
    drop(w);
}
