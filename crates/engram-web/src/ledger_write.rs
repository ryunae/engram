//! 회계 쓰기(모듈 `ledger`, 2026-12-28 첫 묶음). 동작 표의 `ledger_*` 가 여기로 온다(`write::run` 이 넘긴다).
//!
//! 모두 사람만이다(봇은 동작 표가 403 `human_only`, 이 맥 안 문과 확인하지 않은 기기는 보기만). 주인 이름표(`actor`)와 주인 토큰으로
//! API 의 장부 쓰기를 부른다. 옛 화면과 같은 API 와 같은 DB 함수라 두 화면이 같은 장부를 쓴다.
//!
//! - 한 번에 확정(`POST /ledger/inbox/auto`): 칸 `expect`(화면이 보여 준 자동 분류 건수)를 API `POST /ledger/inbox/auto` 로.
//!   그사이 건수가 바뀌었으면 API 가 하나도 넣지 않는다(version_conflict). 넣은 묶음은 알림의 「확정 취소」로 되돌린다.
//! - 확정(`POST /ledger/inbox/{줄}/accept`): 줄은 `<가져오기>-<줄 번호>`. 칸 `category`(분류 계정, 꼭), `entity`(개인/사업, 빈 값은
//!   주체 없음), `save`(다음에도 같은 분류)가 켜져 있으면 `pattern`(거래처 키워드, 꼭)을 API `POST /ledger/inbox/accept` 로.
//! - 같은 거래(`POST /ledger/inbox/{줄}/same`): 칸 `txn`(장부에 이미 있는 확정 거래)을 `POST /ledger/inbox/skip` 의 `as: matched` 로.
//! - 제외(`POST /ledger/inbox/{줄}/skip`): `POST /ledger/inbox/skip` 의 `as: ignored`. 칸 `reason` 이 있으면 함께.
//! - 결제수단 연결(`POST /ledger/inbox/instrument`): 칸 `label`, `account`(통장이나 카드)를 `POST /ledger/instrument` 로.
//! - 분류 짝짓기(`POST /ledger/inbox/map`): 칸 `label`, `side`(in, out), `account` 를 `POST /ledger/category-map` 으로.
//! - 확정 취소(`POST /ledger/runs/{묶음}/undo`): `POST /ledger/inbox/undo`. 마감한 달에 든 묶음은 API 가 막는다.
//! - 마감(`POST /ledger/months/{달}/lock`), 마감 취소(`POST /ledger/months/{달}/unlock`, 칸 `reason` 꼭): `POST /ledger/lock|unlock`.
//!   마감을 막는 것이 남았으면 API 가 lock_blocked 로 막는다(화면은 단추를 그리지 않지만 그사이 바뀔 수 있다).
//!
//!
//! 둘째 묶음(검토, 거래 하나, 영수증, 잔액). `{id}` 는 거래 번호, 칸 `v` 는 화면이 읽은 거래 판(`expected_version`)이다.
//! - 확정(`POST /ledger/review/post`): 칸 `id`(임시 저장, 여럿, 500까지)를 `POST /ledger/post` 로. 하나라도 안 되면 하나도 안 된다.
//! - 삭제(`POST /ledger/txn/{id}/discard`): 임시 저장을 `POST /ledger/draft/discard` 로(사유는 옛 화면과 같은 「화면에서 버림」).
//! - 검토 표시(`POST /ledger/txn/{id}/review`): 칸 `review`(confirmed, needs_review, unverified)를 `POST /ledger/review` 로.
//! - 묶음 일괄 수정, 모두 확인, 확인 못 함(`POST /ledger/review/reclass|confirm|unverified`): 칸 `it`(`<번호>-<판>` 여럿)을
//!   `POST /ledger/reclass` 로. 일괄 수정은 `category`(꼭), `entity`(`=` 는 그대로, 빈 값은 주체 없음), `save` 면 `pattern` 도.
//! - 규칙 삭제(`POST /ledger/rules/drop`): 칸 `pattern`, `side` 를 `POST /ledger/rule` 의 `archived: true` 로.
//! - 거래 고치기(`POST /ledger/txn/{id}/redo`): 날짜, 거래처, 메모, 고친 까닭과 줄 칸 `l<i>.account|side|amount|entity|n` 을
//!   검사(줄 둘 이상, 금액은 0 보다 큰 수, 차변 합 = 대변 합, 이관 보류 계정 없음)한 뒤 `POST /ledger/redo` 로. 원래 줄(`n`)의
//!   프로젝트와 줄 메모는 그대로 싣고, 금액이 같으면 외화 칸도 싣는다. 받지 않으면 친 값 그대로 거래 화면을 다시 그린다.
//! - 거래 취소(`POST /ledger/txn/{id}/void`, 칸 `reason` 꼭): `POST /ledger/void`.
//! - 영수증 붙이기(`POST /ledger/txn/{id}/receipts`, multipart 파일 칸 `file`, 사진이나 PDF, 10MB까지): `POST /ledger/receipt` 에
//!   name, mime, hex 로 한 번에. 빼기(`POST /ledger/txn/{id}/receipts/{file}/drop`): `POST /ledger/receipt/drop`.
//! - 잔액 맞추기(`POST /ledger/balances/fix`): 칸 `account`, `as_of`, `balance` 를 `POST /ledger/opening` 으로.
//!
//! 셋째 묶음(내역 손으로 넣기, 옛 화면 거래 입력과 같다).
//! - 내역 추가(`POST /ledger/txns/add`): 칸 `amount`(원, 부호 없이), `date`, `account`(통장/카드), `category`, `entity`, `counterparty`,
//!   `memo`, `vat`(세액) 또는 `vat10`(금액의 11분의 1, 반올림), `draft`. 분류 계정의 종류로 방향을 정한다: 수입이면 통장/카드에
//!   들어온 돈(+), 지출이면 나간 돈(-), 통장·카드·자본이면 이체(보내는 통장/카드에서 나간 돈, 세액은 넣지 않는다). 가계부식
//!   본문으로 `POST /ledger/draft` 를 부르고 `draft` 가 아니면 바로 `POST /ledger/post` 로 확정한다. 확정이 안 되면 임시 저장은
//!   남고 그렇게 알린다(`ledger_post_held`, 검토에서 확정). 받지 않으면 친 값 그대로 내역 화면을 다시 그린다.
//!
//! 답: 화면 양식(HTML)은 303 으로 받은 내역(`/ledger/inbox`), 검토, 그 거래, 잔액, 그 달 마감 화면에 돌아가 알림을 띄운다.
//! `.json`·`.md`(Accept)로 물으면 결과를 바로 준다. 설정에서 회계 모듈이 꺼져 있으면 없는 주소(404 페이지)다.

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::json::{Value, dumps_indent};

