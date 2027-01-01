//! 장부(마이그레이션 082, 모듈 `ledger`). 읽기·초안은 ledger 범위, 확정·void·잠금은 owner 범위의 소유자만 한다.
//! 줄 합 0·잠긴 달·확정 거래 고치기는 DB 트리거가 지켜, 함수를 거치지 않은 SQL 도 막힌다.
//! 모듈이 꽂은 영수증(core.file_pins)은 GET /file 에서도 ledger 범위를 요구한다.

mod common;

use common::{Core, s, start_api, strs, together};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 원문 토큰을 만들어 DB 에 넣는다.
fn make(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

fn err(v: &Value) -> Option<&str> {
    v["error"].as_str()
}

/// 함수를 거친 것처럼 문을 연 뒤 SQL 을 돌린다(트리거만 시험한다).
fn gated(db: &TestDb, sql: &str) -> Result<String, String> {
    let host = base().primary_host().replace('\'', "''");
    db.scalar(&format!("select core.gate('{host}', {}); {sql}", base().epoch())).map_err(|e| format!("{e:?}"))
}

#[test]
fn ledger_scopes_drafts_posting_and_locks() {
    let db = TestDb::migrated("ledger_api");
    let tmp = Tmp::new("ledger_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "claude-code", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let bot = make(&db, 2, "mybot", &["read", "work", "ledger"]);
    let reader = make(&db, 3, "mybot", &["read", "work"]);
    let dev = make(&db, 4, "claude-code", &["read", "write"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);

    // ── 범위: 토큰 없이, read·write 토큰으로는 장부를 못 본다
    assert_eq!(err(&api.get("/ledger/txns").1), Some("token_required"));
    assert_eq!(err(&get("/ledger/txns", &reader).1), Some("token_scope"));
    assert_eq!(err(&get("/ledger/txns", &dev).1), Some("token_scope"));
    assert_eq!(get("/ledger/txns", &bot), (200, json!([])));
    assert_eq!(get("/ledger/accounts", &me).0, 200);
    assert_eq!(err(&api.post("/ledger/draft", &json!({"actor": "user"})).1), Some("token_required"));
    // 봇(ledger)은 계정을 못 만들고 확정도 못 한다
    let (st, body) = post("/ledger/account", json!({"code": "BANK-A", "name": "통장", "type": "asset"}), &bot);
    assert_eq!((st, err(&body)), (403, Some("token_scope")));

    // ── 소유자가 주체·계정을 만든다
    for (code, kind) in [("home", "household"), ("biz", "business")] {
        let (st, e) = post("/ledger/entity", json!({"code": code, "name": code, "kind": kind}), &me);
        assert_eq!(st, 200, "{e}");
    }
    for (code, ty) in
        [("BANK-A", "asset"), ("CARD-H", "liability"), ("EXP.FOOD", "expense"), ("EXP.SAAS", "expense"), ("INC.SALES", "income")]
    {
        let (st, a) = post("/ledger/account", json!({"code": code, "name": code, "type": ty}), &me);
        assert_eq!((st, a["type"].as_str()), (200, Some(ty)), "{a}");
    }
    assert_eq!(post("/ledger/account", json!({"code": "bad code", "name": "x", "type": "asset"}), &me).0, 400);

    // ── 봇이 가계부식으로 초안을 넣는다: 통장에서 −5,000 → 통장 −5,000, 식비 +5,000
    let cafe = json!({"date": "2026-11-03", "time": "08:30", "account": "BANK-A", "category": "EXP.FOOD", "amount": -5000,
                      "entity": "home", "memo": "커피", "source_key": "bot:cafe1"});
    let (st, d1) = post("/ledger/draft", cafe.clone(), &bot);
    assert_eq!(
        (st, d1["state"].as_str(), d1["actor"].as_str(), d1["replayed"].as_bool()),
        (200, Some("draft"), Some("mybot"), Some(false)),
        "{d1}"
    );
    let lines = d1["lines"].as_array().unwrap();
    assert_eq!(
        lines.iter().map(|l| (l["account"].as_str().unwrap(), l["amount"].as_i64().unwrap())).collect::<Vec<_>>(),
        [("BANK-A", -5000), ("EXP.FOOD", 5000)]
    );
    assert_eq!((lines[0].get("entity"), lines[1]["entity"].as_str()), (None, Some("home")), "주체는 손익 쪽 줄에");
    // 같은 열쇠는 다시 만들지 않는다
    let (st, again) = post("/ledger/draft", cafe, &bot);
    assert_eq!((st, again["id"].clone(), again["replayed"].as_bool()), (200, d1["id"].clone(), Some(true)));
    // 모르는 계정·주체, 0원, 프로젝트가 아닌 번호
    for (bad, why) in [
        (json!({"date": "2026-11-03", "account": "NOPE", "category": "EXP.FOOD", "amount": -1}), "unknown_account"),
        (json!({"date": "2026-11-03", "account": "BANK-A", "category": "EXP.FOOD", "amount": -1, "entity": "x"}), "unknown_entity"),
        (json!({"date": "2026-11-03", "account": "BANK-A", "category": "EXP.FOOD", "amount": 0}), "invalid_change"),
        (json!({"date": "2026-02-30", "account": "BANK-A", "category": "EXP.FOOD", "amount": -1}), "invalid_change"),
        (json!({"date": "2026-11-03", "account": "BANK-A", "category": "EXP.FOOD", "amount": -1, "project_id": 999999}), "not_a_project"),
    ] {
        let (st, body) = post("/ledger/draft", bad.clone(), &bot);
        assert_eq!((st, err(&body)), (400, Some(why)), "{bad}");
    }
    // 프로젝트에 단 사업 비용(복식 꼴): 카드로 SaaS 33,000
    let core = Core::new(&db);
    core.seed_projects(&["병원A"]);
    let prj: i64 = db.scalar("select id from core.items where kind = 'project'").unwrap().parse().unwrap();
    let (st, d2) = post(
        "/ledger/draft",
        json!({"date": "2026-11-05", "memo": "SaaS", "lines": [
            {"account": "EXP.SAAS", "amount": 33000, "entity": "biz", "project_id": prj},
            {"account": "CARD-H", "amount": -33000}]}),
        &bot,
    );
    assert_eq!(st, 200, "{d2}");
    // 줄 합이 0 이 아닌 초안은 만들 수 있지만 확정은 안 된다
    let (_, d3) = post("/ledger/draft", json!({"date": "2026-11-06", "lines": [{"account": "BANK-A", "amount": 100}]}), &bot);
    let id = |v: &Value| v["id"].as_i64().unwrap();

    // ── 확정은 소유자만
    let (st, body) = post("/ledger/post", json!({"ids": [id(&d1)]}), &bot);
    assert_eq!((st, err(&body)), (403, Some("token_scope")));
    let (st, body) = post("/ledger/post", json!({"ids": [id(&d1), id(&d3)]}), &me);
    assert_eq!((st, err(&body)), (409, Some("unbalanced")), "하나라도 안 되면 하나도 확정하지 않는다");
    assert_eq!(get(&format!("/ledger/txn?id={}", id(&d1)), &me).1["state"], "draft");
    let (st, body) = post("/ledger/post", json!({"ids": [id(&d1), id(&d2)]}), &me);
    assert_eq!((st, body["posted"].clone()), (200, json!([id(&d1), id(&d2)])), "{body}");
    let (_, t1) = get(&format!("/ledger/txn?id={}", id(&d1)), &me);
    assert_eq!((t1["state"].as_str(), t1["posted_by"].as_str()), (Some("posted"), Some("user")));
    let acts: Vec<&str> = t1["events"].as_array().unwrap().iter().map(|e| e["action"].as_str().unwrap()).collect();
    assert_eq!(acts, ["draft", "post"]);
    // 확정 거래는 초안처럼 고치지 못하고 두 번 확정하지도 않는다
    let (st, body) = post(
        "/ledger/draft/edit",
        json!({"id": id(&d1), "expected_version": t1["version"], "date": "2026-11-04", "account": "BANK-A", "category": "EXP.FOOD", "amount": -1}),
        &bot,
    );
    assert_eq!((st, err(&body)), (409, Some("not_draft")));
    assert_eq!(err(&post("/ledger/post", json!({"ids": [id(&d1)]}), &me).1), Some("not_draft"));

    // ── 트리거: 함수를 안 거친 SQL, 확정 거래 고치기, 합이 안 맞는 확정
    let ungated = db.scalar(&format!("update ledger.txns set memo = 'x' where id = {}", id(&d3)));
    assert!(format!("{ungated:?}").contains("ungated_write"), "{ungated:?}");
    let r = gated(&db, &format!("update ledger.txns set date = '2026-11-09' where id = {}", id(&d1)));
    assert!(r.as_ref().is_err_and(|e| e.contains("txn_posted")), "{r:?}");
    let r = gated(&db, &format!("update ledger.lines set amount = 1 where txn_id = {}", id(&d1)));
    assert!(r.as_ref().is_err_and(|e| e.contains("txn_posted")), "{r:?}");
    let r = gated(&db, &format!("delete from ledger.txns where id = {}", id(&d3)));
    assert!(r.as_ref().is_err_and(|e| e.contains("history_append_only")), "{r:?}");
    let r = gated(&db, &format!("update ledger.txns set state = 'posted', posted_at = now() where id = {}", id(&d3)));
    assert!(r.as_ref().is_err_and(|e| e.contains("unbalanced")), "커밋 때 줄 합을 본다 {r:?}");
    assert_eq!(
        db.scalar("select sum(l.amount) from ledger.lines l join ledger.txns t on t.id = l.txn_id where t.state = 'posted'").unwrap(),
        "0"
    );

    // ── 시산표: 기말 합은 0
    let (st, tb) = get("/ledger/trial?from=2026-11-01&to=2026-11-30", &bot);
    assert_eq!((st, tb["total"].as_i64()), (200, Some(0)), "{tb}");
    let bank = tb["accounts"].as_array().unwrap().iter().find(|a| a["account"] == "BANK-A").unwrap().clone();
    assert_eq!((bank["credit"].as_i64(), bank["closing"].as_i64()), (Some(5000), Some(-5000)));

    // ── 잠그기: 초안·영수증 없는 사업 비용·잔액 불일치가 막는다
    let (_, chk) = get("/ledger/lock-check?month=2026-11", &me);
    assert_eq!((chk["drafts"].as_i64(), chk["missing_receipts"].as_i64(), chk["ok"].as_bool()), (Some(1), Some(1), Some(false)), "{chk}");
    assert_eq!(err(&post("/ledger/lock", json!({"month": "2026-11"}), &me).1), Some("lock_blocked"));
    assert_eq!(err(&post("/ledger/lock", json!({"month": "2026-11"}), &bot).1), Some("token_scope"));
    // 초안 버리기(봇도 된다, 사유 필요)
    assert_eq!(post("/ledger/draft/discard", json!({"id": id(&d3), "expected_version": 1}), &bot).0, 400);
    let (st, gone) = post("/ledger/draft/discard", json!({"id": id(&d3), "expected_version": 1, "reason": "잘못 넣음"}), &bot);
    assert_eq!((st, gone["state"].as_str()), (200, Some("void")), "{gone}");
    // 영수증: 봇이 파일째 올린다. 파일은 장부에 꽂혀 ledger 범위로만 내려받는다
    let (st, withr) =
        post("/ledger/receipt", json!({"txn_id": id(&d2), "name": "영수증.pdf", "mime": "application/pdf", "hex": "255044462d"}), &bot);
    assert_eq!(st, 200, "{withr}");
    let file = withr["receipts"][0]["file_id"].as_i64().unwrap();
    assert_eq!(db.scalar(&format!("select owner from core.file_pins where file_id = {file}")).unwrap(), "ledger");
    assert_eq!(err(&api.get(&format!("/file?id={file}")).1), Some("token_required"));
    assert_eq!(err(&get(&format!("/file?id={file}"), &reader).1), Some("token_scope"));
    assert_eq!(err(&get(&format!("/file?id={file}"), &dev).1), Some("token_scope"));
    assert_eq!(get(&format!("/file?id={file}"), &bot).1["hex"], "255044462d");
    assert_eq!(get(&format!("/file?id={file}"), &me).0, 200);
    // 꽂히지 않은 파일은 지금처럼 토큰 없이도 받는다
    let (st, plain) = api.post("/file", &json!({"actor": "user", "name": "a.txt", "mime": "text/plain", "hex": "61"}));
    assert_eq!(st, 200, "{plain}");
    assert_eq!(api.get(&format!("/file?id={}", plain["id"])).0, 200);
    // 잔액 확인점이 장부와 다르면 막는다
    let (st, b) = post("/ledger/balance", json!({"account": "BANK-A", "as_of": "2026-11-30", "balance": 1000}), &me);
    assert_eq!((st, b["ledger"].as_i64()), (200, Some(-5000)), "{b}");
    let (_, chk) = get("/ledger/lock-check?month=2026-11", &me);
    assert_eq!(
        (chk["drafts"].as_i64(), chk["missing_receipts"].as_i64(), chk["balance_mismatch"][0]["account"].as_str()),
        (Some(0), Some(0), Some("BANK-A")),
        "{chk}"
    );
    assert_eq!(post("/ledger/balance", json!({"account": "BANK-A", "as_of": "2026-11-30", "balance": -5000}), &me).0, 200);
    let (st, locked) = post("/ledger/lock", json!({"month": "2026-11"}), &me);
    assert_eq!((st, locked["status"].as_str(), locked["txn_count"].as_i64()), (200, Some("locked"), Some(2)), "{locked}");
    assert_eq!(err(&post("/ledger/lock", json!({"month": "2026-11"}), &me).1), Some("already_locked"));

    // ── 잠긴 달: 만들기·void·검토 바꾸기·영수증 떼기 거절, 트리거라 SQL 로도 안 된다
    let (st, body) = post("/ledger/draft", json!({"date": "2026-11-20", "account": "BANK-A", "category": "EXP.FOOD", "amount": -1}), &bot);
    assert_eq!((st, err(&body)), (409, Some("period_locked")));
    let v1 = get(&format!("/ledger/txn?id={}", id(&d1)), &me).1["version"].clone();
    assert_eq!(err(&post("/ledger/void", json!({"id": id(&d1), "expected_version": v1, "reason": "x"}), &me).1), Some("period_locked"));
    assert_eq!(
        err(&post("/ledger/review", json!({"id": id(&d1), "expected_version": v1, "review": "needs_review"}), &me).1),
        Some("period_locked")
    );
    assert_eq!(err(&post("/ledger/receipt/drop", json!({"txn_id": id(&d2), "file_id": file}), &me).1), Some("period_locked"));
    let r = gated(&db, &format!("update ledger.txns set review = 'needs_review' where id = {}", id(&d1)));
    assert!(r.as_ref().is_err_and(|e| e.contains("period_locked")), "{r:?}");
    let (_, periods) = get("/ledger/periods", &me);
    assert_eq!(
        (periods[0]["month"].as_str(), periods[0]["status"].as_str(), periods[0]["intact"].as_bool()),
        (Some("2026-11"), Some("locked"), Some(true)),
        "{periods}"
    );
    // 다음 달은 열려 있다
    let (st, dec) =
        post("/ledger/draft", json!({"date": "2026-12-01", "account": "BANK-A", "category": "EXP.FOOD", "amount": -2000}), &bot);
    assert_eq!(st, 200, "{dec}");

    // ── 풀기는 사유와 함께, 기록이 남는다. 풀린 달에서 void 가 된다
    assert_eq!(post("/ledger/unlock", json!({"month": "2026-11"}), &me).0, 400);
    let (st, open) = post("/ledger/unlock", json!({"month": "2026-11", "reason": "영수증 금액 정정"}), &me);
    assert_eq!((st, open["status"].as_str()), (200, Some("open")), "{open}");
    assert_eq!(db.scalar("select string_agg(action, ',' order by id) from ledger.period_events").unwrap(), "lock,unlock");
    assert_eq!(err(&post("/ledger/void", json!({"id": id(&d1), "expected_version": 1, "reason": "x"}), &me).1), Some("version_conflict"));
    let (st, vd) = post("/ledger/void", json!({"id": id(&d1), "expected_version": v1, "reason": "중복"}), &me);
    assert_eq!((st, vd["state"].as_str(), vd["voided_by"].as_str()), (200, Some("void"), Some("user")), "{vd}");
    let r = gated(&db, "update ledger.period_events set reason = 'x'");
    assert!(r.as_ref().is_err_and(|e| e.contains("history_append_only")), "{r:?}");

    // ── 같은 초안을 동시에 확정하면 하나만 된다
    let (_, d4) = post(
        "/ledger/draft",
        json!({"date": "2026-12-02", "account": "BANK-A", "category": "INC.SALES", "amount": 70000, "entity": "biz"}),
        &bot,
    );
    let posts = together(
        (0..4)
            .map(|_| {
                let body = json!({"ids": [id(&d4)]});
                let me = me.clone();
                let api = &api;
                Box::new(move || api.call("POST", "/ledger/post", Some(&body), &[("Authorization", &me)]).0)
                    as Box<dyn FnOnce() -> u16 + Send>
            })
            .collect(),
    );
    assert_eq!(posts.iter().filter(|c| **c == 200).count(), 1, "{posts:?}");
    assert!(posts.iter().all(|c| *c == 200 || *c == 409), "{posts:?}");
    let (_, waiting) = get("/ledger/txns?waiting=1", &me);
    assert_eq!(waiting.as_array().map(|w| w.iter().map(|t| t["id"].as_i64().unwrap()).collect::<Vec<_>>()), Some(vec![id(&dec)]));
}

/// L1b 보고서: 월별 손익, 프로젝트·거래처별 손익, 부가세 요약(083 의 부가세 계정), 정합성 검사.
#[test]
fn ledger_reports_vat_and_integrity() {
    let db = TestDb::migrated("ledger_rep");
    let tmp = Tmp::new("ledger_rep");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let bot = make(&db, 2, "mybot", &["read", "work", "ledger"]);
    let reader = make(&db, 3, "mybot", &["read", "work"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let id = |v: &Value| v["id"].as_i64().unwrap();

    for (code, kind) in [("home", "household"), ("biz", "business")] {
        assert_eq!(post("/ledger/entity", json!({"code": code, "name": code, "kind": kind}), &me).0, 200);
    }
    for (code, ty) in [
        ("BANK-A", "asset"),
        ("CARD-H", "liability"),
        ("EQUIP", "asset"),
        ("EXP.FOOD", "expense"),
        ("EXP.SAAS", "expense"),
        ("INC.SALES", "income"),
    ] {
        assert_eq!(post("/ledger/account", json!({"code": code, "name": code, "type": ty}), &me).0, 200);
    }
    // ── 부가세 계정이 없으면 vat 칸을 못 쓴다
    let sale = |date: &str, amount: i64, vat: i64| json!({"date": date, "account": "BANK-A", "category": "INC.SALES", "amount": amount, "vat": vat, "entity": "biz"});
    let (st, body) = post("/ledger/draft", sale("2026-01-10", 110000, 10000), &bot);
    assert_eq!((st, err(&body)), (409, Some("no_vat_account")), "{body}");
    // 부가세 계정: input 은 자산, output 은 부채, 역할마다 하나
    let (st, body) = post("/ledger/account", json!({"code": "VAT-IN", "name": "부가세대급금", "type": "liability", "vat": "input"}), &me);
    assert_eq!((st, err(&body)), (400, Some("invalid_change")));
    let (st, a) = post("/ledger/account", json!({"code": "VAT-IN", "name": "부가세대급금", "type": "asset", "vat": "input"}), &me);
    assert_eq!((st, a["vat"].as_str()), (200, Some("input")), "{a}");
    assert_eq!(
        post("/ledger/account", json!({"code": "VAT-OUT", "name": "부가세예수금", "type": "liability", "vat": "output"}), &me).0,
        200
    );
    let (st, body) = post("/ledger/account", json!({"code": "VAT-IN2", "name": "x", "type": "asset", "vat": "input"}), &me);
    assert_eq!((st, err(&body)), (409, Some("vat_taken")));
    assert_eq!(post("/ledger/account", json!({"code": "VAT-IN2", "name": "x", "type": "asset", "vat": "sales"}), &me).0, 400);
    // 같은 계정을 다시 저장해도(역할 그대로) 된다
    assert_eq!(post("/ledger/account", json!({"code": "VAT-IN", "name": "대급금", "type": "asset", "vat": "input"}), &me).0, 200);
    // 고칠 때 안 보낸 칸은 그대로: 이름만 바꿔도 부가세 역할·기관이 남는다. 빈 글은 비운다
    assert_eq!(
        post(
            "/ledger/account",
            json!({"code": "BANK-A", "name": "BANK-A", "type": "asset", "institution": "토스뱅크", "holder": "나"}),
            &me
        )
        .0,
        200
    );
    let (st, a) = post("/ledger/account", json!({"code": "VAT-IN", "name": "부가세대급금", "type": "asset"}), &me);
    assert_eq!((st, a["vat"].as_str()), (200, Some("input")), "{a}");
    let (_, a) = post("/ledger/account", json!({"code": "BANK-A", "name": "생활 통장", "type": "asset", "holder": ""}), &me);
    assert_eq!((a["name"].as_str(), a["institution"].as_str(), a["holder"].as_str()), (Some("생활 통장"), Some("토스뱅크"), None), "{a}");
    // 새 계정: 코드를 비우면 DB 가 짓고, 같은 종류·같은 이름이나 같은 코드는 account_taken
    let (st, a) = post("/ledger/account", json!({"new": true, "name": "반려견", "type": "expense"}), &me);
    assert_eq!((st, a["code"].as_str()), (200, Some("EXP.U1")), "{a}");
    let (st, a) = post("/ledger/account", json!({"new": true, "name": "병원비", "type": "expense"}), &me);
    assert_eq!((st, a["code"].as_str()), (200, Some("EXP.U2")), "{a}");
    let (st, body) = post("/ledger/account", json!({"new": true, "name": " 반려견 ", "type": "expense"}), &me);
    assert_eq!((st, err(&body)), (409, Some("account_taken")), "{body}");
    let (st, body) = post("/ledger/account", json!({"new": true, "code": "BANK-A", "name": "다른 통장", "type": "asset"}), &me);
    assert_eq!((st, err(&body)), (409, Some("account_taken")), "{body}");
    assert_eq!(post("/ledger/account", json!({"new": "yes", "name": "x", "type": "asset"}), &me).0, 400);
    // 같은 이름도 종류가 다르면 된다. 보관하면 목록에서 빠지고 archived=1 이면 보인다
    let (st, a) = post("/ledger/account", json!({"new": true, "name": "반려견", "type": "income"}), &me);
    assert_eq!((st, a["code"].as_str()), (200, Some("INC.U1")), "{a}");
    assert_eq!(post("/ledger/account", json!({"code": "INC.U1", "name": "반려견", "type": "income", "archived": true}), &me).0, 200);
    let codes =
        |q: &str| -> Vec<String> { get(q, &me).1.as_array().unwrap().iter().map(|a| a["code"].as_str().unwrap().to_owned()).collect() };
    assert!(!codes("/ledger/accounts").contains(&"INC.U1".to_owned()));
    assert!(codes("/ledger/accounts?archived=1").contains(&"INC.U1".to_owned()));
    assert_eq!(get("/ledger/accounts", &me).1.as_array().unwrap()[0]["lines"].as_i64(), Some(0));

    let core = Core::new(&db);
    core.seed_projects(&["병원A", "카페B"]);
    let pid = |n: &str| -> i64 { db.scalar(&format!("select id from core.items where title = '{n}'")).unwrap().parse().unwrap() };
    let (pa, pb) = (pid("병원A"), pid("카페B"));

    // ── 거래들. 가계부식 vat: 들어오는 돈 110,000 / 세액 10,000 → 통장 +110,000, 매출 −100,000, 예수금 −10,000
    let mut s1 = sale("2026-01-10", 110000, 10000);
    s1["project_id"] = json!(pa);
    s1["counterparty"] = json!("병원A 원장");
    let (st, t1) = post("/ledger/draft", s1, &bot);
    assert_eq!(st, 200, "{t1}");
    let ls: Vec<(&str, i64)> =
        t1["lines"].as_array().unwrap().iter().map(|l| (l["account"].as_str().unwrap(), l["amount"].as_i64().unwrap())).collect();
    assert_eq!(ls, [("BANK-A", 110000), ("INC.SALES", -100000), ("VAT-OUT", -10000)]);
    assert_eq!(t1["lines"][2]["entity"], "biz", "세액 줄에도 주체");
    // 나가는 돈 33,000 / 세액 3,000 → 카드 −33,000, 비용 +30,000, 대급금 +3,000
    let (_, t2) = post(
        "/ledger/draft",
        json!({"date": "2026-02-03", "account": "CARD-H", "category": "EXP.SAAS", "amount": -33000, "vat": 3000, "entity": "biz",
               "project_id": pa, "counterparty": "툴회사"}),
        &bot,
    );
    assert_eq!(t2["lines"][2]["account"], "VAT-IN", "{t2}");
    for bad in [json!(0), json!(33000), json!(-1), json!("3000"), json!(1.5)] {
        let b = json!({"date": "2026-02-03", "account": "CARD-H", "category": "EXP.SAAS", "amount": -33000, "vat": bad});
        assert_eq!(post("/ledger/draft", b.clone(), &bot).0, 400, "{b}");
    }
    let (_, t3) = post(
        "/ledger/draft",
        json!({"date": "2026-02-15", "account": "BANK-A", "category": "EXP.FOOD", "amount": -5000, "entity": "home"}),
        &bot,
    );
    // 매출 반품(일부): 매출·예수금을 차변으로 되돌린다
    let (_, t7) = post(
        "/ledger/draft",
        json!({"date": "2026-03-05", "lines": [
            {"account": "INC.SALES", "amount": 10000, "entity": "biz", "project_id": pa},
            {"account": "VAT-OUT", "amount": 1000, "entity": "biz"},
            {"account": "BANK-A", "amount": -11000}]}),
        &bot,
    );
    let mut s4 = sale("2026-04-20", 220000, 20000);
    s4["project_id"] = json!(pb);
    s4["counterparty_item"] = json!(pb);
    let (_, t4) = post("/ledger/draft", s4, &bot);
    // 설비(자산) 매입: 손익 줄이 없어도 매입세액에 들어간다
    let (_, t5) = post(
        "/ledger/draft",
        json!({"date": "2026-05-02", "lines": [
            {"account": "EQUIP", "amount": 1000000},
            {"account": "VAT-IN", "amount": 100000, "entity": "biz"},
            {"account": "BANK-A", "amount": -1100000}]}),
        &bot,
    );
    // 1기 신고 뒤 환급 정산: 세지 않는다
    let (_, t6) = post(
        "/ledger/draft",
        json!({"date": "2026-07-25", "lines": [
            {"account": "VAT-OUT", "amount": 29000, "entity": "biz"},
            {"account": "VAT-IN", "amount": -103000, "entity": "biz"},
            {"account": "BANK-A", "amount": 74000}]}),
        &bot,
    );
    let ids: Vec<i64> = [&t1, &t2, &t3, &t7, &t4, &t5, &t6].iter().map(|t| id(t)).collect();
    let (st, body) = post("/ledger/post", json!({"ids": ids}), &me);
    assert_eq!(st, 200, "{body}");
    // 확정 안 한 초안은 보고서에 없고 건수만 보인다
    post("/ledger/draft", json!({"date": "2026-02-20", "account": "BANK-A", "category": "EXP.FOOD", "amount": -999}), &bot);

    // ── 범위: 보고서도 ledger 범위
    assert_eq!(err(&get("/ledger/pnl?from=2026-01&to=2026-03", &reader).1), Some("token_scope"));
    assert_eq!(err(&get("/ledger/vat?year=2026", &reader).1), Some("token_scope"));
    assert_eq!(err(&get("/ledger/integrity", &reader).1), Some("token_scope"));

    // ── 월별 손익
    let (st, p) = get("/ledger/pnl?from=2026-01&to=2026-03", &bot);
    assert_eq!(st, 200, "{p}");
    let months: Vec<(i64, i64, i64)> = p["months"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["income"].as_i64().unwrap(), m["expense"].as_i64().unwrap(), m["net"].as_i64().unwrap()))
        .collect();
    assert_eq!(months, [(100000, 0, 100000), (0, 35000, -35000), (-10000, 0, -10000)], "{p}");
    assert_eq!((p["total"]["net"].as_i64(), p["drafts"].as_i64()), (Some(55000), Some(1)), "{p}");
    let sales = p["accounts"].as_array().unwrap().iter().find(|a| a["account"] == "INC.SALES").unwrap().clone();
    assert_eq!((sales["total"].as_i64(), sales["months"].clone()), (Some(90000), json!([100000, 0, -10000])));
    assert_eq!(p["accounts"][0]["type"], "income", "수익 계정이 먼저");
    let (_, pbiz) = get("/ledger/pnl?from=2026-02&to=2026-02&entity=biz", &me);
    assert_eq!(pbiz["months"][0]["expense"].as_i64(), Some(30000), "{pbiz}");
    for (q, why) in [
        ("from=2026-03&to=2026-01", ""),
        ("from=2025-01&to=2027-01", ""),
        ("from=2026-1&to=2026-03", ""),
        ("from=2026-01&to=2026-03&entity=nope", "unknown_entity"),
        ("from=2026-01&to=2026-03&entity=A;", ""),
    ] {
        let (st, body) = get(&format!("/ledger/pnl?{q}"), &me);
        assert_eq!(st, 400, "{q} {body}");
        if why == "unknown_entity" {
            assert_eq!(err(&body), Some(why));
        }
    }

    // ── 프로젝트별·거래처별
    let (st, by) = get("/ledger/pnl/by?by=project&from=2026-01-01&to=2026-12-31", &me);
    assert_eq!(st, 200, "{by}");
    let rows: Vec<(Value, Option<&str>, i64, i64, i64)> = by["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["item"].clone(),
                r["name"].as_str(),
                r["income"].as_i64().unwrap(),
                r["expense"].as_i64().unwrap(),
                r["txns"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [(json!(pb), Some("카페B"), 200000, 0, 1), (json!(pa), Some("병원A"), 90000, 30000, 3), (Value::Null, None, 0, 5000, 1)],
        "순이익 큰 차례, 프로젝트 없는 줄은 끝에 {by}"
    );
    assert_eq!(by["total"]["net"].as_i64(), Some(255000));
    let (_, bybiz) = get("/ledger/pnl/by?by=project&from=2026-01-01&to=2026-12-31&entity=biz", &me);
    assert_eq!(bybiz["rows"].as_array().unwrap().len(), 2, "{bybiz}");
    let (_, cp) = get("/ledger/pnl/by?by=counterparty&from=2026-01-01&to=2026-12-31", &me);
    let keys: Vec<(&str, Option<&str>)> =
        cp["rows"].as_array().unwrap().iter().map(|r| (r["key"].as_str().unwrap_or("-"), r["name"].as_str())).collect();
    let item_b = format!("item:{pb}");
    assert_eq!(
        keys,
        [(item_b.as_str(), Some("카페B")), ("text:병원A 원장", Some("병원A 원장")), ("text:툴회사", Some("툴회사")), ("-", None)],
        "{cp}"
    );
    assert_eq!(get("/ledger/pnl/by?by=entity&from=2026-01-01&to=2026-12-31", &me).0, 400);

    // ── 부가세 요약
    let (st, v) = get("/ledger/vat?year=2026", &bot);
    assert_eq!(st, 200, "{v}");
    let per = |label: &str| v["periods"].as_array().unwrap().iter().find(|x| x["period"] == label).unwrap().clone();
    let q1 = per("Q1");
    assert_eq!(
        [
            &q1["output_tax"],
            &q1["input_tax"],
            &q1["net"],
            &q1["sales_supply"],
            &q1["purchase_supply"],
            &q1["sales_txns"],
            &q1["purchase_txns"]
        ]
        .map(|x| x.as_i64().unwrap()),
        [9000, 3000, 6000, 90000, 30000, 2, 1],
        "{q1}"
    );
    let q2 = per("Q2");
    assert_eq!(
        [&q2["output_tax"], &q2["input_tax"], &q2["net"], &q2["purchase_supply"]].map(|x| x.as_i64().unwrap()),
        [20000, 100000, -80000, 0]
    );
    let h1 = per("H1");
    assert_eq!(
        (h1["output_tax"].as_i64(), h1["input_tax"].as_i64(), h1["from"].as_str(), h1["to"].as_str()),
        (Some(29000), Some(103000), Some("2026-01-01"), Some("2026-06-30"))
    );
    assert_eq!((per("Q3")["output_tax"].as_i64(), per("H2")["input_tax"].as_i64()), (Some(0), Some(0)), "정산은 세지 않는다");
    assert_eq!((v["settlements"].as_i64(), v["vat_accounts"]["input"].as_str()), (Some(1), Some("VAT-IN")));
    let labels: Vec<&str> = v["periods"].as_array().unwrap().iter().map(|x| x["period"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Q1", "Q2", "Q3", "Q4", "H1", "H2"]);
    let (_, vh) = get("/ledger/vat?year=2026&entity=home", &me);
    assert_eq!(vh["periods"][0]["output_tax"].as_i64(), Some(0));
    for q in ["year=26", "year=1999", "year=", "year=2026&entity=nope"] {
        assert_eq!(get(&format!("/ledger/vat?{q}"), &me).0, 400, "{q}");
    }

    // ── 정합성 검사: 지금은 통과
    let (_, discard) = get("/ledger/txns?state=draft", &me);
    let d = &discard[0];
    post("/ledger/draft/discard", json!({"id": d["id"], "expected_version": d["version"], "reason": "시험"}), &me);
    assert_eq!(post("/ledger/lock", json!({"month": "2026-01"}), &me).0, 200);
    let (st, ok) = get("/ledger/integrity", &bot);
    assert_eq!((st, ok["ok"].as_bool(), ok["posted"].as_i64(), ok["locked_months"].as_i64()), (200, Some(true), Some(7), Some(1)), "{ok}");
    // 트리거를 끈 채 잠긴 달 거래를 바꾸면(합은 그대로) 체크섬이 어긋난다
    let t1id = id(&t1);
    db.admin(&format!(
        "set session_replication_role = replica; update ledger.lines set amount = amount * 2 where txn_id = {t1id} and account_id in \
         (select id from ledger.accounts where code in ('BANK-A', 'INC.SALES', 'VAT-OUT'))"
    ));
    let (_, drift) = get("/ledger/integrity", &me);
    assert_eq!((drift["ok"].as_bool(), drift["failed"].clone()), (Some(false), json!(["locked_drift"])), "{drift}");
    assert_eq!(drift["checks"]["locked_drift"]["detail"], json!(["2026-01"]));
    // 한 줄만 바꾸면 거래와 전체 합이 어긋난다. 영수증 핀이 빠져도 잡는다
    db.admin(&format!(
        "set session_replication_role = replica; update ledger.lines set amount = amount + 1 where txn_id = {} and n = 1",
        id(&t3)
    ));
    let (st, withr) =
        post("/ledger/receipt", json!({"txn_id": id(&t2), "name": "r.pdf", "mime": "application/pdf", "hex": "255044462d"}), &bot);
    assert_eq!(st, 200, "{withr}");
    db.admin("set session_replication_role = replica; delete from core.file_pins");
    let (_, broken) = get("/ledger/integrity", &me);
    assert_eq!(broken["failed"], json!(["locked_drift", "receipts_unpinned", "total", "unbalanced"]), "{broken}");
    assert_eq!(
        (broken["checks"]["unbalanced"]["detail"].clone(), broken["checks"]["total"]["detail"].as_i64()),
        (json!([id(&t3)]), Some(1))
    );
}

/// 확정 거래 고치기(`/ledger/redo`)와 기초 잔액 맞추기(`/ledger/opening`), 통장 잔액 목록(`/ledger/balances`). 화면(L3)이 쓴다.
#[test]
fn ledger_redo_and_opening_balance() {
    let db = TestDb::migrated("ledger_redo");
    let tmp = Tmp::new("ledger_redo");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let bot = make(&db, 2, "mybot", &["read", "work", "ledger"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let id = |v: &Value| v["id"].as_i64().unwrap();
    let ver = |v: &Value| v["version"].as_i64().unwrap();

    assert_eq!(post("/ledger/entity", json!({"code": "home", "name": "가구", "kind": "household"}), &me).0, 200);
    for (code, ty) in [("BANK-A", "asset"), ("CARD-H", "liability"), ("EXP.MIGRATE.HOLD", "expense"), ("EXP.FOOD", "expense")] {
        assert_eq!(post("/ledger/account", json!({"code": code, "name": code, "type": ty}), &me).0, 200);
    }
    // 이관처럼 보류 계정에 잡힌 확정 거래(검토 필요)
    let (_, d) = post(
        "/ledger/draft",
        json!({"date": "2026-03-04", "time": "12:10", "account": "BANK-A", "category": "EXP.MIGRATE.HOLD", "amount": -9000,
               "entity": "home", "memo": "점심", "counterparty": "식당", "review": "needs_review"}),
        &me,
    );
    assert_eq!(post("/ledger/post", json!({"ids": [id(&d)]}), &me).0, 200);
    let (_, held) = get(&format!("/ledger/txn?id={}", id(&d)), &me);
    assert_eq!(held["review"].as_str(), Some("needs_review"));

    // ── 고치기는 소유자만, 판이 맞아야 한다
    let fix = json!({"id": id(&held), "expected_version": ver(&held), "account": "BANK-A", "category": "EXP.FOOD", "amount": -9000, "entity": "home"});
    assert_eq!(err(&post("/ledger/redo", fix.clone(), &bot).1), Some("token_scope"));
    let mut stale = fix.clone();
    stale["expected_version"] = json!(ver(&held) + 5);
    assert_eq!(err(&post("/ledger/redo", stale, &me).1), Some("version_conflict"));
    let (st, done) = post("/ledger/redo", fix.clone(), &me);
    assert_eq!(st, 200, "{done}");
    let new = &done["txn"];
    assert_eq!(
        (new["state"].as_str(), new["review"].as_str(), new["source"].as_str()),
        (Some("posted"), Some("confirmed"), Some("adjust"))
    );
    assert_eq!(new["adjusts"].as_i64(), Some(id(&held)));
    // 날짜·시각·메모·거래처는 원 거래 값을 잇는다
    assert_eq!(
        (new["date"].as_str(), new["time"].as_str(), new["memo"].as_str(), new["counterparty"].as_str()),
        (Some("2026-03-04"), Some("12:10:00"), Some("점심"), Some("식당"))
    );
    let accts: Vec<_> = new["lines"].as_array().unwrap().iter().map(|l| l["account"].as_str().unwrap().to_owned()).collect();
    assert_eq!(accts, ["BANK-A", "EXP.FOOD"]);
    let (_, old) = get(&format!("/ledger/txn?id={}", id(&held)), &me);
    assert_eq!((old["state"].as_str(), old["void_reason"].as_str()), (Some("void"), Some("고쳐 다시 넣음")));
    // 이미 void 한 거래는 다시 고치지 못한다
    let mut again = fix.clone();
    again["expected_version"] = json!(ver(&old));
    assert_eq!(err(&post("/ledger/redo", again, &me).1), Some("not_posted"));
    // 줄을 안 주면 원 거래 줄 그대로, 메모만 바꾼다
    let (st, memo) =
        post("/ledger/redo", json!({"id": id(new), "expected_version": ver(new), "memo": "점심(팀)", "reason": "메모 정정"}), &me);
    assert_eq!(st, 200, "{memo}");
    assert_eq!((memo["txn"]["memo"].as_str(), memo["txn"]["lines"].as_array().unwrap().len()), (Some("점심(팀)"), 2));
    let (_, waiting) = get("/ledger/txns?waiting=1", &me);
    assert_eq!(waiting, json!([]), "검토 필요가 남지 않는다");

    // ── 기초 잔액: 장부 흐름 합(−9,000)과 통장에서 본 잔액(1,000,000)이 다르다 → 차이를 기초 잔액 거래로
    assert_eq!(
        err(&post("/ledger/opening", json!({"account": "BANK-A", "as_of": "2026-03-31", "balance": 1000000}), &bot).1),
        Some("token_scope")
    );
    assert_eq!(
        err(&post("/ledger/opening", json!({"account": "EXP.FOOD", "as_of": "2026-03-31", "balance": 1}), &me).1),
        Some("unknown_account")
    );
    assert_eq!(post("/ledger/opening", json!({"account": "BANK-A", "as_of": "2026-03-31", "balance": 1.5}), &me).0, 400);
    let (st, op) = post("/ledger/opening", json!({"account": "BANK-A", "as_of": "2026-03-31", "balance": 1000000}), &me);
    assert_eq!(st, 200, "{op}");
    assert_eq!((op["before"].as_i64(), op["diff"].as_i64()), (Some(-9000), Some(1009000)));
    assert_eq!(op["txn"]["date"].as_str(), Some("2026-03-03"), "첫 거래 전날");
    let lines: Vec<_> = op["txn"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["account"].as_str().unwrap().to_owned(), l["amount"].as_i64().unwrap()))
        .collect();
    assert_eq!(lines, [("BANK-A".to_owned(), 1009000), ("EQ.OPENING".to_owned(), -1009000)]);
    // 다시 맞춰도 차이가 0 이면 거래를 더 만들지 않는다. 잔액이 바뀌면 같은 날에 차이만 더한다
    let (_, same) = post("/ledger/opening", json!({"account": "BANK-A", "as_of": "2026-03-31", "balance": 1000000}), &me);
    assert_eq!((same["diff"].as_i64(), same["txn"].clone()), (Some(0), Value::Null));
    let (_, more) = post("/ledger/opening", json!({"account": "BANK-A", "as_of": "2026-03-31", "balance": 1000500}), &me);
    assert_eq!((more["diff"].as_i64(), more["txn"]["date"].as_str()), (Some(500), Some("2026-03-03")));
    // 부채(카드)는 갚을 돈을 + 로 적는다: 장부 0, 카드값 30,000 → 카드 줄 −30,000
    let (_, card) = post("/ledger/opening", json!({"account": "CARD-H", "as_of": "2026-03-31", "balance": 30000}), &me);
    assert_eq!(card["txn"]["lines"][0]["amount"].as_i64(), Some(-30000), "{card}");
    assert_eq!(card["txn"]["date"].as_str(), Some("2026-03-30"), "거래가 없으면 확인 날 전날");

    let (st, bal) = get("/ledger/balances", &me);
    assert_eq!(st, 200, "{bal}");
    let row = |code: &str| bal.as_array().unwrap().iter().find(|r| r["code"] == code).unwrap().clone();
    assert_eq!(row("BANK-A")["checked"], json!({"as_of": "2026-03-31", "balance": 1000500, "ledger": 1000500}));
    assert_eq!(row("BANK-A")["now"].as_i64(), Some(1000500));
    assert_eq!(row("CARD-H")["checked"]["ledger"].as_i64(), Some(30000));
    assert!(bal.as_array().unwrap().iter().all(|r| r["type"] == "asset" || r["type"] == "liability"));
    assert_eq!(get("/ledger/balances", &bot).0, 200);
    let (_, integ) = get("/ledger/integrity", &me);
    assert_eq!(integ["ok"], json!(true), "{integ}");
}

/// 검토 묶음(`/ledger/review-groups`)과 한 번에 고치기(`/ledger/reclass`), 거래처 규칙(`/ledger/rule`·`/ledger/rules`).
/// 규칙은 제안만 한다: 묶음에 rule 로 실리고, 거래는 reclass 를 불러야 바뀐다.
#[test]
fn ledger_review_groups_reclass_and_rules() {
    let db = TestDb::migrated("ledger_reclass");
    let tmp = Tmp::new("ledger_reclass");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let bot = make(&db, 2, "mybot", &["read", "work", "ledger"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);

    for (code, kind) in [("household", "household"), ("business", "business")] {
        assert_eq!(post("/ledger/entity", json!({"code": code, "name": code, "kind": kind}), &me).0, 200);
    }
    for (code, ty) in [
        ("BANK-A", "asset"),
        ("EXP.SUBS.SAAS", "expense"),
        ("EXP.UNK.MERCHANT", "expense"),
        ("EXP.FOOD", "expense"),
        ("EXP.MIGRATE.HOLD", "expense"),
    ] {
        assert_eq!(post("/ledger/account", json!({"code": code, "name": code, "type": ty}), &me).0, 200);
    }
    // 이관처럼 확정 + 검토 필요로 넣는다
    let put = |date: &str, cp: &str, cat: &str, amount: i64, entity: Option<&str>| -> (i64, i64) {
        let mut b =
            json!({"date": date, "account": "BANK-A", "category": cat, "amount": amount, "counterparty": cp, "review": "needs_review"});
        if let Some(e) = entity {
            b["entity"] = json!(e);
        }
        let (st, d) = post("/ledger/draft", b, &me);
        assert_eq!(st, 200, "{d}");
        let (st, p) = post("/ledger/post", json!({"ids": [d["id"]]}), &me);
        assert_eq!(st, 200, "{p}");
        let (_, t) = get(&format!("/ledger/txn?id={}", d["id"]), &me);
        (t["id"].as_i64().unwrap(), t["version"].as_i64().unwrap())
    };
    let s1 = put("2026-01-05", "OBSIDIAN", "EXP.SUBS.SAAS", -5000, None);
    let s2 = put("2026-02-05", "OBSIDIAN", "EXP.SUBS.SAAS", -5000, None);
    let m1 = put("2026-01-07", "온마켓", "EXP.UNK.MERCHANT", -12000, Some("household"));
    let g1 = put("2026-01-08", "토스페이", "EXP.UNK.MERCHANT", -3000, Some("household"));
    let g2 = put("2026-01-09", "토스페이", "EXP.UNK.MERCHANT", -3000, Some("household"));
    let _held = put("2026-01-10", "어딘가", "EXP.MIGRATE.HOLD", -100, Some("household"));

    // ── 묶음: 결제 통로(토스페이)와 이관 보류는 묶지 않는다. 큰 묶음부터
    assert_eq!(err(&get("/ledger/review-groups", &bot).1), None, "읽기는 ledger 범위");
    let (st, groups) = get("/ledger/review-groups", &me);
    assert_eq!(st, 200, "{groups}");
    let gs = groups.as_array().unwrap();
    let names: Vec<_> = gs.iter().map(|g| (g["counterparty"].as_str().unwrap(), g["n"].as_i64().unwrap())).collect();
    assert_eq!(names, [("OBSIDIAN", 2), ("온마켓", 1)]);
    assert_eq!((gs[0]["side"].as_str(), gs[0]["total"].as_i64(), gs[0]["rule"].clone()), (Some("out"), Some(-10000), Value::Null));
    let items = |ts: &[(i64, i64)]| json!(ts.iter().map(|(i, v)| json!({"id": i, "version": v})).collect::<Vec<_>>());

    // ── 고치기는 소유자만. 결제 통로 이름은 규칙이 되지 않는다
    let fix = json!({"items": items(&[s1, s2]), "entity": "business", "pattern": "obsidian"});
    assert_eq!(err(&post("/ledger/reclass", fix.clone(), &bot).1), Some("token_scope"));
    assert_eq!(
        err(&post("/ledger/rule", json!({"pattern": "토스페이", "side": "out", "account": "EXP.FOOD"}), &me).1),
        Some("gateway_rule")
    );
    // 판이 하나라도 틀리면 하나도 안 바뀐다
    let mut stale = fix.clone();
    stale["items"][1]["version"] = json!(s2.1 + 3);
    assert_eq!(err(&post("/ledger/reclass", stale, &me).1), Some("version_conflict"));
    let (_, still) = get(&format!("/ledger/txn?id={}", s1.0), &me);
    assert_eq!(still["state"].as_str(), Some("posted"));
    // 주체만 바꾸고 규칙을 남긴다: 원 거래는 void, 고친 거래는 검토 끝
    let (st, done) = post("/ledger/reclass", fix, &me);
    assert_eq!(st, 200, "{done}");
    assert_eq!((done["changed"].as_i64(), done["confirmed"].as_i64()), (Some(2), Some(0)));
    assert_eq!(
        (done["rule"]["pattern"].as_str(), done["rule"]["entity"].as_str(), done["rule"]["account"].clone()),
        (Some("obsidian"), Some("business"), Value::Null)
    );
    let (_, old) = get(&format!("/ledger/txn?id={}", s1.0), &me);
    assert_eq!((old["state"].as_str(), old["void_reason"].as_str()), (Some("void"), Some("검토 묶음에서 고침")));
    let (_, txns) = get("/ledger/txns?state=posted&account=EXP.SUBS.SAAS", &me);
    let fixed: Vec<_> = txns.as_array().unwrap().iter().map(|t| (t["review"].as_str(), t["lines"][1]["entity"].as_str())).collect();
    assert_eq!(fixed, [(Some("confirmed"), Some("business")), (Some("confirmed"), Some("business"))]);

    // ── 같은 거래처의 새 거래에는 규칙이 제안으로만 붙는다(거래는 그대로 검토 필요)
    let s3 = put("2026-03-05", "OBSIDIAN MD", "EXP.SUBS.SAAS", -5000, None);
    let (_, groups) = get("/ledger/review-groups", &me);
    let g = groups.as_array().unwrap().iter().find(|g| g["counterparty"] == "OBSIDIAN MD").unwrap().clone();
    assert_eq!((g["rule"]["pattern"].as_str(), g["rule"]["entity"].as_str()), (Some("obsidian"), Some("business")));
    let (_, t3) = get(&format!("/ledger/txn?id={}", s3.0), &me);
    assert_eq!((t3["review"].as_str(), t3["lines"][1].get("entity")), (Some("needs_review"), None));
    // 들어온 돈에는 나간 돈 규칙이 붙지 않는다
    put("2026-03-06", "OBSIDIAN", "EXP.SUBS.SAAS", 5000, None);
    let (_, groups) = get("/ledger/review-groups", &me);
    let inn = groups.as_array().unwrap().iter().find(|g| g["side"] == "in").unwrap().clone();
    assert_eq!(inn["rule"], Value::Null);

    // ── 바꿀 것이 없으면 「맞아요」만: void 없이 검토 끝
    let (st, ok) = post("/ledger/reclass", json!({"items": items(&[m1])}), &me);
    assert_eq!((st, ok["changed"].as_i64(), ok["confirmed"].as_i64()), (200, Some(0), Some(1)), "{ok}");
    let (_, m) = get(&format!("/ledger/txn?id={}", m1.0), &me);
    assert_eq!((m["state"].as_str(), m["review"].as_str()), (Some("posted"), Some("confirmed")));
    // 검토가 끝난 거래는 다시 묶음으로 못 고친다
    let (_, m) = get(&format!("/ledger/txn?id={}", m1.0), &me);
    let again = json!({"items": [{"id": m1.0, "version": m["version"]}], "account": "EXP.FOOD"});
    assert_eq!(err(&post("/ledger/reclass", again, &me).1), Some("not_waiting"));
    // 계정을 바꾸고 주체는 비운다(빈 글)
    let (st, out) = post("/ledger/reclass", json!({"items": items(&[g1, g2]), "account": "EXP.FOOD", "entity": ""}), &me);
    assert_eq!((st, out["changed"].as_i64()), (200, Some(2)), "{out}");
    let (_, food) = get("/ledger/txns?state=posted&account=EXP.FOOD", &me);
    assert!(food.as_array().unwrap().iter().all(|t| t["lines"][1].get("entity").is_none()), "{food}");
    // 보류 계정으로는 고치지 않는다
    let (_, groups) = get("/ledger/review-groups", &me);
    let left = groups.as_array().unwrap()[0]["items"][0].clone();
    assert_eq!(err(&post("/ledger/reclass", json!({"items": [left], "account": "EXP.MIGRATE.HOLD"}), &me).1), Some("invalid_change"));

    // ── 규칙 목록과 보관
    let (_, rules) = get("/ledger/rules", &me);
    assert_eq!(rules.as_array().unwrap().len(), 1, "{rules}");
    let (st, gone) = post("/ledger/rule", json!({"pattern": "OBSIDIAN", "side": "out", "archived": true}), &me);
    assert_eq!((st, gone["archived"].as_bool()), (200, Some(true)), "{gone}");
    assert_eq!(get("/ledger/rules", &me).1, json!([]));
    assert_eq!(err(&post("/ledger/rule", json!({"pattern": "OBSIDIAN", "side": "out", "archived": true}), &me).1), Some("not_found"));
    let (_, integ) = get("/ledger/integrity", &me);
    assert_eq!(integ["ok"], json!(true), "{integ}");
}

/// 받은 내역(마이그레이션 085). ledger_inbox 범위 봇은 `POST /ledger/inbox` 하나만 쓰고, 응답에는 받은 수만 있다.
/// 소유자가 결제수단을 계정에 잇고, 규칙 제안이나 고른 분류로 확정할 때 거래가 생긴다. 이관 거래는 「확인 못 함」으로 끝낼 수 있다.
#[test]
fn ledger_inbox_and_unverified() {
    let db = TestDb::migrated("ledger_inbox");
    let tmp = Tmp::new("ledger_inbox");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["boxbot", "mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let inbox = make(&db, 2, "boxbot", &["ledger_inbox"]);
    let bot = make(&db, 3, "mybot", &["read", "work", "ledger"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);

    for (code, ty) in
        [("CARD-H", "liability"), ("BANK-T", "asset"), ("EXP.FOOD", "expense"), ("EXP.CAFE", "expense"), ("INC.ETC", "income")]
    {
        assert_eq!(post("/ledger/account", json!({"code": code, "name": code, "type": ty}), &me).0, 200);
    }
    assert_eq!(post("/ledger/entity", json!({"code": "home", "name": "집", "kind": "household"}), &me).0, 200);
    assert_eq!(post("/ledger/rule", json!({"pattern": "스타벅스", "side": "out", "account": "EXP.CAFE", "entity": "home"}), &me).0, 200);

    // ── 범위: ledger_inbox 는 넣기만. 장부 읽기·초안·받은 내역 보기는 안 된다. ledger 봇도 넣기는 못 한다
    for path in ["/ledger/txns", "/ledger/accounts", "/ledger/inbox", "/ledger/rules"] {
        assert_eq!(err(&get(path, &inbox).1), Some("token_scope"), "{path}");
    }
    let draft = json!({"date": "2026-11-03", "account": "CARD-H", "category": "EXP.FOOD", "amount": -1});
    assert_eq!(err(&post("/ledger/draft", draft, &inbox).1), Some("token_scope"));
    assert_eq!(err(&get("/ledger/inbox", &bot).1), Some("token_scope"), "받은 내역은 소유자만 본다");
    let one = json!({"items": [{"date": "2026-11-03", "amount": -1, "instrument": "x"}]});
    assert_eq!(err(&post("/ledger/inbox", one, &bot).1), Some("token_scope"));
    assert_eq!(err(&api.post("/ledger/inbox", &json!({"actor": "boxbot", "items": []})).1), Some("token_required"));

    // ── 넣기: 같은 값 두 줄(같은 날 같은 커피 두 잔)은 둘 다 받고, 같은 묶음을 다시 보내면 하나도 더 받지 않는다
    let items = json!([
        {"date": "2026-11-03", "time": "08:30", "amount": -4500, "counterparty": "(주)스타벅스커피코리아", "instrument": "현대카드(0000)", "kind": "정상"},
        {"date": "2026-11-03", "time": "08:30", "amount": -4500, "counterparty": "(주)스타벅스커피코리아", "instrument": "현대카드(0000)"},
        {"date": "2026-11-04", "amount": -12000, "counterparty": "김밥집", "instrument": "현대카드(0000)", "category": "식비"},
        {"date": "2026-11-05", "amount": 5, "counterparty": "카드 캐시백", "instrument": "토스뱅크 통장"},
        {"date": "2026-11-06", "amount": -9900, "counterparty": "구독", "instrument": "새카드(1111)", "ref": "A123"}
    ]);
    let (st, got) = post("/ledger/inbox", json!({"items": items.clone()}), &inbox);
    assert_eq!((st, got.clone()), (200, json!({"received": 5, "same": 0})), "{got}");
    assert_eq!(post("/ledger/inbox", json!({"items": items}), &inbox).1, json!({"received": 0, "same": 5}));
    // ref 가 같으면 다른 값이어도 같은 줄이다
    let (_, again) = post(
        "/ledger/inbox",
        json!({"items": [{"date": "2026-11-07", "amount": -1, "instrument": "새카드(1111)", "ref": "A123"}]}),
        &inbox,
    );
    assert_eq!(again, json!({"received": 0, "same": 1}));
    for bad in [
        json!({"items": [{"date": "2026-11-31", "amount": -1, "instrument": "x"}]}),
        json!({"items": [{"date": "2026-11-03", "amount": 0, "instrument": "x"}]}),
        json!({"items": [{"date": "2026-11-03", "amount": -1}]}),
        json!({"items": [{"date": "2026-11-03", "amount": -1, "instrument": "x", "card_no": "1234"}]}),
        json!({"items": [{"date": "2026-11-03", "amount": "-1", "instrument": "x"}]}),
    ] {
        let (st, body) = post("/ledger/inbox", bad.clone(), &inbox);
        assert_eq!((st, err(&body)), (400, Some("invalid_change")), "{bad}");
    }
    assert_eq!(post("/ledger/inbox", json!({"items": vec![json!({}); 201]}), &inbox).0, 400);

    // ── 목록: 결제수단을 모르면 계정이 없고 unknown 에 모인다. 규칙에 맞으면 제안이 붙는다
    let (st, list) = get("/ledger/inbox", &me);
    assert_eq!(st, 200, "{list}");
    assert_eq!(list["waiting"], json!(5));
    assert_eq!(
        list["unknown"],
        json!([{"label": "현대카드(0000)", "count": 3}, {"label": "새카드(1111)", "count": 1}, {"label": "토스뱅크 통장", "count": 1}])
    );
    let rows = list["rows"].as_array().unwrap().clone();
    assert_eq!(rows[0]["suggest"]["account"], "EXP.CAFE", "{}", rows[0]);
    assert_eq!((rows[0].get("account"), rows[2].get("suggest")), (None, None));
    let key = |r: &Value| json!({"import_id": r["import_id"], "row_no": r["row_no"]});

    // 결제수단을 잇기 전에는 확정할 수 없다. 잇기는 소유자만, 통장·카드 계정만
    let (st, body) = post("/ledger/inbox/accept", json!({"rows": [key(&rows[0])]}), &me);
    assert_eq!((st, err(&body)), (409, Some("unknown_instrument")));
    assert_eq!(err(&post("/ledger/instrument", json!({"label": "현대카드(0000)", "account": "CARD-H"}), &bot).1), Some("token_scope"));
    assert_eq!(err(&post("/ledger/instrument", json!({"label": "x", "account": "EXP.FOOD"}), &me).1), Some("invalid_change"));
    for (label, acc) in [("현대카드(0000)", "CARD-H"), ("토스뱅크 통장", "BANK-T")] {
        let (st, body) = post("/ledger/instrument", json!({"label": label, "account": acc}), &me);
        assert_eq!(st, 200, "{body}");
    }

    // ── 확정: 규칙이 있으면 분류를 안 줘도 된다. 규칙이 없으면 no_category
    let (st, body) = post("/ledger/inbox/accept", json!({"rows": [key(&rows[0]), key(&rows[1])]}), &bot);
    assert_eq!((st, err(&body)), (403, Some("token_scope")));
    let (st, done) = post("/ledger/inbox/accept", json!({"rows": [key(&rows[0]), key(&rows[1])]}), &me);
    assert_eq!(st, 200, "{done}");
    let ids = done["posted"].as_array().unwrap().clone();
    assert_eq!(ids.len(), 2);
    let (_, t) = get(&format!("/ledger/txn?id={}", ids[0]), &me);
    assert_eq!(
        (
            t["state"].as_str(),
            t["source"].as_str(),
            t["review"].as_str(),
            t["lines"][0]["account"].as_str(),
            t["lines"][1]["account"].as_str()
        ),
        (Some("posted"), Some("import"), Some("confirmed"), Some("CARD-H"), Some("EXP.CAFE")),
        "{t}"
    );
    assert_eq!((t["lines"][1]["entity"].as_str(), t["lines"][0]["amount"].as_i64()), (Some("home"), Some(-4500)));
    assert_eq!(err(&post("/ledger/inbox/accept", json!({"rows": [key(&rows[0])]}), &me).1), Some("not_waiting"));
    assert_eq!(err(&post("/ledger/inbox/accept", json!({"rows": [key(&rows[2])]}), &me).1), Some("no_category"));
    // 고른 분류로 확정하고 규칙으로 남긴다
    let (st, done) = post("/ledger/inbox/accept", json!({"rows": [key(&rows[2])], "category": "EXP.FOOD", "pattern": "김밥"}), &me);
    assert_eq!((st, done["rule"]["pattern"].as_str(), done["rule"]["account"].as_str()), (200, Some("김밥"), Some("EXP.FOOD")), "{done}");

    // ── 장부에 이미 있는 거래: 같은 계정·같은 금액·날짜 ±1일이 same 에 뜬다. 이어 두거나 버린다
    let (_, d) = post("/ledger/draft", json!({"date": "2026-11-04", "account": "BANK-T", "category": "INC.ETC", "amount": 5}), &me);
    assert_eq!(post("/ledger/post", json!({"ids": [d["id"]]}), &me).0, 200);
    let (_, list) = get("/ledger/inbox", &me);
    let rows = list["rows"].as_array().unwrap().clone();
    assert_eq!(rows.len(), 2, "{list}");
    let cash = rows.iter().find(|r| r["instrument"] == "토스뱅크 통장").unwrap();
    assert_eq!(cash["same"], json!([d["id"]]));
    let (st, body) = post("/ledger/inbox/skip", json!({"rows": [key(cash)], "as": "matched", "txn": d["id"]}), &me);
    assert_eq!((st, body["matched"].as_i64()), (200, Some(1)), "{body}");
    let sub = rows.iter().find(|r| r["instrument"] == "새카드(1111)").unwrap();
    assert_eq!(err(&post("/ledger/inbox/skip", json!({"rows": [key(sub)], "as": "ignored"}), &me).1), Some("invalid_change"));
    let (st, body) = post("/ledger/inbox/skip", json!({"rows": [key(sub)], "as": "ignored", "reason": "시험"}), &me);
    assert_eq!((st, body["ignored"].as_i64()), (200, Some(1)), "{body}");
    assert_eq!(get("/ledger/inbox", &me).1["waiting"], json!(0));

    // ── 확인 못 함: 이관 거래만. 검토 대기에서 빠진다
    let migrated = |amount: i64| {
        let body = json!({"date": "2026-10-01", "account": "BANK-T", "category": "EXP.FOOD", "amount": amount, "counterparty": "옛 가게",
                          "review": "needs_review", "source": "migrate"});
        let (_, d) = post("/ledger/draft", body, &me);
        assert_eq!(post("/ledger/post", json!({"ids": [d["id"]]}), &me).0, 200);
        let (_, t) = get(&format!("/ledger/txn?id={}", d["id"]), &me);
        json!({"id": t["id"], "version": t["version"]})
    };
    let (a, b) = (migrated(-100), migrated(-200));
    let (st, out) = post("/ledger/reclass", json!({"items": [a, b], "unverified": true}), &me);
    assert_eq!((st, out["unverified"].as_i64()), (200, Some(2)), "{out}");
    let (_, t) = get(&format!("/ledger/txn?id={}", a["id"]), &me);
    assert_eq!((t["review"].as_str(), t["state"].as_str()), (Some("unverified"), Some("posted")));
    assert_eq!(get("/ledger/txns?waiting=1", &me).1, json!([]));
    let mixed = json!({"items": [{"id": t["id"], "version": t["version"]}], "unverified": true, "account": "EXP.CAFE"});
    assert_eq!(err(&post("/ledger/reclass", mixed, &me).1), Some("invalid_change"));
    // 새로 받은 거래에는 쓰지 않는다
    let (_, imported) = get(&format!("/ledger/txn?id={}", ids[0]), &me);
    let (st, body) = post("/ledger/review", json!({"id": ids[0], "expected_version": imported["version"], "review": "unverified"}), &me);
    assert_eq!((st, err(&body)), (409, Some("not_migrated")));
    let (_, integ) = get("/ledger/integrity", &me);
    assert_eq!(integ["ok"], json!(true), "{integ}");
}

/// 장부를 맡은 봇(마이그레이션 090, ledger_owner 범위). 주인 토큰을 빌리지 않고 받은 내역 확정·결제수단·기초 잔액·잠금을
/// 자기 이름으로 한다. void·잠금 풀기·자동 확정 취소는 여전히 주인만 한다.
#[test]
fn ledger_owner_bot() {
    let db = TestDb::migrated("ledger_keeper");
    let tmp = Tmp::new("ledger_keeper");
    let conf =
        common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["boxbot", "keeper", "mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let inbox = make(&db, 2, "boxbot", &["ledger_inbox"]);
    let keeper = make(&db, 3, "keeper", &["read", "ledger_owner"]);
    let bot = make(&db, 4, "mybot", &["read", "ledger"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);

    // 계정 만들기, 결제수단 잇기, 장부 읽기(ledger 를 품는다)
    for (code, ty) in [("CARD-H", "liability"), ("BANK-T", "asset"), ("EXP.FOOD", "expense")] {
        let (st, body) = post("/ledger/account", json!({"code": code, "name": code, "type": ty}), &keeper);
        assert_eq!(st, 200, "{body}");
    }
    assert_eq!(post("/ledger/instrument", json!({"label": "현대카드(0000)", "account": "CARD-H"}), &keeper).0, 200);
    assert_eq!(get("/ledger/accounts", &keeper).0, 200);
    // ledger 봇은 여전히 못 한다
    assert_eq!(err(&post("/ledger/account", json!({"code": "X", "name": "X", "type": "expense"}), &bot).1), Some("token_scope"));
    assert_eq!(err(&get("/ledger/inbox", &bot).1), Some("token_scope"));

    // 받은 내역을 보고 확정한다. 기록에는 keeper 가 남는다
    let one = json!({"items": [{"date": "2026-11-03", "amount": -4500, "counterparty": "김밥집", "instrument": "현대카드(0000)"}]});
    assert_eq!(post("/ledger/inbox", one, &inbox).0, 200);
    let (st, list) = get("/ledger/inbox", &keeper);
    assert_eq!(st, 200, "{list}");
    let r = &list["rows"][0];
    let (st, got) = post(
        "/ledger/inbox/accept",
        json!({"rows": [{"import_id": r["import_id"], "row_no": r["row_no"]}], "category": "EXP.FOOD"}),
        &keeper,
    );
    assert_eq!(st, 200, "{got}");
    let txn = got["posted"][0].as_i64().unwrap();
    let (_, t) = get(&format!("/ledger/txn?id={txn}"), &keeper);
    assert_eq!(
        (t["state"].as_str(), t["actor"].as_str(), t["posted_by"].as_str()),
        (Some("posted"), Some("keeper"), Some("keeper")),
        "{t}"
    );

    // 기초 잔액과 잠금도 한다
    let (st, body) = post("/ledger/opening", json!({"account": "BANK-T", "as_of": "2026-11-30", "balance": 1000}), &keeper);
    assert_eq!(st, 200, "{body}");
    let (st, body) = post("/ledger/lock", json!({"month": "2026-11"}), &keeper);
    assert_eq!(st, 200, "{body}");

    // 되돌리기 어려운 것은 주인만: 잠금 풀기, void
    assert_eq!(err(&post("/ledger/unlock", json!({"month": "2026-11", "reason": "x"}), &keeper).1), Some("token_scope"));
    assert_eq!(
        err(&post("/ledger/void", json!({"id": txn, "expected_version": t["version"], "reason": "x"}), &keeper).1),
        Some("token_scope")
    );
    assert_eq!(post("/ledger/unlock", json!({"month": "2026-11", "reason": "시험"}), &me).0, 200);
    // 토큰 없이는 안 된다
    assert_eq!(err(&api.post("/ledger/lock", &json!({"actor": "keeper", "month": "2026-11"})).1), Some("token_required"));
}

/// 받은 내역 자동 확정(마이그레이션 089). 거래처 규칙 → 분류 짝 → 같은 이름 계정 순서로 분류를 정하고, 예외(결제수단 모름·마감한 달·
/// 분류 못 정함·결제 통로·큰 금액)는 남긴다. 단추 한 번(expect 건수)으로 확정하고, 묶음째 취소하면 받은 줄이 다시 기다린다.
#[test]
fn ledger_inbox_auto_and_undo() {
    let db = TestDb::migrated("ledger_inbox_auto");
    let tmp = Tmp::new("ledger_inbox_auto");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["boxbot", "mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let inbox = make(&db, 2, "boxbot", &["ledger_inbox"]);
    let bot = make(&db, 3, "mybot", &["read", "work", "ledger"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);

    for (code, name, ty) in [
        ("CARD-H", "현대카드", "liability"),
        ("EXP.FOOD", "식비", "expense"),
        ("EXP.CAFE", "카페", "expense"),
        ("EXP.SHOP", "생활", "expense"),
        ("INC.CB", "캐시백", "income"),
    ] {
        assert_eq!(post("/ledger/account", json!({"code": code, "name": name, "type": ty}), &me).0, 200);
    }
    assert_eq!(post("/ledger/entity", json!({"code": "home", "name": "집", "kind": "household"}), &me).0, 200);
    assert_eq!(post("/ledger/rule", json!({"pattern": "스타벅스", "side": "out", "account": "EXP.CAFE", "entity": "home"}), &me).0, 200);
    assert_eq!(post("/ledger/instrument", json!({"label": "현대카드(0000)", "account": "CARD-H"}), &me).0, 200);
    // 10월은 비어 있을 때 마감한다(그 달 받은 줄은 locked 로 남는다)
    let (st, body) = post("/ledger/lock", json!({"month": "2026-10"}), &me);
    assert_eq!(st, 200, "{body}");

    let card = "현대카드(0000)";
    let items = json!([
        {"date": "2026-11-03", "amount": -4500, "counterparty": "(주)스타벅스커피코리아", "instrument": card, "category": "카페/간식"},
        {"date": "2026-11-04", "amount": -12000, "counterparty": "김밥집", "instrument": card, "category": "식비"},
        {"date": "2026-11-05", "amount": 42, "counterparty": "카드 캐시백", "instrument": card, "category": "캐시백"},
        {"date": "2026-11-06", "amount": -8000, "counterparty": "동네 편의점", "instrument": card, "category": "편의점"},
        {"date": "2026-11-07", "amount": -500000, "counterparty": "큰 가게", "instrument": card, "category": "식비"},
        {"date": "2026-11-08", "amount": -3000, "counterparty": "네이버페이", "instrument": card, "category": "식비"},
        {"date": "2026-11-09", "amount": -1000, "counterparty": "어딘가", "instrument": "모르는카드", "category": "식비"},
        {"date": "2026-10-10", "amount": -2000, "counterparty": "김밥집", "instrument": card, "category": "식비"}
    ]);
    assert_eq!(post("/ledger/inbox", json!({"items": items}), &inbox).1, json!({"received": 8, "same": 0}));

    // ── 판단: 규칙, 같은 이름 계정(방향에 맞는 종류)은 자동. 나머지는 이유와 함께 남는다
    let (st, list) = get("/ledger/inbox", &me);
    assert_eq!(st, 200, "{list}");
    let plan = |list: &Value, cp: &str| list["rows"].as_array().unwrap().iter().find(|r| r["counterparty"] == cp).unwrap()["plan"].clone();
    assert_eq!(plan(&list, "(주)스타벅스커피코리아"), json!({"account": "EXP.CAFE", "entity": "home", "by": "rule"}));
    assert_eq!(plan(&list, "카드 캐시백"), json!({"account": "INC.CB", "by": "name"}));
    assert_eq!(plan(&list, "동네 편의점"), json!({"wait": "category"}));
    assert_eq!(plan(&list, "큰 가게"), json!({"account": "EXP.FOOD", "by": "name", "wait": "large"}));
    assert_eq!(plan(&list, "네이버페이")["wait"], "gateway");
    assert_eq!(plan(&list, "어딘가")["wait"], "instrument");
    let oct = list["rows"].as_array().unwrap().iter().find(|r| r["date"] == "2026-10-10").unwrap().clone();
    assert_eq!(oct["plan"]["wait"], "locked");
    assert_eq!((list["auto"].clone(), list["auto_max"].clone()), (json!(3), json!(300000)));
    assert_eq!(list["labels"], json!([{"label": "편의점", "side": "out", "count": 1}]));

    // ── 분류 짝: 소유자만. 짝을 지으면 다음 판단부터 자동이다
    let map = json!({"label": "편의점", "side": "out", "account": "EXP.SHOP", "entity": "home"});
    assert_eq!(err(&post("/ledger/category-map", map.clone(), &bot).1), Some("token_scope"));
    assert_eq!(
        err(&post("/ledger/category-map", json!({"label": "편의점", "side": "x", "account": "EXP.SHOP"}), &me).1),
        Some("invalid_change")
    );
    let (st, body) = post("/ledger/category-map", map, &me);
    assert_eq!((st, body.clone()), (200, json!({"label": "편의점", "side": "out", "account": "EXP.SHOP", "entity": "home"})), "{body}");
    let (_, list) = get("/ledger/inbox", &me);
    assert_eq!((plan(&list, "동네 편의점")["by"].clone(), list["auto"].clone()), (json!("map"), json!(4)));
    assert_eq!(list["maps"].as_array().map(Vec::len), Some(1));

    // ── 한 번에 확정: 화면이 본 수(expect)와 다르면 아무것도 안 한다. 봇은 못 한다
    assert_eq!(err(&post("/ledger/inbox/auto", json!({"expect": 4}), &bot).1), Some("token_scope"));
    let (st, body) = post("/ledger/inbox/auto", json!({"expect": 3}), &me);
    assert_eq!((st, err(&body)), (409, Some("version_conflict")), "{body}");
    assert_eq!(get("/ledger/inbox", &me).1["waiting"], json!(8));
    let (st, run1) = post("/ledger/inbox/auto", json!({"expect": 4}), &me);
    assert_eq!((st, run1["n"].clone(), run1["total"].clone()), (200, json!(4), json!(-24458)), "{run1}");
    let first = run1["posted"][0].clone();
    let (_, t) = get(&format!("/ledger/txn?id={first}"), &me);
    assert_eq!(
        (t["state"].as_str(), t["source"].as_str(), t["review"].as_str(), t["lines"][1]["account"].as_str()),
        (Some("posted"), Some("import"), Some("confirmed"), Some("EXP.CAFE")),
        "{t}"
    );
    let (_, list) = get("/ledger/inbox", &me);
    assert_eq!((list["waiting"].clone(), list["auto"].clone()), (json!(4), json!(0)));
    assert_eq!(list["runs"][0]["run"], run1["run"]);
    assert_eq!((list["runs"][0]["n"].clone(), list["runs"][0]["locked"].clone()), (json!(4), json!(false)));
    // 마감 검사는 이 달에 한 번에 확정한 거래 수와 아직 남은 받은 줄 수를 알려 준다(막지는 않는다)
    let (_, chk) = get("/ledger/lock-check?month=2026-11", &me);
    assert_eq!((chk["auto"].clone(), chk["inbox_new"].clone()), (json!(4), json!(3)), "{chk}");

    // ── 묶음 취소: 거래는 void, 받은 줄은 다시 기다린다. 두 번은 못 한다. 다시 확정하면 같은 열쇠로 새 거래가 생긴다
    assert_eq!(err(&post("/ledger/inbox/undo", json!({"run": run1["run"]}), &bot).1), Some("token_scope"));
    let (st, body) = post("/ledger/inbox/undo", json!({"run": run1["run"]}), &me);
    assert_eq!((st, body["undone"].clone()), (200, json!(4)), "{body}");
    assert_eq!(err(&post("/ledger/inbox/undo", json!({"run": run1["run"]}), &me).1), Some("not_waiting"));
    let (_, t) = get(&format!("/ledger/txn?id={first}"), &me);
    assert_eq!((t["state"].as_str(), t["void_reason"].as_str()), (Some("void"), Some("자동 확정 취소")), "{t}");
    let (_, list) = get("/ledger/inbox", &me);
    assert_eq!((list["waiting"].clone(), list["auto"].clone(), list["runs"].clone()), (json!(8), json!(4), json!([])));
    let (st, run2) = post("/ledger/inbox/auto", json!({"expect": 4}), &me);
    assert_eq!(st, 200, "{run2}");
    assert!(run2["posted"].as_array().unwrap().iter().all(|id| !run1["posted"].as_array().unwrap().contains(id)), "{run2}");

    // ── 그 뒤 고친 거래가 있으면 취소하지 않는다(run_changed). 마감한 달이면 트리거가 막는다(period_locked)
    let one = run2["posted"][3].clone();
    let (_, t) = get(&format!("/ledger/txn?id={one}"), &me);
    let (st, body) = post("/ledger/void", json!({"id": one, "expected_version": t["version"], "reason": "시험"}), &me);
    assert_eq!(st, 200, "{body}");
    let (st, body) = post("/ledger/inbox/undo", json!({"run": run2["run"]}), &me);
    assert_eq!((st, err(&body)), (409, Some("run_changed")), "{body}");
    let (_, list) = get("/ledger/inbox", &me);
    assert_eq!(list["waiting"], json!(4), "실패한 취소는 아무것도 바꾸지 않는다");

    let (_, d) = post("/ledger/draft", json!({"date": "2026-12-01", "account": "CARD-H", "category": "EXP.FOOD", "amount": -1}), &me);
    assert_eq!(post("/ledger/post", json!({"ids": [d["id"]]}), &me).0, 200);
    let (st, run3) = post("/ledger/inbox/auto", json!({"expect": 1}), &me);
    // 위에서 void 한 줄은 받은 줄이 drafted 로 남아 다시 확정되지 않는다. 남은 자동 확정 후보가 없으면 expect 와 달라 409
    assert_eq!((st, err(&run3)), (409, Some("version_conflict")), "{run3}");
    let (st, body) = post("/ledger/lock", json!({"month": "2026-11"}), &me);
    assert_eq!(st, 200, "{body}");
    let (_, list) = get("/ledger/inbox", &me);
    assert_eq!(list["runs"][0]["locked"], json!(true), "{list}");
}

/// 거래 찾기(`/ledger/find`): 거래처·메모·계정 이름·금액 글자, 기간, 계정, 금액 범위(부가세 줄 빼고), 상태, 잘림 표시.
#[test]
fn ledger_find_by_text_amount_period_and_account() {
    let db = TestDb::migrated("ledger_find");
    let tmp = Tmp::new("ledger_find");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let bot = make(&db, 2, "mybot", &["read", "work", "ledger"]);
    let reader = make(&db, 3, "mybot", &["read", "work"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    // 주소 칸의 한글은 %XX 로
    let enc = |s: &str| {
        s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()
    };

    for (code, name, ty) in [
        ("BANK-A", "생활 통장", "asset"),
        ("EXP.FOOD", "식비", "expense"),
        ("EXP.SAAS", "구독", "expense"),
        ("INC.SALES", "매출", "income"),
    ] {
        assert_eq!(post("/ledger/account", json!({"code": code, "name": name, "type": ty}), &me).0, 200);
    }
    assert_eq!(post("/ledger/account", json!({"code": "VAT-IN", "name": "부가세대급금", "type": "asset", "vat": "input"}), &me).0, 200);
    let put = |b: Value| -> i64 {
        let (st, d) = post("/ledger/draft", b, &me);
        assert_eq!(st, 200, "{d}");
        d["id"].as_i64().unwrap()
    };
    let t1 = put(
        json!({"date": "2026-01-05", "account": "BANK-A", "category": "EXP.FOOD", "amount": -12000, "counterparty": "동네 마트", "memo": "장보기"}),
    );
    let t2 = put(
        json!({"date": "2026-02-10", "account": "BANK-A", "category": "EXP.SAAS", "amount": -33000, "vat": 3000, "counterparty": "OBSIDIAN"}),
    );
    let t3 = put(
        json!({"date": "2026-03-01", "account": "BANK-A", "category": "INC.SALES", "amount": 1500000, "counterparty": "회사", "memo": "1월 급여"}),
    );
    let t4 = put(json!({"date": "2026-03-02", "account": "BANK-A", "category": "EXP.FOOD", "amount": -4500, "counterparty": "동네 마트"}));
    let (st, p) = post("/ledger/post", json!({"ids": [t2, t3, t4]}), &me);
    assert_eq!(st, 200, "{p}");
    let (_, v4) = get(&format!("/ledger/txn?id={t4}"), &me);
    let (st, vd) = post("/ledger/void", json!({"id": t4, "expected_version": v4["version"], "reason": "중복"}), &me);
    assert_eq!(st, 200, "{vd}");

    let ids = |path: &str| -> Vec<i64> {
        let (st, v) = get(path, &me);
        assert_eq!(st, 200, "{path}: {v}");
        v["rows"].as_array().unwrap().iter().map(|t| t["id"].as_i64().unwrap()).collect()
    };
    // 글자: 거래처, 대소문자 무시, 메모, 계정 이름. 새 날부터
    assert_eq!(ids(&format!("/ledger/find?q={}", enc("마트"))), [t4, t1]);
    assert_eq!(ids("/ledger/find?q=obsidian"), [t2]);
    assert_eq!(ids(&format!("/ledger/find?q={}", enc("급여"))), [t3]);
    assert_eq!(ids(&format!("/ledger/find?q={}", enc("식비"))), [t4, t1]);
    // 숫자만이면 금액도(쉼표 무시). 부가세 줄 금액으로는 찾지 않는다
    assert_eq!(ids("/ledger/find?q=12000"), [t1]);
    assert_eq!(ids(&format!("/ledger/find?q={}", enc("12,000"))), [t1]);
    assert_eq!(ids("/ledger/find?q=3000"), Vec::<i64>::new());
    // 기간(양 끝 포함), 계정, 상태
    assert_eq!(ids("/ledger/find?from=2026-02-01&to=2026-03-01"), [t3, t2]);
    assert_eq!(ids("/ledger/find?account=EXP.SAAS"), [t2]);
    assert_eq!(ids("/ledger/find?state=void"), [t4]);
    assert_eq!(ids("/ledger/find?state=draft"), [t1]);
    // 금액 범위: 줄 금액의 절댓값, 부가세 줄(3,000)은 빼고
    assert_eq!(ids("/ledger/find?min=3000&max=5000"), [t4]);
    assert_eq!(ids(&format!("/ledger/find?min={}", enc("10,000"))), [t3, t2, t1]);
    assert_eq!(ids(&format!("/ledger/find?q={}&min=10000", enc("마트"))), [t1]);
    // 잘림: limit 보다 많으면 more
    let (_, v) = get(&format!("/ledger/find?q={}&limit=1", enc("마트")), &me);
    assert_eq!((v["rows"].as_array().unwrap().len(), v["more"].as_bool()), (1, Some(true)), "{v}");
    let (_, v) = get(&format!("/ledger/find?q={}", enc("마트")), &me);
    assert_eq!(v["more"].as_bool(), Some(false), "{v}");
    // 줄·영수증을 목록과 같은 꼴로 싣는다
    let (_, v) = get("/ledger/find?q=obsidian", &me);
    assert_eq!(v["rows"][0]["lines"].as_array().map(Vec::len), Some(3), "{v}");
    // 틀린 칸은 400, 거름이 없어도 400
    for bad in [
        "/ledger/find",
        "/ledger/find?q=%20",
        "/ledger/find?from=2026-03-01&to=2026-02-01",
        "/ledger/find?from=2026-02-30",
        "/ledger/find?min=abc",
        "/ledger/find?min=-1",
        "/ledger/find?min=5000&max=10",
        "/ledger/find?state=x",
    ] {
        assert_eq!(get(bad, &me).0, 400, "{bad}");
    }
    // 읽기는 ledger 범위(봇도), read 토큰은 못 본다
    assert_eq!(get("/ledger/find?q=obsidian", &bot).0, 200);
    assert_eq!(err(&get("/ledger/find?q=obsidian", &reader).1), Some("token_scope"));
}

/// 바깥 문의 앱이 넣은 받은 내역(마이그레이션 127). API 가 이름표로 door 표시를 붙이고(본문의 door 는 버린다), 그 줄은 분류가 정해져도
/// 자동 확정에 들지 않고 주인이 하나씩 확정한다. 목록의 by 에 앱 이름표가 실린다. 앱 토큰(work, meal, ledger_inbox)은 넣기만 하고 읽지 못한다.
#[test]
fn ledger_inbox_from_an_app_waits_for_the_owner() {
    let db = TestDb::migrated("ledger_inbox_door");
    let tmp = Tmp::new("ledger_inbox_door");
    let table = |actor: &str| {
        let mut t = toml::Table::new();
        t.insert("actor".into(), s(actor));
        t
    };
    let mut mcp = table("claude-cloud");
    let mut apps = toml::Table::new();
    apps.insert("pickle".into(), toml::Value::Table(table("pickle")));
    mcp.insert("apps".into(), toml::Value::Table(apps));
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[
            ("engram_actors", strs(&["boxbot", "pickle", "claude-cloud", "user"])),
            ("owner_actor", s("user")),
            ("mcp", toml::Value::Table(mcp)),
        ],
    );
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let inbox = make(&db, 2, "boxbot", &["ledger_inbox"]);
    let app = make(&db, 3, "pickle", &["work", "meal", "ledger_inbox"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    for (code, name, ty) in [("CARD-H", "현대카드", "liability"), ("EXP.FOOD", "식비", "expense")] {
        assert_eq!(post("/ledger/account", json!({"code": code, "name": name, "type": ty}), &me).0, 200);
    }
    assert_eq!(post("/ledger/instrument", json!({"label": "현대카드(0000)", "account": "CARD-H"}), &me).0, 200);
    let row = |day: &str, cp: &str, amount: i64| json!({"date": day, "amount": amount, "counterparty": cp, "instrument": "현대카드(0000)", "category": "식비"});
    // 상자 봇이 door 를 붙여 보내도 바깥 이름표가 아니면 버린다(자동 확정 그대로). 앱이 door 를 빼거나 false 로 보내도 API 가 붙인다
    let (st, got) = post("/ledger/inbox", json!({"door": true, "items": [row("2026-11-04", "김밥집", -12000)]}), &inbox);
    assert_eq!((st, got), (200, json!({"received": 1, "same": 0})));
    let (st, got) = post("/ledger/inbox", json!({"door": false, "items": [row("2026-11-05", "분식집", -8000)]}), &app);
    assert_eq!((st, got), (200, json!({"received": 1, "same": 0})));
    assert_eq!(post("/ledger/inbox", json!({"items": [row("2026-11-05", "분식집", -8000)]}), &app).1, json!({"received": 0, "same": 1}));
    assert_eq!(post("/ledger/inbox", json!({"items": [row("2026-11-06", "국숫집", -7000)]}), &app).1, json!({"received": 1, "same": 0}));
    // 앱 토큰은 받은 내역도 장부도 읽지 못하고, 확정도 못 한다
    assert_eq!(err(&get("/ledger/inbox", &app).1), Some("token_scope"));
    assert_eq!(err(&get("/ledger/txns?waiting=1", &app).1), Some("token_scope"));
    assert_eq!(err(&post("/ledger/inbox/auto", json!({"expect": 1}), &app).1), Some("token_scope"));
    let (st, list) = get("/ledger/inbox", &me);
    assert_eq!(st, 200, "{list}");
    let rows = list["rows"].as_array().unwrap().clone();
    let at = |cp: &str| rows.iter().find(|r| r["counterparty"] == cp).unwrap().clone();
    assert_eq!((at("김밥집")["plan"].clone(), at("김밥집").get("by").cloned()), (json!({"account": "EXP.FOOD", "by": "name"}), None));
    assert_eq!(
        (at("분식집")["plan"].clone(), at("분식집")["by"].clone()),
        (json!({"account": "EXP.FOOD", "by": "name", "wait": "door"}), json!("pickle"))
    );
    assert_eq!((list["auto"].clone(), list["waiting"].clone()), (json!(1), json!(3)));
    let raw =
        db.scalar("select string_agg(coalesce(raw ->> 'door', '-'), ',' order by import_id, row_no) from ledger.import_rows").unwrap();
    assert_eq!(raw, "-,true,true");
    // 한 번에 확정은 상자 봇 줄만. 앱 줄은 주인이 하나씩 확정한다
    let (st, run) = post("/ledger/inbox/auto", json!({"expect": 1}), &me);
    assert_eq!((st, run["n"].clone()), (200, json!(1)), "{run}");
    let key = |r: &Value| json!({"import_id": r["import_id"], "row_no": r["row_no"]});
    let (st, done) = post("/ledger/inbox/accept", json!({"rows": [key(&at("분식집"))], "category": "EXP.FOOD"}), &me);
    assert_eq!(st, 200, "{done}");
    let (_, list) = get("/ledger/inbox", &me);
    assert_eq!((list["waiting"].clone(), list["rows"][0]["counterparty"].clone()), (json!(1), json!("국숫집")));
}

/// 회계를 따로 도는 서버로 옮긴 뒤(설정 `[registro]`): 받은 내역 넣기만 넘기고(누가, 바깥 문인지와 함께) 나머지 장부 길은 닫는다.
/// 못 넘기면 옛 장부에 대신 넣지 않는다.
#[test]
fn ledger_moved_hands_the_inbox_over() {
    use engram_testkit::fake::{Fake, Reply, Req};
    use std::sync::{Arc, Mutex};

    let db = TestDb::migrated("ledger_moved");
    let tmp = Tmp::new("ledger_moved");
    let seen: Arc<Mutex<Vec<Req>>> = Arc::default();
    let answer: Arc<Mutex<(u16, Value)>> = Arc::new(Mutex::new((200, json!({"received": 1, "same": 0, "secret": "x"}))));
    let (log, say) = (seen.clone(), answer.clone());
    let there = Fake::start(move |r| {
        log.lock().unwrap().push(r.clone());
        let (st, v) = say.lock().unwrap().clone();
        Some(Reply::json(st, &v))
    });
    let token = tmp.join("relay.token");
    std::fs::write(&token, "rgt_relay_test\n").unwrap();
    let mut to = toml::Table::new();
    to.insert("url".into(), s(&format!("http://127.0.0.1:{}", there.port)));
    to.insert("token_file".into(), s(token.to_str().unwrap()));
    let mut mcp = toml::Table::new();
    mcp.insert("actor".into(), s("claude-cloud"));
    let conf = common::conf(
        &tmp,
        "engram.toml",
        &[
            ("engram_actors", strs(&["boxbot", "keeper", "claude-cloud", "user"])),
            ("owner_actor", s("user")),
            ("mcp", toml::Value::Table(mcp)),
            ("registro", toml::Value::Table(to)),
        ],
    );
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let inbox = make(&db, 2, "boxbot", &["ledger_inbox"]);
    let app = make(&db, 3, "claude-cloud", &["work", "ledger_inbox"]);
    let keeper = make(&db, 4, "keeper", &["ledger_owner"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let rows = || db.scalar("select count(*) from ledger.import_rows").unwrap();

    // ── 읽기와 쓰기는 모두 닫힌다. 범위가 모자라면 그 까닭이 먼저다
    for path in ["/ledger/txns", "/ledger/pnl?from=2026-11&to=2026-11", "/ledger/inbox", "/ledger/integrity"] {
        let (st, body) = get(path, &me);
        assert_eq!((st, err(&body)), (410, Some("ledger_moved")), "{path}");
        assert!(body["next"].as_str().is_some_and(|n| n.contains("registro")), "{body}");
    }
    for path in ["/ledger/account", "/ledger/draft", "/ledger/inbox/accept", "/ledger/lock"] {
        assert_eq!(err(&post(path, json!({}), &keeper).1), Some("ledger_moved"), "{path}");
    }
    assert_eq!(err(&get("/ledger/txns", &inbox).1), Some("token_scope"));

    // ── 넣기는 넘긴다: relay 토큰, 이름표, 바깥 문 표시. 보낸 door 는 버린다. 답은 두 수뿐이다
    let item = json!({"date": "2026-11-04", "amount": -12000, "counterparty": "김밥집", "instrument": "현대카드(0000)"});
    for (auth, actor, door, sent) in [(&app, "claude-cloud", true, json!(false)), (&inbox, "boxbot", false, json!(true))] {
        let (st, got) = post("/ledger/inbox", json!({"door": sent, "items": [item.clone()]}), auth);
        assert_eq!((st, got), (200, json!({"received": 1, "same": 0})));
        let r = seen.lock().unwrap().pop().unwrap();
        assert_eq!(
            (r.method.as_str(), r.path.as_str(), r.header("authorization")),
            ("POST", "/ledger/inbox", Some("Bearer rgt_relay_test"))
        );
        assert_eq!(r.json(), json!({"door": door, "items": [item.clone()], "actor": actor}));
    }
    assert_eq!(rows(), "0");

    // ── 여기서 거르는 것은 넘기지 않는다
    assert_eq!(post("/ledger/inbox", json!({"items": []}), &app).0, 400);
    assert!(seen.lock().unwrap().is_empty());

    // ── 그쪽 거절: 줄이 틀렸거나 읽기 전용이면 그대로, 토큰·설정 탓은 ledger_down
    let put = || post("/ledger/inbox", json!({"items": [item.clone()]}), &app);
    for (st, body, want) in [
        (400, json!({"error": "invalid_change"}), (400, "invalid_change")),
        (423, json!({"error": "read_only"}), (423, "read_only")),
        (401, json!({"error": "bad_token"}), (503, "ledger_down")),
        (503, json!({"error": "db_error"}), (503, "ledger_down")),
    ] {
        *answer.lock().unwrap() = (st, body);
        let (st, body) = put();
        assert_eq!((st, err(&body)), (want.0, Some(want.1)));
    }
    std::fs::remove_file(&token).unwrap();
    assert_eq!(err(&put().1), Some("ledger_down"), "토큰 파일이 없음");
    std::fs::write(&token, "rgt_relay_test").unwrap();
    drop(there);
    let (st, body) = put();
    assert_eq!((st, err(&body)), (503, Some("ledger_down")), "그쪽이 꺼짐");
    assert_eq!(rows(), "0", "옛 장부에 대신 넣지 않는다");
}
