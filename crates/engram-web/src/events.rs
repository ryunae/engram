//! 일정 화면(`/events`, 2026-12-28 옛 화면 `/events` 에서 옮김)의 내용. HTML 은 `parts::cal`, .md·.json 은 여기다.
//!
//! 틀은 셋이다: 달(월요일에 시작하는 6주, `m=YYYY-MM`), 주(월요일부터 이레, 시간축, `w=그 주의 아무 날`), 사흘(`t=첫날`, 폰에서만
//! 고른다). 셋 다 없으면 이번 달이다. 고른 날(`d=`)은 틀 안에 있어야 한다(밖이면 없는 주소). 옛 화면과 같은 주소다.
//! 아래 목록은 고른 날(없으면 틀의 첫날)부터 42일이고 일정이나 할 일이 있는 날만 잇는다. 고른 날은 비어도 남기고 그 아래에
//! 일정을 넣는 한 줄 칸을 둔다. 일정 줄을 누르면 항목 화면(고치기, 반복, 메모, 이어진 할 일)으로 간다.
//!
//! API 의 일정 시각(`starts_at`, `ends_at`)은 그날의 벽시계(`10:00:00`)다. 여러 날 일정은 걸친 날마다 줄이 오고(`on`, `nth`, `of`),
//! 반복 일정은 회차마다 줄이 온다(`repeat`).

use engram_core::json::Value;
use jiff::ToSpan;
use jiff::civil::Date;

use crate::doc::{Act, Row, act_value, inline, row_line, row_value};
use crate::role;
use crate::words;

pub const PATH: &str = "/events";
/// 달 칸에 놓는 줄 수. 넘치면 마지막 줄이 「+N」이다(칸 높이가 일정 수와 상관없이 같다).
pub const MONTH_LINES: usize = 3;
/// 폰 달 칸의 점 수. 넘치면 「+N」.
pub const DOTS: usize = 3;
/// 주(사흘) 보기의 종일 줄 수. 셋 이상이면 하나와 「+N」이다(주마다 높이가 같다).
pub const WEEK_LINES: usize = 2;
/// 시간축이 늘 보이는 시각(7시~22시). 이 밖의 일정이 있는 주만 그만큼 늘어난다.
pub const HOURS: (u16, u16) = (7, 22);
/// 시간축 한 칸(분). CSS 의 `.r1`~`.r96`, `.h1`~`.h96` 이 이 칸을 센다.
pub const SLOT: u16 = 15;
/// 아래 목록이 잇는 날 수(API `/period` 가 받는 가장 긴 기간과 같다).
pub const LIST_DAYS: i64 = 42;
/// 끝 시각이 없는 일정은 한 시간으로, 아주 짧은 일정은 30분으로 그린다.
const LONG: u16 = 60;
const SHORT: u16 = 30;
/// 겹치는 일정을 나누는 폭(시간축 칸 하나를 12쪽으로 나눈다). 줄 수는 이 값의 약수로 올린다.
const LANE_SPLITS: [usize; 6] = [1, 2, 3, 4, 6, 12];

fn add(d: Date, n: i64) -> Date {
    d.checked_add(n.days()).unwrap_or(d)
}

fn monday(d: Date) -> Date {
    add(d, -i64::from(d.weekday().to_monday_zero_offset()))
}

/// 달력의 틀.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// 그 달의 1일.
    Month(Date),
    /// 그 주의 월요일.
    Week(Date),
    /// 사흘의 첫날.
    Days(Date),
}

impl Span {
    pub fn month_of(d: Date) -> Span {
        Span::Month(d.first_of_month())
    }

    pub fn week_of(d: Date) -> Span {
        Span::Week(monday(d))
    }

    /// 칸에 놓이는 첫날과 끝날. 달은 그 달 1일이 든 주의 월요일부터 42일이다.
    pub fn bounds(self) -> (Date, Date) {
        match self {
            Span::Month(m) => {
                let lo = monday(m);
                (lo, add(lo, 41))
            }
            Span::Week(lo) => (lo, add(lo, 6)),
            Span::Days(lo) => (lo, add(lo, 2)),
        }
    }

    /// 고른 날이 없을 때 목록이 시작하는 날.
    pub fn start(self) -> Date {
        match self {
            Span::Month(d) | Span::Week(d) | Span::Days(d) => d,
        }
    }

    pub fn has(self, d: Date) -> bool {
        let (lo, hi) = self.bounds();
        lo <= d && d <= hi
    }

    /// 오늘이 든 틀인가(달은 이번 달). 그러면 고른 날이 없을 때 오늘을 고른다.
    pub fn here(self, today: Date) -> bool {
        match self {
            Span::Month(m) => m == today.first_of_month(),
            _ => self.has(today),
        }
    }

    /// 시간축 칸 수. 달은 0 이다.
    pub fn cols(self) -> i64 {
        match self {
            Span::Month(_) => 0,
            Span::Week(_) => 7,
            Span::Days(_) => 3,
        }
    }

