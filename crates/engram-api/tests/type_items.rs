//! 틀 표 보기가 읽는 `GET /type/items`(`core.type_items`). 시험 DB `rt_type_items_*` 만 쓴다.

mod common;

use common::{Core, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};

#[test]
fn type_items_lists_live_items_with_props() {
    let db = TestDb::migrated("type_items");
    let c = Core::new(&db);
    let tmp = Tmp::new("type_items");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let props = json!([{"name": "state", "label": "상태", "format": "select", "options": ["읽는 중", "다 읽음"]}, {"name": "쪽", "format": "number"}]);
    assert_eq!(api.put("/type", &json!({"actor": "user", "name": "독서", "kind": "note", "props": props})).0, 200);
    let cap = c.capture(
        &json!([
            {"kind": "note", "title": "첫 책", "type": "독서", "body": "# 첫 책\n\n![표지|300](/img/7)\n\n읽는 중", "props": {"state": "읽는 중", "쪽": 120}},
            {"kind": "note", "title": "둘째 책", "type": "독서", "body": "글 먼저\n\n![뒤 그림](/img/8)", "props": {}},
            {"kind": "note", "title": "버린 책", "type": "독서", "props": {"쪽": 1}},
            {"kind": "note", "title": "틀 없는 노트"},
            {"kind": "note", "title": "줄이 이어진 책", "type": "독서", "body": "![표지](/img/9)\n읽는 중", "props": {}},
            {"kind": "note", "title": "글이 붙은 책", "type": "독서", "body": "![표지](/img/10) 글", "props": {}},
            {"kind": "note", "title": "그림뿐인 책", "type": "독서", "body": "![표지](/img/11)", "props": {}}
        ]),
        "t1",
    );
    let id = |n: usize| cap["items"][n]["id"].as_i64().unwrap();
    c.update(id(2), 1, &json!({"status": "cancelled"}));

    let (st, out) = api.get("/type/items?type=%EB%8F%85%EC%84%9C");
    assert_eq!(st, 200, "{out}");
    assert_eq!(
        (out["type"]["name"].as_str(), out["type"]["kind"].as_str(), out["type"]["props"].clone()),
        (Some("독서"), Some("note"), props.clone())
    );
    assert_eq!(out["total"], 5, "버린 항목과 다른 틀은 세지 않는다");
    let rows = out["items"].as_array().unwrap();
    let mut seen: Vec<(i64, &str, i64, &engram_testkit::Value)> = rows
        .iter()
        .map(|r| (r["id"].as_i64().unwrap(), r["title"].as_str().unwrap(), r["version"].as_i64().unwrap(), &r["props"]))
        .collect();
    seen.sort_by_key(|r| r.0);
    seen.truncate(2);
    assert_eq!(seen, vec![(id(0), "첫 책", 1, &json!({"state": "읽는 중", "쪽": 120})), (id(1), "둘째 책", 1, &json!({}))]);
    // 커버는 본문이 그림 한 장뿐인 문단으로 시작할 때만(제목 줄 바로 아래도) 그 그림 번호다. 본문 자체는 주지 않는다
    let cover = |n: usize| rows.iter().find(|r| r["id"] == id(n)).map(|r| r["cover"].clone());
    assert_eq!((cover(0), cover(1)), (Some(json!(7)), Some(json!(null))), "{out}");
    // 그림 뒤에 글이 아랫줄이나 같은 줄로 이어지면 노트 화면처럼 커버가 아니다
    assert_eq!((cover(4), cover(5), cover(6)), (Some(json!(null)), Some(json!(null)), Some(json!(11))), "{out}");
    assert!(rows.iter().all(|r| r["kind"] == "note" && r["status"] == "active" && r.get("body").is_none()), "{out}");

    assert_eq!(api.get("/type/items?type=%EB%8F%85%EC%84%9C&limit=1").1["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(api.get("/type/items?type=%EB%8F%85%EC%84%9C&limit=1").1["total"], 5);
    assert_eq!(api.get("/type/items?type=nope"), (404, json!({"error": "not_found"})));
    // 안에서만 쓰는 작업판 틀은 GET /types 처럼 없는 틀로 친다
    assert_eq!(c.scalar("select count(*) from core.types where name = core.work_frame()"), "1");
    assert_eq!(
        api.get(&format!("/type/items?type={}", common::q(&c.scalar("select core.work_frame()")))),
        (404, json!({"error": "not_found"}))
    );
    assert!(api.get("/types").1.as_array().unwrap().iter().all(|t| t["name"] != c.scalar("select core.work_frame()").as_str()));
    // 기본 보기: 정한 적 없으면 {} 이고, 정해도 틀의 판 번호와 칸은 그대로다. 모르는 보기와 없는 틀은 거절한다
    assert_eq!((out["type"]["view"].clone(), out["type"]["version"].clone()), (json!({}), json!(1)), "{out}");
    let set = |kw: engram_testkit::Value| api.post("/type/view", &kw);
    assert_eq!(set(json!({"actor": "user", "name": "독서", "view": "board", "by": "state"})), (200, json!({"ok": true})));
    let t = api.get("/type/items?type=%EB%8F%85%EC%84%9C&limit=1").1["type"].clone();
    assert_eq!((t["view"].clone(), t["version"].clone(), t["props"].clone()), (json!({"view": "board", "by": "state"}), json!(1), props));
    assert_eq!(c.scalar("select count(*) from core.type_events where name = '독서'"), "1");
    assert_eq!(set(json!({"actor": "user", "name": "독서"})).0, 200, "빈 값은 표로 되돌린다");
    assert_eq!(api.get("/type/items?type=%EB%8F%85%EC%84%9C&limit=1").1["type"]["view"], json!({"view": "", "by": ""}));
    assert_eq!(set(json!({"actor": "user", "name": "독서", "view": "nope"})), (400, json!({"error": "invalid_type"})));
    // 묶는 칸·날짜 칸은 그 보기가 받는 칸만: 보드는 고르기 칸, 달력은 날짜 칸이나 항목 날짜(.), 표·카드는 늘 빈 값
    for (view, by) in [("board", "쪽"), ("board", "없는 칸"), ("board", "."), ("cal", "state"), ("cal", "쪽")] {
        assert_eq!(
            set(json!({"actor": "user", "name": "독서", "view": view, "by": by})),
            (400, json!({"error": "invalid_type"})),
            "{view} {by}"
        );
    }
    assert_eq!(api.get("/type/items?type=%EB%8F%85%EC%84%9C&limit=1").1["type"]["view"], json!({"view": "", "by": ""}), "거절되면 그대로");
    assert_eq!(set(json!({"actor": "user", "name": "독서", "view": "cal", "by": "."})).0, 200);
    assert_eq!(api.get("/type/items?type=%EB%8F%85%EC%84%9C&limit=1").1["type"]["view"], json!({"view": "cal", "by": "."}));
    assert_eq!(set(json!({"actor": "user", "name": "독서", "view": "cards", "by": "state"})).0, 200);
    assert_eq!(api.get("/type/items?type=%EB%8F%85%EC%84%9C&limit=1").1["type"]["view"], json!({"view": "cards", "by": ""}));
    assert_eq!(set(json!({"actor": "user", "name": "nope", "view": "board"})), (404, json!({"error": "not_found"})));
    assert_eq!(set(json!({"actor": "user", "name": c.scalar("select core.work_frame()"), "view": "board"})).0, 404);
    assert_eq!(api.get("/type/items").0, 400);
    assert_eq!(api.get("/type/items?type=x&limit=a").0, 400);
}
