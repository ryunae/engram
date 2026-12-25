//! 입력 칸 한 줄 풀이. 화면의 미리 보기(`/say`)와 적기(`POST /items`)가 같은 풀이를 쓴다(브라우저에 따로 풀이를 두지 않는다).
//!
//! - 앞 낱말 `일정`, `기억`, `식단` 이 종류를 정한다. 없으면 할 일이다(뒤에 낱말이 더 있어야 종류 낱말이다).
//! - 할 일과 일정: 떨어진 낱말 `오늘`, `내일`, `모레` 가 날짜다(처음 하나, 제목에서 뺀다). `오전 9시`, `오후 3시 30분` 은 시각이다.
//!   날짜가 없으면 오늘이다. 할 일에는 시각 칸이 없어 시각 낱말을 제목에 남기고, 일정은 시각 칸으로 옮긴다. `#낱말` 은 태그다.
//!   일정은 날짜가 없어도 오늘이다(일정에는 날짜가 꼭 있다).
//! - 기억: 다음 낱말이 `선호`, `결정`, `사실`, `절차` 면 그 종류, 아니면 사실이다. 나머지는 그대로 글이다(날짜, 태그를 풀지 않는다).
//! - 식단: `어제`, `오늘`, `내일` 과 끼니 `아침`, `점심`, `저녁`, `간식` 을 뺀 나머지가 먹은 것이다. 끼니가 없으면 적지 않는다.
//! - `@이름 할 일` 은 그 봇에게 맡기는 할 일이다(나머지는 할 일과 같이 푼다).
//! - `?` 로 시작하면 찾기다.

use engram_core::json::{Value, dumps_indent};
use jiff::ToSpan;
use jiff::civil::Date;

/// 제목 글자 수 한도. 넘으면 적지 않는다(긴 글은 노트로).
pub const TITLE_MAX: usize = 300;
/// 기억 종류(API `POST /remember` 의 kind). 처음 것이 아니라 `사실` 이 기본이다.
pub const MEMORY_SORTS: [&str; 4] = ["선호", "결정", "사실", "절차"];
pub const MEMORY_DEFAULT: &str = "사실";
/// 식단 끼니. 식단 틀의 칸 이름과 같아야 한다(다르면 API 가 invalid_props 로 거절한다).
pub const MEAL_SLOTS: [&str; 4] = ["아침", "점심", "저녁", "간식"];
/// 식단 한 칸의 글자 수 한도(API `POST /daily` 와 같다).
pub const MEAL_MAX: usize = 200;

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Empty,
    Find(String),
    Write(Parsed),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub kind: Kind,
    pub title: String,
    /// 오늘에서 며칠 뒤(-1 은 식단의 어제만).
    pub day: Option<i8>,
    /// (시, 분)
    pub at: Option<(i8, i8)>,
    pub tags: Vec<String>,
    /// 기억 종류 또는 식단 끼니.
    pub sub: Option<&'static str>,
    /// 맡길 봇 이름표(`@이름`).
    pub to: Option<String>,
}

impl Parsed {
    pub fn date(&self, today: Date) -> Option<Date> {
        today.checked_add(i64::from(self.day?).days()).ok()
    }

    /// 적을 수 있는가. 아니면 까닭 코드(words::reason).
    pub fn problem(&self) -> Option<&'static str> {
        if self.title.is_empty() {
            return Some("empty_text");
        }
        if self.kind == Kind::Meal && self.sub.is_none() {
            return Some("meal_needs_slot");
        }
        let max = if self.kind == Kind::Meal { MEAL_MAX } else { TITLE_MAX };
        (self.title.chars().count() > max).then_some("too_long")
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

fn day_word(w: &str, kind: Kind) -> Option<i8> {
    Some(match w {
        "어제" if kind == Kind::Meal => -1,
        "오늘" => 0,
        "내일" => 1,
        "모레" if kind != Kind::Meal => 2,
        _ => return None,
    })
}

/// 고치는 양식의 날짜 칸. 비면 날짜 없음, `오늘`·`내일`·`모레`·`어제`, 또는 `2026-12-28`. 못 읽으면 Err.
pub fn day_field(text: &str, today: Date) -> Result<Option<Date>, &'static str> {
    let t = text.trim();
    let shift: i64 = match t {
        "" => return Ok(None),
        "어제" => -1,
        "오늘" => 0,
        "내일" => 1,
        "모레" => 2,
        _ => return t.parse::<Date>().map(Some).map_err(|_| "bad_day"),
    };
    today.checked_add(shift.days()).map(Some).map_err(|_| "bad_day")
}

