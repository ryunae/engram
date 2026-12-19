//! 반복 일정(055, `repeat`). 시험 DB(`rt_event_repeat_*`)만 쓴다.
//! 규칙 검사, 회차 펼치기(core.day_view·core.period_view), 이 날만 빼기(skip), 여러 날 반복, 한 번짜리 일정 유지, 기록 지우기의 보존 열쇠를 본다.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

/// 2026-12-01 은 화요일이다.
const S: &str = "2026-12-01";

fn event(title: &str, kw: Value) -> Value {
    with(&json!({"kind": "event", "title": title, "day": S}), kw)
}

fn period(c: &Core, lo: &str, hi: &str) -> Value {
    c.call(&format!("select core.period_view({}::date, {}::date, 200)", lit_str(lo), lit_str(hi)))["events"].clone()
}

/// 기간 일정 줄 가운데 이 항목의 그 줄의 날(`on`, 없으면 `day`).
fn days(rows: &Value, id: i64) -> Vec<String> {
    rows.as_array()
        .unwrap()
        .iter()
        .filter(|r| r["id"].as_i64() == Some(id))
        .map(|r| r.get("on").unwrap_or(&r["day"]).as_str().unwrap().to_owned())
        .collect()
}

fn starts(c: &Core, day: &str, rule: Value, lo: &str, hi: &str) -> Vec<String> {
    let got = c.call(&format!(
        "select coalesce(jsonb_agg(d), '[]') from core.event_starts({}::date, {}::jsonb, {}::date, {}::date) d",
        lit_str(day),
        lit_str(&rule.to_string()),
        lit_str(lo),
        lit_str(hi)
    ));
    got.as_array().unwrap().iter().map(|d| d.as_str().unwrap().to_owned()).collect()
}

