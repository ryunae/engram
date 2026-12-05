//! 시험 DB `rt_modmig_*`, `rt_modrc_*` 만 만들고 끝나면 지운다.
//! 복원 점검 쪽은 `engram-restore-check` 실행 파일을
//! 임시 state·backups·tmp·logs 와 시험 DB 이름으로 돌려 결과 JSON 과 RESTORE-ALERT 를 본다.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;

use engram_testkit::db::{TestDb, base};
use engram_testkit::proc::cargo_bin;
use engram_testkit::{Checks, Tmp, Value, json, last_line, unique};
use sha2::{Digest, Sha256};

const LEDGER: &str =
    "select coalesce(jsonb_agg(jsonb_build_array(module, version, name) order by module, version), '[]') from public.module_migrations";
const CORE: &str = "select jsonb_agg(jsonb_build_array(version, name, sha256) order by version) from public.schema_migrations";

fn migrate(db: &TestDb, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_engram-migrate"))
        .args(["--config", &base().path.to_string_lossy(), "--db", &db.name])
        .args(args)
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned())
}

fn s(db: &TestDb, sql: &str) -> String {
    db.scalar(sql).unwrap()
}

fn test_module_applies_and_skips(t: &mut Checks, db: &TestDb, mods: &Path) {
    let md = mods.to_string_lossy();
    let (rc, out) = migrate(db, &["--module", "kktest", "--module-dir", &md]);
    let rows = s(db, LEDGER);
    t.check_d(
        "test_module_applies_and_skips: 001·002 적용, 원장 2행, 표가 생김",
        rc == 0
            && last_line(&out) == "끝: 새로 적용 2개, 현재 버전 2"
            && rows == r#"[["kktest", 1, "a"], ["kktest", 2, "b"]]"#
            && s(db, "select count(*) from kk_two") == "0",
        format!("{rc} {out:?} {rows}"),
    );
    let (rc, out) = migrate(db, &["--module", "kktest", "--module-dir", &md]);
    t.check_d(
        "test_module_applies_and_skips: 다시 돌리면 새로 적용 0개, 원장 그대로",
        rc == 0 && out == "건너뜀 001_a.sql\n건너뜀 002_b.sql\n끝: 새로 적용 0개, 현재 버전 2\n" && s(db, LEDGER) == rows,
        format!("{out:?}"),
    );
    let other = mods.parent().unwrap().join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("001_x.sql"), "create table kk_other (x int);\n").unwrap();
    let (rc, out) = migrate(db, &["--module", "kkother", "--module-dir", &other.to_string_lossy()]);
    t.check_d(
        "test_module_applies_and_skips: 다른 모듈은 자기 버전을 따로 센다",
        rc == 0
            && last_line(&out) == "끝: 새로 적용 1개, 현재 버전 1"
            && s(db, LEDGER) == r#"[["kkother", 1, "x"], ["kktest", 1, "a"], ["kktest", 2, "b"]]"#,
        format!("{out:?}"),
    );
}

fn test_failed_migration_names_the_file(t: &mut Checks, db: &TestDb, mods: &Path) {
    let bad = mods.parent().unwrap().join("bad");
    fs::create_dir(&bad).unwrap();
    fs::write(bad.join("001_y.sql"), "create table kk_bad (item_id bigint references core.items (id));\ninsert into kk_bad values (-1);\n")
        .unwrap();
    let (rc, out) = migrate(db, &["--module", "kkbad", "--module-dir", &bad.to_string_lossy()]);
    t.check_d(
        "test_failed_migration_names_the_file: 외래키로 실패한 마이그레이션도 파일 이름을 대고 멈춘다",
        rc == 1 && out.contains("실패 001_y.sql"),
        format!("{rc} {out:?}"),
    );
}