/// 고치는 양식의 시각 칸. 비면 시각 없음, 아니면 `14:30`(`9:05` 도). 못 읽으면 Err.
pub fn time_field(text: &str) -> Result<Option<(u8, u8)>, &'static str> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let (h, m) = t.split_once(':').ok_or("bad_time")?;
    let ok = |x: &str, n: usize| (1..=n).contains(&x.len()) && x.bytes().all(|b| b.is_ascii_digit());
    if !ok(h, 2) || m.len() != 2 || !ok(m, 2) {
        return Err("bad_time");
    }
    let (h, m): (u8, u8) = (h.parse().map_err(|_| "bad_time")?, m.parse().map_err(|_| "bad_time")?);
    (h < 24 && m < 60).then_some(Some((h, m))).ok_or("bad_time")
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

/// 맡길 이름표로 받는 글자(이름표 규칙: 영문 소문자, 숫자, `-`, `_`). 다른 글자가 있으면 맡기기가 아니라 글이다.
fn bot_name(w: &str) -> Option<&str> {
    let n = w.strip_prefix('@')?;
    (!n.is_empty() && n.len() <= 64 && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_'))
        .then_some(n)
}

pub fn parse(raw: &str) -> Line {
    let text = raw.trim();
    if text.is_empty() {
        return Line::Empty;
    }
    if let Some(q) = text.strip_prefix('?') {
        return Line::Find(q.trim().to_owned());
    }
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let mut to = None;
    if let Some(n) = bot_name(words[0]) {
        to = Some(n.to_owned());
        words.remove(0);
    }
    let mut kind = Kind::Task;
    if to.is_none()
        && words.len() > 1
        && let Some(k) = kind_word(words[0])
    {
        kind = k;
        words.remove(0);
    }
    let mut sub = None;
    if kind == Kind::Memory {
        sub = Some(MEMORY_DEFAULT);
        if words.len() > 1
            && let Some(s) = MEMORY_SORTS.iter().find(|s| **s == words[0])
        {
            sub = Some(*s);
            words.remove(0);
        }
        return Line::Write(Parsed { kind, title: words.join(" "), day: None, at: None, tags: Vec::new(), sub, to });
    }
    let mut out: Vec<&str> = Vec::new();
    let (mut day, mut at, mut tags) = (None, None, Vec::<String>::new());
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        if day.is_none()
            && let Some(d) = day_word(w, kind)
        {
            day = Some(d);
            i += 1;
            continue;
        }
        if kind == Kind::Meal {
            if sub.is_none()
                && let Some(s) = MEAL_SLOTS.iter().find(|s| **s == w)
            {
                sub = Some(*s);
                i += 1;
                continue;
            }
            out.push(w);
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
                // 할 일에는 시각 칸이 없어 낱말을 제목에 남긴다. 일정은 시각 칸으로 옮긴다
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
    if day.is_none() && (at.is_some() || kind == Kind::Event) {
        day = Some(0);
    }
    Line::Write(Parsed { kind, title: out.join(" "), day, at, tags, sub, to })
}

/// `/say.json`. 봇이 적기 전에 풀이를 볼 수 있게 한다.
pub fn to_json(line: &Line) -> String {
    let v = match line {
        Line::Empty => Value::dict([("line", Value::str("empty"))]),
        Line::Find(q) => Value::dict([("line", Value::str("find")), ("query", Value::str(q)), ("ready", Value::Bool(!q.is_empty()))]),
        Line::Write(p) => Value::dict([
            ("line", Value::str("write")),
            ("kind", Value::str(p.kind.code())),
            ("ready", Value::Bool(p.problem().is_none())),
            ("problem", p.problem().map_or(Value::Null, Value::str)),
            ("title", Value::str(&p.title)),
            ("day_offset", p.day.map_or(Value::Null, |d| Value::int(i128::from(d)))),
            ("at", p.at.map_or(Value::Null, |(h, m)| Value::str(format!("{h:02}:{m:02}")))),
            ("tags", Value::List(p.tags.iter().map(Value::str).collect())),
            ("sub", p.sub.map_or(Value::Null, Value::str)),
            ("to", p.to.as_deref().map_or(Value::Null, Value::str)),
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
    fn edit_fields_read_dates_and_times() {
        let today: Date = "2026-12-28".parse().unwrap();
        assert_eq!(day_field("", today), Ok(None));
        assert_eq!(day_field(" 내일 ", today), Ok(Some("2026-12-29".parse().unwrap())));
        assert_eq!(day_field("어제", today), Ok(Some("2026-12-27".parse().unwrap())));
        assert_eq!(day_field("2027-01-05", today), Ok(Some("2027-01-05".parse().unwrap())));
        assert_eq!(day_field("2027-02-30", today), Err("bad_day"));
        assert_eq!(day_field("다음 주", today), Err("bad_day"));
        assert_eq!(time_field(""), Ok(None));
        assert_eq!(time_field("9:05"), Ok(Some((9, 5))));
        assert_eq!(time_field("14:30"), Ok(Some((14, 30))));
        for bad in ["24:00", "12:60", "1230", "12:3", "a:00", "12:00:00"] {
            assert_eq!(time_field(bad), Err("bad_time"), "{bad}");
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
        let p = w("일정 내일 오후 2시 회의 #팀");
        assert_eq!((p.kind, p.title.as_str(), p.day, p.at), (Kind::Event, "회의", Some(1), Some((14, 0))));
        assert_eq!(p.tags, ["팀".to_owned()]);
        // 일정은 날짜가 없어도 오늘이다
        assert_eq!(w("일정 독서 모임").day, Some(0));
        // 한 낱말뿐이면 종류 낱말이 아니라 제목이다
        assert_eq!(w("기억").kind, Kind::Task);
        assert_eq!(parse("  ?여행 "), Line::Find("여행".into()));
        let p = w("@claude-code 빌드 고치기 내일");
        assert_eq!((p.kind, p.to.as_deref(), p.title.as_str(), p.day), (Kind::Task, Some("claude-code"), "빌드 고치기", Some(1)));
        // 이름표 글자가 아니면 맡기기가 아니라 글이다
        assert_eq!(w("@정리 봇 태그 정리").to, None);
        assert_eq!(parse("   "), Line::Empty);
        assert_eq!(w("#집 #집 #").tags, ["집".to_owned()]);
        assert_eq!(w("#집 #집 #").title, "#");
    }

    #[test]
    fn memory_and_meal() {
        let p = w("기억 회의는 화요일 #팀 내일");
        assert_eq!((p.kind, p.sub, p.title.as_str(), p.day), (Kind::Memory, Some("사실"), "회의는 화요일 #팀 내일", None));
        assert!(p.tags.is_empty());
        let p = w("기억 선호 아침에는 짧게 보고");
        assert_eq!((p.sub, p.title.as_str()), (Some("선호"), "아침에는 짧게 보고"));
        // 종류 낱말만 있으면 글이다
        assert_eq!(w("기억 선호").title, "선호");
        let p = w("식단 점심 비빔밥, 된장국");
        assert_eq!((p.kind, p.sub, p.title.as_str(), p.day), (Kind::Meal, Some("점심"), "비빔밥, 된장국", None));
        assert_eq!(p.problem(), None);
        let p = w("식단 어제 저녁 #야식 라면");
        assert_eq!((p.sub, p.title.as_str(), p.day), (Some("저녁"), "#야식 라면", Some(-1)));
        // 어제는 식단에서만, 모레는 식단에서는 날짜가 아니다
        assert_eq!(w("어제 일 정리").day, None);
        assert_eq!(w("식단 모레 점심 김밥").title, "모레 김밥");
        assert_eq!(w("식단 김밥").problem(), Some("meal_needs_slot"));
        assert_eq!(w("식단 점심").problem(), Some("empty_text"));
    }
}
