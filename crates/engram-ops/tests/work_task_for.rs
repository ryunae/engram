//! 봇 일 판정(068). `props`에 `repo`가 있거나 `for`가 공백을 지운 뒤에도 남아 있으면 봇 일이다.
//! 사람 할 일 화면(day_view, period_view, no_project_page)에서 빠지고, 프로젝트 화면과 작업판 목록에는 남는다.
//! 시험 DB는 `rt_work_task_for_*`(다 올린 판)와 `rt_work_task_for_up_*`(067까지)뿐이다.
//!
//! F: 068이 적용된 DB에서 화면이 사람 일만 보여 주는지.
//! U: 067까지만 올린 DB에 일을 넣고 068을 올린 뒤, 행은 그대로이고 화면만 바뀌는지.

mod common;

use std::collections::BTreeSet;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json, last_line};

const OWNER: Opt<'static> = Opt { actor: "user", ..O };

struct Made {
    human_open: i64,
    human_undated: i64,
    human_done: i64,
    human_cancelled: i64,
    for_open: i64,
    for_undated: i64,
    for_done: i64,
    for_cancelled: i64,
    repo: i64,
    blank_empty: i64,
    blank_space: i64,
    for_project: i64,
    project: i64,
    day: String,
}

fn ids_of(v: &Value) -> BTreeSet<i64> {
    ids(v).into_iter().collect()
}

fn is_work(c: &Core, id: i64) -> bool {
    c.scalar(&format!("select core.work_task({id})")) == "t"
}

fn add(c: &Core, title: &str, extra: Value, o: Opt) -> Value {
    let item = with(&json!({"kind": "task", "title": title}), extra);
    c.capture(&json!([item]), &key(), o).unwrap()["items"][0].clone()
}

fn mark(c: &Core, it: &Value, status: &str) -> i64 {
    let i = id(it);
    c.update(i, it["version"].as_i64().unwrap(), &json!({"status": status}), O).unwrap();
    i
}

/// 접수 검사는 빈 `for`를 버리므로, 칸이 남은 행은 여기서 만든다.
fn plant_for(c: &Core, id: i64, v: &str) {
    c.run(&format!("update core.items set props = props || jsonb_build_object('for', {}) where id = {id};", lit_str(v))).unwrap();
}

fn for_is(c: &Core, id: i64, v: &str) -> bool {
    c.scalar(&format!("select (props ->> 'for') = {} from core.items where id = {id}", lit_str(v))) == "t"
}

fn views(c: &Core, day: &str) -> (Value, Value, Value) {
    let day = lit_str(day);
    (
        c.call(&format!("select core.day_view({day}::date)")),
        c.call(&format!("select core.period_view({day}::date, {day}::date, 1000)")),
        c.call("select core.no_project_page()"),
    )
}

fn seed(c: &Core) -> Made {
    c.seed_projects(&["봇프로젝트"]);
    let project: i64 = c.scalar("select id::text from core.items where kind = 'project' and title = '봇프로젝트'").parse().unwrap();
    let day = c.scalar("select (now() at time zone core.tz())::date::text");
    let dated = json!({"day": day.clone()});
    let human_open = id(&add(c, "사람 오늘 일", dated.clone(), OWNER));
    let human_undated = id(&add(c, "사람 날짜 없는 일", json!({}), OWNER));
    let human_done = mark(c, &add(c, "사람 끝낸 일", json!({}), OWNER), "done");
    let human_cancelled = mark(c, &add(c, "사람 취소한 일", json!({}), OWNER), "cancelled");
    let bot = |title: &str, extra: Value| add(c, title, extra, O);
    let for_open = id(&bot("담당 오늘 일", with(&dated, json!({"props": {"for": "mybot"}}))));
    let for_undated = id(&bot("담당 날짜 없는 일", json!({"props": {"for": "mybot"}})));
    let for_done = mark(c, &bot("담당 끝낸 일", json!({"props": {"for": "mybot"}})), "done");
    let for_cancelled = mark(c, &bot("담당 취소한 일", json!({"props": {"for": "mybot"}})), "cancelled");
    let repo = id(&bot("저장소만 있는 일", json!({"props": {"repo": "o/engram"}})));
    let blank_empty = id(&bot("빈 담당", json!({})));
    let blank_space = id(&bot("공백 담당", json!({})));
    plant_for(c, blank_empty, "");
    plant_for(c, blank_space, "   ");
    let for_project = id(&bot("프로젝트의 담당 일", with(&dated, json!({"project": "봇프로젝트", "props": {"for": "mybot"}}))));
    Made {
        human_open,
        human_undated,
        human_done,
        human_cancelled,
        for_open,
        for_undated,
        for_done,
        for_cancelled,
        repo,
        blank_empty,
        blank_space,
        for_project,
        project,
        day,
    }
}

