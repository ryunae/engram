//! 장부 화면(모듈 ledger)의 동작: `POST /ledger/act`. 문(머리글·본문 종류·주인 기기)은 `http.rs` 가 `edit` 과 같은 차례로 본다.
//!
//! 동작마다 받는 칸과 그 꼴만 여기서 거르고, 값이 맞는지(계정·주체가 있는지, 줄 합 0, 잠긴 달)는 API 와 DB 가 본다.
//! 이름표는 늘 소유자다. 토큰은 손잡이가 소유자 토큰을 싣는다(`Ops::call_owner`). 확정·void·잠금은 owner 범위라 봇 토큰으로는 안 된다.

use super::*;

/// 칸의 꼴.
#[derive(Clone, Copy)]
enum K {
    /// 1~18자리 양의 정수(거래·파일 번호, 판).
    Id,
    /// 원 단위 정수(음수 가능, 15자리까지).
    Won,
    /// 글. 최대 글자 수.
    Text(usize),
    Flag,
    /// 거래 번호 목록(1~500개).
    Ids,
    /// 복식 줄 목록(1~50줄).
    Lines,
    /// 거래와 그 판 목록(1~500개): `[{id, version}]`.
    Items,
    /// 받은 줄 목록(1~500개): `[{import_id, row_no}]`.
    Rows,
}

struct Act {
    name: &'static str,
    path: &'static str,
    needs: &'static [&'static str],
    may: &'static [&'static str],
}

static ACTS: &[Act] = &[
    // 가계부식 입력. draft 가 참이 아니면 바로 확정한다(사람이 화면에서 적은 것)
    Act {
        name: "add",
        path: "/ledger/draft",
        needs: &["date", "account", "category", "amount"],
        may: &["time", "entity", "project_id", "memo", "counterparty", "vat", "review", "draft"],
    },
    Act { name: "post", path: "/ledger/post", needs: &["ids"], may: &[] },
    Act { name: "discard", path: "/ledger/draft/discard", needs: &["id", "expected_version", "reason"], may: &[] },
    Act { name: "review", path: "/ledger/review", needs: &["id", "expected_version", "review"], may: &[] },
    // 확정 거래 고치기(분류 바꾸기, 이관 보류 정리). 줄을 안 주면 원 거래 줄 그대로다
    Act {
        name: "redo",
        path: "/ledger/redo",
        needs: &["id", "expected_version"],
        may: &["reason", "lines", "date", "memo", "counterparty"],
    },
    // 검토 묶음 한 번에 고치기. entity 를 빼면 주체는 그대로, 빈 글이면 주체 없음. pattern 을 주면 규칙으로 남긴다
    // unverified 가 참이면 분류는 그대로 두고 「확인 못 함」으로 끝낸다(옛 시트에서 가져온 거래만)
    Act { name: "reclass", path: "/ledger/reclass", needs: &["items"], may: &["account", "entity", "pattern", "reason", "unverified"] },
    // 받은 내역: 고른 분류로 확정(pattern 이면 규칙으로 남김), 장부에 있는 거래와 같다고 하거나 제외, 결제수단을 계정에 잇기
    Act { name: "inbox-accept", path: "/ledger/inbox/accept", needs: &["rows", "category"], may: &["entity", "pattern"] },
    Act { name: "inbox-skip", path: "/ledger/inbox/skip", needs: &["rows", "as"], may: &["txn", "reason"] },
    Act { name: "instrument", path: "/ledger/instrument", needs: &["label", "account"], may: &[] },
    // 거래처 규칙 만들기·고치기·보관
    Act { name: "rule", path: "/ledger/rule", needs: &["pattern", "side"], may: &["account", "entity", "archived"] },
    Act { name: "void", path: "/ledger/void", needs: &["id", "expected_version", "reason"], may: &[] },
    Act { name: "lock", path: "/ledger/lock", needs: &["month"], may: &[] },
    Act { name: "unlock", path: "/ledger/unlock", needs: &["month", "reason"], may: &[] },
    Act { name: "opening", path: "/ledger/opening", needs: &["account", "as_of", "balance"], may: &[] },
    Act { name: "receipt", path: "/ledger/receipt", needs: &["txn_id", "file_id"], may: &[] },
    Act { name: "receipt-drop", path: "/ledger/receipt/drop", needs: &["txn_id", "file_id"], may: &[] },
    // 계정 만들기·고치기·보관. new 가 참이면 새 계정만(code 를 비우면 DB 가 짓는다). 고칠 때 안 보낸 칸은 DB 가 그대로 둔다
    Act { name: "account", path: "/ledger/account", needs: &["name", "type"], may: &["code", "new", "institution", "holder", "archived"] },
];

