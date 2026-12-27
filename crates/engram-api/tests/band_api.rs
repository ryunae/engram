//! 장애 띠 재료 `GET /band`(주인만). 새 화면이 옛 화면(psql)과 같은 띠 줄을 만들 때 읽는다.

mod common;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 원문 토큰을 만들어 DB 에 넣는다. `(원문, id)`.
fn make(db: &TestDb, n: u8, actor: &str, scopes: &[&str], days: i64) -> (String, String) {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    let id = db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], {days}, '시험 메모', '{sha}', 'user')")).unwrap();
    (format!("Bearer {raw}"), id)
}

#[test]
fn band_gives_token_dates_and_the_purge_switch_to_the_owner_only() {
    let db = TestDb::migrated("band_api");
    let tmp = Tmp::new("band_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (me, _) = make(&db, 1, "user", &["owner"], 300);
    let (dev, dev_id) = make(&db, 2, "mybot", &["read", "write"], 3);
    let get = |auth: &str| api.call("GET", "/band", None, &[("Authorization", auth)]);
    let err = |v: &Value| v["error"].as_str().map(str::to_owned);

    // 토큰 없이는 401, 봇 토큰은 403(봇 이름표마다 만료일을 내니)
    assert_eq!(err(&api.get("/band").1).as_deref(), Some("token_required"));
    assert_eq!(err(&get(&dev).1).as_deref(), Some("token_scope"));

    // 시험 DB 는 스위치가 열린 채로 만들어진다
    db.admin("update kb.meta set purge_open = false");
    let (st, band) = get(&me);
    assert_eq!(st, 200, "{band}");
    let rows = band["tokens"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for r in rows {
        let mut keys: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["actor", "expires_at", "revoked_at"], "띠가 보는 칸만 낸다(범위·메모·쓴 때는 안 냄)");
    }
    let bot = rows.iter().find(|r| r["actor"] == "mybot").unwrap();
    assert!(bot["expires_at"].as_str().is_some_and(|t| t.contains('T') && t.contains('+')), "{bot}");
    assert!(bot["revoked_at"].is_null());
    assert!(band["purge_open_secs"].is_null(), "스위치가 닫혀 있으면 null");

    // 끊은 토큰은 끊은 때가 나오고, 스위치를 열면 연 지 몇 초인지 나온다
    assert_eq!(db.scalar(&format!("select auth.token_revoke({dev_id})")).unwrap(), "t");
    db.admin("update kb.meta set purge_open = true, updated_at = now() - interval '3 hours 5 minutes'");
    let band = get(&me).1;
    let bot = band["tokens"].as_array().unwrap().iter().find(|r| r["actor"] == "mybot").unwrap().clone();
    assert!(bot["revoked_at"].is_string(), "{bot}");
    let secs = band["purge_open_secs"].as_i64().unwrap();
    assert!((11_100..11_200).contains(&secs), "{secs}");
    db.admin("update kb.meta set purge_open = false");
    assert!(get(&me).1["purge_open_secs"].is_null());
}
