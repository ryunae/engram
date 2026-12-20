//! 최근 연 항목(`POST /recent`, `GET /recent`, `core.recent_push`·`core.recent_list`)과 나무 재료의 `recent`.
//! 번호만 서버 설정(`core.prefs` 의 `recent`)에 쌓아 기기들이 같이 본다. 시험 DB `rt_recent_*` 만 쓴다.

mod common;

use common::{Core, ids, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};

#[test]
fn recent_keeps_ids_newest_first_and_titles_come_at_read() {
    let db = TestDb::migrated("recent");
    let c = Core::new(&db);
    let tmp = Tmp::new("recent");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let one = |item: serde_json::Value, key: &str| ids(&c.capture_as(&json!([item]), key, "원문", "user", None, "user")["items"])[0];
    let (a, b) = (one(json!({"kind": "note", "title": "가 노트"}), "r1"), one(json!({"kind": "note", "title": "나 노트"}), "r2"));
    let t = one(json!({"kind": "task", "title": "할 일"}), "r3");
    let push = |who: &str, id: serde_json::Value| api.post("/recent", &json!({"actor": who, "id": id}));
    let list = || {
        let (st, out) = api.get("/recent");
        assert_eq!(st, 200, "{out}");
        out
    };
    let stored = || c.scalar("select coalesce((select value::text from core.prefs where name = 'recent'), '')");

    assert_eq!(list(), json!([]), "처음에는 비어 있다");
    for id in [a, t, b] {
        assert_eq!(push("user", json!(id)).0, 200);
    }
    assert_eq!(
        list(),
        json!([{"id": b, "kind": "note", "title": "나 노트"}, {"id": t, "kind": "task", "title": "할 일"}, {"id": a, "kind": "note", "title": "가 노트"}])
    );
    // 다시 열면 맨 앞으로 오고 두 번 들지 않는다. 맨 앞을 다시 열면 줄을 쓰지 않는다
    assert_eq!(push("user", json!(a)).0, 200);
    assert_eq!(stored(), format!("[{a}, {b}, {t}]"));
    let at = c.scalar("select updated_at from core.prefs where name = 'recent'");
    assert_eq!(push("user", json!(a)).0, 200);
    assert_eq!(c.scalar("select updated_at from core.prefs where name = 'recent'"), at);
    // 없는 번호는 버리고, 주인이 아니면 못 쓰고, 번호가 아니면 400 이다
    assert_eq!(push("user", json!(999_999)).0, 200);
    assert_eq!(push("mybot", json!(b)).1["error"], "not_owner");
    assert_eq!(push("user", json!("x")).0, 400);
    assert_eq!(stored(), format!("[{a}, {b}, {t}]"));
    // 설정에는 번호만 남는다. 다른 설정 읽기(`/prefs`)에도 번호로만 보인다
    assert_eq!(api.get("/prefs").1, json!({"recent": [a, b, t]}));

    // 취소한(휴지통) 항목은 읽을 때 빠진다. 나무 재료에는 노트만 든다
    c.update_as(b, 1, &json!({"status": "cancelled"}), None, None, None);
    assert_eq!(list(), json!([{"id": a, "kind": "note", "title": "가 노트"}, {"id": t, "kind": "task", "title": "할 일"}]));
    assert_eq!(api.get("/note_tree").1["recent"], json!([{"id": a, "kind": "note", "title": "가 노트"}]));

    // 30개까지만 둔다. 나무는 노트 7개
    let many: Vec<i64> = (0..31).map(|i| one(json!({"kind": "note", "title": format!("노트 {i}")}), &format!("m{i}"))).collect();
    for id in &many {
        assert_eq!(push("user", json!(id)).0, 200);
    }
    let kept: Vec<i64> = serde_json::from_str(&stored()).unwrap();
    assert_eq!(kept, many.iter().rev().take(30).copied().collect::<Vec<_>>());
    assert_eq!(ids(&api.get("/note_tree").1["recent"]), many.iter().rev().take(7).copied().collect::<Vec<_>>());
}
