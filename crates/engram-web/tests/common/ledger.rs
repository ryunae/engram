//! 회계 시험의 가짜 API(받은 내역, 계정, 개인/사업, 달, 마감 점검, 확정 거래, 검토할 거래와 묶음, 규칙, 거래 하나, 잔액,
//! 달 내역, 손익, 프로젝트별 손익, 부가세, 거래 찾기)와 그 쓰기. 자료는 지어낸 것이다.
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

/// 그 달 거래. 막힌 달은 영수증 없는 사업 비용 둘, 영수증 있는 것 하나, 개인 비용 하나다(옛 날부터). 12월은 [`december`],
/// 내년부터는 아직 없다.
pub fn txns(month: &str) -> Value {
    match month {
        BLOCKED => json!([
            txn(7001, "2026-11-03", "원두 상회", 84_000, "cafe", 0),
            txn(7002, "2026-11-12", "", 15_000, "cafe", 0),
            txn(7003, "2026-11-20", "포장재 상사", 40_000, "cafe", 1),
            txn(7004, "2026-11-21", "동네 마트", 23_500, "home", 0)
        ]),
        "2026-12" => december(),
        m if m > "2026-12" => json!([]),
        _ => json!([txn(6001, &format!("{month}-05"), "동네 마트", 10_000, "home", 0)]),
    }
}

fn entry(id: i64, date: &str, cp: &str, memo: &str, state: &str, review: &str, lines: Vec<Value>) -> Value {
    json!({
        "id": id, "date": date, "time": null, "memo": if memo.is_empty() { Value::Null } else { json!(memo) }, "counterparty": cp,
        "state": state, "review": review, "source": "manual", "adjusts": null, "void_reason": null, "version": 1, "lines": lines,
        "receipts": []
    })
}

/// 12월 내역(`GET /ledger/txns?month=2026-12`, 새 날부터): 지출, 수입, 임시 저장, 카드값 이체, 검토 필요, 여러 줄, 취소.
/// 확정한 것의 수입은 350,000, 지출은 177,400 이다.
pub fn december() -> Value {
    let card = |amount: i64| line(1, "LIA.CARD.A", "예시 카드", "liability", -amount, "");
    let main = |amount: i64| line(1, "AST.BANK.MAIN", "생활 통장", "asset", amount, "");
    json!([
        entry(
            7802,
            "2026-12-28",
            "매출 입금",
            "",
            "posted",
            "confirmed",
            vec![line(1, "AST.BANK.BIZ", "가게 통장", "asset", 350_000, ""), line(2, "INC.SALES", "매출", "income", -350_000, "cafe")]
        ),
        entry(
            7801,
            "2026-12-28",
            "동네 마트",
            "",
            "posted",
            "confirmed",
            vec![card(23_500), line(2, "EXP.FOOD", "식비", "expense", 23_500, "home")]
        ),
        entry(
            7803,
            "2026-12-27",
            "원두 상회",
            "원두 두 봉",
            "posted",
            "confirmed",
            vec![card(84_000), line(2, "EXP.CAFE", "카페 재료", "expense", 84_000, "cafe")]
        ),
        entry(
            7804,
            "2026-12-26",
            "",
            "현금 영수증",
            "draft",
            "confirmed",
            vec![main(-5_000), line(2, "EXP.FOOD", "식비", "expense", 5_000, "home")]
        ),
        entry(
            7806,
            "2026-12-20",
            "구독 서비스",
            "",
            "posted",
            "needs_review",
            vec![card(9_900), line(2, "EXP.SUBS", "구독", "expense", 9_900, "home")]
        ),
        entry(
            7805,
            "2026-12-20",
            "",
            "",
            "posted",
            "confirmed",
            vec![main(-300_000), line(2, "LIA.CARD.A", "예시 카드", "liability", 300_000, "")]
        ),
        entry(
            7807,
            "2026-12-05",
            "포장재 상사",
            "",
            "posted",
            "confirmed",
            vec![
                card(60_000),
                line(2, "EXP.CAFE", "카페 재료", "expense", 40_000, "cafe"),
                line(3, "EXP.FOOD", "식비", "expense", 20_000, "home")
            ]
        ),
        entry(
            VOIDED,
            "2026-12-02",
            "잘못 넣은 거래",
            "",
            "void",
            "confirmed",
            vec![card(12_000), line(2, "EXP.FOOD", "식비", "expense", 12_000, "home")]
        )
    ])
}

