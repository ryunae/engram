//! 주간 리뷰(`/about/_review`, 별자리 안). 옛 화면의 주간 리뷰(`/review`)를 옮겼다(2026-12-29). 옛 주소로 들어오면 이 화면으로 넘긴다.
//!
//! 한 주(월~일, `?at=<날>` 이 든 주, 없으면 이번 주, 앞날의 주는 없는 화면)를 본다: 앞뒤 주로 넘기는 줄, 요약(끝낸 일, 이번 주면
//! 밀린 일, 회고 수), 끝낸 일(끝낸 날 차례), 밀린 일(지금의 상태라 이번 주만), 그 주의 회고, 회고 쓰기. 줄은 모두 그 항목 화면으로 간다.
//! 읽기만 한다. 옛 화면과 같은 API 를 함께 부른다: `GET /period?from=&to=`(그 주의 할 일과 끝낸 때 `done_at`, 이번 주면 밀린 일까지),
//! `GET /items?kind=note&tag=회고&limit=200`(날이 그 주 안인 회고).
//! 옛 화면에만 남은 것: 검토할 프로젝트(프로젝트 화면이 아직 옛 화면이다, 옛 화면 링크를 둔다), 레벨 줄(작업판 모듈), 요일별 막대.

use engram_core::json::Value;
use engram_core::py::urlencode;
use jiff::ToSpan;
use jiff::civil::Date;

use crate::Web;
use crate::api::bearer;
use crate::doc::{Block, Doc, Group, Kind, Row, Section, StarHead, StarsPage, Style, Tab, You};
use crate::guard::Caller;
use crate::role;
use crate::views::item::PREFIX as ITEM;
use crate::views::now::{self, Ctx};
use crate::views::stars;
use crate::words;

pub const PATH: &str = "/about/_review";
/// 옛 화면 주소. 들어오면 이 화면으로 넘긴다(`?at=` 은 그대로).
pub const OLD_PATH: &str = "/review";
/// 회고 태그(옛 화면과 같다).
pub const RETRO: &str = "회고";

