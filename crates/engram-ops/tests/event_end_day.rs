//! 여러 날 일정(054, `end_day`). 시험 DB(`rt_event_end_day_*`)만 쓴다.
//! 쓰기 검사(끝 날짜·끝 시각), 걸친 날 조회(core.day_view·core.period_view), 하루 일정 유지, 변경 기록과 기록 지우기의 보존 열쇠를 본다.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

const S: &str = "2026-12-11";
const M: &str = "2026-12-12";
const E: &str = "2026-12-13";

fn event(title: &str, kw: Value) -> Value {
    with(&json!({"kind": "event", "title": title, "day": S}), kw)
}

fn period(c: &Core, lo: &str, hi: &str) -> Value {
    c.call(&format!("select core.period_view({}::date, {}::date, 200)", lit_str(lo), lit_str(hi)))["events"].clone()
}

/// 기간 일정 줄 가운데 이 항목의 `(on, nth, of)`. 하루 일정 줄은 `on` 이 없어 day 를 쓴다.
fn spans(rows: &Value, id: i64) -> Vec<(String, Value, Value)> {
    rows.as_array()
        .unwrap()
        .iter()
        .filter(|r| r["id"].as_i64() == Some(id))
        .map(|r| (r.get("on").unwrap_or(&r["day"]).as_str().unwrap().to_owned(), r["nth"].clone(), r["of"].clone()))
        .collect()
}

