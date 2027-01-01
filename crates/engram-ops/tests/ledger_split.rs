//! 장부를 코어에서 떼어 낼 준비(마이그레이션 129). 시험 DB `rt_ledgersplit_*` 만 쓴다.
//!
//! D: 장부 함수가 코어를 부르는 곳은 정해 둔 문 함수뿐이고, 장부 표의 외래 키는 장부 밖을 가리키지 않는다.
//! F: 외래 키를 빼도 영수증 파일은 지워지지 않는다(정리, 핀 빼기, 직접 지우기, 붙이기와 떼기가 겹칠 때).
//! U: 128 까지만 올린 DB 에 있던 영수증이 129 를 올린 뒤에도 그대로 지켜진다.

mod common;

use std::path::Path;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;

/// 코어를 불러도 되는 장부 함수. 장부를 떼어 낼 때 바꿀 곳의 전부다.
const DOORS: [&str; 11] = [
    "assert_gated",
    "file_info",
    "file_pin",
    "file_pinned",
    "file_unpin",
    "gate",
    "item_exists",
    "item_is_project",
    "item_title",
    "pin_guard",
    "project_pickable",
];

#[test]
fn only_door_functions_reach_core() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engram/functions/ledger");
    let mut bad = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().trim_end_matches(".sql").to_owned();
        if DOORS.contains(&name.as_str()) {
            continue;
        }
        for line in std::fs::read_to_string(e.path()).unwrap().lines() {
            let code = line.split("--").next().unwrap_or_default().to_lowercase();
            if ["core.", "kb.", "auth.", "search.", "share.", "public."].iter().any(|s| code.contains(s)) {
                bad.push(format!("{name}: {}", line.trim()));
            }
        }
    }
    assert!(bad.is_empty(), "장부 함수는 코어를 문 함수로만 부른다: {bad:#?}");
}

#[test]
fn no_foreign_key_leaves_ledger() {
    let db = TestDb::migrated("ledgersplit_fk");
    let out = db
        .scalar(
            "select coalesce(string_agg(c.conname, ', ' order by c.conname), '') from pg_constraint c \
             join pg_class f on f.oid = c.confrelid \
             where c.contype = 'f' and c.connamespace = 'ledger'::regnamespace and f.relnamespace <> 'ledger'::regnamespace",
        )
        .unwrap();
    assert_eq!(out, "");
}

fn gate(c: &Core) -> String {
    format!("select ledger.gate({}, {});", lit_str(&c.host), c.epoch)
}

fn file(c: &Core, n: u8) -> i64 {
    let v = c.call(&format!(
        "select core.file_add({}, {}, 'user', 'r{n}.pdf', 'application/pdf', '255044462d{n:02x}')",
        lit_str(&c.host),
        c.epoch
    ));
    id(&v)
}

fn txn(c: &Core) -> i64 {
    let v = c.scalar(&format!(
        "{} insert into ledger.txns (book_id, date, actor) values (ledger.book_id(), '2026-11-01', 'test') returning id",
        gate(c)
    ));
    v.lines().last().unwrap().parse().unwrap()
}

fn receipt(c: &Core, name: &str, txn: i64, file: i64) -> String {
    format!("select ledger.receipt_{name}({}, {}, 'user', {txn}, {file})", lit_str(&c.host), c.epoch)
}

/// 안 쓰는 표식을 30일 전으로 돌리고 치운다. 남은 파일 번호.
fn sweep_old(c: &Core) -> Vec<i64> {
    let sweep = format!("select core.file_sweep({}, {}, true)", lit_str(&c.host), c.epoch);
    c.call(&sweep);
    c.run("update core.files set unused_since = now() - interval '30 days' where unused_since is not null").unwrap();
    c.call(&sweep);
    ids(&c.rows("select id from core.files order by id"))
}

fn integrity(c: &Core) -> String {
    c.scalar("select ledger.integrity() ->> 'failed'")
}

