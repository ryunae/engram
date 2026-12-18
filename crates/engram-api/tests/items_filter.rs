//! `GET /items` 를 기간(from·to)과 남긴 이름표(by)로 거르기(`core.note_list`). 시험 DB `rt_items_filter_*` 만 쓴다.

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
