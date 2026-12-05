//! 일정별 시간대(056, `tz`). 시험 DB(`rt_event_tz_*`)만 쓴다.
//! 이름 검사, 집 시간대는 값 없음, 읽기 줄의 모양(tz 없는 줄은 예전 그대로), 반복 끝의 UTC 값, 기록 지우기의 보존 열쇠를 본다.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

const S: &str = "2026-12-01";

fn event(title: &str, kw: Value) -> Value {
    with(&json!({"kind": "event", "title": title, "day": S, "starts_at": "19:00"}), kw)
}

fn line(c: &Core, lo: &str, hi: &str, id: i64) -> Value {
    let rows = c.call(&format!("select core.period_view({}::date, {}::date, 200)", lit_str(lo), lit_str(hi)))["events"].clone();
    rows.as_array().unwrap().iter().find(|r| r["id"].as_i64() == Some(id)).unwrap().clone()
}

#[test]
fn event_tz() {
    let mut ck = Checks::new("event_tz");
    let db = TestDb::migrated("event_tz");
    let c = Core::new(&db);

    let made = c
        .capture(
            &json!([
                event("LA 저녁", json!({"tz": "America/Los_Angeles"})),
                event("서울 저녁", json!({"tz": "Asia/Seoul"})),
                event("그냥 저녁", json!({})),
            ]),
            "z1",
            O,
        )
        .unwrap();
    let (la, seoul, plain) = (id(&made["items"][0]), id(&made["items"][1]), id(&made["items"][2]));
    ck.check_d(
        "Z1 시간대는 이름 그대로 남고, 집 시간대는 값 없음으로 고쳐 둔다",
        made["items"][0]["tz"] == "America/Los_Angeles" && made["items"][1]["tz"].is_null() && made["items"][2]["tz"].is_null(),
        made["items"].to_string(),
    );

    // 날짜·시각은 벽시계 그대로다. 시간대를 달아도 그날 그 시각에 나온다
    let row_la = line(&c, S, S, la);
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    ck.check_d(
        "Z2 시간대가 있는 줄에만 tz 가 붙고, 없는 줄은 칸이 예전과 같다",
        row_la["tz"] == "America/Los_Angeles"
            && row_la["day"] == S
            && row_la["starts_at"] == "19:00:00"
            && row_la.get("until_utc").is_none()
            && keys(&line(&c, S, S, seoul)).len() == 5
            && keys(&line(&c, S, S, plain)).len() == 5
            && row(&c.day(S), "events", la)["tz"] == "America/Los_Angeles"
            && row(&c.day(S), "events", plain)["tz"].is_null(),
        format!("{row_la} {:?}", keys(&line(&c, S, S, plain))),
    );

    let bad = |tz: Value, key: &str| reject(c.capture(&json!([event("틀린 시간대", json!({"tz": tz}))]), key, O));
    ck.check_d(
        "Z3 모르는 이름·줄임말·글이 아닌 값과 일정이 아닌 항목의 시간대는 거절한다",
        [json!("Mars/Base"), json!("PST8PDT"), json!("UTC"), json!("asia/seoul"), json!(""), json!(9), json!({"name": "Asia/Tokyo"})]
            .into_iter()
            .enumerate()
            .all(|(i, tz)| bad(tz, &format!("z2-{i}")).as_deref() == Some("invalid_change"))
            && reject(c.capture(&json!([{"kind": "task", "title": "할 일", "tz": "Asia/Tokyo"}]), "z3", O)).as_deref()
                == Some("invalid_change"),
        "",
    );

    // 반복 끝(until)은 그 시간대로 그날 23:59:59 다. 12월 LA 는 UTC-8, 7월은 서머타임이라 UTC-7 이다
    let winter = c.update(la, 1, &json!({"repeat": {"every": "day", "until": "2026-12-05"}}), O).unwrap();
    let w = line(&c, S, S, la);
    let summer = id(&c
        .capture(
            &json!([event(
                "여름",
                json!({"day": "2026-07-01", "tz": "America/Los_Angeles", "repeat": {"every": "week", "until": "2026-07-31"}})
            )]),
            "z4",
            O,
        )
        .unwrap()["items"][0]);
    let s = line(&c, "2026-07-01", "2026-07-01", summer);
    let home =
        id(&c.capture(&json!([event("집 반복", json!({"repeat": {"every": "day", "until": "2026-12-05"}}))]), "z5", O).unwrap()["items"]
            [0]);
    ck.check_d(
        "Z4 시간대가 있는 반복 일정은 끝 날짜의 UTC 값을 주고, 집 시간대 일정은 주지 않는다",
        winter["item"]["tz"] == "America/Los_Angeles"
            && w["until_utc"] == "20261206T075959Z"
            && s["until_utc"] == "20260801T065959Z"
            && line(&c, S, S, home).get("until_utc").is_none()
            && line(&c, S, S, home).get("tz").is_none(),
        format!("{w} {s}"),
    );

    // 고치기: 다른 곳으로, 집으로(이름을 적어도 값 없음), 비우기
    let moved = c.update(plain, 1, &json!({"tz": "Europe/Paris"}), O).unwrap();
    let again = c.update(plain, 2, &json!({"tz": "Europe/Paris"}), O).unwrap();
    let back = c.update(plain, 2, &json!({"tz": "Asia/Seoul"}), O).unwrap();
    let cleared = c.update(la, 2, &json!({"tz": null}), O).unwrap();
    ck.check_d(
        "Z5 시간대를 바꾸고 되돌릴 수 있고, 같은 값을 다시 쓰면 바뀐 것이 없다",
        moved["item"]["tz"] == "Europe/Paris"
            && again["noop"] == true
            && back["item"]["tz"].is_null()
            && cleared["item"]["tz"].is_null()
            && cleared["item"]["starts_at"] == "19:00:00"
            && line(&c, S, S, la).get("tz").is_none(),
        format!("{} {}", moved["item"], back["item"]),
    );

    // 기록 지우기는 tz 의 마지막 줄을 남겨 시간대를 지킨다
    c.update(summer, 1, &json!({"title": "여름 2"}), O).unwrap();
    c.run(&format!("select kb.set_purge_open({}, {}, true)", lit_str(&c.host), c.epoch)).unwrap();
    let wiped = c.call(&format!("select core.clear_history({}, {}, 'user', {summer}, null, '기록 정리', true)", lit_str(&c.host), c.epoch));
    let after = c.call(&format!("select core.item({summer})"));
    ck.check_d(
        "Z6 기록을 지워도 시간대는 그대로다",
        wiped["applied"] == true && after["tz"] == "America/Los_Angeles",
        format!("{wiped} {after}"),
    );
}
