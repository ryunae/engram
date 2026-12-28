//! 회계 시험의 가짜 API(받은 내역, 계정, 개인/사업, 달, 마감 점검, 확정 거래, 검토할 거래와 묶음, 규칙, 거래 하나, 잔액)와
//! 그 쓰기. 자료는 지어낸 것이다.
//! 장부 길은 주인 토큰에만 답한다(API 의 ledger 범위와 같이). 받은 쓰기 본문은 `Calls` 에 적는다.

use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply};
use serde_json::{Value, json};

use super::{Calls, OWNER_TOKEN, Seen};

/// 받은 내역의 가져오기 번호(줄 열쇠 `12-<줄>`).
pub const IMPORT: i64 = 12;
/// 자동 분류로 한 번에 확정할 건수(받은 내역의 `plan.wait` 이 빈 줄).
pub const AUTO: usize = 4;
/// 같은 금액 거래(장부에 이미 있는 확정 거래).
pub const SAME_TXN: i64 = 5001;
/// 한 번에 확정해 만든 묶음(새로)과 되돌릴 수 있는 지난 묶음.
pub const NEW_RUN: i64 = 32;
pub const OLD_RUN: i64 = 31;
/// 막는 것이 남은 달, 깨끗한 달(다음에 마감할 달), 마감한 달.
pub const BLOCKED: &str = "2026-11";
pub const CLEAN: &str = "2026-10";
pub const LOCKED: &str = "2026-09";

fn row(n: i64, date: &str, cp: &str, amount: i64, instrument: &str, plan: Value) -> Value {
    json!({
        "import_id": IMPORT, "row_no": n, "date": date, "time": "12:30", "amount": amount, "counterparty": cp,
        "instrument": instrument, "kind": null, "category_hint": null, "memo": null, "source": "box",
        "received_at": "2026-12-28T01:00:00Z", "side": if amount < 0 { "out" } else { "in" },
        "account": if instrument == "새 카드" { Value::Null } else { json!("LIA.CARD.A") },
        "gateway": false, "plan": plan, "suggest": null, "same": null
    })
}

fn plan(account: &str, entity: &str, wait: &str) -> Value {
    json!({"account": if account.is_empty() { Value::Null } else { json!(account) }, "by": "rule", "category": null,
           "counterparty": null, "entity": if entity.is_empty() { Value::Null } else { json!(entity) }, "wait": wait})
}

/// 받은 내역 11줄: 자동 분류 4(지출 3, 수입 1), 같은 금액 1, 분류 모름 2(같은 거래처), 큰 금액 1, 결제 통로 1,
/// 결제수단 모름 1(위 연결이 맡는다), 마감한 달 1.
pub fn inbox() -> Value {
    let mut same = row(4, "2026-12-27", "원두 상회", -84_000, "예시 카드", plan("EXP.CAFE", "cafe", "same"));
    same["same"] = json!([SAME_TXN]);
    let mut first = row(5, "2026-12-27", "처음 보는 가게", -15_000, "예시 카드", plan("", "", "category"));
    first["suggest"] = json!({"account": "EXP.FOOD", "entity": "home"});
    first["memo"] = json!("점심");
    let mut gate = row(8, "2026-12-28", "간편결제", -32_000, "예시 카드", plan("", "", "gateway"));
    gate["gateway"] = json!(true);
    let mut sales = row(9, "2026-12-28", "매출 입금", 350_000, "가게 통장", plan("INC.SALES", "cafe", ""));
    sales["account"] = json!("AST.BANK.BIZ");
    let rows = vec![
        row(1, "2026-12-26", "동네 마트", -23_500, "예시 카드", plan("EXP.FOOD", "home", "")),
        row(2, "2026-12-26", "구독 서비스", -9_900, "예시 카드", plan("EXP.SUBS", "home", "")),
        row(3, "2026-12-27", "원두 상회", -84_000, "예시 카드", plan("EXP.CAFE", "cafe", "")),
        same,
        first,
        row(6, "2026-12-28", "처음 보는 가게", -7_000, "예시 카드", plan("", "", "category")),
        row(7, "2026-12-28", "장비 상사", -1_200_000, "예시 카드", plan("EXP.CAFE", "cafe", "large")),
        gate,
        sales,
        row(10, "2026-12-28", "새 가게", -5_000, "새 카드", plan("", "", "instrument")),
        row(11, "2026-09-30", "늦게 온 내역", -12_000, "예시 카드", plan("EXP.FOOD", "home", "locked")),
    ];
    json!({
        "rows": rows,
        "unknown": [{"label": "새 카드", "count": 1}],
        "instruments": [{"label": "예시 카드", "account": "LIA.CARD.A"}],
        "auto": true,
        "auto_max": 300_000,
        "labels": [{"label": "외식", "side": "out", "count": 2}],
        "maps": [],
        "runs": [
            {"run": OLD_RUN, "n": 6, "total": -128_400, "actor": "user", "at": "2026-12-27T12:05:00Z", "locked": false},
            {"run": 29, "n": 10, "total": -250_000, "actor": "user", "at": "2026-09-02T00:30:00Z", "locked": true}
        ],
        "waiting": 11
    })
}

