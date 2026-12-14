//! M1~M7(마이그레이션). 시험 DB `rt_migrate_*` 만 쓴다.
//! S·F·X(볼트 스캔, 미러 검색, engram-exception)는 8단계에서 지우므로 옮기지 않는다. K·C 는 API 묶음이 옮겼다.

use std::process::{Command, Output};

use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, json, last_line};

/// `migration_files()` 의 수. 이름 규칙 `^\d{3}_[a-z0-9_]+\.sql$`.
fn n_migrations() -> usize {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../engram/migrations");
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            let b = n.as_bytes();
            let stem = n.get(4..n.len().saturating_sub(4)).unwrap_or("");
            b.len() > 8
                && b[..3].iter().all(u8::is_ascii_digit)
                && b[3] == b'_'
                && n.ends_with(".sql")
                && !stem.is_empty()
                && stem.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        })
        .count()
}

fn mig(db: &TestDb) -> (i32, String) {
    let o: Output = Command::new(env!("CARGO_BIN_EXE_engram-migrate"))
        .args(["--config", &base().path.to_string_lossy(), "--db", &db.name])
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned())
}

#[test]
fn run_tests_migrate() {
    let mut t = Checks::new("run_tests M");
    let db = TestDb::empty("migrate");

    let (rc1, out1) = mig(&db);
    let n_mig = n_migrations();
    t.check_d(
        format!("M1 새 DB 에 이동 {n_mig}개 적용"),
        rc1 == 0 && out1.lines().filter(|l| l.starts_with("적용 ")).count() == n_mig,
        last_line(&out1),
    );
    let (rc2, out2) = mig(&db);
    t.check("M2 다시 돌리면 0개(멱등)", rc2 == 0 && out2.contains("새로 적용 0개"));
    let real_sha = db.scalar("select sha256 from public.schema_migrations where version = 4").unwrap();
    db.run("update public.schema_migrations set sha256 = 'x' where version = 4;").unwrap();
    let (rc3, out3) = mig(&db);
    db.run(&format!("update public.schema_migrations set sha256 = '{real_sha}' where version = 4;")).unwrap();
    t.check("M3 적용된 파일이 바뀌면 멈춤", rc3 == 2 && out3.contains("sha 불일치"));
    // 원장에서 4번을 빼면 004 파일이 「이미 적용한 번호보다 낮은 새 파일」로 보인다
    db.run("delete from public.schema_migrations where version = 4;").unwrap();
    let (rc3b, out3b) = mig(&db);
    let left = db.scalar("select count(*) from public.schema_migrations where version = 4").unwrap();
    db.run(&format!("insert into public.schema_migrations (version, name, sha256) select 4, name, '{real_sha}' from public.schema_migrations where version = 5;")).unwrap();
    t.check_d(
        "M3b 적용한 번호보다 낮은 새 파일이 있으면 아무것도 넣지 않고 멈춤",
        rc3b == 2 && out3b.contains("번호가 낮은") && left == "0",
        &out3b,
    );
    let meta = db.rows("select primary_host, epoch, read_only from kb.meta")[0].clone();
    t.check_d(
        "M4 meta 행 = (설정 호스트, 설정 epoch, 쓰기 가능)",
        meta == json!({"primary_host": base().primary_host(), "epoch": base().epoch(), "read_only": false}),
        &meta,
    );
    let vec = db
        .scalar("select count(*) from information_schema.columns where udt_name = 'vector' and table_schema in ('ops','search')")
        .unwrap();
    t.check("M5 vector 열 자리 2개(search.embeddings, search.note_embeddings)", vec == "2");
    let pk = db
        .scalar(
            "select coalesce(string_agg(a.attname, ',' order by k.ord), '') \
             from pg_index i \
             join pg_class c on c.oid = i.indrelid \
             join pg_namespace n on n.oid = c.relnamespace \
             join lateral unnest(i.indkey) with ordinality as k(attnum, ord) on true \
             join pg_attribute a on a.attrelid = c.oid and a.attnum = k.attnum \
             where n.nspname = 'search' and c.relname = 'embeddings' and i.indisprimary",
        )
        .unwrap();
    let n_emb = db.scalar("select count(*) from search.embeddings").unwrap();
    t.check_d(
        "M6 embeddings 키는 원문 id, 조각 번호, 모델이고 행은 0",
        pk == "document_id,chunk_no,model" && n_emb == "0",
        format!("{pk} {n_emb}"),
    );
    let dim = db
        .scalar(
            "select format_type(a.atttypid, a.atttypmod) \
             from pg_attribute a \
             join pg_class c on c.oid = a.attrelid \
             join pg_namespace n on n.oid = c.relnamespace \
             where n.nspname = 'search' and c.relname = 'embeddings' and a.attname = 'embedding'",
        )
        .unwrap();
    t.check_d("M7 embeddings 벡터는 1024차원", dim == "vector(1024)", &dim);
}
