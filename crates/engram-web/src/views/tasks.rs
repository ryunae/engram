//! 할 일 다 보기(`/tasks`). 지금 선의 「앞으로」는 날짜 없는 할 일을 다섯 개만 보이고 나머지는 수만 센다. 이 화면은 안 끝난 할 일을
//! 한 장에 다 보인다. 묶음은 옛 화면 할 일 목록과 같다: 밀린 일, 오늘, 날짜 있는 할 일(날마다), 날짜 없는 할 일, 오늘 끝낸 일.
//! API 둘을 함께 부른다: `/todos`(안 끝난 할 일, 날짜 빠른 것부터 500개까지, 날짜 없는 것은 뒤), `/day`(오늘 끝낸 일).
//! 줄은 지금 선과 같은 공용 줄이고(끝내기, 그만두기, 끝낸 일은 다시 열기) 동작 뒤에는 이 화면으로 돌아온다(`back`).
//! 500개를 넘으면 잘린 것은 날짜 없는 할 일 쪽이라 그 구역에 「n개 더」를 보인다.
//! 론도 연결이 켜져 있으면 맨 아래에 「론도가 끝낸 일」(연결의 표, `views::rondo::task_lines`)을 붙인다. 줄이 없으면 구역도 없다.

use std::collections::BTreeMap;

use engram_core::json::Value;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, Block, Doc, Group, Kind, LinkRows, Row, Section, Style, Tab, You};
use crate::guard::Caller;
use crate::role;
use crate::views::now::{self, Ctx, Flash};
use crate::words;

pub const PATH: &str = "/tasks";

/// 줄의 동작이 이 화면으로 돌아오게 한다.
fn come_back(mut r: Row) -> Row {
    r.acts = r.acts.into_iter().map(|a| a.with("back", Some(PATH.to_owned()))).collect();
    r
}

fn section(role: &'static str, title: &'static str, note: Option<&'static str>, groups: Vec<Group>, empty: &'static str) -> Section {
    Section { role, title, note, style: Style::List, groups, empty, more: 0, next: None, more_href: None }
}

fn one(rows: Vec<Row>) -> Vec<Group> {
    vec![Group { label: None, rows }]
}

/// 오늘 끝낸 일(`/day` 의 done). 끝낸 때 순서이고 줄마다 다시 열기가 있다.
fn done_rows(c: &Ctx, day: &Value) -> Vec<Row> {
    let mut rows: Vec<(Option<jiff::Timestamp>, Row)> = now::list(day, "done")
        .iter()
        .map(|t| {
            let mut r = Row::new(Kind::TaskDone, now::s(t, "title").unwrap_or(""));
            r.id = now::id(t);
            r.done = true;
            let at = now::stamp(t, "done_at");
            r.time = at.map(|a| c.hm(a));
            r.who = c.who(now::s(t, "done_by"));
            if let Some(i) = &r.id {
                r.acts = Act::new(find("task_reopen"), &[i], false).into_iter().collect();
            }
            (at, come_back(r))
        })
        .collect();
    rows.sort_by_key(|(t, _)| *t);
    rows.into_iter().map(|(_, r)| r).collect()
}

pub async fn load(web: &Web, who: &Caller, flash: &Flash<'_>, fresh: bool) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let c = Ctx::at(web);
    let (todos, day, rondo) = tokio::join!(
        web.api.get(b.clone(), "/todos".to_owned()),
        web.api.get(b, format!("/day?date={}", c.today)),
        crate::views::rondo::task_lines(web, who, fresh)
    );
    let todos = match todos {
        Ok(v) => v,
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let tasks = now::list(&todos, "tasks");
    let (mut late, mut today, mut undated) = (Vec::new(), Vec::new(), Vec::new());
    let mut ahead: BTreeMap<Date, Vec<Row>> = BTreeMap::new();
    for t in tasks {
        let r = come_back(now::task_row(&c, t));
        match now::day(t, "day") {
            Some(d) if d < c.today => late.push(r),
            Some(d) if d == c.today => today.push(r),
            Some(d) => ahead.entry(d).or_default().push(r),
            None => undated.push(r),
        }
    }
    // 오늘 안에서 막힌 일은 위로(지금 선과 같다)
    today.sort_by_key(|r| !r.flagged);
    let total = match now::get(&todos, "total") {
        Some(Value::Int(n)) => n.parse::<usize>().unwrap_or(0),
        _ => 0,
    };
    let ahead: Vec<Group> = ahead.into_iter().map(|(d, rows)| Group { label: Some(words::day_label(d, c.today)), rows }).collect();
    let mut undated = section(role::SEC_TASKS_UNDATED, words::SEC_TASKS_UNDATED, None, one(undated), words::EMPTY_TASKS_UNDATED);
    undated.more = total.saturating_sub(tasks.len());
    // 오늘 끝낸 일은 곁가지라 못 읽으면 그 구역만 빈다
    let done = day.as_ref().map(|d| done_rows(&c, d)).unwrap_or_default();
    let mut d = Doc::page(PATH, words::TASKS_TITLE, Tab::Now, You::of(who));
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.blocks = vec![
        Block::Section(section(role::SEC_TASKS_LATE, words::SEC_TASKS_LATE, None, one(late), words::EMPTY_TASKS_LATE)),
        Block::Section(section(role::SEC_TASKS_TODAY, words::SEC_TASKS_TODAY, None, one(today), words::EMPTY_TASKS_TODAY)),
        Block::Section(section(
            role::SEC_TASKS_AHEAD,
            words::SEC_TASKS_AHEAD,
            Some(words::SEC_TASKS_AHEAD_NOTE),
            ahead,
            words::EMPTY_TASKS_AHEAD,
        )),
        Block::Section(undated),
        Block::Section(section(role::SEC_TASKS_DONE, words::SEC_TASKS_DONE, None, one(done), words::EMPTY_TASKS_DONE)),
    ];
    // 프로젝트 없는 할 일만 모아 보는 인박스(옛 화면 /inbox)
    d.blocks.push(Block::Links(Box::new(LinkRows {
        role: role::TASKS_LINKS,
        label: words::INBOX_TITLE,
        rows: vec![(words::INBOX_TITLE, crate::views::inbox::PATH.to_owned())],
    })));
    // 론도가 끝낸 일(연결을 켠 뒤, 주인 화면에서만). 줄이 없으면 구역도 없다
    d.blocks.extend(rondo);
    d.toast = now::toast_at(&d, flash, Some(PATH));
    d
}
