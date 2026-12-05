//! 008 까지 적용한 시험 DB 에 옛 글자 프로젝트를 넣고 010 까지 올린 뒤,
//! 011 이 못 이은 이름에서 멈추고 별칭을 더하면 이어서 글자 칸을 지우는지, 변경 기록 줄이 프로젝트 이름을 보이는지 본다.
//!
//! 앞 번호까지만 올리기는 `common::migrate_upto` 다. 출력의 "현재 버전" 은 미리 적은 줄까지 세므로 버전은 DB 원장에서 읽는다.
//! 봇의 줄은 `engram_cli::render`, 화면은 statuspage `--calls` 의 `pages.task_groups`·`pages.day_record` 로 그린다.

mod common;

use std::collections::BTreeMap;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json, last_line};

const TASK_STATUSES: [&str; 4] = ["todo", "blocked", "done", "cancelled"];

/// 별칭으로 이은 옛 이름은 행의 이름으로 보인다.
fn renamed(v: &Value) -> Value {
    if v == "B" { json!("B 프로젝트") } else { v.clone() }
}

fn stored(c: &Core) -> (Value, Value, Value) {
    (c.rows("select * from core.items order by id"), c.rows("select * from core.item_events order by item_id, version"), c.counts())
}

fn reads(c: &Core, b_name: &str) -> Vec<(String, Value)> {
    vec![
        ("today".into(), c.call("select core.today()")),
        (D0.into(), c.day(D0)),
        (D1.into(), c.day(D1)),
        ("no project".into(), c.call("select core.no_project_page()")),
        ("projects".into(), c.call("select core.projects()")),
        ("project A".into(), c.call("select core.project('A')")),
        ("project B".into(), c.call(&format!("select core.project({})", lit_str(b_name)))),
    ]
}

/// 011 이 바꾸는 것만 옛 응답에 반영한다: project_id 는 빼고, 별칭으로 이은 이름은 행의 이름. 변경 기록은 그대로다.
fn as_after(v: &Value, key: Option<&str>) -> Value {
    if key == Some("changes") {
        return v.clone();
    }
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .filter(|(k, _)| k.as_str() != "project_id")
                .map(|(k, x)| (k.clone(), if k == "project" || k == "name" { renamed(x) } else { as_after(x, Some(k)) }))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|x| as_after(x, None)).collect()),
        _ => v.clone(),
    }
}

fn test_011_refuses_when_unmapped(c: &Core, ck: &mut Checks) {
    create_project(c, "A", &json!({})).unwrap();
    create_project(c, "B 프로젝트", &json!({})).unwrap();
    let (before, v_before) = (stored(c), version(c.db));
    let r = migrate_upto(c.db, Some(11));
    let out = stdout(&r);
    let mut names: Vec<String> = regex::Regex::new(r"'([^']*)'").unwrap().captures_iter(&out).map(|m| m[1].to_owned()).collect();
    names.sort();
    ck.check_d(
        "test_011_refuses_when_unmapped: 이름·별칭이 정확히 맞지 않는 B(후보만 있음)·C 를 모두 적고 실패, 버전 10, 행·기록 그대로",
        !r.status.success() && names == ["B", "C"] && out.contains("2개") && v_before == 10 && version(c.db) == 10 && stored(c) == before,
        out.trim().lines().rev().take(2).collect::<Vec<_>>().join(" / "),
    );
}