/// 손으로 넣은 내역이 받는 번호(임시 저장으로 만들어진다).
pub const ADDED: i64 = 7901;

/// 메모가 [`CUT_MEMO`] 인 내역이 받는 번호. 임시 저장은 되고 그 확정(`POST /ledger/post`)은 끊긴다(API 가 그사이 내려감).
pub const CUT: i64 = 7902;
pub const CUT_MEMO: &str = "post-cut";

/// 2026년 달마다 (수입, 지출). 12월은 [`december`] 의 확정 거래 합이다.
pub const YEAR: [(i64, i64); 12] = [
    (2_400_000, 1_850_000),
    (2_100_000, 1_920_000),
    (2_650_000, 2_010_000),
    (2_300_000, 2_450_000),
    (2_800_000, 1_990_000),
    (2_550_000, 2_120_000),
    (2_900_000, 2_300_000),
    (3_100_000, 2_640_000),
    (2_700_000, 2_180_000),
    (2_850_000, 2_260_000),
    (2_950_000, 2_410_000),
    (350_000, 177_400),
];

/// 개인/사업으로 거르면 그 몫만(가게는 수입 7할·지출 4할, 개인은 나머지).
fn share(v: i64, entity: &str, income: bool) -> i64 {
    match (entity, income) {
        ("cafe", true) => v * 7 / 10,
        ("cafe", false) => v * 4 / 10,
        ("home", true) => v - v * 7 / 10,
        ("home", false) => v - v * 4 / 10,
        _ => v,
    }
}

/// 손익(`GET /ledger/pnl?from=&to=[&entity=]`, ledger.pnl_months 꼴). 한 달이면 그 달 확정 거래로 세고, 2026년 한 해면
/// [`YEAR`] 와 분류 다섯(지출), 둘(수입)이다.
pub fn pnl(from: &str, to: &str, entity: &str) -> Value {
    let total = |i: i64, x: i64| json!({"income": i, "expense": x, "net": i - x});
    if from == to {
        let all = txns(from);
        let posted: Vec<&Value> = all.as_array().unwrap().iter().filter(|t| t["state"] == "posted").collect();
        let sum = |kind: &str| -> i64 {
            posted
                .iter()
                .flat_map(|t| t["lines"].as_array().unwrap())
                .filter(|l| l["type"] == kind)
                .map(|l| l["amount"].as_i64().unwrap())
                .sum()
        };
        let (i, x) = (-sum("income"), sum("expense"));
        let drafts = all.as_array().unwrap().iter().filter(|t| t["state"] == "draft").count();
        return json!({"months": [{"month": from, "income": i, "expense": x, "net": i - x}], "accounts": [], "total": total(i, x), "drafts": drafts});
    }
    let months: Vec<Value> = YEAR
        .iter()
        .enumerate()
        .map(|(k, (i, x))| {
            let (i, x) = (share(*i, entity, true), share(*x, entity, false));
            json!({"month": format!("2026-{:02}", k + 1), "income": i, "expense": x, "net": i - x})
        })
        .collect();
    let i: i64 = months.iter().map(|m| m["income"].as_i64().unwrap()).sum();
    let x: i64 = months.iter().map(|m| m["expense"].as_i64().unwrap()).sum();
    let acc = |code: &str, name: &str, kind: &str, v: i64| json!({"account": code, "name": name, "type": kind, "total": v, "months": []});
    let fixed =
        [("EXP.RENT", "임대료", 7_200_000), ("EXP.FOOD", "식비", 4_800_000), ("EXP.SUBS", "구독", 118_800), ("EXP.GONE", "옛 분류", 9_000)];
    let mut accounts: Vec<Value> = fixed.iter().map(|(c, n, v)| acc(c, n, "expense", share(*v, entity, false))).collect();
    let rest: i64 = accounts.iter().map(|a| a["total"].as_i64().unwrap()).sum();
    accounts.push(acc("EXP.CAFE", "카페 재료", "expense", x - rest));
    accounts.push(acc("INC.SALES", "매출", "income", i - 120_000));
    accounts.push(acc("INC.ETC", "기타 수입", "income", 120_000));
    accounts.push(acc("EXP.ZERO", "쓰지 않은 분류", "expense", 0));
    json!({"months": months, "accounts": accounts, "total": total(i, x), "drafts": 2})
}