use axum::body::to_bytes;
use axum::extract::Request;

use crate::Web;
use crate::actions::{Action, find};
use crate::api::{ApiFail, bearer};
use crate::format::Format;
use crate::guard::Caller;
use crate::ledger::{HOLD_SUFFIX, is_month, month_label, row_key};
use crate::upload::{FILE_MAX, MIME_MAX, UPLOAD_MAX};
use crate::views::ledger::{BALANCES, CLOSE, EDIT_LINES, INBOX, POST_TOP, REVIEW, TXNS, on, txn_href};
use crate::words;

/// 거절: (상태 코드, 알림 코드).
pub(crate) type Fail = (u16, &'static str);

/// 계정·개인/사업 코드의 길이 한도(DB 코드는 이보다 짧다).
const CODE_MAX: usize = 64;
/// 거래처 키워드 한도(옛 화면과 같다).
const PATTERN_MAX: usize = 100;
/// 사유 한도.
const REASON_MAX: usize = 200;
/// 결제수단·분류 이름 한도.
const LABEL_MAX: usize = 80;
/// 제외할 때 사유 칸을 비워 두면 남기는 사유. API 는 제외(ignored)에 사유를 꼭 받는다. 옛 화면과 같은 글이다.
const SKIP_REASON: &str = "화면에서 제외";
/// 임시 저장을 지울 때 남기는 사유(옛 화면과 같은 글).
const DISCARD_REASON: &str = "화면에서 버림";
/// 거래를 고칠 때 까닭 칸을 비우면 남기는 까닭(옛 화면과 같은 글).
const REDO_REASON: &str = "검토에서 고침";
/// 거래처, 메모 한도(DB `txn_fields` 와 같다).
const COUNTERPARTY_MAX: usize = 200;
const MEMO_MAX: usize = 500;

/// API 의 거절 코드 가운데 화면이 따로 알리는 것(`kb_reject:<코드>` 를 `ledger_<코드>` 로).
const API_CODES: &[(&str, &str)] = &[
    ("version_conflict", "ledger_auto_changed"),
    ("not_waiting", "ledger_not_waiting"),
    ("unknown_instrument", "ledger_unknown_instrument"),
    ("no_category", "ledger_need_category"),
    ("period_locked", "ledger_period_locked"),
    ("lock_blocked", "ledger_lock_blocked"),
    ("already_locked", "ledger_already_locked"),
    ("not_locked", "ledger_not_locked"),
    ("run_changed", "ledger_run_changed"),
    ("already_matched", "ledger_already_matched"),
    ("not_posted", "ledger_not_posted"),
    ("unknown_account", "ledger_unknown_account"),
    ("unknown_entity", "ledger_unknown_entity"),
    ("gateway_rule", "ledger_gateway_rule"),
    ("not_found", "ledger_not_found"),
    ("unbalanced", "ledger_unbalanced"),
    ("txn_closed", "ledger_txn_closed"),
    ("txn_posted", "ledger_txn_posted"),
    ("not_draft", "ledger_not_draft"),
    ("not_simple", "ledger_not_simple"),
    ("not_migrated", "ledger_not_migrated"),
    ("no_vat_account", "ledger_no_vat_account"),
    ("not_a_project", "ledger_not_a_project"),
    ("account_taken", "ledger_account_taken"),
    ("account_in_use", "ledger_account_in_use"),
    ("vat_taken", "ledger_vat_taken"),
];

/// 해낸 것.
#[derive(Clone)]
pub(crate) struct Did {
    pub(crate) code: &'static str,
    /// 알림에 넣는 건수(한 번에 확정, 임시 저장 확정, 묶음, 시작 세트로 만든 계정).
    pub(crate) n: usize,
    /// 한 번에 확정한 묶음(알림의 취소).
    pub(crate) run: Option<String>,
    /// API 의 답 그대로(.json 의 `result`).
    pub(crate) out: Value,
    /// 돌아갈 곳 대신 갈 곳(고친 거래는 새 거래 화면).
    pub(crate) goto: Option<String>,
}

pub(crate) fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.trim())
}

fn digits(v: &str) -> bool {
    !v.is_empty() && v.len() <= 18 && v.bytes().all(|b| b.is_ascii_digit()) && !v.starts_with('0')
}

fn num(v: &str) -> Value {
    Value::int(v.parse::<i128>().unwrap_or(0))
}

pub(crate) fn fits(v: &str, max: usize) -> bool {
    v.chars().count() <= max && !v.chars().any(char::is_control)
}

/// 고른 계정 코드 하나. 비었으면 `need`, 모양이 틀리면 ledger_invalid.
fn code_of<'a>(form: &'a [(String, String)], k: &str, need: &'static str) -> Result<&'a str, Fail> {
    code(form, k, need)
}

/// 고른 계정 코드 하나. 비었으면 `need`, 모양이 틀리면 ledger_invalid.
fn code<'a>(form: &'a [(String, String)], k: &str, need: &'static str) -> Result<&'a str, Fail> {
    let v = field(form, k).filter(|v| !v.is_empty()).ok_or((400, need))?;
    if !fits(v, CODE_MAX) || v.ends_with(HOLD_SUFFIX) {
        return Err((400, "ledger_invalid"));
    }
    Ok(v)
}

