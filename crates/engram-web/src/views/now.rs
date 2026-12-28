//! 첫 화면 「지금 선」(읽기 전용). 위로 지난 것, 가운데 지금 막대, 아래로 나를 기다리는 것, 오늘 안에, 앞으로.
//! API 넷을 함께 부른다: `/day`(오늘, 어제), `/agenda`(내일부터 7일), `/todos`(날짜 없는 할 일), `/proposals`(봇이 남긴 열린 제안).
//! 날짜는 설정의 시간대로 정한다. DB 의 하루 경계(`core.tz()`)와 시간대가 다르면 어긋난다(남은 일, PR 글에 적음).

use std::collections::{BTreeMap, HashSet};

use engram_core::json::Value;
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan, ZonedDateTime};

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{Act, Block, Doc, Group, Kind, Lane, NowBar, Row, Score, SeatBox, Section, Style, Tab, Toast, Who, You};
use crate::guard::Caller;
use crate::role;
use crate::words;

pub const PATH: &str = "/now";
/// 지난 것에 보일 봇 변경 묶음의 수. 넘는 것은 「n개 더」.
const PAST_TOP: usize = 40;
const SOMEDAY_TOP: usize = 5;
const WAITING_TOP: usize = 20;
/// 「봇이 하는 중」이 읽는 오늘 묶음 수.
const LIVE_TOP: usize = 50;
const AHEAD_DAYS: i64 = 7;
const POLL_SECS: u16 = 60;

pub(super) fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(key),
        _ => None,
    }
}

pub(super) fn s<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    match get(v, key) {
        Some(Value::Str(x)) => Some(x.as_str()),
        _ => None,
    }
}

pub(super) fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    match get(v, key) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

pub(super) fn id(v: &Value) -> Option<String> {
    match get(v, "id") {
        Some(Value::Int(n)) => Some(n.clone()),
        Some(Value::Str(x)) => Some(x.clone()),
        _ => None,
    }
}

fn truthy(v: &Value, key: &str) -> bool {
    matches!(get(v, key), Some(Value::Bool(true)))
}

fn count(v: &Value, key: &str) -> usize {
    match get(v, key) {
        Some(Value::Int(n)) => n.parse().unwrap_or(0),
        _ => 0,
    }
}

pub(super) fn stamp(v: &Value, key: &str) -> Option<Timestamp> {
    s(v, key)?.parse().ok()
}

pub(super) fn day(v: &Value, key: &str) -> Option<Date> {
    s(v, key)?.get(..10)?.parse().ok()
}

/// 일정 줄의 시작·끝 때. API 의 시각은 그 날의 벽시계(`10:00:00`)이고 일정의 시간대(`tz`, 없으면 설정의 시간대)로 읽는다.
/// 여러 날 일정의 시작은 첫날 줄에만, 끝은 끝날 줄에만 있다(가운데 날은 종일). 옛 모양(RFC 3339 때)도 그대로 받는다.
fn ev_stamp(c: &Ctx, e: &Value, key: &str) -> Option<Timestamp> {
    if let Some(t) = stamp(e, key) {
        return Some(t);
    }
    let ev = crate::events::Ev::of(e)?;
    let here = if key == "starts_at" { ev.nth == 1 } else { ev.nth == ev.of };
    let min = crate::events::clock(get(e, key)).filter(|_| here)?;
    let tz = s(e, "tz").and_then(|z| jiff::tz::TimeZone::get(z).ok()).unwrap_or_else(|| c.web.cfg.tz.clone());
    let at = ev.on.at((min / 60) as i8, (min % 60) as i8, 0, 0);
    at.to_zoned_datetime(tz).ok().map(|z| z.timestamp())
}

pub(super) fn ev_start(c: &Ctx, e: &Value) -> Option<Timestamp> {
    ev_stamp(c, e, "starts_at")
}

pub(super) fn ev_end(c: &Ctx, e: &Value) -> Option<Timestamp> {
    ev_stamp(c, e, "ends_at")
}