fn kind_of(k: &str) -> K {
    match k {
        "name" | "institution" | "label" => K::Text(80),
        "holder" => K::Text(40),
        "id" | "expected_version" | "txn_id" | "file_id" | "project_id" | "txn" => K::Id,
        "amount" | "vat" | "balance" => K::Won,
        "draft" | "archived" | "new" | "unverified" => K::Flag,
        "items" => K::Items,
        "rows" => K::Rows,
        "pattern" => K::Text(100),
        "ids" => K::Ids,
        "lines" => K::Lines,
        "memo" => K::Text(500),
        "counterparty" | "reason" => K::Text(200),
        _ => K::Text(64),
    }
}

fn digits(n: &str, top: usize) -> bool {
    let d = n.strip_prefix('-').unwrap_or(n);
    !d.is_empty() && d.len() <= top && d.bytes().all(|b| b.is_ascii_digit())
}

fn fits(k: K, v: &Value) -> bool {
    match (k, v) {
        (K::Id, Value::Int(n)) => !n.starts_with('-') && n != "0" && digits(n, 18),
        (K::Won, Value::Int(n)) => digits(n, 15),
        (K::Text(top), Value::Str(s)) => chars(s) <= top && !s.contains('\0'),
        (K::Flag, Value::Bool(_)) => true,
        (K::Ids, Value::List(x)) => (1..=500).contains(&x.len()) && x.iter().all(|i| fits(K::Id, i)),
        (K::Lines, Value::List(x)) => (1..=50).contains(&x.len()) && x.iter().all(line_fits),
        (K::Items, Value::List(x)) => (1..=500).contains(&x.len()) && x.iter().all(item_fits),
        (K::Rows, Value::List(x)) => (1..=500).contains(&x.len()) && x.iter().all(row_fits),
        _ => false,
    }
}

/// 묶음의 거래 하나: id·version 둘 다, 다른 칸 없이.
fn item_fits(v: &Value) -> bool {
    let Value::Dict(d) = v else { return false };
    d.len() == 2 && ["id", "version"].iter().all(|k| d.get(*k).is_some_and(|v| fits(K::Id, v)))
}

/// 받은 줄 하나: import_id·row_no 둘 다, 다른 칸 없이.
fn row_fits(v: &Value) -> bool {
    let Value::Dict(d) = v else { return false };
    d.len() == 2 && ["import_id", "row_no"].iter().all(|k| d.get(*k).is_some_and(|v| fits(K::Id, v)))
}

/// 줄 하나: account·amount 는 꼭, entity·project_id·memo 는 있어도 된다(null 은 없는 것).
fn line_fits(v: &Value) -> bool {
    let Value::Dict(d) = v else { return false };
    d.contains_key("account")
        && d.contains_key("amount")
        && d.iter().all(|(k, v)| match k.as_str() {
            "account" => fits(K::Text(64), v),
            "entity" => matches!(v, Value::Null) || fits(K::Text(64), v),
            "amount" => fits(K::Won, v),
            "project_id" => matches!(v, Value::Null) || fits(K::Id, v),
            "memo" => matches!(v, Value::Null) || fits(K::Text(200), v),
            _ => false,
        })
}