fn int_of(v: &Value, k: &str) -> Option<String> {
    match v {
        Value::Dict(m) => match m.get(k) {
            Some(Value::Int(n)) => Some(n.clone()),
            Some(Value::Str(s)) if digits(s) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn count_of(v: &Value, k: &str) -> usize {
    int_of(v, k).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn truthy(v: &Value, k: &str) -> bool {
    matches!(v, Value::Dict(m) if matches!(m.get(k), Some(Value::Bool(true))) || matches!(m.get(k), Some(Value::Dict(_))))
}

pub(crate) fn fail_of(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(401, _) => (401, "ledger_no_token"),
        ApiFail::Refused(403, w) if w == "not_owner" || w == "actor_mismatch" => (403, "not_owner"),
        ApiFail::Refused(403, _) => (403, "ledger_no_token"),
        ApiFail::Refused(st, w) if w.starts_with("invalid_change") => (*st, "ledger_invalid"),
        ApiFail::Refused(st, w) => match API_CODES.iter().find(|(c, _)| c == w) {
            Some((_, to)) => (*st, *to),
            None if *st == 400 => (400, "ledger_invalid"),
            None => e.status(),
        },
        _ => e.status(),
    }
}

/// 받은 줄 하나(`rows` 칸).
fn rows(key: &str) -> Result<Value, Fail> {
    let (imp, row) = row_key(key).ok_or((404, "ledger_not_found"))?;
    Ok(Value::List(vec![Value::dict([("import_id", num(imp)), ("row_no", num(row))])]))
}

fn body(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

pub(crate) async fn call(web: &Web, b: Option<String>, path: &str, v: Value) -> Result<Value, Fail> {
    web.api.send(b, "POST", path, &v).await.map_err(fail_of)
}

/// 경로의 거래 번호.
fn txn_of(v: &str) -> Result<&str, Fail> {
    if digits(v) { Ok(v) } else { Err((404, "ledger_not_found")) }
}

/// 화면이 읽은 거래 판(칸 `v`).
fn version(form: &[(String, String)]) -> Result<&str, Fail> {
    field(form, "v").filter(|v| digits(v) && v.len() <= 9).ok_or((400, "bad_form"))
}

/// 묶음 거래(칸 `it` = `<번호>-<판>`, 1~500개).
fn group_items(form: &[(String, String)]) -> Result<Vec<Value>, Fail> {
    let its: Vec<&str> = form.iter().filter(|(k, _)| k == "it").map(|(_, v)| v.trim()).collect();
    if its.is_empty() {
        return Err((400, "ledger_need_items"));
    }
    if its.len() > POST_TOP {
        return Err((400, "bad_form"));
    }
    its.iter()
        .map(|it| match it.split_once('-') {
            Some((i, v)) if digits(i) && digits(v) && v.len() <= 9 => Ok(Value::dict([("id", num(i)), ("version", num(v))])),
            _ => Err((400, "bad_form")),
        })
        .collect()
}

/// `2026-12-28` 꼴의 날짜(있는 날짜만).
fn day_of(v: &str) -> Result<&str, Fail> {
    let v = v.trim();
    let shape = v.len() == 10 && v.as_bytes()[4] == b'-' && v.as_bytes()[7] == b'-';
    if shape && v.parse::<jiff::civil::Date>().is_ok() { Ok(v) } else { Err((400, "ledger_bad_date")) }
}

/// 원 단위 금액 글(쉼표와 띄어쓰기는 뺀다). 부호는 받지 않는다.
fn won_of(v: &str) -> Option<i128> {
    let d: String = v.chars().filter(|c| !matches!(c, ',' | ' ')).collect();
    (!d.is_empty() && d.len() <= 15 && d.bytes().all(|c| c.is_ascii_digit())).then(|| d.parse().ok()).flatten()
}

/// 잔액(마이너스 통장이면 - 를 붙인다).
fn balance_of(v: &str) -> Result<i128, Fail> {
    let v = v.trim();
    let (neg, rest) = match v.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, v),
    };
    let x = won_of(rest).ok_or((400, "ledger_need_balance"))?;
    Ok(if neg { -x } else { x })
}

/// 원래 거래의 줄 하나(번호로).
fn old_line<'a>(was: &'a Value, n: &str) -> Option<&'a Value> {
    match was {
        Value::Dict(m) => match m.get("lines") {
            Some(Value::List(ls)) => ls.iter().find(|l| int_of(l, "n").as_deref() == Some(n)),
            _ => None,
        },
        _ => None,
    }
}

fn get_in<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k).filter(|x| !matches!(x, Value::Null)),
        _ => None,
    }
}

fn str_in<'a>(v: &'a Value, k: &str) -> &'a str {
    match get_in(v, k) {
        Some(Value::Str(s)) => s,
        _ => "",
    }
}

/// 거래 고치기 양식을 `ledger.redo` 본문으로(날짜, 거래처, 메모, 까닭, 줄). 검사는 DB 와 같고 먼저 해서 알림을 또렷하게 한다.
fn redo_body(form: &[(String, String)], was: &Value) -> Result<Vec<(&'static str, Value)>, Fail> {
    let date = day_of(field(form, "date").unwrap_or(""))?;
    let cp = field(form, "counterparty").unwrap_or("");
    let memo = field(form, "memo").unwrap_or("");
    let reason = field(form, "reason").filter(|r| !r.is_empty()).unwrap_or(REDO_REASON);
    if !fits(cp, COUNTERPARTY_MAX) || !fits(memo, MEMO_MAX) || !fits(reason, REASON_MAX) {
        return Err((400, "ledger_invalid"));
    }
    let mut lines = Vec::new();
    let mut total: i128 = 0;
    for i in 0..EDIT_LINES {
        let get = |k: &str| field(form, &format!("l{i}.{k}")).unwrap_or("");
        let (account, amount) = (get("account"), get("amount"));
        // 금액을 비운 줄은 뺀다(빈 줄, 지운 줄)
        if amount.is_empty() {
            continue;
        }
        if account.is_empty() {
            return Err((400, "ledger_line_account"));
        }
        if account.ends_with(HOLD_SUFFIX) {
            return Err((400, "ledger_held_account"));
        }
        if !fits(account, CODE_MAX) {
            return Err((400, "ledger_invalid"));
        }
        let x = won_of(amount).filter(|x| *x > 0).ok_or((400, "ledger_bad_amount"))?;
        let x = match get("side") {
            "debit" => x,
            "credit" => -x,
            _ => return Err((400, "bad_form")),
        };
        total += x;
        let mut l: Vec<(&str, Value)> = vec![("account", Value::str(account)), ("amount", Value::int(x))];
        match get("entity") {
            "" => {}
            e if fits(e, CODE_MAX) => l.push(("entity", Value::str(e))),
            _ => return Err((400, "ledger_invalid")),
        }
        // 원래 줄의 프로젝트와 줄 메모는 그대로, 외화 칸은 금액이 같을 때만 싣는다
        if let Some(o) = Some(get("n")).filter(|n| digits(n)).and_then(|n| old_line(was, n)) {
            if let Some(p) = get_in(o, "project_id") {
                l.push(("project_id", p.clone()));
            }
            if !str_in(o, "memo").is_empty() {
                l.push(("memo", Value::str(str_in(o, "memo"))));
            }
            let same = matches!(get_in(o, "amount"), Some(Value::Int(a)) if a.parse::<i128>().ok() == Some(x));
            if same && get_in(o, "amount_original").is_some() && get_in(o, "currency_original").is_some() {
                for k in ["amount_original", "currency_original", "fx_rate"] {
                    if let Some(v) = get_in(o, k) {
                        l.push((k, v.clone()));
                    }
                }
            }
        }
        lines.push(body(l));
    }
    if lines.len() < 2 {
        return Err((400, "ledger_need_lines"));
    }
    if total != 0 {
        return Err((400, "ledger_unbalanced"));
    }
    let mut p = vec![("date", Value::str(date)), ("memo", Value::str(memo)), ("reason", Value::str(reason)), ("lines", Value::List(lines))];
    if cp != str_in(was, "counterparty").trim() {
        // 거래처 글을 바꾸면 옛 거래처 항목 연결은 끊는다
        p.push(("counterparty_item", Value::Null));
    }
    p.push(("counterparty", Value::str(cp)));
    Ok(p)
}