#[test]
fn receipt_files_stay_without_foreign_key() {
    let db = TestDb::migrated("ledgersplit_files");
    let c = Core::new(&db);
    let (f, loose) = (file(&c, 1), file(&c, 2));
    let (a, b) = (txn(&c), txn(&c));
    let got = c.call(&receipt(&c, "add", a, f));
    assert_eq!(got["receipts"][0]["file_id"], f);
    assert_eq!(got["receipts"][0]["name"], "r1.pdf");
    c.call(&receipt(&c, "add", b, f));

    assert_eq!(sweep_old(&c), [f], "꽂히지 않은 파일({loose})만 지운다");

    let unpin = format!("select core.file_unpin({}, {}, {f}, 'ledger')", lit_str(&c.host), c.epoch);
    assert_eq!(reject(c.run(&unpin)).as_deref(), Some("file_in_use"));
    assert!(c.run(&format!("{} delete from core.file_pins where file_id = {f}", gate(&c))).is_err());
    assert!(c.run(&format!("{} update core.file_pins set owner = 'other' where file_id = {f}", gate(&c))).is_err());
    assert!(c.run(&format!("{} delete from core.files where id = {f}", gate(&c))).is_err());

    c.call(&receipt(&c, "drop", a, f));
    assert_eq!(sweep_old(&c), [f], "다른 거래가 아직 쓴다");
    assert_eq!(integrity(&c), "[]");
    c.call(&receipt(&c, "drop", b, f));
    assert_eq!(sweep_old(&c), Vec::<i64>::new(), "마지막 영수증을 떼면 보통 파일처럼 치운다");
}

#[test]
fn drop_waits_for_an_uncommitted_add() {
    let db = TestDb::migrated("ledgersplit_race");
    let c = Core::new(&db);
    let f = file(&c, 3);
    let (a, b) = (txn(&c), txn(&c));
    c.call(&receipt(&c, "add", a, f));

    let slow = format!("begin; {}; select pg_sleep(3); commit", receipt(&c, "add", b, f));
    std::thread::scope(|s| {
        let adding = s.spawn(|| c.run(&slow));
        // 붙이는 쪽이 잠금을 쥐고 잠든 뒤에 뗀다
        for _ in 0..100 {
            if db.scalar("select count(*) from pg_locks where locktype = 'advisory' and objsubid = 2").unwrap() != "0" {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        c.call(&receipt(&c, "drop", a, f));
        adding.join().unwrap().unwrap();
    });
    assert_eq!(c.scalar(&format!("select count(*) from core.file_pins where file_id = {f}")), "1");
    assert_eq!(integrity(&c), "[]");
    assert_eq!(sweep_old(&c), [f]);
}

#[test]
fn receipts_from_before_129_stay_protected() {
    let db = TestDb::empty("ledgersplit_up");
    assert!(migrate_upto(&db, Some(128)).status.success());
    // 128 까지만 올린 DB 에는 함수 파일이 없어 표에 바로 넣는다
    db.run(
        "insert into core.files (id, sha256, name, mime, bytes, created_by) overriding system value \
           values (7, repeat('a', 64), 'old.pdf', 'application/pdf', '\\x255044462d', 'user'); \
         insert into core.file_pins (file_id, owner) values (7, 'ledger'); \
         insert into ledger.txns (id, book_id, date, actor) overriding system value \
           values (1, (select min(id) from ledger.books), '2026-11-01', 'user'); \
         insert into ledger.receipts (txn_id, file_id, actor) values (1, 7, 'user')",
    )
    .unwrap();
    assert!(migrate_upto(&db, None).status.success());
    let c = Core::new(&db);
    assert_eq!(sweep_old(&c), [7]);
    assert!(c.run(&format!("{} delete from core.file_pins where file_id = 7", gate(&c))).is_err());
    assert_eq!(integrity(&c), "[]");
}
