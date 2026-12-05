//! `json.loads`·`json.dumps` 와 같은 JSON. 큰 정수, 소수 표기, NaN, 사전 순서까지 맞춘다.

use indexmap::IndexMap;

use crate::py;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// 십진 글자. 크기 제한이 없고 `-0` 이 없다.
    Int(String),
    Float(f64),
    Str(String),
    List(Vec<Value>),
    Dict(IndexMap<String, Value>),
}

impl Value {
    pub fn int(n: i128) -> Value {
        Value::Int(n.to_string())
    }

    pub fn str(s: impl Into<String>) -> Value {
        Value::Str(s.into())
    }

    pub fn dict<const N: usize>(pairs: [(&str, Value); N]) -> Value {
        Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
}

#[derive(Debug, PartialEq)]
pub enum LoadError {
    /// `ValueError`
    Invalid,
    /// `RecursionError`
    TooDeep,
}

// ponytail: 재귀라 스택에 맞춰 천 겹까지만 읽는다. 저장된 값이 이만큼 깊을 일이 없다
const MAX_DEPTH: usize = 1_000;
const MAX_INT_DIGITS: usize = 4300;

/// `json.loads(raw, parse_constant=finite, parse_float=finite)` 의 실패.
#[derive(Debug, PartialEq)]
pub enum BodyError {
    Invalid,
    TooDeep,
    /// 앞에서부터 읽다 만난 NaN, Infinity, 넘치는 소수.
    NotFinite,
}

struct Parser<'a> {
    s: &'a [u8],
    text: &'a str,
    i: usize,
    lone: bool,
    /// 켜면 유한하지 않은 수에서 멈추고 `saw_nonfinite` 를 세운다.
    finite: bool,
    saw_nonfinite: bool,
    /// 짝 없는 서로게이트 자리에 넣는 글자.
    lone_as: char,
}

/// `json.loads(str)`.
pub fn loads(text: &str) -> Result<Value, LoadError> {
    loads_flag(text).map(|(v, _)| v)
}

/// 값과 함께, 짝 없는 서로게이트가 있었는지 돌려준다. Rust 글자에 담을 수 없어 U+FFFD 로 바꿔 둔다.
pub fn loads_flag(text: &str) -> Result<(Value, bool), LoadError> {
    if text.starts_with('\u{feff}') {
        return Err(LoadError::Invalid);
    }
    let mut p = Parser { s: text.as_bytes(), text, i: 0, lone: false, finite: false, saw_nonfinite: false, lone_as: '\u{fffd}' };
    p.document().map(|v| (v, p.lone))
}

/// 짝 없는 서로게이트를 대신하는 글자. Rust 글자에 담을 수 없어서, 숨은 글자 검사에 똑같이 걸리는 Cf 글자를 쓴다.
pub const LONE: char = '\u{e007f}';

/// `json.loads(str)`. 짝 없는 서로게이트를 `LONE` 으로 바꾼다. 값을 검사하는 입구에서 쓴다.
pub fn loads_marked(text: &str) -> Result<Value, LoadError> {
    if text.starts_with('\u{feff}') {
        return Err(LoadError::Invalid);
    }
    let mut p = Parser { s: text.as_bytes(), text, i: 0, lone: false, finite: false, saw_nonfinite: false, lone_as: LONE };
    p.document()
}

/// HTTP 요청 본문. 값과 함께 짝 없는 서로게이트가 있었는지 돌려준다. UTF-8 만 받는다.
pub fn loads_body(raw: &[u8]) -> Result<(Value, bool), BodyError> {
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    let text = std::str::from_utf8(raw).map_err(|_| BodyError::Invalid)?;
    let mut p = Parser { s: text.as_bytes(), text, i: 0, lone: false, finite: true, saw_nonfinite: false, lone_as: '\u{fffd}' };
    match p.document() {
        Ok(v) => Ok((v, p.lone)),
        Err(_) if p.saw_nonfinite => Err(BodyError::NotFinite),
        Err(LoadError::TooDeep) => Err(BodyError::TooDeep),
        Err(LoadError::Invalid) => Err(BodyError::Invalid),
    }
}

/// `json.loads(bytes)`. UTF-8 만 받는다. 앞의 BOM 은 건너뛴다.
pub fn loads_bytes(raw: &[u8]) -> Result<Value, LoadError> {
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    loads(std::str::from_utf8(raw).map_err(|_| LoadError::Invalid)?)
}

