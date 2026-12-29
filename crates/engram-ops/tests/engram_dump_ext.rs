//! `bin/engram-dump.sh` 의 확장 판 맞추기(E0~E8).
//! brew 가 확장 파일만 올리고 DB 판은 그대로인 상태를 시험 DB(`rt_dumpext_*`)에서 만든다. pgvector 처럼 brew 가 자주 올리는
//! 확장의 판에 묶이지 않게, Postgres 에 딸려 오고 옛 판 설치·올리기 스크립트가 있는 hstore·citext 를 옛 판(1.4)으로 깐다.
//! 큰 판·실패는 판 표시(`pg_extension.extversion`)만 바꿔 흉내 낸다.
//! 가짜 HOME·임시 age 키만 쓴다. 실제 backups·state·logs·knowledge DB 는 안 건드린다.

use std::fs;
use std::process::Command;

use engram_testkit::db::{TestDb, admin};
use engram_testkit::{Checks, Tmp};

fn ver(db: &str, ext: &str) -> String {
    admin(db, &format!("select extversion from pg_extension where extname = '{ext}'")).unwrap()
}

fn label(db: &str, ext: &str, v: &str) {
    admin(db, &format!("update pg_extension set extversion = '{v}' where extname = '{ext}'")).unwrap();
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "맥 전용(/opt/homebrew/bin/age-keygen)")]
fn engram_dump_ext() {
    let home = Tmp::new("dump-ext-test");
    let db = TestDb::empty("dumpext");
    let keygen = Command::new("/opt/homebrew/bin/age-keygen").arg("-o").arg(home.join("age-key.txt")).output().unwrap();
    assert!(keygen.status.success());
    let pubkey = String::from_utf8_lossy(&keygen.stderr).split("Public key: ").nth(1).unwrap().to_owned();
    fs::write(home.join("age-public.txt"), pubkey).unwrap();
    let default =
        |ext: &str| admin(&db.name, &format!("select default_version from pg_available_extensions where name = '{ext}'")).unwrap();
    let (hs, ci) = (default("hstore"), default("citext"));
    assert!(hs != "1.4" && ci != "1.4", "옛 판 1.4 에서 올라갈 판이 있어야 한다 hstore={hs} citext={ci}");
    let log_path = home.join("engram/logs/engram-dump.log");
    let inc_path = home.join("engram/state/incidents.tsv");
    let read = |p: &std::path::Path| fs::read_to_string(p).unwrap_or_default();
    // 한 번 돌려 (rc, 이번에 늘어난 로그, 이번에 늘어난 확장 장애 기록 줄)
    let run_with = |no_ext: bool| -> (i32, String, Vec<String>) {
        let (l0, i0) = (read(&log_path).len(), read(&inc_path).lines().count());
        let mut cmd = Command::new("/bin/bash");
        cmd.arg(format!("{}/bin/engram-dump.sh", engram_ops::root()))
            .env_clear()
            .env("HOME", home.path())
            .env("TMPDIR", home.path())
            .env("PATH", "/usr/bin:/bin")
            .env("ENGRAM_DB", &db.name)
            .env("ENGRAM_AGE_PUB", home.join("age-public.txt"));
        if no_ext {
            cmd.env("ENGRAM_DUMP_NO_EXT", "1");
        }
        let o = cmd.output().unwrap();
        let inc: Vec<String> =
            read(&inc_path).lines().skip(i0).filter(|l| l.split('\t').nth(1) == Some("extensions")).map(str::to_owned).collect();
        (o.status.code().unwrap_or(-1), read(&log_path)[l0..].to_owned(), inc)
    };
    let run = || run_with(false);
    let mut t = Checks::new("test_engram_dump_ext");

    let (rc, log, inc) = run();
    t.check_d("E0 판이 맞으면 → rc 0, EXT 줄도 확장 장애 기록도 없음", rc == 0 && !log.contains(" EXT ") && inc.is_empty(), &log);

    admin(&db.name, "create extension hstore version '1.4'").unwrap();
    let (rc, log, inc) = run_with(true);
    t.check_d(
        "E0b 감시가 부른 백업(ENGRAM_DUMP_NO_EXT) → 덤프만, 확장은 그대로",
        rc == 0 && log.contains(" OK dump=") && !log.contains(" EXT ") && inc.is_empty() && ver(&db.name, "hstore") == "1.4",
        &log,
    );
    let (rc, log, inc) = run();
    let up = format!("hstore 1.4→{hs}");
    t.check_d(
        "E1 뒤처진 확장(인덱스 없음) → 덤프 뒤 올림: 기본 판, EXT UPDATE 줄, 장애 기록 ok 줄",
        rc == 0
            && ver(&db.name, "hstore") == hs
            && log.contains(&format!("EXT UPDATE {up}"))
            && inc.len() == 1
            && inc[0].ends_with(&format!("\textensions\tok\t{up} 올림")),
        format!("rc={rc} ver={} {log} {inc:?}", ver(&db.name, "hstore")),
    );
    let dump_at = log.find(" OK dump=").unwrap_or(usize::MAX);
    t.check("E1b 올리기는 덤프가 끝난 뒤(되돌릴 자리가 먼저)", dump_at < log.find("EXT UPDATE").unwrap_or(0));

    // 큰 판(0.9 → 1.x)이고 그 확장의 연산자 클래스를 쓰는 인덱스가 있다
    admin(
        &db.name,
        "drop extension hstore; create extension hstore version '1.4'; create table t (h hstore); create index t_h on t using gin (h)",
    )
    .unwrap();
    label(&db.name, "hstore", "0.9");
    let (rc, log, inc) = run();
    t.check_d(
        "E2 큰 판인데 그 확장 인덱스가 있으면 → 안 올림, EXT HOLD, 장애 기록 fail, 덤프 rc 0",
        rc == 0
            && ver(&db.name, "hstore") == "0.9"
            && log.contains(&format!("EXT HOLD hstore 0.9→{hs}"))
            && inc.len() == 1
            && inc[0].contains(&format!("\textensions\tfail\thstore 0.9→{hs}: 인덱스가 있는 큰 판")),
        format!("rc={rc} {log} {inc:?}"),
    );
    let (rc, _, inc) = run();
    t.check_d("E3 같은 멈춤이 이어지면 → 장애 기록을 다시 안 씀", rc == 0 && inc.is_empty(), format!("{inc:?}"));

    admin(&db.name, "drop index t_h").unwrap();
    // 큰 판 그대로 인덱스만 없어짐(실제 첫 배포 길: vector 0.8.7→1.0.0, 걸린 인덱스 0개). 0.9 는 올라갈 길이 없어 ALTER 가 실패한다
    let (rc, log, inc) = run();
    t.check_d(
        "E4a 큰 판이어도 인덱스가 없으면 → 멈추지 않고 올리기를 시도함",
        rc == 0 && !log.contains("EXT HOLD") && log.contains(&format!("EXT ERROR hstore 0.9→{hs}")) && inc.len() == 1,
        format!("rc={rc} {log} {inc:?}"),
    );
    label(&db.name, "hstore", "1.4");
    let (rc, log, inc) = run();
    t.check_d(
        "E4 인덱스가 없어지면 → 올리고 ok 줄로 장애가 닫힘",
        rc == 0 && ver(&db.name, "hstore") == hs && log.contains("EXT UPDATE") && inc.last().is_some_and(|l| l.contains("\tok\t")),
        format!("rc={rc} {log} {inc:?}"),
    );

    // 올라갈 길이 없는 판 표시라 ALTER 가 실패한다
    admin(&db.name, "drop table t; drop extension hstore; create extension hstore version '1.4'").unwrap();
    label(&db.name, "hstore", "1.0.9");
    let (rc, log, inc) = run();
    let backup_ok = read(&inc_path).lines().rev().find(|l| l.split('\t').nth(1) == Some("backup")).is_none_or(|l| l.contains("\tok\t"));
    t.check_d(
        "E5 ALTER 가 실패하면 → 판 그대로, EXT ERROR(로그에 FAIL 낱말 없음: 정리·배포가 백업 실패로 읽는다), 장애 기록 fail, 덤프 rc 0",
        rc == 0
            && ver(&db.name, "hstore") == "1.0.9"
            && log.contains(&format!("EXT ERROR hstore 1.0.9→{hs}"))
            && !log.contains("FAIL")
            && inc.len() == 1
            && inc[0].contains(&format!("\tfail\thstore 1.0.9→{hs} 올리기 실패"))
            && backup_ok,
        format!("rc={rc} {log} {inc:?}"),
    );

    label(&db.name, "hstore", "1.4");
    let (rc, _, inc) = run();
    t.check_d(
        "E6 원인이 풀리면 다음 시각에 올리고 ok 줄",
        rc == 0 && ver(&db.name, "hstore") == hs && inc.first().is_some_and(|l| l.contains(&format!("\tok\thstore 1.4→{hs} 올림"))),
        format!("{inc:?}"),
    );

    // 한 실행에 둘이 걸리면 한 줄로 모아 한 번만 쓴다
    admin(&db.name, "drop extension hstore; create extension hstore version '1.4'; create extension citext version '1.4'").unwrap();
    label(&db.name, "hstore", "1.0.9");
    label(&db.name, "citext", "1.0.9");
    let (rc, _, inc) = run();
    t.check_d(
        "E7 확장 둘이 실패 → 장애 기록 fail 한 줄에 둘 다",
        rc == 0
            && inc.len() == 1
            && inc[0].contains(&format!("citext 1.0.9→{ci} 올리기 실패"))
            && inc[0].contains(&format!("hstore 1.0.9→{hs} 올리기 실패")),
        format!("{inc:?}"),
    );
    let (_, _, inc) = run();
    t.check_d("E8 같은 둘이 이어지면 → 다시 안 씀(번갈아 닫히지 않음)", inc.is_empty(), format!("{inc:?}"));
}
