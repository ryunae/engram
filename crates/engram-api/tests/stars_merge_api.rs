//! 겹치는 별 합치기(새 화면 별 판). 주인이 별 하나를 다른 별에 합친다(`/stars/merge`). 먼저 `GET /stars/merge` 로 옮길 노트와
//! 아래 별 수를 본다. 합치기 하나가 묶음 하나라 `/sets/revert` 로 통째로 되돌린다. 없어지는 별은 지우지 않고 보관한다.
//! 아래 별과 프로젝트가 따라가는지, 두 별에 다 붙은 노트, 고정한 큰 별, 봇 묶음(운영의 49·50·51)과 엉키지 않는지 본다.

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

    fn project(&self, auth: &str, key: &str, name: &str, subkind: &str, parent: Option<i64>) -> i64 {
        let mut b = json!({"source_key": key, "name": name, "subkind": subkind});
        if let Some(p) = parent {
            b["parent"] = json!(p);
        }
        let (st, out) = self.post(auth, "/project", b);
        assert!(st == 200 || st == 201, "{out}");
        out["project"]["id"].as_i64().unwrap()
    }

    fn area(&self, auth: &str, key: &str, name: &str, parent: Option<i64>) -> i64 {
        self.project(auth, key, name, "area", parent)
    }

    /// 항목 여럿(노트, 할 일). 주인이 적는다.
    fn items(&self, key: &str, items: Value) -> Vec<i64> {
        let (st, out) = self.post(&self.owner, "/capture", json!({"source_key": key, "said_by": "user", "text": "x", "items": items}));
        assert_eq!(st, 201, "{out}");
        out["items"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect()
    }

    fn notes(&self, key: &str, titles: &[&str]) -> Vec<i64> {
        self.items(key, titles.iter().map(|t| json!({"kind": "note", "title": t, "body": format!("{t} 글")})).collect())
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

    /// 부모(parent 연결) 번호. 없으면 0.
    fn parent(&self, id: i64) -> i64 {
        self.one(&format!("select coalesce(max(to_id), 0) from core.links where from_id = {id} and kind = 'parent'")).parse().unwrap()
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

    fn plan(&self, from: i64, into: i64) -> Value {
        self.get(&format!("/stars/merge?from={from}&into={into}&day=2026-12-28"))
    }

    /// 합치기. 답의 묶음 번호와 함께.
    fn merge(&self, from: i64, into: i64) -> (i64, Value) {
        let (st, out) = self.post(&self.owner, "/stars/merge", json!({"from": from, "into": into}));
        assert_eq!(st, 200, "{out}");
        (out["set"]["id"].as_i64().unwrap(), out)
    }

    fn pins(&self, ids: &[i64]) {
        let (st, got) = self.post(&self.owner, "/prefs", json!({"name": "star_pins", "value": ids}));
        assert_eq!(st, 200, "{got}");
    }

    fn map_pins(&self) -> Value {
        self.get("/stars?day=2026-12-28")["pins"].clone()
    }
}

#[test]
fn merging_moves_notes_sub_stars_and_projects_as_one_set() {
    let w = world("star_merge");
    let from = w.area(&w.owner, "a1", "가게 일", None);
    let sub = w.area(&w.owner, "a2", "가게 메뉴", Some(from));
    let shelved = w.area(&w.owner, "a3", "옛 메뉴", Some(from));
    let into = w.area(&w.owner, "a4", "카페 운영", None);
    let proj = w.project(&w.owner, "p1", "봄 메뉴 만들기", "project", Some(from));
    let v: i64 = w.one(&format!("select version from core.items where id = {shelved}")).parse().unwrap();
    let up = json!({"id": shelved, "expected_version": v, "changes": {"status": "보관"}});
    assert_eq!(w.api.call("PUT", "/item", Some(&up), &[("Authorization", w.owner.as_str())]).0, 200);
    let n = w.notes("c1", &["가", "나", "다", "라", "마"]);
    let t = w.items("c2", json!([{"kind": "task", "title": "재료 주문", "day": "2026-12-28"}]))[0];
    w.link(&w.owner, n[0], from);
    w.link(&w.owner, n[1], from);
    w.link(&w.owner, n[1], into);
    w.link(&w.owner, n[2], sub);
    w.link(&w.owner, n[3], into);
    w.link(&w.owner, t, from);
    // 028 앞의 옛 항목은 영역에 산다(project_id)
    w.one(&format!("update core.items set project_id = {from} where id = {} returning id", n[4]));

    // 미리 보기: 옮길 노트(두 별에 다 붙은 것은 both), 할 일, 프로젝트, 아래 별(보관한 것은 빼고)
    let p = w.plan(from, into);
    assert_eq!((&p["refuse"], &p["reverse"], &p["pin"]), (&Value::Null, &json!(true), &Value::Null), "{p}");
    assert_eq!(
        p["counts"],
        json!({"items": 4, "notes": 3, "both": 1, "tasks": 1, "events": 0, "logs": 0, "projects": 1, "subs": 1, "rest": 0}),
        "{p}"
    );
    let titles: Vec<&str> = p["notes"].as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap()).collect();
    assert_eq!(titles.len(), 3, "{p}");
    let both: Vec<&str> =
        p["notes"].as_array().unwrap().iter().filter(|x| x["both"] == json!(true)).map(|x| x["title"].as_str().unwrap()).collect();
    assert_eq!(both, ["나"], "{p}");
    assert_eq!(p["subs"], json!([{"id": sub, "name": "가게 메뉴", "notes": 1}]), "{p}");
    assert_eq!((&p["from"]["top"], &p["into"]["top"], &p["more"]), (&json!(true), &json!(true), &json!(0)), "{p}");
    assert_eq!(w.one("select count(*) from core.change_sets"), "0", "미리 보기는 쓰지 않는다");

    let (set, out) = w.merge(from, into);
    assert_eq!(out["set"]["why"], "'가게 일' 합치기: '카페 운영'에 노트 3개", "{out}");
    assert_eq!((&out["set"]["actor"], &out["set"]["source"]), (&json!("user"), &json!("별 합치기")));
    assert_eq!(
        (&out["moved"], &out["dropped"], &out["added"], &out["parents"], &out["skipped"]),
        (&json!(2), &json!(1), &json!(1), &json!(2), &json!([])),
        "{out}"
    );
    assert_eq!(
        (&out["from"], &out["into"]),
        (&json!({"id": from, "name": "가게 일"}), &json!({"id": into, "name": "카페 운영", "parent": null}))
    );
    assert_eq!((w.stars_of(n[0]), w.stars_of(n[1]), w.stars_of(n[2]), w.stars_of(t)), (vec![into], vec![into], vec![sub], vec![into]));
    assert_eq!(w.stars_of(n[4]), [into], "옛 항목은 사는 곳을 두고 영역 연결을 더한다");
    assert_eq!(w.one(&format!("select project_id from core.items where id = {}", n[4])), from.to_string());
    assert_eq!((w.parent(sub), w.parent(proj), w.parent(shelved)), (into, into, from), "보관한 아래 별은 그대로");
    assert_eq!(w.status(from), "보관");
    assert_eq!(w.one(&format!("select count(*) from core.star_merges where set_id = {set}")), "1");

    // 지도와 별 판: 합친 별은 지도에 없고, 보관한 별 판은 합친 별로 안내한다. 아래 별은 이제 into 밑이다
    let map = w.get("/stars?day=2026-12-28");
    let names: Vec<&str> = map["stars"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert!(!names.contains(&"가게 일"), "{map}");
    let page = w.get(&format!("/star?id={from}"));
    assert_eq!(page["merged"], json!({"id": into, "name": "카페 운영", "parent": null}), "{page}");
    assert_eq!(w.get(&format!("/star?id={sub}"))["parent"], json!({"id": into, "name": "카페 운영", "live": true}));
    assert_eq!(w.get(&format!("/star?id={into}"))["merged"], Value::Null);

    // 보관한 별로는 다시 못 합친다
    let (st, got) = w.post(&w.owner, "/stars/merge", json!({"from": into, "into": from}));
    assert_eq!((st, got["error"].as_str()), (409, Some("star_not_live")), "{got}");

    // 되돌리기: 통째로 돌아온다
    let back = w.revert(set);
    assert_eq!(back["kept"], json!([]), "{back}");
    assert_eq!(
        (w.stars_of(n[0]), w.stars_of(n[1]), w.stars_of(n[2]), w.stars_of(t)),
        (vec![from], vec![from, into], vec![sub], vec![from])
    );
    assert!(w.stars_of(n[4]).is_empty());
    assert_eq!((w.parent(sub), w.parent(proj), w.parent(shelved)), (from, from, from));
    assert_ne!(w.status(from), "보관");
    assert_eq!(w.get(&format!("/star?id={from}"))["merged"], Value::Null);
}

#[test]
fn merge_refusals_leave_no_set() {
    let w = world("star_merge_refuse");
    let big = w.area(&w.owner, "a1", "큰 별", None);
    let kid = w.area(&w.owner, "a2", "큰 별 아래", Some(big));
    let other = w.area(&w.owner, "a3", "다른 큰 별", None);
    let other_kid = w.area(&w.owner, "a4", "다른 아래", Some(other));
    let gone = w.area(&w.owner, "a5", "보관한 별", None);
    let v: i64 = w.one(&format!("select version from core.items where id = {gone}")).parse().unwrap();
    let up = json!({"id": gone, "expected_version": v, "changes": {"status": "보관"}});
    assert_eq!(w.api.call("PUT", "/item", Some(&up), &[("Authorization", w.owner.as_str())]).0, 200);
    let n = w.notes("c1", &["가"]);
    w.link(&w.owner, n[0], big);

    let (st, got) = w.post(&w.bot, "/stars/merge", json!({"from": big, "into": other}));
    assert_eq!(st, 403, "{got}");
    for (body, want, why) in [
        (json!({"from": big}), 400, None),
        (json!({"from": "1", "into": other}), 400, None),
        (json!({"from": n[0], "into": other}), 404, Some("not_found")),
        (json!({"from": big, "into": big}), 409, Some("same_star")),
        (json!({"from": big, "into": gone}), 409, Some("star_not_live")),
        (json!({"from": gone, "into": big}), 409, Some("star_not_live")),
        // 아래 별이 있는 별은 아래 별에 못 합친다(영역은 두 단계까지). 자기 아래 별에도
        (json!({"from": big, "into": other_kid}), 409, Some("into_sub_star")),
        (json!({"from": big, "into": kid}), 409, Some("into_sub_star")),
    ] {
        let (st, got) = w.post(&w.owner, "/stars/merge", body.clone());
        assert_eq!(st, want, "{body} {got}");
        if let Some(why) = why {
            assert_eq!(got["error"].as_str(), Some(why), "{body} {got}");
        }
    }
    assert_eq!(w.one("select count(*) from core.change_sets"), "0", "거절되면 묶음을 남기지 않는다");

    // 미리 보기는 거절 까닭과 반대로 합칠 수 있는지를 알린다
    let p = w.plan(big, other_kid);
    assert_eq!((&p["refuse"], &p["reverse"]), (&json!("into_sub_star"), &json!(true)), "{p}");
    assert_eq!(p["into"]["parent"], json!({"id": other, "name": "다른 큰 별", "live": true}), "{p}");
    let p = w.plan(big, big);
    assert_eq!((&p["refuse"], &p["reverse"]), (&json!("same_star"), &json!(false)), "{p}");
    let (st, _) = w.api.call("GET", &format!("/stars/merge?from={big}"), None, &[("Authorization", w.owner.as_str())]);
    assert_eq!(st, 400);
    let (st, _) = w.api.call("GET", &format!("/stars/merge?from={big}&into={}", n[0]), None, &[("Authorization", w.owner.as_str())]);
    assert_eq!(st, 404);

    // 아래 별을 큰 별에 합치면 그 별은 큰 별 밑에서 보관된다. 아래 별 없는 큰 별은 아래 별에 합쳐도 된다
    let (_, out) = w.merge(kid, other);
    assert_eq!(out["into"]["parent"], Value::Null, "{out}");
    let (_, out) = w.merge(big, other_kid);
    assert_eq!(out["into"]["parent"], json!({"id": other, "name": "다른 큰 별"}), "{out}");
    assert_eq!(w.stars_of(n[0]), [other_kid]);
}

#[test]
fn pinned_star_hands_its_place_to_the_merged_star() {
    let w = world("star_merge_pins");
    let a = w.area(&w.owner, "a1", "가 별", None);
    let b = w.area(&w.owner, "a2", "나 별", None);
    let c = w.area(&w.owner, "a3", "다 별", None);
    let d = w.area(&w.owner, "a4", "라 별", None);
    let d_kid = w.area(&w.owner, "a5", "라 아래", Some(d));
    w.pins(&[a, c, b]);
    assert_eq!(w.map_pins(), json!([a, c, b]));

    // 고정한 별을 고정 안 한 별에: 그 자리를 잇는다
    assert_eq!(w.plan(a, d)["pin"], "move");
    let (m1, _) = w.merge(a, d);
    assert_eq!(w.map_pins(), json!([d, c, b]));
    // 고정한 별끼리: 앞자리 하나만 남는다
    assert_eq!(w.plan(c, b)["pin"], "same");
    let (m2, _) = w.merge(c, b);
    assert_eq!(w.map_pins(), json!([d, b]));
    // 고정은 고치지 않는다
    assert_eq!(w.one("select value::text from core.prefs where name = 'star_pins'"), format!("[{a}, {c}, {b}]"));
    // 합쳐 넘겨받은 자리도 고정으로 센다. 아래 별에 합치면 고정이 풀린다
    let p = w.plan(d, d_kid);
    assert_eq!((&p["from"]["pinned"], &p["pin"], &p["refuse"]), (&json!(true), &json!("drop"), &json!("into_sub_star")), "{p}");
    let p = w.plan(b, d_kid);
    assert_eq!((&p["pin"], &p["refuse"]), (&json!("drop"), &Value::Null), "{p}");
    let (m3, _) = w.merge(b, d_kid);
    assert_eq!(w.map_pins(), json!([d]));

    // 되돌리면 저절로 돌아온다. 늦은 것부터
    w.revert(m3);
    assert_eq!(w.map_pins(), json!([d, b]));
    w.revert(m2);
    assert_eq!(w.map_pins(), json!([d, c, b]));
    w.revert(m1);
    assert_eq!(w.map_pins(), json!([a, c, b]));
}

#[test]
fn a_merged_star_merged_again_reverts_latest_first() {
    let w = world("star_merge_chain");
    let a = w.area(&w.owner, "a1", "가 별", None);
    let b = w.area(&w.owner, "a2", "나 별", None);
    let c = w.area(&w.owner, "a3", "다 별", None);
    let n = w.notes("c1", &["가", "나"]);
    w.link(&w.owner, n[0], a);
    w.link(&w.owner, n[1], b);
    let (m1, _) = w.merge(a, b);
    let (m2, out) = w.merge(b, c);
    assert_eq!(out["set"]["why"], "'나 별' 합치기: '다 별'에 노트 2개", "{out}");
    assert_eq!((w.stars_of(n[0]), w.stars_of(n[1])), (vec![c], vec![c]));
    // 처음 합친 별의 판도 끝까지 따라간다
    assert_eq!(w.get(&format!("/star?id={a}"))["merged"]["id"], json!(c));

    let (st, got) = w.post(&w.owner, "/sets/revert", json!({"id": m1}));
    assert_eq!((st, got["error"].as_str()), (409, Some("merge_later")), "{got}");
    w.revert(m2);
    assert_eq!(w.get(&format!("/star?id={a}"))["merged"]["id"], json!(b));
    let out = w.revert(m1);
    assert_eq!(out["kept"], json!([]), "{out}");
    assert_eq!((w.stars_of(n[0]), w.stars_of(n[1])), (vec![a], vec![b]));
    assert!(w.status(a) != "보관" && w.status(b) != "보관");
}

/// 운영의 별 붙이기처럼 봇이 별을 만들고 노트를 붙인 뒤(묶음 49), 사람이 그 별을 자기 별에 합친다.
/// 봇 묶음을 먼저 되돌려도, 합치기를 먼저 되돌려도 막히지 않고 봇 것이 남지 않는다.
#[test]
fn merging_bot_stars_does_not_tangle_with_the_bot_sets() {
    // 1. 봇 묶음 먼저: 사람이 옮긴 연결은 into 에 남고 봇이 만든 별은 보관으로 남는다. 그 뒤 합치기를 되돌려도 빈 별이 살아나지 않는다
    let w = world("star_merge_bots");
    let mine = w.area(&w.owner, "o1", "내 별", None);
    let n = w.notes("c1", &["n0", "n1", "n2"]);
    w.link(&w.owner, n[2], mine);
    let star = w.area(&w.bot, "b1", "봇 별", None);
    w.link(&w.bot, n[0], star);
    w.link(&w.bot, n[1], star);
    let bot = w.last_set();
    w.age(bot);
    let (m, _) = w.merge(star, mine);
    assert_eq!((w.stars_of(n[0]), w.stars_of(n[1])), (vec![mine], vec![mine]));
    let out = w.revert(bot);
    assert_eq!(out["links"], json!(0), "봇이 붙인 연결은 이미 사람이 옮겼다 {out}");
    let kept: Vec<&str> = out["kept"].as_array().unwrap().iter().map(|k| k["why"].as_str().unwrap()).collect();
    assert_eq!(kept, ["changed_after"], "{out}");
    assert_eq!((w.stars_of(n[0]), w.stars_of(n[1]), w.status(star)), (vec![mine], vec![mine], "보관".to_owned()));
    let out = w.revert(m);
    assert_eq!(out["links"], json!(2), "into 에 붙인 둘만 뗀다 {out}");
    let why: Vec<&str> = out["kept"].as_array().unwrap().iter().map(|k| k["why"].as_str().unwrap()).collect();
    assert_eq!(why, ["set_reverted", "set_reverted"], "{out}");
    assert!(w.stars_of(n[0]).is_empty() && w.stars_of(n[1]).is_empty());
    assert_eq!(w.status(star), "보관", "만든 봇 묶음을 되돌린 별은 살리지 않는다");
    assert_eq!(w.stars_of(n[2]), [mine]);

    // 2. 합치기 먼저: 연결은 봇 묶음 것으로 돌아오고, 그 뒤 봇 묶음을 되돌리면 봇이 붙이기 앞으로 돌아간다
    let w = world("star_merge_bots_undo");
    let mine = w.area(&w.owner, "o1", "내 별", None);
    let n = w.notes("c1", &["n0", "n1"]);
    let star = w.area(&w.bot, "b1", "봇 별", None);
    w.link(&w.bot, n[0], star);
    w.link(&w.bot, n[1], mine);
    let bot = w.last_set();
    w.age(bot);
    let (m, _) = w.merge(star, mine);
    let out = w.revert(m);
    assert_eq!(out["kept"], json!([]), "{out}");
    assert_eq!((w.stars_of(n[0]), w.status(star) != "보관"), (vec![star], true));
    let back = w.one(&format!(
        "select e.set_id from core.links l join core.link_events e on e.link_id = l.id and e.op = 'add' \
         where l.from_id = {} and l.to_id = {star}",
        n[0]
    ));
    assert_eq!(back, bot.to_string(), "다시 붙인 연결은 봇 묶음 것");
    let out = w.revert(bot);
    assert_eq!(out["kept"], json!([]), "{out}");
    assert!(w.stars_of(n[0]).is_empty() && w.stars_of(n[1]).is_empty());
    assert_eq!(w.status(star), "보관");

    // 3. 봇이 사람 별에 붙인 노트를 사람이 다른 별로 합쳐 옮기면, 봇 묶음을 되돌려도 옮긴 연결은 남는다(사람이 받아들인 것)
    let w = world("star_merge_bots_keep");
    let a = w.area(&w.owner, "o1", "가 별", None);
    let b = w.area(&w.owner, "o2", "나 별", None);
    let n = w.notes("c1", &["n0"]);
    w.link(&w.bot, n[0], a);
    let bot = w.last_set();
    w.age(bot);
    let (m, _) = w.merge(a, b);
    let out = w.revert(bot);
    assert_eq!((&out["links"], &out["kept"]), (&json!(0), &json!([])), "{out}");
    assert_eq!(w.stars_of(n[0]), [b]);
    // 그 뒤 합치기를 되돌리면 봇 연결은 다시 붙지 않고, 사람이 만든 별은 살아난다
    let out = w.revert(m);
    assert_eq!(out["kept"][0]["why"], "set_reverted", "{out}");
    assert!(w.stars_of(n[0]).is_empty());
    assert_ne!(w.status(a), "보관");
}