#[test]
fn event_repeat() {
    let mut ck = Checks::new("event_repeat");
    let db = TestDb::migrated("event_repeat");
    let c = Core::new(&db);

    // 회차 계산
    ck.check_d(
        "R1 매일은 간격마다, 회차 수는 뺀 날도 센다",
        starts(&c, S, json!({"every": "day", "interval": 2, "count": 4, "skip": ["2026-12-03"]}), "2026-11-01", "2027-01-31")
            == ["2026-12-01", "2026-12-05", "2026-12-07"],
        "",
    );
    ck.check_d(
        "R2 매주는 고른 요일에(없으면 시작 요일), 간격은 월요일에 시작하는 주로 센다",
        starts(&c, S, json!({"every": "week", "days": [1, 3]}), S, "2026-12-20")
            == ["2026-12-02", "2026-12-07", "2026-12-09", "2026-12-14", "2026-12-16"]
            && starts(&c, "2026-12-02", json!({"every": "week", "interval": 2}), S, "2027-01-15")
                == ["2026-12-02", "2026-12-16", "2026-12-30", "2027-01-13"]
            && starts(&c, "2026-12-03", json!({"every": "week", "interval": 2, "days": [1, 4, 7]}), S, "2026-12-21")
                == ["2026-12-03", "2026-12-06", "2026-12-14", "2026-12-17", "2026-12-20"],
        "",
    );
    ck.check_d(
        "R3 매달·매년은 같은 날에만 오고 그 날이 없는 달·해는 건너뛴다",
        starts(&c, "2026-10-31", json!({"every": "month"}), "2026-10-01", "2027-04-30")
            == ["2026-10-31", "2026-12-31", "2027-01-31", "2027-03-31"]
            && starts(&c, "2024-02-29", json!({"every": "year"}), "2024-01-01", "2033-01-01") == ["2024-02-29", "2028-02-29", "2032-02-29"],
        "",
    );
    ck.check_d(
        "R4 끝 날짜는 그날까지, 회차 수는 기간이 뒤에서 시작해도 첫 날짜부터 센다",
        starts(&c, S, json!({"every": "week", "until": "2026-12-15"}), S, "2027-01-31") == ["2026-12-01", "2026-12-08", "2026-12-15"]
            && starts(&c, "2026-01-05", json!({"every": "week", "days": [1, 5], "count": 5}), "2026-01-15", "2026-12-31")
                == ["2026-01-16", "2026-01-19"],
        "",
    );

    // 쓰기와 펼치기. 화·목 다섯 번: 12/1, 12/3, 12/8, 12/10, 12/15
    let made = c
        .capture(
            &json!([event(
                "주간 회의",
                json!({"starts_at": "10:00", "ends_at": "11:00",
                                              "repeat": {"every": "week", "interval": 1, "days": [4, 2, 4], "count": 5}})
            )]),
            "r1",
            O,
        )
        .unwrap();
    let wk = id(&made["items"][0]);
    ck.check_d(
        "R5 규칙은 정해진 모양으로 남는다(간격 1 은 적지 않고 요일은 정렬해 하나씩)",
        made["items"][0]["repeat"] == json!({"every": "week", "days": [2, 4], "count": 5}),
        made["items"][0]["repeat"].to_string(),
    );
    let month = days(&period(&c, S, "2026-12-31"), wk);
    ck.check_d(
        "R6 기간 보기는 회차마다 한 줄이다",
        month == ["2026-12-01", "2026-12-03", "2026-12-08", "2026-12-10", "2026-12-15"],
        format!("{month:?}"),
    );
    let on = row(&c.day("2026-12-10"), "events", wk);
    let rows = period(&c, "2026-12-10", "2026-12-10");
    let line = rows.as_array().unwrap().iter().find(|r| r["id"].as_i64() == Some(wk)).unwrap().clone();
    ck.check_d(
        "R7 회차 줄은 그 회차의 날짜(day)와 첫 날짜(first)·규칙을 주고, 하루짜리면 on·nth 가 없다",
        on["day"] == "2026-12-10"
            && on["first"] == S
            && on["repeat"]["every"] == "week"
            && on.get("on").is_none()
            && line["day"] == "2026-12-10"
            && line["first"] == S
            && line.get("nth").is_none()
            && sections(&c.day("2026-12-09"), wk).is_empty()
            && sections(&c.day("2026-12-17"), wk).is_empty()
            && sections(&c.day("2026-11-24"), wk).is_empty(),
        format!("{on} {line}"),
    );

    // 한 번짜리 일정은 모양이 그대로다
    let one = id(&c.capture(&json!([event("치과", json!({"starts_at": "09:00"}))]), "r2", O).unwrap()["items"][0]);
    let p = period(&c, S, S);
    let row1 = p.as_array().unwrap().iter().find(|r| r["id"].as_i64() == Some(one)).unwrap().clone();
    let keys: Vec<&str> = row1.as_object().unwrap().keys().map(String::as_str).collect();
    ck.check_d(
        "R8 반복 없는 일정은 그날만 나오고 기간 줄 칸이 예전과 같다",
        keys.len() == 5 && days(&period(&c, S, "2026-12-31"), one) == [S] && row(&c.day(S), "events", one)["repeat"].is_null(),
        format!("{keys:?}"),
    );

    let bad = |rule: Value, key: &str| reject(c.capture(&json!([event("틀린 규칙", json!({"repeat": rule}))]), key, O));
    ck.check_d(
        "R9 모양이 어긋난 규칙과 노트의 규칙은 거절한다(할 일의 규칙은 task_repeat 가 본다)",
        [
            json!({"every": "hour"}),
            json!({"every": "week", "days": [8]}),
            json!({"every": "month", "days": [1]}),
            json!({"every": "day", "interval": 100}),
            json!({"every": "day", "count": 0}),
            json!({"every": "day", "count": 3, "until": "2027-01-01"}),
            json!({"every": "day", "until": "2026-02-30"}),
            json!({"every": "day", "skip": ["내일"]}),
            json!({"every": "day", "more": 1}),
            json!("매주"),
        ]
        .into_iter()
        .enumerate()
        .all(|(i, rule)| bad(rule, &format!("r3-{i}")).as_deref() == Some("invalid_change"))
            && reject(c.capture(&json!([{"kind": "note", "title": "노트", "repeat": {"every": "day"}}]), "r4", O)).as_deref()
                == Some("invalid_change"),
        "",
    );

    // 이 날만 빼기: 규칙의 skip 에 넣는다. 회차 수는 그대로라 뒤 회차가 늘지 않는다
    let skipped = c.update(wk, 1, &json!({"repeat": {"every": "week", "days": [2, 4], "count": 5, "skip": ["2026-12-03"]}}), O).unwrap();
    let same = c
        .update(wk, 2, &json!({"repeat": {"every": "week", "days": [4, 2], "count": 5, "skip": ["2026-12-03"], "interval": 1}}), O)
        .unwrap();
    let left = days(&period(&c, S, "2026-12-31"), wk);
    ck.check_d(
        "R10 뺀 날만 빠지고, 같은 규칙을 다시 쓰면 바뀐 것이 없다",
        skipped["item"]["repeat"]["skip"] == json!(["2026-12-03"])
            && same["noop"] == true
            && left == ["2026-12-01", "2026-12-08", "2026-12-10", "2026-12-15"]
            && sections(&c.day("2026-12-03"), wk).is_empty(),
        format!("{left:?}"),
    );

    // 여러 날 일정의 반복: 회차마다 같은 길이로 걸친다
    let trip = id(&c
        .capture(&json!([event("월간 출장", json!({"day": "2026-12-04", "end_day": "2026-12-06", "repeat": {"every": "month"}}))]), "r5", O)
        .unwrap()["items"][0]);
    let jan = period(&c, "2027-01-05", "2027-01-07");
    let mid = jan.as_array().unwrap().iter().find(|r| r["id"].as_i64() == Some(trip)).unwrap().clone();
    ck.check_d(
        "R11 여러 날 반복은 회차의 시작·끝 날짜와 몇째 날을 그 회차 기준으로 준다",
        days(&jan, trip) == ["2027-01-05", "2027-01-06"]
            && mid["day"] == "2027-01-04"
            && mid["end_day"] == "2027-01-06"
            && mid["nth"] == 2
            && mid["of"] == 3
            && mid["first"] == "2026-12-04"
            && row(&c.day("2027-01-06"), "events", trip)["nth"] == 3,
        mid.to_string(),
    );

    // 기록 지우기는 repeat 의 마지막 줄을 남겨 규칙을 지킨다
    c.update(wk, 2, &json!({"title": "주간 회의 2"}), O).unwrap();
    c.run(&format!("select kb.set_purge_open({}, {}, true)", lit_str(&c.host), c.epoch)).unwrap();
    let cleared = c.call(&format!("select core.clear_history({}, {}, 'user', {wk}, null, '기록 정리', true)", lit_str(&c.host), c.epoch));
    let after = c.call(&format!("select core.item({wk})"));
    ck.check_d(
        "R12 기록을 지워도 규칙과 뺀 날은 그대로다",
        cleared["applied"] == true && after["repeat"] == json!({"every": "week", "days": [2, 4], "count": 5, "skip": ["2026-12-03"]}),
        format!("{cleared} {after}"),
    );

    // 규칙을 비우면 한 번짜리 일정으로 돌아간다
    let back = c.update(wk, 3, &json!({"repeat": null}), O).unwrap();
    ck.check_d(
        "R13 규칙을 비우면 첫 날짜에만 나온다",
        back["item"]["repeat"].is_null() && days(&period(&c, S, "2026-12-31"), wk) == [S],
        back["item"].to_string(),
    );
}
