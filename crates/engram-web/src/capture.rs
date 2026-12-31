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

/// 제목 글자 수 한도. 넘으면 적지 않는다(긴 글은 노트로). 옛 화면(`edits::check::TITLE_MAX`)과 같은 200자다.
pub const TITLE_MAX: usize = 200;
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
    /// 일정의 끝 시각(시, 분). `15:00~16:30` 처럼 쓴 줄만.
    pub end: Option<(i8, i8)>,
    /// 일정 줄의 시각을 못 읽었으면 그 까닭(`bad_time`, `bad_range`).
    pub bad: Option<&'static str>,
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
        if self.bad.is_some() {
            return self.bad;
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

/// `오전 3시`, `오후 3시 30분`, 붙여 쓴 `오후3시` 를 `i` 자리에서 읽는다. (시, 분)과 쓴 낱말 수.
fn clock_words(words: &[&str], i: usize) -> Option<((i8, i8), usize)> {
    let w = words.get(i)?;
    let (plus, rest) = match (w.strip_prefix("오전"), w.strip_prefix("오후")) {
        (Some(r), _) => (0, r),
        (_, Some(r)) => (12, r),
        _ => return None,
    };
    let (hour_at, mut used) = if rest.is_empty() { (words.get(i + 1).copied(), 2) } else { (Some(rest), 1) };
    let h = hour_at.and_then(hour_word)?;
    let m = words.get(i + used).copied().and_then(minute_word);
    if m.is_some() {
        used += 1;
    }
    Some(((h % 12 + plus, m.unwrap_or(0)), used))
}

/// 일정 줄의 오전·오후 없는 `9시`, `21시 30분`, `9시 반`(0시부터 23시). 옛 화면 일정 칸과 같다. (시, 분)과 쓴 낱말 수.
fn bare_hour(words: &[&str], i: usize) -> Option<((i8, i8), usize)> {
    let n: i8 = words.get(i)?.strip_suffix('시')?.parse().ok()?;
    if !(0..=23).contains(&n) {
        return None;
    }
    match words.get(i + 1).copied() {
        Some("반") => Some(((n, 30), 2)),
        Some(w) => Some(minute_word(w).map_or(((n, 0), 1), |m| ((n, m), 2))),
        None => Some(((n, 0), 1)),
    }
}

/// `#낱말` 태그.
fn tag_word(w: &str) -> Option<&str> {
    w.strip_prefix('#').filter(|t| !t.is_empty() && !t.contains('#'))
}

/// 시각처럼 보이는 낱말(숫자로 시작하고 `:` 가 있다). 이런 낱말을 못 읽으면 제목으로 넘기지 않고 거절한다.
fn clock_like(w: &str) -> bool {
    w.as_bytes().first().is_some_and(u8::is_ascii_digit) && w.contains(':')
}

/// (시작, 끝, 쓴 낱말 수).
type Span = ((i8, i8), Option<(i8, i8)>, usize);

/// `i` 자리의 `15:00`, `15:00~16:30`(`-`, 띄어 쓴 `15:00 ~ 16:30`, `15:00 ~16:30` 도)을 읽는다.
/// 끝은 시작보다 늦어야 한다(자정을 넘는 일정은 항목 화면에서 끝 날로).
fn clock_span(words: &[&str], i: usize) -> Result<Span, &'static str> {
    let narrow = |t: Option<(u8, u8)>| t.map(|(h, m)| (h as i8, m as i8));
    let (a, b) = words[i].split_once(['~', '-']).unwrap_or((words[i], ""));
    let start = narrow(time_field(a)?).ok_or("bad_time")?;
    let (mut end, mut used) = (narrow(time_field(b)?), 1);
    if end.is_none() && b.is_empty() && !words[i].ends_with(['~', '-']) {
        // 띄어 쓴 끝 시각: `~ 16:30`, `~16:30`
        let (next, more) = match words.get(i + 1).copied() {
            Some("~" | "-") => (words.get(i + 2).copied(), 2),
            Some(w) => (w.strip_prefix(['~', '-']), 1),
            None => (None, 0),
        };
        if let Some(n) = next.filter(|n| clock_like(n)) {
            end = narrow(time_field(n)?);
            used += more;
        }
    }
    if end.is_some_and(|e| e <= start) {
        return Err("bad_range");
    }
    Ok((start, end, used))
}

