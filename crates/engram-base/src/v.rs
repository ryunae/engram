//! 값 다루기. `d["k"]` 에 키가 없으면 `Stop::Crash` 로 올라간다. 화면 크레이트의 `v` 는 이것에 HTML 쪽 도우미를 더한 것이다.

pub use engram_cli::Stop;
pub use engram_cli::render::{at, items, num, s_of};
pub use engram_core::json::Value;
pub use engram_core::py::{str_of, truthy};

pub type R<T> = Result<T, Stop>;

pub fn crash(what: impl std::fmt::Display) -> Stop {
    Stop::Crash(what.to_string())
}

/// `d.get(k)`. 없으면 `Null`.
pub fn get<'a>(d: &'a Value, k: &str) -> R<&'a Value> {
    Ok(engram_cli::render::get_key(d, k)?.unwrap_or(&Value::Null))
}

/// `int(v)` 를 글자로. 글자, 소수, 참거짓도 받는다.
pub fn int_of(v: &Value) -> R<String> {
    match v {
        Value::Int(n) => Ok(n.clone()),
        Value::Bool(b) => Ok(i32::from(*b).to_string()),
        Value::Float(f) if f.is_finite() => Ok(engram_core::py::normal_int(&format!("{:.0}", f.trunc()))),
        Value::Str(s) => engram_core::py::parse_int(s).ok_or_else(|| crash("ValueError: 정수")),
        _ => Err(crash("TypeError: 정수가 아니에요")),
    }
}

/// `v == s`.
pub fn is(v: &Value, s: &str) -> bool {
    matches!(v, Value::Str(x) if x == s)
}

/// `a == b`. `1 == 1.0 == True` 다. 큰 정수와 소수는 소수로 맞춰 본다.
pub fn same(a: &Value, b: &Value) -> bool {
    fn int(v: &Value) -> Option<&str> {
        match v {
            Value::Bool(b) => Some(if *b { "1" } else { "0" }),
            Value::Int(n) => Some(n),
            _ => None,
        }
    }
    match (a, b, int(a), int(b)) {
        (.., Some(x), Some(y)) => x == y,
        (Value::Float(x), _, _, Some(y)) | (_, Value::Float(x), Some(y), _) => y.parse() == Ok(*x),
        (Value::List(x), Value::List(y), ..) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Dict(x), Value::Dict(y), ..) => x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| same(p, q))),
        _ => a == b,
    }
}
