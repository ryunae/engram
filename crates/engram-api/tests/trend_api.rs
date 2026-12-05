//! `/trend`: 최근 며칠의 날짜별 건수(2026-11-12). 화면의 추이 선이 읽는다. 시험 DB 와 빈 포트만 쓴다.
//! 완료와 노트는 일어난 시각(occurred_at)의 날로, 이름표별 건수는 `/activity` 처럼 받은 시각(received_at)의 날로 센다.

mod common;

use std::fs::File;

use common::{Core, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value, json};

fn day(ago: i64) -> String {
    Dt::now_kst().days(-ago).fmt("%Y-%m-%d")
}

fn at(ago: i64, hm: &str) -> String {
    format!("{}T{hm}:00+09:00", day(ago))
}

/// 오늘 일어난 일의 시각. 정해 둔 시(09:00, 11:00)를 쓰면 그 시각 전에 돌린 시험이 「미래 시각」으로 거절된다.
/// 그래서 지금에서 몇 초 전으로 잡는다. 수가 클수록 먼저 일어난 일이다.
fn today(secs_ago: i64) -> String {
    Dt(Dt::now_kst().0 - secs_ago).fmt("%Y-%m-%dT%H:%M:%S+09:00")
}

fn nums(v: &Value) -> Vec<i64> {
    v.as_array().map_or_else(Vec::new, |a| a.iter().map(|n| n.as_i64().unwrap_or(-1)).collect())
}

/// `[..., 그제, 어제, 오늘]` 의 끝 세 칸.
fn tail(v: &Value) -> Vec<i64> {
    let n = nums(v);
    n[n.len().saturating_sub(3)..].to_vec()
}

#[test]
fn trend_api() {
    let mut c = Checks::new("trend_api");
    let db = TestDb::migrated("trend_api");
    let core = Core::new(&db);
    let tmp = Tmp::new("trend-api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "other", "user"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));

    let (st, empty) = api.get("/trend");
    c.check_d(
        "T1 빈 DB 도 14일치 날짜와 0 을 준다. 날짜는 오늘로 끝난다",
        st == 200
            && empty["days"].as_array().is_some_and(|d| d.len() == 14 && d[13] == json!(day(0)) && d[0] == json!(day(13)))
            && nums(&empty["done"]) == vec![0; 14]
            && nums(&empty["notes"]) == vec![0; 14]
            && empty["by_actor"] == json!([]),
        format!("{st} {empty}"),
    );

    let note = |title: &str| json!([{"kind": "note", "title": title}]);
    core.capture_as(&note("오늘 노트"), "n0", "원문", "user", Some(&today(3)), "mybot");
    core.capture_as(&note("어제 노트 하나"), "n1a", "원문", "user", Some(&at(1, "09:00")), "mybot");
    core.capture_as(&note("어제 노트 둘"), "n1b", "원문", "user", Some(&at(1, "23:30")), "other");
    core.capture_as(&note("옛 노트"), "n20", "원문", "user", Some(&at(20, "09:00")), "mybot");
    let task = |title: &str, key: &str, props: Value| {
        let mut row = json!({"kind": "task", "title": title, "day": day(1)});
        if !props.is_null() {
            row["props"] = props;
        }
        core.capture_as(&json!([row]), key, "원문", "user", Some(&at(2, "09:00")), "mybot")["items"][0]["id"].as_i64().unwrap()
    };
    let done = |id: i64, version: i64, ago: i64| {
        core.update_as(id, version, &json!({"status": "done"}), Some(&if ago == 0 { today(2) } else { at(ago, "10:00") }), None, None)
    };
    done(task("오늘 끝낸 일", "t0", Value::Null), 1, 0);
    done(task("어제 끝낸 일", "t1", Value::Null), 1, 1);
    let back = task("끝냈다가 다시 연 일", "t2", Value::Null);
    done(back, 1, 1);
    core.update_as(back, 2, &json!({"status": "todo"}), Some(&today(1)), None, None);
    done(task("작업판 일", "t3", json!({"repo": "o/r"})), 1, 0);

    let (st, got) = api.get("/trend");
    c.check_d(
        "T2 노트는 남긴 날로 센다. 범위 밖(20일 전)은 빠진다",
        st == 200 && tail(&got["notes"]) == [0, 2, 1] && nums(&got["notes"]).iter().sum::<i64>() == 3,
        format!("{st} {}", got["notes"]),
    );
    c.check_d(
        "T3 완료는 끝낸 날로 센다. 다시 연 일과 작업판 일은 빠진다",
        tail(&got["done"]) == [0, 1, 1] && nums(&got["done"]).iter().sum::<i64>() == 2,
        &got["done"],
    );
    let acts = api.get("/activity?days=1&per_actor=1").1;
    let want: Vec<(Value, i64)> = acts.as_array().unwrap().iter().map(|g| (g["actor"].clone(), g["total"].as_i64().unwrap())).collect();
    let mut have: Vec<(Value, i64)> =
        got["by_actor"].as_array().unwrap().iter().map(|g| (g["actor"].clone(), *nums(&g["n"]).last().unwrap())).collect();
    have.sort_by_key(|x| x.0.to_string());
    let mut want_sorted = want.clone();
    want_sorted.sort_by_key(|x| x.0.to_string());
    c.check_d(
        "T4 이름표별 오늘 건수는 /activity 의 오늘 건수와 같고, 칸 수는 날짜 수와 같다",
        !want.is_empty() && have == want_sorted && got["by_actor"].as_array().unwrap().iter().all(|g| nums(&g["n"]).len() == 14),
        format!("{} / {acts}", got["by_actor"]),
    );

    let (st, three) = api.get("/trend?days=3");
    c.check_d("T5 days=3 이면 세 칸", st == 200 && nums(&three["done"]).len() == 3 && three["days"][2] == json!(day(0)), &three);
    let sizes: Vec<(u16, usize)> = ["/trend?days=x", "/trend?days=0", "/trend?days=999"]
        .iter()
        .map(|p| api.get(p))
        .map(|(st, v)| (st, nums(&v["done"]).len()))
        .collect();
    c.check_d(
        "T6 days 는 다른 조회처럼 숫자가 아니면 400, 범위 밖이면 1~62 로 맞춘다",
        sizes == [(400, 0), (200, 1), (200, 62)],
        format!("{sizes:?}"),
    );
}