/// 일정 줄의 날. 여러 날 일정은 걸친 날마다 줄이 있고 그 날이 `on` 이다(`day` 는 첫날).
pub(super) fn ev_day(e: &Value) -> Option<Date> {
    day(e, "on").or_else(|| day(e, "day"))
}

pub(super) struct Ctx<'a> {
    pub(super) web: &'a Web,
    pub(super) now: ZonedDateTime,
    pub(super) today: Date,
}

impl<'a> Ctx<'a> {
    /// 지금 시각(설정의 시간대)으로 연다. 할 일 다 보기도 지금 선과 같은 줄을 그린다.
    pub(super) fn at(web: &'a Web) -> Ctx<'a> {
        let now = web.clock.now().to_zoned_datetime(web.cfg.tz.clone());
        Ctx { web, today: now.date(), now }
    }

    fn zoned(&self, t: Timestamp) -> ZonedDateTime {
        t.to_zoned_datetime(self.web.cfg.tz.clone())
    }

    pub(super) fn hm(&self, t: Timestamp) -> String {
        let z = self.zoned(t);
        words::hm(z.hour(), z.minute())
    }

    pub(super) fn who(&self, actor: Option<&str>) -> Option<Who> {
        let a = actor.filter(|a| !a.is_empty())?;
        Some(if self.web.cfg.is_owner(a) {
            Who::Me
        } else {
            let b = self.web.cfg.bot(a);
            Who::Bot { actor: a.to_owned(), name: b.name, badge: b.badge }
        })
    }

    /// 하루 안의 자리(0..=1000).
    fn spot(&self, t: Timestamp) -> Option<u16> {
        let start = self.now.start_of_day().ok()?.timestamp();
        let secs = t.since(start).ok()?.total(jiff::Unit::Second).ok()?;
        (0.0..86_400.0).contains(&secs).then(|| (secs / 86.4).round() as u16)
    }
}

/// 하루 보기(`/day`)에서 지난 줄. (때, 줄) 차례 없이 모은다. `until` 뒤의 것은 뺀다.
pub(super) fn past_rows(c: &Ctx, v: &Value, until: Option<Timestamp>) -> Vec<(Timestamp, Row)> {
    let mut out = Vec::new();
    // (항목, 누가) 가 이미 줄로 보이면 그 변경은 봇 묶음에 다시 세지 않는다
    let mut shown: HashSet<(String, String)> = HashSet::new();
    let keep = |t: Timestamp| until.is_none_or(|u| t <= u);
    for t in list(v, "done") {
        let Some(at) = stamp(t, "done_at").filter(|t| keep(*t)) else { continue };
        let mut r = Row::new(Kind::TaskDone, s(t, "title").unwrap_or(""));
        r.id = id(t);
        r.time = Some(c.hm(at));
        r.who = c.who(s(t, "done_by"));
        r.done = true;
        if let (Some(i), Some(a)) = (&r.id, s(t, "done_by")) {
            shown.insert((i.clone(), a.to_owned()));
        }
        out.push((at, r));
    }
    for (key, kind) in [("notes", Kind::Note), ("logs", Kind::Log)] {
        for n in list(v, key) {
            let Some(at) = stamp(n, "occurred_at").filter(|t| keep(*t)) else { continue };
            let mut r = Row::new(kind, s(n, "title").unwrap_or(""));
            r.id = id(n);
            r.time = Some(c.hm(at));
            r.who = c.who(s(n, "created_by"));
            if let (Some(i), Some(a)) = (&r.id, s(n, "created_by")) {
                shown.insert((i.clone(), a.to_owned()));
            }
            out.push((at, r));
        }
    }
    for e in list(v, "events") {
        // 종일 일정과 이어지는 여러 날 일정(끝날이 아닌 줄)은 지난 것에 두지 않는다
        let Some(start) = ev_start(c, e) else { continue };
        let multi = crate::events::Ev::of(e).is_some_and(|x| x.multi());
        let end = match ev_end(c, e) {
            Some(t) => t,
            None if multi => continue,
            None => start,
        };
        if !keep(end) {
            continue;
        }
        let mut r = Row::new(Kind::Event, s(e, "title").unwrap_or(""));
        r.id = id(e);
        r.time = Some(c.hm(start));
        out.push((start, r));
    }
    // 봇이 바꾼 것은 봇과 시(時)마다 한 줄로 묶는다. 사람이 한 것은 위의 끝냄·노트로 이미 보인다
    let mut by: BTreeMap<(String, i8), (Timestamp, Vec<String>)> = BTreeMap::new();
    for ch in list(v, "changes") {
        let (Some(actor), Some(at)) = (s(ch, "actor"), stamp(ch, "occurred_at").or_else(|| stamp(ch, "received_at"))) else { continue };
        if !keep(at) || c.web.cfg.is_owner(actor) || s(ch, "type") != Some("event") {
            continue;
        }
        let item = match get(ch, "item_id") {
            Some(Value::Int(n)) => n.clone(),
            _ => String::new(),
        };
        if shown.contains(&(item, actor.to_owned())) {
            continue;
        }
        let e = by.entry((actor.to_owned(), c.zoned(at).hour())).or_insert((at, Vec::new()));
        e.0 = e.0.min(at);
        e.1.push(s(ch, "title").unwrap_or("").to_owned());
    }
    for ((actor, _), (at, titles)) in by {
        let mut seen: Vec<&str> = Vec::new();
        for t in &titles {
            if !t.is_empty() && !seen.contains(&t.as_str()) {
                seen.push(t);
            }
        }
        let shown: Vec<&str> = seen.iter().take(3).copied().collect();
        let mut r = Row::new(Kind::Changes, words::clip(&shown.join(", "), 60));
        r.time = Some(c.hm(at));
        r.who = c.who(Some(&actor));
        r.meta.push(words::changed(titles.len()));
        out.push((at, r));
    }
    out
}

fn sorted(mut rows: Vec<(Timestamp, Row)>) -> Vec<Row> {
    rows.sort_by_key(|(t, _)| *t);
    rows.into_iter().map(|(_, r)| r).collect()
}

fn past(c: &Ctx, yesterday: &Value, today: &Value) -> Section {
    let mut y = sorted(past_rows(c, yesterday, None));
    let mut t = sorted(past_rows(c, today, Some(c.now.timestamp())));
    // 너무 많으면 오래된 쪽(위)을 줄인다. 지금에 가까운 것이 남는다
    let total = y.len() + t.len();
    let mut more = 0;
    if total > PAST_TOP {
        more = total - PAST_TOP;
        let cut_y = more.min(y.len());
        y.drain(..cut_y);
        t.drain(..more - cut_y);
    }
    Section {
        role: role::SEC_PAST,
        title: words::SEC_PAST,
        note: None,
        style: Style::Past,
        groups: vec![Group { label: Some(words::YESTERDAY.to_owned()), rows: y }, Group { label: Some(words::TODAY.to_owned()), rows: t }],
        empty: words::EMPTY_PAST,
        more,
        next: None,
        more_href: None,
    }
}

fn score(c: &Ctx, today: &Value) -> Score {
    let mut lanes: BTreeMap<String, Vec<u16>> = BTreeMap::new();
    let owner = c.web.cfg.owner.clone().unwrap_or_default();
    let now = c.now.timestamp();
    let mut mark = |actor: &str, at: Option<Timestamp>| {
        if let Some(p) = at.filter(|t| *t <= now).and_then(|t| c.spot(t)) {
            lanes.entry(actor.to_owned()).or_default().push(p);
        }
    };
    for ch in list(today, "changes") {
        if let Some(a) = s(ch, "actor") {
            mark(a, stamp(ch, "occurred_at").or_else(|| stamp(ch, "received_at")));
        }
    }
    let mut out: Vec<Lane> = lanes
        .into_iter()
        .filter_map(|(actor, mut marks)| {
            marks.sort_unstable();
            marks.dedup();
            Some(Lane { who: c.who(Some(&actor))?, marks })
        })
        .collect();
    // 나를 맨 위에, 봇은 많이 한 차례로
    out.sort_by_key(|l| (l.who != Who::Me, std::cmp::Reverse(l.marks.len())));
    if !owner.is_empty() && !out.iter().any(|l| l.who == Who::Me) {
        out.insert(0, Lane { who: Who::Me, marks: Vec::new() });
    }
    Score { lanes: out, now: c.spot(now).unwrap_or(0) }
}

/// 기다림: 봇이 남긴 열린 제안(`GET /proposals`). 오래된 것부터, 고르면 빠진다.
/// 「봇이 하는 중」 묶음 줄을 보이는 시간. 끝난 묶음은 이만큼 지나면 내린다.
const LIVE_KEEP_MIN: i64 = 60;

/// 봇이 하는 중. 10분 안에 쓴 묶음은 「HH:MM 시작」, 한 시간 안에 끝난 묶음은 「HH:MM 끝남」. 줄은 묶음 화면으로.
/// 무엇을 하는 중인지(단계, 남은 양)는 맡긴 일(다음 판)이 생기면 더한다.
fn live(c: &Ctx, sets: &Value) -> Section {
    let rows = match get(sets, "rows") {
        Some(Value::List(l)) => l.as_slice(),
        _ => &[],
    };
    let hm_of = |v: &Value, k: &str| -> Option<(Timestamp, String)> {
        let t: Timestamp = s(v, k)?.parse().ok()?;
        let z = t.to_zoned_datetime(c.web.cfg.tz.clone());
        Some((t, words::hm(z.hour(), z.minute())))
    };
    let edge = c.now.timestamp() - LIVE_KEEP_MIN.minutes();
    let mut on = Vec::new();
    let mut ended = Vec::new();
    for x in rows {
        if s(x, "actor").is_none_or(|a| c.web.cfg.is_owner(a)) || s(x, "reverted_at").is_some() {
            continue;
        }
        let mut r = crate::views::bots::set_row(c.web, x, c.today, PATH);
        r.acts.clear();
        r.meta.retain(|m| m != words::BOT_LIVE);
        if truthy(x, "live") {
            let Some((_, t)) = hm_of(x, "started_at") else { continue };
            r.time = Some(t.clone());
            r.meta.insert(0, words::live_since(&t));
            on.push(r);
        } else if let Some((_, t)) = hm_of(x, "last_at").filter(|(at, _)| *at >= edge) {
            r.time = Some(t.clone());
            r.meta.insert(0, words::ended_at(&t));
            ended.push(r);
        }
    }
    let mut groups = Vec::new();
    if !on.is_empty() {
        groups.push(Group { label: None, rows: on });
    }
    if !ended.is_empty() {
        groups.push(Group { label: Some(words::LIVE_ENDED.to_owned()), rows: ended });
    }
    Section {
        role: role::SEC_LIVE,
        title: words::SEC_LIVE,
        note: None,
        style: Style::List,
        groups,
        empty: words::EMPTY_LIVE,
        more: 0,
        next: None,
        more_href: None,
    }
}

fn waiting(c: &Ctx, list: &Value) -> (Section, usize) {
    let (rows, n) = crate::views::proposal::rows(c.web, list, c.today, None);
    let shown = rows.len();
    let sec = Section {
        role: role::SEC_WAITING,
        title: words::SEC_WAITING,
        note: None,
        style: Style::Ask,
        groups: vec![Group { label: None, rows }],
        empty: words::EMPTY_WAITING,
        more: n.saturating_sub(shown),
        next: None,
        more_href: None,
    };
    (sec, n)
}

/// 열린 할 일의 동작: 끝내기(줄 앞 둥근 단추)와 그만두기. 읽은 판(`v`)을 알면 함께 보내 그사이 바뀐 것을 가린다.
fn task_acts(t: &Value, tid: &str) -> Vec<Act> {
    let v = match get(t, "version") {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    };
    [("task_done", true), ("task_drop", false)]
        .into_iter()
        .filter_map(|(n, p)| Act::new(find(n), &[tid], p).map(|a| a.with("v", v.clone())))
        .collect()
}

pub(super) fn task_row(c: &Ctx, t: &Value) -> Row {
    let mut r = Row::new(Kind::Task, s(t, "title").unwrap_or(""));
    r.id = id(t);
    if let Some(tid) = &r.id {
        r.acts = task_acts(t, tid);
    }
    if let Some(d) = day(t, "day")
        && d < c.today
    {
        let days = c.today.since(d).map(|s| s.get_days()).unwrap_or(0);
        r.meta.push(words::overdue(days));
        r.flagged = true;
    }
    if s(t, "status") == Some("blocked") || truthy(t, "blocked") {
        r.meta.push(words::BLOCKED.to_owned());
        r.flagged = true;
    }
    if let Some(p) = s(t, "project").filter(|p| !p.is_empty()) {
        r.meta.push(p.to_owned());
    }
    r
}

fn within_today(c: &Ctx, today: &Value) -> Section {
    let mut rows: Vec<Row> = list(today, "open").iter().map(|t| task_row(c, t)).collect();
    rows.sort_by_key(|r| !r.flagged);
    Section {
        role: role::SEC_TODAY,
        title: words::SEC_TODAY,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty: words::EMPTY_TODAY,
        more: 0,
        next: None,
        more_href: None,
    }
}

/// 일정 줄. 시각 칸은 일정 화면 목록과 같다(`10:00`, 여러 날 일정은 `15:00~`, `~11:00`, 종일). 옛 모양(RFC 3339 때)이면 이 화면의 시각이다.
fn event_row(c: &Ctx, e: &Value) -> Row {
    let mut r = Row::new(Kind::Event, s(e, "title").unwrap_or(""));
    r.id = id(e);
    r.time = Some(match stamp(e, "starts_at") {
        Some(t) => c.hm(t),
        None => crate::events::Ev::of(e).map_or_else(|| words::ALL_DAY.to_owned(), |x| x.lead()),
    });
    r
}

fn ahead(c: &Ctx, today: &Value, agenda: &Value, todos: &Value) -> Section {
    let now = c.now.timestamp();
    let mut groups = Vec::new();
    let mut later: Vec<(Option<Timestamp>, Row)> = Vec::new();
    for e in list(today, "events") {
        // 시작한 일정은 끝날 때까지 여기 남는다(끝 시각이 없으면 시작하면 지난 것으로 간다)
        let start = ev_start(c, e);
        let multi = crate::events::Ev::of(e).is_some_and(|x| x.multi());
        let end = ev_end(c, e).or(if multi { None } else { start });
        if end.is_none_or(|t| t > now) {
            later.push((start, event_row(c, e)));
        }
    }
    later.sort_by_key(|(t, _)| *t);
    groups.push(Group { label: Some(words::LATER_TODAY.to_owned()), rows: later.into_iter().map(|(_, r)| r).collect() });

    let mut days: BTreeMap<Date, Vec<(u8, Option<Timestamp>, Row)>> = BTreeMap::new();
    for e in list(agenda, "events") {
        if let Some(d) = ev_day(e) {
            days.entry(d).or_default().push((0, ev_start(c, e), event_row(c, e)));
        }
    }
    for t in list(agenda, "tasks") {
        if let Some(d) = day(t, "day") {
            days.entry(d).or_default().push((1, None, task_row(c, t)));
        }
    }
    for (d, mut rows) in days {
        rows.sort_by_key(|(k, t, _)| (*k, *t));
        groups.push(Group { label: Some(words::day_label(d, c.today)), rows: rows.into_iter().map(|(_, _, r)| r).collect() });
    }

    let undated: Vec<&Value> = list(todos, "tasks").iter().filter(|t| matches!(get(t, "day"), None | Some(Value::Null))).collect();
    let total_undated = count(today, "undated").max(undated.len());
    groups.push(Group { label: Some(words::SOMEDAY.to_owned()), rows: undated.iter().take(SOMEDAY_TOP).map(|t| task_row(c, t)).collect() });
    Section {
        role: role::SEC_AHEAD,
        title: words::SEC_AHEAD,
        note: None,
        style: Style::List,
        groups,
        empty: words::EMPTY_AHEAD,
        more: total_undated.saturating_sub(SOMEDAY_TOP.min(undated.len())),
        next: None,
        // 「n개 더」는 할 일 다 보기의 날짜 없는 할 일로 간다
        more_href: Some(format!("{}#{}", crate::views::tasks::PATH, role::SEC_TASKS_UNDATED)),
    }
}

fn fail(e: &ApiFail) -> Doc {
    let (code, why) = e.status();
    Doc::fail(code, why, None)
}

/// 쓰고 돌아온 화면의 알림(주소의 물음 칸). 글은 코드에서만 만들고 주소의 글을 그대로 보이지 않는다.
#[derive(Default)]
pub struct Flash<'a> {
    pub did: Option<&'a str>,
    pub item: Option<&'a str>,
    pub change: Option<&'a str>,
    pub say: Option<&'a str>,
}

