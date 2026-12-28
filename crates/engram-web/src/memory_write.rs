//! 기억 쓰기(2026-12-28 옛 화면 `/memory` 에서 옮김). 동작 표의 `memory_*` 가 여기로 온다(`write::run` 이 넘긴다).
//!
//! 모두 사람만이다(봇은 동작 표가 403 `human_only`, 이 맥 안 문과 확인하지 않은 기기는 보기만). 주인 토큰과 주인 이름표로 API 를
//! 부른다. 받아들이기는 기억 제안의 태그 「확인필요」를 떼는 것이고 DB(`core.memory_confirm`)도 주인만 받는다. 옛 화면과 같은 쓰기다.
//!
//! - 받아들이기(`POST /memory/confirm`): 칸 `m` = `<번호>-<판>`(여럿, 200개까지). 하나씩 `GET /item` 으로 틀 「기억」과 태그
//!   「확인필요」, 판을 본 뒤 `PUT /item` 으로 그 태그만 뗀다. 여럿이면 그사이 바뀌었거나 이미 받아들인 것은 두고 센다
//!   (하나면 그 까닭으로 거절한다).
//! - 대체하며 받아들이기(`POST /memory/{id}/replace`): 칸 `v`(제안의 판), `to`(대체할 확인한 기억). 대체 연결(`POST /link`,
//!   supersedes)을 단 뒤 받아들인다. 대체된 기억은 다른 봇에게 나가지 않는다(`core.memory_hidden`).
//!
//! 답: 화면 양식(HTML)은 303 으로 기억 화면(숨은 칸 `look` 의 거르기 그대로)에 돌아가 알림을 띄운다. `.json`·`.md`(Accept)는 결과를
//! 바로 준다.

use axum::body::Body;
use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, VARY};
use axum::response::Response;
use engram_core::TRIAGE_TAG;
use engram_core::json::{Value, dumps_indent};

use crate::Web;
use crate::actions::Action;
use crate::api::{ApiFail, bearer};
use crate::format::Format;
use crate::guard::Caller;
use crate::ledger::{id, list, s};
use crate::memory::{Look, PICK_TOP};
use crate::views::memory::PATH;
use crate::words;

/// 거절: (상태 코드, 알림 코드).
type Fail = (u16, &'static str);

/// 기억 노트의 틀 이름(DB 값).
const MEMORY_TYPE: &str = "기억";

struct Did {
    code: &'static str,
    /// 받아들인 기억 번호.
    ids: Vec<String>,
    skip: usize,
}

fn digits(v: &str) -> bool {
    !v.is_empty() && v.len() <= 18 && v.bytes().all(|b| b.is_ascii_digit())
}

fn field<'a>(form: &'a [(String, String)], k: &str) -> Option<&'a str> {
    form.iter().find(|(n, _)| n == k).map(|(_, v)| v.trim())
}

fn num(v: &str) -> Value {
    Value::Int(v.to_owned())
}

