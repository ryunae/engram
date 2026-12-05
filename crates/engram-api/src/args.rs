//! 요청 칸 검사. 검사가 어떤 차례로 도는지도 응답이다.

use engram_core::json::{Value, dumps};
use engram_core::pg::lit_str;
use engram_core::py;

use crate::fail::{D, Fail, Q, R, bad};

const TOP: i128 = (1 << 63) - 1;
const INT_TOP: i128 = (1 << 31) - 1;

pub fn need_int(d: &D, k: &str) -> R<i64> {
    let Some(Value::Int(n)) = d.get(k) else { return Err(bad(format!("{k} 가 없음"))) };
    // 십진 글자라 길이로 먼저 거른다. i128 에 들어가는 자리까지는 값으로 잰다
    let v = if n.starts_with('-') || n == "0" { 0 } else { n.parse::<i128>().unwrap_or(i128::MAX) };
    if v < 1 {
        return Err(bad(format!("{k} 가 없음")));
    }
    if v > if k == "expected_version" { INT_TOP } else { TOP } {
        return Err(bad(format!("{k} 가 너무 큼")));
    }
    Ok(v as i64)
}

pub fn opt_int(d: &D, k: &str) -> R<Option<i64>> {
    match d.get(k) {
        None | Some(Value::Null) => Ok(None),
        _ => need_int(d, k).map(Some),
    }
}

pub fn need_str<'a>(d: &'a D, k: &str) -> R<&'a str> {
    match d.get(k) {
        Some(Value::Str(s)) if k == "body" || !s.is_empty() => Ok(s),
        _ => Err(bad(format!("{k} 가 없음"))),
    }
}

pub fn opt_str<'a>(d: &'a D, k: &str) -> R<Option<&'a str>> {
    match d.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Str(s)) => Ok(Some(s)),
        _ => Err(bad(format!("{k} 는 문자열"))),
    }
}

pub fn need_reason(d: &D) -> R<String> {
    let reason = py::strip(need_str(d, "reason")?);
    if reason.is_empty() {
        return Err(bad("reason 가 없음"));
    }
    Ok(reason.to_owned())
}

/// `d.get(k) is True`. 지우기는 JSON true 일 때만 한다.
pub fn is_true(d: &D, k: &str) -> bool {
    matches!(d.get(k), Some(Value::Bool(true)))
}

/// `date.fromisoformat` 이 받는 `YYYY-MM-DD`. 해 0 은 없다.
pub fn iso_date(s: &str) -> Option<(i32, u32, u32)> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let (y, m, d): (i32, u32, u32) = (s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..].parse().ok()?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    (y >= 1 && (1..=last).contains(&d)).then_some((y, m, d))
}

pub fn crash<T>(name: &'static str) -> impl Fn(T) -> Fail {
    move |_| Fail::Crash(name)
}

/// 물음의 첫 값.
pub fn first<'a>(q: &'a Q, k: &str) -> Option<&'a str> {
    q.get(k).and_then(|v| v.first()).map(String::as_str)
}

/// `f"{lit(json.dumps(v))}::jsonb"`.
pub fn jsonb(v: &Value) -> String {
    format!("{}::jsonb", lit_str(&dumps(v, true, false)))
}

pub fn need_id(q: &Q) -> R<i64> {
    let s = first(q, "id").unwrap_or("");
    if s.is_empty() || s.len() > 18 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad("id 는 숫자"));
    }
    s.parse().map_err(crash("ValueError"))
}

pub fn need_name(q: &Q) -> R<&str> {
    let name = first(q, "name").unwrap_or("");
    if py::strip(name).is_empty() {
        return Err(bad("name 이 없음"));
    }
    Ok(name)
}

pub fn need_date<'a>(q: &'a Q, key: &str) -> R<&'a str> {
    let d = first(q, key).unwrap_or("");
    if iso_date(d).is_some() { Ok(d) } else { Err(bad(format!("{key} 는 YYYY-MM-DD"))) }
}