fn rows(c: &Core) -> Value {
    c.call(
        "select jsonb_build_object(\
           'docs', (select count(*) from core.documents),\
           'items', (select count(*) from core.items),\
           'events', (select count(*) from core.item_events),\
           'links', (select count(*) from core.links),\
           'body', (select coalesce(jsonb_agg(jsonb_build_object(\
              'id', i.id, 'kind', i.kind, 'title', i.title, 'body', i.body, 'props', i.props,\
              'created_by', i.created_by, 'project_id', i.project_id, 'version', i.version,\
              'status', s.status, 'day', s.day) order by i.id), '[]')\
              from core.items i join core.state_at('infinity') s on s.id = i.id))",
    )
}

fn listed(c: &Core, m: &Made) -> BTreeSet<i64> {
    let start = c.call("select core.work_start('mybot', 's1', null, 50)");
    let by_repo = c.call("select core.work_start('mybot', 's1', 'o/engram', 50)");
    let board = c.call(&format!("select core.work_view({}, null)", m.project));
    let mut ids = BTreeSet::new();
    for v in [&start, &by_repo] {
        for k in ["mine", "assigned", "ready", "check"] {
            ids.extend(ids_of(&v[k]));
        }
    }
    ids.extend(ids_of(&board["items"]));
    ids
}

/// 068 이후의 화면. 사람 일과 빈 `for`만 개인 화면에 있고, 담당·저장소 일은 작업판에 남는다.
fn expect_after(c: &Core, m: &Made, ck: &mut Checks) {
    let (day, period, inbox) = views(c, &m.day);
    let undated = ids_of(&period["undated"]);
    let people = BTreeSet::from([m.human_undated, m.blank_empty, m.blank_space]);
    ck.check(
        "F1 없는 번호는 봇 일이 아니다",
        !is_work(c, 0)
            && [&m.human_open, &m.human_undated, &m.human_done, &m.human_cancelled, &m.blank_empty, &m.blank_space]
                .iter()
                .all(|i| !is_work(c, **i)),
    );
    ck.check(
        "F2 repo 또는 비어 있지 않은 for 는 봇 일이다",
        [&m.for_open, &m.for_undated, &m.for_done, &m.for_cancelled, &m.repo, &m.for_project].iter().all(|i| is_work(c, **i)),
    );
    ck.check(
        "F3 사람 일의 created_by 는 소유자고 for 는 없다",
        c.scalar(&format!("select created_by from core.items where id = {}", m.human_undated)) == "user"
            && c.scalar(&format!("select props ->> 'for' is null from core.items where id = {}", m.human_undated)) == "t",
    );
    ck.check(
        "F4 빈 문자열과 공백만 있는 for 는 칸이 남아도 봇 일이 아니다",
        for_is(c, m.blank_empty, "") && for_is(c, m.blank_space, "   "),
    );
    ck.check_d(
        "F5 오늘 열린 일은 사람 일뿐이다",
        ids_of(&day["open"]) == BTreeSet::from([m.human_open]),
        format!("{:?}", ids_of(&day["open"])),
    );
    ck.check_d(
        "F6 오늘 끝낸 일은 사람 일뿐이다",
        ids_of(&day["done"]) == BTreeSet::from([m.human_done]),
        format!("{:?}", ids_of(&day["done"])),
    );
    ck.check_d(
        "F7 날짜 없는 일은 사람 일과 빈 for 뿐이다",
        undated == people
            && day["undated"].as_i64() == Some(people.len() as i64)
            && period["undated_total"].as_i64() == Some(people.len() as i64),
        format!("{undated:?}"),
    );
    ck.check_d(
        "F8 기간 화면의 할 일에도 담당·저장소 일이 없다",
        ids_of(&period["tasks"]) == BTreeSet::from([m.human_open, m.human_done]),
        format!("{:?}", ids_of(&period["tasks"])),
    );
    ck.check_d(
        "F9 인박스 열린 일은 사람 일과 빈 for 뿐이다",
        ids_of(&inbox["todo"]) == BTreeSet::from([m.human_open, m.human_undated, m.blank_empty, m.blank_space])
            && ids_of(&inbox["blocked"]).is_empty(),
        format!("{:?}", ids_of(&inbox["todo"])),
    );
    ck.check_d(
        "F10 인박스 끝낸 일·취소한 일에서도 담당 일이 빠지고 수도 같이 준다",
        ids_of(&inbox["done"]) == BTreeSet::from([m.human_done])
            && ids_of(&inbox["cancelled"]) == BTreeSet::from([m.human_cancelled])
            && inbox["done_total"].as_i64() == Some(1)
            && inbox["cancelled_total"].as_i64() == Some(1),
        format!(
            "done {:?} cancelled {:?} totals {} {}",
            ids_of(&inbox["done"]),
            ids_of(&inbox["cancelled"]),
            inbox["done_total"],
            inbox["cancelled_total"]
        ),
    );
    let page = c.call(&format!("select core.project_page({})", m.project));
    ck.check_d(
        "F11 프로젝트 화면에는 담당 일이 그대로 있다",
        ids_of(&page["todo"]) == BTreeSet::from([m.for_project]),
        format!("{:?}", ids_of(&page["todo"])),
    );
    let task = c.call(&format!("select to_jsonb(t) from core.work_tasks(array[{}]::bigint[]) t", m.for_undated));
    let on_board = listed(c, m);
    ck.check_d(
        "F12 작업판 목록(work_tasks, work start, work list)에는 담당 일과 저장소 일이 남는다",
        task["id"] == m.for_undated
            && task["props"]["for"] == "mybot"
            && on_board.is_superset(&BTreeSet::from([m.for_undated, m.for_open, m.for_project, m.repo])),
        format!("{on_board:?}"),
    );
}

