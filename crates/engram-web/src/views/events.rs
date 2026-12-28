//! 일정 화면(`/events`). 틀과 칸, 시간축, .md·.json 은 `crate::events`, 여기는 API 를 읽고 목록 줄을 만든다.
//! API 둘을 함께 부른다: 칸의 기간(`/period?from=<첫 칸>&to=<끝 칸>`)과 목록의 기간(고른 날, 없으면 틀의 첫날부터 42일).
//! 일정 줄은 항목 화면으로 간다. 할 일 줄은 지금 선과 같은 공용 줄이고(끝내기, 그만두기, 끝낸 일은 다시 열기) 동작 뒤에는
//! 이 화면으로 돌아온다(`back`). 고른 날 아래 칸에서 일정을 넣는다(`POST /items`, 칸 `text`, `day`).

use std::collections::BTreeMap;

use engram_core::json::Value;
use jiff::ToSpan;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, Block, Doc, Kind, Row, Tab, You};
use crate::events::{self as ev, CalView, DayBox, Look};
use crate::guard::Caller;
use crate::views::item::PREFIX;
use crate::views::now::{self, Ctx, Flash};
use crate::words;

pub use crate::events::PATH;

pub struct Ask<'a> {
    pub m: Option<&'a str>,
    pub w: Option<&'a str>,
    pub t: Option<&'a str>,
    pub d: Option<&'a str>,
    pub flash: Flash<'a>,
}

fn item_href(id: Option<&str>) -> Option<String> {
    id.map(|i| format!("{PREFIX}{i}"))
}

fn event_row(e: &ev::Ev) -> Row {
    let mut r = Row::new(Kind::Event, &e.title);
    r.id = e.id.clone();
    r.time = Some(e.lead());
    r.meta = e.meta();
    r.href = e.item_href();
    r
}

/// 목록 기간의 그날 할 일. 남은 일(밀린 날짜면 지남 표시)과 끝낸 일(다시 열기)이고, 밀린 일과 날짜 없는 일은 두지 않는다(옛 화면과 같다).
fn task_rows(c: &Ctx, list: &Value, lo: Date, hi: Date, back: &str) -> BTreeMap<Date, Vec<Row>> {
    let mut out: BTreeMap<Date, Vec<(bool, Row)>> = BTreeMap::new();
    for t in now::list(list, "tasks") {
        let Some(d) = now::day(t, "day").filter(|d| lo <= *d && *d <= hi) else { continue };
        let row = match now::s(t, "status") {
            Some("todo" | "blocked") => now::task_row(c, t),
            Some("done") => {
                let mut r = Row::new(Kind::TaskDone, now::s(t, "title").unwrap_or(""));
                r.id = now::id(t);
                r.done = true;
                if let Some(i) = &r.id {
                    r.acts = Act::new(find("task_reopen"), &[i], false).into_iter().collect();
                }
                r
            }
            _ => continue,
        };
        let done = row.done;
        let mut row = row;
        row.href = item_href(row.id.as_deref());
        row.acts = row.acts.into_iter().map(|a| a.with("back", Some(back.to_owned()))).collect();
        out.entry(d).or_default().push((done, row));
    }
    out.into_iter()
        .map(|(d, mut rows)| {
            // 남은 일을 위에(막힌 일 먼저), 끝낸 일을 아래에
            rows.sort_by_key(|(done, r)| (*done, !r.flagged));
            (d, rows.into_iter().map(|(_, r)| r).collect())
        })
        .collect()
}

fn near(d: Date, today: Date) -> Option<&'static str> {
    match d.since(today).ok().map(|s| s.get_days()) {
        Some(-1) => Some(words::YESTERDAY),
        Some(0) => Some(words::TODAY),
        Some(1) => Some(words::TOMORROW),
        _ => None,
    }
}

pub async fn load(web: &Web, who: &Caller, ask: &Ask<'_>) -> Doc {
    let c = Ctx::at(web);
    let Some(look) = Look::of(ask.m, ask.w, ask.t, ask.d, c.today) else { return Doc::fail(404, "not_found", None) };
    let span = look.span;
    let (lo, hi) = span.bounds();
    let sel = look.sel.or_else(|| span.here(c.today).then_some(c.today));
    let start = sel.unwrap_or(span.start());
    let end = start.checked_add((ev::LIST_DAYS - 1).days()).unwrap_or(start);
    let b = bearer(who, || web.cfg.owner_token());
    let (grid, list) = tokio::join!(
        web.api.get(b.clone(), format!("/period?from={lo}&to={hi}")),
        web.api.get(b, format!("/period?from={start}&to={end}")),
    );
    let (grid, list) = match (grid, list) {
        (Ok(g), Ok(l)) => (g, l),
        (g, l) => {
            let e = g.err().or(l.err());
            let (code, why) = e.map_or((502, "api_broken"), |e| e.status());
            return Doc::fail(code, why, None);
        }
    };
    let back = look.href();
    let mut days: BTreeMap<Date, DayBox> = BTreeMap::new();
    let day_box = |d: Date| DayBox {
        day: d,
        label: words::date_long(d),
        near: near(d, c.today),
        sel: Some(d) == sel,
        events: Vec::new(),
        tasks: Vec::new(),
        add: None,
    };
    if let Some(s) = sel {
        days.insert(s, day_box(s));
    }
    for (d, evs) in ev::by_day(&list).into_iter().filter(|(d, _)| start <= *d && *d <= end) {
        days.entry(d).or_insert_with(|| day_box(d)).events = evs.iter().map(event_row).collect();
    }
    for (d, rows) in task_rows(&c, &list, start, end, &back) {
        days.entry(d).or_insert_with(|| day_box(d)).tasks = rows;
    }
    let key = engram_cli::ids::uuid4().replace('-', "");
    if let Some(s) = sel
        && let Some(db) = days.get_mut(&s)
    {
        // 넣은 뒤에는 그날을 고른 채로 돌아온다
        db.add = Act::new(find("write"), &[], true)
            .map(|a| a.named(words::CAL_ADD).with("day", Some(s.to_string())).with("back", Some(ev::href(span, Some(s)))));
    }
    let view = CalView {
        span,
        today: c.today,
        sel,
        title: ev::title(span, c.today),
        prev: ev::href(span.shift(-1), None),
        next: ev::href(span.shift(1), None),
        now: ev::now_href(span, c.today),
        views: ev::views(span, sel),
        grid: ev::grid(span, &ev::by_day(&grid), c.today, sel),
        days: days.into_values().collect(),
        empty: words::CAL_EMPTY,
        key: Some(key),
    };
    let mut d = Doc::page(PATH, words::EVENTS_TITLE, Tab::Events, You::of(who));
    // 아래 입력 칸은 따로 열쇠를 쓴다(두 칸이 같은 열쇠면 다른 글로 거절된다)
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.blocks = vec![Block::Cal(Box::new(view))];
    d.toast = now::toast_at(&d, &ask.flash, Some(&back));
    d
}