/// 일정 화면의 고른 날에 넣는 한 줄.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventLine {
    pub title: String,
    pub start: Option<(u8, u8)>,
    pub end: Option<(u8, u8)>,
    pub tags: Vec<String>,
}

/// 고른 날에 넣는 일정 한 줄을 푼다. 줄 앞의 `15:00`(`9:05`), `15:00~16:30`(`-`, 띄어 쓴 `15:00 ~ 16:30` 도)이나
/// `오전/오후 N시 M분`, `9시 반` 이 시각이고 `#낱말` 은 태그다. 날짜는 고른 날이라 날 낱말(오늘, 내일)은 제목에 둔다.
/// 못 읽으면 까닭 코드(words::reason).
pub fn event_line(raw: &str) -> Result<EventLine, &'static str> {
    let words: Vec<&str> = raw.split_whitespace().collect();
    if words.is_empty() {
        return Err("empty_text");
    }
    let (mut start, mut end, mut i) = (None, None, 0);
    if clock_like(words[0]) {
        let (a, b, used) = clock_span(&words, 0)?;
        let wide = |(h, m): (i8, i8)| (h as u8, m as u8);
        (start, end, i) = (Some(wide(a)), b.map(wide), used);
    }
    let (mut out, mut tags): (Vec<&str>, Vec<String>) = (Vec::new(), Vec::new());
    while i < words.len() {
        if start.is_none()
            && let Some(((h, m), used)) = clock_words(&words, i).or_else(|| bare_hour(&words, i))
        {
            start = Some((h as u8, m as u8));
            i += used;
            continue;
        }
        match tag_word(words[i]) {
            Some(t) if !tags.iter().any(|x| x == t) => tags.push(t.to_owned()),
            Some(_) => {}
            None => out.push(words[i]),
        }
        i += 1;
    }
    let title = out.join(" ");
    if title.is_empty() {
        return Err("empty_title");
    }
    if title.chars().count() > TITLE_MAX {
        return Err("too_long");
    }
    if let (Some(s), Some(e)) = (start, end)
        && e <= s
    {
        return Err("bad_range");
    }
    Ok(EventLine { title, start, end, tags })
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
        return Line::Write(Parsed { kind, title: words.join(" "), day: None, at: None, end: None, bad: None, tags: Vec::new(), sub, to });
    }
    let mut out: Vec<&str> = Vec::new();
    let (mut day, mut at, mut tags) = (None, None, Vec::<String>::new());
    let (mut end, mut bad) = (None, None);
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        // 일정의 `15:00`, `15:00~16:30` 은 일정 화면의 넣기 칸과 같이 읽는다. 못 읽으면 제목에 넣지 않고 거절한다
        if kind == Kind::Event && at.is_none() && bad.is_none() && clock_like(w) {
            match clock_span(&words, i) {
                Ok((a, b, used)) => {
                    at = Some(a);
                    end = b;
                    i += used;
                }
                Err(why) => {
                    bad = Some(why);
                    out.push(w);
                    i += 1;
                }
            }
            continue;
        }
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
        if at.is_none()
            && let Some((t, used)) = clock_words(&words, i).or_else(|| if kind == Kind::Event { bare_hour(&words, i) } else { None })
        {
            at = Some(t);
            // 할 일에는 시각 칸이 없어 낱말을 제목에 남긴다. 일정은 시각 칸으로 옮긴다
            if kind == Kind::Task {
                out.extend(&words[i..i + used]);
            }
            i += used;
            continue;
        }
        if let Some(t) = tag_word(w) {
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
    Line::Write(Parsed { kind, title: out.join(" "), day, at, end, bad, tags, sub, to })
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
            ("end", p.end.map_or(Value::Null, |(h, m)| Value::str(format!("{h:02}:{m:02}")))),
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

    #[test]
    fn day_lines_read_a_leading_clock() {
        let ok = |s: &str| event_line(s).unwrap();
        let l = ok("15:00 회의 #일");
        assert_eq!((l.title.as_str(), l.start, l.end, l.tags), ("회의", Some((15, 0)), None, vec!["일".to_owned()]));
        assert_eq!((ok("9:05-10:30 아침 회의").start, ok("9:05-10:30 아침 회의").end), (Some((9, 5)), Some((10, 30))));
        assert_eq!(ok("15:00~16:30 회의").end, Some((16, 30)));
        assert_eq!(ok("15:00 ~ 16:30 회의").end, Some((16, 30)));
        assert_eq!(ok("15:00 ~16:30 회의").title, "회의");
        assert_eq!(ok("15:00~ 회의").end, None);
        let l = ok("내일 오후 3시 30분 치과");
        assert_eq!((l.title.as_str(), l.start), ("내일 치과", Some((15, 30))));
        let l = ok("저녁 약속");
        assert_eq!((l.title.as_str(), l.start), ("저녁 약속", None));
        // 숫자가 시각 모양이 아니면 제목이다
        assert_eq!(ok("3층 회의실").title, "3층 회의실");
        assert_eq!(ok("9시 반 회의").start, Some((9, 30)));
        assert_eq!(event_line("25:00 회의"), Err("bad_time"));
        assert_eq!(event_line("15:00~14:00 회의"), Err("bad_range"));
        assert_eq!(event_line("15:00"), Err("empty_title"));
        assert_eq!(event_line("  "), Err("empty_text"));
        assert_eq!(event_line(&format!("15:00 {}", "가".repeat(TITLE_MAX + 1))), Err("too_long"));
    }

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
    fn event_lines_read_24_hour_clocks_like_the_events_screen() {
        // 진짜 API 에서: 「일정 내일 23:30 야식」이 시각 없이 종일 일정 「23:30 야식」으로 들어갔다
        let p = w("일정 내일 23:30 야식");
        assert_eq!((p.kind, p.title.as_str(), p.day, p.at, p.end, p.problem()), (Kind::Event, "야식", Some(1), Some((23, 30)), None, None));
        let p = w("일정 15:00~16:30 회의 #팀");
        assert_eq!((p.title.as_str(), p.day, p.at, p.end), ("회의", Some(0), Some((15, 0)), Some((16, 30))));
        assert_eq!(p.tags, ["팀".to_owned()]);
        let p = w("일정 모레 9:05 ~ 10:00 치과");
        assert_eq!((p.title.as_str(), p.day, p.at, p.end), ("치과", Some(2), Some((9, 5)), Some((10, 0))));
        let p = w("일정 회의 14:00-15:00");
        assert_eq!((p.title.as_str(), p.at, p.end), ("회의", Some((14, 0)), Some((15, 0))));
        // 못 읽는 시각과 거꾸로 된 범위는 제목에 넣지 않고 거절한다
        assert_eq!(w("일정 25:00 회의").problem(), Some("bad_time"));
        assert_eq!(w("일정 23:00~01:00 야간").problem(), Some("bad_range"));
        // 오전/오후 말은 그대로, 오전·오후 없는 `9시`, `21시 30분`, `9시 반` 도 일정 시각(옛 화면 일정 칸과 같다)
        assert_eq!(w("일정 오후 2시 회의").at, Some((14, 0)));
        let p = w("일정 오늘 9시 회의");
        assert_eq!((p.title.as_str(), p.at), ("회의", Some((9, 0))));
        assert_eq!(w("일정 21시 30분 통화").at, Some((21, 30)));
        assert_eq!(w("일정 9시 반 산책").at, Some((9, 30)));
        assert_eq!(w("일정 24시 모임").at, None);
        // 할 일은 시각 낱말을 제목에 두고, 오전·오후 없는 `9시` 는 시각이 아니다(날짜도 잡지 않는다)
        assert_eq!((w("9시 운동").title.as_str(), w("9시 운동").at, w("9시 운동").day), ("9시 운동", None, None));
        let p = w("내일 15:00 전화");
        assert_eq!((p.kind, p.title.as_str(), p.at, p.problem()), (Kind::Task, "15:00 전화", None, None));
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
