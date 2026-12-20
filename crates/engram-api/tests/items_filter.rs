//! `GET /items` 를 기간(from·to)과 남긴 이름표(by)로 거르기, 정렬(sort)과 not_by·project·type·area 거르기(`core.note_list`).
//! 시험 DB `rt_items_filter_*`, `rt_items_sort_*` 만 쓴다.

mod common;

use common::{Core, form, ids, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};

#[test]
fn items_filter_by_period_and_actor() {
    let db = TestDb::migrated("items_filter");
    let c = Core::new(&db);
    let tmp = Tmp::new("items_filter");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "botb", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let one = |items: serde_json::Value, key: &str, at: Option<&str>, actor: &str| {
        ids(&c.capture_as(&items, key, "원문", "user", at, actor)["items"])[0]
    };
    let a = one(json!([{"kind": "note", "title": "가 노트", "day": "2026-12-10"}]), "f1", None, "mybot");
    let b = one(json!([{"kind": "note", "title": "나 노트", "day": "2026-12-15"}]), "f2", None, "botb");
    // 그날(day)이 없으면 남긴 날로 본다
    let n = one(json!([{"kind": "note", "title": "다 노트"}]), "f3", Some("2026-12-12T10:00:00+09:00"), "botb");
    let list = |pairs: &[(&str, &str)]| {
        let mut all = vec![("kind", "note")];
        all.extend_from_slice(pairs);
        let (st, out) = api.get(&format!("/items?{}", form(&all)));
        assert_eq!(st, 200, "{pairs:?} {out}");
        let mut got = ids(&out["items"]);
        got.sort();
        assert_eq!(out["total"], got.len(), "{pairs:?}");
        got
    };
    let sorted = |mut v: Vec<i64>| {
        v.sort();
        v
    };

    assert_eq!(list(&[]), sorted(vec![a, b, n]), "거르기 없으면 그대로");
    assert_eq!(list(&[("from", "2026-12-11")]), sorted(vec![b, n]));
    assert_eq!(list(&[("to", "2026-12-12")]), sorted(vec![a, n]));
    assert_eq!(list(&[("from", "2026-12-12"), ("to", "2026-12-12")]), vec![n], "끝날 포함");
    assert_eq!(list(&[("by", "botb")]), sorted(vec![b, n]));
    assert_eq!(list(&[("by", "mybot"), ("from", "2026-12-11")]), Vec::<i64>::new());
    assert_eq!(list(&[("by", "botb"), ("to", "2026-12-13"), ("limit", "1")]), vec![n]);

    for bad in [
        "kind=note&from=2026-12-20&to=2026-12-10",
        "kind=note&from=12-10",
        "kind=note&to=2026-02-30",
        "kind=log&by=%20",
        "kind=all&q=%EB%85%B8%ED%8A%B8&from=2026-12-01",
    ] {
        assert_eq!(api.get(&format!("/items?{bad}")).0, 400, "{bad}");
    }
}