#[test]
fn work_task_for() {
    let mut ck = Checks::new("work_task_for F");
    let db = TestDb::migrated("work_task_for");
    let c = Core::new(&db);
    expect_after(&c, &seed(&c), &mut ck);
}

#[test]
fn upgrade_068() {
    let mut ck = Checks::new("work_task_for U");
    let db = TestDb::empty("work_task_for_up");
    let up67 = migrate_upto(&db, Some(67));
    ck.check_d("U0 001~067 만 적용", up67.status.success() && version(&db) == 67, last_line(&stdout(&up67)));
    let c = Core::new(&db);
    let m = seed(&c);
    let (day, period, inbox) = views(&c, &m.day);
    let before = rows(&c);
    let item = c.call(&format!("select core.item({})", m.for_undated));
    ck.check(
        "U1 067 에서는 for 만 있는 일이 봇 일이 아니라서 사람 화면에 남는다",
        !is_work(&c, m.for_undated)
            && !is_work(&c, m.for_project)
            && is_work(&c, m.repo)
            && ids_of(&inbox["todo"]).is_superset(&BTreeSet::from([m.for_undated, m.for_open, m.repo, m.human_undated]))
            && ids_of(&inbox["done"]).contains(&m.for_done)
            && ids_of(&inbox["cancelled"]).contains(&m.for_cancelled)
            && ids_of(&day["open"]).is_superset(&BTreeSet::from([m.for_open, m.human_open]))
            && ids_of(&day["done"]).contains(&m.for_done)
            && ids_of(&period["undated"]).contains(&m.for_undated),
    );
    let up68 = migrate_upto(&db, Some(68));
    ck.check_d(
        "U2 068 만 새로 적용",
        up68.status.success() && stdout(&up68).contains("새로 적용 1개") && version(&db) == 68,
        last_line(&stdout(&up68)),
    );
    let after = rows(&c);
    ck.check_d(
        "U3 원문·항목·기록·연결의 수와 내용이 그대로다",
        after == before && c.call(&format!("select core.item({})", m.for_undated)) == item,
        &after["docs"],
    );
    expect_after(&c, &m, &mut ck);
}