fn test_011_links_and_drops_column(c: &Core, ck: &mut Checks) {
    let b = id(&c.call("select core.resolve_project('B 프로젝트')"));
    add_alias(c, b, " b").unwrap();
    create_project(c, "C", &json!({})).unwrap();
    let legacy = c.rows("select id, project, version from core.items where project is not null");
    let (before, events) = (reads(c, "B"), c.counts()["events"].clone());
    let r = migrate_upto(c.db, Some(11));
    let after = reads(c, "B 프로젝트");
    let legacy_ids: Vec<String> = legacy.as_array().unwrap().iter().map(|x| x["id"].to_string()).collect();
    let linked = c.rows(&format!(
        "select i.id, p.title, i.version from core.items i join core.items p on p.id = i.project_id where i.id in ({})",
        legacy_ids.join(", ")
    ));
    let gone = c.scalar(
        "select count(*) from information_schema.columns where table_schema = 'core' and table_name = 'items' and column_name = 'project'",
    );
    let mut got: Vec<String> = linked.as_array().unwrap().iter().map(|x| format!("{} {} {}", x["id"], x["title"], x["version"])).collect();
    let mut want: Vec<String> =
        legacy.as_array().unwrap().iter().map(|x| format!("{} {} {}", x["id"], renamed(&x["project"]), x["version"])).collect();
    got.sort();
    want.sort();
    ck.check_d(
        "test_011_links_and_drops_column: 011 적용(버전 11), 옛 이름은 이름(A·C)·별칭( b → B 프로젝트)이 맞는 행에 이어지고 버전·변경 기록 그대로, 글자 칸 없음",
        r.status.success() && version(c.db) == 11 && gone == "0" && c.counts()["events"] == events && !want.is_empty() && got == want,
        last_line(&stdout(&r)),
    );
    for ((name, a), (_, bf)) in after.iter().zip(&before) {
        ck.check_d(
            format!("test_011_links_and_drops_column: {name} 응답이 이은 project_id 와 행 이름 말고는 같음"),
            as_after(a, None) == as_after(bf, None),
            name,
        );
    }
    let a = id(&c.call("select core.resolve_project('A')"));
    let page = c.call(&format!("select core.project_page({a})"));
    let by_id = |d: &Value| TASK_STATUSES.iter().map(|s| (*s, ids(&d[*s]))).collect::<BTreeMap<_, _>>();
    let project_a = &after.iter().find(|x| x.0 == "project A").unwrap().1;
    ck.check_d(
        "test_011_links_and_drops_column: 이은 옛 할 일이 프로젝트 행 페이지에 상태별로 보임",
        by_id(&page) == by_id(project_a) && by_id(&page).values().any(|v| !v.is_empty()),
        format!("{:?}", by_id(&page)),
    );
}