fn test_module_sha_mismatch_stops(t: &mut Checks, db: &TestDb, mods: &Path) {
    let md = mods.to_string_lossy();
    let before = s(db, LEDGER);
    fs::write(mods.join("002_b.sql"), "create table kk_two (x int, y int);\n").unwrap();
    fs::write(mods.join("003_c.sql"), "create table kk_three (x int);\n").unwrap();
    let (rc, out) = migrate(db, &["--module", "kktest", "--module-dir", &md]);
    t.check_d(
        "test_module_sha_mismatch_stops: 종료 2, 멈춤 문구, 원장 그대로, 뒤 파일 안 돎",
        rc == 2
            && out.contains("멈춤: 002_b.sql 가 적용 뒤 바뀜(sha 불일치)")
            && s(db, LEDGER) == before
            && s(db, "select to_regclass('public.kk_three') is null") == "t",
        format!("{rc} {out:?}"),
    );
    fs::write(mods.join("002_b.sql"), "create table kk_two (x int);\n").unwrap();
    fs::write(mods.join("003_c.sql"), "create table kk_three (x int);\nselect 1/0;\n").unwrap();
    let (rc, out) = migrate(db, &["--module", "kktest", "--module-dir", &md]);
    t.check_d(
        "test_module_sha_mismatch_stops: 실패한 파일은 통째로 되돌아가고 원장에 안 남음",
        rc == 1
            && out.contains("실패 003_c.sql")
            && s(db, LEDGER) == before
            && s(db, "select to_regclass('public.kk_three') is null") == "t",
        format!("{rc} {out:?}"),
    );
    fs::remove_file(mods.join("003_c.sql")).unwrap();
    let bad: Vec<i32> = ["../x", "Bad", ""].iter().map(|n| migrate(db, &["--module", n, "--module-dir", &md]).0).collect();
    let missing = migrate(db, &["--module", "kk_none"]);
    t.check_d(
        "test_module_sha_mismatch_stops: 이상한 모듈 이름·없는 폴더는 종료 2, 원장 그대로",
        bad == [2, 2, 2] && missing.0 == 2 && s(db, LEDGER) == before,
        format!("{bad:?} {missing:?}"),
    );
}

fn test_core_ledger_untouched(t: &mut Checks, db: &TestDb, core_before: &str, core_out_before: &str) {
    let (rc, out) = migrate(db, &[]);
    t.check_d(
        "test_core_ledger_untouched: 모듈을 적용해도 코어 원장 그대로, --module 없는 실행 출력은 바이트까지 같다",
        rc == 0 && s(db, CORE) == core_before && out == core_out_before,
        format!("{rc} {}", last_line(&out)),
    );
}