/// 영수증 붙이기(multipart 본문)의 파일 읽기. 본문은 여기서 읽는다(다른 쓰기의 칸 읽기보다 한도가 크다).
async fn receipt_read(req: Request) -> Result<crate::upload::Upload, Fail> {
    let ctype = req.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    let boundary = crate::upload::boundary(&ctype).ok_or((400, "bad_form"))?;
    let raw = to_bytes(req.into_body(), UPLOAD_MAX).await.map_err(|_| (413, "ledger_big_file"))?;
    crate::upload::parse(&raw, &boundary, "file").map_err(|e| if e == "no_file" { (400, "ledger_need_file") } else { (400, "bad_form") })
}

/// 읽은 영수증 파일을 거래에 붙인다(`POST /ledger/receipt`).
async fn receipt_add(web: &Web, who: &Caller, txn: &str, up: &crate::upload::Upload) -> Result<Did, Fail> {
    let owner = web.cfg.owner.as_deref().map(Value::str).ok_or((403, "not_owner"))?;
    let txn = txn_of(txn)?;
    if up.bytes.len() > FILE_MAX {
        return Err((413, "ledger_big_file"));
    }
    let mime = up.mime.trim().to_ascii_lowercase();
    if mime.len() > MIME_MAX || !(mime.starts_with("image/") || mime == "application/pdf") {
        return Err((400, "ledger_bad_file"));
    }
    let name = crate::upload::file_name(&up.name);
    if name.is_empty() {
        return Err((400, "ledger_need_file"));
    }
    let p = vec![
        ("txn_id", num(txn)),
        ("name", Value::str(&name)),
        ("mime", Value::str(&mime)),
        ("hex", Value::str(crate::upload::hex(&up.bytes))),
        ("actor", owner),
    ];
    let b = bearer(who, || web.cfg.owner_token());
    let out = web.api.send_file(b, "/ledger/receipt", &body(p)).await.map_err(fail_of)?;
    Ok(Did { code: "ledger_receipt", n: 0, run: None, out, goto: None })
}

/// 켜는 칸(체크 상자, 숨은 칸) 값.
fn on_flag(form: &[(String, String)], k: &str) -> bool {
    matches!(field(form, k), Some("1" | "on" | "true"))
}

/// 계정 목록(`GET /ledger/accounts`)에서 코드 하나의 종류.
fn kind_in<'a>(accounts: &'a Value, code: &str) -> Option<&'a str> {
    match accounts {
        Value::List(l) => l.iter().find(|a| str_in(a, "code") == code).map(|a| str_in(a, "type")),
        _ => None,
    }
}

/// 내역 추가 양식을 가계부식 `ledger.draft` 본문으로. `accounts` 는 지금 계정 목록이다(분류 종류로 방향을 정한다).
fn add_body(form: &[(String, String)], accounts: &Value) -> Result<Vec<(&'static str, Value)>, Fail> {
    let amount = won_of(field(form, "amount").unwrap_or("")).filter(|x| *x > 0).ok_or((400, "ledger_bad_amount"))?;
    let date = day_of(field(form, "date").unwrap_or(""))?;
    let account = code(form, "account", "ledger_need_account")?;
    let category = code(form, "category", "ledger_need_category")?;
    if account == category {
        return Err((400, "ledger_same_account"));
    }
    if !matches!(kind_in(accounts, account), Some("asset" | "liability")) {
        return Err((400, if kind_in(accounts, account).is_none() { "ledger_unknown_account" } else { "ledger_bad_kind" }));
    }
    let (signed, transfer) = match kind_in(accounts, category) {
        Some("income") => (amount, false),
        Some("expense") => (-amount, false),
        Some("asset" | "liability" | "equity") => (-amount, true),
        _ => return Err((400, "ledger_unknown_account")),
    };
    let entity = field(form, "entity").unwrap_or("");
    let cp = field(form, "counterparty").unwrap_or("");
    let memo = field(form, "memo").unwrap_or("");
    if !fits(entity, CODE_MAX) || !fits(cp, COUNTERPARTY_MAX) || !fits(memo, MEMO_MAX) {
        return Err((400, "ledger_invalid"));
    }
    // 세액: 「11분의 1로 계산」이 켜져 있으면 금액에서 셈(반올림), 아니면 친 값. 이체에는 넣지 않는다
    let vat = if transfer {
        None
    } else if on_flag(form, "vat10") {
        Some((amount + 5) / 11).filter(|v| *v > 0)
    } else {
        match field(form, "vat").unwrap_or("") {
            "" => None,
            v => Some(won_of(v).ok_or((400, "ledger_bad_vat"))?).filter(|v| *v > 0),
        }
    };
    if vat.is_some_and(|v| v >= amount) {
        return Err((400, "ledger_bad_vat"));
    }
    let mut p = vec![
        ("date", Value::str(date)),
        ("account", Value::str(account)),
        ("category", Value::str(category)),
        ("amount", Value::int(signed)),
    ];
    for (k, v) in [("entity", entity), ("counterparty", cp), ("memo", memo)] {
        if !v.is_empty() {
            p.push((k, Value::str(v)));
        }
    }
    if let Some(v) = vat {
        p.push(("vat", Value::int(v)));
    }
    Ok(p)
}

