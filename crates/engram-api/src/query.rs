//! 검색어 안 거르기 문법. `/find` 와 `/items?kind=all&q=` 가 같이 쓴다.
//!
//! `tag:이름` `area:이름` `kind:task|note|event` `before:YYYY-MM-DD` `after:YYYY-MM-DD` `-낱말` 을 검색어에서 떼어
//! 거르기로 바꾸고, 나머지 글은 그대로 찾을 글이다. 따옴표로 묶은 구절은 손대지 않는다(`"tag:글자 그대로"`).
//! 값에 빈칸이 있으면 값을 따옴표로 묶는다(`tag:"두 낱말"`, `-"두 낱말"`). 모르는 이름(`http:`, `시간:`)은 찾을 글이다.
//! 판정은 DB 의 `search.passes` 하나가 한다.

use engram_core::json::Value;

use crate::args::iso_date;
use crate::fail::{D, R, bad};

#[derive(Debug, Default, PartialEq)]
pub struct Asked {
    /// 거르기를 떼고 남은 찾을 글. 비어 있을 수 있다(거르기만 쓴 검색).
    pub text: String,
    /// `area:` 의 값. 영역 풀기(`core.area_pick`)는 부르는 쪽이 한다.
    pub area: Option<String>,
    /// `search.passes` 에 줄 칸들(kinds, tags, before, after, not). 없으면 `None`.
    pub filter: Option<D>,
}

pub fn parse(q: &str) -> R<Asked> {
    let (mut words, mut word, mut quoted) = (Vec::new(), String::new(), false);
    for ch in q.chars() {
        if ch.is_whitespace() && !quoted {
            words.extend((!word.is_empty()).then(|| std::mem::take(&mut word)));
            continue;
        }
        quoted ^= ch == '"';
        word.push(ch);
    }
    words.extend((!word.is_empty()).then_some(word));

    let bare = |v: &str| v.replace('"', "").trim().to_owned();
    let (mut text, mut area) = (Vec::new(), None);
    let (mut kinds, mut tags, mut not, mut days) = (Vec::new(), Vec::new(), Vec::new(), D::new());
    for w in words {
        if let Some(v) = w.strip_prefix('-').filter(|v| !v.starts_with('-')).map(bare).filter(|v| !v.is_empty()) {
            not.push(Value::Str(v));
            continue;
        }
        let Some((key, v)) = w.split_once(':').map(|(k, v)| (k, bare(v))).filter(|(_, v)| !v.is_empty()) else {
            text.push(w);
            continue;
        };
        match key {
            "tag" => tags.push(Value::Str(v)),
            "area" => area = Some(v),
            "kind" => kinds.push(Value::str(match v.as_str() {
                "task" | "할일" => "task",
                "note" | "노트" => "note",
                "event" | "일정" => "event",
                _ => return Err(bad("kind: 는 task, note, event")),
            })),
            "before" | "after" => {
                // 없는 날(2월 30일)은 DB 가 date 로 못 바꾸니 여기서 막는다
                if iso_date(&v).is_none() {
                    return Err(bad(format!("{key}: 는 YYYY-MM-DD")));
                }
                days.insert(key.to_owned(), Value::Str(v));
            }
            _ => text.push(w),
        }
    }
    let mut filter = days;
    for (k, l) in [("kinds", kinds), ("tags", tags), ("not", not)] {
        if !l.is_empty() {
            filter.insert(k.to_owned(), Value::List(l));
        }
    }
    Ok(Asked { text: text.join(" "), area, filter: (!filter.is_empty()).then_some(filter) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engram_core::json::dumps;

    fn got(q: &str) -> (String, Option<String>, String) {
        let a = parse(q).unwrap();
        (a.text, a.area, a.filter.map_or(String::new(), |f| dumps(&Value::Dict(f), false, false)))
    }

    #[test]
    fn plain_text_is_untouched() {
        for q in ["회의 장소", "회의 - 장소", "2026-12-19 회의", "시간:3시 http://a.b/c", "tag: 뒤가 빈 것", "--flag", "마셨다?"]
        {
            assert_eq!(got(q), (q.to_owned(), None, String::new()), "{q}");
        }
    }

    #[test]
    fn filters_leave_the_text() {
        let (text, area, f) = got("회의 tag:업무 kind:note kind:할일 area:집 after:2026-12-01 before:2027-01-01 -주간 장소");
        assert_eq!((text.as_str(), area.as_deref()), ("회의 장소", Some("집")));
        assert_eq!(f, r#"{"after": "2026-12-01", "before": "2027-01-01", "kinds": ["note", "task"], "tags": ["업무"], "not": ["주간"]}"#);
        assert_eq!(got("tag:업무"), (String::new(), None, r#"{"tags": ["업무"]}"#.to_owned()));
    }

    #[test]
    fn quotes_keep_phrases_and_spaces() {
        assert_eq!(got(r#""tag:글자 -그대로" 회의"#), (r#""tag:글자 -그대로" 회의"#.to_owned(), None, String::new()));
        assert_eq!(
            got(r#"tag:"두 낱말" -"빼는 말" 글"#),
            ("글".to_owned(), None, r#"{"tags": ["두 낱말"], "not": ["빼는 말"]}"#.to_owned())
        );
    }

    #[test]
    fn bad_values_are_rejected() {
        for q in ["kind:project", "before:어제", "after:2026-02-30", "before:2026-13-01"] {
            assert!(parse(q).is_err(), "{q}");
        }
        assert!(parse("after:2028-02-29").is_ok());
    }
}
