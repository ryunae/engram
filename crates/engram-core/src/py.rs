//! 문자열과 값의 뜻(`str`, `int`, `repr`, `re`). 이름은 그쪽을 따른다.

use crate::json::{self, Value};
use crate::{decimal, hidden, printable};

/// `str.isspace` 한 글자. Rust `is_whitespace` 와 달리 `\x1c`~`\x1f` 를 포함한다.
pub fn is_space(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}') || c.is_whitespace()
}

/// `str.isalnum` 한 글자. 정규식 `\w` 는 이것과 `_` 다.
pub fn is_alnum(c: char) -> bool {
    crate::in_table(crate::unidata::ALNUM, c)
}

/// `str.isalnum` 이 참인 코드포인트 구간. 정규식 글자 묶음을 만들 때 쓴다.
pub fn alnum_ranges() -> &'static [(u32, u32)] {
    crate::unidata::ALNUM
}

/// `str.casefold`. 글자마다 따로 바꾼다.
pub fn casefold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match crate::unidata::FOLD.binary_search_by_key(&(c as u32), |x| x.0) {
            Ok(i) => out.push_str(crate::unidata::FOLD[i].1),
            Err(_) => out.push(c),
        }
    }
    out
}

pub fn split(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|w| !w.is_empty()).collect()
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `_sre.unicode_tolower`. `re.IGNORECASE` 가 글자를 비교할 때 쓴다.
pub fn re_lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// `_sre.unicode_iscased`. 대소문자가 없는 글자는 그대로 비교한다.
pub fn re_iscased(c: char) -> bool {
    re_lower(c) != c || c.to_uppercase().next() != Some(c)
}

/// `str.rstrip()`.
pub fn strip_end(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// `str.splitlines(keepends)`.
pub fn splitlines(s: &str, keepends: bool) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if !matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            continue;
        }
        let mut end = i + c.len_utf8();
        if c == '\r' && it.peek().map(|p| p.1) == Some('\n') {
            it.next();
            end += 1;
        }
        out.push(&s[start..if keepends { end } else { i }]);
        start = end;
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// `textwrap.indent(text, prefix)`.
pub fn indent(text: &str, prefix: &str) -> String {
    let mut out = String::new();
    for line in splitlines(text, true) {
        if !line.chars().all(is_space) {
            out.push_str(prefix);
        }
        out.push_str(line);
    }
    out
}

/// `s[a:b]`, 코드포인트로 센다.
pub fn slice(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}

/// `ascii(c)[1:-1]`. 숨은 글자에만 쓴다.
pub fn ascii_char(c: char) -> String {
    match c {
        '\n' => "\\n".into(),
        '\r' => "\\r".into(),
        '\t' => "\\t".into(),
        c if (c as u32) < 0x100 => format!("\\x{:02x}", c as u32),
        c if (c as u32) < 0x10000 => format!("\\u{:04x}", c as u32),
        c => format!("\\U{:08x}", c as u32),
    }
}

/// `engram.cli.plain`.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if hidden(c) { out.push_str(&ascii_char(c)) } else { out.push(c) }
    }
    out
}

/// `engram.cli.as_json`.
pub fn as_json(v: &Value) -> String {
    let mut out = String::new();
    for c in json::dumps_indent(v).chars() {
        if hidden(c) && c != '\n' { out.push_str(&json::escaped_char(c)) } else { out.push(c) }
    }
    out
}

/// `repr(float)`.
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return (if f > 0.0 { "inf" } else { "-inf" }).into();
    }
    let sci = format!("{f:e}");
    let (mantissa, exp) = sci.split_once('e').expect("{:e} 는 e 를 쓴다");
    let exp: i32 = exp.parse().expect("지수는 정수다");
    if (-4..16).contains(&exp) {
        let plain = format!("{f}");
        return if plain.contains('.') { plain } else { plain + ".0" };
    }
    format!("{mantissa}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
}

fn repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::from(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' | '\t' => out.push_str(&ascii_char(c)),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if printable(c) => out.push(c),
            c => out.push_str(&ascii_char(c)),
        }
    }
    out.push(quote);
    out
}

/// `repr(v)`.
pub fn repr(v: &Value) -> String {
    match v {
        Value::Str(s) => repr_str(s),
        Value::List(items) => format!("[{}]", items.iter().map(repr).collect::<Vec<_>>().join(", ")),
        Value::Dict(m) => {
            let rows: Vec<_> = m.iter().map(|(k, x)| format!("{}: {}", repr_str(k), repr(x))).collect();
            format!("{{{}}}", rows.join(", "))
        }
        v => str_of(v),
    }
}