pub fn accounts() -> Value {
    let a =
        |code: &str, name: &str, kind: &str| json!({"code": code, "name": name, "type": kind, "archived": false, "vat": null, "lines": 3});
    let mut gone = a("EXP.GONE", "옛 분류", "expense");
    gone["archived"] = json!(true);
    let mut vat = a("LIA.VAT", "부가세 예수금", "liability");
    vat["vat"] = json!("output");
    json!([
        a("AST.BANK.MAIN", "생활 통장", "asset"),
        a("AST.BANK.BIZ", "가게 통장", "asset"),
        a("LIA.CARD.A", "예시 카드", "liability"),
        vat,
        a("EQ.OPEN", "기초 잔액", "equity"),
        a("INC.SALES", "매출", "income"),
        a("EXP.FOOD", "식비", "expense"),
        a("EXP.CAFE", "카페 재료", "expense"),
        a("EXP.SUBS", "구독", "expense"),
        a("EXP.OLD.MIGRATE.HOLD", "이관 보류", "expense"),
        gone
    ])
}

pub fn entities() -> Value {
    json!([
        {"code": "home", "name": "개인", "kind": "household", "biz_reg_no": null, "archived": false},
        {"code": "cafe", "name": "가게", "kind": "business", "biz_reg_no": null, "archived": false},
        {"code": "old", "name": "접은 가게", "kind": "business", "biz_reg_no": null, "archived": true}
    ])
}

/// 달 14개(새 달부터): 12월과 11월, 10월은 열림, 9월은 마감, 8월은 마감 뒤 변경, 그 앞은 마감.
pub fn periods() -> Value {
    let mut out = Vec::new();
    for k in 0..14 {
        let (y, m) = if k < 12 { (2026, 12 - k) } else { (2025, 24 - k) };
        let month = format!("{y}-{m:02}");
        let open = k < 3;
        out.push(json!({
            "month": month, "status": if open { "open" } else { "locked" },
            "locked_at": if open { Value::Null } else { json!("2026-12-01T00:00:00Z") }, "locked_by": if open { Value::Null } else { json!("user") },
            "txn_count": 40, "turnover": 1_000_000, "intact": if open { Value::Null } else { json!(k != 4) }
        }));
    }
    Value::Array(out)
}

pub fn lock_check(month: &str) -> Value {
    let clear = |m: &str, locked: bool| {
        json!({"month": m, "locked": locked, "drafts": 0, "needs_review": 0, "missing_receipts": 0, "balance_mismatch": [], "auto": 0,
               "inbox_new": 0, "ok": true})
    };
    match month {
        BLOCKED => json!({
            "month": month, "locked": false, "drafts": 1, "needs_review": 0, "missing_receipts": 2,
            "balance_mismatch": [{"account": "AST.BANK.MAIN", "name": "생활 통장", "as_of": "2026-11-30", "balance": 1_250_000, "ledger": 1_248_000}],
            "auto": 12, "inbox_new": 3, "ok": false
        }),
        CLEAN => {
            let mut v = clear(month, false);
            v["auto"] = json!(5);
            v
        }
        // 12월은 아직 열린 달, 10월 앞은 마감한 달
        m => clear(m, m < CLEAN),
    }
}

