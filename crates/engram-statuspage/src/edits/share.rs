//! 노트 공유 링크 칸의 동작: `POST /share/act`. 문(머리글·본문 종류·주인 기기)은 `http.rs` 가 `edit` 과 같은 차례로 본다.
//!
//! 읽는 링크의 동작은 다섯이다. `list`(그 노트의 링크 목록), `make`(새 링크, 기간 0·1·7·30일), `refresh`(같은 주소로 다시 내보내기), `revoke`(끊기).
//! `auto`(`{id, on}`)는 읽는 링크의 자동 반영을 켜고 끈다.
//! 받는 링크는 다섯이다. `form`(새 받는 링크, 칸 정의와 기간), `rows`(그 노트의 받은 줄 함), `accept`(표에 넣기),
//! `discard`(버리기), `close`(마감). 읽는 링크 끝의 의견 칸은 `comments` 로 켜고 `close` 로 끈다. 칸 정의의 뜻은 DB(`share.form_create`)가 보고 여기서는 모양만 본다.
//! API 의 `/share`·`/shares` 는 owner 범위라 손잡이가 소유자 토큰을 싣는다(`Ops::call_owner`). 이름표는 늘 소유자다.
//! 링크 글자(토큰)는 만든 답과 목록의 `url` 에 있다(다시 복사). 로그에는 남기지 않는다.
//! `make`·`form` 은 화면이 누름마다 짓는 `request_id` 를 받아, 답을 못 받고 다시 누른 것을 한 번만 만든다([`made_once`]).

use super::*;

/// 1~18자리 양의 정수(노트·링크 번호). 리베레토 동작(`libretto.rs`)도 쓴다.
pub(super) fn id_of(d: &IndexMap<String, Value>, k: &str) -> Result<String, Refused> {
    match d.get(k) {
        Some(Value::Int(n)) if n != "0" && n.len() <= 18 && n.bytes().all(|b| b.is_ascii_digit()) => Ok(n.clone()),
        _ => Err(Refused::bad(k)),
    }
}

/// 받는 칸 말고 다른 칸이 있으면 그 칸을 거절한다.
pub(super) fn only(d: &IndexMap<String, Value>, keys: &[&str]) -> Result<(), Refused> {
    match d.keys().find(|k| k.as_str() != "op" && !keys.contains(&k.as_str())) {
        Some(k) => Err(Refused::bad(k)),
        None => Ok(()),
    }
}

fn days_of(d: &IndexMap<String, Value>) -> Result<String, Refused> {
    match d.get("days") {
        Some(Value::Int(n)) if ["0", "1", "7", "30"].contains(&n.as_str()) => Ok(n.clone()),
        _ => Err(Refused::bad("days")),
    }
}

/// 칸 정의 1~20개. 칸마다 `name`·`format` 글자와, 있으면 `options`(글자 목록)·`required`(참·거짓)만 받는다.
fn fields_of(d: &IndexMap<String, Value>) -> Result<Value, Refused> {
    let bad = || Refused::bad("fields");
    let Some(Value::List(list)) = d.get("fields") else { return Err(bad()) };
    let ok = |f: &Value| {
        let Value::Dict(m) = f else { return false };
        m.iter().all(|(k, v)| match (k.as_str(), v) {
            ("name" | "format", Value::Str(_)) | ("required", Value::Bool(_)) => true,
            ("options", Value::List(o)) => o.len() <= 30 && o.iter().all(|x| matches!(x, Value::Str(_))),
            _ => false,
        }) && m.contains_key("name")
            && m.contains_key("format")
    };
    if list.is_empty() || list.len() > 20 || !list.iter().all(ok) {
        return Err(bad());
    }
    Ok(Value::List(list.clone()))
}

/// `rows` 칸(줄 번호 1~200개). 없으면 None(그 링크의 받은 줄 전부).
fn rows_of(d: &IndexMap<String, Value>) -> Result<Option<Value>, Refused> {
    match d.get("rows") {
        None => Ok(None),
        Some(Value::List(l))
            if !l.is_empty()
                && l.len() <= 200
                && l.iter().all(|v| matches!(v, Value::Int(n) if n != "0" && n.len() <= 18 && n.bytes().all(|b| b.is_ascii_digit()))) =>
        {
            Ok(Some(Value::List(l.clone())))
        }
        Some(_) => Err(Refused::bad("rows")),
    }
}