/// 동작 하나를 API 로. `vals` 는 경로의 값(줄, 묶음, 달, 거래, 파일)이다.
async fn act(web: &Web, who: &Caller, name: &str, vals: &[String], form: &[(String, String)]) -> Result<Did, Fail> {
    let first = vals.first().map_or("", String::as_str);
    let owner = web.cfg.owner.as_deref().map(Value::str).ok_or((403, "not_owner"))?;
    let b = bearer(who, || web.cfg.owner_token());
    let did = |code: &'static str, out: Value| Did { code, n: 0, run: None, out, goto: None };
    if crate::ledger_accounts::WRITES.contains(&name) {
        return crate::ledger_accounts::act(web, b, owner, name, form).await;
    }
    match name {
        "ledger_auto" => {
            let expect = field(form, "expect").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
            let out = call(web, b, "/ledger/inbox/auto", body(vec![("expect", num(expect)), ("actor", owner)])).await?;
            let run = int_of(&out, "run");
            Ok(Did { code: "ledger_auto", n: count_of(&out, "n"), run, out, goto: None })
        }
        "ledger_accept" => {
            let rows = rows(first)?;
            let category = code(form, "category", "ledger_need_category")?;
            let entity = field(form, "entity").unwrap_or("");
            if !fits(entity, CODE_MAX) {
                return Err((400, "ledger_invalid"));
            }
            let mut p = vec![("rows", rows), ("category", Value::str(category)), ("entity", Value::str(entity)), ("actor", owner)];
            let save = matches!(field(form, "save"), Some("1" | "on" | "true"));
            if save {
                let pattern = field(form, "pattern").filter(|v| !v.is_empty()).ok_or((400, "ledger_need_pattern"))?;
                if !fits(pattern, PATTERN_MAX) {
                    return Err((400, "ledger_invalid"));
                }
                p.push(("pattern", Value::str(pattern)));
            }
            let out = call(web, b, "/ledger/inbox/accept", body(p)).await?;
            Ok(did(if save && truthy(&out, "rule") { "ledger_rule" } else { "ledger_accepted" }, out))
        }
        "ledger_same" => {
            let rows = rows(first)?;
            let txn = field(form, "txn").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
            let p = vec![("rows", rows), ("as", Value::str("matched")), ("txn", num(txn)), ("actor", owner)];
            Ok(did("ledger_same", call(web, b, "/ledger/inbox/skip", body(p)).await?))
        }
        "ledger_skip" => {
            let rows = rows(first)?;
            let reason = field(form, "reason").filter(|v| !v.is_empty()).unwrap_or(SKIP_REASON);
            if !fits(reason, REASON_MAX) {
                return Err((400, "ledger_invalid"));
            }
            let p = vec![("rows", rows), ("as", Value::str("ignored")), ("reason", Value::str(reason)), ("actor", owner)];
            Ok(did("ledger_skipped", call(web, b, "/ledger/inbox/skip", body(p)).await?))
        }
        "ledger_instrument" => {
            let label = field(form, "label").filter(|v| !v.is_empty() && fits(v, LABEL_MAX)).ok_or((400, "bad_form"))?;
            let account = code(form, "account", "ledger_need_account")?;
            let p = vec![("label", Value::str(label)), ("account", Value::str(account)), ("actor", owner)];
            Ok(did("ledger_instrument", call(web, b, "/ledger/instrument", body(p)).await?))
        }
        "ledger_map" => {
            let label = field(form, "label").filter(|v| !v.is_empty() && fits(v, LABEL_MAX)).ok_or((400, "bad_form"))?;
            let side = field(form, "side").filter(|v| matches!(*v, "in" | "out")).ok_or((400, "bad_form"))?;
            let account = code(form, "account", "ledger_need_category")?;
            let p = vec![("label", Value::str(label)), ("side", Value::str(side)), ("account", Value::str(account)), ("actor", owner)];
            Ok(did("ledger_map", call(web, b, "/ledger/category-map", body(p)).await?))
        }
        "ledger_undo" => {
            if !digits(first) {
                return Err((404, "ledger_not_found"));
            }
            let p = vec![("run", num(first)), ("actor", owner)];
            Ok(did("ledger_undone", call(web, b, "/ledger/inbox/undo", body(p)).await?))
        }
        "ledger_lock" => {
            if !is_month(first) {
                return Err((404, "not_found"));
            }
            let p = vec![("month", Value::str(first)), ("actor", owner)];
            Ok(did("ledger_locked", call(web, b, "/ledger/lock", body(p)).await?))
        }
        "ledger_unlock" => {
            if !is_month(first) {
                return Err((404, "not_found"));
            }
            let reason = field(form, "reason").filter(|v| !v.is_empty()).ok_or((400, "ledger_need_reason"))?;
            if !fits(reason, REASON_MAX) {
                return Err((400, "ledger_invalid"));
            }
            let p = vec![("month", Value::str(first)), ("reason", Value::str(reason)), ("actor", owner)];
            Ok(did("ledger_unlocked", call(web, b, "/ledger/unlock", body(p)).await?))
        }
        "ledger_post" => {
            let ids: Vec<&str> = form.iter().filter(|(k, _)| k == "id").map(|(_, v)| v.trim()).collect();
            if ids.is_empty() || ids.len() > POST_TOP || !ids.iter().all(|v| digits(v)) {
                return Err((400, "bad_form"));
            }
            let p = vec![("ids", Value::List(ids.iter().map(|v| num(v)).collect())), ("actor", owner)];
            let out = call(web, b, "/ledger/post", body(p)).await?;
            Ok(Did { code: "ledger_posted", n: ids.len(), run: None, out, goto: None })
        }
        "ledger_discard" => {
            let (txn, v) = (txn_of(first)?, version(form)?);
            let p = vec![("id", num(txn)), ("expected_version", num(v)), ("reason", Value::str(DISCARD_REASON)), ("actor", owner)];
            Ok(did("ledger_discarded", call(web, b, "/ledger/draft/discard", body(p)).await?))
        }
        "ledger_review" => {
            let (txn, v) = (txn_of(first)?, version(form)?);
            let (review, code) = match field(form, "review") {
                Some("confirmed") => ("confirmed", "ledger_reviewed"),
                Some("needs_review") => ("needs_review", "ledger_marked"),
                Some("unverified") => ("unverified", "ledger_unverified"),
                _ => return Err((400, "bad_form")),
            };
            let p = vec![("id", num(txn)), ("expected_version", num(v)), ("review", Value::str(review)), ("actor", owner)];
            Ok(did(code, call(web, b, "/ledger/review", body(p)).await?))
        }
        "ledger_reclass" | "ledger_confirm" | "ledger_unverified" => {
            let items = group_items(form)?;
            let count = items.len();
            let mut p = vec![("items", Value::List(items))];
            let mut code = if name == "ledger_confirm" { "ledger_confirmed" } else { "ledger_unverified" };
            if name == "ledger_unverified" {
                p.push(("unverified", Value::Bool(true)));
            }
            if name == "ledger_reclass" {
                code = "ledger_reclassed";
                p.push(("account", Value::str(code_of(form, "category", "ledger_need_category")?)));
                match field(form, "entity").unwrap_or("=") {
                    "=" => {}
                    "" => p.push(("entity", Value::Null)),
                    e if fits(e, CODE_MAX) => p.push(("entity", Value::str(e))),
                    _ => return Err((400, "ledger_invalid")),
                }
                if matches!(field(form, "save"), Some("1" | "on" | "true")) {
                    let pattern = field(form, "pattern").filter(|v| !v.is_empty()).ok_or((400, "ledger_need_pattern"))?;
                    if !fits(pattern, PATTERN_MAX) {
                        return Err((400, "ledger_invalid"));
                    }
                    p.push(("pattern", Value::str(pattern)));
                    code = "ledger_reclass_rule";
                }
            }
            p.push(("actor", owner));
            let out = call(web, b, "/ledger/reclass", body(p)).await?;
            Ok(Did { code, n: count, run: None, out, goto: None })
        }
        "ledger_rule_drop" => {
            let pattern = field(form, "pattern").filter(|v| !v.is_empty() && fits(v, PATTERN_MAX)).ok_or((400, "bad_form"))?;
            let side = field(form, "side").filter(|v| matches!(*v, "in" | "out")).ok_or((400, "bad_form"))?;
            let p = vec![("pattern", Value::str(pattern)), ("side", Value::str(side)), ("archived", Value::Bool(true)), ("actor", owner)];
            Ok(did("ledger_rule_dropped", call(web, b, "/ledger/rule", body(p)).await?))
        }
        "ledger_redo" => {
            let (txn, v) = (txn_of(first)?, version(form)?);
            let was = web.api.get(b.clone(), format!("/ledger/txn?id={txn}")).await.map_err(fail_of)?;
            let mut p = redo_body(form, &was)?;
            p.extend([("id", num(txn)), ("expected_version", num(v)), ("actor", owner)]);
            let out = call(web, b, "/ledger/redo", body(p)).await?;
            let made = match &out {
                Value::Dict(m) => m.get("txn").and_then(|t| int_of(t, "id")),
                _ => None,
            };
            Ok(Did { code: "ledger_redone", n: 0, run: None, out, goto: made.map(|t| txn_href(&t)) })
        }
        "ledger_void" => {
            let (txn, v) = (txn_of(first)?, version(form)?);
            let reason = field(form, "reason").filter(|v| !v.is_empty()).ok_or((400, "ledger_need_void_reason"))?;
            if !fits(reason, REASON_MAX) {
                return Err((400, "ledger_invalid"));
            }
            let p = vec![("id", num(txn)), ("expected_version", num(v)), ("reason", Value::str(reason)), ("actor", owner)];
            Ok(did("ledger_voided", call(web, b, "/ledger/void", body(p)).await?))
        }
        "ledger_receipt_drop" => {
            let txn = txn_of(first)?;
            let file = vals.get(1).map(String::as_str).filter(|f| digits(f)).ok_or((404, "ledger_not_found"))?;
            let p = vec![("txn_id", num(txn)), ("file_id", num(file)), ("actor", owner)];
            Ok(did("ledger_receipt_dropped", call(web, b, "/ledger/receipt/drop", body(p)).await?))
        }
        "ledger_opening" => {
            let account = code_of(form, "account", "ledger_need_account")?;
            let as_of = day_of(field(form, "as_of").unwrap_or(""))?;
            let balance = balance_of(field(form, "balance").unwrap_or(""))?;
            let p =
                vec![("account", Value::str(account)), ("as_of", Value::str(as_of)), ("balance", Value::int(balance)), ("actor", owner)];
            let out = call(web, b, "/ledger/opening", body(p)).await?;
            let same = matches!(&out, Value::Dict(m) if matches!(m.get("diff"), Some(Value::Int(d)) if d == "0"));
            Ok(did(if same { "ledger_balance_same" } else { "ledger_opened" }, out))
        }
        "ledger_add" => {
            let accounts = web.api.get(b.clone(), "/ledger/accounts".to_owned()).await.map_err(fail_of)?;
            let mut p = add_body(form, &accounts)?;
            p.push(("actor", owner.clone()));
            let made = call(web, b.clone(), "/ledger/draft", body(p)).await?;
            let tid = int_of(&made, "id").ok_or((502, "api_broken"))?;
            let draft = on_flag(form, "draft");
            let out = if draft {
                made
            } else {
                match call(web, b, "/ledger/post", body(vec![("ids", Value::List(vec![num(&tid)])), ("actor", owner)])).await {
                    Ok(v) => v,
                    // 임시 저장은 됐고 확정만 안 되면(그사이 API 가 끊김 등) 거절로 돌려주지 않는다. 친 값을 다시 그리면 다시 눌러
                    // 임시 저장이 하나 더 생긴다. 남은 임시 저장을 알리고(검토에서 확정) 양식 열쇠도 이 답으로 묶는다
                    Err(_) => {
                        return Ok(Did { code: "ledger_post_held", n: 0, run: None, out: made, goto: Some(txn_href(&tid)) });
                    }
                }
            };
            // 화면 양식은 넣은 날의 달 내역으로 돌아간다(`back`). .json·.md 는 새 거래 주소를 준다
            Ok(Did { code: if draft { "ledger_drafted" } else { "ledger_added" }, n: 0, run: None, out, goto: Some(txn_href(&tid)) })
        }
        _ => Err((501, "not_built")),
    }
}