/// 거른 동작 `(이름, API 경로, 본문, 바로 확정할지)`. 본문의 actor 는 소유자다.
pub fn ledger_parse(raw: &Value, owner: &str) -> Result<(&'static str, &'static str, Value, bool), Refused> {
    let Value::Dict(raw) = raw else { return Err(Refused::bad("body")) };
    let Some(Value::Str(name)) = raw.get("op") else { return Err(Refused::bad("op")) };
    let Some(act) = ACTS.iter().find(|a| a.name == name) else { return Err(Refused::bad("op")) };
    let mut body = IndexMap::new();
    body.insert("actor".to_owned(), Value::str(owner));
    for (k, v) in raw {
        if k == "op" {
            continue;
        }
        let Some(&key) = act.needs.iter().chain(act.may).find(|n| **n == k) else { return Err(Refused::bad(k)) };
        if matches!(v, Value::Null) && !act.needs.contains(&key) {
            continue;
        }
        if !fits(kind_of(key), v) {
            return Err(Refused::bad(key));
        }
        body.insert(key.to_owned(), v.clone());
    }
    if let Some(k) = act.needs.iter().find(|k| !body.contains_key(**k)) {
        return Err(Refused::bad(k));
    }
    let post = act.name == "add" && !matches!(body.shift_remove("draft"), Some(Value::Bool(true)));
    Ok((act.name, act.path, Value::Dict(body), post))
}