fn txn(id: i64, date: &str, cp: &str, amount: i64, entity: &str, receipts: usize) -> Value {
    json!({
        "id": id, "date": date, "counterparty": cp, "state": "posted", "review": "confirmed", "version": 1,
        "lines": [
            {"n": 1, "account": "LIA.CARD.A", "account_name": "예시 카드", "type": "liability", "amount": -amount},
            {"n": 2, "account": "EXP.CAFE", "account_name": "카페 재료", "type": "expense", "amount": amount, "entity": entity}
        ],
        "receipts": (0..receipts).map(|i| json!({"file_id": 900 + i, "name": "영수증.jpg", "mime": "image/jpeg"})).collect::<Vec<_>>()
    })
}

/// 그 달 확정 거래. 막힌 달은 영수증 없는 사업 비용 둘, 영수증 있는 것 하나, 개인 비용 하나다. 12월은 아직 없다.
pub fn txns(month: &str) -> Value {
    match month {
        BLOCKED => json!([
            txn(7001, "2026-11-03", "원두 상회", 84_000, "cafe", 0),
            txn(7002, "2026-11-12", "", 15_000, "cafe", 0),
            txn(7003, "2026-11-20", "포장재 상사", 40_000, "cafe", 1),
            txn(7004, "2026-11-21", "동네 마트", 23_500, "home", 0)
        ]),
        "2026-12" => json!([]),
        _ => json!([txn(6001, &format!("{month}-05"), "동네 마트", 10_000, "home", 0)]),
    }
}

fn query<'a>(path: &'a str, k: &str) -> Option<&'a str> {
    path.split_once('?')?.1.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('='))
}

/// 검토: 임시 저장 둘, 묶음 둘(구독 셋 = 규칙 있음, 동네 마트 하나 = 시트에서 가져옴), 이관 보류 하나, 여러 줄 하나.
pub const DRAFT: i64 = 7101;
pub const DRAFT2: i64 = 7102;
pub const SUBS: [i64; 3] = [7201, 7202, 7203];
pub const MART: i64 = 7204;
pub const HELD: i64 = 7301;
pub const SPLIT: i64 = 7302;
/// 취소한 거래, 고쳐서 새로 만든 거래, 잔액 맞추기가 만든 거래.
pub const VOIDED: i64 = 7401;
pub const REDONE: i64 = 7501;
pub const OPENED: i64 = 7601;
/// 생활 통장의 오늘 장부 잔액(잔액 맞추기에서 이 값을 넣으면 차이가 없다).
pub const MAIN_NOW: i64 = 1_248_000;

fn line(n: i64, account: &str, name: &str, kind: &str, amount: i64, entity: &str) -> Value {
    json!({"n": n, "account": account, "account_name": name, "type": kind, "vat": null, "amount": amount,
           "entity": if entity.is_empty() { Value::Null } else { json!(entity) }, "project_id": null, "memo": null})
}

fn waiting_txn(id: i64, state: &str, review: &str, source: &str, cp: &str, lines: Vec<Value>) -> Value {
    json!({
        "id": id, "date": "2026-12-20", "time": "09:10:00", "memo": null, "counterparty": cp, "state": state, "review": review,
        "source": source, "adjusts": null, "void_reason": null, "version": if id == MART { 2 } else { 1 }, "lines": lines, "receipts": []
    })
}

/// 검토할 거래(`GET /ledger/txns?waiting=1`): 임시 저장과 검토 필요.
pub fn waiting() -> Value {
    let card = |amount: i64| line(1, "LIA.CARD.A", "예시 카드", "liability", -amount, "");
    let subs = |id: i64| {
        waiting_txn(
            id,
            "posted",
            "needs_review",
            "inbox",
            "구독 서비스",
            vec![card(9_900), line(2, "EXP.SUBS", "구독", "expense", 9_900, "home")],
        )
    };
    let mut memo_only =
        waiting_txn(DRAFT2, "draft", "confirmed", "manual", "", vec![card(5_000), line(2, "EXP.FOOD", "식비", "expense", 5_000, "home")]);
    memo_only["memo"] = json!("현금 영수증");
    json!([
        waiting_txn(
            DRAFT,
            "draft",
            "confirmed",
            "manual",
            "원두 상회",
            vec![card(30_000), line(2, "EXP.CAFE", "카페 재료", "expense", 30_000, "cafe")]
        ),
        memo_only,
        subs(SUBS[0]),
        subs(SUBS[1]),
        subs(SUBS[2]),
        waiting_txn(
            MART,
            "posted",
            "needs_review",
            "migrate",
            "동네 마트",
            vec![card(23_500), line(2, "EXP.FOOD", "식비", "expense", 23_500, "")]
        ),
        waiting_txn(
            HELD,
            "posted",
            "needs_review",
            "migrate",
            "알 수 없는 입금",
            vec![
                line(1, "AST.BANK.MAIN", "생활 통장", "asset", 40_000, ""),
                line(2, "EXP.OLD.MIGRATE.HOLD", "이관 보류", "expense", -40_000, "")
            ]
        ),
        waiting_txn(
            SPLIT,
            "posted",
            "needs_review",
            "inbox",
            "포장재 상사",
            vec![
                card(60_000),
                line(2, "EXP.CAFE", "카페 재료", "expense", 40_000, "cafe"),
                line(3, "EXP.FOOD", "식비", "expense", 20_000, "home")
            ]
        )
    ])
}