pub fn need_limit(q: &Q, default: i64, top: i64, key: &str) -> R<i64> {
    let n = match first(q, key) {
        None => default,
        Some(s) => {
            let n = py::parse_int(s).ok_or_else(|| bad(format!("{key} 가 숫자가 아님")))?;
            if n.starts_with('-') { 1 } else { n.parse().unwrap_or(top) }
        }
    };
    Ok(n.min(top).max(1))
}

/// 건너뛸 개수. 없으면 0, 음수는 0, `top` 을 넘으면 `top` 으로 맞춘다.
pub fn need_offset(q: &Q, top: i64, key: &str) -> R<i64> {
    let Some(s) = first(q, key) else { return Ok(0) };
    let n = py::parse_int(s).ok_or_else(|| bad(format!("{key} 가 숫자가 아님")))?;
    Ok(if n.starts_with('-') { 0 } else { n.parse().unwrap_or(top).min(top) })
}

/// 쪽 번호는 limit 와 달리 끌어다 맞추지 않는다. 범위 밖은 `limits::page` 가 거절한다.
pub fn need_part(q: &Q) -> R<i128> {
    match first(q, "part") {
        None => Ok(1),
        Some(s) => {
            let n = py::parse_int(s).ok_or_else(|| bad("part 가 숫자가 아님"))?;
            Ok(n.parse().unwrap_or(if n.starts_with('-') { i128::MIN } else { i128::MAX }))
        }
    }
}

pub fn tag_names(d: &D, k: &str) -> R<Vec<String>> {
    let wrong = || bad(format!("{k} 는 태그 이름 목록"));
    let items = match d.get(k) {
        None => return Ok(Vec::new()),
        Some(Value::List(items)) => items,
        Some(_) => return Err(wrong()),
    };
    let mut out = Vec::with_capacity(items.len());
    for t in items {
        let Value::Str(t) = t else { return Err(wrong()) };
        let t = py::strip(t);
        if t.is_empty() || t.chars().count() > 60 {
            return Err(wrong());
        }
        out.push(t.to_owned());
    }
    Ok(out)
}

pub fn text_array(names: &[String]) -> String {
    format!("array[{}]::text[]", names.iter().map(|n| lit_str(n)).collect::<Vec<_>>().join(", "))
}

/// `"names": false` 면 본문의 [[이름]] 을 잇지 않는다. 쿼리 하나가 세션 하나다.
pub fn no_names(d: &D) -> &'static str {
    if matches!(d.get("names"), Some(Value::Bool(false))) { "select set_config('engram.no_names', 'on', false);\n" } else { "" }
}

pub fn wants_index(d: &D) -> R<bool> {
    match d.get("index") {
        None => Ok(true),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(bad("index 는 true 또는 false")),
    }
}

/// 서기 1년 1월 1일로부터 날 수. `date.toordinal` 과 같다.
pub fn ordinal((y, m, d): (i32, u32, u32)) -> i64 {
    let (y, m, d) = (i64::from(y), i64::from(m), i64::from(d));
    let (a, b) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    a * 365 + a / 4 - a / 100 + a / 400 + (b * 306 + 5) / 10 + d - 306
}