/// 동작 하나를 API 에 보낸다. 입력(add)은 초안을 만든 뒤 바로 확정한다. 확정이 안 되면 초안은 남고 그 거절을 돌려준다.
pub fn ledger_act(raw: &Value, owner: &str, call: &dyn Fn(&str, &Value) -> R<Value>) -> E<Value> {
    let (name, path, body, post) = ledger_parse(raw, owner)?;
    let out = call(path, &body)?;
    if !post {
        return Ok(Value::dict([("ok", Value::Bool(true)), ("op", Value::str(name)), ("out", out)]));
    }
    let id = at(&out, "id")?.clone();
    call("/ledger/post", &Value::dict([("actor", Value::str(owner)), ("ids", Value::List(vec![id.clone()]))]))?;
    Ok(Value::dict([("ok", Value::Bool(true)), ("op", Value::str(name)), ("id", id)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn j(s: &str) -> Value {
        json::loads(s).unwrap()
    }

    #[test]
    fn parse_keeps_known_fields_and_forces_owner() {
        let (name, path, body, post) =
            ledger_parse(&j(r#"{"op": "add", "date": "2026-11-30", "account": "BANK-A", "category": "EXP.FOOD", "amount": -5000, "memo": "커피", "vat": null}"#), "user")
                .unwrap();
        assert_eq!((name, path, post), ("add", "/ledger/draft", true));
        assert_eq!(
            json::dumps(&body, false, false),
            r#"{"actor": "user", "date": "2026-11-30", "account": "BANK-A", "category": "EXP.FOOD", "amount": -5000, "memo": "커피"}"#
        );
        let (_, _, _, post) =
            ledger_parse(&j(r#"{"op": "add", "date": "2026-11-30", "account": "A", "category": "B", "amount": 1, "draft": true}"#), "user")
                .unwrap();
        assert!(!post);
        // 이름표는 화면이 못 바꾼다. 모르는 칸·동작, 틀린 꼴은 그 칸 이름으로 거절
        for (raw, field) in [
            (r#"{"op": "add", "actor": "bot", "date": "x", "account": "A", "category": "B", "amount": 1}"#, "actor"),
            (r#"{"op": "nope"}"#, "op"),
            (r#"{"op": "post", "ids": []}"#, "ids"),
            (r#"{"op": "post", "ids": [0]}"#, "ids"),
            (r#"{"op": "add", "date": "2026-11-30", "account": "A", "category": "B", "amount": 1.5}"#, "amount"),
            (r#"{"op": "add", "date": "2026-11-30", "account": "A", "category": "B"}"#, "amount"),
            (r#"{"op": "void", "id": 3, "expected_version": 1}"#, "reason"),
            (r#"{"op": "redo", "id": 3, "expected_version": 1, "lines": [{"account": "A"}]}"#, "lines"),
            (r#"{"op": "redo", "id": 3, "expected_version": 1, "lines": [{"account": "A", "amount": 1, "x": 1}]}"#, "lines"),
            (r#"{"op": "opening", "account": "A", "as_of": "2026-10-28", "balance": "5"}"#, "balance"),
            (r#"{"op": "reclass", "items": []}"#, "items"),
            (r#"{"op": "reclass", "items": [{"id": 3}]}"#, "items"),
            (r#"{"op": "reclass", "items": [{"id": 3, "version": 1, "x": 1}]}"#, "items"),
            (r#"{"op": "rule", "pattern": "OBSIDIAN"}"#, "side"),
        ] {
            assert_eq!(ledger_parse(&j(raw), "user").err().and_then(|r| r.field), Some(field.to_owned()), "{raw}");
        }
        let (_, path, body, _) = ledger_parse(
            &j(r#"{"op": "redo", "id": 3, "expected_version": 2, "lines": [{"account": "A", "amount": -9, "entity": null}, {"account": "B", "amount": 9, "entity": "home", "project_id": 7}]}"#),
            "user",
        )
        .unwrap();
        assert_eq!(path, "/ledger/redo");
        assert_eq!(get(&items(get(&body, "lines").unwrap()).unwrap()[1], "project_id").unwrap(), &Value::Int("7".to_owned()));
        // 묶음 고치기: 빈 주체는 「주체 없음」이라 그대로 넘긴다
        let (_, path, body, _) = ledger_parse(
            &j(r#"{"op": "reclass", "items": [{"id": 3, "version": 2}], "account": "EXP.SUBS.SAAS", "entity": "", "pattern": "OBSIDIAN"}"#),
            "user",
        )
        .unwrap();
        assert_eq!(path, "/ledger/reclass");
        assert_eq!(get(&body, "entity").unwrap(), &Value::str(""));
    }

    #[test]
    fn account_takes_only_its_fields() {
        let (_, path, body, post) =
            ledger_parse(&j(r#"{"op": "account", "new": true, "name": "반려견", "type": "expense", "institution": null}"#), "user")
                .unwrap();
        assert_eq!((path, post), ("/ledger/account", false));
        assert_eq!(json::dumps(&body, false, false), r#"{"actor": "user", "new": true, "name": "반려견", "type": "expense"}"#);
        // 빈 글은 그 칸을 비운다(null 은 보내지 않아 DB 가 있는 값을 둔다)
        let (_, _, body, _) = ledger_parse(
            &j(r#"{"op": "account", "code": "BANK-A", "name": "통장", "type": "asset", "institution": "", "holder": "", "archived": true}"#),
            "user",
        )
        .unwrap();
        assert_eq!(get(&body, "institution").unwrap(), &Value::str(""));
        for (raw, field) in [
            (r#"{"op": "account", "type": "asset"}"#, "name"),
            (r#"{"op": "account", "name": "x", "type": "asset", "vat": "input"}"#, "vat"),
            (r#"{"op": "account", "name": "x", "type": "asset", "new": 1}"#, "new"),
            (r#"{"op": "account", "name": "x", "type": "asset", "holder": "12345678901234567890123456789012345678901"}"#, "holder"),
        ] {
            assert_eq!(ledger_parse(&j(raw), "user").err().and_then(|r| r.field), Some(field.to_owned()), "{raw}");
        }
    }

    #[test]
    fn add_posts_the_new_draft() {
        let sent = RefCell::new(Vec::new());
        let call = |path: &str, body: &Value| -> R<Value> {
            sent.borrow_mut().push((path.to_owned(), json::dumps(body, false, false)));
            Ok(if path == "/ledger/draft" { j(r#"{"id": 41, "state": "draft"}"#) } else { j(r#"{"posted": [41]}"#) })
        };
        let out = ledger_act(&j(r#"{"op": "add", "date": "2026-11-30", "account": "A", "category": "B", "amount": -1}"#), "user", &call)
            .ok()
            .unwrap();
        assert_eq!(get(&out, "id").unwrap(), &Value::Int("41".to_owned()));
        let sent = sent.into_inner();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1], ("/ledger/post".to_owned(), r#"{"actor": "user", "ids": [41]}"#.to_owned()));
    }
}
