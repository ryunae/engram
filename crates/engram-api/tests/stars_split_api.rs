//! 별 나누기(새 화면 `/about/<별>`). 사람(주인)이 언제든 나누고, 아래 별 밖 노트가 기준(설정 star_split_at)을 넘으면
//! 봇이 나누기를 제안한다(사용자 결정 2026-12-26). 나누기 하나는 묶음 하나라 `/sets/revert` 로 되돌린다.
//! 운영의 봇 묶음(별 붙이기 묶음 셋)처럼 봇이 만든 큰 별을 사람이 나눈 뒤에도, 어느 차례로 되돌려도 남는 것이 없는지 본다.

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

struct World {
    db: TestDb,
    _tmp: Tmp,
    api: common::Api,
    bot: String,
    owner: String,
}

fn world(name: &str) -> World {
    let db = TestDb::migrated(name);
    let tmp = Tmp::new(name);
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 2, "user", &["read", "owner"]);
    World { db, _tmp: tmp, api, bot, owner }
}

impl World {
    fn post(&self, auth: &str, path: &str, body: Value) -> (u16, Value) {
        self.api.call("POST", path, Some(&body), &[("Authorization", auth)])
    }

    fn get(&self, path: &str) -> Value {
        let (st, out) = self.api.call("GET", path, None, &[("Authorization", self.owner.as_str())]);
        assert_eq!(st, 200, "{path} {out}");
        out
    }

    fn one(&self, sql: &str) -> String {
        self.db.scalar(sql).unwrap()
    }

    fn area(&self, auth: &str, key: &str, name: &str, parent: Option<i64>) -> i64 {
        let mut b = json!({"source_key": key, "name": name, "subkind": "area"});
        if let Some(p) = parent {
            b["parent"] = json!(p);
        }
        let (st, out) = self.post(auth, "/project", b);
        assert!(st == 200 || st == 201, "{out}");
        out["project"]["id"].as_i64().unwrap()
    }

