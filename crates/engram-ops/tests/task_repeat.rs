//! 반복 할 일. 할 일에 반복 규칙(`repeat`)을 두고, 끝내면(done) 다음 회차 할 일이 하나 생긴다(core.repeat_next).
//! 시험 DB(`rt_task_repeat_*`)만 쓴다. 규칙의 모양과 회차 계산은 반복 일정(event_repeat)과 같은 함수다.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

fn task(title: &str, kw: Value) -> Value {
    with(&json!({"kind": "task", "title": title}), kw)
}

/// 할 일을 만들고 `done_day` 에 끝낸 답. 2026-03-10 은 화요일이다.
fn done_on(c: &Core, key: &str, kw: Value, done_day: &str) -> (i64, Value) {
    let made = id(&c.capture(&json!([task(key, kw)]), key, at(&kst("2026-01-05", "09:00"))).unwrap()["items"][0]);
    (made, c.update(made, 1, &json!({"status": "done"}), at(&kst(done_day, "10:00"))).unwrap())
}

fn next_day(c: &Core, key: &str, kw: Value, done_day: &str) -> Value {
    done_on(c, key, kw, done_day).1["next"]["day"].clone()
}

fn tasks(c: &Core) -> String {
    c.scalar("select count(*) from core.items where kind = 'task'")
}