/// 검토 묶음(`GET /ledger/review-groups`, ledger.review_groups 꼴).
pub fn review_groups() -> Value {
    json!([
        {"counterparty": "구독 서비스", "side": "out", "account": "EXP.SUBS", "account_name": "구독", "account_type": "expense",
         "entity": "home", "entity_name": "개인", "n": 3, "total": -29_700,
         "items": SUBS.iter().rev().map(|i| json!({"id": i, "version": 1, "date": "2026-12-20", "amount": -9_900})).collect::<Vec<_>>(),
         "rule": {"id": 44, "pattern": "구독", "side": "out", "account": "EXP.SUBS", "account_name": "구독", "entity": "home", "entity_name": "개인"}},
        {"counterparty": "동네 마트", "side": "out", "account": "EXP.FOOD", "account_name": "식비", "account_type": "expense",
         "entity": null, "entity_name": null, "n": 1, "total": -23_500,
         "items": [{"id": MART, "version": 2, "date": "2026-12-20", "amount": -23_500}], "rule": null}
    ])
}

/// 자동 분류 규칙(`GET /ledger/rules`).
pub fn rules() -> Value {
    json!([
        {"id": 44, "pattern": "구독", "side": "out", "account": "EXP.SUBS", "account_name": "구독", "entity": "home", "entity_name": "개인"},
        {"id": 45, "pattern": "매출 입금", "side": "in", "account": "INC.SALES", "account_name": "매출", "entity": "cafe", "entity_name": "가게"}
    ])
}

/// 거래 하나(`GET /ledger/txn?id=`). 검토할 거래, 막힌 달의 확정 거래, 취소한 거래. 없으면 404.
pub fn one_txn(id: i64) -> Option<Value> {
    if let Some(t) = waiting().as_array().unwrap().iter().find(|t| t["id"] == id) {
        return Some(t.clone());
    }
    if let Some(t) = txns(BLOCKED).as_array().unwrap().iter().find(|t| t["id"] == id) {
        let mut t = t.clone();
        t["memo"] = json!("원두 두 봉");
        t["time"] = json!("14:05:00");
        t["source"] = json!("inbox");
        return Some(t);
    }
    match id {
        VOIDED => {
            let mut t = txn(VOIDED, "2026-12-02", "잘못 넣은 거래", 12_000, "home", 0);
            t["state"] = json!("void");
            t["void_reason"] = json!("두 번 넣음");
            Some(t)
        }
        REDONE => {
            let mut t = txn(REDONE, "2026-11-03", "원두 상회", 84_000, "cafe", 0);
            t["source"] = json!("adjust");
            t["adjusts"] = json!(7001);
            Some(t)
        }
        _ => None,
    }
}

/// 통장과 카드의 잔액(`GET /ledger/balances`, ledger.balance_list 꼴): 생활 통장은 확인한 잔액과 다르고, 가게 통장은 확인한 적이
/// 없는데 마이너스, 카드는 맞다.
pub fn balances() -> Value {
    json!([
        {"code": "AST.BANK.BIZ", "name": "가게 통장", "type": "asset", "institution": "예시 은행", "now": -20_000, "checked": null},
        {"code": "AST.BANK.MAIN", "name": "생활 통장", "type": "asset", "institution": "예시 은행", "now": MAIN_NOW,
         "checked": {"as_of": "2026-11-30", "balance": 1_250_000, "ledger": MAIN_NOW}},
        {"code": "LIA.CARD.A", "name": "예시 카드", "type": "liability", "institution": null, "now": 320_000,
         "checked": {"as_of": "2026-11-30", "balance": 300_000, "ledger": 300_000}}
    ])
}