    /// 노트 여럿(제목, 태그). 주인이 적는다.
    fn notes(&self, key: &str, list: &[(&str, &[&str])]) -> Vec<i64> {
        let items: Vec<Value> =
            list.iter().map(|(t, tags)| json!({"kind": "note", "title": t, "body": format!("{t} 글"), "tags": tags})).collect();
        let (st, out) = self.post(&self.owner, "/capture", json!({"source_key": key, "said_by": "user", "text": "x", "items": items}));
        assert_eq!(st, 201, "{out}");
        out["items"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect()
    }

    fn link(&self, auth: &str, from: i64, to: i64) {
        let (st, got) = self.post(auth, "/link", json!({"from": from, "to": to, "kind": "area"}));
        assert!(st == 200 || st == 201, "{st} {got}");
    }

    /// 노트가 붙은 영역 번호(차례대로).
    fn stars_of(&self, note: i64) -> Vec<i64> {
        let got = self.one(&format!(
            "select coalesce(string_agg(to_id::text, ',' order by to_id), '') from core.links where from_id = {note} and kind = 'area'"
        ));
        got.split(',').filter(|x| !x.is_empty()).map(|x| x.parse().unwrap()).collect()
    }

    fn status(&self, id: i64) -> String {
        self.one(&format!("select status from core.state_at('infinity') where id = {id}"))
    }

    fn revert(&self, set: i64) -> Value {
        let (st, out) = self.post(&self.owner, "/sets/revert", json!({"id": set}));
        assert_eq!(st, 200, "{out}");
        out
    }

    /// 봇 묶음을 10분 넘게 지난 것으로 둔다(다음 쓰기가 새 묶음을 연다).
    fn age(&self, set: i64) {
        self.db
            .scalar(&format!(
                "update core.change_sets set started_at = started_at - interval '11 minutes', last_at = last_at - interval '11 minutes' \
                 where id = {set} returning id"
            ))
            .unwrap();
    }

    fn last_set(&self) -> i64 {
        self.one("select max(id) from core.change_sets").parse().unwrap()
    }

    fn split(&self, star: i64, name: &str, pick: Value) -> (u16, Value) {
        self.post(&self.owner, "/stars/split", json!({"id": star, "name": name, "pick": pick}))
    }
}

#[test]
fn owner_splits_a_star_into_one_set_and_reverts_it() {
    let w = world("star_split");
    let big = w.area(&w.owner, "a1", "예시 큰 별", None);
    let other = w.area(&w.owner, "a2", "다른 별", None);
    let n = w.notes(
        "c1",
        &[
            ("식단 가", &["식단"]),
            ("식단 나", &["식단"]),
            ("식단 다", &["식단"]),
            ("여행 가", &["여행"]),
            ("여행 나", &["여행"]),
            ("그냥", &[]),
        ],
    );
    for id in &n {
        w.link(&w.owner, *id, big);
    }
    let (st, got) = w.post(&w.owner, "/prefs", json!({"name": "star_pins", "value": [big]}));
    assert_eq!(st, 200, "{got}");
    assert_eq!(w.one("select count(*) from core.change_sets"), "0", "주인 쓰기는 묶지 않는다");

    // 주인만 나눈다. 이름은 키보드 글자만(가운뎃점 안 됨), 고를 것은 번호·틀·태그
    let (st, got) = w.post(&w.bot, "/stars/split", json!({"id": big, "name": "식단", "pick": {"tags": ["식단"]}}));
    assert_eq!(st, 403, "{got}");
    for (name, pick, want, why) in [
        ("식단\u{b7}기록", json!({"tags": ["식단"]}), 400, "bad_star_name"),
        ("식단/기록", json!({"tags": ["식단"]}), 400, "bad_star_name"),
        ("_식단", json!({"tags": ["식단"]}), 400, "bad_star_name"),
        (" ", json!({"tags": ["식단"]}), 400, "bad_star_name"),
        ("식단", json!({}), 400, "invalid_change"),
        ("식단", json!({"tags": ["식단"], "all": true}), 400, "invalid_change"),
        ("식단", json!({"ids": ["1"]}), 400, "invalid_change"),
        ("식단", json!({"tags": ["없는 태그"]}), 409, "nothing_to_split"),
        ("식단", json!({"ids": [n[0] + 1000]}), 409, "nothing_to_split"),
    ] {
        let (st, got) = w.split(big, name, pick.clone());
        assert_eq!((st, got["error"].as_str()), (want, Some(why)), "{name} {pick} {got}");
    }
    let (st, got) = w.split(other + 1000, "식단", json!({"tags": ["식단"]}));
    assert_eq!(st, 404, "{got}");

    // 태그로 나눈다: 아래 별을 만들고 노트 셋을 붙인다. 큰 별 연결은 그대로다
    let (st, out) = w.split(big, "식단", json!({"tags": ["식단"]}));
    assert_eq!(st, 200, "{out}");
    let child = out["star"]["id"].as_i64().unwrap();
    let set = out["set"]["id"].as_i64().unwrap();
    assert_eq!(
        (&out["moved"], &out["made"], &out["star"]["name"], &out["parent"], &out["set"]["actor"], &out["set"]["can_revert"]),
        (&json!(3), &json!(true), &json!("식단"), &json!({"id": big, "name": "예시 큰 별"}), &json!("user"), &json!(true)),
        "{out}"
    );
    assert_eq!(out["set"]["why"], "'예시 큰 별' 나누기: '식단' 노트 3개");
    assert_eq!(out["set"]["source"], "별 나누기");
    assert_eq!(w.stars_of(n[0]), [big, child]);
    let page = w.get(&format!("/star?id={big}"));
    assert_eq!((&page["counts"]["notes"], &page["counts"]["notes_own"]), (&json!(6), &json!(3)), "{page}");
    assert_eq!(page["children"][0]["name"], "식단");
    assert_eq!((&page["split"]["own"], &page["split"]["top"], &page["split"]["at"]), (&json!(3), &json!(true), &json!(100)), "{page}");
    // 나누기 묶음은 별 판 묶음 줄에 든다. 아래 별은 더 나누지 않는다(두 단계)
    assert_eq!(page["sets"][0]["id"], set);
    let (st, got) = w.split(child, "더 아래", json!({"tags": ["식단"]}));
    assert_eq!((st, got["error"].as_str()), (409, Some("not_top_star")), "{got}");
    // 고정한 큰 별은 그대로다
    assert_eq!(w.get("/stars")["pins"], json!([big]));

    // 같은 이름이면 있는 아래 별에 더한다(번호로 고르기)
    let (st, again) = w.split(big, "식단", json!({"ids": [n[5]]}));
    assert_eq!((st, &again["moved"], &again["made"], &again["star"]["id"]), (200, &json!(1), &json!(false), &json!(child)), "{again}");
    let set2 = again["set"]["id"].as_i64().unwrap();
    assert_eq!(w.get(&format!("/star?id={big}"))["counts"]["notes_own"], 2);

    // 되돌리기: 뒤의 것부터. 붙인 연결만 떼고, 만든 아래 별은 보관한다
    let out = w.revert(set2);
    assert_eq!((&out["links"], &out["kept"]), (&json!(1), &json!([])), "{out}");
    assert_eq!(w.stars_of(n[5]), [big]);
    let out = w.revert(set);
    assert_eq!((&out["links"], &out["items"], &out["kept"]), (&json!(4), &json!(1), &json!([])), "{out}");
    assert_eq!((w.stars_of(n[0]), w.status(child)), (vec![big], "보관".to_owned()));
    // 되돌리기는 아래 별의 parent 연결도 뗀다. 큰 별 밑에서 빠진다
    let page = w.get(&format!("/star?id={big}"));
    assert_eq!((&page["counts"]["notes_own"], &page["children"]), (&json!(6), &json!([])), "{page}");

    // 되돌린 뒤 같은 이름으로 다시 나누면 보관한 아래 별을 살린다(이름이 겹쳐 막히지 않게). 되돌리면 다시 보관이다
    let (st, out) = w.split(big, "식단", json!({"tags": ["식단"]}));
    assert_eq!((st, &out["made"], &out["star"]["id"], &out["moved"]), (200, &json!(false), &json!(child), &json!(3)), "{out}");
    assert_ne!(w.status(child), "보관");
    w.revert(out["set"]["id"].as_i64().unwrap());
    assert_eq!((w.status(child), w.stars_of(n[1])), ("보관".to_owned(), vec![big]));

    // 다른 별이 쓰는 이름은 쓰지 않는다
    let (st, got) = w.split(big, "다른 별", json!({"tags": ["여행"]}));
    assert_eq!((st, got["error"].as_str()), (409, Some("alias_taken")), "{got}");
    assert_eq!(w.stars_of(n[3]), [big], "거절되면 아무것도 붙이지 않는다");
}

/// 운영의 별 붙이기처럼: 봇 묶음 A 가 큰 별과 아래 별을 만들고 노트를 붙이고, 묶음 B 가 노트를 더 붙인다. 사람이 큰 별을 나눈다(S).
/// `first_split` 이면 나누기부터, 아니면 봇 묶음부터 되돌린다. 어느 차례로든 끝에는 별 연결이 하나도 남지 않는다.
fn bot_sets_then_split(name: &str, first_split: bool) {
    let w = world(name);
    let n = w.notes("c1", &[("가", &["식단"]), ("나", &["식단"]), ("다", &["여행"]), ("라", &["여행"]), ("마", &[]), ("바", &["식단"])]);
    let big = w.area(&w.bot, "b1", "요리 별", None);
    let sub = w.area(&w.bot, "b2", "장보기", Some(big));
    for id in &n[..4] {
        w.link(&w.bot, *id, big);
    }
    w.link(&w.bot, n[4], sub);
    let a = w.last_set();
    assert_eq!(w.one("select count(*) from core.change_sets"), "1");
    w.age(a);
    w.link(&w.bot, n[5], big);
    let b = w.last_set();
    assert_ne!(a, b);
    w.age(b);

    let (st, out) = w.split(big, "식단", json!({"ids": [n[0], n[1], n[5]]}));
    assert_eq!((st, &out["moved"]), (200, &json!(3)), "{out}");
    let child = out["star"]["id"].as_i64().unwrap();
    let split = out["set"]["id"].as_i64().unwrap();
    assert_eq!(w.one(&format!("select count(*) from core.link_events where set_id = {split}")), "4", "아래 별 parent 연결과 노트 셋");
    assert_eq!(w.one(&format!("select count(*) from core.link_events where set_id in ({a}, {b})")), "7", "봇 묶음은 그대로다");
    // 봇 화면에 나오는 봇 묶음에는 사람이 나눈 것이 섞이지 않는다
    assert_eq!(w.one(&format!("select actor from core.change_sets where id = {split}")), "user");

    if first_split {
        let out = w.revert(split);
        assert_eq!((&out["links"], &out["kept"]), (&json!(4), &json!([])), "{out}");
        assert_eq!((w.stars_of(n[0]), w.stars_of(n[5]), w.status(child)), (vec![big], vec![big], "보관".to_owned()));
        let out = w.revert(b);
        assert_eq!((&out["links"], &out["kept"]), (&json!(1), &json!([])), "{out}");
        let out = w.revert(a);
        assert_eq!((&out["links"], &out["kept"]), (&json!(6), &json!([])), "{out}");
    } else {
        // 봇 묶음부터: 봇이 붙인 큰 별 연결만 떨어지고, 사람이 나눈 노트는 아래 별에 남는다
        let out = w.revert(b);
        assert_eq!((&out["links"], &out["kept"]), (&json!(1), &json!([])), "{out}");
        assert_eq!(w.stars_of(n[5]), [child]);
        let out = w.revert(a);
        assert_eq!((&out["links"], &out["kept"]), (&json!(6), &json!([])), "{out}");
        assert_eq!((w.stars_of(n[0]), w.stars_of(n[2]), w.stars_of(n[4])), (vec![child], vec![], vec![]));
        assert_eq!((w.status(big), w.status(sub)), ("보관".to_owned(), "보관".to_owned()));
        assert_ne!(w.status(child), "보관");
        let out = w.revert(split);
        assert_eq!((&out["links"], &out["kept"]), (&json!(4), &json!([])), "{out}");
    }
    assert_eq!(w.one("select count(*) from core.links where kind in ('area', 'parent')"), "0", "되돌린 뒤 남은 별 연결");
    for id in [big, sub, child] {
        assert_eq!(w.status(id), "보관", "{id}");
    }
    assert_eq!(w.one("select count(*) from core.change_sets where reverted_at is null"), "0");
}

#[test]
fn bot_sets_stay_revertable_after_a_split_reverting_the_split_first() {
    bot_sets_then_split("star_split_bot_a", true);
}

#[test]
fn bot_sets_stay_revertable_after_a_split_reverting_the_bots_first() {
    bot_sets_then_split("star_split_bot_b", false);
}

#[test]
fn big_stars_ask_to_split_and_remember_a_skip() {
    let w = world("star_split_ask");
    let big = w.area(&w.owner, "a1", "예시 큰 별", None);
    let child = w.area(&w.owner, "a2", "예시 아래 별", Some(big));
    let add = |key: &str, list: &[(&str, &[&str])]| {
        for id in w.notes(key, list) {
            w.link(&w.owner, id, big);
        }
    };
    add("c1", &[("식단 가", &["식단"]), ("식단 나", &["식단"]), ("식단 다", &["식단"]), ("그냥", &["확인필요"])]);

    // 기준은 주인이 정한다(1~10000). 정하기 전은 100
    let split = |what: &str| w.get(&format!("/star?id={big}"))["split"][what].clone();
    assert_eq!((split("at"), split("due")), (json!(100), json!(false)));
    for bad in [json!(0), json!(10001), json!("3"), json!([2])] {
        let (st, got) = w.post(&w.owner, "/prefs", json!({"name": "star_split_at", "value": bad}));
        assert_eq!(st, 400, "{bad} {got}");
    }
    assert_eq!(w.post(&w.bot, "/prefs", json!({"name": "star_split_at", "value": 2})).0, 403);
    assert_eq!(w.post(&w.owner, "/prefs", json!({"name": "star_split_at", "value": 2})).0, 200);

    // 아래 별 밖 노트 4개 > 2: 권한다. 나눌 거리는 태그 묶음(확인필요 빼고), 가장 큰 묶음이 다섯에 하나를 넘으면 best
    let page = w.get(&format!("/star?id={big}"));
    let sp = &page["split"];
    assert_eq!(
        (&sp["top"], &sp["own"], &sp["at"], &sp["skip"], &sp["due"]),
        (&json!(true), &json!(4), &json!(2), &Value::Null, &json!(true)),
        "{sp}"
    );
    assert_eq!(sp["groups"].as_array().unwrap().len(), 1, "{sp}");
    assert_eq!(
        (&sp["best"]["by"], &sp["best"]["value"], &sp["best"]["count"], &sp["best"]["name"]),
        (&json!("tag"), &json!("식단"), &json!(3), &json!("식단"))
    );
    assert_eq!(sp["best"]["titles"].as_array().unwrap().len(), 3);
    assert_eq!(sp["proposal"], Value::Null);
    let map = w.get("/stars");
    let star = |id: i64| map["stars"].as_array().unwrap().iter().find(|x| x["id"] == id).cloned().unwrap();
    assert_eq!((&star(big)["split_due"], &star(child)["split_due"], &map["split_at"]), (&json!(true), &json!(false), &json!(2)));
    // 아래 별에는 권하지 않는다
    assert_eq!(w.get(&format!("/star?id={child}"))["split"]["top"], false);

    // 봇은 제안만 한다: 맨 위 별에, 맞는 노트가 있고, 기준을 넘었을 때, 별마다 하나
    let propose = |item: i64, change: Value| {
        w.post(&w.bot, "/proposals", json!({"item_id": item, "kind": "split", "change": change, "why": "식단 노트가 많아요"}))
    };
    for (item, change, want, why) in [
        (child, json!({"name": "식단", "tags": ["식단"]}), 409, "not_top_star"),
        (big, json!({"name": "식단\u{b7}기록", "tags": ["식단"]}), 400, "bad_star_name"),
        (big, json!({"tags": ["식단"]}), 400, "invalid_change"),
        (big, json!({"name": "식단", "tags": ["없는 태그"]}), 409, "nothing_to_split"),
    ] {
        let (st, got) = propose(item, change.clone());
        assert_eq!((st, got["error"].as_str()), (want, Some(why)), "{change} {got}");
    }
    let (st, p) = propose(big, json!({"name": "식단", "tags": ["식단"]}));
    assert_eq!(st, 201, "{p}");
    let pid = p["id"].as_i64().unwrap();
    let (st, got) = propose(big, json!({"name": "다른 이름", "tags": ["식단"]}));
    assert_eq!((st, got["error"].as_str()), (409, Some("split_open")), "{got}");
    // 봇은 나누지도 넘기지도 받아들이지도 못한다
    assert_eq!(w.post(&w.bot, "/stars/skip", json!({"id": big})).0, 403);
    assert_eq!(w.post(&w.bot, "/proposals/accept", json!({"id": pid})).0, 403);

    // 제안 하나: 옮겨질 노트 수와 제목
    let one = w.get(&format!("/proposal?id={pid}"));
    assert_eq!((&one["live"], &one["item"]["split"]["count"], &one["item"]["split"]["own"]), (&json!(true), &json!(3), &json!(4)), "{one}");
    assert_eq!(one["item"]["split"]["titles"].as_array().unwrap().len(), 3);
    assert_eq!(w.get(&format!("/star?id={big}"))["split"]["proposal"]["id"], pid);
    assert_eq!(w.get("/proposals")["total"], 1);

    // 받아들이기(고쳐서: 이름만 바꾼다). 나누기 묶음의 어디서는 그 제안이다
    let (st, got) = w.post(&w.owner, "/proposals/accept", json!({"id": pid, "change": {"tags": ["그냥"]}}));
    assert_eq!(st, 400, "이름 말고는 고치지 않는다 {got}");
    let (st, out) = w.post(&w.owner, "/proposals/accept", json!({"id": pid, "change": {"name": "식단 기록"}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(
        (&out["status"], &out["split"]["moved"], &out["split"]["star"]["name"]),
        (&json!("accepted"), &json!(3), &json!("식단 기록")),
        "{out}"
    );
    assert_eq!(out["split"]["set"]["source"], format!("제안 {pid}"));
    assert_eq!(out["applied"]["name"], "식단 기록");
    let sp = w.get(&format!("/star?id={big}"))["split"].clone();
    assert_eq!((&sp["own"], &sp["due"], &sp["proposal"]), (&json!(1), &json!(false), &Value::Null), "{sp}");
    let (st, got) = propose(big, json!({"name": "그냥", "ids": [1]}));
    assert_eq!((st, got["error"].as_str()), (409, Some("nothing_to_split")), "{got}");

    // 다시 늘면 다시 권한다. 그대로 두면 그때 수를 넘기기로 남겨, 기준만큼 더 늘어야 다시 권한다
    add("c2", &[("여행 가", &["여행"]), ("여행 나", &["여행"]), ("여행 다", &["여행"])]);
    let (st, p2) = propose(big, json!({"name": "여행", "tags": ["여행"]}));
    assert_eq!(st, 201, "{p2}");
    let (st, out) = w.post(&w.owner, "/proposals/reject", json!({"id": p2["id"]}));
    assert_eq!((st, &out["status"]), (200, &json!("rejected")), "{out}");
    let sp = w.get(&format!("/star?id={big}"))["split"].clone();
    assert_eq!((&sp["own"], &sp["skip"], &sp["due"]), (&json!(4), &json!(4), &json!(false)), "{sp}");
    let (st, got) = propose(big, json!({"name": "여행", "tags": ["여행"]}));
    assert_eq!((st, got["error"].as_str()), (409, Some("split_not_due")), "{got}");
    add("c3", &[("여행 라", &["여행"]), ("여행 마", &["여행"]), ("여행 바", &["여행"])]);
    assert_eq!(w.get(&format!("/star?id={big}"))["split"]["due"], true);

    // 별 판의 넘기기: 열린 제안도 함께 닫는다. 아래 별은 못 넘긴다
    let (st, p3) = propose(big, json!({"name": "여행", "tags": ["여행"]}));
    assert_eq!(st, 201, "{p3}");
    let (st, out) = w.post(&w.owner, "/stars/skip", json!({"id": big}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(
        (&out["skip"], &out["again"], &out["closed"], &out["split"]["due"]),
        (&json!(7), &json!(10), &json!(1), &json!(false)),
        "{out}"
    );
    assert_eq!(w.one(&format!("select status from core.proposals where id = {}", p3["id"])), "rejected");
    let (st, got) = w.post(&w.owner, "/stars/skip", json!({"id": child}));
    assert_eq!((st, got["error"].as_str()), (409, Some("not_top_star")), "{got}");
    assert_eq!(w.get("/stars")["stars"].as_array().unwrap().iter().find(|x| x["id"] == big).unwrap()["split_due"], false);

    // 사람이 나누면 넘기기 기록을 지운다
    let (st, out) = w.split(big, "여행", json!({"tags": ["여행"]}));
    assert_eq!((st, &out["moved"]), (200, &json!(6)), "{out}");
    assert_eq!(w.one("select value::text from core.prefs where name = 'star_split_skip'"), "{}");

    // 나중에: 제안은 그대로 열려 있고 별 판은 미룬 것을 안다
    add("c4", &[("차 가", &["차"]), ("차 나", &["차"]), ("차 다", &["차"])]);
    let (st, p4) = propose(big, json!({"name": "차", "tags": ["차"]}));
    assert_eq!(st, 201, "{p4}");
    assert_eq!(w.post(&w.owner, "/proposals/later", json!({"id": p4["id"]})).0, 200);
    let sp = w.get(&format!("/star?id={big}"))["split"].clone();
    assert_eq!((&sp["proposal"]["id"], &sp["proposal"]["later"]), (&p4["id"], &json!(true)), "{sp}");
}