/// `actor`, `link` 와 있으면 `rows` 를 담은 요청 본문.
fn link_body(d: &IndexMap<String, Value>, owner: &str) -> Result<Vec<(&'static str, Value)>, Refused> {
    let mut body = vec![("actor", Value::str(owner)), ("link", Value::Int(id_of(d, "link")?))];
    if let Some(rows) = rows_of(d)? {
        body.push(("rows", rows));
    }
    Ok(body)
}

pub(super) fn dict_of(pairs: Vec<(&'static str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// 공개 주소의 앞부분. `share_public_url`(예: `https://<기기>.ts.net:8443`)이 `https://` 로 시작할 때만 쓴다. 끝의 `/` 는 뗀다.
pub fn public_base(raw: &toml::Table) -> Option<String> {
    let v = raw.get("share_public_url")?.as_str()?.trim().trim_end_matches('/');
    let rest = v.strip_prefix("https://")?;
    let ok = !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b));
    ok.then(|| v.to_owned())
}

/// `make`·`form` 의 `request_id`(32자리 소문자 16진수, 없어도 된다).
fn key_of(d: &IndexMap<String, Value>) -> Result<Option<&str>, Refused> {
    match d.get("request_id") {
        None => Ok(None),
        Some(v @ Value::Str(s)) if check::request_id(v).is_ok() => Ok(Some(s.as_str())),
        Some(_) => Err(Refused::bad("request_id")),
    }
}

/// 「링크 만들기」의 답을 못 받아 다시 누르면 화면이 같은 `request_id` 로 보낸다. 같은 요청·같은 열쇠면 링크를 하나만 만들고
/// 처음 답을 돌려준다(`once::once_by`). API 의 `share.create` 는 부를 때마다 새 링크를 만들어, 이것이 없으면 바깥에 열린 링크가 하나 더 생긴다.
fn made_once(path: &str, body: &Value, key: Option<&str>, run: impl FnOnce() -> E<Value>) -> E<Value> {
    once::once_by(&format!("share{path}:{}", json::dumps(body, false, false)), key, run)
}

/// 만든 링크의 답. 링크 글자는 공개 주소를 붙인 `url`·`path` 로만 낸다.
fn made(out: &Value, base: &str) -> E<Value> {
    let path = s_of(at(out, "path")?)?.to_owned();
    let url = Value::str(format!("{base}{path}"));
    Ok(Value::dict([
        ("ok", Value::Bool(true)),
        ("id", at(out, "id")?.clone()),
        ("expires_at", at(out, "expires_at")?.clone()),
        ("path", Value::str(path)),
        ("url", url),
    ]))
}