fn test_change_line_shows_project_name(c: &Core, ck: &mut Checks) {
    let today = c.scalar("select (now() at time zone 'Asia/Seoul')::date");
    create_project(c, "줄 프로젝트", &json!({})).unwrap();
    let t = id(
        &c.capture(&json!([{"kind": "task", "title": "줄 할 일", "project": "줄 프로젝트", "day": today}]), "line", O).unwrap()["items"][0],
    );
    c.update(t, 1, &json!({"project": null}), O).unwrap();
    let (mut lines, mut screens) = (Vec::new(), Vec::new());
    for v in views(c, &today) {
        lines.push(
            engram_cli::render::render_day(&core_value(&v), &engram_core::json::Value::Null).unwrap_or_else(|_| panic!("그리기 실패")),
        );
        screens.push(day_body(&v));
    }
    // 봇의 줄은 한 줄 글이다
    let made = regex::Regex::new(&format!(r"할 일 줄 할 일 \(id {t} \| v1\) \| [^<\n]*프로젝트 줄 프로젝트")).unwrap();
    let cleared = regex::Regex::new(&format!(r"할 일 줄 할 일 \(id {t} \| v2\) \| 프로젝트 없음(<|\n|$)")).unwrap();
    let line = regex::Regex::new(&format!(r".*id {t} \| v\d.*")).unwrap();
    // 화면은 칸 모양이다. 그 항목의 그 버전 줄에 프로젝트 이름과 「없음」이 딱지로 붙는다
    let row = |page: &str, version: i64| -> String {
        let mark = format!(r#"<span class="ref">{t} | v{version}</span>"#);
        page.split("</li>").find(|li| li.contains(&mark)).unwrap_or_default().to_owned()
    };
    let drawn = |page: &String| {
        row(page, 1).contains(r#"<span class="prop">줄 프로젝트</span>"#)
            && row(page, 2).contains(r#"<span class="prop">프로젝트 없음</span>"#)
    };
    ck.check_d(
        "test_change_line_shows_project_name: 오늘·그날 보기의 변경 기록이 봇 줄과 화면 둘 다 project_id 대신 프로젝트 이름·없음을 보임",
        lines.len() == 2
            && screens.len() == 2
            && lines.iter().all(|p| made.is_match(p) && cleared.is_match(p))
            && screens.iter().all(drawn)
            && lines.iter().chain(&screens).all(|p| !p.contains("project_id")),
        format!(
            "{} / {} / {}",
            lines.first().map(|p| line.find_iter(p).map(|m| m.as_str()).collect::<Vec<_>>().join(" / ")).unwrap_or_default(),
            screens.first().map(|p| row(p, 1)).unwrap_or_default(),
            screens.first().map(|p| row(p, 2)).unwrap_or_default()
        ),
    );
}

fn test_days_skip_project_rows(c: &Core, ck: &mut Checks) {
    let (p_day, s_day, t_day, n_day) = ("2026-02-03", "2026-02-05", "2026-02-07", "2026-02-09");
    let seeded = id(&create_project(c, "날짜 시험", &json!({"occurred_at": kst(p_day, "09:00")})).unwrap()["project"]);
    c.update(
        seeded,
        1,
        &json!({"status": "완료"}),
        Opt { at: Some(&kst(s_day, "10:00")), key: Some("days-status"), text: Some("상태 바꿈 원문"), ..O },
    )
    .unwrap();
    c.capture(&json!([{"kind": "task", "title": "날짜 할 일", "day": t_day}]), "days-task", at(&kst(t_day, "11:00"))).unwrap();
    c.capture(&json!([{"kind": "note", "title": "날짜 메모", "day": n_day}]), "days-note", at(&kst(n_day, "11:00"))).unwrap();
    let got: Vec<String> = c.call("select core.days()").as_array().unwrap().iter().map(|d| d.as_str().unwrap_or("").to_owned()).collect();
    let has = |d: &str| got.iter().any(|g| g == d);
    ck.check_d(
        "test_days_skip_project_rows: 프로젝트 행 만든 날·상태만 바꾼 날은 빠지고 할 일·메모 날은 남음",
        !has(p_day) && !has(s_day) && has(t_day) && has(n_day),
        format!("{got:?}"),
    );
    let mut sorted = got.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    let shape = regex::Regex::new(r"^\d{4}-\d\d-\d\d$").unwrap();
    ck.check_d(
        "test_days_skip_project_rows: 날짜는 YYYY-MM-DD 최신순, 빈 날 없음",
        got == sorted && got.iter().all(|d| shape.is_match(d)),
        format!("{got:?}"),
    );
    let empty: Vec<&String> = got
        .iter()
        .filter(|d| {
            let v = c.day(d);
            !["done", "open", "notes", "events", "changes"].iter().any(|k| truthy(&v[*k]))
        })
        .collect();
    ck.check_d("test_days_skip_project_rows: 나열된 날은 모두 열면 내용이 있음", empty.is_empty(), format!("{empty:?}"));
}

#[test]
fn foundation_011() {
    let mut ck = Checks::new("foundation_011");
    let db = TestDb::empty("fnd_011");
    let c = Core::new(&db);
    let upto8 = migrate_upto(&db, Some(8));
    ck.check_d("001~008 만 적용", upto8.status.success() && version(&db) == 8, last_line(&stdout(&upto8)));
    seed_legacy(&c);
    c.capture(&json!([{"kind": "task", "title": "옛 C", "project": "C", "day": D0}]), "legacy-c", at(&kst(D0, "09:10"))).unwrap();
    let upto10 = migrate_upto(&db, Some(10));
    ck.check_d("009·010 적용", upto10.status.success() && version(&db) == 10, last_line(&stdout(&upto10)));
    test_011_refuses_when_unmapped(&c, &mut ck);
    test_011_links_and_drops_column(&c, &mut ck);
    let latest = migrate_upto(&db, None);
    ck.check_d("011 다음 마이그레이션 적용", latest.status.success(), last_line(&stdout(&latest)));
    test_change_line_shows_project_name(&c, &mut ck);
    test_days_skip_project_rows(&c, &mut ck);
}