impl Parser<'_> {
    fn document(&mut self) -> Result<Value, LoadError> {
        self.ws();
        let v = self.value(0)?;
        self.ws();
        if self.i != self.s.len() {
            return Err(LoadError::Invalid);
        }
        Ok(v)
    }

    fn float(&mut self, f: f64) -> Result<Value, LoadError> {
        if self.finite && !f.is_finite() {
            self.saw_nonfinite = true;
            return Err(LoadError::Invalid);
        }
        Ok(Value::Float(f))
    }

    fn ws(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.s.get(self.i) {
            self.i += 1;
        }
    }

    fn lit(&mut self, word: &str) -> bool {
        let hit = self.s[self.i..].starts_with(word.as_bytes());
        if hit {
            self.i += word.len();
        }
        hit
    }

    fn value(&mut self, depth: usize) -> Result<Value, LoadError> {
        if depth > MAX_DEPTH {
            return Err(LoadError::TooDeep);
        }
        match self.s.get(self.i).copied().ok_or(LoadError::Invalid)? {
            b'"' => {
                self.i += 1;
                self.string().map(Value::Str)
            }
            b'{' => self.dict(depth),
            b'[' => self.list(depth),
            b'n' if self.lit("null") => Ok(Value::Null),
            b't' if self.lit("true") => Ok(Value::Bool(true)),
            b'f' if self.lit("false") => Ok(Value::Bool(false)),
            b'N' if self.lit("NaN") => self.float(f64::NAN),
            b'I' if self.lit("Infinity") => self.float(f64::INFINITY),
            b'-' if self.lit("-Infinity") => self.float(f64::NEG_INFINITY),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(LoadError::Invalid),
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while matches!(self.s.get(self.i), Some(b'0'..=b'9')) {
            self.i += 1;
        }
        self.i - start
    }

    fn number(&mut self) -> Result<Value, LoadError> {
        let start = self.i;
        if self.s[self.i] == b'-' {
            self.i += 1;
        }
        match self.s.get(self.i) {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(LoadError::Invalid),
        }
        let int_end = self.i;
        let mut float = false;
        if self.s.get(self.i) == Some(&b'.') && matches!(self.s.get(self.i + 1), Some(b'0'..=b'9')) {
            self.i += 1;
            self.digits();
            float = true;
        }
        if matches!(self.s.get(self.i), Some(b'e' | b'E')) {
            let mark = self.i;
            self.i += 1;
            if matches!(self.s.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if self.digits() == 0 {
                self.i = mark;
            } else {
                float = true;
            }
        }
        let num = &self.text[start..self.i];
        if float {
            let f = num.parse().map_err(|_| LoadError::Invalid)?;
            return self.float(f);
        }
        if int_end - start - usize::from(self.s[start] == b'-') > MAX_INT_DIGITS {
            return Err(LoadError::Invalid);
        }
        Ok(Value::Int(py::normal_int(num)))
    }

    fn hex4(&mut self) -> Result<u32, LoadError> {
        let got = self.s.get(self.i..self.i + 4).ok_or(LoadError::Invalid)?;
        if !got.iter().all(u8::is_ascii_hexdigit) {
            return Err(LoadError::Invalid);
        }
        let v = u32::from_str_radix(&self.text[self.i..self.i + 4], 16).map_err(|_| LoadError::Invalid)?;
        self.i += 4;
        Ok(v)
    }

    fn string(&mut self) -> Result<String, LoadError> {
        let mut out = String::new();
        loop {
            let start = self.i;
            while !matches!(self.s.get(self.i), None | Some(b'"' | b'\\' | 0..=0x1f)) {
                self.i += 1;
            }
            out.push_str(&self.text[start..self.i]);
            match self.s.get(self.i).copied() {
                Some(b'"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.i += 1;
                    let esc = self.s.get(self.i).copied().ok_or(LoadError::Invalid)?;
                    self.i += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let cp = self.unit()?;
                            out.push(char::from_u32(cp).unwrap_or(self.lone_as));
                        }
                        _ => return Err(LoadError::Invalid),
                    }
                }
                _ => return Err(LoadError::Invalid),
            }
        }
    }

    /// `\uXXXX` 뒤. 서로게이트 짝은 합치고 짝이 없으면 표시해 둔다.
    fn unit(&mut self) -> Result<u32, LoadError> {
        let hi = self.hex4()?;
        if (0xD800..0xDC00).contains(&hi) && self.s[self.i..].starts_with(b"\\u") {
            let mark = self.i;
            self.i += 2;
            let lo = self.hex4()?;
            if (0xDC00..0xE000).contains(&lo) {
                return Ok(0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00));
            }
            self.i = mark;
        }
        if (0xD800..0xE000).contains(&hi) {
            self.lone = true;
        }
        Ok(hi)
    }

    fn list(&mut self, depth: usize) -> Result<Value, LoadError> {
        self.i += 1;
        let mut out = Vec::new();
        self.ws();
        if self.lit("]") {
            return Ok(Value::List(out));
        }
        loop {
            self.ws();
            out.push(self.value(depth + 1)?);
            self.ws();
            if self.lit("]") {
                return Ok(Value::List(out));
            }
            if !self.lit(",") {
                return Err(LoadError::Invalid);
            }
        }
    }

    fn dict(&mut self, depth: usize) -> Result<Value, LoadError> {
        self.i += 1;
        let mut out = IndexMap::new();
        self.ws();
        if self.lit("}") {
            return Ok(Value::Dict(out));
        }
        loop {
            self.ws();
            if !self.lit("\"") {
                return Err(LoadError::Invalid);
            }
            let key = self.string()?;
            self.ws();
            if !self.lit(":") {
                return Err(LoadError::Invalid);
            }
            self.ws();
            let v = self.value(depth + 1)?;
            out.insert(key, v);
            self.ws();
            if self.lit("}") {
                return Ok(Value::Dict(out));
            }
            if !self.lit(",") {
                return Err(LoadError::Invalid);
            }
        }
    }
}

