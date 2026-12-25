//! 입력 칸 한 줄 풀이. 화면의 미리 보기(`/say`)와 적기(`POST /items`)가 같은 풀이를 쓴다(브라우저에 따로 풀이를 두지 않는다).
//!
//! - 앞 낱말 `일정`, `기억`, `식단` 이 종류를 정한다. 없으면 할 일이다. 이 판에서 적는 것은 할 일뿐이고 나머지는 다음 판이다.
//! - 떨어진 낱말 `오늘`, `내일`, `모레` 가 날짜다(처음 하나). 날짜 낱말은 제목에서 뺀다.
//! - `오전 9시`, `오후 3시 30분` 은 시각이다. 날짜가 없으면 오늘이다. 할 일에는 시각 칸이 없어서 시각 낱말은 제목에 남긴다.
//! - `#낱말` 은 태그다. 태그는 제목에서 뺀다.
//! - `?` 로 시작하면 찾기, `@` 로 시작하면 맡기기다(둘 다 다음 판).

use engram_core::json::{Value, dumps_indent};
use jiff::ToSpan;
use jiff::civil::Date;

/// 제목 글자 수 한도. 넘으면 적지 않는다(긴 글은 노트로).
pub const TITLE_MAX: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Task,
    Event,
    Memory,
    Meal,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Kind::Task => "task",
            Kind::Event => "event",
            Kind::Memory => "memory",
            Kind::Meal => "meal",
        }
    }

    /// 이 판에서 적을 수 있는가.
    pub fn ready(self) -> bool {
        matches!(self, Kind::Task)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Empty,
    Find(String),
    Delegate(String),
    Write(Parsed),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub kind: Kind,
    pub title: String,
    /// 오늘에서 며칠 뒤(0, 1, 2).
    pub day: Option<i8>,
    /// (시, 분)
    pub at: Option<(i8, i8)>,
    pub tags: Vec<String>,
}

impl Parsed {
    pub fn date(&self, today: Date) -> Option<Date> {
        today.checked_add(i64::from(self.day?).days()).ok()
    }
}

fn kind_word(w: &str) -> Option<Kind> {
    Some(match w {
        "일정" => Kind::Event,
        "기억" => Kind::Memory,
        "식단" => Kind::Meal,
        _ => return None,
    })
}

fn day_word(w: &str) -> Option<i8> {
    Some(match w {
        "오늘" => 0,
        "내일" => 1,
        "모레" => 2,
        _ => return None,
    })
}

/// `3시`, `12시` -> 시(1..=12).
fn hour_word(w: &str) -> Option<i8> {
    let n: i8 = w.strip_suffix('시')?.parse().ok()?;
    (1..=12).contains(&n).then_some(n)
}

/// `30분` -> 분(0..=59).
fn minute_word(w: &str) -> Option<i8> {
    let n: i8 = w.strip_suffix('분')?.parse().ok()?;
    (0..=59).contains(&n).then_some(n)
}

pub fn parse(raw: &str) -> Line {
    let text = raw.trim();
    if text.is_empty() {
        return Line::Empty;
    }
    if let Some(q) = text.strip_prefix('?') {
        return Line::Find(q.trim().to_owned());
    }
    if let Some(d) = text.strip_prefix('@') {
        return Line::Delegate(d.trim().to_owned());
    }
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let mut kind = Kind::Task;
    if words.len() > 1
        && let Some(k) = kind_word(words[0])
    {
        kind = k;
        words.remove(0);
    }
    let mut out: Vec<&str> = Vec::new();
    let (mut day, mut at, mut tags) = (None, None, Vec::<String>::new());
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        if day.is_none()
            && let Some(d) = day_word(w)
        {
            day = Some(d);
            i += 1;
            continue;
        }
        // 오전 3시, 오후 3시 30분. 붙여 쓴 「오후3시」 도 받는다
        let (ap, rest) = match (w.strip_prefix("오전"), w.strip_prefix("오후")) {
            (Some(r), _) => (Some(0), r),
            (_, Some(r)) => (Some(12), r),
            _ => (None, ""),
        };
        if at.is_none()
            && let Some(plus) = ap
        {
            let (hour_at, used) = if rest.is_empty() { (words.get(i + 1).copied(), 2) } else { (Some(rest), 1) };
            if let Some(h) = hour_at.and_then(hour_word) {
                let mut used = used;
                let m = words.get(i + used).copied().and_then(minute_word);
                if m.is_some() {
                    used += 1;
                }
                at = Some((h % 12 + plus, m.unwrap_or(0)));
                // 할 일에는 시각 칸이 없어 낱말을 제목에 남긴다. 일정은 시각 칸으로 옮긴다(다음 판)
                if kind == Kind::Task {
                    out.extend(&words[i..i + used]);
                }
                i += used;
                continue;
            }
        }
        if let Some(t) = w.strip_prefix('#').filter(|t| !t.is_empty() && !t.contains('#')) {
            if !tags.iter().any(|x| x == t) {
                tags.push(t.to_owned());
            }
            i += 1;
            continue;
        }
        out.push(w);
        i += 1;
    }
    if at.is_some() && day.is_none() {
        day = Some(0);
    }
    Line::Write(Parsed { kind, title: out.join(" "), day, at, tags })
}

