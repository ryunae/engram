//! 값 다루기. `d["k"]` 에 키가 없으면 `Stop::Crash` 로 올라가 답 없이 연결을 끊는다.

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

/// `html.escape`.
pub fn e(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            c => out.push(c),
        }
    }
    out
}

/// `html.escape(d[k])`. 글이 아니면 끊는다.
pub fn es(d: &Value, k: &str) -> R<String> {
    Ok(e(s_of(at(d, k)?)?))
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

/// `int(d[k])` 를 글자로.
pub fn id_of(d: &Value, k: &str) -> R<String> {
    int_of(at(d, k)?)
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

/// `str.translate(EXPLICIT_BIDI)`. U+202A..U+202E, U+2066..U+2069 를 지운다.
pub fn no_bidi(s: &str) -> String {
    s.chars().filter(|c| !matches!(*c as u32, 0x202A..=0x202E | 0x2066..=0x2069)).collect()
}

/// `common.visible`.
pub fn visible(s: &str) -> bool {
    s.chars().any(|c| engram_core::lnps(c) && !matches!(c, '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}' | '\u{2800}'))
}

/// `urllib.parse.quote(s, safe=...)`. `_.-~` 와 영숫자는 그대로다.
pub fn quote(s: &str, safe: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) || safe.as_bytes().contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `sum`, `len` 같은 데서 쓰는 글자 수.
pub fn chars(s: &str) -> usize {
    s.chars().count()
}