fn escape_into(out: &mut String, s: &str, ensure_ascii: bool) {
    out.push('"');
    for c in s.chars() {
        escape_char(out, c, ensure_ascii);
    }
    out.push('"');
}

fn escape_char(out: &mut String, c: char, ensure_ascii: bool) {
    match c {
        '"' => out.push_str("\\\""),
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\u{c}' => out.push_str("\\f"),
        '\u{8}' => out.push_str("\\b"),
        c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
        c if ensure_ascii && !(' '..='~').contains(&c) => {
            let mut units = [0; 2];
            for u in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{:04x}", u));
            }
        }
        c => out.push(c),
    }
}

/// `json.dumps(c)[1:-1]`.
pub fn escaped_char(c: char) -> String {
    let mut out = String::new();
    escape_char(&mut out, c, true);
    out
}

fn float_text(f: f64) -> String {
    if f.is_nan() {
        "NaN".into()
    } else if f.is_infinite() {
        (if f > 0.0 { "Infinity" } else { "-Infinity" }).into()
    } else {
        py::float_repr(f)
    }
}

fn scalar(out: &mut String, v: &Value, ensure_ascii: bool) -> bool {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(n) => out.push_str(n),
        Value::Float(f) => out.push_str(&float_text(*f)),
        Value::Str(s) => escape_into(out, s, ensure_ascii),
        _ => return false,
    }
    true
}

fn sorted_keys(m: &IndexMap<String, Value>, sort_keys: bool) -> Vec<(&String, &Value)> {
    let mut rows: Vec<_> = m.iter().collect();
    if sort_keys {
        rows.sort_by(|a, b| a.0.cmp(b.0));
    }
    rows
}

fn flat(out: &mut String, v: &Value, ensure_ascii: bool, sort_keys: bool) {
    if scalar(out, v, ensure_ascii) {
        return;
    }
    match v {
        Value::List(items) => {
            out.push('[');
            for (i, x) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                flat(out, x, ensure_ascii, sort_keys);
            }
            out.push(']');
        }
        Value::Dict(m) => {
            out.push('{');
            for (i, (k, x)) in sorted_keys(m, sort_keys).into_iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                escape_into(out, k, ensure_ascii);
                out.push_str(": ");
                flat(out, x, ensure_ascii, sort_keys);
            }
            out.push('}');
        }
        _ => {}
    }
}

/// `json.dumps(v, ensure_ascii=..., sort_keys=...)`.
pub fn dumps(v: &Value, ensure_ascii: bool, sort_keys: bool) -> String {
    let mut out = String::new();
    flat(&mut out, v, ensure_ascii, sort_keys);
    out
}

fn tree(out: &mut String, v: &Value, level: usize, by: usize) {
    if scalar(out, v, false) {
        return;
    }
    let (open, close, empty) = match v {
        Value::List(x) => ('[', ']', x.is_empty()),
        Value::Dict(x) => ('{', '}', x.is_empty()),
        _ => return,
    };
    out.push(open);
    if !empty {
        let pad = " ".repeat(by * (level + 1));
        let mut first = true;
        let mut sep = |out: &mut String| {
            out.push_str(if first { "\n" } else { ",\n" });
            first = false;
            out.push_str(&pad);
        };
        match v {
            Value::List(items) => {
                for x in items {
                    sep(out);
                    tree(out, x, level + 1, by);
                }
            }
            Value::Dict(m) => {
                for (k, x) in m {
                    sep(out);
                    escape_into(out, k, false);
                    out.push_str(": ");
                    tree(out, x, level + 1, by);
                }
            }
            _ => {}
        }
        out.push('\n');
        out.push_str(&" ".repeat(by * level));
    }
    out.push(close);
}

/// `json.dumps(v, ensure_ascii=False, indent=2)`.
pub fn dumps_indent(v: &Value) -> String {
    dumps_indent_by(v, 2)
}