/// 거래의 판(가짜 API 가 아는 것). 다르면 API 처럼 version_conflict.
fn version_of(id: i64) -> Option<i64> {
    one_txn(id).and_then(|t| t["version"].as_i64())
}

/// 장부 쓰기의 답. 화면이 거절 코드를 알림으로 바꾸는지 보려고 몇 가지는 API 처럼 거절한다.
fn write(path: &str, body: &Value) -> Reply {
    let reject = |st: u16, e: &str| Reply::json(st, &json!({"error": e}));
    match path {
        "/ledger/inbox/auto" if body["expect"] == json!(AUTO) => {
            Reply::json(200, &json!({"run": NEW_RUN, "n": AUTO, "total": 233_100, "posted": AUTO}))
        }
        "/ledger/inbox/auto" => reject(409, "version_conflict"),
        "/ledger/inbox/accept" if body["category"] == "EXP.GONE" => reject(400, "unknown_account"),
        "/ledger/inbox/accept" => {
            Reply::json(200, &json!({"posted": [8101], "rule": body.get("pattern").map(|p| json!({"id": 44, "pattern": p}))}))
        }
        "/ledger/inbox/skip" if body["rows"][0]["row_no"] == json!(99) => reject(404, "not_found"),
        // 진짜 API(ledger.inbox_skip)처럼 제외는 사유(1~200자)가 있어야 한다
        "/ledger/inbox/skip" if body["as"] == "ignored" && body["reason"].as_str().is_none_or(|r| r.trim().is_empty()) => {
            reject(400, "invalid_change")
        }
        "/ledger/inbox/skip" => Reply::json(200, &json!({"skipped": 1})),
        "/ledger/instrument" => Reply::json(200, &json!({"label": body["label"], "account": body["account"]})),
        "/ledger/category-map" => Reply::json(200, &json!({"label": body["label"], "side": body["side"], "account": body["account"]})),
        "/ledger/inbox/undo" => Reply::json(200, &json!({"run": body["run"], "undone": 6})),
        "/ledger/lock" if body["month"] == BLOCKED => reject(409, "lock_blocked"),
        "/ledger/lock" => Reply::json(200, &json!({"month": body["month"], "status": "locked"})),
        "/ledger/unlock" if body["month"] == CLEAN => reject(409, "not_locked"),
        "/ledger/unlock" => Reply::json(200, &json!({"month": body["month"], "status": "open"})),
        "/ledger/post" => {
            let ids: Vec<i64> = body["ids"].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
            if ids.is_empty() || ids.iter().any(|i| one_txn(*i).is_none_or(|t| t["state"] != "draft")) {
                return reject(409, "not_draft");
            }
            Reply::json(200, &json!({"posted": ids}))
        }
        "/ledger/draft/discard" | "/ledger/review" | "/ledger/void" | "/ledger/redo" => {
            let id = body["id"].as_i64().unwrap_or(0);
            let Some(t) = one_txn(id) else { return reject(404, "not_found") };
            if version_of(id) != body["expected_version"].as_i64() {
                return reject(409, "version_conflict");
            }
            if body["reason"].as_str().is_some_and(|r| r.trim().is_empty()) {
                return reject(400, "invalid_change");
            }
            match path {
                "/ledger/draft/discard" if t["state"] != "draft" => reject(409, "not_draft"),
                "/ledger/review" if body["review"] == "unverified" && t["source"] != "migrate" => reject(409, "not_migrated"),
                "/ledger/void" | "/ledger/redo" if t["state"] != "posted" => reject(409, "not_posted"),
                "/ledger/redo" => {
                    // 진짜 API(ledger.redo)처럼 줄 합이 0 이어야 한다
                    let sum: i64 = body["lines"].as_array().map(|a| a.iter().filter_map(|l| l["amount"].as_i64()).sum()).unwrap_or(1);
                    if sum != 0 {
                        return reject(400, "unbalanced");
                    }
                    if body["lines"].as_array().unwrap().iter().any(|l| l["account"] == "EXP.GONE") {
                        return reject(400, "unknown_account");
                    }
                    Reply::json(200, &json!({"txn": one_txn(REDONE), "voided": id}))
                }
                _ => Reply::json(200, &t),
            }
        }
        "/ledger/reclass" => {
            let n = body["items"].as_array().map_or(0, Vec::len);
            if n == 0 {
                return reject(400, "invalid_change");
            }
            if body["account"] == "EXP.GONE" {
                return reject(400, "unknown_account");
            }
            if body["unverified"] == true {
                return Reply::json(200, &json!({"changed": 0, "confirmed": 0, "unverified": n, "rule": null}));
            }
            let rule = body.get("pattern").map(|p| json!({"id": 46, "pattern": p}));
            let changed = if body.get("account").is_some() { n } else { 0 };
            Reply::json(200, &json!({"changed": changed, "confirmed": n - changed, "rule": rule}))
        }
        "/ledger/rule" => Reply::json(200, &json!({"id": 44, "pattern": body["pattern"], "side": body["side"], "archived": true})),
        "/ledger/receipt" => {
            let id = body["txn_id"].as_i64().unwrap_or(0);
            match one_txn(id) {
                None => reject(404, "not_found"),
                Some(t) if t["state"] == "void" => reject(409, "txn_closed"),
                Some(mut t) => {
                    t["receipts"] = json!([{"file_id": 950, "name": body["name"], "mime": body["mime"]}]);
                    Reply::json(200, &t)
                }
            }
        }
        "/ledger/receipt/drop" => match one_txn(body["txn_id"].as_i64().unwrap_or(0)) {
            Some(t) => Reply::json(200, &t),
            None => reject(404, "not_found"),
        },
        "/ledger/opening" => {
            let bal = body["balance"].as_i64().unwrap_or(0);
            if body["account"] == "AST.BANK.MAIN" && bal == MAIN_NOW {
                return Reply::json(
                    200,
                    &json!({"account": body["account"], "as_of": body["as_of"], "balance": bal, "before": MAIN_NOW, "diff": 0, "txn": null}),
                );
            }
            Reply::json(
                200,
                &json!({"account": body["account"], "as_of": body["as_of"], "balance": bal, "before": MAIN_NOW,
                                     "diff": bal - MAIN_NOW, "txn": {"id": OPENED}}),
            )
        }
        _ => reject(404, "no_route"),
    }
}

