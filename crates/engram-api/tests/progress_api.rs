//! `/progress`: 레벨(2026-12-12). 주인이 끝낸 일, 남긴 노트, 루틴 체크를 하나에 1씩 세고 100개마다 레벨이 하나다.
//! 저장하지 않고 읽을 때 기록에서 센다. 봇이 스스로 한 일과 작업판 일은 세지 않는다. 시험 DB 와 빈 포트만 쓴다.

mod common;

use std::fs::File;

use common::{Core, s, start_api, strs};
use engram_core::pg::{lit_opt, lit_str};
use engram_testkit::db::{TestDb, base};
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value, json};

/// 며칠 전 낮. 8일 넘게 앞이면 이번 주(월~일) 밖이다.
fn at(ago: i64, hm: &str) -> String {
    format!("{}T{hm}:00+09:00", Dt::now_kst().days(-ago).fmt("%Y-%m-%d"))
}

/// 오늘 일어난 일의 시각. 정해 둔 시를 쓰면 그 시각 전에 돌린 시험이 「미래 시각」으로 거절된다.
fn today(secs_ago: i64) -> String {
    Dt(Dt::now_kst().0 - secs_ago).fmt("%Y-%m-%dT%H:%M:%S+09:00")
}

#[test]
fn progress_api() {
    let mut c = Checks::new("progress_api");
    let db = TestDb::migrated("progress_api");
    let core = Core::new(&db);
    let tmp = Tmp::new("progress-api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let read = || api.get("/progress").1;
    let total = || read()["total"].as_i64().unwrap_or(-1);

    let (st, empty) = api.get("/progress");
    c.check_d(
        "P1 빈 DB 는 0 이고 레벨도 0",
        st == 200 && empty == json!({"total": 0, "per_level": 100, "level": 0, "into": 0, "week": 0}),
        format!("{st} {empty}"),
    );

    // 할 일은 40일 전에 만들고, 끝내는 것은 이름표와 원문(말한 쪽)을 바꿔 가며 한다
    let task = |title: &str, key: &str, props: Value| {
        let mut row = json!({"kind": "task", "title": title});
        if !props.is_null() {
            row["props"] = props;
        }
        core.capture_as(&json!([row]), key, "원문", "user", Some(&at(40, "09:00")), "mybot")["items"][0]["id"].as_i64().unwrap()
    };
    let set = |id: i64, version: i64, status: &str, actor: &str, when: &str, said: Option<(&str, &str)>| {
        core.call(&format!(
            "select core.update_item({}, {}, {}, {id}, {version}, {}::jsonb, {}, {}, {}, {})",
            lit_str(&core.host),
            core.epoch,
            lit_str(actor),
            lit_str(&json!({"status": status}).to_string()),
            lit_str(when),
            lit_opt(said.map(|x| x.0)),
            lit_opt(said.map(|_| "원문")),
            lit_str(said.map_or("user", |x| x.1))
        ))
    };
    set(task("주인이 화면에서 끝낸 일", "t1", Value::Null), 1, "done", "user", &today(9), None);
    c.check_d("P2 주인이 끝낸 일은 1 (화면에서 끝내 원문이 없어도)", total() == 1, read());
    set(task("봇에게 시켜 끝낸 일", "t2", Value::Null), 1, "done", "mybot", &at(9, "10:00"), Some(("d2", "user")));
    c.check_d("P3 봇에게 시켜 끝낸 일도 1", total() == 2, read());
    set(task("봇이 스스로 끝낸 일", "t3", Value::Null), 1, "done", "mybot", &at(9, "10:00"), Some(("d3", "bot")));
    set(task("봇이 원문 없이 끝낸 일", "t4", Value::Null), 1, "done", "mybot", &at(9, "10:00"), None);
    set(task("작업판 일", "t5", json!({"repo": "o/r"})), 1, "done", "user", &at(9, "10:00"), None);
    c.check_d("P4 봇이 스스로 끝낸 일과 작업판 일은 0", total() == 2, read());
    let again = task("끝냈다 다시 열고 또 끝낸 일", "t6", Value::Null);
    set(again, 1, "done", "user", &at(9, "10:00"), None);
    set(again, 2, "todo", "user", &at(9, "11:00"), None);
    set(again, 3, "done", "user", &at(9, "12:00"), None);
    c.check_d("P5 다시 열었다 끝내도 한 번만", total() == 3, read());

    let note = |title: &str, key: &str, said_by: &str, actor: &str, tags: &[&str]| {
        core.capture_as(&json!([{"kind": "note", "title": title, "tags": tags}]), key, "원문", said_by, Some(&at(9, "09:00")), actor)["items"][0]["id"]
            .as_i64()
            .unwrap()
    };
    let mine = note("주인이 남긴 노트", "n1", "user", "user", &[]);
    note("봇에게 시켜 남긴 노트", "n2", "user", "mybot", &[]);
    c.check_d("P6 주인이 남긴 노트와 시켜서 남긴 노트는 1씩", total() == 5, read());
    note("봇이 스스로 쓴 노트", "n3", "bot", "mybot", &[]);
    note("봇용 노트", "n4", "user", "user", &["봇용"]);
    core.update_as(mine, 1, &json!({"body": "고친 글"}), Some(&at(9, "09:30")), None, None);
    c.check_d("P7 봇이 스스로 쓴 노트, 봇용 노트, 고치기는 0", total() == 5, read());

    // 루틴: 주인이 체크한 칸만 센다. 그날 루틴 노트는 노트로 세지 않는다
    for name in ["피아노", "산책", "줄넘기"] {
        api.post("/routine", &json!({"actor": "user", "op": "add", "name": name, "days": [1, 2, 3, 4, 5, 6, 7]}));
    }
    let tick = |actor: &str, key: &str, cells: Value| {
        let day = Dt::now_kst().days(-9).fmt("%Y-%m-%d");
        api.post("/daily", &json!({"actor": actor, "type": "루틴", "day": day, "set": cells, "source_key": key, "text": "했어"})).0
    };
    // 칸 이름은 더한 차례대로 r1, r2, r3 이다
    let codes = [tick("user", "k1", json!({"r1": "했음", "r2": "했음"})), tick("mybot", "k2", json!({"r3": "했음"}))];
    c.check_d(
        "P8 루틴은 주인이 체크한 칸만 (주인 2, 봇 1 → 2)",
        codes.iter().all(|x| *x < 300) && total() == 7,
        format!("{codes:?} {}", read()),
    );
    c.check_d("P9 여기까지 오늘 것은 하나뿐이라 이번 주는 1", read()["week"] == json!(1), read());

    // 하루에 재료마다 30까지. 노트 31개씩 나흘이면 120 이 더해진다
    for ago in 11..15 {
        let rows: Vec<Value> = (0..31).map(|n| json!({"kind": "note", "title": format!("많은 날 {ago}-{n}")})).collect();
        core.capture_as(&json!(rows), &format!("many{ago}"), "원문", "user", Some(&at(ago, "09:00")), "user");
    }
    let full = read();
    c.check_d(
        "P10 하루 30 을 넘으면 30 까지만. 127 이면 레벨 1 이고 27 째",
        full == json!({"total": 127, "per_level": 100, "level": 1, "into": 27, "week": 1}),
        &full,
    );
}