    /// `month`, `week`, `days`.
    pub fn code(self) -> &'static str {
        match self {
            Span::Month(_) => "month",
            Span::Week(_) => "week",
            Span::Days(_) => "days",
        }
    }

    pub fn query(self) -> String {
        match self {
            Span::Month(m) => format!("m={:04}-{:02}", m.year(), m.month()),
            Span::Week(lo) => format!("w={lo}"),
            Span::Days(lo) => format!("t={lo}"),
        }
    }

    /// 앞(-1)이나 뒤(1)의 틀.
    pub fn shift(self, n: i64) -> Span {
        match self {
            Span::Month(m) => Span::Month(m.checked_add(n.months()).unwrap_or(m)),
            Span::Week(lo) => Span::Week(add(lo, 7 * n)),
            Span::Days(lo) => Span::Days(add(lo, 3 * n)),
        }
    }
}

/// 주소의 달(`2026-12`). 해는 2~9998 만 받는다(42칸이 날짜 끝을 넘지 않게).
fn month(s: &str) -> Option<Date> {
    let b = s.as_bytes();
    if b.len() != 7 || b[4] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || c.is_ascii_digit()) {
        return None;
    }
    let (y, m): (i16, i8) = (s[..4].parse().ok()?, s[5..].parse().ok()?);
    if !(2..=9998).contains(&y) {
        return None;
    }
    Date::new(y, m, 1).ok()
}

/// 주소의 날(`2026-12-28`).
pub fn day(s: &str) -> Option<Date> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let d: Date = s.parse().ok()?;
    (2..=9998).contains(&d.year()).then_some(d)
}

/// 주소의 물음 칸(틀과 고른 날).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub span: Span,
    pub sel: Option<Date>,
}

impl Look {
    /// 틀이 둘 이상이거나 읽지 못하거나 고른 날이 틀 밖이면 없다(없는 주소).
    pub fn of(m: Option<&str>, w: Option<&str>, t: Option<&str>, d: Option<&str>, today: Date) -> Option<Look> {
        let span = match (m, w, t) {
            (None, None, None) => Span::month_of(today),
            (Some(m), None, None) => Span::Month(month(m)?),
            (None, Some(w), None) => Span::week_of(day(w)?),
            (None, None, Some(t)) => Span::Days(day(t)?),
            _ => return None,
        };
        let sel = match d {
            None => None,
            Some(d) => Some(day(d).filter(|x| span.has(*x))?),
        };
        Some(Look { span, sel })
    }

    pub fn href(self) -> String {
        href(self.span, self.sel)
    }
}

/// 쓰고 돌아올 주소(`back` 의 물음 칸)를 받는 값만 남겨 다시 만든다. 틀이 없거나 못 읽으면 `/events` 다.
pub fn back_href(q: &str) -> String {
    let qs = engram_core::url::parse_qs(q);
    let one = |k: &str| qs.get(k).and_then(|v| v.first()).map(String::as_str);
    let (m, w, t) = (one("m"), one("w"), one("t"));
    if m.is_none() && w.is_none() && t.is_none() {
        return PATH.to_owned();
    }
    // 틀이 있으면 오늘은 쓰이지 않는다
    Look::of(m, w, t, one("d"), Date::constant(2000, 1, 1)).map_or_else(|| PATH.to_owned(), Look::href)
}

pub fn href(span: Span, sel: Option<Date>) -> String {
    match sel {
        Some(d) => format!("{PATH}?{}&d={d}", span.query()),
        None => format!("{PATH}?{}", span.query()),
    }
}

/// 자정부터 센 분. `10:00:00`, `10:00`, 또는 `2026-12-28T10:00:00+09:00`(그 날의 벽시계) 모양만 읽는다.
pub fn clock(v: Option<&Value>) -> Option<u16> {
    let Some(Value::Str(s)) = v else { return None };
    let t = s.split_once('T').map_or(s.as_str(), |(_, b)| b).as_bytes();
    if t.len() < 5 || t[2] != b':' || ![0, 1, 3, 4].iter().all(|i| t[*i].is_ascii_digit()) {
        return None;
    }
    let n = |i: usize| u16::from(t[i] - b'0') * 10 + u16::from(t[i + 1] - b'0');
    (n(0) < 24 && n(3) < 60).then(|| n(0) * 60 + n(3))
}

pub fn hm(min: u16) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(s)) => Some(s),
        _ => None,
    }
}

fn num(v: &Value, k: &str) -> Option<u32> {
    match get(v, k) {
        Some(Value::Int(n)) => n.parse().ok(),
        _ => None,
    }
}

