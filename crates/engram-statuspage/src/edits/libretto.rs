//! 리베레토 연결의 동작: `POST /libretto/act`. 문(머리글·본문 종류·주인 기기)은 `http.rs` 가 `edit` 과 같은 차례로 본다.
//!
//! 동작은 다섯이다. `switch`(`{on}`, 연결 켜고 끄기), `send`(`{item, version, print}`, 확인 화면에서 본 글 그대로 보내기,
//! 고친 글이면 `resend: true`), `skip`(`{item, version}`, 고친 노트를 이번에는 안 보냄), `again`(`{id}`, 멈춘 보내기를 같은 글로
//! 다시), `cancel`(`{id}`, 멈춘 보내기 취소). API 의 `/libretto…` 는 owner 범위라 손잡이가 소유자 토큰을 싣는다(`Ops::call_owner`).
//! 이름표는 늘 소유자다. 답은 `{ok, did, id?, go?}` 다: `did` 는 화면이 알릴 말 코드(`pages::LIB_DID`), `go` 는 그다음 열 화면이다.
//! 글의 제목과 본문은 로그에 남기지 않는다.

use super::share::{dict_of, id_of, only};
use super::*;

/// 1 이상 정수(노트의 판).
fn version_of(d: &IndexMap<String, Value>) -> Result<Value, Refused> {
    match d.get("version") {
        Some(Value::Int(n)) if n != "0" && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit()) => Ok(Value::Int(n.clone())),
        _ => Err(Refused::bad("version")),
    }
}

/// 확인 화면이 받은 나갈 글의 지문(SHA-256 16진 64자). API 가 지금 나갈 글과 견준다.
fn print_of(d: &IndexMap<String, Value>) -> Result<Value, Refused> {
    match d.get("print") {
        Some(Value::Str(p)) if p.len() == 64 && p.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) => Ok(Value::Str(p.clone())),
        _ => Err(Refused::bad("print")),
    }
}

fn flag(d: &IndexMap<String, Value>, k: &str) -> Result<Option<bool>, Refused> {
    match d.get(k) {
        None => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(Refused::bad(k)),
    }
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    match get(v, k) {
        Ok(Value::Str(s)) => s,
        _ => "",
    }
}

/// 보내기와 다시 보내기의 답(그 보낸 줄)이 알릴 말. 받는 쪽이 6초 안에 답하지 않으면 보내는 중이다.
fn sent_did(row: &Value, resend: bool) -> &'static str {
    match (text(row, "state"), text(row, "answer")) {
        ("done", "held") => "lib_held",
        ("done", _) if resend => "lib_resent",
        ("done", _) => "lib_sent",
        ("retry", _) => "lib_retry",
        ("stopped" | "off", _) => "lib_stopped",
        ("cancelled", _) => "lib_cancelled",
        _ => "lib_sending",
    }
}