#[test]
fn task_repeat() {
    let mut ck = Checks::new("task_repeat");
    let db = TestDb::migrated("task_repeat");
    let c = Core::new(&db);
    c.seed_projects(&["집안일"]);
    create_project(&c, "생활", &json!({"subkind": "area"})).unwrap();

    let (first, got) = done_on(
        &c,
        "분리수거",
        json!({"day": D0, "body": "종이와 병", "tags": ["집"], "project": "집안일", "areas": ["생활"], "repeat": {"every": "week", "interval": 1}}),
        D0,
    );
    let next = c.call(&format!("select core.item({})", got["next"]["id"]));
    ck.check_d(
        "T1 끝내면 다음 회차가 생긴다: 제목·본문·태그·프로젝트·영역·규칙은 같고 날짜만 다음, 상태는 할 일",
        got["item"]["status"] == "done"
            && got["item"]["repeat"] == json!({"every": "week"})
            && got["next"]["day"] == "2026-03-17"
            && next["title"] == "분리수거"
            && next["body"] == "종이와 병"
            && next["tags"] == json!(["집"])
            && next["project"] == "집안일"
            && next["repeat"] == json!({"every": "week"})
            && next["day"] == "2026-03-17"
            && next["status"] == "todo"
            && next["assignee"].is_null()
            && next["areas"].as_array().unwrap().iter().any(|a| a["name"] == "생활" && !a["link_id"].is_null()),
        format!("{got} {next}"),
    );

    let before = tasks(&c);
    let open = c.update(first, 2, &json!({"status": "todo"}), at(&kst(D1, "09:00"))).unwrap();
    let again = c.update(first, 3, &json!({"status": "done"}), Opt { actor: "otherbot", ..at(&kst(D2, "09:00")) }).unwrap();
    ck.check_d(
        "T2 다시 열었다 끝내도(다른 봇이 끝내도) 다음 회차는 한 번만 생긴다",
        open.get("next").is_none() && again["item"]["status"] == "done" && again.get("next").is_none() && tasks(&c) == before,
        format!("{again}"),
    );

    let chained = c.update(id(&next), 1, &json!({"status": "done"}), at(&kst("2026-03-17", "09:00"))).unwrap();
    ck.check_d("T3 다음 회차를 끝내면 그다음 회차가 이어진다", chained["next"]["day"] == "2026-03-24", format!("{chained}"));

    ck.check_d(
        "T4 늦게 끝내면 지나간 회차는 건너뛰고, 일찍 끝내면 그 할 일의 날짜 다음 회차다",
        next_day(&c, "late", json!({"day": D0, "repeat": {"every": "day"}}), D2) == "2026-03-13"
            && next_day(&c, "late-week", json!({"day": "2026-03-03", "repeat": {"every": "week"}}), D2) == "2026-03-17"
            && next_day(&c, "early", json!({"day": "2026-03-17", "repeat": {"every": "week"}}), D1) == "2026-03-24",
        "",
    );
    ck.check_d(
        "T5 매주 요일·N일마다·매달 날짜(그 날이 없는 달은 건너뜀)·매년",
        next_day(&c, "days", json!({"day": D0, "repeat": {"every": "week", "days": [1, 4]}}), D0) == "2026-03-12"
            && next_day(&c, "every3", json!({"day": D0, "repeat": {"every": "day", "interval": 3}}), D0) == "2026-03-13"
            && next_day(&c, "biweek", json!({"day": D0, "repeat": {"every": "week", "interval": 2}}), D0) == "2026-03-24"
            && next_day(&c, "month31", json!({"day": "2026-01-31", "repeat": {"every": "month"}}), "2026-01-31") == "2026-03-31"
            && next_day(&c, "year", json!({"day": D0, "repeat": {"every": "year"}}), D0) == "2027-03-10",
        "",
    );
    ck.check_d(
        "T6 날짜 없는 할 일은 끝낸 날이 기준이다",
        next_day(&c, "undated", json!({"repeat": {"every": "day", "interval": 2}}), D0) == "2026-03-12"
            && next_day(&c, "undated-mon", json!({"repeat": {"every": "week", "days": [1]}}), D0) == "2026-03-16",
        "",
    );

    let before = tasks(&c);
    let (_, ended) = done_on(&c, "until", json!({"day": D0, "repeat": {"every": "week", "until": "2026-03-16"}}), D0);
    let last = next_day(&c, "until-in", json!({"day": D0, "repeat": {"every": "week", "until": "2026-03-17"}}), D0);
    let (_, plain) = done_on(&c, "plain", json!({"day": D0}), D0);
    let (dropped, _) = done_on(&c, "todrop", json!({"day": D0, "repeat": {"every": "day"}}), D0);
    let cancelled = id(&c.capture(&json!([task("cancel", json!({"repeat": {"every": "day"}}))]), "cancel", O).unwrap()["items"][0]);
    let cancel = c.update(cancelled, 1, &json!({"status": "cancelled"}), O).unwrap();
    ck.check_d(
        "T7 끝 날짜를 넘기면 더 만들지 않는다(그날까지는 만든다). 반복 없는 할 일과 취소는 다음 회차가 없다",
        ended["item"]["status"] == "done"
            && ended.get("next").is_none()
            && last == "2026-03-17"
            && plain.get("next").is_none()
            && cancel.get("next").is_none()
            // until, until-in(+다음), plain, todrop(+다음), cancel
            && tasks(&c).parse::<i64>().unwrap() == before.parse::<i64>().unwrap() + 7,
        format!("{ended} {last} {}", tasks(&c)),
    );

    let off = c.update(dropped, 2, &json!({"repeat": null}), O).unwrap();
    let bad = |kind: &str, rule: Value, key: &str| reject(c.capture(&json!([{"kind": kind, "title": "틀림", "repeat": rule}]), key, O));
    ck.check_d(
        "T8 규칙은 지울 수 있다. 뺀 날이 든 규칙, 어긋난 규칙, 노트의 규칙은 거절한다",
        off["item"]["repeat"].is_null()
            && bad("task", json!({"every": "day", "count": 0}), "b1").as_deref() == Some("invalid_change")
            && bad("task", json!({"every": "day", "skip": ["2026-03-11"]}), "b2").as_deref() == Some("invalid_change")
            && bad("task", json!({"every": "hour"}), "b3").as_deref() == Some("invalid_change")
            && bad("task", json!("매주"), "b4").as_deref() == Some("invalid_change")
            && bad("note", json!({"every": "day"}), "b5").as_deref() == Some("invalid_change"),
        format!("{off}"),
    );

    // 작업판의 끝내기(work_done)도 같은 길이다. 실행마다 다른 칸(pr·evidence·branch)은 다음 회차로 넘기지 않는다
    let board = id(&c
        .capture(
            &json!([task(
                "주간 점검",
                json!({"day": D0, "repeat": {"every": "week"},
                                       "props": {"repo": "o/weekly", "ref": "W-1", "branch": "claude/w", "pr": "https://github.com/o/weekly/pull/1"}})
            )]),
            "board",
            at(&kst(D0, "09:00")),
        )
        .unwrap()["items"][0]);
    c.call(&format!("select core.work_done({}, {}, 'mybot', 's1', {board}, '시험 통과', null, null, true)", lit_str(&c.host), c.epoch));
    let follow = c.call(&format!(
        "select core.item(i.id) from core.items i join core.documents d on d.id = i.document_id where d.source_key = 'repeat:{board}'"
    ));
    ck.check_d(
        "T9 봇이 작업판에서 끝내도 다음 회차가 생기고, 저장소·참조는 남기되 PR·증거·브랜치는 비운다",
        follow["title"] == "주간 점검"
            && follow["status"] == "todo"
            && follow["props"] == json!({"repo": "o/weekly", "ref": "W-1"})
            && follow["repeat"] == json!({"every": "week"})
            && c.call(&format!("select core.item({board})"))["props"]["evidence"] == "시험 통과",
        format!("{follow}"),
    );

    // 회차 수는 남은 횟수다. 늦게 끝내 건너뛴 회차는 세지 않고, 끝낼 때마다 하나씩 준다
    let (_, one) = done_on(&c, "count3", json!({"day": D0, "repeat": {"every": "day", "count": 3}}), D2);
    let two = c.update(id(&one["next"]), 1, &json!({"status": "done"}), at(&kst("2026-03-13", "09:00"))).unwrap();
    let three = c.update(id(&two["next"]), 1, &json!({"status": "done"}), at(&kst("2026-03-14", "09:00"))).unwrap();
    let rule_of = |v: &Value| c.call(&format!("select core.item({})", v["next"]["id"]))["repeat"].clone();
    ck.check_d(
        "T11 「3번」은 세 번 끝내면 끝난다: 다음 회차의 규칙은 2번, 1번으로 줄고 마지막을 끝내면 더 생기지 않는다",
        one["next"]["day"] == "2026-03-13"
            && rule_of(&one) == json!({"every": "day", "count": 2})
            && two["next"]["day"] == "2026-03-14"
            && rule_of(&two) == json!({"every": "day", "count": 1})
            && three["item"]["status"] == "done"
            && three.get("next").is_none(),
        format!("{one} {two} {three}"),
    );

    let day = c.day("2026-03-17");
    ck.check_d(
        "T10 할 일의 규칙은 일정처럼 펼치지 않는다: 다음 회차는 그날의 할 일 한 줄이고 일정 칸에는 없다",
        day["events"].as_array().unwrap().is_empty() && !sections(&day, id(&next)).contains(&"events"),
        format!("{:?}", sections(&day, id(&next))),
    );
}
