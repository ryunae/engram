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
//! 답: 화면 양식(HTML)은 303 으로 받은 내역(`/ledger/inbox`)이나 그 달 마감 화면(`/ledger/close?month=`)에 돌아가 알림을 띄운다.
//! `.json`·`.md`(Accept)로 물으면 결과를 바로 준다. 설정에서 회계 모듈이 꺼져 있으면 없는 주소(404 페이지)다.

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::json::{Value, dumps_indent};

use crate::Web;
use crate::actions::{Action, find};
use crate::api::{ApiFail, bearer};
use crate::format::Format;
use crate::guard::Caller;
use crate::ledger::{HOLD_SUFFIX, is_month, month_label, row_key};
use crate::views::ledger::{CLOSE, INBOX, on};
use crate::words;

/// 거절: (상태 코드, 알림 코드).
type Fail = (u16, &'static str);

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
];

/// 해낸 것.
struct Did {
    code: &'static str,
    /// 알림에 넣는 건수(한 번에 확정).
    n: usize,
    /// 한 번에 확정한 묶음(알림의 취소).
    run: Option<String>,
    /// API 의 답 그대로(.json 의 `result`).
    out: Value,
}

fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.trim())
}

fn digits(v: &str) -> bool {
    !v.is_empty() && v.len() <= 18 && v.bytes().all(|b| b.is_ascii_digit()) && !v.starts_with('0')
}

fn num(v: &str) -> Value {
    Value::int(v.parse::<i128>().unwrap_or(0))
}

fn fits(v: &str, max: usize) -> bool {
    v.chars().count() <= max && !v.chars().any(char::is_control)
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

fn fail_of(e: ApiFail) -> Fail {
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

async fn call(web: &Web, b: Option<String>, path: &str, v: Value) -> Result<Value, Fail> {
    web.api.send(b, "POST", path, &v).await.map_err(fail_of)
}

/// 동작 하나를 API 로. `first` 는 경로의 첫 값(줄, 묶음, 달)이다.
async fn act(web: &Web, who: &Caller, name: &str, first: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    let owner = web.cfg.owner.as_deref().map(Value::str).ok_or((403, "not_owner"))?;
    let b = bearer(who, || web.cfg.owner_token());
    let did = |code: &'static str, out: Value| Did { code, n: 0, run: None, out };
    match name {
        "ledger_auto" => {
            let expect = field(form, "expect").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
            let out = call(web, b, "/ledger/inbox/auto", body(vec![("expect", num(expect)), ("actor", owner)])).await?;
            let run = int_of(&out, "run");
            Ok(Did { code: "ledger_auto", n: count_of(&out, "n"), run, out })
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

/// 화면 양식이 돌아갈 곳: 마감과 마감 취소는 그 달 마감 화면, 그 밖은 받은 내역.
fn back(name: &str, first: &str) -> (String, char) {
    match name {
        "ledger_lock" | "ledger_unlock" if is_month(first) => (format!("{CLOSE}?month={first}"), '&'),
        "ledger_lock" | "ledger_unlock" => (CLOSE.to_owned(), '?'),
        _ => (INBOX.to_owned(), '?'),
    }
}

/// 검사를 지난 회계 쓰기 하나. `vals` 는 경로의 `{이름}` 값, `form` 은 받은 칸이다.
pub async fn run(web: &Web, who: &Caller, action: &'static Action, vals: &[String], form: &[(String, String)], fmt: Format) -> Response {
    if !on(web) {
        return crate::views::render(web, &crate::doc::Doc::fail(404, "not_found", None), fmt);
    }
    let first = vals.first().map_or("", String::as_str);
    let got = act(web, who, action.name, first, form).await;
    let month = if is_month(first) { month_label(first) } else { String::new() };
    match (fmt, got) {
        (Format::Html, Ok(d)) => {
            let (to, sep) = back(action.name, first);
            let mut to = format!("{to}{sep}did={}", d.code);
            if d.code == "ledger_auto" {
                to.push_str(&format!("&n={}", d.n));
                if let Some(r) = &d.run {
                    to.push_str(&format!("&run={r}"));
                }
            }
            see(to)
        }
        (Format::Html, Err((_, code))) => {
            let (to, sep) = back(action.name, first);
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
                ])),
            )
        }
        (fmt, Ok(d)) => {
            let mut md = format!("# {}\n", words::lg_did(d.code, d.n, &month));
            if let Some(p) = d.run.as_deref().and_then(|r| find("ledger_undo").path_with(&[r])) {
                md.push_str(&format!("\n- {}: `POST {p}`\n", words::LG_ACT_UNDO));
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
        assert_eq!(back("ledger_lock", "2026-12"), ("/ledger/close?month=2026-12".to_owned(), '&'));
        assert_eq!(back("ledger_accept", "12-3"), ("/ledger/inbox".to_owned(), '?'));
    }
}