/// 알림으로 받는 거절 코드. 그 밖의 값은 보이지 않는다.
pub const SAY_CODES: &[&str] = &[
    "bad_form",
    "empty_text",
    "empty_title",
    "bad_day",
    "bad_time",
    "bad_range",
    "too_long",
    "pair_unknown",
    "meal_needs_slot",
    "meal_slot_unknown",
    "meal_same",
    "too_many_proposals",
    "delegate_not_built",
    "key_reused",
    "not_task",
    "not_open",
    "not_closed",
    "not_found",
    "version_conflict",
    "not_latest",
    "cannot_revert",
    "repeat_no_undo",
    "own_only",
    "set_reverted",
    "set_too_old",
    "proposal_closed",
    "proposal_stale",
    "text_moved",
    "bad_change",
    "bad_token",
    "token_scope",
    "api_down",
    "api_timeout",
    "api_refused",
    "api_broken",
];

fn digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit())
}

/// `<항목>-<판>`.
pub fn change_id(s: &str) -> Option<(&str, &str)> {
    let (i, v) = s.split_once('-')?;
    (digits(i) && digits(v)).then_some((i, v))
}

fn toast(d: &Doc, f: &Flash) -> Option<Toast> {
    toast_at(d, f, None)
}

/// 알림. `here` 는 지금 말고 다른 화면(할 일 다 보기)일 때 그 주소다: 되돌리기가 그리로 돌아오고, 끝낸 알림 글이 지난 것을 말하지 않는다.
pub(super) fn toast_at(d: &Doc, f: &Flash, here: Option<&str>) -> Option<Toast> {
    if let Some(code) = f.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    }
    let code = [
        "added",
        "added_event",
        "remembered",
        "ate",
        "done",
        "done_next",
        "dropped",
        "reverted",
        "reopened",
        "reopened_repeat",
        "seated",
        "paired",
        "accepted",
        "rejected",
        "later",
        "set_reverted",
    ]
    .into_iter()
    .find(|c| Some(*c) == f.did)?;
    let item = f.item.filter(|i| digits(i));
    // 식단 노트의 제목은 날짜뿐이라 알림에 넣지 않는다
    let title = item
        .filter(|_| code != "ate")
        .and_then(|i| d.all_rows().into_iter().find(|r| r.id.as_deref() == Some(i)))
        .map_or(String::new(), |r| r.title.clone());
    let undo = match code {
        "done" | "dropped" => f
            .change
            .and_then(change_id)
            .filter(|(i, _)| Some(*i) == item)
            .and_then(|(i, v)| Act::new(find("revert_change"), &[&format!("{i}-{v}")], false))
            .map(|a| a.with("back", here.map(str::to_owned))),
        _ => None,
    };
    let text = match (code, here) {
        ("done", Some(_)) => words::did("closed", &title),
        ("done_next", Some(_)) => words::did("closed_next", &title),
        _ => words::did(code, &title),
    };
    Some(Toast { code, text, warn: false, undo })
}

