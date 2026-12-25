//! 반복 일정(055)의 규칙을 한 줄 글로 읽는다. 「매주 월·수 · 12/31까지」, 「격주 화」, 「매달 · 10번」.
//! 내보내는 글은 `cli::repeat_text` 가 만들고, 그 글은 여기서 그대로 다시 읽힌다. 뺀 날(skip)은 글에 없고 `with_skip` 이 옮긴다.

use engram_base::date::Date;
use engram_core::json::Value;
use indexmap::IndexMap;

const WEEK: [char; 7] = ['월', '화', '수', '목', '금', '토', '일'];
/// 반복 칸에 쓸 수 있는 글자 수.
pub const TEXT_MAX: usize = 60;
const SKIP_MAX: usize = 400;

/// 읽은 규칙. `days` 는 1 = 월 … 7 = 일.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub every: &'static str,
    pub interval: u32,
    pub days: Vec<u32>,
    pub until: Option<Date>,
    pub count: Option<u32>,
}

/// 숫자로만 된 글. 아스키 숫자만 받는다.
fn number(s: &str, max: u32) -> Option<u32> {
    (!s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse::<u32>().ok())?
        .filter(|n| (1..=max).contains(n))
}

fn every_of(w: &str) -> Option<(&'static str, u32)> {
    Some(match w {
        "매일" => ("day", 1),
        "매주" => ("week", 1),
        "매달" | "매월" => ("month", 1),
        "매년" | "매해" => ("year", 1),
        "격일" => ("day", 2),
        "격주" => ("week", 2),
        "격월" => ("month", 2),
        _ => {
            let head = w.strip_suffix("마다")?;
            let (n, unit) = [("개월", "month"), ("일", "day"), ("주", "week"), ("달", "month"), ("년", "year")]
                .iter()
                .find_map(|(word, unit)| Some((head.strip_suffix(word)?, *unit)))?;
            (unit, number(n, 99)?)
        }
    })
}

fn days_of(w: &str) -> Option<Vec<u32>> {
    match w {
        "평일" => return Some(vec![1, 2, 3, 4, 5]),
        "주말" => return Some(vec![6, 7]),
        _ => {}
    }
    let w = w.strip_suffix("요일").unwrap_or(w);
    if w.is_empty() {
        return None;
    }
    w.chars().map(|c| WEEK.iter().position(|d| *d == c).map(|i| i as u32 + 1)).collect()
}

/// `YYYY-MM-DD` 나 `M/D`. 해가 없으면 시작 날짜의 해이고, 그 날이 시작보다 앞서면 다음 해다.
fn until_of(w: &str, start: Date) -> Option<Date> {
    if let Some(d) = Date::parse(w).filter(|_| w.len() == 10) {
        return Some(d);
    }
    let (m, d) = w.split_once('/')?;
    let (m, d) = (number(m, 12)?, number(d, 31)?);
    let this = Date::new(start.y, m, d);
    match this {
        Some(x) if x >= start => Some(x),
        _ => Date::new(start.y + 1, m, d).or(this),
    }
}

/// 글을 규칙으로. 빈 글·「없음」·「안 함」은 `Ok(None)`(반복 없음), 못 읽으면 `Err`.
/// 끝 날짜는 시작 날짜와 같거나 뒤여야 한다(앞서면 회차가 하나도 없다).
#[allow(clippy::result_unit_err)] // 못 읽은 까닭은 하나뿐이고, 부르는 쪽(화면의 고치기 검사)이 자기 거절로 바꾼다
pub fn parse(text: &str, start: Date) -> Result<Option<Rule>, ()> {
    let flat: String = text.chars().map(|c| if matches!(c, '|' | '\u{b7}' | ',' | '\u{ff0c}' | '\u{3001}') { ' ' } else { c }).collect();
    let words: Vec<&str> = flat.split_whitespace().collect();
    if words.is_empty() || matches!(words[..], ["없음"] | ["안", "함"] | ["안함"]) {
        return Ok(None);
    }
    let (mut every, mut days, mut until, mut count) = (None, Vec::new(), None, None);
    for w in words {
        if let Some(e) = every_of(w) {
            if every.replace(e).is_some() {
                return Err(());
            }
        } else if let Some(d) = w.strip_suffix("까지") {
            if until.replace(until_of(d, start).ok_or(())?).is_some() {
                return Err(());
            }
        } else if let Some(n) = w.strip_suffix('번').or_else(|| w.strip_suffix('회')) {
            if count.replace(number(n, 999).ok_or(())?).is_some() {
                return Err(());
            }
        } else if let Some(d) = days_of(w) {
            days.extend(d);
        } else {
            return Err(());
        }
    }
    days.sort_unstable();
    days.dedup();
    // 요일만 쓰면 매주다. 요일은 매주·N주마다에만 붙는다
    let (every, interval) = every.or((!days.is_empty()).then_some(("week", 1))).ok_or(())?;
    if (every != "week" && !days.is_empty()) || (until.is_some() && count.is_some()) || until.is_some_and(|u| u < start) {
        return Err(());
    }
    Ok(Some(Rule { every, interval, days, until, count }))
}