/// `/say.json`. 봇이 적기 전에 풀이를 볼 수 있게 한다.
pub fn to_json(line: &Line) -> String {
    let v = match line {
        Line::Empty => Value::dict([("line", Value::str("empty"))]),
        Line::Find(q) => Value::dict([("line", Value::str("find")), ("query", Value::str(q)), ("ready", Value::Bool(false))]),
        Line::Delegate(d) => Value::dict([("line", Value::str("delegate")), ("text", Value::str(d)), ("ready", Value::Bool(false))]),
        Line::Write(p) => Value::dict([
            ("line", Value::str("write")),
            ("kind", Value::str(p.kind.code())),
            ("ready", Value::Bool(p.kind.ready())),
            ("title", Value::str(&p.title)),
            ("day_offset", p.day.map_or(Value::Null, |d| Value::int(i128::from(d)))),
            ("at", p.at.map_or(Value::Null, |(h, m)| Value::str(format!("{h:02}:{m:02}")))),
            ("tags", Value::List(p.tags.iter().map(Value::str).collect())),
        ]),
    };
    let mut out = dumps_indent(&v);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Parsed {
        match parse(s) {
            Line::Write(p) => p,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn task_with_day_time_and_tags() {
        let p = w("내일 우체국 가기 #집");
        assert_eq!(
            (p.kind, p.title.as_str(), p.day, p.at, p.tags.as_slice()),
            (Kind::Task, "우체국 가기", Some(1), None, ["집".to_owned()].as_slice())
        );
        let p = w("오후 3시 30분 치과");
        assert_eq!((p.title.as_str(), p.day, p.at), ("오후 3시 30분 치과", Some(0), Some((15, 30))));
        let p = w("모레 오전12시 회의 준비");
        assert_eq!((p.title.as_str(), p.day, p.at), ("오전12시 회의 준비", Some(2), Some((0, 0))));
        // 날짜 낱말은 처음 하나만, 붙어 있으면 낱말이 아니다
        let p = w("오늘의 할 일 오늘 내일");
        assert_eq!((p.title.as_str(), p.day), ("오늘의 할 일 내일", Some(0)));
        // 시가 아니면 시각이 아니다
        assert_eq!(w("오후 산책").at, None);
        assert_eq!(w("오후 13시 산책").at, None);
    }

    #[test]
    fn kinds_find_and_delegate() {
        assert_eq!(w("일정 내일 오후 2시 회의").kind, Kind::Event);
        assert_eq!(w("일정 내일 오후 2시 회의").title, "회의");
        assert_eq!(w("기억 회의는 화요일").kind, Kind::Memory);
        assert_eq!(w("식단 점심 비빔밥").kind, Kind::Meal);
        // 한 낱말뿐이면 종류 낱말이 아니라 제목이다
        assert_eq!(w("기억").kind, Kind::Task);
        assert_eq!(parse("  ?여행 "), Line::Find("여행".into()));
        assert_eq!(parse("@정리 봇 태그 정리"), Line::Delegate("정리 봇 태그 정리".into()));
        assert_eq!(parse("   "), Line::Empty);
        assert_eq!(w("#집 #집 #").tags, ["집".to_owned()]);
        assert_eq!(w("#집 #집 #").title, "#");
    }
}
