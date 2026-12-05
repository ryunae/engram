//! `/activity?day=`: 고른 날 하루의 이름표별 한 일(2026-11-14). 날짜를 고르는 화면(/bots?day=)이 읽는다.
//! 시험 DB 와 빈 포트만 쓴다. 줄은 `/activity` 와 같고, 받은 시각(received_at)의 날로 가른다.

mod common;

use std::fs::File;

use common::{Core, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value, json};

fn day(ago: i64) -> String {
    Dt::now_kst().days(-ago).fmt("%Y-%m-%d")
}

fn group<'a>(got: &'a Value, actor: &str) -> &'a Value {
    got.as_array().and_then(|a| a.iter().find(|g| g["actor"] == json!(actor))).unwrap_or(&Value::Null)
}

fn types(g: &Value) -> Vec<String> {
    g["rows"].as_array().map_or_else(Vec::new, |r| r.iter().map(|c| c["type"].as_str().unwrap_or("").to_owned()).collect())
}

#[test]
fn activity_on_api() {
    let mut c = Checks::new("activity_on_api");
    let db = TestDb::migrated("activity_on_api");
    let core = Core::new(&db);
    let tmp = Tmp::new("activity-on-api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "other", "user"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let on = |d: &str| api.get(&format!("/activity?day={d}"));

    let (st, empty) = on(&day(0));
    c.check_d("D1 빈 DB 는 빈 목록", st == 200 && empty == json!([]), format!("{st} {empty}"));

    let note = |title: &str| json!([{"kind": "note", "title": title}]);
    let made =
        core.capture_as(&json!([{"kind": "task", "title": "봇이 받은 일", "day": day(0)}]), "a1", "일 넣어 줘", "user", None, "mybot");
    let id = made["items"][0]["id"].as_i64().unwrap();
    core.update(id, 1, &json!({"status": "done"}));
    core.capture_as(&note("봇 메모"), "a2", "봇 원문", "bot", None, "mybot");
    core.seed_projects(&["새 판"]); // 이름표 admin 으로 프로젝트를 만든다
    let doomed = core.capture_as(&note("지울 메모"), "a4", "지울 말", "bot", None, "other");

    let (st, got) = on(&day(0));
    let (mine, theirs) = (group(&got, "mybot"), group(&got, "admin"));
    c.check_d(
        "D2 그날 받은 원문과 변경을 이름표마다 묶는다. total 은 줄 수, asked 는 사용자가 시킨 줄 수다",
        st == 200
            && mine["total"] == json!(5)
            && mine["asked"] == json!(2)
            && types(mine).iter().filter(|t| *t == "document").count() == 2
            && types(mine).iter().filter(|t| *t == "event").count() == 3
            && mine["last_at"].as_str().is_some_and(|t| t.starts_with(&day(0))),
        format!("{st} {mine}"),
    );
    c.check_d(
        "D3 프로젝트를 만든 줄도 나온다(/day 의 변경 기록에는 없다)",
        theirs["rows"].as_array().is_some_and(|r| r.iter().any(|x| x["type"] == json!("event") && x["kind"] == json!("project"))),
        theirs,
    );

    let (st, purged) = api.post("/purge", &json!({"actor": "user", "document_id": doomed["document_id"], "reason": "시험", "apply": true}));
    let after = on(&day(0)).1;
    c.check_d(
        "D4 지운 기록도 원문을 넣은 이름표 아래에 나온다",
        st == 200 && group(&after, "other")["rows"].as_array().is_some_and(|r| r.iter().any(|x| x["type"] == json!("purge"))),
        format!("{st} {purged} {}", group(&after, "other")),
    );

    let one = api.get(&format!("/activity?day={}&per_actor=1", day(0))).1;
    c.check_d(
        "D5 per_actor 는 이름표마다 줄을 자르고 total 은 그대로 둔다. 가장 새 줄이 남는다",
        group(&one, "mybot")["rows"].as_array().is_some_and(|r| r.len() == 1)
            && group(&one, "mybot")["total"] == json!(5)
            && group(&one, "mybot")["rows"][0] == mine["rows"][0],
        group(&one, "mybot"),
    );

    let (st, before) = on(&day(1));
    c.check_d("D6 다른 날에는 그날 것만 나온다(어제는 비었다)", st == 200 && before == json!([]), format!("{st} {before}"));

    let seven = api.get("/activity?days=1&per_actor=200").1;
    let totals = |v: &Value| -> Vec<(String, i64)> {
        let mut t: Vec<(String, i64)> =
            v.as_array().unwrap().iter().map(|g| (g["actor"].to_string(), g["total"].as_i64().unwrap())).collect();
        t.sort();
        t
    };
    c.check_d("D7 오늘 하루는 /activity?days=1 과 이름표별 건수가 같다", totals(&after) == totals(&seven), format!("{after} / {seven}"));

    // 빈 값(`day=`)은 다른 조회처럼 칸이 없는 것으로 읽혀 최근 7일을 준다. 그래서 여기서 보지 않는다
    let bad = [
        "/activity?day=2026-13-01".to_owned(),
        "/activity?day=today".to_owned(),
        format!("/activity?day={}&actor=mybot", day(0)),
        format!("/activity?day={}&per_actor=x", day(0)),
    ];
    let codes: Vec<u16> = bad.iter().map(|p| api.get(p).0).collect();
    c.check_d("D8 날짜 꼴이 아니거나, actor 와 함께 쓰거나, per_actor 가 숫자가 아니면 400", codes == [400; 4], format!("{codes:?}"));
}