fn reply(status: u16, fmt: Format, text: String) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(CONTENT_TYPE, fmt.content_type())
        .header(VARY, "Accept")
        .body(Body::from(text))
        .unwrap()
}

fn see(location: String) -> Response {
    Response::builder().status(StatusCode::SEE_OTHER).header(LOCATION, location).body(Body::empty()).unwrap()
}

fn json(v: &Value) -> String {
    let mut out = dumps_indent(v);
    out.push('\n');
    out
}

/// 화면 양식이 돌아갈 곳: 마감과 마감 취소는 그 달 마감 화면, 검토 쓰기는 검토(거래 화면에서 했으면 그 거래), 거래 고치기와 취소,
/// 영수증은 그 거래, 잔액 맞추기는 잔액, 그 밖은 받은 내역.
fn back(name: &str, vals: &[String], form: &[(String, String)]) -> (String, char) {
    let first = vals.first().map_or("", String::as_str);
    let from_txn = field(form, "back") == Some("txn");
    match name {
        "ledger_lock" | "ledger_unlock" if is_month(first) => (format!("{CLOSE}?month={first}"), '&'),
        "ledger_lock" | "ledger_unlock" => (CLOSE.to_owned(), '?'),
        "ledger_discard" | "ledger_review" if from_txn && digits(first) => (txn_href(first), '?'),
        "ledger_post" if from_txn => match field(form, "id").filter(|v| digits(v)) {
            Some(t) => (txn_href(t), '?'),
            None => (REVIEW.to_owned(), '?'),
        },
        "ledger_post" | "ledger_discard" | "ledger_review" | "ledger_reclass" | "ledger_confirm" | "ledger_unverified"
        | "ledger_rule_drop" => (REVIEW.to_owned(), '?'),
        "ledger_redo" | "ledger_void" | "ledger_receipt" | "ledger_receipt_drop" if digits(first) => (txn_href(first), '?'),
        "ledger_opening" => (BALANCES.to_owned(), '?'),
        n if crate::ledger_accounts::WRITES.contains(&n) => (crate::ledger_accounts::ACCOUNTS.to_owned(), '?'),
        // 넣은 날의 달 내역으로 돌아가고, 다음 내역에 같은 통장/카드와 개인/사업을 미리 고른다
        "ledger_add" => {
            let month = field(form, "date").and_then(|d| d.get(..7)).filter(|m| is_month(m)).unwrap_or("");
            let mut q: Vec<(&str, &str)> = Vec::new();
            if !month.is_empty() {
                q.push(("month", month));
            }
            q.push(("acc", field(form, "account").unwrap_or("")));
            q.push(("ent", field(form, "entity").unwrap_or("")));
            (format!("{TXNS}?{}", engram_core::py::urlencode(&q)), '&')
        }
        _ => (INBOX.to_owned(), '?'),
    }
}