impl Rule {
    /// API 에 보내는 모양. 1 인 간격과 빈 요일은 적지 않는다(core.as_repeat 이 돌려주는 모양과 같다).
    pub fn value(&self) -> Value {
        let mut out: IndexMap<String, Value> = IndexMap::new();
        out.insert("every".to_owned(), Value::str(self.every));
        if self.interval > 1 {
            out.insert("interval".to_owned(), Value::int(self.interval.into()));
        }
        if !self.days.is_empty() {
            out.insert("days".to_owned(), Value::List(self.days.iter().map(|d| Value::int((*d).into())).collect()));
        }
        if let Some(u) = self.until {
            out.insert("until".to_owned(), Value::Str(u.iso()));
        }
        if let Some(n) = self.count {
            out.insert("count".to_owned(), Value::int(n.into()));
        }
        Value::Dict(out)
    }
}

/// 규칙의 뺀 날. 규칙이 없거나 칸이 없으면 빈 목록이다.
pub fn skipped(rule: &Value) -> Vec<String> {
    let Value::Dict(m) = rule else { return Vec::new() };
    let Some(Value::List(days)) = m.get("skip") else { return Vec::new() };
    days.iter().filter_map(|d| if let Value::Str(s) = d { Some(s.clone()) } else { None }).collect()
}

/// 규칙에 뺀 날을 갈아 끼운다. 정렬하고 겹친 날은 하나로 한다. 너무 많으면 None.
pub fn with_skip(rule: &Value, mut days: Vec<String>) -> Option<Value> {
    let Value::Dict(m) = rule else { return None };
    days.sort();
    days.dedup();
    if days.len() > SKIP_MAX {
        return None;
    }
    let mut out = m.clone();
    out.shift_remove("skip");
    if !days.is_empty() {
        out.insert("skip".to_owned(), Value::List(days.into_iter().map(Value::Str).collect()));
    }
    Some(Value::Dict(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn read(text: &str) -> Result<Option<String>, ()> {
        let rule = parse(text, day("2026-12-01"))?;
        Ok(rule.map(|r| engram_cli::render::repeat_text(&r.value()).unwrap()))
    }

    #[test]
    fn reads_common_phrases_and_writes_them_back_the_same() {
        for (text, want) in [
            ("매일", "매일"),
            ("매주", "매주"),
            ("매주 월\u{b7}수", "매주 월수"),
            ("매주 수, 월", "매주 월수"),
            ("매주 월수금", "매주 월수금"),
            ("매주 화요일", "매주 화"),
            ("평일", "매주 월화수목금"),
            ("격주 화", "2주마다 화"),
            ("2주마다 화", "2주마다 화"),
            ("매월", "매달"),
            ("3개월마다", "3달마다"),
            ("매해", "매년"),
            ("매달 | 10번", "매달 | 10번"),
            ("매일 5회", "매일 | 5번"),
            ("매주 월 | 2027-03-01까지", "매주 월 | 2027-03-01까지"),
            ("매주 12/31까지", "매주 | 2026-12-31까지"),
            ("매주 1/15까지", "매주 | 2027-01-15까지"),
        ] {
            assert_eq!(read(text), Ok(Some(want.to_owned())), "{text}");
            assert_eq!(read(want), Ok(Some(want.to_owned())), "다시 읽기 {want}");
        }
    }

    #[test]
    fn empty_means_no_repeat_and_unknown_words_are_refused() {
        assert_eq!(read(""), Ok(None));
        assert_eq!(read(" 없음 "), Ok(None));
        assert_eq!(read("안 함"), Ok(None));
        for bad in [
            "가끔",
            "매주 매달",
            "매달 월",
            "매주 10번 2027-01-01까지",
            "0주마다",
            "100일마다",
            "매일 0번",
            "매일 1000번",
            "매주 2026-11-30까지",
            "매주 2026-02-30까지",
            "매주 13/1까지",
            "매주 요일",
            "１주마다",
        ] {
            assert_eq!(read(bad), Err(()), "{bad}");
        }
    }

    #[test]
    fn skip_days_are_kept_sorted_and_unique() {
        let rule = parse("매주", day("2026-12-01")).unwrap().unwrap().value();
        assert!(skipped(&rule).is_empty());
        let one = with_skip(&rule, vec!["2026-12-15".to_owned(), "2026-12-08".to_owned(), "2026-12-15".to_owned()]).unwrap();
        assert_eq!(skipped(&one), ["2026-12-08", "2026-12-15"]);
        let none = with_skip(&one, Vec::new()).unwrap();
        assert_eq!(none, rule, "뺀 날이 없으면 칸도 없다");
        assert!(with_skip(&rule, (0..401).map(|n| day("2026-12-01").plus(n).iso()).collect()).is_none());
    }
}
