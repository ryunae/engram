//! 틀에 늘 붙는 태그(마이그레이션 128 `core.types.tags`, `core.with_type_tags`)와 노트 틀 「일기」. 시험 DB `rt_type_tags_*` 만 쓴다.

mod common;

use common::{Core, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};
use sha2::{Digest, Sha256};

#[test]
fn diary_notes_are_always_tagged_private() {
    let db = TestDb::migrated("type_tags");
    let c = Core::new(&db);
    let tmp = Tmp::new("type_tags");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);

    // 틀 목록이 태그를 준다. 정하지 않은 틀은 빈 목록이다
    assert_eq!(api.put("/type", &json!({"actor": "user", "name": "독서", "kind": "note", "props": []})).0, 200);
    let types = api.get("/types").1;
    let of = |name: &str| types.as_array().unwrap().iter().find(|t| t["name"] == name).cloned().unwrap();
    assert_eq!((of("일기")["tags"].clone(), of("독서")["tags"].clone()), (json!(["민감"]), json!([])));
    assert_eq!((of("일기")["kind"].clone(), of("일기")["props"][0]["name"].clone()), (json!("note"), json!("기분")));
    assert_eq!(c.scalar("select count(*) from core.type_events where name = '일기' and version = 1"), "1");

    // 만들 때: 태그 없이, 다른 태그와 함께, 이미 달고. 정하지 않은 틀과 틀 없는 노트는 그대로다
    let made = c.capture(
        &json!([
            {"kind": "note", "type": "일기", "title": "첫날", "body": "qxdiary 오늘 쓴 글", "props": {"기분": "평온"}},
            {"kind": "note", "type": "일기", "title": "둘째 날", "tags": ["메모"]},
            {"kind": "note", "type": "일기", "title": "셋째 날", "tags": ["민감", "메모"]},
            {"kind": "note", "type": "독서", "title": "책", "tags": ["메모"]},
            {"kind": "note", "title": "틀 없는 노트"}
        ]),
        "t1",
    );
    let tags = |n: usize| made["items"][n]["tags"].clone();
    assert_eq!(
        (tags(0), tags(1), tags(2), tags(3), tags(4)),
        (json!(["민감"]), json!(["메모", "민감"]), json!(["민감", "메모"]), json!(["메모"]), json!([]))
    );
    let id = |n: usize| made["items"][n]["id"].as_i64().unwrap();
    // 붙인 태그는 첫 변경 기록에도 남는다
    let first = format!("select changes -> 'tags' from core.item_events where item_id = {} and version = 1", id(0));
    assert_eq!(c.scalar(&first), r#"["민감"]"#);

    // 고칠 때: 태그를 떼거나 갈아도 다시 붙고, 달라진 것은 superseded 로 알린다. 태그를 건드리지 않으면 아무 일도 없다
    let put = |n: usize, v: i64, ch: engram_testkit::Value| {
        api.put("/item", &json!({"actor": "user", "id": id(n), "expected_version": v, "changes": ch})).1
    };
    let out = put(1, 1, json!({"tags": ["지식"]}));
    assert_eq!((out["item"]["tags"].clone(), out["superseded"].clone()), (json!(["지식", "민감"]), json!(["tags"])), "{out}");
    let out = put(0, 1, json!({"tags": []}));
    assert_eq!(
        (out["item"]["tags"].clone(), out["noop"].clone(), out["superseded"].clone()),
        (json!(["민감"]), json!(true), json!(["tags"])),
        "{out}"
    );
    let out = put(0, 1, json!({"body": "qxdiary 고친 글"}));
    assert_eq!((out["item"]["tags"].clone(), out["superseded"].clone()), (json!(["민감"]), json!([])), "{out}");
    let out = put(3, 1, json!({"tags": []}));
    assert_eq!((out["item"]["tags"].clone(), out["superseded"].clone()), (json!([]), json!([])), "{out}");

    // 틀을 바꿀 수 있는 것은 프로젝트다. 태그를 정한 틀로 바꾸면 붙고, 그 틀에서 나와도 남는다
    assert_eq!(api.put("/type", &json!({"actor": "user", "name": "상담", "kind": "project", "props": []})).0, 200);
    db.scalar("update core.types set tags = '{업무}' where name = '상담' returning name").unwrap();
    c.seed_projects(&["갑"]);
    let p: i64 = c.scalar("select id from core.items where kind = 'project' and title = '갑'").parse().unwrap();
    let turn = |v: i64, ch: engram_testkit::Value| {
        let out = c.update(p, v, &ch);
        (out["item"]["type"].clone(), out["item"]["tags"].clone(), out["superseded"].clone())
    };
    assert_eq!(turn(1, json!({"type": "상담"})), (json!("상담"), json!(["업무"]), json!([])));
    assert_eq!(turn(2, json!({"type": null})), (json!(null), json!(["업무"]), json!([])));

    // 바깥 문의 읽기(remote)에는 없는 글이고, 찾기에도 나오지 않는다
    let raw = format!("egt_{}", "07".repeat(32));
    let sha: String = Sha256::digest(raw.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    db.scalar(&format!("select auth.token_new('mybot', array['remote']::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    let auth = format!("Bearer {raw}");
    let get = |path: &str| api.call("GET", path, None, &[("Authorization", &auth)]);
    // 같은 원문에서 민감 글과 같이 태어난 글도 가리니, 보통 글은 따로 남긴다
    let open =
        c.capture(&json!([{"kind": "note", "title": "보통 노트", "body": "qxdiary 보통 글"}]), "t2")["items"][0]["id"].as_i64().unwrap();
    assert_eq!((get(&format!("/item?id={}", id(0))).0, get(&format!("/item?id={open}")).0), (404, 200));
    let (st, rows) = get("/find?q=qxdiary");
    let seen: Vec<i64> = rows["rows"].as_array().unwrap().iter().filter_map(|r| r["item_id"].as_i64()).collect();
    assert_eq!((st, seen), (200, vec![open]), "{rows}");
}
