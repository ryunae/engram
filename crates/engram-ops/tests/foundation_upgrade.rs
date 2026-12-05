//! 001~008 만 적용한 시험 DB 에 옛 함수로 데이터를 넣고,
//! `engram-migrate` 로 009 를 올린 뒤 같은 조회가 같은지 본다.
//!
//! 앞 번호까지만 올리기는 `common::migrate_upto`(뒤 번호를 원장에 미리 적기)다.
//! 그래서 출력의 "현재 버전" 은 미리 적은 줄까지 센다. 버전은 DB 원장에서 읽는다.

mod common;

use common::*;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json, last_line};

fn reads(c: &Core) -> Vec<(String, Value)> {
    vec![
        ("today".into(), c.call("select core.today()")),
        (D0.into(), c.day(D0)),
        (D1.into(), c.day(D1)),
        ("projects".into(), c.call("select core.projects()")),
        ("project A".into(), c.call("select core.project('A')")),
        ("project none".into(), c.call(&format!("select core.project({})", engram_core::pg::lit_str("(없음)")))),
    ]
}

/// 009 가 더한 칸 project_id(옛 행은 null)만 빼서 옛 응답과 견준다.
fn without_new_project_id(after: &Value, before: Option<&Value>) -> Value {
    match (after, before) {
        (Value::Object(a), Some(Value::Object(b))) => Value::Object(
            a.iter()
                .filter(|(k, v)| !(k.as_str() == "project_id" && !b.contains_key(*k) && v.is_null()))
                .map(|(k, v)| (k.clone(), without_new_project_id(v, b.get(k))))
                .collect(),
        ),
        (Value::Array(a), Some(Value::Array(b))) if a.len() == b.len() => {
            Value::Array(a.iter().zip(b).map(|(x, y)| without_new_project_id(x, Some(y))).collect())
        }
        _ => after.clone(),
    }
}

#[test]
fn foundation_upgrade() {
    let mut ck = Checks::new("foundation_upgrade");
    let db = TestDb::empty("fnd_upgrade");
    let c = Core::new(&db);
    let upto8 = migrate_upto(&db, Some(8));
    ck.check_d("U0 001~008 만 적용", upto8.status.success() && version(&db) == 8, last_line(&stdout(&upto8)));
    let legacy = seed_legacy(&c);
    let before = reads(&c);
    let today = &before[0].1;
    ck.check_d(
        "U1 옛 데이터의 오늘 변경 기록이 상한(200)을 넘음",
        today["changes_total"].as_i64().unwrap_or(0) > today["changes"].as_array().map_or(0, Vec::len) as i64
            && today["changes"].as_array().map_or(0, Vec::len) == 200,
        &today["changes_total"],
    );

    let up = migrate_upto(&db, Some(9));
    ck.check_d(
        "U2 python -m engram.migrate 가 009 만 새로 적용",
        up.status.success() && stdout(&up).contains("새로 적용 1개") && version(&db) == 9,
        last_line(&stdout(&up)),
    );
    let after = reads(&c);
    for ((name, a), (_, b)) in after.iter().zip(&before) {
        ck.check(format!("U3 009 뒤에도 {name} 응답이 같음(더한 칸 project_id 는 null)"), without_new_project_id(a, Some(b)) == *b);
    }

    let cleared = c.update(id(&legacy), 1, &json!({"project": null}), O).unwrap();
    let row = c.rows(&format!("select project, project_id from core.items where id = {}", id(&legacy)));
    ck.check_d(
        "U4 옛 글자 프로젝트만 있는 할 일에 project null 을 주면 비워짐(noop 아님)",
        cleared["noop"] == false && cleared["item"]["project"].is_null() && row == json!([{"project": null, "project_id": null}]),
        format!("{} {row}", cleared["noop"]),
    );
    let fresh = c.capture(&json!([{"kind": "task", "title": "009 뒤 할 일", "day": D1}]), "after-009", at(&kst(D1, "11:00"))).unwrap();
    let got: Vec<(Value, Value, Value)> =
        fresh["items"].as_array().unwrap().iter().map(|i| (i["title"].clone(), i["project"].clone(), i["project_id"].clone())).collect();
    ck.check_d("U5 009 뒤에도 프로젝트 없이 남기기는 그대로", got == [(json!("009 뒤 할 일"), Value::Null, Value::Null)], &fresh);

    c.seed_projects(&["A", "B"]);
    let to20 = migrate_upto(&db, Some(20));
    let v20 = version(&db);
    c.capture(
        &json!([{"kind": "note", "title": "020 노트", "body": "020 에서 남긴 본문 ".repeat(50), "tags": ["메모"]}]),
        "before-021",
        at(&kst(D1, "12:00")),
    )
    .unwrap();
    c.update(id(&legacy), 2, &json!({"body": "할 일에 단 본문"}), at(&kst(D1, "12:30"))).unwrap();
    let to21 = migrate_upto(&db, Some(21));
    let slim = c.rows(
        "select count(*) as n, count(*) filter (where changes ? 'body') as with_body, \
         count(*) filter (where changes_slim = changes - 'body') as filled, \
         count(*) filter (where changes_slim ? 'body') as slim_body from core.item_events",
    )[0]
    .clone();
    ck.check_d(
        "U6 020 에서 021 로 올리면 옛 기록마다 changes_slim 이 changes 에서 body 만 뺀 값으로 차고 body 는 없다",
        to20.status.success()
            && v20 == 20
            && to21.status.success()
            && stdout(&to21).contains("새로 적용 1개")
            && version(&db) == 21
            && slim["with_body"].as_i64().unwrap_or(0) > 200
            && slim["filled"] == slim["n"]
            && slim["slim_body"] == 0,
        format!("{v20} {} {slim}", last_line(&stdout(&to21))),
    );
}