#[test]
fn items_sort_and_filter_by_not_by_project_type_area() {
    let db = TestDb::migrated("items_sort");
    let c = Core::new(&db);
    let tmp = Tmp::new("items_sort");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "botb", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    c.seed_projects(&["가게"]);
    let shop: i64 = c.scalar("select id from core.items where kind = 'project' and title = '가게'").parse().unwrap();
    let (st, out) = api.post("/project", &json!({"actor": "mybot", "name": "집안일", "source_key": "a1", "subkind": "area"}));
    assert!(st == 200 || st == 201, "{out}");
    let home = out["project"]["id"].as_i64().unwrap();
    assert_eq!(api.put("/type", &json!({"actor": "user", "name": "레시피", "kind": "note", "props": []})).0, 200);
    let one = |item: serde_json::Value, key: &str, at: &str, actor: &str| {
        ids(&c.capture_as(&json!([item]), key, "원문", "user", Some(at), actor)["items"])[0]
    };
    let t1 = one(json!({"kind": "note", "title": "다 제목", "project": "가게"}), "s1", "2026-12-10T10:00:00+09:00", "user");
    let t2 = one(json!({"kind": "note", "title": "가 제목", "type": "레시피", "props": {}}), "s2", "2026-12-11T10:00:00+09:00", "mybot");
    let t3 = one(json!({"kind": "note", "title": "나 제목"}), "s3", "2026-12-12T10:00:00+09:00", "botb");
    // 고친 때: t1 을 가장 나중에 고친다. 연결: t2 가 둘, 나머지는 하나씩. 영역 붙이기는 연결 수에 안 든다
    c.update_as(t1, 1, &json!({"body": "고친 글"}), Some("2026-12-15T10:00:00+09:00"), None, None);
    for (f, to, kind) in [(t2, t3, "related"), (t2, t1, "related"), (t2, home, "area")] {
        let (st, out) = api.post("/link", &json!({"actor": "mybot", "from": f, "to": to, "kind": kind}));
        assert!(st == 200 || st == 201, "{kind} {out}");
    }
    let get = |pairs: &[(&str, &str)]| {
        let mut all = vec![("kind", "note")];
        all.extend_from_slice(pairs);
        let (st, out) = api.get(&format!("/items?{}", form(&all)));
        assert_eq!(st, 200, "{pairs:?} {out}");
        assert_eq!(out["total"], out["items"].as_array().unwrap().len(), "{pairs:?}");
        out
    };
    let list = |pairs: &[(&str, &str)]| ids(&get(pairs)["items"]);

    assert_eq!(list(&[]), vec![t3, t2, t1], "기본은 남긴 때");
    assert_eq!(list(&[("sort", "made")]), vec![t3, t2, t1]);
    assert_eq!(list(&[("sort", "title")]), vec![t2, t3, t1]);
    assert_eq!(list(&[("sort", "edited")]), vec![t1, t3, t2]);
    assert_eq!(list(&[("sort", "links")]), vec![t2, t3, t1], "같은 수면 남긴 때");
    assert_eq!(list(&[("sort", "title"), ("q", "제목")]), vec![t2, t3, t1], "정렬을 주면 찾을 때도 그 순서");
    assert_eq!(ids(&api.get("/items?kind=note&sort=title&limit=1&offset=1").1["items"]), vec![t3], "이어 받기도 같은 순서");
    // 정렬에 쓴 값은 그 정렬일 때만 줄에 실린다
    let (by_links, by_edit, plain) = (get(&[("sort", "links")]), get(&[("sort", "edited")]), get(&[]));
    assert_eq!((by_links["items"][0]["links"].clone(), by_links["items"][1]["links"].clone()), (json!(2), json!(1)));
    assert!(by_edit["items"][0]["edited_at"].as_str().is_some_and(|t| t.starts_with("2026-12-15")), "{by_edit}");
    assert!(plain["items"][0].get("links").is_none() && plain["items"][0].get("edited_at").is_none(), "{plain}");

    assert_eq!(list(&[("not_by", "user")]), vec![t3, t2], "주인 이름표가 아닌 것 = 봇 글 전체");
    assert_eq!(list(&[("project", &shop.to_string())]), vec![t1]);
    assert_eq!(list(&[("type", "레시피")]), vec![t2]);
    assert_eq!(list(&[("area", "집안일")]), vec![t2]);
    assert_eq!(list(&[("area", &home.to_string()), ("not_by", "mybot")]), Vec::<i64>::new());

    // 고정은 어느 정렬에서나 맨 위
    c.update(t1, 2, &json!({"tags": ["고정"]}));
    assert_eq!(list(&[("sort", "title")]), vec![t1, t2, t3]);

    for bad in [
        "kind=note&sort=name",
        "kind=note&not_by=%20",
        "kind=note&project=가게",
        "kind=note&type=%20",
        "kind=all&q=%EC%A0%9C%EB%AA%A9&sort=title",
    ] {
        assert_eq!(api.get(&format!("/items?{bad}")).0, 400, "{bad}");
    }
    assert_eq!(api.get("/items?kind=note&area=%EC%97%86%EB%8A%94%EC%98%81%EC%97%AD").0, 409, "모르는 영역");
}