/// `str(v)`. f-string 에 들어간 값도 같다.
pub fn str_of(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => (if *b { "True" } else { "False" }).into(),
        Value::Int(n) => n.clone(),
        Value::Float(f) => float_repr(*f),
        Value::Str(s) => s.clone(),
        v => repr(v),
    }
}

/// `bool(v)`.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(n) => n != "0",
        Value::Float(f) => *f != 0.0,
        Value::Str(s) => !s.is_empty(),
        Value::List(x) => !x.is_empty(),
        Value::Dict(x) => !x.is_empty(),
    }
}

/// 부호와 앞의 0 을 정리한 십진 글자. 입력은 ASCII 숫자여야 한다.
pub fn normal_int(num: &str) -> String {
    let (neg, digits) = match num.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, num.strip_prefix('+').unwrap_or(num)),
    };
    let digits = digits.trim_start_matches('0');
    match (digits.is_empty(), neg) {
        (true, _) => "0".into(),
        (false, true) => format!("-{digits}"),
        (false, false) => digits.into(),
    }
}

/// `int(s)`. 유니코드 숫자, 공백, 밑줄까지 받는다. 안 되면 None 이다.
pub fn parse_int(s: &str) -> Option<String> {
    // ASCII 글자는 `int` 가 공백 표를 거치지 않아 \x1c~\x1f 가 공백이 아니다
    let trimmed = if s.is_ascii() { s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}')) } else { strip(s) };
    let (sign, body) = match trimmed.strip_prefix(['+', '-']) {
        Some(rest) => (&trimmed[..1], rest),
        None => ("", trimmed),
    };
    let mut digits = String::with_capacity(body.len());
    let mut last_digit = false;
    for c in body.chars() {
        if c == '_' {
            if !last_digit {
                return None;
            }
            last_digit = false;
        } else {
            digits.push(char::from_digit(decimal(c)?, 10)?);
            last_digit = true;
        }
    }
    if !last_digit || digits.len() > 4300 {
        return None;
    }
    Some(normal_int(&format!("{sign}{digits}")))
}

/// `str.isdecimal`.
pub fn isdecimal(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| decimal(c).is_some())
}

/// 숫자이지만 십진 숫자가 아닌 글자(`²`, `①` 같은 것). `int()` 는 이것을 못 읽는다.
const DIGIT_ONLY: [(u32, u32); 20] = [
    (0xB2, 0xB3),
    (0xB9, 0xB9),
    (0x1369, 0x1371),
    (0x19DA, 0x19DA),
    (0x2070, 0x2070),
    (0x2074, 0x2079),
    (0x2080, 0x2089),
    (0x2460, 0x2468),
    (0x2474, 0x247C),
    (0x2488, 0x2490),
    (0x24EA, 0x24EA),
    (0x24F5, 0x24FD),
    (0x24FF, 0x24FF),
    (0x2776, 0x277E),
    (0x2780, 0x2788),
    (0x278A, 0x2792),
    (0x10A40, 0x10A43),
    (0x10E60, 0x10E68),
    (0x11052, 0x1105A),
    (0x1F100, 0x1F10A),
];

/// `str.isdigit`.
pub fn isdigit(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| decimal(c).is_some() || DIGIT_ONLY.iter().any(|&(a, b)| (a..=b).contains(&(c as u32))))
}

/// 십진 글자에 작은 수를 곱한다. `Value::Int` 가 크기 제한이 없어서다.
pub fn mul_small(num: &str, by: u32) -> String {
    let mut carry = 0u64;
    let mut out: Vec<u8> = Vec::with_capacity(num.len() + 8);
    for b in num.bytes().rev() {
        let n = u64::from(b - b'0') * u64::from(by) + carry;
        out.push(b'0' + (n % 10) as u8);
        carry = n / 10;
    }
    while carry > 0 {
        out.push(b'0' + (carry % 10) as u8);
        carry /= 10;
    }
    out.reverse();
    normal_int(&String::from_utf8(out).expect("숫자만 넣었다"))
}

