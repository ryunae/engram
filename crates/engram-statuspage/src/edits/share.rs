//! 노트 공유 링크 칸의 동작: `POST /share/act`. 문(머리글·본문 종류·주인 기기)은 `http.rs` 가 `edit` 과 같은 차례로 본다.
//!
//! 동작은 넷이다. `list`(그 노트의 링크 목록), `make`(새 링크, 기간 0·1·7·30일), `refresh`(같은 주소로 다시 내보내기), `revoke`(끊기).
//! API 의 `/share`·`/shares` 는 owner 범위라 손잡이가 소유자 토큰을 싣는다(`Ops::call_owner`). 이름표는 늘 소유자다.
//! 링크 글자(토큰)는 만든 답과 목록의 `url` 에 있다(다시 복사). 로그에는 남기지 않는다.

use super::*;

/// 1~18자리 양의 정수(노트·링크 번호).
fn id_of(d: &IndexMap<String, Value>, k: &str) -> Result<String, Refused> {
    match d.get(k) {
        Some(Value::Int(n)) if n != "0" && n.len() <= 18 && n.bytes().all(|b| b.is_ascii_digit()) => Ok(n.clone()),
        _ => Err(Refused::bad(k)),
    }
}

/// 받는 칸 말고 다른 칸이 있으면 그 칸을 거절한다.
fn only(d: &IndexMap<String, Value>, keys: &[&str]) -> Result<(), Refused> {
    match d.keys().find(|k| k.as_str() != "op" && !keys.contains(&k.as_str())) {
        Some(k) => Err(Refused::bad(k)),
        None => Ok(()),
    }
}

/// 공개 주소의 앞부분. `share_public_url`(예: `https://<기기>.ts.net:8443`)이 `https://` 로 시작할 때만 쓴다. 끝의 `/` 는 뗀다.
pub fn public_base(raw: &toml::Table) -> Option<String> {
    let v = raw.get("share_public_url")?.as_str()?.trim().trim_end_matches('/');
    let rest = v.strip_prefix("https://")?;
    let ok = !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b));
    ok.then(|| v.to_owned())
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
            only(d, &["item", "days"])?;
            let item = id_of(d, "item")?;
            let days = match d.get("days") {
                Some(Value::Int(n)) if ["0", "1", "7", "30"].contains(&n.as_str()) => n.clone(),
                _ => return Err(Refused::bad("days").into()),
            };
            // 바깥 주소가 없으면 받은 사람이 열 수 없는 링크라 만들지 않는다
            let Some(base) = public else { return Err(Refused::new("share_no_public").into()) };
            let body = Value::dict([("actor", Value::str(owner)), ("item", Value::Int(item)), ("days", Value::Int(days))]);
            let out = call("/share", &body)?;
            let path = s_of(at(&out, "path")?)?.to_owned();
            let url = Value::str(format!("{base}{path}"));
            Ok(Value::dict([
                ("ok", Value::Bool(true)),
                ("id", at(&out, "id")?.clone()),
                ("expires_at", at(&out, "expires_at")?.clone()),
                ("path", Value::str(path)),
                ("url", url),
            ]))
        }
        "refresh" => {
            only(d, &["id"])?;
            let body = Value::dict([("actor", Value::str(owner)), ("id", Value::Int(id_of(d, "id")?))]);
            call("/share/refresh", &body)?;
            Ok(Value::dict([("ok", Value::Bool(true))]))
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
    fn public_base_takes_only_https_hosts() {
        let t = |s: &str| public_base(&toml::from_str(s).unwrap());
        assert_eq!(t(r#"share_public_url = "https://share.example:8443/""#).as_deref(), Some("https://share.example:8443"));
        assert_eq!(t(r#"share_public_url = "http://share.example""#), None);
        assert_eq!(t(r#"share_public_url = "https://share.example/x?y""#), None);
        assert_eq!(t(""), None);
    }
}
