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
    /// 화면이 입력 한 번에 지은 열쇠(소문자 16진수 32자). 다시 보내도 거래가 하나만 생기게 한다.
    Rid,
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
        may: &["time", "entity", "project_id", "memo", "counterparty", "vat", "review", "draft", "request_id"],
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
    // 받은 내역 자동 확정: 화면에 보인 자동 분류 건수(expect)와 DB 가 센 수가 다르면 하나도 안 넣는다. 묶음째 취소, 봇 분류 이름을 장부 분류에 잇기
    Act { name: "inbox-auto", path: "/ledger/inbox/auto", needs: &["expect"], may: &[] },
    Act { name: "inbox-undo", path: "/ledger/inbox/undo", needs: &["run"], may: &["reason"] },
    Act { name: "category-map", path: "/ledger/category-map", needs: &["label", "side", "account"], may: &["entity"] },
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
        "id" | "expected_version" | "txn_id" | "file_id" | "project_id" | "txn" | "run" | "expect" => K::Id,
        "amount" | "vat" | "balance" => K::Won,
        "draft" | "archived" | "new" | "unverified" => K::Flag,
        "items" => K::Items,
        "rows" => K::Rows,
        "pattern" => K::Text(100),
        "ids" => K::Ids,
        "lines" => K::Lines,
        "memo" => K::Text(500),
        "counterparty" | "reason" => K::Text(200),
        "request_id" => K::Rid,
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
        (K::Rid, Value::Str(r)) => r.len() == 32 && r.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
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
    // 입력 열쇠는 다른 화면 동작과 같은 꼴의 source_key 로 보낸다(`dashboard:` + 열쇠). 같은 열쇠면 DB 가 새 거래 대신 그 거래를 돌려준다
    if let Some(Value::Str(rid)) = body.shift_remove("request_id") {
        body.insert("source_key".to_owned(), Value::Str(format!("dashboard:{rid}")));
    }
    Ok((act.name, act.path, Value::Dict(body), post))
}

/// 시작 세트: 계정이 하나도 없는 장부에 한 번에 만드는 통장·카드·분류 `(코드, 이름, 종류)`. 이름은 사용자가 12/6 확인했다.
/// 만든 뒤에는 계정 화면에서 이름을 고치거나 보관한다.
pub const STARTER: [(&str, &str, &str); 13] = [
    ("AST.BANK", "통장", "asset"),
    ("AST.CASH", "현금", "asset"),
    ("LIA.CARD", "카드", "liability"),
    ("EXP.FOOD", "식비", "expense"),
    ("EXP.CAFE", "카페", "expense"),
    ("EXP.GOODS", "생활용품", "expense"),
    ("EXP.TRANSPORT", "교통", "expense"),
    ("EXP.HOUSING", "주거", "expense"),
    ("EXP.PHONE", "통신", "expense"),
    ("EXP.MEDICAL", "의료", "expense"),
    ("EXP.ETC", "기타 지출", "expense"),
    ("INC.SALARY", "급여", "income"),
    ("INC.ETC", "기타 수입", "income"),
];
/// 시작 세트의 개인/사업 하나 `(코드, 이름, 종류)`. 개인/사업이 하나도 없을 때만 만든다.
pub const STARTER_ENTITY: (&str, &str, &str) = ("home", "개인", "household");
/// 개인/사업 추가 칸의 종류와 코드 머리(코드는 화면에 보이지 않는다).
const ENTITY_KINDS: [(&str, &str); 2] = [("household", "home"), ("business", "biz")];