/// `engram-restore-check --config <cfg>` 를 돌리고 결과 JSON 을 읽는다.
fn restore_check(cfg: &Path, work: &Path) -> Value {
    let o = Command::new(cargo_bin("engram-statuspage", "engram-restore-check"))
        .arg("--config")
        .arg(cfg)
        .env("HOME", work.join("home"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    println!("  $ engram-restore-check → rc={} | {}", o.status.code().unwrap_or(-1), last_line(&said));
    serde_json::from_str(&fs::read_to_string(work.join("state/last-restore-check.json")).unwrap()).unwrap()
}

fn databases() -> Vec<String> {
    engram_testkit::db::admin("postgres", "select datname from pg_database").unwrap().lines().map(str::to_owned).collect()
}

/// 가짜 pg_restore: 진짜로 복원한 뒤 시험 DB 에 SQL 하나를 더 돌린다. 없으면 진짜로 되돌린다.
fn set_restore(fake: &Path, after: Option<(&str, &str)>) {
    let p = fake.join("pg_restore");
    fs::remove_file(&p).unwrap();
    let pg = base().pg_bin();
    match after {
        None => symlink(pg.join("pg_restore"), &p).unwrap(),
        Some((scr, sql)) => {
            fs::write(
                &p,
                format!("#!/bin/sh\n{0}/pg_restore \"$@\" || exit $?\n{0}/psql -X -q -d {scr} -c \"{sql}\" >/dev/null\n", pg.display()),
            )
            .unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

fn test_restorecheck_compares_module_ledger(t: &mut Checks, work: &Path) {
    let fake = work.join("bin");
    fs::create_dir(&fake).unwrap();
    for b in ["psql", "pg_dump", "createdb", "dropdb", "pg_restore"] {
        symlink(base().pg_bin().join(b), fake.join(b)).unwrap();
    }
    fs::create_dir_all(work.join("home")).unwrap();
    let src = TestDb::empty("modrc_src");
    // 확장 없는 원본 DB
    src.admin("drop extension vector; drop extension pgroonga");
    let scr = format!("rt_modrc_scr_{}", unique());
    let _scr_guard = TestDb { name: scr.clone() }; // 점검이 남긴 시험 DB 가 있으면 끝에 지운다
    let paths = |k: &str| toml::Value::String(work.join(k).to_string_lossy().into_owned());
    let mut p = toml::Table::new();
    for (k, d) in [("state_dir", "state"), ("backup_dir", "backups"), ("tmp_dir", "tmp"), ("log_dir", "logs")] {
        p.insert(k.into(), paths(d));
    }
    let mut rc_cfg = toml::Table::new();
    rc_cfg.insert("scratch_db".into(), toml::Value::String(scr.clone()));
    let cfg = base().write(
        &work.join("rc.toml"),
        &[
            ("db.name", toml::Value::String(src.name.clone())),
            ("db.pg_bin", toml::Value::String(fake.to_string_lossy().into_owned())),
            ("restore_check", toml::Value::Table(rc_cfg)),
            ("paths", toml::Value::Table(p)),
        ],
    );
    src.admin(
        "create table public.schema_migrations (version int); insert into public.schema_migrations values (1), (2);\
         create table public.module_migrations (module text, version int, name text, sha256 text, primary key (module, version));\
         insert into public.module_migrations values ('kktest', 1, 'a', 'x'), ('kktest', 2, 'b', 'y'), ('kkother', 1, 'x', 'z');",
    );
    // 실행 파일이 age_file ok 판정을 내리게 진짜 같은 .age 와 매니페스트를 둔다
    let (backups, state) = (work.join("backups"), work.join("state"));
    fs::create_dir_all(&backups).unwrap();
    fs::create_dir_all(&state).unwrap();
    let mut data = b"age-encryption.org/v1\n".to_vec();
    data.extend_from_slice(&[7; 64]);
    let name = format!("{}-20261026-2207.dump.age", src.name);
    fs::write(backups.join(&name), &data).unwrap();
    let sha: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    fs::write(
        state.join(format!("last-dump-{}.json", src.name)),
        json!({"dump_file": name, "dump_age_bytes": data.len(), "dump_age_sha256": sha}).to_string(),
    )
    .unwrap();

    let same = restore_check(&cfg, work)["restore"].clone();
    set_restore(&fake, Some((&scr, "delete from public.module_migrations where module = 'kktest' and version = 2")));
    let differ = restore_check(&cfg, work)["restore"].clone();
    // 행 수는 같고 한 모듈의 버전만 다른 경우
    set_restore(&fake, Some((&scr, "update public.module_migrations set version = 3 where module = 'kktest' and version = 2")));
    // 앞 실행의 compare 줄이 남아 있으면 같은 단계라 새 사유를 쓰지 않는다
    let _ = fs::remove_file(state.join("RESTORE-ALERT"));
    let only_ver = restore_check(&cfg, work);
    let alert = fs::read_to_string(state.join("RESTORE-ALERT")).unwrap_or_default();
    let why = alert.lines().last().unwrap_or("").split(" 사유=").nth(1).unwrap_or("").to_owned();
    t.check_d(
        "test_restorecheck_compares_module_ledger: 모듈 원장이 같으면 일치, 한 모듈의 버전이 다르면 이동 버전 불일치로 보고",
        same["schema_migration_match"] == true
            && same["row_counts_match"] == true
            && differ["schema_migration_match"] == false
            && differ["row_counts_match"] == false
            && only_ver["restore"]["row_counts_match"] == true
            && only_ver["age_file"]["ok"] == true
            && alert.lines().last().is_some_and(|l| l.contains(" key=compare 단계=compare "))
            && why == "이동 버전 불일치"
            && !databases().contains(&scr),
        format!("{same} {differ} {why}"),
    );
    set_restore(&fake, None);
    src.admin("drop table public.module_migrations");
    let res = restore_check(&cfg, work);
    t.check_d(
        "test_restorecheck_compares_module_ledger: 모듈 원장이 없는 DB 도 점검이 돌고 일치로 본다",
        res["failed_step"].is_null() && res["restore"]["schema_migration_match"] == true,
        &res["restore"],
    );
}

#[test]
fn module_migrate() {
    let mut t = Checks::new("test_module_migrate");
    let work = Tmp::new("kk-mig");
    let mods = work.join("mods");
    fs::create_dir(&mods).unwrap();
    fs::write(mods.join("001_a.sql"), "create table kk_one (x int);\n").unwrap();
    fs::write(mods.join("002_b.sql"), "create table kk_two (x int);\n").unwrap();
    fs::write(mods.join("README.txt"), "이름 규칙에 안 맞는 파일은 건너뛴다\n").unwrap();
    let db = TestDb::migrated("modmig");
    let core_before = s(&db, CORE);
    let core_out_before = migrate(&db, &[]).1;
    test_module_applies_and_skips(&mut t, &db, &mods);
    test_failed_migration_names_the_file(&mut t, &db, &mods);
    test_module_sha_mismatch_stops(&mut t, &db, &mods);
    test_core_ledger_untouched(&mut t, &db, &core_before, &core_out_before);
    test_restorecheck_compares_module_ledger(&mut t, work.path());
}