/// `json.dumps(v, ensure_ascii=False, indent=by)`.
pub fn dumps_indent_by(v: &Value, by: usize) -> String {
    let mut out = String::new();
    tree(&mut out, v, 0, by);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn back(s: &str) -> String {
        dumps(&loads(s).unwrap(), false, false)
    }

    #[test]
    fn numbers_print_like_python() {
        for (input, want) in [
            ("1", "1"),
            ("-0", "0"),
            ("007e0", ""),
            ("1.0", "1.0"),
            ("1e5", "100000.0"),
            ("1E+2", "100.0"),
            ("1.10", "1.1"),
            ("-0.0", "-0.0"),
            ("1e16", "1e+16"),
            ("1e-5", "1e-05"),
            ("0.0001", "0.0001"),
            ("1.5e300", "1.5e+300"),
            ("123456789012345678901234567890", "123456789012345678901234567890"),
            ("NaN", "NaN"),
            ("Infinity", "Infinity"),
            ("-Infinity", "-Infinity"),
            ("1e400", "Infinity"),
            ("9007199254740993.0", "9007199254740992.0"),
        ] {
            if want.is_empty() {
                assert!(loads(input).is_err());
            } else {
                assert_eq!(back(input), want, "{input}");
            }
        }
    }

    #[test]
    fn lone_surrogate_mark_and_digit_limit() {
        assert_eq!(loads_marked(r#""a\ud800\ud83d\ude00""#).unwrap(), Value::str("a\u{e007f}😀"));
        assert!(loads(&"1".repeat(4300)).is_ok() && loads(&format!("-{}", "1".repeat(4300))).is_ok());
        assert!(loads(&"1".repeat(4301)).is_err() && loads(&format!("-{}", "1".repeat(4301))).is_err());
    }

    #[test]
    fn rejects_what_python_rejects() {
        for bad in ["", "01", "1.", "-", "[1,]", "{\"a\":1,}", "{a:1}", "\"\t\"", "\"\\x\"", "\"\\u12\"", "tru", "\u{feff}1", "1 2"] {
            assert!(loads(bad).is_err(), "{bad:?}");
        }
        assert_eq!(loads(&"[".repeat(100_000)), Err(LoadError::TooDeep));
    }

    #[test]
    fn request_bodies() {
        assert_eq!(loads_body(b"\xef\xbb\xbf{}").map(|x| x.1), Ok(false));
        assert_eq!(loads_body(br#"["\ud800"]"#).map(|x| x.1), Ok(true));
        for raw in [&b"NaN"[..], b"[Infinity]", b"-Infinity", b"1e400", b"[1e400, oops"] {
            assert_eq!(loads_body(raw), Err(BodyError::NotFinite), "{raw:?}");
        }
        assert_eq!(loads_body(b"[oops, 1e400]"), Err(BodyError::Invalid));
        assert_eq!(loads_body(b"\xff"), Err(BodyError::Invalid));
        assert_eq!(loads_body("[".repeat(2000).as_bytes()), Err(BodyError::TooDeep));
    }

    #[test]
    fn keys_keep_first_place_and_last_value() {
        assert_eq!(back(r#"{"b": 1, "a": 2, "b": 3}"#), r#"{"b": 3, "a": 2}"#);
        assert_eq!(
            dumps(&loads(r#"{"b": {"z": 1, "가": 2, "a": 3}, "a": [1, 2.5]}"#).unwrap(), false, true),
            r#"{"a": [1, 2.5], "b": {"a": 3, "z": 1, "가": 2}}"#
        );
    }

    #[test]
    fn strings_escape_like_python() {
        assert_eq!(back(r#""\u0041\ud83d\ude00\u001f\u007f\"\\\/\b\f\n\r\t""#), "\"A😀\\u001f\u{7f}\\\"\\\\/\\b\\f\\n\\r\\t\"");
        assert_eq!(dumps(&Value::str("가😀\u{7f}"), true, false), "\"\\uac00\\ud83d\\ude00\\u007f\"");
        assert_eq!(escaped_char('\u{e0001}'), "\\udb40\\udc01");
        assert!(loads_flag(r#""\ud800""#).unwrap().1);
        assert!(!loads_flag(r#""\ud83d\ude00""#).unwrap().1);
    }

    #[test]
    fn indent_matches_python() {
        let v = loads(r#"{"a": [], "b": {}, "c": [1, {"d": null}], "e": "가"}"#).unwrap();
        assert_eq!(
            dumps_indent(&v),
            "{\n  \"a\": [],\n  \"b\": {},\n  \"c\": [\n    1,\n    {\n      \"d\": null\n    }\n  ],\n  \"e\": \"가\"\n}"
        );
    }
}