/// `date.fromordinal(n).isoformat()`.
pub fn iso_of(n: i64) -> String {
    let n = n + 306 - 1;
    let era = n.div_euclid(146_097);
    let doe = n.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 월요일이 1 이다.
pub fn isoweekday(n: i64) -> i64 {
    (n + 6).rem_euclid(7) + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use engram_core::json::loads;

    fn dict(s: &str) -> D {
        match loads(s).unwrap() {
            Value::Dict(d) => d,
            _ => unreachable!(),
        }
    }

    #[test]
    fn ints_reject_bools_zero_and_overflow() {
        let top = (1i128 << 63) - 1;
        assert_eq!(need_int(&dict(r#"{"id": 5}"#), "id").unwrap(), 5);
        assert_eq!(need_int(&dict(&format!(r#"{{"id": {top}}}"#)), "id").unwrap(), top as i64);
        for (body, detail) in [
            (r#"{"id": true}"#, "id 가 없음"),
            (r#"{"id": 0}"#, "id 가 없음"),
            (r#"{"id": -3}"#, "id 가 없음"),
            (r#"{"id": 1.0}"#, "id 가 없음"),
            (r#"{"id": "1"}"#, "id 가 없음"),
            (r#"{}"#, "id 가 없음"),
        ] {
            assert!(matches!(need_int(&dict(body), "id"), Err(Fail::Bad(s)) if s == detail), "{body}");
        }
        assert!(matches!(need_int(&dict(&format!(r#"{{"id": {}}}"#, top + 1)), "id"), Err(Fail::Bad(s)) if s == "id 가 너무 큼"));
        assert!(matches!(need_int(&dict(&format!(r#"{{"id": 1{}}}"#, "0".repeat(60))), "id"), Err(Fail::Bad(s)) if s == "id 가 너무 큼"));
        assert!(
            matches!(need_int(&dict(r#"{"expected_version": 2147483648}"#), "expected_version"), Err(Fail::Bad(s)) if s == "expected_version 가 너무 큼")
        );
    }

    #[test]
    fn calendar_like_python() {
        // date(2026, 11, 7).toordinal() 은 739927, 토요일이다
        assert_eq!(ordinal((2026, 11, 7)), 739927);
        assert_eq!(ordinal((1, 1, 1)), 1);
        assert_eq!(ordinal((2024, 3, 1)) - ordinal((2024, 2, 29)), 1);
        assert_eq!(iso_of(739927), "2026-11-07");
        assert_eq!(iso_of(1), "0001-01-01");
        assert_eq!(iso_of(ordinal((2024, 2, 29))), "2024-02-29");
        assert_eq!(isoweekday(739927), 6);
        assert_eq!(isoweekday(ordinal((2026, 11, 9))), 1);
    }

    #[test]
    fn limits_and_parts() {
        let q = crate::http::parse_qs("limit=999999999999999999999&a=-5&b=%EF%BC%93&c=x&part=-1&p2=0");
        assert_eq!(need_limit(&q, 50, 500, "limit").unwrap(), 500);
        assert_eq!(need_limit(&q, 50, 500, "a").unwrap(), 1);
        assert_eq!(need_limit(&q, 50, 500, "b").unwrap(), 3);
        assert_eq!(need_limit(&q, 50, 500, "nope").unwrap(), 50);
        assert!(matches!(need_limit(&q, 50, 500, "c"), Err(Fail::Bad(s)) if s == "c 가 숫자가 아님"));
        assert_eq!(need_offset(&q, 1000, "limit").unwrap(), 1000);
        assert_eq!(need_offset(&q, 1000, "a").unwrap(), 0);
        assert_eq!(need_offset(&q, 1000, "nope").unwrap(), 0);
        assert!(matches!(need_offset(&q, 1000, "c"), Err(Fail::Bad(s)) if s == "c 가 숫자가 아님"));
        assert_eq!(need_part(&q).unwrap(), -1);
    }

    #[test]
    fn strings_and_dates() {
        assert_eq!(need_str(&dict(r#"{"body": ""}"#), "body").unwrap(), "");
        assert!(need_str(&dict(r#"{"text": ""}"#), "text").is_err());
        assert_eq!(need_reason(&dict(r#"{"reason": "  왜 "}"#)).unwrap(), "왜");
        assert!(need_reason(&dict(r#"{"reason": " 　"}"#)).is_err());
        assert_eq!(iso_date("2024-02-29"), Some((2024, 2, 29)));
        for s in ["2026-02-29", "0000-01-01", "2026-13-01", "2026-00-10", "2026-1-01", "٢٠٢٦-١١-٠٧", "2026-11-07 "] {
            assert_eq!(iso_date(s), None, "{s}");
        }
    }
}