/// 지금 선 한 장: 지난 것, 지금 막대, 하루 흐름, 나를 기다리는 것, 봇이 하는 중, 오늘 안에, 앞으로.
/// 지금 화면의 본문이고, 넓은 화면에서는 항목·제안 화면이 곁에 싣는다. API 를 못 읽으면 그 거절 페이지를 준다.
pub async fn line(web: &Web, who: &Caller) -> Result<Vec<Block>, Box<Doc>> {
    let b = bearer(who, || web.cfg.owner_token());
    let now = web.clock.now().to_zoned_datetime(web.cfg.tz.clone());
    let today = now.date();
    let (Ok(yesterday), Ok(tomorrow), Ok(end)) = (today.yesterday(), today.tomorrow(), today.checked_add(AHEAD_DAYS.days())) else {
        return Err(Box::new(Doc::fail(500, "api_broken", None)));
    };
    let api = &web.api;
    let (t, y, ag, todos, open, sets) = tokio::join!(
        api.get(b.clone(), format!("/day?date={today}&changes_limit=300")),
        api.get(b.clone(), format!("/day?date={yesterday}&changes_limit=300")),
        api.get(b.clone(), format!("/agenda?from={tomorrow}&to={end}")),
        api.get(b.clone(), "/todos".to_owned()),
        api.get(b.clone(), format!("/proposals?limit={WAITING_TOP}")),
        api.get(b, format!("/sets?days=1&limit={LIVE_TOP}")),
    );
    let (t, y, ag, todos, open, sets) = match (t, y, ag, todos, open, sets) {
        (Ok(t), Ok(y), Ok(ag), Ok(todos), Ok(open), Ok(sets)) => (t, y, ag, todos, open, sets),
        (t, y, ag, todos, open, sets) => {
            let first = [t.err(), y.err(), ag.err(), todos.err(), open.err(), sets.err()].into_iter().flatten().next();
            return Err(Box::new(first.as_ref().map_or_else(|| Doc::fail(502, "api_broken", None), fail)));
        }
    };
    let c = Ctx { web, now: now.clone(), today };
    let (wait, n_wait) = waiting(&c, &open);
    let bar = NowBar {
        time: words::hm(now.hour(), now.minute()),
        date: words::date_long(today),
        at: now.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        waiting: n_wait,
    };
    Ok(vec![
        Block::Section(past(&c, &y, &t)),
        Block::NowBar(bar),
        Block::Score(score(&c, &t)),
        Block::Section(wait),
        Block::Section(live(&c, &sets)),
        Block::Section(within_today(&c, &t)),
        Block::Section(ahead(&c, &t, &ag, &todos)),
    ])
}