/// 리뷰 화면의 두 조각. 머리(앞뒤 주, 요약)는 구역 위에, 링크 줄(회고 쓰기, 옛 화면)은 구역 아래에 둔다.
#[derive(Clone, Debug)]
pub enum ReviewPart {
    Head(ReviewHead),
    Links(Vec<(&'static str, String)>),
}

#[derive(Clone, Debug)]
pub struct ReviewHead {
    pub from: Date,
    pub to: Date,
    /// `12월 22일 ~ 12월 28일`(올해가 아니면 해까지).
    pub range: String,
    /// (이름, 주소).
    pub prev: (String, String),
    /// 다음 주. 앞날의 주는 없는 화면이라 이번 주를 볼 때는 없다.
    pub next: Option<(String, String)>,
    /// 이번 주가 아니면 이번 주로 가는 주소.
    pub this_week: Option<String>,
    pub sums: Vec<(&'static str, String)>,
}

/// 이 화면 주소. 이번 주는 `at` 없이.
pub fn href(at: Option<Date>) -> String {
    match at {
        Some(d) => format!("{PATH}?at={d}"),
        None => PATH.to_owned(),
    }
}

/// 그 날이 든 주의 월요일과 일요일.
pub fn week_of(d: Date) -> (Date, Date) {
    let back = i64::from(d.weekday().to_monday_one_offset()) - 1;
    let lo = d.checked_sub(back.days()).unwrap_or(d);
    (lo, lo.checked_add(6.days()).unwrap_or(lo))
}

fn section(role: &'static str, title: &'static str, rows: Vec<Row>, empty: &'static str) -> Section {
    Section {
        role,
        title,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty,
        more: 0,
        next: None,
        more_href: None,
    }
}

fn linked(mut r: Row) -> Row {
    r.href = r.id.as_ref().map(|i| format!("{ITEM}{i}"));
    r
}

/// 날·번호 차례 열쇠(번호는 자릿수를 맞춰 글자로 견준다).
fn key_of(d: Date, r: &Row) -> (Date, String) {
    (d, format!("{:0>20}", r.id.as_deref().unwrap_or("")))
}

/// 끝낸 날(`done_at` 을 설정의 시간대로, 옛 답에 없으면 할 일의 날).
fn done_day(c: &Ctx, t: &Value) -> Option<Date> {
    now::stamp(t, "done_at").map(|s| s.to_zoned_datetime(c.web.cfg.tz.clone()).date()).or_else(|| now::day(t, "day"))
}

/// 그 주에 끝낸 할 일(끝낸 날이 그 주 안인 것), 끝낸 날 차례. 앞 칸은 끝낸 날(`22일`)이다.
fn done_rows(c: &Ctx, period: &Value, lo: Date, hi: Date) -> Vec<Row> {
    let mut got: Vec<((Date, String), Row)> = now::list(period, "tasks")
        .iter()
        .filter(|t| now::s(t, "status") == Some("done"))
        .filter_map(|t| {
            let d = done_day(c, t).filter(|d| lo <= *d && *d <= hi)?;
            let mut r = Row::new(Kind::TaskDone, now::s(t, "title").unwrap_or(""));
            r.id = now::id(t);
            r.done = true;
            r.time = Some(words::day_of_month(d));
            if let Some(p) = now::s(t, "project").filter(|p| !p.is_empty()) {
                r.meta.push(p.to_owned());
            }
            Some((key_of(d, &r), linked(r)))
        })
        .collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    got.into_iter().map(|(_, r)| r).collect()
}

/// 밀린 일(날이 오늘 앞인 안 끝난 할 일), 날 차례. 이 화면은 읽기만 해서 줄에 동작이 없고 항목 화면으로 간다.
fn late_rows(c: &Ctx, period: &Value) -> Vec<Row> {
    let mut got: Vec<((Date, String), Row)> = now::list(period, "tasks")
        .iter()
        .filter(|t| matches!(now::s(t, "status"), Some("todo" | "blocked")))
        .filter_map(|t| {
            let d = now::day(t, "day").filter(|d| *d < c.today)?;
            let mut r = now::task_row(c, t);
            r.acts.clear();
            Some((key_of(d, &r), linked(r)))
        })
        .collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    got.into_iter().map(|(_, r)| r).collect()
}

/// 날이 그 주 안인 회고 노트, 날 차례. 앞 칸은 그 날(`22일`)이다.
fn retro_rows(notes: &Value, lo: Date, hi: Date) -> Vec<Row> {
    let mut got: Vec<((Date, String), Row)> = now::list(notes, "items")
        .iter()
        .filter_map(|n| {
            let d = now::day(n, "day").filter(|d| lo <= *d && *d <= hi)?;
            let title = now::s(n, "title").filter(|t| !t.trim().is_empty()).unwrap_or(RETRO);
            let mut r = Row::new(Kind::Note, title);
            r.id = now::id(n);
            r.time = Some(words::day_of_month(d));
            Some((key_of(d, &r), linked(r)))
        })
        .collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    got.into_iter().map(|(_, r)| r).collect()
}

pub async fn load(web: &Web, who: &Caller, at: Option<&str>) -> Doc {
    let c = Ctx::at(web);
    let picked = match at.filter(|a| !a.is_empty()) {
        None => c.today,
        Some(a) => match crate::events::day(a) {
            Some(d) => d,
            None => return Doc::fail(404, "not_found", None),
        },
    };
    let (lo, hi) = week_of(picked);
    if lo > c.today {
        return Doc::fail(404, "not_found", None);
    }
    let this_week = c.today <= hi;
    let b = bearer(who, || web.cfg.owner_token());
    let retro_q = urlencode(&[("kind", "note"), ("tag", RETRO), ("limit", "200")]);
    let (period, notes) =
        tokio::join!(web.api.get(b.clone(), format!("/period?from={lo}&to={hi}")), web.api.get(b.clone(), format!("/items?{retro_q}")));
    let period = match period {
        Ok(v) => v,
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let done = done_rows(&c, &period, lo, hi);
    let late = this_week.then(|| late_rows(&c, &period));
    // 회고는 곁가지라 못 읽으면 그 구역만 빈다
    let retro = notes.map(|n| retro_rows(&n, lo, hi)).unwrap_or_default();

    let mut sums = vec![(words::RV_DONE, done.len().to_string())];
    if let Some(l) = &late {
        sums.push((words::RV_LATE, l.len().to_string()));
    }
    sums.push((words::RV_RETRO, retro.len().to_string()));
    let year = c.today.year();
    let prev_lo = lo.checked_sub(7.days()).unwrap_or(lo);
    let next_lo = hi.checked_add(1.day()).unwrap_or(hi);
    let head = ReviewHead {
        from: lo,
        to: hi,
        range: format!("{} ~ {}", words::date_short(lo, year), words::date_short(hi, year)),
        prev: (words::RV_PREV.to_owned(), href(Some(prev_lo))),
        // 다음 주가 이번 주면 `at` 없는 주소로 간다
        next: (!this_week).then(|| (words::RV_NEXT.to_owned(), href(Some(next_lo).filter(|n| *n != week_of(c.today).0)))),
        this_week: (!this_week).then(|| href(None)),
        sums,
    };

    let you = You::of(who);
    let mut links = Vec::new();
    if you.can_write() && you.can(crate::actions::find("note_new")) {
        links.push((words::RV_WRITE, format!("{}?{}", crate::notes::NEW_PATH, urlencode(&[("tags", RETRO)]))));
    }
    if this_week && let Some(o) = web.cfg.old_url.as_deref() {
        links.push((words::RV_PROJECTS, crate::views::old::href(o, "/projects")));
    }

    let here = if this_week { href(None) } else { href(Some(lo)) };
    let mut d = Doc::page(here, format!("{} | {}", words::RV_TITLE, words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(StarHead {
        id: None,
        name: words::RV_TITLE.to_owned(),
        crumbs: vec![(words::STARS_TITLE.to_owned(), stars::PATH.to_owned())],
        counts: Vec::new(),
        note: None,
        split: None,
        split_open: None,
        fix_open: None,
        rename_open: None,
        merge_open: None,
        merged: None,
        chips: Vec::new(),
    })));
    d.blocks.push(Block::Review(Box::new(ReviewPart::Head(head))));
    d.blocks.push(Block::Section(section(role::RV_DONE, words::RV_DONE, done, words::RV_DONE_EMPTY)));
    if let Some(l) = late {
        d.blocks.push(Block::Section(section(role::RV_LATE, words::RV_LATE, l, words::RV_LATE_EMPTY)));
    }
    d.blocks.push(Block::Section(section(role::RV_RETRO, words::RV_RETRO, retro, words::RV_RETRO_EMPTY)));
    if !links.is_empty() {
        d.blocks.push(Block::Review(Box::new(ReviewPart::Links(links))));
    }
    d.stars = Some(StarsPage { side: Some(format!("{}?part={}", stars::PATH, stars::PART)) });
    d
}

// --- .json, .md ---

pub fn to_json(p: &ReviewPart) -> Value {
    match p {
        ReviewPart::Head(h) => {
            let pair = |(t, u): &(String, String)| Value::dict([("text", Value::str(t)), ("href", Value::str(u))]);
            Value::dict([
                ("role", Value::str(role::REVIEW)),
                ("from", Value::str(h.from.to_string())),
                ("to", Value::str(h.to.to_string())),
                ("range", Value::str(&h.range)),
                ("prev", pair(&h.prev)),
                ("next", h.next.as_ref().map_or(Value::Null, pair)),
                ("this_week", h.this_week.as_deref().map_or(Value::Null, Value::str)),
                (
                    "sums",
                    Value::List(h.sums.iter().map(|(k, v)| Value::dict([("label", Value::str(*k)), ("value", Value::str(v))])).collect()),
                ),
            ])
        }
        ReviewPart::Links(l) => Value::dict([
            ("role", Value::str(role::RV_LINKS)),
            ("links", Value::List(l.iter().map(|(t, u)| Value::dict([("text", Value::str(*t)), ("href", Value::str(u))])).collect())),
        ]),
    }
}

pub fn to_md(p: &ReviewPart) -> String {
    match p {
        ReviewPart::Head(h) => {
            let mut out = format!("## {}\n\n", h.range);
            out.push_str(&h.sums.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(" | "));
            out.push_str(&format!("\n\n- [{}]({})\n", h.prev.0, h.prev.1));
            if let Some((t, u)) = &h.next {
                out.push_str(&format!("- [{t}]({u})\n"));
            }
            out.push('\n');
            out
        }
        ReviewPart::Links(l) => {
            let mut out: String = l.iter().map(|(t, u)| format!("- [{t}]({u})\n")).collect();
            out.push('\n');
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_start_on_monday() {
        let d = |s: &str| s.parse::<Date>().unwrap();
        assert_eq!(week_of(d("2026-12-29")), (d("2026-12-28"), d("2027-01-03")));
        assert_eq!(week_of(d("2026-12-28")), (d("2026-12-28"), d("2027-01-03")));
        assert_eq!(week_of(d("2027-01-03")), (d("2026-12-28"), d("2027-01-03")));
        assert_eq!(week_of(d("2026-12-27")), (d("2026-12-21"), d("2026-12-27")));
        assert_eq!(href(Some(d("2026-12-21"))), "/about/_review?at=2026-12-21");
    }
}
