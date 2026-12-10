//! `bin/engram-dump.sh` 의 확장 판 맞추기(E1~E6).
//! brew 가 확장 파일만 올리고 DB 판은 그대로인 상태를 시험 DB(`rt_dumpext_*`)에서 흉내 낸다:
//! vector 1.0.0 에서 1.0.0 이 더한 함수를 빼고 판 표시를 0.8.7 로 되돌린다(0.8.7 설치 스크립트가 없어 직접 깔 수 없다).
//! 가짜 HOME·임시 age 키만 쓴다. 실제 backups·state·logs·knowledge DB 는 안 건드린다.

use std::fs;
use std::process::Command;

use engram_testkit::db::{TestDb, admin};
use engram_testkit::{Checks, Tmp};

/// brew 가 pgvector 를 1.0.0 으로 올린 뒤의 실DB 모양. `with_func` 이면 1.0.0 함수를 남겨 올리기가 실패하게 한다.
fn lag(db: &str, with_func: bool) {
    let drop =
        if with_func { "" } else { "alter extension vector drop function vector_dims(sparsevec); drop function vector_dims(sparsevec);" };
    admin(db, &format!("{drop} update pg_extension set extversion = '0.8.7' where extname = 'vector'")).unwrap();
}

fn ver(db: &str) -> String {
    admin(db, "select extversion from pg_extension where extname = 'vector'").unwrap()
}

#[test]
fn engram_dump_ext() {
    let home = Tmp::new("dump-ext-test");
    let db = TestDb::empty("dumpext");
    let keygen = Command::new("/opt/homebrew/bin/age-keygen").arg("-o").arg(home.join("age-key.txt")).output().unwrap();
    assert!(keygen.status.success());
    let pubkey = String::from_utf8_lossy(&keygen.stderr).split("Public key: ").nth(1).unwrap().to_owned();
    fs::write(home.join("age-public.txt"), pubkey).unwrap();
    let default = admin(&db.name, "select default_version from pg_available_extensions where name = 'vector'").unwrap();
    assert_eq!(default, "1.0.0", "이 시험은 설치된 pgvector 1.0.0 을 기준으로 짰다");
    let log_path = home.join("engram/logs/engram-dump.log");
    let inc_path = home.join("engram/state/incidents.tsv");
    let read = |p: &std::path::Path| fs::read_to_string(p).unwrap_or_default();
    // 한 번 돌려 (rc, 이번에 늘어난 로그, 이번에 늘어난 확장 장애 기록 줄)
    let run = || -> (i32, String, Vec<String>) {
        let (l0, i0) = (read(&log_path).len(), read(&inc_path).lines().count());
        let o = Command::new("/bin/bash")
            .arg(format!("{}/bin/engram-dump.sh", engram_ops::root()))
            .env_clear()
            .env("HOME", home.path())
            .env("TMPDIR", home.path())
            .env("PATH", "/usr/bin:/bin")
            .env("ENGRAM_DB", &db.name)
            .env("ENGRAM_AGE_PUB", home.join("age-public.txt"))
            .output()
            .unwrap();
        let inc: Vec<String> =
            read(&inc_path).lines().skip(i0).filter(|l| l.split('\t').nth(1) == Some("extensions")).map(str::to_owned).collect();
        (o.status.code().unwrap_or(-1), read(&log_path)[l0..].to_owned(), inc)
    };
    let mut t = Checks::new("test_engram_dump_ext");

    let (rc, log, inc) = run();
    t.check_d("E0 판이 맞으면 → rc 0, EXT 줄도 확장 장애 기록도 없음", rc == 0 && !log.contains(" EXT ") && inc.is_empty(), &log);

    lag(&db.name, false);
    let (rc, log, inc) = run();
    t.check_d(
        "E1 뒤처진 확장(인덱스 없음, 큰 판) → 덤프 뒤 올림: 판 1.0.0, EXT UPDATE 줄, 장애 기록 ok 줄",
        rc == 0
            && ver(&db.name) == "1.0.0"
            && log.contains("EXT UPDATE vector 0.8.7→1.0.0")
            && inc.len() == 1
            && inc[0].ends_with("\textensions\tok\tvector 0.8.7→1.0.0 올림"),
        format!("rc={rc} ver={} {log} {inc:?}", ver(&db.name)),
    );
    let dump_at = log.find(" OK dump=").unwrap_or(usize::MAX);
    t.check("E1b 올리기는 덤프가 끝난 뒤(되돌릴 자리가 먼저)", dump_at < log.find("EXT UPDATE").unwrap_or(0));

    lag(&db.name, false);
    admin(&db.name, "create table t (v vector(3)); create index t_v on t using hnsw (v vector_l2_ops)").unwrap();
    let (rc, log, inc) = run();
    t.check_d(
        "E2 큰 판인데 그 확장 인덱스(hnsw)가 있으면 → 안 올림, EXT HOLD, 장애 기록 fail, 덤프 rc 0",
        rc == 0
            && ver(&db.name) == "0.8.7"
            && log.contains("EXT HOLD vector 0.8.7→1.0.0")
            && inc.len() == 1
            && inc[0].contains("\textensions\tfail\tvector 0.8.7→1.0.0: 인덱스가 있는 큰 판"),
        format!("rc={rc} {log} {inc:?}"),
    );
    let (rc, _, inc) = run();
    t.check_d("E3 같은 멈춤이 이어지면 → 장애 기록을 다시 안 씀", rc == 0 && inc.is_empty(), format!("{inc:?}"));

    admin(&db.name, "drop index t_v").unwrap();
    let (rc, log, inc) = run();
    t.check_d(
        "E4 인덱스가 없어지면 → 올리고 ok 줄로 장애가 닫힘",
        rc == 0 && ver(&db.name) == "1.0.0" && log.contains("EXT UPDATE") && inc.last().is_some_and(|l| l.contains("\tok\t")),
        format!("rc={rc} {log} {inc:?}"),
    );

    lag(&db.name, true);
    let (rc, log, inc) = run();
    let backup_ok = read(&inc_path).lines().rev().find(|l| l.split('\t').nth(1) == Some("backup")).is_none_or(|l| l.contains("\tok\t"));
    t.check_d(
        "E5 ALTER 가 실패하면 → 판 그대로, EXT FAIL, 장애 기록 fail, 덤프는 rc 0 이고 백업 실패로 안 적힘",
        rc == 0
            && ver(&db.name) == "0.8.7"
            && log.contains("EXT FAIL vector 0.8.7→1.0.0")
            && !log.contains("FAIL rc=")
            && inc.len() == 1
            && inc[0].contains("\tfail\tvector 0.8.7→1.0.0 올리기 실패")
            && backup_ok,
        format!("rc={rc} {log} {inc:?}"),
    );

    admin(&db.name, "alter extension vector drop function vector_dims(sparsevec); drop function vector_dims(sparsevec)").unwrap();
    let (rc, _, inc) = run();
    t.check_d(
        "E6 원인이 풀리면 다음 시각에 올리고 ok 줄",
        rc == 0 && ver(&db.name) == "1.0.0" && inc.first().is_some_and(|l| l.contains("\tok\tvector 0.8.7→1.0.0 올림")),
        format!("{inc:?}"),
    );
}