fn id_of(v: &Value) -> Option<String> {
    match get(v, "id") {
        Some(Value::Int(n)) => Some(n.clone()),
        Some(Value::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

/// `/period` 의 일정 줄 하나.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ev {
    pub id: Option<String>,
    pub title: String,
    /// 이 줄의 날. 여러 날 일정은 걸친 날마다 줄이 있다.
    pub on: Date,
    pub start: Option<u16>,
    pub end: Option<u16>,
    /// 여러 날 일정의 몇째 날과 날 수. 하루 일정은 (1, 1).
    pub nth: u32,
    pub of: u32,
    pub end_day: Option<Date>,
    /// 반복 규칙 글(`매주`).
    pub repeat: Option<String>,
    /// 반복 일정의 이 회차가 시작하는 날(API 의 `day`, 여러 날 회차의 가운데 줄에서도 첫날이다). 반복이 아니면 없다.
    pub occ: Option<Date>,
}

impl Ev {
    pub fn of(v: &Value) -> Option<Ev> {
        let on = text(v, "on").or_else(|| text(v, "day")).and_then(|s| s.get(..10)).and_then(|s| s.parse().ok())?;
        let (nth, of) = match (num(v, "nth"), num(v, "of")) {
            (Some(n), Some(o)) if o > 1 && (1..=o).contains(&n) => (n, o),
            _ => (1, 1),
        };
        let rule = engram_cli::render::repeat_of(v).ok().flatten();
        let repeat = rule.and_then(|r| engram_cli::render::repeat_text(r).ok());
        let occ = rule.and_then(|_| text(v, "day")).and_then(|s| s.get(..10)).and_then(|s| s.parse().ok());
        Some(Ev {
            id: id_of(v),
            title: text(v, "title").unwrap_or("").to_owned(),
            on,
            start: clock(get(v, "starts_at")),
            end: clock(get(v, "ends_at")),
            nth,
            of,
            end_day: text(v, "end_day").and_then(|s| s.get(..10)).and_then(|s| s.parse().ok()),
            repeat,
            occ,
        })
    }

    pub fn multi(&self) -> bool {
        self.of > 1
    }

    /// 전날부터 이어지는 줄인가.
    pub fn cont(&self) -> bool {
        self.nth > 1
    }

    /// 목록 줄의 시각 칸. 하루 일정은 시작 시각(없으면 종일), 여러 날 일정은 첫날 `15:00~`, 가운데 날 종일, 끝날 `~11:00`.
    pub fn lead(&self) -> String {
        if self.multi() {
            return match (self.nth == 1, self.nth == self.of, self.start, self.end) {
                (true, _, Some(s), _) => format!("{}~", hm(s)),
                (_, true, _, Some(e)) => format!("~{}", hm(e)),
                _ => words::ALL_DAY.to_owned(),
            };
        }
        self.start.map_or_else(|| words::ALL_DAY.to_owned(), hm)
    }

    /// 달 칸의 시각. 종일과 이어지는 가운데 날은 비운다(이어지는 막대 모양이 그 뜻이다).
    pub fn chip_lead(&self) -> Option<String> {
        let l = self.lead();
        (l != words::ALL_DAY).then_some(l)
    }

    /// 목록 줄의 둘째 줄: 끝 시각(`~11:30`), 여러 날 표시, 반복 규칙.
    pub fn meta(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.multi() {
            if self.nth == 1 {
                let till = self.end_day.map(|d| words::date_short(d, d.year())).unwrap_or_default();
                let at = self.end.map(|e| format!(" {}", hm(e))).unwrap_or_default();
                out.push(words::cal_until(&format!("{till}{at}")));
            } else {
                out.push(words::cal_nth(self.nth, self.of));
            }
        } else if let (Some(s), Some(e)) = (self.start, self.end)
            && e > s
        {
            out.push(format!("~{}", hm(e)));
        }
        if let Some(r) = &self.repeat {
            out.push(r.clone());
        }
        out
    }

    /// 시간축에 놓는 (시작 분, 끝 분). 시작 시각이 있는 하루 일정만이다. 종일·여러 날 일정은 위의 종일 줄에 놓는다.
    pub fn timed(&self) -> Option<(u16, u16)> {
        if self.multi() {
            return None;
        }
        let s = self.start?;
        let e = self.end.filter(|e| *e > s).unwrap_or(s + LONG);
        Some((s, e.max(s + SHORT).min(24 * 60)))
    }

    /// 하루 안 차례: 이어지는 일정, 종일, 시작 시각, 번호.
    pub fn key(&self) -> (bool, bool, u16, u64) {
        let n = self.id.as_deref().and_then(|i| i.parse().ok()).unwrap_or(u64::MAX);
        let start = if self.cont() { None } else { self.start };
        (!self.cont(), start.is_some(), start.unwrap_or(0), n)
    }

    /// 칸 위 줄의 차례: 여러 날 일정(먼저 시작한 것부터, 앞뒤 칸에서 같은 줄에 오게), 종일, 시작 시각.
    pub fn bar_key(&self) -> (u8, Date, u16, u64) {
        let n = self.id.as_deref().and_then(|i| i.parse().ok()).unwrap_or(u64::MAX);
        if self.multi() {
            let first = self.on.checked_sub(jiff::Span::new().days(i64::from(self.nth) - 1)).unwrap_or(self.on);
            return (0, first, 0, n);
        }
        (if self.start.is_some() { 2 } else { 1 }, self.on, self.start.unwrap_or(0), n)
    }

    /// 항목 화면 주소. 반복 일정은 이 회차의 날(`?on=`)을 달아 그 화면에서 이 날만 빼거나 고치게 한다.
    pub fn item_href(&self) -> Option<String> {
        let id = self.id.as_ref()?;
        Some(match self.occ {
            Some(d) => format!("{}{id}?on={d}", crate::views::item::PREFIX),
            None => format!("{}{id}", crate::views::item::PREFIX),
        })
    }
}

/// 날마다 모은 일정(하루 안 차례로).
pub fn by_day(period: &Value) -> std::collections::BTreeMap<Date, Vec<Ev>> {
    let mut out: std::collections::BTreeMap<Date, Vec<Ev>> = std::collections::BTreeMap::new();
    if let Some(Value::List(l)) = get(period, "events") {
        for e in l.iter().filter_map(Ev::of) {
            out.entry(e.on).or_default().push(e);
        }
    }
    out.values_mut().for_each(|v| v.sort_by_key(Ev::key));
    out
}

/// 달 칸과 주 칸 위의 일정 한 줄. 여러 날 일정은 앞뒤 칸과 이어지는 쪽 모서리를 편다(`cl`, `cr`).
#[derive(Clone, Debug)]
pub struct Chip {
    pub id: Option<String>,
    pub title: String,
    pub lead: Option<String>,
    pub cl: bool,
    pub cr: bool,
}

impl Chip {
    fn of(e: &Ev) -> Chip {
        Chip { id: e.id.clone(), title: e.title.clone(), lead: e.chip_lead(), cl: e.cont(), cr: e.nth < e.of }
    }
}

/// 날 칸 하나(달 칸, 주 보기의 머리). 칸 전체가 그날을 고르는 링크다.
#[derive(Clone, Debug)]
pub struct Cell {
    pub day: Date,
    pub href: String,
    /// 이 달 밖의 날(달 보기).
    pub out: bool,
    pub weekend: bool,
    pub today: bool,
    pub sel: bool,
    pub chips: Vec<Chip>,
    /// 칸에 다 못 놓은 수.
    pub more: usize,
    /// 그날 일정 수(읽어 주는 말).
    pub total: usize,
}

impl Cell {
    fn of(span: Span, d: Date, evs: &[&Ev], lines: usize, total: usize, today: Date, sel: Option<Date>) -> Cell {
        let shown = if evs.len() > lines { lines.saturating_sub(1) } else { evs.len() };
        Cell {
            day: d,
            href: href(span, Some(d)),
            out: matches!(span, Span::Month(m) if d.month() != m.month()),
            weekend: d.weekday().to_monday_zero_offset() >= 5,
            today: d == today,
            sel: Some(d) == sel,
            chips: evs.iter().take(shown).map(|e| Chip::of(e)).collect(),
            more: evs.len() - shown,
            total,
        }
    }

    pub fn label(&self) -> String {
        words::cal_cell(self.day, self.total)
    }
}

/// 시간축의 일정 하나. 자리는 칸 번호(시작 `r`, 길이 `h`, 1부터)와 나란히 놓는 줄(`lane`/`lanes`)이다.
#[derive(Clone, Debug)]
pub struct Slot {
    pub id: Option<String>,
    pub title: String,
    pub start: u16,
    pub end: u16,
    pub r: u16,
    pub h: u16,
    pub lane: usize,
    /// 나누는 쪽 수(1, 2, 3, 4, 6, 12 가운데 하나).
    pub lanes: usize,
}

/// 주(사흘) 보기의 하루 칸: 머리(날, 종일 줄)와 시간축.
#[derive(Clone, Debug)]
pub struct Col {
    pub cell: Cell,
    pub slots: Vec<Slot>,
}

#[derive(Clone, Debug)]
pub enum Grid {
    Month(Vec<Cell>),
    /// 시간축. `from`..`to` 는 보이는 시(時)다.
    Time {
        cols: Vec<Col>,
        from: u16,
        to: u16,
    },
}

/// 겹치는 일정을 나란히 놓는다. 시작 순으로 온 (시작, 끝)마다 (몇째 줄, 그 묶음의 줄 수)를 돌려준다.
/// 서로 이어 겹치는 일정이 한 묶음이고, 묶음 안에서는 왼쪽부터 비어 있는 줄에 넣는다(옛 화면과 같다).
pub fn lanes(spans: &[(u16, u16)]) -> Vec<(usize, usize)> {
    let mut out = vec![(0, 1); spans.len()];
    let (mut ends, mut first, mut until): (Vec<u16>, usize, Option<u16>) = (Vec::new(), 0, None);
    for (i, (s, e)) in spans.iter().enumerate() {
        if until.is_none_or(|u| *s >= u) {
            out[first..i].iter_mut().for_each(|o| o.1 = ends.len().max(1));
            (first, until) = (i, None);
            ends.clear();
        }
        let lane = ends.iter().position(|free| free <= s).unwrap_or(ends.len());
        if lane == ends.len() {
            ends.push(*e);
        } else {
            ends[lane] = *e;
        }
        out[i].0 = lane;
        until = Some(until.map_or(*e, |u| u.max(*e)));
    }
    out[first..].iter_mut().for_each(|o| o.1 = ends.len().max(1));
    out
}

/// 줄 수를 시간축이 나누는 쪽 수로 올린다(12 를 넘는 겹침은 12쪽에 겹쳐 놓는다).
fn split_of(n: usize) -> usize {
    LANE_SPLITS.iter().copied().find(|s| *s >= n).unwrap_or(12)
}

pub fn grid(span: Span, by: &std::collections::BTreeMap<Date, Vec<Ev>>, today: Date, sel: Option<Date>) -> Grid {
    let (lo, hi) = span.bounds();
    let none: Vec<Ev> = Vec::new();
    let on = |d: Date| by.get(&d).unwrap_or(&none);
    if let Span::Month(_) = span {
        let mut cells = Vec::new();
        let mut d = lo;
        while d <= hi {
            let mut evs: Vec<&Ev> = on(d).iter().collect();
            evs.sort_by_key(|e| e.bar_key());
            cells.push(Cell::of(span, d, &evs, MONTH_LINES, evs.len(), today, sel));
            d = add(d, 1);
        }
        return Grid::Month(cells);
    }
    let (mut from, mut to) = HOURS;
    let mut cols = Vec::new();
    for i in 0..span.cols() {
        let d = add(lo, i);
        let mut whole: Vec<&Ev> = Vec::new();
        let mut clock: Vec<((u16, u16), &Ev)> = Vec::new();
        for e in on(d) {
            match e.timed() {
                Some(t) => clock.push((t, e)),
                None => whole.push(e),
            }
        }
        clock.sort_by_key(|(t, e)| (*t, e.key()));
        whole.sort_by_key(|e| e.bar_key());
        for ((s, e), _) in &clock {
            (from, to) = (from.min(s / 60), to.max(e.div_ceil(60)));
        }
        let cell = Cell::of(span, d, &whole, WEEK_LINES, on(d).len(), today, sel);
        cols.push((cell, clock));
    }
    let base = from * 60;
    let cols = cols
        .into_iter()
        .map(|(cell, clock)| {
            let spans: Vec<(u16, u16)> = clock.iter().map(|(t, _)| *t).collect();
            let slots = clock
                .iter()
                .zip(lanes(&spans))
                .map(|(((s, e), ev), (lane, n))| {
                    let r = (s - base) / SLOT + 1;
                    let last = (e - base).div_ceil(SLOT) + 1;
                    Slot {
                        id: ev.id.clone(),
                        title: ev.title.clone(),
                        start: *s,
                        end: *e,
                        r,
                        h: last.saturating_sub(r).max(1),
                        lane: lane.min(11),
                        lanes: split_of(n),
                    }
                })
                .collect();
            Col { cell, slots }
        })
        .collect();
    Grid::Time { cols, from, to }
}

/// 보기 고르기(월, 주, 3일) 칩 하나.
#[derive(Clone, Debug)]
pub struct ViewChip {
    pub code: &'static str,
    pub label: &'static str,
    pub href: String,
    pub on: bool,
}

/// 목록의 하루. 일정 줄과 할 일 줄은 공용 줄이고, 고른 날에는 일정을 넣는 칸(`add`)이 있다.
#[derive(Clone, Debug)]
pub struct DayBox {
    pub day: Date,
    pub label: String,
    /// 오늘, 내일, 어제.
    pub near: Option<&'static str>,
    pub sel: bool,
    pub events: Vec<Row>,
    pub tasks: Vec<Row>,
    pub add: Option<Act>,
}

#[derive(Clone, Debug)]
pub struct CalView {
    pub span: Span,
    pub today: Date,
    pub sel: Option<Date>,
    /// `2026년 12월`, `12월 28일 ~ 1월 3일`.
    pub title: String,
    pub prev: String,
    pub next: String,
    /// 오늘이 든 같은 보기.
    pub now: String,
    pub views: Vec<ViewChip>,
    pub grid: Grid,
    pub days: Vec<DayBox>,
    /// 목록이 비고 고른 날도 없을 때의 말.
    pub empty: &'static str,
    /// 일정 넣는 칸의 한 번 쓰는 열쇠(HTML 에만, 아래 입력 칸과 같은 열쇠). 봇은 보내지 않아도 된다.
    pub key: Option<String>,
}

impl CalView {
    pub fn acts(&self) -> Vec<&Act> {
        self.days.iter().flat_map(|d| d.add.iter().chain(d.events.iter().chain(&d.tasks).flat_map(|r| &r.acts))).collect()
    }

    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.days.iter().flat_map(|d| d.events.iter().chain(&d.tasks))
    }
}

/// 틀의 제목.
pub fn title(span: Span, today: Date) -> String {
    let (lo, hi) = span.bounds();
    match span {
        Span::Month(m) => words::cal_month(m),
        _ => words::cal_range(lo, hi, today.year()),
    }
}

/// 보기 칩. 고른 날이 있으면 그 날이 든 달·주·사흘로, 없으면 지금 틀의 첫날로 간다. 「3일」은 폰에서만 보인다(CSS).
pub fn views(span: Span, sel: Option<Date>) -> Vec<ViewChip> {
    let on = sel.unwrap_or(span.start());
    let days = if matches!(span, Span::Days(_)) { span } else { Span::Days(on) };
    [(Span::month_of(on), words::CAL_MONTH), (Span::week_of(on), words::CAL_WEEK), (days, words::CAL_DAYS)]
        .into_iter()
        .map(|(to, label)| ViewChip { code: to.code(), label, href: href(to, sel), on: to.code() == span.code() })
        .collect()
}

/// 오늘로 가는 주소(같은 보기).
pub fn now_href(span: Span, today: Date) -> String {
    let to = match span {
        Span::Month(_) => Span::month_of(today),
        Span::Week(_) => Span::week_of(today),
        Span::Days(_) => Span::Days(today),
    };
    href(to, None)
}

// --- .json ---

fn chip_json(c: &Chip) -> Value {
    Value::dict([
        ("id", c.id.as_deref().map_or(Value::Null, Value::str)),
        ("title", Value::str(&c.title)),
        ("time", c.lead.as_deref().map_or(Value::Null, Value::str)),
    ])
}

fn cell_json(c: &Cell) -> Value {
    Value::dict([
        ("day", Value::str(c.day.to_string())),
        ("href", Value::str(&c.href)),
        ("today", Value::Bool(c.today)),
        ("selected", Value::Bool(c.sel)),
        ("events", Value::List(c.chips.iter().map(chip_json).collect())),
        ("more", Value::int(c.more as i128)),
    ])
}

pub fn to_json(v: &CalView) -> Value {
    let (lo, hi) = v.span.bounds();
    let grid = match &v.grid {
        Grid::Month(cells) => ("cells", Value::List(cells.iter().map(cell_json).collect())),
        Grid::Time { cols, .. } => (
            "columns",
            Value::List(
                cols.iter()
                    .map(|c| {
                        let timed = c.slots.iter().map(|s| {
                            Value::dict([
                                ("id", s.id.as_deref().map_or(Value::Null, Value::str)),
                                ("title", Value::str(&s.title)),
                                ("start", Value::str(hm(s.start))),
                                ("end", Value::str(hm(s.end))),
                            ])
                        });
                        let mut d = cell_json(&c.cell);
                        if let Value::Dict(m) = &mut d {
                            m.insert("timed".to_owned(), Value::List(timed.collect()));
                        }
                        d
                    })
                    .collect(),
            ),
        ),
    };
    let days = v
        .days
        .iter()
        .map(|d| {
            Value::dict([
                ("day", Value::str(d.day.to_string())),
                ("label", Value::str(&d.label)),
                ("near", d.near.map_or(Value::Null, Value::str)),
                ("selected", Value::Bool(d.sel)),
                ("events", Value::List(d.events.iter().map(row_value).collect())),
                ("tasks", Value::List(d.tasks.iter().map(row_value).collect())),
                ("add", d.add.as_ref().map_or(Value::Null, act_value)),
            ])
        })
        .collect();
    let views = v
        .views
        .iter()
        .map(|c| Value::dict([("code", Value::str(c.code)), ("href", Value::str(&c.href)), ("on", Value::Bool(c.on))]))
        .collect();
    Value::dict([
        ("role", Value::str(role::CALENDAR)),
        ("span", Value::str(v.span.code())),
        ("from", Value::str(lo.to_string())),
        ("to", Value::str(hi.to_string())),
        ("today", Value::str(v.today.to_string())),
        ("selected", v.sel.map_or(Value::Null, |d| Value::str(d.to_string()))),
        ("title", Value::str(&v.title)),
        ("prev", Value::str(&v.prev)),
        ("next", Value::str(&v.next)),
        ("now", Value::str(&v.now)),
        ("views", Value::List(views)),
        grid,
        ("days", Value::List(days)),
    ])
}

// --- .md ---

pub fn to_md(v: &CalView) -> String {
    let mut out = format!("## {}\n\n", inline(&v.title));
    let views: Vec<String> = v
        .views
        .iter()
        .map(|c| if c.on { format!("**{}**", c.label) } else { format!("[{}]({}.md{})", c.label, PATH, &c.href[PATH.len()..]) })
        .collect();
    out.push_str(&format!("- {}: {}\n", words::CAL_VIEWS, views.join(" | ")));
    let md = |h: &str| format!("{PATH}.md{}", &h[PATH.len()..]);
    out.push_str(&format!(
        "- [{}]({}) | [{}]({}) | [{}]({})\n\n",
        words::CAL_PREV,
        md(&v.prev),
        words::CAL_NEXT,
        md(&v.next),
        words::CAL_TODAY,
        md(&v.now)
    ));
    if v.days.is_empty() {
        out.push_str(&format!("{}\n\n", v.empty));
    }
    for d in &v.days {
        let near = d.near.map(|n| format!(" ({n})")).unwrap_or_default();
        out.push_str(&format!("### {}{near}\n\n", d.label));
        if d.events.is_empty() && d.tasks.is_empty() {
            out.push_str(&format!("{}\n", words::CAL_DAY_EMPTY));
        }
        d.events.iter().chain(&d.tasks).for_each(|r| row_line(&mut out, r));
        if let Some(a) = &d.add {
            let fields: String = a.fields.iter().filter(|(k, _)| *k != "key").map(|(k, v)| format!(" {k}={v}")).collect();
            out.push_str(&format!(
                "- {}: `{} {}` text=\"15:00 {}\"{fields} ({})\n",
                words::CAL_ADD_LABEL,
                a.action.method.as_str(),
                a.path,
                words::CAL_ADD_EXAMPLE,
                crate::doc::who_words(a.action.who)
            ));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn lanes_split_only_what_overlaps() {
        // 겹치지 않으면 한 줄, 맞닿은 것(끝=시작)도 겹치지 않는다
        assert_eq!(lanes(&[(540, 600), (600, 660)]), [(0, 1), (0, 1)]);
        assert_eq!(lanes(&[(540, 630), (600, 660)]), [(0, 2), (1, 2)]);
        // 이어 겹치는 묶음은 줄 수가 같고, 먼저 끝난 줄을 다시 쓴다. 묶음 밖은 다시 온 너비다
        assert_eq!(lanes(&[(540, 600), (540, 720), (600, 660), (780, 840)]), [(0, 2), (1, 2), (0, 2), (0, 1)]);
        assert_eq!(lanes(&[(0, 60)]), [(0, 1)]);
        assert_eq!(lanes(&[]), []);
        assert_eq!((split_of(1), split_of(5), split_of(7), split_of(30)), (1, 6, 12, 12));
    }

    #[test]
    fn clock_reads_wall_times() {
        assert_eq!(clock(Some(&Value::str("09:30:00"))), Some(570));
        assert_eq!(clock(Some(&Value::str("09:30"))), Some(570));
        assert_eq!(clock(Some(&Value::str("2026-12-28T14:00:00+09:00"))), Some(840));
        assert_eq!(clock(Some(&Value::str("24:00"))), None);
        assert_eq!(clock(Some(&Value::str("9:30"))), None);
        assert_eq!(clock(Some(&Value::Null)), None);
        assert_eq!(clock(None), None);
    }

    #[test]
    fn looks_follow_the_old_addresses() {
        let today = d("2026-12-28");
        let l = Look::of(None, None, None, None, today).unwrap();
        assert_eq!((l.span, l.sel), (Span::Month(d("2026-12-01")), None));
        assert_eq!(l.span.bounds(), (d("2026-11-30"), d("2027-01-10")));
        assert!(l.span.here(today));
        let w = Look::of(None, Some("2026-12-31"), None, Some("2027-01-01"), today).unwrap();
        assert_eq!((w.span, w.sel), (Span::Week(d("2026-12-28")), Some(d("2027-01-01"))));
        assert_eq!(w.href(), "/events?w=2026-12-28&d=2027-01-01");
        assert_eq!(back_href("w=2026-12-28&d=2027-01-01&did=added_event"), w.href());
        assert_eq!(back_href("m=2026-12&d=2027-02-01"), PATH);
        assert_eq!(back_href("d=2026-12-28"), PATH);
        assert_eq!(back_href("t=2026-12-30&d=2027-01-01&x=%0a"), "/events?t=2026-12-30&d=2027-01-01");
        // 틀 밖의 날, 둘 이상의 틀, 못 읽는 값은 없는 주소다
        assert_eq!(Look::of(Some("2026-12"), None, None, Some("2027-02-01"), today), None);
        assert_eq!(Look::of(Some("2026-12"), Some("2026-12-28"), None, None, today), None);
        for bad in ["2026-13", "26-12", "2026-1", "0001-01", "２０２６-12", ""] {
            assert_eq!(Look::of(Some(bad), None, None, None, today), None, "{bad}");
        }
        assert_eq!(Look::of(None, None, Some("2026-02-30"), None, today), None);
        assert_eq!(Span::Days(d("2026-12-30")).shift(1), Span::Days(d("2027-01-02")));
        assert_eq!(Span::Month(d("2026-12-01")).shift(1), Span::Month(d("2027-01-01")));
        assert_eq!(title(Span::Week(d("2026-12-28")), today), "12월 28일 ~ 1월 3일");
        assert_eq!(title(Span::Days(d("2026-12-01")), today), "12월 1일 ~ 3일");
        assert_eq!(title(Span::Days(d("2025-12-30")), today), "2025년 12월 30일 ~ 1월 1일");
        assert_eq!(title(Span::Month(d("2027-01-01")), today), "2027년 1월");
    }

    #[test]
    fn events_read_multi_day_and_repeat_lines() {
        let v = |j: &str| engram_core::json::loads(j).unwrap();
        let one = Ev::of(&v(r#"{"id": 1, "day": "2026-12-28", "title": "회의", "starts_at": "10:00:00", "ends_at": "11:30:00"}"#)).unwrap();
        assert_eq!((one.lead(), one.meta(), one.timed()), ("10:00".into(), vec!["~11:30".to_owned()], Some((600, 690))));
        let first = Ev::of(&v(
            r#"{"id": 3, "on": "2026-12-28", "day": "2026-12-28", "nth": 1, "of": 3, "title": "여행", "end_day": "2026-12-30", "starts_at": "15:00:00", "ends_at": "11:00:00"}"#,
        ))
        .unwrap();
        assert_eq!((first.lead(), first.meta(), first.timed()), ("15:00~".into(), vec![words::cal_until("12월 30일 11:00")], None));
        let mid = Ev { nth: 2, on: d("2026-12-29"), ..first.clone() };
        let last = Ev { nth: 3, on: d("2026-12-30"), ..first.clone() };
        assert_eq!((mid.lead(), last.lead()), (words::ALL_DAY.to_owned(), "~11:00".to_owned()));
        assert_eq!((mid.chip_lead(), Chip::of(&mid).cl, Chip::of(&mid).cr, Chip::of(&last).cr), (None, true, true, false));
        let rep = Ev::of(&v(r#"{"id": 4, "day": "2027-01-04", "first": "2026-12-28", "title": "운동", "repeat": {"every": "week"}, "starts_at": "09:00:00", "ends_at": null}"#))
            .unwrap();
        assert_eq!((rep.on, rep.meta(), rep.timed()), (d("2027-01-04"), vec!["매주".to_owned()], Some((540, 600))));
        // 반복 일정 줄은 그 회차의 날을 달고 항목 화면으로 간다(이 날만 빼기, 고치기). 한 번짜리 일정은 달지 않는다
        assert_eq!((rep.occ, rep.item_href().as_deref()), (Some(d("2027-01-04")), Some("/items/4?on=2027-01-04")));
        assert_eq!((one.occ, one.item_href().as_deref()), (None, Some("/items/1")));
        // 여러 날에 걸친 반복 회차는 가운데 날 줄에서도 그 회차의 첫날이다
        let span = Ev::of(&v(r#"{"id": 5, "on": "2027-01-05", "day": "2027-01-04", "nth": 2, "of": 2, "first": "2026-12-28", "title": "출장", "end_day": "2026-12-29", "repeat": {"every": "week"}}"#))
            .unwrap();
        assert_eq!((span.on, span.occ), (d("2027-01-05"), Some(d("2027-01-04"))));
        let all = Ev::of(&v(r#"{"id": 2, "day": "2026-12-28", "title": "쉬는 날", "starts_at": null}"#)).unwrap();
        assert_eq!((all.lead(), all.chip_lead(), all.timed()), (words::ALL_DAY.to_owned(), None, None));
        // 하루 안 차례: 이어지는 일정, 종일, 시각 차례
        let mut evs = [one.clone(), all.clone(), mid.clone()];
        evs.sort_by_key(Ev::key);
        assert_eq!(evs.iter().map(|e| e.id.clone().unwrap()).collect::<Vec<_>>(), ["3", "2", "1"]);
    }

    #[test]
    fn week_grid_places_slots_on_quarter_hours() {
        let ev = |id: &str, s: u16, e: Option<u16>| Ev {
            id: Some(id.into()),
            title: id.into(),
            on: d("2026-12-29"),
            start: Some(s),
            end: e,
            nth: 1,
            of: 1,
            end_day: None,
            repeat: None,
            occ: None,
        };
        let mut by = std::collections::BTreeMap::new();
        by.insert(d("2026-12-29"), vec![ev("a", 6 * 60 + 30, Some(7 * 60 + 10)), ev("b", 7 * 60, None), ev("c", 23 * 60 + 50, None)]);
        let Grid::Time { cols, from, to } = grid(Span::Week(d("2026-12-28")), &by, d("2026-12-28"), None) else { panic!() };
        // 6시 반 일정은 6시부터, 23시 50분 일정(끝은 자정에서 자른다)은 24시까지 늘린다
        assert_eq!((from, to, cols.len()), (6, 24, 7));
        let s = &cols[1].slots;
        assert_eq!(s.iter().map(|x| (x.r, x.h, x.lane, x.lanes)).collect::<Vec<_>>(), [(3, 3, 0, 2), (5, 4, 1, 2), (72, 1, 0, 1)]);
        assert!(cols[0].cell.today && !cols[1].cell.today);
    }
}
