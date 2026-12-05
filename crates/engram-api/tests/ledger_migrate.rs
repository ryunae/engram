//! 장부 옛 원장 이관(`POST /ledger/migrate`, `ledger.migrate`). 플랜은 `engram-ledger-migrate` 가 CSV 에서 만드는 꼴이다.
//! DB 가 넣고 확정한 뒤 장부 줄에서 다시 세어 expect 와 다르면 모두 되돌린다. 미리 보기도 넣고 세고 되돌린다.

mod common;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn make(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

fn count(db: &TestDb, table: &str) -> i64 {
    db.scalar(&format!("select count(*) from {table}")).unwrap().parse().unwrap()
}

/// 카드 지출·이자 입금·배우자 분담·대출 상환 넷과 거래로 만들지 않는 중복 줄 하나.
fn plan(apply: bool, expense: i64) -> Value {
    let l = |a: &str, n: i64| json!({"account": a, "amount": n});
    json!({
        "actor": "user", "apply": apply, "fingerprint": "a".repeat(64),
        "expect": {"rows": 5, "sum": -2326, "income": 164, "expense": expense, "offset": 2000, "debt": 90},
        "entities": [{"code": "household", "name": "가구", "kind": "household"}],
        "accounts": [
            {"code": "BANK-A", "name": "통장", "type": "asset", "institution": "가은행"},
            {"code": "CARD-H", "name": "카드", "type": "liability"},
            {"code": "EXP.FOOD.CAFE", "name": "식비 · 카페", "type": "expense"},
            {"code": "INC.FIN.INTEREST", "name": "수입 · 이자", "type": "income"},
            {"code": "EXP.OFFSET.SPOUSE", "name": "배우자 분담(상계)", "type": "expense"},
            {"code": "DEBT.LOAN.REPAY", "name": "대출", "type": "liability"}
        ],
        "txns": [
            {"key": "TX26-00001", "date": "2026-01-01", "time": null, "memo": "", "counterparty": "카페", "review": "confirmed",
             "lines": [l("CARD-H", -4100), {"account": "EXP.FOOD.CAFE", "amount": 4100, "entity": "household"}]},
            {"key": "TX26-00002", "date": "2026-01-01", "time": "02:43:53", "memo": "", "counterparty": "이자", "review": "confirmed",
             "lines": [l("BANK-A", 164), l("INC.FIN.INTEREST", -164)]},
            {"key": "TX26-00003", "date": "2026-02-02", "time": null, "memo": "분담", "counterparty": "배우자", "review": "needs_review",
             "lines": [l("BANK-A", 2000), {"account": "EXP.OFFSET.SPOUSE", "amount": -2000, "memo": "EXP.FOOD.DELIVERY"}]},
            {"key": "TX26-00004", "date": "2026-02-03", "time": null, "memo": "", "counterparty": "은행", "review": "confirmed",
             "lines": [l("BANK-A", -90), l("DEBT.LOAN.REPAY", 90)]}
        ],
        "legacy": [
            {"legacy_id": "TX26-00001", "key": "TX26-00001", "category": "EXP.FOOD.CAFE", "class": "c", "flow_type": "expense", "amount_krw": -4100, "raw": {"txn_id": "TX26-00001"}},
            {"legacy_id": "TX26-00002", "key": "TX26-00002", "category": "INC.FIN.INTEREST", "class": "c", "flow_type": "income", "amount_krw": 164, "raw": {}},
            {"legacy_id": "TX26-00003", "key": "TX26-00003", "category": "EXP.FOOD.DELIVERY", "class": "c", "flow_type": "reimbursement", "amount_krw": 2000, "raw": {}},
            {"legacy_id": "TX26-00004", "key": "TX26-00004", "category": "DEBT.LOAN.REPAY", "class": "c", "flow_type": "debt_repayment", "amount_krw": -90, "raw": {}},
            {"legacy_id": "TX26-00005", "key": null, "category": "DUP.CHECKCARD", "class": "c", "flow_type": "duplicate", "amount_krw": -300, "raw": {"txn_id": "TX26-00005"}}
        ]
    })
}

#[test]
fn ledger_migrate_checks_totals_before_keeping_anything() {
    let db = TestDb::migrated("ledger_migrate");
    let tmp = Tmp::new("ledger_migrate");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let bot = make(&db, 2, "mybot", &["read", "work", "ledger"]);
    let post = |body: Value, auth: &str| api.call("POST", "/ledger/migrate", Some(&body), &[("Authorization", auth)]);
    let empty = |db: &TestDb| {
        for t in
            ["ledger.txns", "ledger.lines", "ledger.legacy", "ledger.accounts", "ledger.entities", "ledger.imports", "ledger.import_rows"]
        {
            assert_eq!(count(db, t), 0, "{t}");
        }
    };

    // 봇(ledger 범위)은 이관하지 못한다. 소유자만
    let mut as_bot = plan(true, 4100);
    as_bot["actor"] = json!("mybot");
    assert_eq!(post(as_bot, &bot).1["error"].as_str(), Some("token_scope"));

    // 미리 보기: 넣고 세고 되돌린다
    let (st, rep) = post(plan(false, 4100), &me);
    assert_eq!((st, rep["ok"].as_bool(), rep["applied"].as_bool()), (200, Some(true), Some(false)), "{rep}");
    assert_eq!(rep["got"], json!({"rows": 5, "sum": -2326, "income": 164, "expense": 4100, "offset": 2000, "debt": 90}));
    assert_eq!((rep["txns"].as_i64(), rep["needs_review"].as_i64(), rep["unlinked"].as_i64()), (Some(4), Some(1), Some(0)));
    assert_eq!(rep["months"], json!({"2026-01": 2, "2026-02": 2}));
    assert_eq!(rep["import"], Value::Null);
    empty(&db);

    // 시트 숫자와 다르면 넣으라고 해도 넣지 않는다
    let (st, rep) = post(plan(true, 4000), &me);
    assert_eq!((st, rep["ok"].as_bool(), rep["applied"].as_bool()), (200, Some(false), Some(false)), "{rep}");
    assert_eq!(rep["diff"], json!([{"key": "expense", "expect": 4000, "got": 4100}]));
    empty(&db);

    // 틀린 꼴(계좌 없는 줄)은 거절하고 아무것도 남지 않는다
    let mut broken = plan(true, 4100);
    broken["txns"][0]["lines"][0]["account"] = json!("NOPE");
    assert_eq!(post(broken, &me).1["error"].as_str(), Some("unknown_account"));
    empty(&db);

    // 맞으면 넣고 확정한다
    let (st, rep) = post(plan(true, 4100), &me);
    assert_eq!((st, rep["ok"].as_bool(), rep["applied"].as_bool()), (200, Some(true), Some(true)), "{rep}");
    assert!(rep["import"].as_i64().is_some(), "{rep}");
    assert_eq!(db.scalar("select string_agg(distinct state || '/' || source, ',') from ledger.txns").unwrap(), "posted/migrate");
    assert_eq!(
        db.scalar("select string_agg(source_key, ',' order by id) from ledger.txns").unwrap(),
        "legacy:TX26-00001,legacy:TX26-00002,legacy:TX26-00003,legacy:TX26-00004"
    );
    assert_eq!(db.scalar("select count(*) from ledger.legacy where txn_id is null").unwrap(), "1");
    assert_eq!(
        db.scalar("select string_agg(dedupe_key || '/' || state, ',') from ledger.import_rows").unwrap(),
        "legacy:TX26-00005/duplicate"
    );
    assert_eq!(
        db.scalar("select string_agg(action, ',' order by id) from ledger.txn_events where txn_id = (select min(id) from ledger.txns)")
            .unwrap(),
        "draft,post"
    );
    assert_eq!(db.scalar("select e.code from ledger.lines l join ledger.entities e on e.id = l.entity_id").unwrap(), "household");
    let (st, integ) = api.call("GET", "/ledger/integrity", None, &[("Authorization", me.as_str())]);
    assert_eq!((st, integ["ok"].as_bool()), (200, Some(true)), "{integ}");
    assert_eq!(api.call("GET", "/ledger/trial?from=2026-01-01&to=2026-12-31", None, &[("Authorization", me.as_str())]).0, 200);

    // 두 번은 하지 않는다(미리 보기도)
    assert_eq!(post(plan(true, 4100), &me).1["error"].as_str(), Some("already_migrated"));
    assert_eq!(post(plan(false, 4100), &me).1["error"].as_str(), Some("already_migrated"));
    assert_eq!(count(&db, "ledger.txns"), 4);
}