fn api_error(s: &Stop) -> Option<&str> {
    match s {
        Stop::Api(_, Value::Dict(d)) => match d.get("error") {
            Some(Value::Str(e)) => Some(e.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn live(list: &Value) -> R<Vec<&Value>> {
    Ok(items(list)?.iter().filter(|x| !truthy(get(x, "archived").unwrap_or(&Value::Null))).collect())
}

/// 시작 세트(`op: starter`). 보관하지 않은 계정이 있으면 만들지 않는다(ledger_started). 같은 코드가 이미 있으면(보관한 계정) 건너뛴다.
fn starter(owner: &str, call: &dyn Fn(&str, &Value) -> R<Value>, read: &dyn Fn(&str) -> R<Value>) -> E<Value> {
    if !live(&read("/ledger/accounts")?)?.is_empty() {
        return Err(Refused::new("ledger_started").into());
    }
    let mut made = 0;
    for (code, name, kind) in STARTER {
        let body = Value::dict([
            ("actor", Value::str(owner)),
            ("new", Value::Bool(true)),
            ("code", Value::str(code)),
            ("name", Value::str(name)),
            ("type", Value::str(kind)),
        ]);
        match call("/ledger/account", &body) {
            Ok(_) => made += 1,
            Err(s) if api_error(&s) == Some("account_taken") => {}
            Err(s) => return Err(s.into()),
        }
    }
    if items(&read("/ledger/entities")?)?.is_empty() {
        let (code, name, kind) = STARTER_ENTITY;
        call(
            "/ledger/entity",
            &Value::dict([
                ("actor", Value::str(owner)),
                ("code", Value::str(code)),
                ("name", Value::str(name)),
                ("kind", Value::str(kind)),
            ]),
        )?;
    }
    Ok(Value::dict([("ok", Value::Bool(true)), ("op", Value::str("starter")), ("made", Value::int(made))]))
}

/// 개인/사업 추가(`op: entity`, 칸 name·kind). 코드는 종류 머리(home, biz)에 아직 안 쓴 번호를 붙여 짓는다.
/// API 의 entity_put 은 같은 코드를 덮어쓰므로 보관한 것까지 피한다. 보관 안 한 같은 이름이 있으면 entity_taken.
fn entity_new(
    raw: &IndexMap<String, Value>,
    owner: &str,
    call: &dyn Fn(&str, &Value) -> R<Value>,
    read: &dyn Fn(&str) -> R<Value>,
) -> E<Value> {
    if let Some(k) = raw.keys().find(|k| !["op", "name", "kind"].contains(&k.as_str())) {
        return Err(Refused::bad(k).into());
    }
    let name = match raw.get("name") {
        Some(Value::Str(s)) if (1..=40).contains(&chars(s.trim())) && !s.contains('\0') => s.trim().to_owned(),
        _ => return Err(Refused::bad("name").into()),
    };
    let Some((kind, head)) = ENTITY_KINDS.iter().find(|(k, _)| matches!(raw.get("kind"), Some(Value::Str(s)) if s == k)) else {
        return Err(Refused::bad("kind").into());
    };
    let all = read("/ledger/entities")?;
    if live(&all)?.iter().any(|x| sk(x, "name").to_lowercase() == name.to_lowercase()) {
        return Err(Refused::new("entity_taken").into());
    }
    let taken: Vec<&str> = items(&all)?.iter().map(|x| sk(x, "code")).collect();
    let code = (1..)
        .map(|n| if n == 1 { (*head).to_owned() } else { format!("{head}{n}") })
        .find(|c| !taken.contains(&c.as_str()))
        .unwrap_or_default();
    let out = call(
        "/ledger/entity",
        &Value::dict([("actor", Value::str(owner)), ("code", Value::Str(code)), ("name", Value::Str(name)), ("kind", Value::str(*kind))]),
    )?;
    Ok(Value::dict([("ok", Value::Bool(true)), ("op", Value::str("entity")), ("out", out)]))
}

fn sk<'a>(v: &'a Value, k: &str) -> &'a str {
    match get(v, k) {
        Ok(Value::Str(s)) => s,
        _ => "",
    }
}

/// 동작 하나를 API 에 보낸다. 입력(add)은 초안을 만든 뒤 바로 확정한다. 확정이 안 되면 초안은 남고 그 거절을 돌려준다.
/// 같은 열쇠로 다시 보낸 입력(답이 끊긴 뒤 다시 누름)은 DB 가 앞서 만든 거래를 돌려준다(`replayed`). 이미 확정됐으면 다시 확정하지 않고,
/// 초안으로 남았으면(확정 전에 끊김) 그 초안을 확정한다. 그래서 거래가 둘 생기지 않는다.
/// `read` 는 소유자 토큰으로 GET 한다(시작 세트와 개인/사업 추가가 지금 있는 것을 본다).
pub fn ledger_act(raw: &Value, owner: &str, call: &dyn Fn(&str, &Value) -> R<Value>, read: &dyn Fn(&str) -> R<Value>) -> E<Value> {
    if let Value::Dict(d) = raw {
        match d.get("op") {
            Some(Value::Str(op)) if op == "starter" => {
                if let Some(k) = d.keys().find(|k| *k != "op") {
                    return Err(Refused::bad(k).into());
                }
                return starter(owner, call, read);
            }
            Some(Value::Str(op)) if op == "entity" => return entity_new(d, owner, call, read),
            _ => {}
        }
    }
    let (name, path, body, post) = ledger_parse(raw, owner)?;
    let out = call(path, &body)?;
    if !post {
        return Ok(Value::dict([("ok", Value::Bool(true)), ("op", Value::str(name)), ("out", out)]));
    }
    let id = at(&out, "id")?.clone();
    let replayed = truthy(get(&out, "replayed")?);
    if !(replayed && !is(get(&out, "state")?, "draft")) {
        call("/ledger/post", &Value::dict([("actor", Value::str(owner)), ("ids", Value::List(vec![id.clone()]))]))?;
    }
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
        let out =
            ledger_act(&j(r#"{"op": "add", "date": "2026-11-30", "account": "A", "category": "B", "amount": -1}"#), "user", &call, &|_| {
                Ok(j("[]"))
            })
            .ok()
            .unwrap();
        assert_eq!(get(&out, "id").unwrap(), &Value::Int("41".to_owned()));
        let sent = sent.into_inner();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1], ("/ledger/post".to_owned(), r#"{"actor": "user", "ids": [41]}"#.to_owned()));
    }

    /// 화면 열쇠(`request_id`)는 `dashboard:` 를 붙인 source_key 로 간다. 꼴이 틀린 열쇠는 거절한다.
    #[test]
    fn add_key_goes_as_source_key() {
        let rid = "0123456789abcdef0123456789abcdef";
        let raw = format!(r#"{{"op": "add", "date": "2026-11-30", "account": "A", "category": "B", "amount": -1, "request_id": "{rid}"}}"#);
        let (_, _, body, _) = ledger_parse(&j(&raw), "user").ok().unwrap();
        assert_eq!(get(&body, "source_key").unwrap(), &Value::Str(format!("dashboard:{rid}")));
        assert_eq!(get(&body, "request_id").unwrap(), &Value::Null);
        for bad in ["0123", "0123456789ABCDEF0123456789ABCDEF", "0123456789abcdef0123456789abcdeg"] {
            let raw =
                format!(r#"{{"op": "add", "date": "2026-11-30", "account": "A", "category": "B", "amount": -1, "request_id": "{bad}"}}"#);
            assert_eq!(ledger_parse(&j(&raw), "user").err().and_then(|r| r.field), Some("request_id".to_owned()), "{bad}");
        }
    }

    /// 같은 열쇠로 다시 보낸 입력: 이미 확정된 거래면 다시 확정하지 않고(거래 하나), 초안으로 남았으면 그 초안을 확정한다.
    #[test]
    fn add_again_with_the_same_key_keeps_one_txn() {
        for (state, posts) in [("posted", 1), ("draft", 2)] {
            let sent = RefCell::new(Vec::new());
            let call = |path: &str, body: &Value| -> R<Value> {
                sent.borrow_mut().push((path.to_owned(), json::dumps(body, false, false)));
                Ok(if path == "/ledger/draft" {
                    j(&format!(r#"{{"id": 41, "state": "{state}", "replayed": true}}"#))
                } else {
                    j(r#"{"posted": [41]}"#)
                })
            };
            let raw = r#"{"op": "add", "date": "2026-11-30", "account": "A", "category": "B", "amount": -1, "request_id": "0123456789abcdef0123456789abcdef"}"#;
            let out = ledger_act(&j(raw), "user", &call, &|_| Ok(j("[]"))).ok().unwrap();
            assert_eq!(get(&out, "id").unwrap(), &Value::Int("41".to_owned()));
            assert_eq!(sent.into_inner().len(), posts, "{state}");
        }
    }

    #[test]
    fn starter_makes_the_set_once() {
        let sent = RefCell::new(Vec::new());
        let call = |path: &str, body: &Value| -> R<Value> {
            sent.borrow_mut().push((path.to_owned(), json::dumps(body, false, false)));
            // 보관한 같은 코드가 있으면 건너뛴다
            if json::dumps(body, false, false).contains("EXP.CAFE") {
                return Err(Stop::Api(engram_cli::Status::Code(409), j(r#"{"error": "account_taken"}"#)));
            }
            Ok(j("{}"))
        };
        let empty = |_: &str| Ok(j("[]"));
        let out = ledger_act(&j(r#"{"op": "starter"}"#), "user", &call, &empty).ok().unwrap();
        assert_eq!(get(&out, "made").unwrap(), &Value::int(12));
        let got = sent.borrow().clone();
        assert_eq!(got.len(), 14);
        assert_eq!(
            got[0],
            (
                "/ledger/account".to_owned(),
                r#"{"actor": "user", "new": true, "code": "AST.BANK", "name": "통장", "type": "asset"}"#.to_owned()
            )
        );
        assert_eq!(
            got[13],
            ("/ledger/entity".to_owned(), r#"{"actor": "user", "code": "home", "name": "개인", "kind": "household"}"#.to_owned())
        );
        // 보관 안 한 계정이 있으면 만들지 않는다. 다른 칸은 받지 않는다
        let some = |_: &str| Ok(j(r#"[{"code": "BANK-A", "archived": false}]"#));
        let r = ledger_act(&j(r#"{"op": "starter"}"#), "user", &call, &some).err();
        assert!(matches!(r, Some(Fail::Refused(r)) if r.code == "ledger_started"));
        let r = ledger_act(&j(r#"{"op": "starter", "x": 1}"#), "user", &call, &empty).err();
        assert!(matches!(r, Some(Fail::Refused(r)) if r.field.as_deref() == Some("x")));
    }

    #[test]
    fn entity_gets_a_free_code() {
        let sent = RefCell::new(Vec::new());
        let call = |path: &str, body: &Value| -> R<Value> {
            sent.borrow_mut().push((path.to_owned(), json::dumps(body, false, false)));
            Ok(j("{}"))
        };
        let have = |_: &str| {
            Ok(j(r#"[{"code": "home", "name": "개인", "archived": false}, {"code": "biz", "name": "옛 가게", "archived": true}]"#))
        };
        ledger_act(&j(r#"{"op": "entity", "name": " 카페 ", "kind": "business"}"#), "user", &call, &have).ok().unwrap();
        assert_eq!(sent.borrow()[0].1, r#"{"actor": "user", "code": "biz2", "name": "카페", "kind": "business"}"#);
        for (raw, code) in [
            (r#"{"op": "entity", "name": "개인", "kind": "household"}"#, "entity_taken"),
            (r#"{"op": "entity", "name": "", "kind": "household"}"#, "bad_request"),
            (r#"{"op": "entity", "name": "가", "kind": "spouse_business"}"#, "bad_request"),
            (r#"{"op": "entity", "name": "가", "kind": "household", "code": "x"}"#, "bad_request"),
        ] {
            let r = ledger_act(&j(raw), "user", &call, &have).err();
            assert!(matches!(&r, Some(Fail::Refused(r)) if r.code == code), "{raw}");
        }
        assert_eq!(sent.borrow().len(), 1);
    }
}