#[test]
fn event_end_day() {
    let mut ck = Checks::new("event_end_day");
    let db = TestDb::migrated("event_end_day");
    let c = Core::new(&db);

    // 12/11 15:00 시작, 12/13 11:00 끝. 하루짜리였다면 끝 시각이 시작보다 빨라 거절됐을 값이다
    let stay = c.capture(&json!([event("케니스테이", json!({"end_day": E, "starts_at": "15:00", "ends_at": "11:00"}))]), "m1", O).unwrap();
    let st = id(&stay["items"][0]);
    let days: Vec<Vec<&str>> = ["2026-12-10", S, M, E, "2026-12-14"].iter().map(|d| sections(&c.day(d), st)).collect();
    ck.check_d(
        "M1 12/11~12/13 일정은 12/11·12/12·12/13 하루 기록에 있고 12/10·12/14 에는 없다",
        stay["items"][0]["end_day"] == E && days == [vec![], vec!["events"], vec!["events"], vec!["events"], vec![]],
        format!("{days:?}"),
    );
    let mid = row(&c.day(M), "events", st);
    ck.check_d(
        "M2 가운데 날 줄은 시작 날짜·끝 날짜와 몇째 날을 함께 준다",
        mid["day"] == S && mid["end_day"] == E && mid["on"] == M && mid["nth"] == 2 && mid["of"] == 3,
        mid.to_string(),
    );
    let week = spans(&period(&c, "2026-12-07", "2026-12-13"), st);
    let tail = spans(&period(&c, M, "2026-12-31"), st);
    ck.check_d(
        "M3 기간 보기는 걸친 날마다 한 줄이고, 기간 밖 날은 내지 않는다",
        week == [(S.to_owned(), json!(1), json!(3)), (M.to_owned(), json!(2), json!(3)), (E.to_owned(), json!(3), json!(3))]
            && tail == [(M.to_owned(), json!(2), json!(3)), (E.to_owned(), json!(3), json!(3))]
            && spans(&period(&c, "2026-12-14", "2026-12-20"), st).is_empty(),
        format!("{week:?} {tail:?}"),
    );

    // 하루 일정은 모양이 그대로다
    let one = id(&c.capture(&json!([event("치과", json!({"starts_at": "10:00", "ends_at": "11:00"}))]), "m2", O).unwrap()["items"][0]);
    let p = period(&c, S, S);
    let row1 = p.as_array().unwrap().iter().find(|r| r["id"].as_i64() == Some(one)).unwrap().clone();
    let keys: Vec<&str> = row1.as_object().unwrap().keys().map(String::as_str).collect();
    let d = row(&c.day(S), "events", one);
    ck.check_d(
        "M4 끝 날짜 없는 일정은 그날만 나오고 기간 줄 칸이 예전과 같다",
        sections(&c.day(M), one).is_empty()
            && keys.len() == 5
            && ["id", "title", "day", "starts_at", "ends_at"].iter().all(|k| keys.contains(k))
            && d["end_day"].is_null()
            && d.get("nth").is_none(),
        format!("{keys:?} {d}"),
    );

    let bad = |items: Value, key: &str| reject(c.capture(&items, key, O));
    let upd = |i: i64, v: i64, ch: Value| reject(c.update(i, v, &ch, O));
    ck.check_d(
        "M5 끝 날짜가 시작보다 앞서거나, 하루 일정의 끝 시각이 시작보다 이르면 거절한다",
        bad(json!([event("거꾸로", json!({"end_day": "2026-12-10"}))]), "m3").as_deref() == Some("invalid_event_range")
            && bad(json!([event("하루 거꾸로", json!({"starts_at": "15:00", "ends_at": "11:00"}))]), "m4").as_deref()
                == Some("invalid_event_range")
            && bad(json!([event("같은 날", json!({"end_day": S, "starts_at": "15:00", "ends_at": "15:00"}))]), "m5").as_deref()
                == Some("invalid_event_range")
            && upd(st, 1, json!({"end_day": "2026-12-10"})).as_deref() == Some("invalid_event_range")
            && upd(st, 1, json!({"end_day": null})).as_deref() == Some("invalid_event_range")
            && upd(st, 1, json!({"day": "2026-12-14"})).as_deref() == Some("invalid_event_range")
            && bad(json!([{"kind": "task", "title": "할 일", "end_day": E}]), "m6").as_deref() == Some("invalid_change"),
        "",
    );
    let v1 = c.call(&format!("select core.item({st})"));
    ck.check("M6 거절된 쓰기는 아무것도 바꾸지 않는다", v1["version"] == 1 && v1["end_day"] == E);

    // 끝 날짜를 늘리고 되돌린다. 기록에는 end_day 열쇠로 남는다
    let longer = c.update(st, 1, &json!({"end_day": "2026-12-14"}), O).unwrap();
    let same = c.update(st, 2, &json!({"end_day": "2026-12-14"}), O).unwrap();
    let hist =
        c.call(&format!("select jsonb_agg(changes order by version) from core.item_events where item_id = {st} and changes ? 'end_day'"));
    ck.check_d(
        "M7 끝 날짜 바꾸기는 변경 기록에 남고, 같은 값은 바뀐 것이 없다",
        longer["item"]["end_day"] == "2026-12-14"
            && same["noop"] == true
            && hist.as_array().map(Vec::len) == Some(2)
            && hist[1] == json!({"end_day": "2026-12-14"})
            && sections(&c.day("2026-12-14"), st) == ["events"],
        hist.to_string(),
    );
    let back = c.update(st, 2, &json!({"end_day": null, "ends_at": "18:00"}), O).unwrap();
    ck.check_d(
        "M8 끝 날짜를 비우면 하루 일정이 되고 끝 시각은 다시 시작과 비교한다",
        back["item"]["end_day"].is_null() && sections(&c.day(M), st).is_empty() && sections(&c.day(S), st) == ["events"],
        back["item"].to_string(),
    );

    // 제목만 바꾸는 쓰기는 옛 값이 어긋나 있어도 지나간다(054 전 자료). 관리자로 옛 모양의 기록을 넣어 흉내 낸다
    let old = id(&c.capture(&json!([event("옛 일정", json!({"starts_at": "10:00"}))]), "m7", O).unwrap()["items"][0]);
    db.admin(&format!(
        "insert into core.item_events (item_id, version, actor, occurred_at, changes) values ({old}, 2, 'mybot', now(), '{{\"ends_at\": \"09:00:00\"}}'); \
         update core.items set version = 2 where id = {old}"
    ));
    ck.check_d(
        "M9 날짜·시각을 건드리지 않는 쓰기는 옛 어긋난 값을 다시 검사하지 않는다",
        c.update(old, 2, &json!({"title": "옛 일정 이름"}), O).is_ok() && upd(old, 3, json!({"starts_at": "08:00"})).is_none(),
        "",
    );

    // 기록 지우기는 end_day 의 마지막 줄을 남겨 지금 값을 지킨다
    let keep = id(&c.capture(&json!([event("출장", json!({"end_day": M}))]), "m8", O).unwrap()["items"][0]);
    c.update(keep, 1, &json!({"title": "출장 가기"}), O).unwrap();
    c.update(keep, 2, &json!({"end_day": E}), O).unwrap();
    c.update(keep, 3, &json!({"title": "부산 출장"}), O).unwrap();
    c.run(&format!("select kb.set_purge_open({}, {}, true)", lit_str(&c.host), c.epoch)).unwrap();
    let cleared = c.call(&format!("select core.clear_history({}, {}, 'user', {keep}, null, '기록 정리', true)", lit_str(&c.host), c.epoch));
    let after = c.call(&format!("select core.item({keep})"));
    ck.check_d(
        "M10 기록을 지워도 끝 날짜는 그대로다",
        cleared["applied"] == true && after["end_day"] == E && after["title"] == "부산 출장" && sections(&c.day(E), keep) == ["events"],
        format!("{cleared} {after}"),
    );
}
