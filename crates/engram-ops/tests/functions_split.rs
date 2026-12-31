//! 함수 파일(`engram/functions`). 함수의 원본은 그 파일이고, 마이그레이션은 표와 함수 지우기만 맡는다.
//! 시험 DB `rt_functions_*` 만 쓴다.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{migrate_upto, stdout};
use engram_testkit::db::{TestDb, base};

/// engram-migrate 의 `FUNCTIONS_FROM`. 이 번호부터 마이그레이션에 함수를 만들지 않는다.
const FUNCTIONS_FROM: i64 = 77;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 공백을 하나로 줄이고 따옴표를 뺀 소문자 글. `core."normalize"` 처럼 예약어 이름은 따옴표가 붙는다.
fn flat(s: &str) -> String {
    s.to_lowercase().replace('"', "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `<스키마>.<이름>` → 그 파일의 `create or replace function` 수(겹치기 수).
fn files() -> BTreeMap<String, usize> {
    let mut got = BTreeMap::new();
    for schema in std::fs::read_dir(repo().join("engram/functions")).unwrap().flatten() {
        let s = schema.file_name().to_string_lossy().into_owned();
        for f in std::fs::read_dir(schema.path()).unwrap().flatten() {
            let n = f.file_name().to_string_lossy().into_owned();
            let Some(name) = n.strip_suffix(".sql") else { continue };
            let text = flat(&std::fs::read_to_string(f.path()).unwrap());
            let n_defs = text.matches("create or replace function ").count() + text.matches("create or replace procedure ").count();
            got.insert(format!("{s}.{name}"), n_defs);
        }
    }
    got
}

#[test]
fn new_migrations_do_not_define_functions() {
    let mut bad = Vec::new();
    for e in std::fs::read_dir(repo().join("engram/migrations")).unwrap().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Some(v) = n.get(..3).and_then(|d| d.parse::<i64>().ok()) else { continue };
        if v < FUNCTIONS_FROM {
            continue;
        }
        let text = flat(&std::fs::read_to_string(e.path()).unwrap());
        if ["create function ", "create or replace function ", "create procedure ", "create or replace procedure "]
            .iter()
            .any(|w| text.contains(w))
        {
            bad.push(n);
        }
    }
    assert!(bad.is_empty(), "함수는 engram/functions/<스키마>/<이름>.sql 에 둔다. 마이그레이션에서 만들지 않는다: {bad:?}");
}

#[test]
fn files_name_their_own_function() {
    for (name, n) in files() {
        let (schema, f) = name.split_once('.').unwrap();
        let text = flat(&std::fs::read_to_string(repo().join(format!("engram/functions/{schema}/{f}.sql"))).unwrap());
        assert!(n > 0, "{name}: 파일에 create or replace function 이 없다");
        let own = text.matches(&format!("function {name}(")).count() + text.matches(&format!("procedure {name}(")).count();
        assert_eq!(own, n, "{name}: 파일 안의 함수는 모두 파일 이름의 함수여야 한다");
    }
}

#[test]
fn database_has_exactly_the_file_functions() {
    let db = TestDb::migrated("functions");
    let rows = db.rows(
        "select n.nspname || '.' || p.proname as name, count(*)::int as n \
         from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
         where n.nspname not in ('pg_catalog', 'information_schema') and n.nspname not like 'pg\\_%' \
           and p.prokind in ('f', 'p') \
           and not exists (select 1 from pg_depend d where d.classid = 'pg_proc'::regclass and d.objid = p.oid and d.deptype = 'e') \
         group by 1 order by 1",
    );
    let in_db: BTreeMap<String, usize> =
        rows.as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap().to_owned(), r["n"].as_u64().unwrap() as usize)).collect();
    let in_files = files();
    let only_db: Vec<_> = in_db.keys().filter(|k| !in_files.contains_key(*k)).collect();
    let only_files: Vec<_> = in_files.keys().filter(|k| !in_db.contains_key(*k)).collect();
    assert!(only_db.is_empty() && only_files.is_empty(), "DB 에만: {only_db:?}, 파일에만: {only_files:?}");
    let differ: Vec<_> = in_files.iter().filter(|(k, n)| in_db[*k] != **n).collect();
    assert!(differ.is_empty(), "겹치기 수가 다름(옛 겹치기를 drop 하지 않음?): {differ:?}");
    let n_ledger = db.scalar("select count(*) from public.function_sources").unwrap();
    assert_eq!(n_ledger, in_files.len().to_string());

    // 되돌리기용: 함수만 다시 깔면 원장도 그대로다
    let o = Command::new(env!("CARGO_BIN_EXE_engram-migrate"))
        .args(["--config", &base().path.to_string_lossy(), "--db", &db.name, "--functions-only"])
        .output()
        .unwrap();
    assert!(o.status.success() && stdout(&o).contains("다시 깖"), "{}", stdout(&o));
    assert_eq!(db.scalar("select count(*) from public.function_sources").unwrap(), n_ledger);
    // 함수 파일이 거는 트리거는 다시 깔아도 하나다(share/auto_sync.sql)
    assert_eq!(
        db.scalar("select count(*) from pg_trigger where tgname = 'auto_sync' and tgrelid = 'core.item_events'::regclass").unwrap(),
        "1"
    );
}

