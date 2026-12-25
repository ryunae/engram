//! 첫 화면 「지금 선」(읽기 전용). 위로 지난 것, 가운데 지금 막대, 아래로 나를 기다리는 것, 오늘 안에, 앞으로.
//! API 넷을 함께 부른다: `/day`(오늘, 어제), `/agenda`(내일부터 7일), `/todos`(날짜 없는 할 일), `/triage`(봇이 남긴 제안).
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
const AHEAD_DAYS: i64 = 7;
const POLL_SECS: u16 = 60;

fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(key),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    match get(v, key) {
        Some(Value::Str(x)) => Some(x.as_str()),
        _ => None,
    }
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    match get(v, key) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

fn id(v: &Value) -> Option<String> {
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

fn stamp(v: &Value, key: &str) -> Option<Timestamp> {
    s(v, key)?.parse().ok()
}

fn day(v: &Value, key: &str) -> Option<Date> {
    s(v, key)?.get(..10)?.parse().ok()
}

struct Ctx<'a> {
    web: &'a Web,
    now: ZonedDateTime,
    today: Date,
}

impl Ctx<'_> {
    fn zoned(&self, t: Timestamp) -> ZonedDateTime {
        t.to_zoned_datetime(self.web.cfg.tz.clone())
    }

    fn hm(&self, t: Timestamp) -> String {
        let z = self.zoned(t);
        words::hm(z.hour(), z.minute())
    }

    fn who(&self, actor: Option<&str>) -> Option<Who> {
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
fn past_rows(c: &Ctx, v: &Value, until: Option<Timestamp>) -> Vec<(Timestamp, Row)> {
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
        let Some(start) = stamp(e, "starts_at") else { continue };
        let end = stamp(e, "ends_at").unwrap_or(start);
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
        note: Some(words::SEC_PAST_NOTE),
        style: Style::Past,
        groups: vec![Group { label: Some(words::YESTERDAY.to_owned()), rows: y }, Group { label: Some(words::TODAY.to_owned()), rows: t }],
        empty: words::EMPTY_PAST,
        more,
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

fn waiting(c: &Ctx, triage: &Value) -> (Section, usize) {
    let all = match triage {
        Value::List(l) => l.as_slice(),
        _ => &[],
    };
    let mut rows = Vec::new();
    for p in all.iter().take(WAITING_TOP) {
        let Some(pid) = id(p) else { continue };
        let body = s(p, "body").unwrap_or("");
        // 제목이 없으면 본문 앞부분이 제목이고 본문은 다시 보이지 않는다
        let (title, body) = match s(p, "title").filter(|t| !t.is_empty()) {
            Some(t) => (t.to_owned(), Some(words::clip(body, 160)).filter(|b| !b.is_empty())),
            None => (words::clip(body, 160), None),
        };
        let mut r = Row::new(Kind::Proposal, title);
        r.body = body;
        r.who = c.who(s(p, "by"));
        r.time = stamp(p, "occurred_at").map(|t| {
            let z = c.zoned(t);
            if z.date() == c.today { words::hm(z.hour(), z.minute()) } else { words::day_label(z.date(), c.today) }
        });
        r.acts = [("accept", true), ("later", false), ("reject", false)]
            .into_iter()
            .filter_map(|(n, p)| Act::new(find(n), &[&pid], p))
            .collect();
        r.id = Some(pid);
        rows.push(r);
    }
    let n = all.len();
    let sec = Section {
        role: role::SEC_WAITING,
        title: words::SEC_WAITING,
        note: Some(words::SEC_WAITING_NOTE),
        style: Style::Ask,
        groups: vec![Group { label: None, rows }],
        empty: words::EMPTY_WAITING,
        more: n.saturating_sub(WAITING_TOP),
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

fn task_row(c: &Ctx, t: &Value) -> Row {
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
    }
}

fn event_row(c: &Ctx, e: &Value) -> Row {
    let mut r = Row::new(Kind::Event, s(e, "title").unwrap_or(""));
    r.id = id(e);
    r.time = Some(stamp(e, "starts_at").map_or_else(|| words::ALL_DAY.to_owned(), |t| c.hm(t)));
    r
}

fn ahead(c: &Ctx, today: &Value, agenda: &Value, todos: &Value) -> Section {
    let now = c.now.timestamp();
    let mut groups = Vec::new();
    let mut later: Vec<(Option<Timestamp>, Row)> = Vec::new();
    for e in list(today, "events") {
        let start = stamp(e, "starts_at");
        if start.is_none_or(|t| t > now) {
            later.push((start, event_row(c, e)));
        }
    }
    later.sort_by_key(|(t, _)| *t);
    groups.push(Group { label: Some(words::LATER_TODAY.to_owned()), rows: later.into_iter().map(|(_, r)| r).collect() });

    let mut days: BTreeMap<Date, Vec<(u8, Option<Timestamp>, Row)>> = BTreeMap::new();
    for e in list(agenda, "events") {
        if let Some(d) = day(e, "day") {
            days.entry(d).or_default().push((0, stamp(e, "starts_at"), event_row(c, e)));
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
    "not_found",
    "version_conflict",
    "not_latest",
    "cannot_revert",
    "repeat_no_undo",
    "own_only",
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
    if let Some(code) = f.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    }
    let code = ["added", "added_event", "remembered", "ate", "done", "done_next", "dropped", "reverted", "seated", "paired"]
        .into_iter()
        .find(|c| Some(*c) == f.did)?;
    let item = f.item.filter(|i| digits(i));
    // 식단 노트의 제목은 날짜뿐이라 알림에 넣지 않는다
    let title = item
        .filter(|_| code != "ate")
        .and_then(|i| d.sections().flat_map(Section::rows).find(|r| r.id.as_deref() == Some(i)))
        .map_or(String::new(), |r| r.title.clone());
    let undo = match code {
        "done" | "dropped" => f
            .change
            .and_then(change_id)
            .filter(|(i, _)| Some(*i) == item)
            .and_then(|(i, v)| Act::new(find("revert_change"), &[&format!("{i}-{v}")], false)),
        _ => None,
    };
    Some(Toast { code, text: words::did(code, &title), warn: false, undo })
}

pub async fn load(web: &Web, who: &Caller, flash: &Flash<'_>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let now = web.clock.now().to_zoned_datetime(web.cfg.tz.clone());
    let today = now.date();
    let (Ok(yesterday), Ok(tomorrow), Ok(end)) = (today.yesterday(), today.tomorrow(), today.checked_add(AHEAD_DAYS.days())) else {
        return Doc::fail(500, "api_broken", None);
    };
    let api = &web.api;
    let (t, y, ag, todos, triage) = tokio::join!(
        api.get(b.clone(), format!("/day?date={today}&changes_limit=300")),
        api.get(b.clone(), format!("/day?date={yesterday}&changes_limit=300")),
        api.get(b.clone(), format!("/agenda?from={tomorrow}&to={end}")),
        api.get(b.clone(), "/todos".to_owned()),
        api.get(b, format!("/triage?limit={WAITING_TOP}")),
    );
    let (t, y, ag, todos, triage) = match (t, y, ag, todos, triage) {
        (Ok(t), Ok(y), Ok(ag), Ok(todos), Ok(triage)) => (t, y, ag, todos, triage),
        (t, y, ag, todos, triage) => {
            let first = [t.err(), y.err(), ag.err(), todos.err(), triage.err()].into_iter().flatten().next();
            return first.as_ref().map_or_else(|| Doc::fail(502, "api_broken", None), fail);
        }
    };
    let c = Ctx { web, now: now.clone(), today };
    let (wait, n_wait) = waiting(&c, &triage);
    let bar = NowBar {
        time: words::hm(now.hour(), now.minute()),
        date: words::date_long(today),
        at: now.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        waiting: n_wait,
    };
    let mut d = Doc::page(PATH, words::NOW_TITLE, Tab::Now, You::of(who));
    d.poll = Some(POLL_SECS);
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.blocks = vec![
        Block::Section(past(&c, &y, &t)),
        Block::NowBar(bar),
        Block::Score(score(&c, &t)),
        Block::Section(wait),
        Block::Section(within_today(&c, &t)),
        Block::Section(ahead(&c, &t, &ag, &todos)),
    ];
    // 다른 기기(맥미니)가 승인을 기다리면 사람 기기 화면에 숫자 넣는 칸
    let waiting = web.seats.waiting(web.clock.now().as_second());
    if waiting > 0 && crate::seat::can_approve(who) {
        d.blocks.insert(0, Block::Seat(SeatBox::Approve { waiting }));
    }
    d.toast = toast(&d, flash);
    d
}