/// 회계 가짜 API. 장부 밖의 길(메뉴의 바깥 모듈 칸, 장애 띠)은 없는 길로 답한다.
pub fn ledger_api() -> (Fake, Seen, Calls) {
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let calls: Calls = Arc::new(Mutex::new(Vec::new()));
    let (log, record) = (seen.clone(), calls.clone());
    let fake = Fake::start(move |r| {
        let auth = r.header("Authorization").map(str::to_owned);
        log.lock().unwrap().push((r.path.clone(), auth.clone()));
        let path = r.path.split('?').next().unwrap_or("");
        if !path.starts_with("/ledger/") {
            return Some(Reply::json(404, &json!({"error": "no_route"})));
        }
        if auth.as_deref() != Some(&format!("Bearer {OWNER_TOKEN}")[..]) {
            return Some(Reply::json(403, &json!({"error": "token_scope"})));
        }
        if r.method != "GET" {
            let body = r.json();
            record.lock().unwrap().push((r.method.clone(), r.path.clone(), auth, body.clone()));
            return Some(write(path, &body));
        }
        let month = query(&r.path, "month").unwrap_or("");
        let v = match path {
            "/ledger/inbox" => inbox(),
            "/ledger/accounts" => accounts(),
            "/ledger/entities" => entities(),
            "/ledger/periods" => periods(),
            "/ledger/integrity" => json!({"ok": true, "failed": [], "warnings": []}),
            "/ledger/lock-check" => lock_check(month),
            "/ledger/txns" if query(&r.path, "waiting") == Some("1") => waiting(),
            "/ledger/review-groups" => review_groups(),
            "/ledger/rules" => rules(),
            "/ledger/balances" => balances(),
            "/ledger/txn" => match query(&r.path, "id").and_then(|i| i.parse().ok()).and_then(one_txn) {
                Some(t) => t,
                None => return Some(Reply::json(404, &json!({"error": "not_found"}))),
            },
            "/ledger/txns" if query(&r.path, "limit") == Some("1") => {
                Value::Array(txns(month).as_array().unwrap().iter().take(1).cloned().collect())
            }
            "/ledger/txns" => txns(month),
            _ => return Some(Reply::json(404, &json!({"error": "no_route"}))),
        };
        Some(Reply::json(200, &v))
    });
    (fake, seen, calls)
}