/// `urllib.parse.quote_plus`.
pub fn quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b' ' => out.push('+'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => out.push(b as char),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `urllib.parse.urlencode`.
pub fn urlencode<K: AsRef<str>, V: AsRef<str>>(pairs: &[(K, V)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", quote_plus(k.as_ref()), quote_plus(v.as_ref()))).collect::<Vec<_>>().join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casefold_like_python() {
        assert_eq!(casefold("Straße ﬁ ΣΑΣ ς İ ǅ ᾳ K"), "strasse fi σασ σ i\u{307} ǆ αι k");
    }

    #[test]
    fn whitespace_and_lines() {
        assert_eq!(split(" a\u{1c}b\u{3000}c\u{a0}\n"), ["a", "b", "c"]);
        assert_eq!(strip("\u{1f} a \u{2003}"), "a");
        assert!(is_alnum('가') && is_alnum('٣') && is_alnum('½') && !is_alnum('_') && !is_alnum('\u{301}') && !is_alnum(' '));
        assert_eq!(splitlines("a\r\nb\rc\nd\u{b}e\u{85}f\u{2028}g\n", false), ["a", "b", "c", "d", "e", "f", "g"]);
        assert_eq!(splitlines("a\r\n\nb", true), ["a\r\n", "\n", "b"]);
        assert!(splitlines("", false).is_empty());
        assert_eq!(indent("첫 줄\n\n \n둘째", "  "), "  첫 줄\n\n \n  둘째");
    }

    #[test]
    fn floats() {
        for (f, want) in [
            (1.0, "1.0"),
            (0.1, "0.1"),
            (1e16, "1e+16"),
            (1e15, "1000000000000000.0"),
            (1e-5, "1e-05"),
            (1.5e-7, "1.5e-07"),
            (1234.5, "1234.5"),
            (-0.0, "-0.0"),
            (1e100, "1e+100"),
            (0.0001, "0.0001"),
        ] {
            assert_eq!(float_repr(f), want);
        }
    }

    #[test]
    fn repr_matches_python() {
        let v = json::loads(r#"{"a": ["가", "it's", "q\"", "b'\"", "\n\t\\", "\u0007", "\u00a0", "\ud83d\ude00"], "b": null, "c": true, "d": 1.5, "e": {}}"#).unwrap();
        assert_eq!(
            str_of(&v),
            r#"{'a': ['가', "it's", 'q"', 'b\'"', '\n\t\\', '\x07', '\xa0', '😀'], 'b': None, 'c': True, 'd': 1.5, 'e': {}}"#
        );
    }

    #[test]
    fn digit_classes() {
        assert!(isdecimal("٣1") && !isdecimal("²") && !isdecimal(""));
        assert!(isdigit("٣1²①") && !isdigit("½") && !isdigit("") && !isdigit("1a"));
    }

    #[test]
    fn ints() {
        for (s, want) in [
            ("5", Some("5")),
            (" 5\n", Some("5")),
            ("+5", Some("5")),
            ("-0", Some("0")),
            ("007", Some("7")),
            ("1_000", Some("1000")),
            ("٣_٣", Some("33")),
            ("\u{2003}5", Some("5")),
            ("", None),
            ("1__0", None),
            ("_1", None),
            ("1_", None),
            ("\u{1c}5", None),
            ("- 5", None),
            ("5.0", None),
            ("0x10", None),
        ] {
            assert_eq!(parse_int(s).as_deref(), want, "{s:?}");
        }
        assert_eq!(mul_small("999999999999999999999", 3600), "3599999999999999999996400");
        assert_eq!(mul_small("0", 60), "0");
    }

    #[test]
    fn urls() {
        assert_eq!(quote_plus("가 b/c?d=e&f~_.-"), "%EA%B0%80+b%2Fc%3Fd%3De%26f~_.-");
        assert_eq!(urlencode(&[("a", "1 2"), ("q", "&")]), "a=1+2&q=%26");
    }

    #[test]
    fn hidden_escapes() {
        assert_eq!(plain("\u{1b}[31m빨\n강\u{7}\u{202e}"), "\\x1b[31m빨\\n강\\x07\\u202e");
        assert_eq!(plain("\u{e0001}\t"), "\\U000e0001\\t");
        let v = Value::str("\u{7f}\u{85}\u{2028}\u{2066}\u{200b}\u{e0001}\u{1b}");
        assert_eq!(as_json(&v), "\"\\u007f\\u0085\\u2028\\u2066\\u200b\\udb40\\udc01\\u001b\"");
    }
}