/// 넓은 화면에서 오른쪽 칸(기다림과 봇)으로 가는 구역.
pub fn side(b: &Block) -> bool {
    matches!(b, Block::Section(s) if s.role == role::SEC_WAITING || s.role == role::SEC_LIVE)
}

/// 맨 위 기다림 제안의 번호(넓은 화면에서 가운데에 먼저 연다).
pub fn top_waiting(blocks: &[Block]) -> Option<String> {
    blocks.iter().find_map(|b| match b {
        Block::Section(s) if s.role == role::SEC_WAITING => s.rows().find_map(|r| r.id.clone()),
        _ => None,
    })
}

pub async fn load(web: &Web, who: &Caller, flash: &Flash<'_>) -> Doc {
    let blocks = match line(web, who).await {
        Ok(b) => b,
        Err(d) => return *d,
    };
    let mut d = Doc::page(PATH, words::NOW_TITLE, Tab::Now, You::of(who));
    d.poll = Some(POLL_SECS);
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.blocks = blocks;
    // 다른 기기(맥미니)가 승인을 기다리면 사람 기기 화면에 숫자 넣는 칸
    let waiting = web.seats.waiting(web.clock.now().as_second());
    if waiting > 0 && crate::seat::can_approve(who) {
        d.blocks.insert(0, Block::Seat(SeatBox::Approve { waiting }));
    }
    d.toast = toast(&d, flash);
    d
}