/// 보낸 줄의 번호(답에 없으면 None).
fn row_id(row: &Value) -> Option<String> {
    match get(row, "id") {
        Ok(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn reply(did: &'static str, id: Option<String>, go: Option<String>) -> Value {
    let mut out = vec![("ok", Value::Bool(true)), ("did", Value::str(did))];
    if let Some(id) = id {
        out.push(("id", Value::Int(id)));
    }
    if let Some(go) = go {
        out.push(("go", Value::Str(go)));
    }
    dict_of(out)
}

pub fn libretto_act(raw: &Value, owner: &str, call: &dyn Fn(&str, &Value) -> R<Value>) -> E<Value> {
    let Value::Dict(d) = raw else { return Err(Refused::bad("body").into()) };
    let Some(Value::Str(op)) = d.get("op") else { return Err(Refused::bad("op").into()) };
    let actor = ("actor", Value::str(owner));
    match op.as_str() {
        "switch" => {
            only(d, &["on"])?;
            let on = flag(d, "on")?.ok_or_else(|| Refused::bad("on"))?;
            let got = call("/libretto/switch", &dict_of(vec![actor, ("on", Value::Bool(on))]))?;
            let changed = !matches!(get(&got, "changed"), Ok(Value::Bool(false)));
            let did = match (changed, on) {
                (false, _) => "lib_same",
                (true, true) => "lib_on",
                (true, false) => "lib_off",
            };
            Ok(reply(did, None, None))
        }
        "send" => {
            only(d, &["item", "version", "print", "resend"])?;
            let item = id_of(d, "item")?;
            let body = vec![actor, ("item", Value::Int(item)), ("version", version_of(d)?), ("print", print_of(d)?)];
            let resend = flag(d, "resend")?.unwrap_or(false);
            let row = call("/libretto/send", &dict_of(body))?;
            let id = row_id(&row);
            let go = id.as_ref().map(|i| format!("/libretto/sends/{i}"));
            Ok(reply(sent_did(&row, resend), id, go))
        }
        "skip" => {
            only(d, &["item", "version"])?;
            let item = id_of(d, "item")?;
            call("/libretto/skip", &dict_of(vec![actor, ("item", Value::Int(item.clone())), ("version", version_of(d)?)]))?;
            Ok(reply("lib_skipped", None, Some(format!("/libretto/send/{item}"))))
        }
        "again" => {
            only(d, &["id"])?;
            let id = id_of(d, "id")?;
            let row = call("/libretto/again", &dict_of(vec![actor, ("id", Value::Int(id.clone()))]))?;
            Ok(reply(sent_did(&row, false), Some(id.clone()), Some(format!("/libretto/sends/{id}"))))
        }
        "cancel" => {
            only(d, &["id"])?;
            let id = id_of(d, "id")?;
            call("/libretto/cancel", &dict_of(vec![actor, ("id", Value::Int(id.clone()))]))?;
            Ok(reply("lib_cancelled", Some(id.clone()), Some(format!("/libretto/sends/{id}"))))
        }
        _ => Err(Refused::bad("op").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn j(s: &str) -> Value {
        json::loads(s).unwrap()
    }

    const PRINT: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn libretto_act_forces_owner_and_checks_fields() {
        let sent = RefCell::new(Vec::new());
        let answer = RefCell::new(j(r#"{"id": 7, "state": "done", "answer": "accepted"}"#));
        let call = |p: &str, b: &Value| {
            sent.borrow_mut().push((p.to_owned(), json::dumps(b, false, false)));
            Ok(answer.borrow().clone())
        };
        let run = |body: &str| libretto_act(&j(body), "user", &call);
        let dump = |v: E<Value>| match v {
            Ok(v) => json::dumps(&v, false, false),
            Err(Fail::Refused(r)) => format!("refused {} {:?}", r.code, r.field),
            Err(Fail::Stop(_)) => "stop".to_owned(),
        };
        let send = format!(r#"{{"op": "send", "item": 42, "version": 3, "print": "{PRINT}"}}"#);
        assert_eq!(dump(run(&send)), r#"{"ok": true, "did": "lib_sent", "id": 7, "go": "/libretto/sends/7"}"#);
        let resend = format!(r#"{{"op": "send", "item": 42, "version": 3, "print": "{PRINT}", "resend": true}}"#);
        assert_eq!(dump(run(&resend)), r#"{"ok": true, "did": "lib_resent", "id": 7, "go": "/libretto/sends/7"}"#);
        *answer.borrow_mut() = j(r#"{"id": 7, "state": "done", "answer": "held"}"#);
        assert!(dump(run(&resend)).contains(r#""did": "lib_held""#), "곁에 둔 새 글");
        *answer.borrow_mut() = j(r#"{"id": 8, "state": "sending"}"#);
        assert!(dump(run(&send)).contains(r#""did": "lib_sending""#));
        *answer.borrow_mut() = j(r#"{"id": 8, "state": "retry"}"#);
        assert!(dump(run(r#"{"op": "again", "id": 8}"#)).contains(r#""did": "lib_retry""#));
        *answer.borrow_mut() = j(r#"{"id": 8, "state": "cancelled"}"#);
        assert_eq!(
            dump(run(r#"{"op": "cancel", "id": 8}"#)),
            r#"{"ok": true, "did": "lib_cancelled", "id": 8, "go": "/libretto/sends/8"}"#
        );
        *answer.borrow_mut() = j(r#"{"ok": true}"#);
        assert_eq!(
            dump(run(r#"{"op": "skip", "item": 42, "version": 3}"#)),
            r#"{"ok": true, "did": "lib_skipped", "go": "/libretto/send/42"}"#
        );
        *answer.borrow_mut() = j(r#"{"on": true, "changed": true}"#);
        assert_eq!(dump(run(r#"{"op": "switch", "on": true}"#)), r#"{"ok": true, "did": "lib_on"}"#);
        *answer.borrow_mut() = j(r#"{"on": false, "changed": false}"#);
        assert_eq!(dump(run(r#"{"op": "switch", "on": false}"#)), r#"{"ok": true, "did": "lib_same"}"#);
        let calls = sent.borrow().len();
        // 거절은 API 로 가지 않는다. 이름표는 몸에 실어 보낼 수 없다
        for (bad, field) in [
            (r#"{"op": "switch"}"#.to_owned(), "on"),
            (r#"{"op": "switch", "on": 1}"#.to_owned(), "on"),
            (r#"{"op": "switch", "on": true, "actor": "bot"}"#.to_owned(), "actor"),
            (format!(r#"{{"op": "send", "item": 42, "version": 3, "print": "{}"}}"#, &PRINT[1..]), "print"),
            (format!(r#"{{"op": "send", "item": 42, "version": 3, "print": "{}"}}"#, PRINT.to_uppercase()), "print"),
            (format!(r#"{{"op": "send", "item": 42, "version": 0, "print": "{PRINT}"}}"#), "version"),
            (format!(r#"{{"op": "send", "item": "42", "version": 3, "print": "{PRINT}"}}"#), "item"),
            (format!(r#"{{"op": "send", "item": 42, "version": 3, "print": "{PRINT}", "resend": "1"}}"#), "resend"),
            (r#"{"op": "again", "id": 0}"#.to_owned(), "id"),
            (r#"{"op": "cancel", "id": 8, "item": 1}"#.to_owned(), "item"),
            (r#"{"op": "drop", "id": 8}"#.to_owned(), "op"),
        ] {
            assert_eq!(dump(run(&bad)), format!("refused bad_request Some({field:?})"), "{bad}");
        }
        assert_eq!(sent.borrow().len(), calls);
        assert_eq!(
            sent.borrow()[..3].to_vec(),
            vec![
                ("/libretto/send".to_owned(), format!(r#"{{"actor": "user", "item": 42, "version": 3, "print": "{PRINT}"}}"#)),
                ("/libretto/send".to_owned(), format!(r#"{{"actor": "user", "item": 42, "version": 3, "print": "{PRINT}"}}"#)),
                ("/libretto/send".to_owned(), format!(r#"{{"actor": "user", "item": 42, "version": 3, "print": "{PRINT}"}}"#)),
            ],
            "resend 는 화면의 말만 가른다(API 에는 가지 않는다)"
        );
        assert!(sent.borrow().contains(&("/libretto/switch".to_owned(), r#"{"actor": "user", "on": true}"#.to_owned())));
        assert!(sent.borrow().contains(&("/libretto/skip".to_owned(), r#"{"actor": "user", "item": 42, "version": 3}"#.to_owned())));
    }
}
