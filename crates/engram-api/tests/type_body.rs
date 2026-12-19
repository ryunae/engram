//! 틀의 본문 틀(`POST /type/body`, `core.set_type_body`)과 새 항목 채우기(`core.create_item`). 시험 DB `rt_type_body_*` 만 쓴다.

mod common;

use common::{Core, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};

#[test]
fn type_body_fills_new_items_without_a_body() {
    let db = TestDb::migrated("type_body");
    let c = Core::new(&db);
    let tmp = Tmp::new("type_body");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let put = |name: &str, kind: &str| api.put("/type", &json!({"actor": "user", "name": name, "kind": kind, "props": []})).0;
    assert_eq!((put("회의록", "note"), put("점검", "task")), (200, 200));
    let set = |kw: engram_testkit::Value| api.post("/type/body", &kw);
    let of = |name: &str| api.get("/types").1.as_array().unwrap().iter().find(|t| t["name"] == name).cloned().unwrap();
    assert_eq!((of("회의록")["body"].clone(), of("회의록")["version"].clone()), (json!(""), json!(1)), "정한 적 없으면 빈 글");

    let tpl = "# {{title}}\n\n{{date}} ({{weekday}}) {{time}}\n\n## 안건\n\n- {{date}} {{nope}}";
    assert_eq!(set(json!({"actor": "user", "name": "회의록", "body": tpl})), (200, json!({"ok": true})));
    // 틀 정의가 아니라 판 번호와 기록은 그대로다
    assert_eq!((of("회의록")["body"].clone(), of("회의록")["version"].clone()), (json!(tpl), json!(1)));
    assert_eq!(c.scalar("select count(*) from core.type_events where name = '회의록'"), "1");

    let at = "2026-12-19T09:05:00+09:00";
    let time = c.scalar(&format!("select to_char('{at}'::timestamptz at time zone core.tz(), 'HH24:MI')"));
    let made = c.capture_as(
        &json!([
            {"kind": "note", "type": "회의록", "title": "주간 {{date}}", "day": "2026-12-21"},
            {"kind": "note", "type": "회의록", "title": "빈 본문", "body": "", "day": "2026-12-19"},
            {"kind": "note", "type": "회의록", "title": "쓴 본문", "body": "직접 쓴 글"},
            {"kind": "note", "title": "틀 없는 노트"},
            {"kind": "task", "type": "점검", "title": "틀은 있고 본문 틀은 없음"}
        ]),
        "t1",
        "원문",
        "user",
        Some(at),
        "mybot",
    );
    let body = |n: usize| made["items"][n]["body"].as_str().unwrap().to_owned();
    // 날은 항목의 날, 제목 안의 자리 표시와 모르는 자리 표시는 그대로 남는다
    assert_eq!(body(0), format!("# 주간 {{{{date}}}}\n\n2026-12-21 (월) {time}\n\n## 안건\n\n- 2026-12-21 {{{{nope}}}}"));
    assert_eq!(body(1), format!("# 빈 본문\n\n2026-12-19 (토) {time}\n\n## 안건\n\n- 2026-12-19 {{{{nope}}}}"));
    assert_eq!((body(2).as_str(), body(3).as_str(), body(4).as_str()), ("직접 쓴 글", "", ""));
    // 채운 본문은 첫 변경 기록에도 남는다
    let id = made["items"][0]["id"].as_i64().unwrap();
    // (scalar 는 한 줄만 돌려주므로 여러 줄 본문은 DB 안에서 견준다)
    let same = |want: &str| {
        c.scalar(&format!(
            "select (e.changes ->> 'body', i.body) = ({w}, {w}) from core.item_events e join core.items i on i.id = e.item_id where i.id = {id} and e.version = 1",
            w = engram_core::pg::lit_str(want)
        ))
    };
    assert_eq!(same(&body(0)), "t");

    // 날이 없는 할 일은 만든 날로 채운다. 본문 틀을 바꿔도 이미 있는 항목은 그대로다
    assert_eq!(set(json!({"actor": "mybot", "name": "점검", "body": "{{date}} {{weekday}}"})).0, 200);
    let day = c.scalar(&format!("select to_char('{at}'::timestamptz at time zone core.tz(), 'YYYY-MM-DD')"));
    let task = c.capture_as(&json!([{"kind": "task", "type": "점검", "title": "창고"}]), "t2", "원문", "user", Some(at), "mybot");
    assert!(task["items"][0]["body"].as_str().unwrap().starts_with(&format!("{day} ")), "{task}");
    assert_eq!(set(json!({"actor": "user", "name": "회의록", "body": ""})).0, 200, "빈 글은 본문 틀을 뗀다");
    let plain = c.capture(&json!([{"kind": "note", "type": "회의록", "title": "뗀 뒤"}]), "t3");
    assert_eq!(plain["items"][0]["body"], "");
    assert_eq!(same(&body(0)), "t");

    // 거절: 글이 아닌 body, 너무 긴 글, 없는 틀, 프로젝트 틀, 작업판 틀
    assert_eq!(set(json!({"actor": "user", "name": "회의록"})).0, 400);
    assert_eq!(set(json!({"actor": "user", "name": "회의록", "body": 1})).0, 400);
    assert_eq!(set(json!({"actor": "user", "name": "회의록", "body": "가".repeat(40001)})), (400, json!({"error": "invalid_type"})));
    assert_eq!(set(json!({"actor": "user", "name": "회의록", "body": "가".repeat(40000)})).0, 200);
    assert_eq!(set(json!({"actor": "user", "name": "nope", "body": "x"})), (404, json!({"error": "not_found"})));
    assert_eq!(set(json!({"actor": "user", "name": "사람", "body": "x"})), (400, json!({"error": "invalid_type"})));
    assert_eq!(set(json!({"actor": "user", "name": c.scalar("select core.work_frame()"), "body": "x"})).0, 404);
    assert_eq!(set(json!({"actor": "nobody", "name": "회의록", "body": "x"})), (400, json!({"error": "unknown_actor"})));
}
