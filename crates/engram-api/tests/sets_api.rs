//! 봇 묶음(마이그레이션 117). 주인 쓰기가 아닌 변경은 이름표마다 10분 간격으로 묶이고, 주인은 묶음째 되돌린다.
//! 봇은 제 묶음만 적고 되돌린다. 그 뒤 다른 쓰기가 같은 칸을 고쳤으면 그 칸은 두고 두 값을 남긴다.

mod common;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn token(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

#[test]
fn bot_changes_group_into_sets_that_the_owner_reverts() {
    let db = TestDb::migrated("sets_api");
    let tmp = Tmp::new("sets_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "codex", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let other = token(&db, 2, "codex", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let get = |auth: &str, path: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let ver = |id: &Value| -> i64 { db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse().unwrap() };
    let item = |id: &Value| get(&owner, &format!("/item?id={id}")).1;

    // 주인 쓰기는 묶지 않는다
    let (st, out) = call(
        &owner,
        "POST",
        "/capture",
        json!({"source_key": "o1", "said_by": "user", "text": "x", "items": [
            {"kind": "task", "title": "보고서 보내기", "day": "2026-12-28"},
            {"kind": "note", "title": "예시 노트", "body": "예시 글입니다.", "tags": ["생각"]}]}),
    );
    assert_eq!(st, 201, "{out}");
    let (task, note) = (out["items"][0]["id"].clone(), out["items"][1]["id"].clone());
    assert_eq!(db.scalar("select count(*) from core.change_sets").unwrap(), "0");

    // 봇의 접수, 고치기, 태그는 한 묶음이다
    let (st, out) = call(
        &bot,
        "POST",
        "/capture",
        json!({"source_key": "b1", "said_by": "bot", "text": "y", "items": [{"kind": "task", "title": "봇이 만든 일"}]}),
    );
    assert_eq!(st, 201, "{out}");
    let made = out["items"][0]["id"].clone();
    let up = json!({"id": task, "expected_version": ver(&task), "changes": {"title": "보고서 고쳐 보내기", "day": "2026-12-30"}});
    assert_eq!(call(&bot, "PUT", "/item", up).0, 200);
    let up = json!({"id": note, "expected_version": ver(&note), "changes": {"tags": ["생각", "예시"]}});
    assert_eq!(call(&bot, "PUT", "/item", up).0, 200);
    let (st, list) = get(&owner, "/sets?days=1");
    assert_eq!(st, 200, "{list}");
    assert_eq!(list["total"], 1, "{list}");
    let set = list["rows"][0].clone();
    assert_eq!((set["actor"].as_str(), set["items"].as_i64(), set["made"].as_i64()), (Some("mybot"), Some(3), Some(1)), "{set}");
    assert_eq!((set["live"].as_bool(), set["can_revert"].as_bool()), (Some(true), Some(true)));
    assert_eq!(set["titles"][0], "봇이 만든 일", "{set}");
    let id = set["id"].clone();

    // 왜와 어디서는 그 봇만 적는다. 다른 봇은 그 묶음을 적지도 되돌리지도 못한다
    let (st, noted) = call(&bot, "POST", "/sets/note", json!({"why": "밤사이 정리", "source": "예약 작업 시험"}));
    assert_eq!((st, noted["id"].clone(), noted["why"].as_str()), (200, id.clone(), Some("밤사이 정리")), "{noted}");
    assert_eq!(call(&other, "POST", "/sets/note", json!({"id": id, "why": "남의 것"})).0, 403);
    assert_eq!(call(&other, "POST", "/sets/revert", json!({"id": id})).0, 403);
    let (st, missing) = call(&other, "POST", "/sets/note", json!({"why": "없는 묶음"}));
    assert_eq!(st, 404, "{missing}");

    // 다른 봇의 쓰기는 다른 묶음이다
    let up = json!({"id": note, "expected_version": ver(&note), "changes": {"title": "예시 노트 둘"}});
    assert_eq!(call(&other, "PUT", "/item", up).0, 200);
    assert_eq!(get(&owner, "/sets?actor=codex").1["total"], 1);
    assert_eq!(get(&owner, "/sets").1["total"], 2);

    // 하나 보기
    let (st, one) = get(&bot, &format!("/set?id={id}"));
    assert_eq!(st, 200, "{one}");
    assert_eq!(one["items"].as_array().unwrap().len(), 3, "{one}");
    let row = |i: &Value| one["items"].as_array().unwrap().iter().find(|r| r["item_id"] == *i).unwrap().clone();
    assert_eq!(row(&made)["made"], true);
    assert_eq!(row(&task)["fields"], json!(["day", "title"]));
    assert_eq!(get(&bot, "/set?id=999999").0, 404);

    // 그 뒤 주인이 태그를 또 고쳤다. 되돌리기는 그 칸을 두고 두 값을 남긴다
    let up = json!({"id": note, "expected_version": ver(&note), "changes": {"tags": ["생각", "예시", "보기"]}});
    assert_eq!(call(&owner, "PUT", "/item", up).0, 200);
    let (st, out) = call(&owner, "POST", "/sets/revert", json!({"id": id}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(out["items"], 2, "{out}");
    let kept = out["kept"].as_array().unwrap();
    assert_eq!(kept.len(), 1, "{out}");
    assert_eq!((kept[0]["item_id"].clone(), kept[0]["field"].as_str()), (note.clone(), Some("tags")));
    assert_eq!((kept[0]["now"].clone(), kept[0]["before"].clone()), (json!(["생각", "예시", "보기"]), json!(["생각"])));
    let t = item(&task);
    assert_eq!((t["title"].as_str(), t["day"].as_str()), (Some("보고서 보내기"), Some("2026-12-28")), "{t}");
    assert_eq!(item(&made)["status"], "cancelled");
    assert_eq!(item(&note)["tags"], json!(["생각", "예시", "보기"]));
    // 되돌리는 쓰기는 묶음에 들지 않고, 되돌린 묶음은 다시 못 한다
    assert_eq!(get(&owner, "/sets").1["total"], 2);
    let (_, again) = get(&owner, &format!("/set?id={id}"));
    assert_eq!((again["reverted_by"].as_str(), again["can_revert"].as_bool()), (Some("user"), Some(false)));
    assert_eq!(again["kept"].as_array().unwrap().len(), 1);
    let (st, out) = call(&owner, "POST", "/sets/revert", json!({"id": id}));
    assert_eq!((st, out["error"].as_str()), (409, Some("set_reverted")), "{out}");

    // 봇은 제 묶음을 되돌린다. 7일이 지난 묶음은 못 한다
    let theirs = get(&owner, "/sets?actor=codex").1["rows"][0]["id"].clone();
    let (st, out) = call(&other, "POST", "/sets/revert", json!({"id": theirs}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(item(&note)["title"], "예시 노트");
    let up = json!({"id": made, "expected_version": ver(&made), "changes": {"title": "다시 쓴 일"}});
    assert_eq!(call(&bot, "PUT", "/item", up).0, 200);
    let old = get(&owner, "/sets?actor=mybot").1["rows"][0]["id"].clone();
    assert_ne!(old, id, "되돌린 묶음에는 잇지 않는다");
    db.scalar(&format!("update core.change_sets set last_at = now() - interval '8 days' where id = {old} returning id")).unwrap();
    let (st, out) = call(&owner, "POST", "/sets/revert", json!({"id": old}));
    assert_eq!((st, out["error"].as_str()), (409, Some("set_too_old")), "{out}");

    // 고르는 값의 꼴
    for (body, code) in [(json!({}), 400), (json!({"id": "x"}), 400), (json!({"id": 999999}), 404)] {
        assert_eq!(call(&owner, "POST", "/sets/revert", body.clone()).0, code, "{body}");
    }
    for q in ["/sets?days=0", "/sets?days=40", "/sets?limit=x", "/set?id=x"] {
        assert_eq!(get(&owner, q).0, 400, "{q}");
    }
}

#[test]
fn reverting_a_set_restores_links_and_skips_mentions() {
    let db = TestDb::migrated("sets_links");
    let tmp = Tmp::new("sets_links");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", auth)]);

    let (st, out) = call(
        &owner,
        "/capture",
        json!({"source_key": "o1", "said_by": "user", "text": "x", "items": [
            {"kind": "note", "title": "가", "body": "가 노트"},
            {"kind": "note", "title": "나", "body": "나 노트"},
            {"kind": "note", "title": "다", "body": "다 노트"}]}),
    );
    assert_eq!(st, 201, "{out}");
    let (a, b) = (out["items"][0]["id"].clone(), out["items"][1]["id"].clone());
    let (st, out) = call(&bot, "/link", json!({"from": a, "to": b, "kind": "related"}));
    assert_eq!(st, 200, "{out}");
    let links = |kind: &str| db.scalar(&format!("select count(*) from core.links where from_id = {a} and kind = '{kind}'")).unwrap();
    assert_eq!(links("related"), "1");
    // 본문을 고쳐 글 속 언급이 생긴다(관련으로 이은 글은 언급으로 잇지 않아 다른 글로). 언급 연결은 본문을 따라 바뀌어 묶음에 넣지 않는다
    let v: i64 = db.scalar(&format!("select version from core.items where id = {a}")).unwrap().parse().unwrap();
    let up = json!({"id": a, "expected_version": v, "changes": {"body": "가 노트 [[다]]"}});
    assert_eq!(api.call("PUT", "/item", Some(&up), &[("Authorization", &bot)]).0, 200);
    assert_eq!(links("mention"), "1");
    let set = db.scalar("select max(id) from core.change_sets").unwrap();
    assert_eq!(db.scalar("select count(*) from core.change_sets").unwrap(), "1");
    assert_eq!(db.scalar(&format!("select count(*) from core.link_events where set_id = {set}")).unwrap(), "1");
    assert_eq!(db.scalar("select count(*) from core.link_events where kind = 'mention' and set_id is not null").unwrap(), "0");
    // 묶음 화면은 연결 종류를 사람 말로 보인다
    let (st, got) = api.call("GET", &format!("/set?id={set}"), None, &[("Authorization", &owner)]);
    assert_eq!(st, 200);
    assert_eq!((got["links"][0]["kind"].as_str(), got["links"][0]["label"].as_str()), (Some("related"), Some("관련")), "{got}");
    let (st, out) = call(&owner, "/sets/revert", json!({"id": set.parse::<i64>().unwrap()}));
    assert_eq!((st, out["links"].as_i64(), out["items"].as_i64()), (200, Some(1), Some(1)), "{out}");
    assert_eq!((links("related"), links("mention")), ("0".to_owned(), "0".to_owned()));
    assert_eq!(db.scalar(&format!("select body from core.items where id = {a}")).unwrap(), "가 노트");
}

#[test]
fn reverting_a_set_shelves_made_areas_and_drops_rename_aliases() {
    let db = TestDb::migrated("sets_areas");
    let tmp = Tmp::new("sets_areas");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let area = |auth: &str, name: &str, key: &str| -> Value {
        let (st, out) = call(auth, "POST", "/project", json!({"name": name, "source_key": key, "subkind": "area"}));
        assert!(st == 200 || st == 201, "{out}");
        out["project"]["id"].clone()
    };
    let one = |sql: String| db.scalar(&sql).unwrap();
    let status = |id: &Value| one(format!("select status from core.state_at('infinity') where id = {id}"));
    let alias_of = |name: &str| one(format!("select coalesce(max(item_id)::text, '-') from core.aliases where alias = '{name}'"));

    // 주인이 만든 영역 하나(묶음 밖). 봇이 새 영역을 만들고, 주인 영역의 이름을 바꾼다
    let old = area(&owner, "옛 영역", "o1");
    let made = area(&bot, "새 영역", "b1");
    let v: i64 = one(format!("select version from core.items where id = {old}")).parse().unwrap();
    let up = json!({"id": old, "expected_version": v, "changes": {"title": "고친 영역"}});
    assert_eq!(call(&bot, "PUT", "/item", up).0, 200);
    assert_eq!(alias_of("고친 영역"), old.to_string(), "이름을 바꾸면 새 이름이 별칭으로 붙는다");
    let set = one("select max(id) from core.change_sets".to_owned());
    assert_eq!(one("select count(*) from core.change_sets".to_owned()), "1");

    // 되돌리면 만든 영역은 그만둠이 없어 보관으로, 바꾼 이름은 돌아오고 그때 붙은 별칭은 떨어진다
    let (st, out) = call(&owner, "POST", "/sets/revert", json!({"id": set.parse::<i64>().unwrap()}));
    assert_eq!(st, 200, "{out}");
    assert_eq!((out["items"].as_i64(), out["aliases"].as_i64(), out["kept"].clone()), (Some(2), Some(1), json!([])), "{out}");
    assert_eq!(status(&made), "보관");
    assert_eq!(one(format!("select title from core.items where id = {old}")), "옛 영역");
    assert_eq!((alias_of("고친 영역"), alias_of("옛 영역")), ("-".to_owned(), old.to_string()));
    assert_eq!(alias_of("새 영역"), made.to_string(), "만든 항목의 제목 별칭은 둔다");
    // 보관한 영역은 이름으로 풀리지 않는다
    assert_eq!(one("select core.resolve_area('새 영역')::text".to_owned()), r#"{"candidates": []}"#);
}