/// 프로젝트별 손익(`GET /ledger/pnl/by?by=project&from=&to=`, ledger.pnl_by 꼴). 한 해면 프로젝트 둘(하나는 지운 것)과
/// 프로젝트 없음, 그 밖(이번 달과 견줄 지난달 같은 날까지)은 합계만이다.
pub fn pnl_by(from: &str, to: &str) -> Value {
    if !(from.ends_with("-01-01") && to.ends_with("-12-31")) {
        return json!({"rows": [], "total": {"income": 280_000, "expense": 210_000, "net": 70_000}});
    }
    json!({
        "rows": [
            {"key": 3, "item": 3, "name": "가게 새 단장", "income": 0, "expense": 1_200_000, "net": -1_200_000},
            {"key": 9, "item": 9, "name": null, "income": 150_000, "expense": 40_000, "net": 110_000},
            {"key": null, "item": null, "name": null, "income": 31_500_000, "expense": 25_000_000, "net": 6_500_000}
        ],
        "total": {"income": 31_650_000, "expense": 26_240_000, "net": 5_410_000}
    })
}

/// 부가세(`GET /ledger/vat?year=`, ledger.vat_summary 꼴). 2026년은 분기 넷과 기 둘, 다른 해는 매입 부가세 계정이 없던 때다.
pub fn vat(year: &str) -> Value {
    let p = |label: &str, sales: i64, out: i64, inp: i64| json!({"period": label, "output_tax": out, "input_tax": inp, "net": out - inp, "sales_supply": sales, "purchase_supply": inp * 10});
    if year != "2026" {
        return json!({"year": year, "entity": null, "vat_accounts": {"input": null, "output": "LIA.VAT"},
                      "periods": [p("Q1", 0, 0, 0), p("Q2", 0, 0, 0), p("Q3", 0, 0, 0), p("Q4", 0, 0, 0), p("H1", 0, 0, 0), p("H2", 0, 0, 0)]});
    }
    json!({"year": 2026, "entity": null, "vat_accounts": {"input": "AST.VAT.IN", "output": "LIA.VAT"},
           "periods": [p("Q1", 6_500_000, 650_000, 420_000), p("Q2", 7_100_000, 710_000, 480_000), p("Q3", 7_800_000, 780_000, 510_000),
                       p("Q4", 5_600_000, 560_000, 390_000), p("H1", 13_600_000, 1_360_000, 900_000), p("H2", 13_400_000, 1_340_000, 900_000)]})
}

