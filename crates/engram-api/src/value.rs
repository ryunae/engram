//! JSON 값의 뜻 중 경로들이 기대는 것. `==`, `set()`, 칸 꺼내기.

use engram_core::json::Value;
use engram_core::py;

use crate::fail::{D, Fail, R};

fn int_text(v: &Value) -> Option<String> {
    match v {
        Value::Bool(b) => Some(if *b { "1" } else { "0" }.into()),
        Value::Int(n) => Some(n.clone()),
        Value::Float(f) if f.is_finite() && f.fract() == 0.0 => Some(py::normal_int(&format!("{f:.0}"))),
        _ => None,
    }
}

/// 값 견주기(`==`). `1 == 1.0 == True` 이고 사전은 차례를 보지 않는다.
pub fn eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::List(x), Value::List(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| eq(p, q)),
        (Value::Dict(x), Value::Dict(y)) => dict_eq(x, y),
        _ => matches!((int_text(a), int_text(b)), (Some(x), Some(y)) if x == y),
    }
}

pub fn dict_eq(x: &D, y: &D) -> bool {
    x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| eq(v, w)))
}

pub fn list_eq(x: &[Value], y: &[Value]) -> bool {
    x.len() == y.len() && x.iter().zip(y).all(|(p, q)| eq(p, q))
}

/// `iter(v or ())`. 글자는 낱자로, 사전은 키로 돈다. 돌 수 없는 값은 `TypeError` 다.
pub fn items_of(v: Option<&Value>) -> R<Vec<Value>> {
    match v {
        Some(x) if py::truthy(x) => match x {
            Value::List(items) => Ok(items.clone()),
            Value::Str(s) => Ok(s.chars().map(|c| Value::Str(c.to_string())).collect()),
            Value::Dict(m) => Ok(m.keys().map(Value::str).collect()),
            _ => Err(Fail::Crash("TypeError")),
        },
        _ => Ok(Vec::new()),
    }
}

/// `set(v or ())`. 사전이나 목록이 든 값은 `TypeError` 다.
pub fn set_of(v: Option<&Value>) -> R<Vec<Value>> {
    let items = items_of(v)?;
    if items.iter().any(|x| matches!(x, Value::List(_) | Value::Dict(_))) {
        return Err(Fail::Crash("TypeError"));
    }
    Ok(items)
}

pub fn dict_of(v: &Value) -> R<&D> {
    match v {
        Value::Dict(m) => Ok(m),
        _ => Err(Fail::Crash("TypeError")),
    }
}

pub fn into_dict(v: Value) -> R<D> {
    match v {
        Value::Dict(m) => Ok(m),
        _ => Err(Fail::Crash("TypeError")),
    }
}

pub fn list_of(v: &Value) -> R<&[Value]> {
    match v {
        Value::List(items) => Ok(items),
        _ => Err(Fail::Crash("TypeError")),
    }
}

/// `v[k]`.
pub fn at<'a>(v: &'a Value, k: &str) -> R<&'a Value> {
    dict_of(v)?.get(k).ok_or(Fail::Crash("KeyError"))
}

pub fn text<'a>(v: &'a Value, k: &str) -> R<&'a str> {
    match at(v, k)? {
        Value::Str(s) => Ok(s),
        _ => Err(Fail::Crash("TypeError")),
    }
}

/// `int(s)`. 빈 글자면 `ValueError` 다.
pub fn int_of(s: &str) -> R<Value> {
    py::parse_int(s).map(Value::Int).ok_or(Fail::Crash("ValueError"))
}

pub fn i128_of(v: &Value) -> R<i128> {
    match v {
        Value::Int(n) => n.parse().map_err(|_| Fail::Crash("OverflowError")),
        _ => Err(Fail::Crash("TypeError")),
    }
}

/// 문자열 목록.
pub fn strings(items: impl IntoIterator<Item = String>) -> Value {
    Value::List(items.into_iter().map(Value::Str).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engram_core::json::loads;

    fn same(a: &str, b: &str) -> bool {
        eq(&loads(a).unwrap(), &loads(b).unwrap())
    }

    #[test]
    fn python_equality() {
        assert!(same("1", "1.0") && same("1", "true") && same("0", "false") && same("0.0", "false") && same("-0.0", "0"));
        assert!(same(r#"{"a": 1, "b": [2]}"#, r#"{"b": [2.0], "a": true}"#));
        assert!(
            !same("1", "\"1\"") && !same("null", "0") && !same("1.5", "1") && !same("[1]", "[1, 2]") && !same(r#"{"a": 1}"#, r#"{"b": 1}"#)
        );
        assert!(same("100000000000000000000", "1e20") && !same("100000000000000000001", "1e20"));
    }

    #[test]
    fn sets_like_python() {
        let v = |s: &str| loads(s).unwrap();
        assert_eq!(set_of(Some(&v(r#"["a"]"#))).unwrap().len(), 1);
        assert_eq!(set_of(Some(&v(r#""가나""#))).unwrap().len(), 2);
        assert_eq!(set_of(Some(&v(r#"{"a": 1}"#))).unwrap().len(), 1);
        assert!(set_of(Some(&v("0"))).unwrap().is_empty() && set_of(None).unwrap().is_empty());
        assert!(set_of(Some(&v("3"))).is_err() && set_of(Some(&v("true"))).is_err() && set_of(Some(&v("[[1]]"))).is_err());
    }
}