/// `public` 은 [`public_base`] 의 값이다. 없으면 `make` 는 `share_no_public` 으로 거절하고, `list` 답의 `public` 이 거짓이다.
pub fn share_act(
    raw: &Value,
    owner: &str,
    public: Option<&str>,
    call: &dyn Fn(&str, &Value) -> R<Value>,
    read: &dyn Fn(&str) -> R<Value>,
) -> E<Value> {
    let Value::Dict(d) = raw else { return Err(Refused::bad("body").into()) };
    let Some(Value::Str(op)) = d.get("op") else { return Err(Refused::bad("op").into()) };
    match op.as_str() {
        "list" => {
            only(d, &["item"])?;
            // 링크 글자는 공개 주소를 붙인 url 로만 내보낸다. 글자가 없는 옛 링크와 공개 주소가 없을 때는 url 이 없다
            let with_url = |row: Value| {
                let Value::Dict(mut m) = row else { return row };
                if let (Some(Value::Str(t)), Some(base)) = (m.shift_remove("token"), public) {
                    m.insert("url".to_owned(), Value::str(format!("{base}/s/{t}")));
                }
                Value::Dict(m)
            };
            let list = match read(&format!("/shares?item={}", id_of(d, "item")?))? {
                Value::List(rows) => Value::List(rows.into_iter().map(with_url).collect()),
                other => other,
            };
            Ok(Value::dict([("ok", Value::Bool(true)), ("list", list), ("public", Value::Bool(public.is_some()))]))
        }
        "make" => {
            only(d, &["item", "days", "request_id"])?;
            let item = id_of(d, "item")?;
            let days = days_of(d)?;
            let key = key_of(d)?;
            // 바깥 주소가 없으면 받은 사람이 열 수 없는 링크라 만들지 않는다
            let Some(base) = public else { return Err(Refused::new("share_no_public").into()) };
            let body = Value::dict([("actor", Value::str(owner)), ("item", Value::Int(item)), ("days", Value::Int(days))]);
            made_once("/share", &body, key, || made(&call("/share", &body)?, base))
        }
        "refresh" => {
            only(d, &["id"])?;
            let body = Value::dict([("actor", Value::str(owner)), ("id", Value::Int(id_of(d, "id")?))]);
            call("/share/refresh", &body)?;
            Ok(Value::dict([("ok", Value::Bool(true))]))
        }
        "form" => {
            only(d, &["item", "days", "fields", "type", "request_id"])?;
            let (item, days) = (id_of(d, "item")?, days_of(d)?);
            let key = key_of(d)?;
            // 틀로 받기: 칸 정의 대신 틀 이름을 보낸다(칸은 DB 가 틀에서 뜬다). 둘을 같이 보내면 거절한다
            let what = match d.get("type") {
                Some(Value::Str(t)) if !t.is_empty() && t.chars().count() <= 200 && !d.contains_key("fields") => ("type", Value::str(t)),
                Some(_) => return Err(Refused::bad("type").into()),
                None => ("fields", fields_of(d)?),
            };
            let Some(base) = public else { return Err(Refused::new("share_no_public").into()) };
            let body = Value::dict([("actor", Value::str(owner)), ("item", Value::Int(item)), ("days", Value::Int(days)), what]);
            made_once("/share/form", &body, key, || made(&call("/share/form", &body)?, base))
        }
        // 틀로 받기에서 고를 틀: 노트·할 일 틀의 이름과 칸 이름(다른 항목을 가리키는 칸과 숨긴 칸은 질문이 되지 않아 뺀다)
        // 골라도 만들 수 없는 틀(`share.form_create_for_type` 이 share_type_unfit 으로 거절)은 목록에서 뺀다:
        // 꼭 채우는 칸이 다른 항목을 가리키는 틀, 질문이 될 칸 이름이 「제목」이거나 | 가 들었거나 60자를 넘는 틀, 그런 칸이 19개를 넘는 틀
        "types" => {
            only(d, &[])?;
            let Value::List(all) = read("/types")? else { return Err(Refused::bad("op").into()) };
            let pick = |t: &Value| {
                let Value::Dict(m) = t else { return None };
                if !matches!(m.get("kind"), Some(Value::Str(k)) if k == "note" || k == "task") {
                    return None;
                }
                let is = |p: &IndexMap<String, Value>, k: &str, want: &str| matches!(p.get(k), Some(Value::Str(f)) if f == want);
                let unfit = |p: &Value| match p {
                    Value::Dict(p) if is(p, "format", "ref") => matches!(p.get("required"), Some(Value::Bool(true))),
                    Value::Dict(p) if matches!(p.get("hidden"), Some(Value::Bool(true))) => false,
                    Value::Dict(p) => {
                        !matches!(p.get("name"), Some(Value::Str(n)) if n != "제목" && n.chars().count() <= 60 && !n.contains(['|', '\n', '\r']))
                    }
                    _ => true,
                };
                if matches!(m.get("props"), Some(Value::List(ps)) if ps.iter().any(unfit)) {
                    return None;
                }
                let names: Vec<Value> = match m.get("props") {
                    Some(Value::List(ps)) => ps
                        .iter()
                        .filter_map(|p| match p {
                            Value::Dict(p)
                                if !matches!(p.get("format"), Some(Value::Str(f)) if f == "ref")
                                    && !matches!(p.get("hidden"), Some(Value::Bool(true))) =>
                            {
                                p.get("name").cloned()
                            }
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                if names.len() > 19 {
                    return None;
                }
                Some(Value::dict([("name", m.get("name")?.clone()), ("fields", Value::List(names))]))
            };
            Ok(Value::dict([("ok", Value::Bool(true)), ("list", Value::List(all.iter().filter_map(pick).collect()))]))
        }
        "rows" => {
            only(d, &["item"])?;
            let list = read(&format!("/shares/rows?item={}", id_of(d, "item")?))?;
            Ok(Value::dict([("ok", Value::Bool(true)), ("list", list)]))
        }
        "accept" => {
            only(d, &["link", "version", "rows"])?;
            let mut body = link_body(d, owner)?;
            // 판 번호는 노트의 표에 넣을 때 쓴다. 틀로 받는 링크는 보내지 않는다(API 와 DB 가 가른다)
            if d.contains_key("version") {
                body.push(("version", Value::Int(id_of(d, "version")?)));
            }
            let out = call("/share/accept", &dict_of(body))?;
            let failed = match &out {
                Value::Dict(m) => m.get("failed").cloned(),
                _ => None,
            };
            Ok(Value::dict([
                ("ok", Value::Bool(true)),
                ("accepted", at(&out, "accepted")?.clone()),
                ("held", at(&out, "held")?.clone()),
                ("failed", failed.unwrap_or(Value::List(Vec::new()))),
            ]))
        }
        "discard" => {
            only(d, &["link", "rows"])?;
            let out = call("/share/discard", &dict_of(link_body(d, owner)?))?;
            Ok(Value::dict([("ok", Value::Bool(true)), ("discarded", at(&out, "discarded")?.clone())]))
        }
        "close" => {
            only(d, &["id"])?;
            let body = Value::dict([("actor", Value::str(owner)), ("id", Value::Int(id_of(d, "id")?))]);
            let out = call("/share/close", &body)?;
            Ok(Value::dict([("ok", Value::Bool(true)), ("closed", at(&out, "closed")?.clone())]))
        }
        "comments" => {
            only(d, &["id"])?;
            let body = Value::dict([("actor", Value::str(owner)), ("id", Value::Int(id_of(d, "id")?))]);
            call("/share/comments", &body)?;
            Ok(Value::dict([("ok", Value::Bool(true))]))
        }
        "auto" => {
            only(d, &["id", "on"])?;
            let Some(Value::Bool(on)) = d.get("on") else { return Err(Refused::bad("on").into()) };
            let body = Value::dict([("actor", Value::str(owner)), ("id", Value::Int(id_of(d, "id")?)), ("on", Value::Bool(*on))]);
            let out = call("/share/auto", &body)?;
            Ok(Value::dict([("ok", Value::Bool(true)), ("auto", at(&out, "auto")?.clone())]))
        }
        "revoke" => {
            only(d, &["id"])?;
            let body = Value::dict([("actor", Value::str(owner)), ("id", Value::Int(id_of(d, "id")?))]);
            let out = call("/share/revoke", &body)?;
            Ok(Value::dict([("ok", Value::Bool(true)), ("revoked", at(&out, "revoked")?.clone())]))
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

    #[test]
    fn share_act_forces_owner_and_checks_fields() {
        let sent = RefCell::new(Vec::new());
        let call = |p: &str, b: &Value| {
            sent.borrow_mut().push((p.to_owned(), json::dumps(b, false, false)));
            Ok(if p == "/share" {
                j(r#"{"id": 3, "expires_at": null, "token": "abc", "path": "/s/abc"}"#)
            } else {
                j(r#"{"id": 3, "revoked": true}"#)
            })
        };
        let read = |p: &str| {
            sent.borrow_mut().push((p.to_owned(), String::new()));
            Ok(j(r#"[{"id": 3, "token": "abc", "views": 2}, {"id": 2, "token": null, "views": 0}]"#))
        };
        let made = share_act(&j(r#"{"op": "make", "item": 42, "days": 7}"#), "user", Some("https://share.example:8443"), &call, &read)
            .unwrap_or_else(|_| panic!("make"));
        assert_eq!(
            json::dumps(&made, false, false),
            r#"{"ok": true, "id": 3, "expires_at": null, "path": "/s/abc", "url": "https://share.example:8443/s/abc"}"#
        );
        let bare = share_act(&j(r#"{"op": "make", "item": 42, "days": 0}"#), "user", None, &call, &read);
        assert!(matches!(bare, Err(Fail::Refused(Refused { code: "share_no_public", .. }))), "바깥 주소가 없으면 만들지 않는다");
        let listed = share_act(&j(r#"{"op": "list", "item": 42}"#), "user", Some("https://share.example"), &call, &read)
            .unwrap_or_else(|_| panic!("list"));
        assert_eq!(
            json::dumps(&listed, false, false),
            r#"{"ok": true, "list": [{"id": 3, "views": 2, "url": "https://share.example/s/abc"}, {"id": 2, "views": 0}], "public": true}"#,
            "링크 글자는 url 로만 나간다. 글자가 없는 옛 링크는 url 이 없다"
        );
        assert!(share_act(&j(r#"{"op": "refresh", "id": 3}"#), "user", None, &call, &read).is_ok());
        assert!(share_act(&j(r#"{"op": "revoke", "id": 3}"#), "user", None, &call, &read).is_ok());
        // 자동 반영: on 은 참·거짓만, 이름표는 소유자로. 거절은 API 로 가지 않는다
        let auto_call = |p: &str, b: &Value| {
            sent.borrow_mut().push((p.to_owned(), json::dumps(b, false, false)));
            Ok(j(r#"{"id": 3, "auto": true}"#))
        };
        let on =
            share_act(&j(r#"{"op": "auto", "id": 3, "on": true}"#), "user", None, &auto_call, &read).unwrap_or_else(|_| panic!("auto"));
        assert_eq!(json::dumps(&on, false, false), r#"{"ok": true, "auto": true}"#);
        assert_eq!(sent.borrow_mut().pop(), Some(("/share/auto".to_owned(), r#"{"actor": "user", "id": 3, "on": true}"#.to_owned())));
        for bad in
            [r#"{"op": "auto", "id": 3}"#, r#"{"op": "auto", "id": 3, "on": 1}"#, r#"{"op": "auto", "id": 3, "on": true, "actor": "bot"}"#]
        {
            assert!(matches!(share_act(&j(bad), "user", None, &auto_call, &read), Err(Fail::Refused(_))), "{bad}");
        }
        let bare = share_act(&j(r#"{"op": "list", "item": 42}"#), "user", None, &call, &read).unwrap_or_else(|_| panic!("list"));
        assert!(!json::dumps(&bare, false, false).contains("abc"), "공개 주소가 없으면 링크 글자도 내보내지 않는다");
        assert_eq!(
            *sent.borrow(),
            vec![
                ("/share".to_owned(), r#"{"actor": "user", "item": 42, "days": 7}"#.to_owned()),
                ("/shares?item=42".to_owned(), String::new()),
                ("/share/refresh".to_owned(), r#"{"actor": "user", "id": 3}"#.to_owned()),
                ("/share/revoke".to_owned(), r#"{"actor": "user", "id": 3}"#.to_owned()),
                ("/shares?item=42".to_owned(), String::new()),
            ]
        );
        let refused = |s: &str| match share_act(&j(s), "user", None, &call, &read) {
            Err(Fail::Refused(r)) => r.field.unwrap_or_default(),
            _ => "passed".to_owned(),
        };
        assert_eq!(refused(r#"{"op": "make", "item": 42, "days": 2}"#), "days");
        assert_eq!(refused(r#"{"op": "make", "item": 42, "days": "7"}"#), "days");
        assert_eq!(refused(r#"{"op": "make", "item": 42, "days": 7, "actor": "bot"}"#), "actor");
        assert_eq!(refused(r#"{"op": "make", "item": -1, "days": 7}"#), "item");
        assert_eq!(refused(r#"{"op": "list", "item": "42&x=1"}"#), "item");
        assert_eq!(refused(r#"{"op": "revoke", "id": 0}"#), "id");
        assert_eq!(refused(r#"{"op": "refresh", "id": 3, "item": 42}"#), "item");
        assert_eq!(refused(r#"{"op": "view"}"#), "op");
        assert_eq!(sent.borrow().len(), 5, "거절한 요청은 API 로 가지 않는다");
    }

    #[test]
    fn form_ops_force_owner_and_check_shapes() {
        let sent = RefCell::new(Vec::new());
        let call = |p: &str, b: &Value| {
            sent.borrow_mut().push((p.to_owned(), json::dumps(b, false, false)));
            Ok(j(match p {
                "/share/form" => r#"{"id": 5, "expires_at": null, "token": "abc", "path": "/s/abc"}"#,
                "/share/accept" => r#"{"item_id": 42, "accepted": 2, "item": {}, "held": [{"id": 9, "rule": "password"}]}"#,
                "/share/discard" => r#"{"id": 5, "discarded": 1}"#,
                "/share/comments" => r#"{"id": 3, "open": true}"#,
                _ => r#"{"id": 5, "closed": true}"#,
            }))
        };
        let read = |p: &str| {
            sent.borrow_mut().push((p.to_owned(), String::new()));
            Ok(j(r#"[{"id": 5, "rows": []}]"#))
        };
        let run = |s: &str, public: Option<&str>| share_act(&j(s), "user", public, &call, &read);
        let out = |s: &str| json::dumps(&run(s, Some("https://share.example")).unwrap_or_else(|_| panic!("{s}")), false, false);
        let form = r#"{"op": "form", "item": 42, "days": 7, "fields": [{"name": "이름", "format": "text", "required": true}, {"name": "참석", "format": "select", "options": ["참석", "불참"]}]}"#;
        assert_eq!(out(form), r#"{"ok": true, "id": 5, "expires_at": null, "path": "/s/abc", "url": "https://share.example/s/abc"}"#);
        assert!(matches!(run(form, None), Err(Fail::Refused(Refused { code: "share_no_public", .. }))));
        assert_eq!(out(r#"{"op": "rows", "item": 42}"#), r#"{"ok": true, "list": [{"id": 5, "rows": []}]}"#);
        assert_eq!(
            out(r#"{"op": "accept", "link": 5, "version": 3, "rows": [9, 10]}"#),
            r#"{"ok": true, "accepted": 2, "held": [{"id": 9, "rule": "password"}], "failed": []}"#
        );
        assert!(out(r#"{"op": "accept", "link": 5, "version": 3}"#).starts_with(r#"{"ok": true, "accepted": 2"#));
        assert_eq!(out(r#"{"op": "discard", "link": 5, "rows": [9]}"#), r#"{"ok": true, "discarded": 1}"#);
        assert_eq!(out(r#"{"op": "close", "id": 5}"#), r#"{"ok": true, "closed": true}"#);
        assert_eq!(out(r#"{"op": "comments", "id": 3}"#), r#"{"ok": true}"#);
        assert_eq!(
            *sent.borrow(),
            vec![
                ("/share/form".to_owned(), r#"{"actor": "user", "item": 42, "days": 7, "fields": [{"name": "이름", "format": "text", "required": true}, {"name": "참석", "format": "select", "options": ["참석", "불참"]}]}"#.to_owned()),
                ("/shares/rows?item=42".to_owned(), String::new()),
                ("/share/accept".to_owned(), r#"{"actor": "user", "link": 5, "rows": [9, 10], "version": 3}"#.to_owned()),
                ("/share/accept".to_owned(), r#"{"actor": "user", "link": 5, "version": 3}"#.to_owned()),
                ("/share/discard".to_owned(), r#"{"actor": "user", "link": 5, "rows": [9]}"#.to_owned()),
                ("/share/close".to_owned(), r#"{"actor": "user", "id": 5}"#.to_owned()),
                ("/share/comments".to_owned(), r#"{"actor": "user", "id": 3}"#.to_owned()),
            ]
        );
        let refused = |s: &str| match run(s, Some("https://share.example")) {
            Err(Fail::Refused(r)) => r.field.unwrap_or_default(),
            _ => "passed".to_owned(),
        };
        assert_eq!(refused(r#"{"op": "form", "item": 42, "days": 7}"#), "fields");
        assert_eq!(refused(r#"{"op": "form", "item": 42, "days": 7, "fields": []}"#), "fields");
        assert_eq!(refused(r#"{"op": "form", "item": 42, "days": 7, "fields": [{"name": "이름"}]}"#), "fields");
        assert_eq!(
            refused(r#"{"op": "form", "item": 42, "days": 7, "fields": [{"name": "이름", "format": "text", "actor": "bot"}]}"#),
            "fields"
        );
        assert_eq!(
            refused(r#"{"op": "form", "item": 42, "days": 7, "fields": [{"name": "이름", "format": "select", "options": [1]}]}"#),
            "fields"
        );
        assert_eq!(refused(r#"{"op": "form", "item": 42, "days": 3, "fields": [{"name": "이름", "format": "text"}]}"#), "days");
        assert_eq!(refused(r#"{"op": "accept", "link": 5, "version": 0}"#), "version");
        assert_eq!(refused(r#"{"op": "form", "item": 42, "days": 7, "type": ""}"#), "type");
        assert_eq!(
            refused(r#"{"op": "form", "item": 42, "days": 7, "type": "독서", "fields": [{"name": "이름", "format": "text"}]}"#),
            "type"
        );
        assert_eq!(refused(r#"{"op": "types", "item": 42}"#), "item");
        assert_eq!(refused(r#"{"op": "accept", "link": 5, "version": 3, "rows": []}"#), "rows");
        assert_eq!(refused(r#"{"op": "accept", "link": 5, "version": 3, "rows": ["9"]}"#), "rows");
        assert_eq!(refused(r#"{"op": "accept", "link": 5, "version": 3, "actor": "bot"}"#), "actor");
        assert_eq!(refused(r#"{"op": "discard", "link": 0}"#), "link");
        assert_eq!(refused(r#"{"op": "close", "id": 5, "item": 1}"#), "item");
        assert_eq!(refused(r#"{"op": "comments", "id": 3, "actor": "bot"}"#), "actor");
        // 틀로 받기: 칸 대신 틀 이름을 보내고, 넣을 때 판 번호는 없어도 된다. 틀에 안 맞아 남은 줄은 failed 로 온다
        let typed = r#"{"op": "form", "item": 42, "days": 7, "type": "독서"}"#;
        assert!(out(typed).starts_with(r#"{"ok": true, "id": 5"#));
        assert!(out(r#"{"op": "accept", "link": 5}"#).ends_with(r#""failed": []}"#));
        assert_eq!(
            sent.borrow()[7..],
            [
                ("/share/form".to_owned(), r#"{"actor": "user", "item": 42, "days": 7, "type": "독서"}"#.to_owned()),
                ("/share/accept".to_owned(), r#"{"actor": "user", "link": 5}"#.to_owned()),
            ]
        );
        assert_eq!(sent.borrow().len(), 9, "거절한 요청은 API 로 가지 않는다");
    }

    /// 답을 못 받고 다시 누른 만들기는 같은 열쇠로 온다. 같은 요청·같은 열쇠면 API 를 한 번만 부르고 처음 답을 준다
    #[test]
    fn same_key_makes_one_link() {
        let made = RefCell::new(0);
        let call = |p: &str, _: &Value| {
            *made.borrow_mut() += 1;
            Ok(j(&format!(r#"{{"id": {}, "expires_at": null, "path": "/s/{p}{}"}}"#, *made.borrow(), *made.borrow())))
        };
        let read = |_: &str| Ok(j("[]"));
        let base = Some("https://share.example");
        let act = |raw: &str| share_act(&j(raw), "user", base, &call, &read).map(|v| json::dumps(&v, false, false)).ok();
        let key = "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a01";
        let make = format!(r#"{{"op": "make", "item": 42, "days": 7, "request_id": "{key}"}}"#);
        let first = act(&make);
        assert!(first.as_deref().is_some_and(|f| f.contains(r#""id": 1"#)), "{first:?}");
        assert_eq!(act(&make), first, "같은 열쇠로 다시 오면 처음 답");
        assert_eq!(*made.borrow(), 1);
        // 기간을 바꿔 누른 것은 다른 요청이다
        assert!(act(&format!(r#"{{"op": "make", "item": 42, "days": 1, "request_id": "{key}"}}"#)).is_some());
        assert_eq!(*made.borrow(), 2);
        // 열쇠가 없으면 늘 만든다(옛 화면 판)
        act(r#"{"op": "make", "item": 42, "days": 7}"#);
        act(r#"{"op": "make", "item": 42, "days": 7}"#);
        assert_eq!(*made.borrow(), 4);
        let form = format!(r#"{{"op": "form", "item": 42, "days": 7, "type": "독서", "request_id": "{key}"}}"#);
        let first = act(&form);
        assert_eq!(act(&form), first, "받는 링크도 같다");
        assert_eq!(*made.borrow(), 5);
        for bad in ["", "5A5A5A5A5A5A5A5A5A5A5A5A5A5A5A01", "5a5a", "null"] {
            let raw = if bad == "null" {
                r#"{"op": "make", "item": 42, "days": 7, "request_id": null}"#.to_owned()
            } else {
                format!(r#"{{"op": "make", "item": 42, "days": 7, "request_id": "{bad}"}}"#)
            };
            let got = share_act(&j(&raw), "user", base, &call, &read);
            assert!(matches!(got, Err(Fail::Refused(Refused { field: Some(ref f), .. })) if f == "request_id"), "{bad}");
        }
        assert_eq!(*made.borrow(), 5, "모양이 틀린 열쇠는 API 로 가지 않는다");
    }

    #[test]
    fn types_lists_only_frames_a_form_link_can_use() {
        let many: Vec<String> = (0..20).map(|i| format!(r#"{{"name": "칸{i}", "format": "text"}}"#)).collect();
        let all = format!(
            r#"[{{"name": "독서", "kind": "note", "props": [{{"name": "저자", "format": "text", "required": true}}, {{"name": "관련", "format": "ref"}}, {{"name": "메모", "format": "text", "hidden": true}}, {{"name": "쪽수", "format": "number"}}]}},
                {{"name": "할 일 틀", "kind": "task", "props": []}},
                {{"name": "모임", "kind": "event", "props": []}},
                {{"name": "묶인 틀", "kind": "note", "props": [{{"name": "관련", "format": "ref", "required": true}}]}},
                {{"name": "제목 칸 틀", "kind": "note", "props": [{{"name": "제목", "format": "text"}}]}},
                {{"name": "세로줄 틀", "kind": "note", "props": [{{"name": "가|나", "format": "text"}}]}},
                {{"name": "칸 많은 틀", "kind": "note", "props": [{}]}},
                {{"name": "숨긴 제목 틀", "kind": "note", "props": [{{"name": "제목", "format": "text", "hidden": true}}]}}]"#,
            many.join(", ")
        );
        let call = |_: &str, _: &Value| -> R<Value> { panic!("쓰기는 부르지 않는다") };
        let read = |p: &str| {
            assert_eq!(p, "/types");
            Ok(j(&all))
        };
        let out = share_act(&j(r#"{"op": "types"}"#), "user", None, &call, &read).unwrap_or_else(|_| panic!("types"));
        assert_eq!(
            json::dumps(&out, false, false),
            r#"{"ok": true, "list": [{"name": "독서", "fields": ["저자", "쪽수"]}, {"name": "할 일 틀", "fields": []}, {"name": "숨긴 제목 틀", "fields": []}]}"#
        );
    }

    #[test]
    fn public_base_takes_only_https_hosts() {
        let t = |s: &str| public_base(&toml::from_str(s).unwrap());
        assert_eq!(t(r#"share_public_url = "https://share.example:8443/""#).as_deref(), Some("https://share.example:8443"));
        assert_eq!(t(r#"share_public_url = "http://share.example""#), None);
        assert_eq!(t(r#"share_public_url = "https://share.example/x?y""#), None);
        assert_eq!(t(""), None);
    }
}