/// 받은 내역 밖의 쓰기에서 판이 다르다는 거절은 「그사이 거래가 바뀌었다」다(받은 내역의 한 번에 확정만 건수가 바뀐 것).
fn say_of(name: &str, code: &'static str) -> &'static str {
    match (name, code) {
        ("ledger_auto", c) => c,
        (_, "ledger_auto_changed") => "ledger_version_changed",
        (_, c) => c,
    }
}

/// 검사를 지난 회계 쓰기 하나. `vals` 는 경로의 `{이름}` 값, `form` 은 받은 칸이다.
pub async fn run(web: &Web, who: &Caller, action: &'static Action, vals: &[String], form: &[(String, String)], fmt: Format) -> Response {
    if !on(web) {
        return crate::views::render(web, &crate::doc::Doc::fail(404, "not_found", None), fmt);
    }
    // 내역 추가는 API 에 열쇠가 없어 두 번 누르면 거래가 둘 생긴다. 양식 열쇠로 한 번만 한다(`once`)
    let work = || act(web, who, action.name, vals, form);
    // 판(v)을 든 양식(거래 고치기, 검토, 버리기, 취소), 보여 준 건수(expect)를 든 한 번에 확정, 거래마다 판(it=번호-판)을 든
    // 묶음 수정과 확인, 임시 저장 확정, 잔액 맞추기, 묶음 번호가 주소에 든 확정 취소는 같은 것이 다시 오면(두 번 누름) 다시 하지
    // 않고 첫째의 답을 준다. 둘째를 그대로 하면 「그사이 바뀌었다」「이미 정한 내역」「임시 저장이 아닙니다」로 떠서 제 첫째가
    // 된 것을 거절로 보였다(잔액 맞추기는 대조 기록이 하나 더 남았다)
    let path = vals.join("/");
    let again = match action.name {
        "ledger_auto" | "ledger_reclass" | "ledger_confirm" | "ledger_unverified" | "ledger_post" | "ledger_opening" => {
            Some(crate::once::same_exact(who, action.name, &path, form))
        }
        "ledger_undo" => Some(crate::once::same_path(who, action.name, &path)),
        _ => crate::once::same_form(who, action.name, &path, form),
    };
    // 계정·개인/사업 추가와 시작 세트도 열쇠가 없어(둘째는 「같은 이름」으로 거절되거나 하나 더 생긴다) 양식 열쇠로 한 번만 한다
    let made = matches!(action.name, "ledger_add" | "ledger_account_add" | "ledger_entity_add" | "ledger_starter");
    let got = match (field(form, "key").filter(|k| made && crate::once::key_ok(k)), again) {
        (Some(k), _) => web.once.run(&format!("{}:{k}", action.name), (409, "ledger_busy"), work).await,
        (None, Some(k)) => web.once.again(&k, (409, "form_busy"), work).await,
        (None, None) => work().await,
    };
    // 계정 화면 양식이 API 에 닿지 못하면 친 이름을 「다시 저장」 양식으로 남긴다(돌아갈 계정 화면도 열리지 않는다)
    if let (Format::Html, true, Err((status, code))) = (fmt, crate::ledger_accounts::WRITES.contains(&action.name), &got) {
        let shown =
            [("name", words::LG_F_NAME, false), ("institution", words::LG_F_INSTITUTION, false), ("holder", words::LG_F_HOLDER, false)];
        if let Some(mut d) = crate::doc::Doc::kept(*status, code, action.path.to_owned(), form, &shown) {
            crate::views::fill_menu(web, who, &mut d).await;
            return crate::views::render(web, &d, Format::Html);
        }
    }
    // 거래 고치기, 내역 추가를 받지 않으면 친 값 그대로 그 화면을 다시 그린다(친 칸을 잃지 않게)
    if let (Format::Html, "ledger_redo" | "ledger_add", Err((status, code))) = (fmt, action.name, &got) {
        let first = vals.first().map_or("", String::as_str);
        let code = say_of(action.name, code);
        let month = field(form, "date").and_then(|d| d.get(..7)).filter(|m| is_month(m));
        let ask = crate::views::ledger::Ask { did: None, say: Some(code), n: None, run: None, month, look: Default::default() };
        let mut d = if action.name == "ledger_add" {
            crate::views::ledger::txns(web, who, &ask, Some(form)).await
        } else {
            crate::views::ledger::txn(web, who, first, &ask, Some(form)).await
        };
        if d.error.is_none() {
            d.status = *status;
        } else if let Some(f) = d.fail_mut() {
            // 화면을 다시 그리지 못했으면(API 가 꺼짐 등) 친 값을 거절 페이지에 남긴다. 고른 칸(통장, 분류)은 숨은 칸으로 간다
            let shown = [
                ("amount", words::LG_T_AMOUNT, false),
                ("date", words::LG_T_DATE, false),
                ("counterparty", words::LG_T_COUNTERPARTY, false),
                ("memo", words::LG_T_MEMO, false),
            ];
            let to = if action.name == "ledger_add" {
                crate::actions::find("ledger_add").path.to_owned()
            } else {
                format!("{}/redo", txn_href(first))
            };
            f.kept = Some(crate::doc::Kept::of(to, form, &shown));
        }
        crate::views::fill_menu(web, who, &mut d).await;
        return crate::views::render(web, &d, Format::Html);
    }
    finish(action, vals, form, fmt, got)
}

/// 영수증 붙이기(multipart). 본문을 여기서 읽어 다른 쓰기와 같은 답을 준다.
pub async fn receipt(web: &Web, who: &Caller, action: &'static Action, vals: &[String], req: Request, fmt: Format) -> Response {
    if !on(web) {
        return crate::views::render(web, &crate::doc::Doc::fail(404, "not_found", None), fmt);
    }
    let txn = vals.first().map_or("", String::as_str);
    // 두 번 누르면 같은 영수증이 둘 붙는다(API 에 열쇠가 없다). 양식 열쇠로 한 번만 한다(`once`)
    let got = match receipt_read(req).await {
        Ok(up) => match up.fields.iter().find(|(k, _)| k == "key").map(|(_, v)| v.as_str()).filter(|k| crate::once::key_ok(k)) {
            Some(k) => web.once.run(&format!("{}:{k}", action.name), (409, "ledger_busy"), || receipt_add(web, who, txn, &up)).await,
            None => receipt_add(web, who, txn, &up).await,
        },
        Err(e) => Err(e),
    };
    finish(action, vals, &[], fmt, got)
}

fn finish(action: &'static Action, vals: &[String], form: &[(String, String)], fmt: Format, got: Result<Did, Fail>) -> Response {
    let first = vals.first().map_or("", String::as_str);
    let month = if is_month(first) { month_label(first) } else { String::new() };
    let got = got.map_err(|(st, code)| (st, say_of(action.name, code)));
    match (fmt, got) {
        (Format::Html, Ok(d)) => {
            let (to, sep) = match &d.goto {
                Some(g) if action.name != "ledger_add" => (g.clone(), '?'),
                _ => back(action.name, vals, form),
            };
            let mut to = format!("{to}{sep}did={}", d.code);
            if matches!(
                d.code,
                "ledger_auto" | "ledger_posted" | "ledger_reclassed" | "ledger_reclass_rule" | "ledger_confirmed" | "ledger_started_set"
            ) {
                to.push_str(&format!("&n={}", d.n));
            }
            if let Some(r) = &d.run {
                to.push_str(&format!("&run={r}"));
            }
            see(to)
        }
        (Format::Html, Err((_, code))) => {
            let (to, sep) = back(action.name, vals, form);
            see(format!("{to}{sep}say={code}"))
        }
        (Format::Json, Ok(d)) => {
            let undo = d.run.as_deref().and_then(|r| find("ledger_undo").path_with(&[r]));
            reply(
                200,
                fmt,
                json(&Value::dict([
                    ("ok", Value::Bool(true)),
                    ("did", Value::str(d.code)),
                    ("text", Value::str(words::lg_did(d.code, d.n, &month))),
                    ("result", d.out),
                    (
                        "undo",
                        undo.map_or(Value::Null, |p| {
                            Value::dict([("name", Value::str("ledger_undo")), ("method", Value::str("POST")), ("path", Value::str(p))])
                        }),
                    ),
                    ("goto", d.goto.as_deref().map_or(Value::Null, Value::str)),
                ])),
            )
        }
        (fmt, Ok(d)) => {
            let mut md = format!("# {}\n", words::lg_did(d.code, d.n, &month));
            if let Some(p) = d.run.as_deref().and_then(|r| find("ledger_undo").path_with(&[r])) {
                md.push_str(&format!("\n- {}: `POST {p}`\n", words::LG_ACT_UNDO));
            }
            if let Some(g) = &d.goto {
                md.push_str(&format!("\n- [{}]({g})\n", words::LG_ACT_OPEN_TXN));
            }
            reply(200, fmt, md)
        }
        (Format::Json, Err((status, code))) => {
            reply(status, Format::Json, json(&Value::dict([("error", Value::str(code)), ("text", Value::str(words::lg_say(code)))])))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::lg_say(code))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_refusals_read_as_ledger_codes() {
        let r = |st: u16, w: &str| fail_of(ApiFail::Refused(st, w.to_owned()));
        assert_eq!(r(409, "version_conflict"), (409, "ledger_auto_changed"));
        assert_eq!(r(409, "lock_blocked"), (409, "ledger_lock_blocked"));
        assert_eq!(r(400, "invalid_change"), (400, "ledger_invalid"));
        assert_eq!(r(400, "unknown_account"), (400, "ledger_unknown_account"));
        assert_eq!(r(400, "bad_request"), (400, "ledger_invalid"));
        assert_eq!(r(404, "not_found"), (404, "ledger_not_found"));
        assert_eq!(r(401, "bad_token"), (401, "ledger_no_token"));
        assert_eq!(r(403, "token_scope"), (403, "ledger_no_token"));
        assert_eq!(r(403, "not_owner"), (403, "not_owner"));
        // 알림 글이 다 있다
        for (_, to) in API_CODES {
            assert!(crate::views::ledger::SAY_CODES.contains(to), "{to}");
        }
    }

    #[test]
    fn form_values_are_checked_before_the_api() {
        let f = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect::<Vec<_>>();
        assert_eq!(code(&f(&[("category", " EXP.FOOD ")]), "category", "ledger_need_category"), Ok("EXP.FOOD"));
        assert_eq!(code(&f(&[]), "category", "ledger_need_category"), Err((400, "ledger_need_category")));
        assert_eq!(code(&f(&[("category", "OLD.MIGRATE.HOLD")]), "category", "x"), Err((400, "ledger_invalid")));
        assert!(rows("12-3").is_ok());
        assert_eq!(rows("12/3").err(), Some((404, "ledger_not_found")));
        assert!(!digits("012") && digits("12") && !digits(""));
        let v = |x: &str| vec![x.to_owned()];
        assert_eq!(back("ledger_lock", &v("2026-12"), &[]), ("/ledger/close?month=2026-12".to_owned(), '&'));
        assert_eq!(back("ledger_accept", &v("12-3"), &[]), ("/ledger/inbox".to_owned(), '?'));
        assert_eq!(back("ledger_review", &v("7001"), &f(&[("back", "txn")])), ("/ledger/txn/7001".to_owned(), '?'));
        assert_eq!(back("ledger_review", &v("7001"), &[]), ("/ledger/review".to_owned(), '?'));
        assert_eq!(back("ledger_post", &[], &f(&[("id", "7001"), ("back", "txn")])), ("/ledger/txn/7001".to_owned(), '?'));
        assert_eq!(back("ledger_receipt_drop", &[v("7001"), v("900")].concat(), &[]), ("/ledger/txn/7001".to_owned(), '?'));
        assert_eq!(back("ledger_opening", &[], &[]), ("/ledger/balances".to_owned(), '?'));
        assert_eq!(back("ledger_account_keep", &[], &[]), ("/ledger/accounts".to_owned(), '?'));
        assert_eq!(back("ledger_starter", &[], &[]), ("/ledger/accounts".to_owned(), '?'));
        assert_eq!(say_of("ledger_review", "ledger_auto_changed"), "ledger_version_changed");
        assert_eq!(say_of("ledger_auto", "ledger_auto_changed"), "ledger_auto_changed");
    }
}