fn dict(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn fail_of(e: ApiFail) -> Fail {
    match &e {
        ApiFail::Refused(409, w) if w == "version_conflict" => (409, "version_conflict"),
        ApiFail::Refused(404, _) => (404, "not_found"),
        ApiFail::Refused(403, w) if w == "memory_owner_only" || w == "not_owner" || w == "actor_mismatch" => (403, "not_owner"),
        _ => e.status(),
    }
}

/// 받는 칸 `m`(`<번호>-<판>`, 같은 번호는 한 번).
fn picks(form: &[(String, String)]) -> Result<Vec<(String, String)>, Fail> {
    let raw: Vec<&str> = form.iter().filter(|(k, _)| k == "m").map(|(_, v)| v.trim()).filter(|v| !v.is_empty()).collect();
    if raw.is_empty() {
        return Err((400, "memory_none"));
    }
    if raw.len() > PICK_TOP {
        return Err((400, "memory_too_many"));
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for m in raw {
        match m.split_once('-') {
            Some((i, v)) if digits(i) && digits(v) => {
                if !out.iter().any(|(x, _)| x == i) {
                    out.push((i.to_owned(), v.to_owned()));
                }
            }
            _ => return Err((400, "bad_form")),
        }
    }
    Ok(out)
}

fn tags(item: &Value) -> Vec<String> {
    list(item, "tags").iter().filter_map(|t| if let Value::Str(t) = t { Some(t.clone()) } else { None }).collect()
}

fn is_memory(item: &Value) -> bool {
    s(item, "kind") == "note" && s(item, "type") == MEMORY_TYPE && s(item, "status") != "cancelled"
}

/// 기억 제안 하나를 읽고 받아들일 수 있는지 본다. 돌려주는 것은 지금 판과 「확인필요」를 뺀 태그다.
async fn proposal(web: &Web, b: Option<String>, mid: &str, v: Option<&str>) -> Result<(String, Vec<String>), Fail> {
    let item = web.api.get(b, format!("/item?id={mid}")).await.map_err(fail_of)?;
    let all = tags(&item);
    if !is_memory(&item) || !all.iter().any(|t| t == TRIAGE_TAG) {
        return Err((409, "memory_not_proposal"));
    }
    let version = id(&item, "version");
    if version.is_empty() {
        return Err((502, "api_broken"));
    }
    if v.is_some_and(|v| v != version) {
        return Err((409, "version_conflict"));
    }
    Ok((version, all.into_iter().filter(|t| t != TRIAGE_TAG).collect()))
}

/// 「확인필요」를 뗀다(주인 이름표, 사람이 함).
async fn put_tags(web: &Web, who: &Caller, mid: &str, version: &str, keep: Vec<String>) -> Result<(), Fail> {
    let mut body = vec![
        ("id", num(mid)),
        ("expected_version", num(version)),
        ("changes", dict(vec![("tags", Value::List(keep.into_iter().map(Value::Str).collect()))])),
        ("said_by", Value::str("user")),
    ];
    if let Some(o) = web.cfg.owner.as_deref() {
        body.push(("actor", Value::str(o)));
    }
    web.api.send(bearer(who, || web.cfg.owner_token()), "PUT", "/item", &dict(body)).await.map_err(fail_of)?;
    Ok(())
}

async fn confirm(web: &Web, who: &Caller, form: &[(String, String)]) -> Result<Did, Fail> {
    let picks = picks(form)?;
    let alone = picks.len() == 1;
    let b = bearer(who, || web.cfg.owner_token());
    let (mut ids, mut skip) = (Vec::new(), 0);
    for (i, (mid, v)) in picks.iter().enumerate() {
        let got = match proposal(web, b.clone(), mid, Some(v)).await {
            Ok((version, keep)) => put_tags(web, who, mid, &version, keep).await,
            Err(e) => Err(e),
        };
        match got {
            Ok(()) => ids.push(mid.clone()),
            Err(e) if alone => return Err(e),
            // 그사이 바뀌었거나 이미 받아들였거나 지운 제안은 두고 센다
            Err((_, "version_conflict" | "memory_not_proposal" | "not_found")) => skip += 1,
            // 그 밖의 거절(API 에 닿지 않음, 주인 아님)은 남은 것도 같으니 멈춘다
            Err(e) if ids.is_empty() => return Err(e),
            Err(_) => {
                skip += picks.len() - i;
                break;
            }
        }
    }
    Ok(Did { code: "memory_confirmed", ids, skip })
}

async fn replace(web: &Web, who: &Caller, mid: &str, form: &[(String, String)]) -> Result<Did, Fail> {
    if !digits(mid) {
        return Err((404, "not_found"));
    }
    let to = field(form, "to").filter(|t| digits(t)).ok_or((400, "bad_form"))?;
    let v = field(form, "v").filter(|v| digits(v)).ok_or((400, "bad_form"))?;
    if to == mid {
        return Err((422, "memory_self"));
    }
    let b = bearer(who, || web.cfg.owner_token());
    let (got, old) = tokio::join!(proposal(web, b.clone(), mid, Some(v)), web.api.get(b.clone(), format!("/item?id={to}")));
    got?;
    let old = old.map_err(|e| match fail_of(e) {
        (404, _) => (409, "memory_not_confirmed"),
        f => f,
    })?;
    if !is_memory(&old) || tags(&old).iter().any(|t| t == TRIAGE_TAG) {
        return Err((409, "memory_not_confirmed"));
    }
    let mut body = vec![("from", num(mid)), ("to", num(to)), ("kind", Value::str("supersedes"))];
    if let Some(o) = web.cfg.owner.as_deref() {
        body.push(("actor", Value::str(o)));
    }
    web.api.send(b.clone(), "POST", "/link", &dict(body)).await.map_err(fail_of)?;
    // 연결을 단 뒤의 판으로 받아들인다(연결이 판을 바꾸지 않아도 다시 읽는다)
    let (version, keep) = proposal(web, b, mid, None).await?;
    put_tags(web, who, mid, &version, keep).await?;
    Ok(Did { code: "memory_replaced", ids: vec![mid.to_owned()], skip: 0 })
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

/// 돌아갈 기억 화면(숨은 칸 `look` 의 거르기). 받지 않는 값은 버린다.
fn back(form: &[(String, String)]) -> String {
    Look::parse(field(form, "look").unwrap_or("")).href(PATH, None)
}

/// 검사를 지난 기억 쓰기 하나. `vals` 는 경로의 `{이름}` 값, `form` 은 받은 칸이다.
pub async fn run(web: &Web, who: &Caller, action: &'static Action, vals: &[String], form: &[(String, String)], fmt: Format) -> Response {
    let got = match action.name {
        "memory_confirm" => confirm(web, who, form).await,
        "memory_replace" => replace(web, who, vals.first().map_or("", String::as_str), form).await,
        _ => Err((501, "not_built")),
    };
    let to = back(form);
    let sep = if to.contains('?') { '&' } else { '?' };
    match (fmt, got) {
        (Format::Html, Ok(d)) => {
            let mut at = format!("{to}{sep}did={}&n={}", d.code, d.ids.len());
            if d.skip > 0 {
                at.push_str(&format!("&skip={}", d.skip));
            }
            see(at)
        }
        (Format::Html, Err((_, code))) => see(format!("{to}{sep}say={code}")),
        (Format::Json, Ok(d)) => reply(
            200,
            Format::Json,
            json(&Value::dict([
                ("ok", Value::Bool(true)),
                ("did", Value::str(d.code)),
                ("text", Value::str(words::mem_did(d.code, d.ids.len(), d.skip))),
                ("ids", Value::List(d.ids.iter().map(|i| num(i)).collect())),
                ("skip", Value::int(d.skip as i128)),
            ])),
        ),
        (fmt, Ok(d)) => reply(200, fmt, format!("# {}\n", words::mem_did(d.code, d.ids.len(), d.skip))),
        (Format::Json, Err((status, code))) => {
            reply(status, Format::Json, json(&Value::dict([("error", Value::str(code)), ("text", Value::str(words::mem_say(code)))])))
        }
        (fmt, Err((status, code))) => reply(status, fmt, format!("> {} ({code})\n", words::mem_say(code))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn picks_take_only_plain_pairs() {
        assert_eq!(picks(&f(&[])), Err((400, "memory_none")));
        assert_eq!(picks(&f(&[("m", " ")])), Err((400, "memory_none")));
        assert_eq!(
            picks(&f(&[("m", "301-4"), ("m", "302-1"), ("m", "301-4")])),
            Ok(vec![("301".into(), "4".into()), ("302".into(), "1".into())])
        );
        for bad in ["301", "301-", "-4", "a-4", "301-4-5", "3 01-4"] {
            assert_eq!(picks(&f(&[("m", bad)])), Err((400, "bad_form")), "{bad}");
        }
        let many: Vec<(String, String)> = (0..=PICK_TOP).map(|i| ("m".to_owned(), format!("{}-1", i + 1))).collect();
        assert_eq!(picks(&many), Err((400, "memory_too_many")));
    }

    #[test]
    fn answers_go_back_to_the_same_look() {
        assert_eq!(back(&f(&[])), "/about/_memory");
        assert_eq!(back(&f(&[("look", "state=proposal&by=mybot&x=1")])), "/about/_memory?state=proposal&by=mybot");
        assert_eq!(back(&f(&[("look", "state=evil&kind=x")])), "/about/_memory");
        let r = |st: u16, w: &str| fail_of(ApiFail::Refused(st, w.to_owned()));
        assert_eq!(r(403, "memory_owner_only"), (403, "not_owner"));
        assert_eq!(r(409, "version_conflict"), (409, "version_conflict"));
        assert_eq!(r(404, "not_found"), (404, "not_found"));
    }
}