/// 거래 찾기(`GET /ledger/find?…`, ledger.txn_find 꼴, 답 `{rows, more}`): 12월과 막힌 달 거래에서 찾는다. 거름이 없거나
/// 날짜나 금액 앞뒤가 바뀌면 API 처럼 400 이다.
fn find(path: &str) -> Reply {
    let qs = engram_core::url::parse_qs(path.split_once('?').map_or("", |x| x.1));
    let one = |k: &str| qs.get(k).and_then(|v| v.first()).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let (q, from, to, account, state) = (one("q"), one("from"), one("to"), one("account"), one("state"));
    let won = |k: &str| one(k).map(|v| v.replace(',', "").parse::<i64>().unwrap_or(-1));
    let (min, max) = (won("min"), won("max"));
    let bad = || Reply::json(400, &json!({"error": "bad_request"}));
    if [&q, &from, &to, &account, &state].iter().all(|v| v.is_none()) && min.is_none() && max.is_none() {
        return bad();
    }
    if from.as_ref().zip(to.as_ref()).is_some_and(|(f, t)| f > t)
        || min.zip(max).is_some_and(|(a, b)| a > b)
        || [min, max].iter().any(|v| v.is_some_and(|v| v < 0))
    {
        return bad();
    }
    let mut pool: Vec<Value> = december().as_array().unwrap().clone();
    pool.extend(txns(BLOCKED).as_array().unwrap().iter().rev().cloned());
    let amounts = |t: &Value| -> Vec<i64> { t["lines"].as_array().unwrap().iter().map(|l| l["amount"].as_i64().unwrap().abs()).collect() };
    let rows: Vec<Value> = pool
        .into_iter()
        .filter(|t| {
            let date = t["date"].as_str().unwrap();
            let lines = t["lines"].as_array().unwrap();
            let text = |v: &Value| v.as_str().is_some_and(|s| q.as_ref().is_some_and(|q| s.to_lowercase().contains(&q.to_lowercase())));
            let number = q.as_ref().and_then(|q| q.replace(',', "").parse::<i64>().ok());
            from.as_ref().is_none_or(|f| date >= f.as_str())
                && to.as_ref().is_none_or(|x| date <= x.as_str())
                && state.as_ref().is_none_or(|s| t["state"] == s.as_str())
                && account.as_ref().is_none_or(|a| lines.iter().any(|l| l["account"] == a.as_str()))
                && (min.is_none() && max.is_none() || amounts(t).iter().any(|v| min.is_none_or(|m| *v >= m) && max.is_none_or(|m| *v <= m)))
                && (q.is_none()
                    || text(&t["counterparty"])
                    || text(&t["memo"])
                    || lines.iter().any(|l| text(&l["account_name"]))
                    || number.is_some_and(|n| amounts(t).contains(&n)))
        })
        .collect();
    Reply::json(200, &json!({"rows": rows, "more": false}))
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
        _ => december().as_array().unwrap().iter().find(|t| t["id"] == id).cloned(),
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
            if ids.contains(&CUT) {
                return Reply::json(503, &json!({"error": "unavailable"}));
            }
            if ids.is_empty() || ids.iter().any(|i| *i != ADDED && one_txn(*i).is_none_or(|t| t["state"] != "draft")) {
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
        // 가계부식 임시 저장(ledger.draft): 없거나 보관한 계정은 거절, 이 가짜 장부에는 매입 부가세 계정이 없다
        "/ledger/draft" => {
            let live = |c: &Value| accounts().as_array().unwrap().iter().any(|a| a["code"] == *c && a["archived"] == false);
            if !live(&body["account"]) || !live(&body["category"]) {
                return reject(400, "unknown_account");
            }
            let amount = body["amount"].as_i64().unwrap_or(0);
            if let Some(v) = body["vat"].as_i64() {
                if v <= 0 || v >= amount.abs() {
                    return reject(400, "invalid_change");
                }
                if amount < 0 {
                    return reject(409, "no_vat_account");
                }
            }
            let id = if body["memo"] == CUT_MEMO { CUT } else { ADDED };
            Reply::json(200, &json!({"id": id, "date": body["date"], "state": "draft", "review": "confirmed", "version": 1}))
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
            "/ledger/txns" => {
                let state = query(&r.path, "state");
                let top = query(&r.path, "limit").and_then(|l| l.parse().ok()).unwrap_or(100);
                Value::Array(
                    txns(month).as_array().unwrap().iter().filter(|t| state.is_none_or(|s| t["state"] == s)).take(top).cloned().collect(),
                )
            }
            "/ledger/pnl" => {
                pnl(query(&r.path, "from").unwrap_or(""), query(&r.path, "to").unwrap_or(""), query(&r.path, "entity").unwrap_or(""))
            }
            "/ledger/pnl/by" => pnl_by(query(&r.path, "from").unwrap_or(""), query(&r.path, "to").unwrap_or("")),
            "/ledger/vat" => vat(query(&r.path, "year").unwrap_or("")),
            "/ledger/find" => return Some(find(&r.path)),
            _ => return Some(Reply::json(404, &json!({"error": "no_route"}))),
        };
        Some(Reply::json(200, &v))
    });
    (fake, seen, calls)
}