#[test]
fn upto_an_older_version_leaves_functions_alone() {
    let db = TestDb::empty("functions_upto");
    let o = migrate_upto(&db, Some(40));
    assert!(o.status.success(), "{}", stdout(&o));
    assert!(!stdout(&o).contains("다시 깖"), "{}", stdout(&o));
    assert_eq!(db.scalar("select to_regclass('public.function_sources') is null").unwrap(), "t");
}

/// 원장에 있는데 파일이 없고 DB 에 남은 함수가 있으면 다시 깔기가 멈춘다(지운 파일의 함수가 몰래 남지 않게).
/// `--keep-missing` 이면 남긴 채 깔고 원장 줄도 남긴다. 마이그레이션처럼 `drop function` 으로 지우면 원장 줄이 빠진다.
#[test]
fn missing_file_with_a_live_function_halts() {
    let db = TestDb::migrated("functions_missing");
    let n_files = files().len().to_string();
    db.run(
        "create function core.zz_gone() returns int language sql as $$ select 1 $$; \
            insert into public.function_sources (path, sha256) values ('core/zz_gone.sql', 'x');",
    )
    .unwrap();
    let migrate = |extra: &[&str]| {
        let mut args = vec!["--config".to_owned(), base().path.to_string_lossy().into_owned(), "--db".to_owned(), db.name.clone()];
        args.extend(extra.iter().map(|s| (*s).to_owned()));
        Command::new(env!("CARGO_BIN_EXE_engram-migrate")).args(&args).output().unwrap()
    };
    let ledger = || db.scalar("select count(*) from public.function_sources").unwrap();
    let alive = || db.scalar("select to_regprocedure('core.zz_gone()') is not null").unwrap();
    let total = (files().len() + 1).to_string();

    for extra in [&["--functions-only"][..], &[]] {
        let o = migrate(extra);
        assert_eq!(o.status.code(), Some(1), "{extra:?} {}", stdout(&o));
        assert!(
            stdout(&o).contains("멈춤") && stdout(&o).contains("core/zz_gone.sql") && !stdout(&o).contains("다시 깖"),
            "{}",
            stdout(&o)
        );
        assert_eq!((ledger(), alive()), (total.clone(), "t".to_owned()), "멈추면 원장도 함수도 그대로");
    }

    let o = migrate(&["--functions-only", "--keep-missing"]);
    assert!(o.status.success() && stdout(&o).contains("다시 깖") && stdout(&o).contains("core/zz_gone.sql"), "{}", stdout(&o));
    assert_eq!((ledger(), alive()), (total, "t".to_owned()), "남긴 함수의 원장 줄도 남는다");

    db.run("drop function core.zz_gone();").unwrap();
    let o = migrate(&["--functions-only"]);
    assert!(o.status.success() && stdout(&o).contains("다시 깖"), "{}", stdout(&o));
    assert_eq!(ledger(), n_files, "지운 함수의 원장 줄은 빠진다");
}
