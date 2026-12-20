//! `GET /items` 를 기간(from·to)과 남긴 이름표(by)로 거르기, 정렬(sort)과 not_by·project·type·area 거르기(`core.note_list`).
//! `GET /note_tree`(`core.note_tree`): 노트 화면 왼쪽 나무의 가지별 수.
//! 시험 DB `rt_items_filter_*`, `rt_items_sort_*`, `rt_note_tree_*` 만 쓴다.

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

/// 나무의 가지마다 센 수는 그 가지를 눌렀을 때 `/items` 가 주는 수와 같다. 기본은 내 글이고 `who` 로 봇 글·전체를 센다.
#[test]
fn note_tree_counts_what_each_branch_lists() {
    let db = TestDb::migrated("note_tree");
    let c = Core::new(&db);
    let tmp = Tmp::new("note_tree");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    c.seed_projects(&["가게"]);
    let shop: i64 = c.scalar("select id from core.items where kind = 'project' and title = '가게'").parse().unwrap();
    let area = |name: &str, key: &str, kw: serde_json::Value| {
        let mut body = json!({"actor": "user", "name": name, "source_key": key, "subkind": "area"});
        body.as_object_mut().unwrap().extend(kw.as_object().unwrap().clone());
        let (st, out) = api.post("/project", &body);
        assert!(st == 200 || st == 201, "{out}");
        out["project"]["id"].as_i64().unwrap()
    };
    let big = area("집", "a1", json!({}));
    let small = area("부엌", "a2", json!({"parent": big}));
    assert_eq!(api.put("/type", &json!({"actor": "user", "name": "레시피", "kind": "note", "props": []})).0, 200);
    let one = |item: serde_json::Value, key: &str, actor: &str| {
        ids(&c.capture_as(&json!([item]), key, "원문", "user", Some("2026-12-20T10:00:00+09:00"), actor)["items"])[0]
    };
    // 가게는 작은 영역 「부엌」 의 프로젝트다. n1 은 가게에 살고, n2 는 큰 영역에 바로 붙고, n3·n4 는 어디에도 없다
    let n1 = one(json!({"kind": "note", "title": "가게 노트", "project": "가게"}), "t1", "user");
    let n2 = one(json!({"kind": "note", "title": "틀 노트", "type": "레시피", "props": {}}), "t2", "user");
    let n3 = one(json!({"kind": "note", "title": "낱장", "tags": ["고정", "요리"]}), "t3", "user");
    let n4 = one(json!({"kind": "note", "title": "봇 낱장", "tags": ["요리"]}), "t4", "mybot");
    // 숨는 노트: 회고 태그와 그날 노트. 기본 목록과 가지 수에는 안 들고, 태그로 거르면 나온다
    let n5 = one(json!({"kind": "note", "title": "숨은 회고", "tags": ["회고", "요리"]}), "t5", "user");
    let n6 = one(json!({"kind": "note", "title": "그날 노트"}), "daily:2026-12-20:일기", "user");
    for (f, to) in [(shop, small), (n2, big)] {
        let (st, out) = api.post("/link", &json!({"actor": "user", "from": f, "to": to, "kind": "area"}));
        assert!(st == 200 || st == 201, "{out}");
    }
    let tree = |query: &str| {
        let (st, out) = api.get(&format!("/note_tree?day=2026-12-20{query}"));
        assert_eq!(st, 200, "{query} {out}");
        out
    };
    let total = |pairs: &[(&str, &str)]| {
        let mut all = vec![("kind", "note")];
        all.extend_from_slice(pairs);
        let (st, out) = api.get(&format!("/items?{}", form(&all)));
        assert_eq!(st, 200, "{pairs:?} {out}");
        (out["total"].as_i64().unwrap(), out)
    };
    let tag_n = |tags: &serde_json::Value, name: &str| tags.as_array().unwrap().iter().find(|t| t["tag"] == name).map(|t| t["n"].clone());

    let mine = tree("");
    assert_eq!((&mine["total"], &mine["bot"], &mine["pinned"], &mine["loose"]), (&json!(3), &json!(1), &json!(1), &json!(1)), "{mine}");
    assert_eq!(
        mine["areas"],
        json!([{"id": small, "name": "부엌", "parent_id": big, "n": 1}, {"id": big, "name": "집", "parent_id": null, "n": 2}]),
        "큰 영역은 작은 영역 것까지"
    );
    assert_eq!(mine["projects"], json!([{"id": shop, "name": "가게", "subkind": "project", "n": 1, "areas": [small]}]));
    assert_eq!(mine["types"], json!([{"name": "레시피", "n": 1}]));
    assert_eq!(mine["today"], json!([{"id": n6, "title": "그날 노트"}]));
    assert_eq!((tag_n(&mine["tags"], "요리"), tag_n(&mine["tags"], "고정")), (Some(json!(2)), None), "태그는 숨은 노트까지, 고정은 따로");

    // 가지를 누르면 열리는 목록과 수가 같다
    let (big_s, small_s, shop_s) = (big.to_string(), small.to_string(), shop.to_string());
    assert_eq!(total(&[("by", "user")]).0, 3);
    assert_eq!(total(&[("by", "user"), ("area", &big_s)]).0, 2);
    assert_eq!(total(&[("by", "user"), ("area", &small_s)]).0, 1);
    assert_eq!(total(&[("by", "user"), ("project", &shop_s)]).0, 1);
    assert_eq!(total(&[("by", "user"), ("type", "레시피")]).0, 1);
    assert_eq!(total(&[("by", "user"), ("tag", "요리")]).0, 2);
    assert_eq!(total(&[("by", "user"), ("tag", "고정")]).0, 1);
    assert_eq!(total(&[("not_by", "user")]).0, 1);
    // 정리 안 됨(project=0): 사는 곳도 바로 붙인 영역도 없는 것
    let (n, loose) = total(&[("by", "user"), ("project", "0")]);
    assert_eq!((n, ids(&loose["items"])), (1, vec![n3]));
    assert_eq!(ids(&total(&[("project", "0")]).1["items"]), vec![n3, n4], "쓴 쪽을 안 가르면 봇 낱장도(고정한 n3 이 맨 위)");
    // 목록의 태그 수는 쓴 쪽을 따른다(숨은 n5 는 태그 없이 볼 때 안 센다)
    assert_eq!(tag_n(&total(&[]).1["tags"], "요리"), Some(json!(2)));
    assert_eq!(tag_n(&total(&[("by", "user")]).1["tags"], "요리"), Some(json!(1)));
    assert_eq!(tag_n(&total(&[("not_by", "user")]).1["tags"], "요리"), Some(json!(1)));

    let bot = tree("&who=bot");
    assert_eq!((&bot["total"], &bot["bot"], &bot["pinned"], &bot["loose"]), (&json!(1), &json!(1), &json!(0), &json!(1)), "{bot}");
    assert_eq!((bot["areas"].clone(), tag_n(&bot["tags"], "요리")), (json!([]), Some(json!(1))));
    let all = tree("&who=all");
    assert_eq!((&all["total"], &all["loose"], tag_n(&all["tags"], "요리")), (&json!(4), &json!(2), Some(json!(3))), "{all}");
    assert_eq!(api.get("/note_tree?day=2026-12-21").1["today"], json!([]), "다른 날의 그날 노트는 없다");
    let _ = (n1, n5);

    for bad in ["who=me", "day=12-20", "day=2026-02-30"] {
        assert_eq!(api.get(&format!("/note_tree?{bad}")).0, 400, "{bad}");
    }
}
