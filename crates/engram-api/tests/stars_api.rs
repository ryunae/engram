//! 별자리 읽기(새 화면 `/about`). 별은 영역이고 큰 별은 아래 별 것까지 센다. 떠 있는 것은 어느 별에도 없는 것,
//! 노트 줄은 누가 어느 묶음에서 붙였는지를 함께 준다(봇이 붙인 것을 7일 안에 보고 되돌리려고).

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

fn titles(v: &Value) -> Vec<String> {
    v.as_array().map(|l| l.iter().filter_map(|x| x["title"].as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

#[test]
fn stars_count_their_own_and_their_children_and_say_who_linked() {
    let db = TestDb::migrated("stars_api");
    let tmp = Tmp::new("stars_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 2, "user", &["read", "owner"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let get = |path: &str| api.call("GET", path, None, &[("Authorization", owner.as_str())]);

    let area = |key: &str, name: &str, more: Value| {
        let mut b = json!({"actor": "user", "source_key": key, "name": name, "subkind": "area"});
        for (k, v) in more.as_object().unwrap() {
            b[k] = v.clone();
        }
        let (st, out) = call(&owner, "POST", "/project", b);
        assert_eq!(st, 201, "{out}");
        out["project"]["id"].as_i64().unwrap()
    };
    let big = area("a1", "예시 큰 별", json!({}));
    let child = area("a2", "예시 아래 별", json!({"parent": big}));
    let other = area("a3", "다른 별", json!({}));
    area("a4", "보관한 별", json!({"status": "보관"}));

    let (st, out) = call(
        &owner,
        "POST",
        "/capture",
        json!({"source_key": "c1", "said_by": "user", "text": "x", "items": [
            {"kind": "note", "title": "큰 별 노트", "body": "예시 글"},
            {"kind": "note", "title": "아래 별 노트", "body": "예시 글"},
            {"kind": "note", "title": "다른 별 노트", "body": "예시 글"},
            {"kind": "note", "title": "떠 있는 노트", "body": "예시 글"},
            {"kind": "task", "title": "큰 별 할 일", "day": "2026-12-28"},
            {"kind": "event", "title": "아래 별 일정", "day": "2026-12-29"},
            {"kind": "task", "title": "떠 있는 할 일"}]}),
    );
    assert_eq!(st, 201, "{out}");
    let id = |n: usize| out["items"][n]["id"].as_i64().unwrap();
    let link = |auth: &str, actor: &str, from: i64, to: i64| {
        let (st, got) = call(auth, "POST", "/link", json!({"actor": actor, "from": from, "to": to, "kind": "area"}));
        assert!(st == 200 || st == 201, "{st} {got}");
    };
    link(&owner, "user", id(0), big);
    link(&owner, "user", id(1), child);
    link(&owner, "user", id(4), big);
    link(&owner, "user", id(5), child);
    // 봇이 붙인 연결은 묶음에 든다
    link(&bot, "mybot", id(2), other);
    let (st, mem) = call(&owner, "POST", "/remember", json!({"source_key": "m1", "kind": "선호", "title": "예시 기억", "body": "예시 글"}));
    assert_eq!(st, 201, "{mem}");

    // 지도: 살아 있는 별만, 큰 별은 아래 별 것까지, notes_own 은 아래 별 밖
    let (st, map) = get("/stars?day=2026-12-28");
    assert_eq!(st, 200, "{map}");
    let stars = map["stars"].as_array().unwrap();
    let star = |n: &str| stars.iter().find(|x| x["name"] == n).cloned().unwrap_or(Value::Null);
    assert_eq!(stars.len(), 3, "{map}");
    assert_eq!(star("보관한 별"), Value::Null);
    let b = star("예시 큰 별");
    assert_eq!(
        (&b["notes"], &b["notes_own"], &b["tasks"], &b["events"], &b["today"], &b["parent_id"]),
        (&json!(2), &json!(1), &json!(1), &json!(1), &json!(1), &Value::Null),
        "{b}"
    );
    assert_eq!((&star("예시 아래 별")["parent_id"], &star("예시 아래 별")["notes"]), (&json!(big), &json!(1)));
    assert_eq!(star("다른 별")["notes"], 1);
    assert_eq!(map["floating"], json!({"notes": 1, "tasks": 1, "events": 0}), "{map}");
    assert_eq!((&map["memories"], &map["split_at"], &map["pins"]), (&json!(1), &json!(100), &json!([])));

    // 고정: 주인만, 영역 번호 8개까지. 아래 별은 지도에 늘 놓지 않는다
    for bad in [json!(["a"]), json!([0]), json!([1, 2, 3, 4, 5, 6, 7, 8, 9]), json!(3)] {
        let (st, got) = call(&owner, "POST", "/prefs", json!({"actor": "user", "name": "star_pins", "value": bad}));
        assert_eq!(st, 400, "{bad} {got}");
    }
    let (st, got) = call(&bot, "POST", "/prefs", json!({"actor": "mybot", "name": "star_pins", "value": [other]}));
    assert_eq!(st, 403, "{got}");
    let (st, got) = call(&owner, "POST", "/prefs", json!({"actor": "user", "name": "star_pins", "value": [child, other, big, other]}));
    assert_eq!(st, 200, "{got}");
    assert_eq!(get("/stars").1["pins"], json!([other, big]));

    // 별 판: 이름으로 찾고, 아래 별 것은 sub 를 단다
    let (st, page) = get(&format!("/star?name={}&day=2026-12-28", engram_core::py::quote_plus("예시 큰 별")));
    assert_eq!(st, 200, "{page}");
    assert_eq!((&page["star"]["id"], &page["star"]["live"], &page["parent"]), (&json!(big), &json!(true), &Value::Null));
    assert_eq!(titles(&page["notes"]), ["아래 별 노트", "큰 별 노트"]);
    assert_eq!((&page["notes"][0]["sub"], &page["notes"][1]["sub"]), (&json!("예시 아래 별"), &Value::Null));
    assert_eq!(page["notes"][1]["linked"], json!({"actor": "user", "set_id": null}));
    assert_eq!(page["counts"], json!({"notes": 2, "notes_own": 1, "tasks": 1, "events": 1, "logs": 0, "today": 1}));
    assert_eq!((titles(&page["tasks"]), titles(&page["events"])), (vec!["큰 별 할 일".to_owned()], vec!["아래 별 일정".to_owned()]));
    assert_eq!(page["children"], json!([{"id": child, "name": "예시 아래 별", "live": true, "notes": 1, "total": 2}]));
    assert_eq!((&page["sets"], &page["next"]), (&json!([]), &Value::Null));
    // 아래 별 밖만
    assert_eq!(titles(&get(&format!("/star?id={big}&own=1")).1["notes"]), ["큰 별 노트"]);
    // 아래 별은 큰 별을 parent 로 안다
    assert_eq!(get(&format!("/star?id={child}")).1["parent"], json!({"id": big, "name": "예시 큰 별", "live": true}));

    // 쪽 나누기: next 로 이어 읽으면 겹치지 않고 끝에서 next 가 없다
    let (_, one) = get(&format!("/star?id={big}&limit=1"));
    let next = one["next"].as_str().unwrap().to_owned();
    let (_, two) = get(&format!("/star?id={big}&limit=1&cursor={next}"));
    assert_eq!(
        (titles(&one["notes"]), titles(&two["notes"]), &two["next"]),
        (vec!["아래 별 노트".to_owned()], vec!["큰 별 노트".to_owned()], &Value::Null)
    );

    // 봇이 붙인 별: 노트 줄에 이름표와 묶음, 묶음 줄은 되돌릴 수 있다
    let (_, theirs) = get(&format!("/star?id={other}"));
    let set = theirs["notes"][0]["linked"]["set_id"].clone();
    assert_eq!((&theirs["notes"][0]["linked"]["actor"], set.is_i64()), (&json!("mybot"), true), "{theirs}");
    let sets = theirs["sets"].as_array().unwrap();
    assert_eq!((sets.len(), &sets[0]["id"], &sets[0]["added"], &sets[0]["can_revert"]), (1, &set, &json!(1), &json!(true)), "{theirs}");

    // 별 밖: 떠 있는 것과 기억
    let (st, float) = get("/star?what=floating&day=2026-12-28");
    assert_eq!(st, 200, "{float}");
    assert_eq!((titles(&float["notes"]), titles(&float["tasks"])), (vec!["떠 있는 노트".to_owned()], vec!["떠 있는 할 일".to_owned()]));
    assert_eq!(float["counts"]["notes"], 1);
    let (_, mems) = get("/star?what=memory");
    assert_eq!(titles(&mems["notes"]), ["예시 기억"]);
    assert_eq!((&mems["notes"][0]["confirmed"], &mems["notes"][0]["stars"]), (&json!(true), &json!([])));

    // 잘못 물은 것
    for (path, want) in [
        ("/star".to_owned(), 400),
        (format!("/star?name={}", engram_core::py::quote_plus("없는 별")), 404),
        (format!("/star?id={}", id(0)), 404),
        (format!("/star?id={big}&cursor=x"), 400),
        ("/star?what=all".to_owned(), 400),
        ("/stars?day=12-28".to_owned(), 400),
    ] {
        assert_eq!(get(&path).0, want, "{path}");
    }
}
