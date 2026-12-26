//! 잘못 붙은 별 고치기(새 화면 별 판과 항목 화면). 주인이 노트를 별에서 떼거나 다른 별로 옮기고(`/stars/fix`), 별 이름을 바꾼다
//! (`/stars/rename`). 고치기 하나가 묶음 하나라 `/sets/revert` 로 되돌린다.
//! 운영의 별 붙이기(봇 묶음 셋, 되돌리기는 늦은 것부터)처럼 봇이 붙인 뒤 사람이 고쳐도, 봇 묶음을 되돌릴 때 사람이 고친 것이
//! 덮이지 않고 되돌리기도 막히지 않는지, 사람이 고친 것을 되돌린 뒤 봇 묶음을 되돌려도 봇 것이 남지 않는지 본다.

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

    /// 노트 여럿. 주인이 적는다.
    fn notes(&self, key: &str, titles: &[&str]) -> Vec<i64> {
        let items: Vec<Value> = titles.iter().map(|t| json!({"kind": "note", "title": t, "body": format!("{t} 글")})).collect();
        let (st, out) = self.post(&self.owner, "/capture", json!({"source_key": key, "said_by": "user", "text": "x", "items": items}));
        assert_eq!(st, 201, "{out}");
        out["items"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect()
    }

    fn link(&self, auth: &str, from: i64, to: i64) {
        let (st, got) = self.post(auth, "/link", json!({"from": from, "to": to, "kind": "area"}));
        assert!(st == 200 || st == 201, "{st} {got}");
    }

    /// 봇이 이름을 바꾼다(운영 묶음 49 가 옛 영역 이름을 바꾼 것처럼).
    fn bot_rename(&self, id: i64, name: &str) {
        let v: i64 = self.one(&format!("select version from core.items where id = {id}")).parse().unwrap();
        let up = json!({"id": id, "expected_version": v, "changes": {"title": name}});
        let (st, got) = self.api.call("PUT", "/item", Some(&up), &[("Authorization", self.bot.as_str())]);
        assert_eq!(st, 200, "{got}");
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

    fn title(&self, id: i64) -> String {
        self.one(&format!("select title from core.items where id = {id}"))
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

    /// 고치기. 답의 묶음 번호와 함께.
    fn fix(&self, body: Value) -> (i64, Value) {
        let (st, out) = self.post(&self.owner, "/stars/fix", body);
        assert_eq!(st, 200, "{out}");
        (out["set"]["id"].as_i64().unwrap(), out)
    }

    fn rename(&self, id: i64, name: &str) -> i64 {
        let (st, out) = self.post(&self.owner, "/stars/rename", json!({"id": id, "name": name}));
        assert_eq!(st, 200, "{out}");
        out["set"]["id"].as_i64().unwrap()
    }

    fn alias_of(&self, name: &str) -> String {
        self.one(&format!("select coalesce(max(item_id)::text, '-') from core.aliases where alias = '{name}'"))
    }
}

#[test]
fn owner_detaches_and_moves_notes_as_one_set() {
    let w = world("star_fix");
    let big = w.area(&w.owner, "a1", "예시 큰 별", None);
    let sub = w.area(&w.owner, "a2", "예시 아래 별", Some(big));
    let other = w.area(&w.owner, "a3", "다른 별", None);
    let gone = w.area(&w.owner, "a4", "보관한 별", None);
    let v: i64 = w.one(&format!("select version from core.items where id = {gone}")).parse().unwrap();
    let up = json!({"id": gone, "expected_version": v, "changes": {"status": "보관"}});
    assert_eq!(w.api.call("PUT", "/item", Some(&up), &[("Authorization", w.owner.as_str())]).0, 200);
    let n = w.notes("c1", &["가", "나", "다", "라", "마"]);
    w.link(&w.owner, n[0], big);
    w.link(&w.owner, n[1], big);
    w.link(&w.owner, n[2], sub);
    w.link(&w.owner, n[3], big);
    w.link(&w.owner, n[3], sub);
    assert_eq!(w.one("select count(*) from core.change_sets"), "0", "주인 쓰기는 묶지 않는다");

    // 주인만 한다. 칸이 틀리면 400, 같은 별이나 보관한 별로는 옮기지 않는다
    let (st, got) = w.post(&w.bot, "/stars/fix", json!({"items": [n[0]], "from": [big]}));
    assert_eq!(st, 403, "{got}");
    for (body, want, why) in [
        (json!({"items": [], "from": [big]}), 400, None),
        (json!({"items": [n[0]], "from": big}), 400, None),
        (json!({"items": ["1"], "from": [big]}), 400, None),
        (json!({"items": [n[0]], "from": [big], "deep": "yes"}), 400, None),
        (json!({"items": [n[0]], "from": [n[1]]}), 404, Some("not_found")),
        (json!({"items": [big], "from": [other]}), 400, Some("invalid_change")),
        (json!({"items": [n[0]], "from": [big], "to": big}), 409, Some("same_star")),
        (json!({"items": [n[0]], "from": [big], "to": gone}), 409, Some("star_not_live")),
        (json!({"items": [n[4]], "from": [big]}), 409, Some("nothing_to_fix")),
    ] {
        let (st, got) = w.post(&w.owner, "/stars/fix", body.clone());
        assert_eq!(st, want, "{body} {got}");
        if let Some(why) = why {
            assert_eq!(got["error"].as_str(), Some(why), "{body} {got}");
        }
    }
    assert_eq!(w.one("select count(*) from core.change_sets"), "0", "거절되면 묶음을 남기지 않는다");

    // 큰 별 판에서 옮기기(deep): 아래 별 연결도 떼고 다른 별에 붙인다. 붙지 않은 노트는 건너뛴다
    let (set, out) = w.fix(json!({"items": [n[0], n[2], n[3], n[4]], "from": [big], "to": other, "deep": true}));
    assert_eq!((&out["items"], &out["removed"], &out["added"]), (&json!(3), &json!(4), &json!(3)), "{out}");
    assert_eq!(out["skipped"], json!([{"id": n[4], "title": "마", "why": "not_linked"}]), "{out}");
    assert_eq!((&out["from"], &out["to"]), (&json!([{"id": big, "name": "예시 큰 별"}]), &json!({"id": other, "name": "다른 별"})));
    assert_eq!(out["set"]["why"], "'예시 큰 별' 떼고 '다른 별' 붙이기: 노트 3개");
    assert_eq!((&out["set"]["actor"], &out["set"]["source"]), (&json!("user"), &json!("별 고치기")));
    assert_eq!((w.stars_of(n[0]), w.stars_of(n[2]), w.stars_of(n[3])), (vec![other], vec![other], vec![other]));
    assert_eq!(w.one(&format!("select count(*) from core.link_events where set_id = {set}")), "7");

    // 고른 별만(deep 없이): 큰 별에서 그 아래 별로
    let (move_down, out) = w.fix(json!({"items": [n[1]], "from": [big], "to": sub}));
    assert_eq!((&out["removed"], &out["added"]), (&json!(1), &json!(1)), "{out}");
    assert_eq!(w.stars_of(n[1]), [sub]);
    // 이미 옮길 별에만 있으면 할 것이 없다
    let (st, got) = w.post(&w.owner, "/stars/fix", json!({"items": [n[1]], "from": [big], "to": sub, "deep": true}));
    assert_eq!((st, got["error"].as_str()), (409, Some("nothing_to_fix")), "{got}");
    // 떼기만
    let (detach, out) = w.fix(json!({"items": [n[1]], "from": [sub]}));
    assert_eq!((&out["removed"], &out["added"], &out["to"]), (&json!(1), &json!(0), &json!(null)), "{out}");
    assert_eq!(out["set"]["why"], "'예시 아래 별' 떼기: 노트 1개");
    assert!(w.stars_of(n[1]).is_empty());

    // 되돌리기: 뒤의 것부터. 뗀 연결은 다시 붙고 붙인 연결은 떨어진다
    let out = w.revert(detach);
    assert_eq!((&out["links"], &out["kept"]), (&json!(1), &json!([])), "{out}");
    assert_eq!(w.stars_of(n[1]), [sub]);
    w.revert(move_down);
    assert_eq!(w.stars_of(n[1]), [big]);
    let out = w.revert(set);
    assert_eq!((&out["links"], &out["kept"]), (&json!(7), &json!([])), "{out}");
    assert_eq!((w.stars_of(n[0]), w.stars_of(n[2]), w.stars_of(n[3])), (vec![big], vec![sub], vec![big, sub]));
}

#[test]
fn renaming_a_star_keeps_the_old_name_as_an_alias_and_reverts() {
    let w = world("star_rename");
    let star = w.area(&w.owner, "a1", "옛 이름", None);
    let other = w.area(&w.owner, "a2", "다른 별", None);
    let (st, got) = w.post(&w.bot, "/stars/rename", json!({"id": star, "name": "새 이름"}));
    assert_eq!(st, 403, "{got}");
    for (name, want, why) in [
        ("새\u{b7}이름", 400, "bad_star_name"),
        ("새/이름", 400, "bad_star_name"),
        ("_새", 400, "bad_star_name"),
        (" ", 400, "bad_star_name"),
        ("옛 이름", 409, "same_name"),
        ("다른 별", 409, "alias_taken"),
    ] {
        let (st, got) = w.post(&w.owner, "/stars/rename", json!({"id": star, "name": name}));
        assert_eq!((st, got["error"].as_str()), (want, Some(why)), "{name} {got}");
    }
    let (st, got) = w.post(&w.owner, "/stars/rename", json!({"id": other + 1000, "name": "아무"}));
    assert_eq!(st, 404, "{got}");
    assert_eq!(w.one("select count(*) from core.change_sets"), "0");

    let (st, out) = w.post(&w.owner, "/stars/rename", json!({"id": star, "name": " 새 이름 "}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(out["star"], json!({"id": star, "name": "새 이름", "old": "옛 이름", "parent": null}), "{out}");
    assert_eq!(out["set"]["why"], "'옛 이름' 이름 바꾸기: '새 이름'");
    assert_eq!(w.title(star), "새 이름");
    assert_eq!((w.alias_of("새 이름"), w.alias_of("옛 이름")), (star.to_string(), star.to_string()), "옛 이름으로도 찾힌다");

    let out = w.revert(out["set"]["id"].as_i64().unwrap());
    assert_eq!((&out["items"], &out["aliases"], &out["kept"]), (&json!(1), &json!(1), &json!([])), "{out}");
    assert_eq!((w.title(star), w.alias_of("새 이름")), ("옛 이름".to_owned(), "-".to_owned()));
}

/// 운영의 별 붙이기처럼 봇 묶음 셋: A 가 큰 별과 아래 별을 만들고 옛 영역 이름을 바꾸고 노트를 붙인다(49), B 가 더 붙인다(50),
/// C 가 제목 낱말로 짐작해 붙인다(51). 사람이 틀린 것을 떼고 옮기고 이름을 바꾼 뒤 C, B, A 차례로 되돌린다.
#[test]
fn human_fixes_survive_reverting_the_bot_sets() {
    let w = world("star_fix_bots");
    let me = w.area(&w.owner, "o1", "옛 영역", None);
    let n = w.notes("c1", &["n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7", "n8"]);
    w.link(&w.owner, n[8], me);
    let big = w.area(&w.bot, "b1", "마케팅 일", None);
    let sub = w.area(&w.bot, "b2", "광고", Some(big));
    w.bot_rename(me, "나");
    w.link(&w.bot, n[0], big);
    w.link(&w.bot, n[1], big);
    w.link(&w.bot, n[2], sub);
    w.link(&w.bot, n[3], me);
    let a = w.last_set();
    w.age(a);
    w.link(&w.bot, n[4], big);
    w.link(&w.bot, n[5], sub);
    let b = w.last_set();
    w.age(b);
    w.link(&w.bot, n[6], me);
    w.link(&w.bot, n[7], sub);
    let c = w.last_set();
    w.age(c);
    assert!(a < b && b < c);

    // 사람이 고친다: 틀린 것 옮기기와 떼기, 큰 별에서 아래 별로, 봇이 만든 별과 봇이 바꾼 이름을 다시 바꾸기
    w.fix(json!({"items": [n[7]], "from": [sub], "to": me}));
    w.fix(json!({"items": [n[6]], "from": [me]}));
    w.fix(json!({"items": [n[0]], "from": [big], "to": sub, "deep": true}));
    w.rename(sub, "광고 운영");
    w.rename(me, "나 자신");

    // 봇 묶음은 늦은 것부터 되돌린다. 어느 것도 막히지 않는다
    let out = w.revert(c);
    assert_eq!((&out["links"], &out["kept"]), (&json!(0), &json!([])), "C 가 붙인 둘은 사람이 이미 뗐다 {out}");
    let out = w.revert(b);
    assert_eq!((&out["links"], &out["kept"]), (&json!(2), &json!([])), "{out}");
    let out = w.revert(a);
    let kept = out["kept"].as_array().unwrap().clone();
    let why = |id: i64, field: &str| {
        kept.iter().find(|k| k["item_id"] == json!(id) && k["field"] == json!(field)).map(|k| k["why"].as_str().unwrap().to_owned())
    };
    assert_eq!(why(sub, "made").as_deref(), Some("changed_after"), "{out}");
    assert_eq!(why(me, "title").as_deref(), Some("changed_after"), "{out}");
    assert_eq!(kept.len(), 2, "{out}");

    // 사람이 고친 것은 그대로, 봇이 붙인 것은 모두 떨어졌다
    assert_eq!((w.stars_of(n[7]), w.stars_of(n[6]), w.stars_of(n[0])), (vec![me], vec![], vec![sub]));
    for id in [n[1], n[2], n[3], n[4], n[5]] {
        assert!(w.stars_of(id).is_empty(), "{id}");
    }
    assert_eq!(w.stars_of(n[8]), [me], "봇 앞부터 있던 연결");
    assert_eq!((w.title(sub), w.title(me)), ("광고 운영".to_owned(), "나 자신".to_owned()));
    assert_ne!(w.status(sub), "보관", "사람이 이름을 바꾼 별은 산다");
    assert_eq!(w.status(big), "보관");
    assert_eq!(w.one("select count(*) from core.links where kind = 'parent'"), "0", "봇이 단 아래 별 연결");
}

/// 사람이 고친 것을 되돌린 뒤 봇 묶음을 되돌리면 봇이 붙이기 앞으로 돌아간다(다시 붙은 연결은 처음 붙인 봇 묶음 것이다).
#[test]
fn undoing_fixes_gives_the_bot_links_back_to_their_set() {
    let w = world("star_fix_undo");
    let old = w.area(&w.owner, "o1", "옛 이름", None);
    let n = w.notes("c1", &["n0", "n1"]);
    let star = w.area(&w.bot, "b1", "봇 별", None);
    w.bot_rename(old, "봇 이름");
    w.link(&w.bot, n[0], star);
    w.link(&w.bot, n[1], star);
    let a = w.last_set();
    w.age(a);

    let (f, _) = w.fix(json!({"items": [n[0]], "from": [star], "to": old}));
    let r1 = w.rename(star, "사람 별");
    let r2 = w.rename(old, "사람 이름");
    for set in [r2, r1, f] {
        let out = w.revert(set);
        assert_eq!(out["kept"], json!([]), "{out}");
    }
    assert_eq!((w.title(star), w.title(old), w.stars_of(n[0])), ("봇 별".to_owned(), "봇 이름".to_owned(), vec![star]));
    let back = w.one(&format!(
        "select e.set_id from core.links l join core.link_events e on e.link_id = l.id and e.op = 'add' \
         where l.from_id = {} and l.to_id = {star}",
        n[0]
    ));
    assert_eq!(back, a.to_string(), "다시 붙인 연결은 봇 묶음 것");

    let out = w.revert(a);
    assert_eq!((&out["links"], &out["kept"]), (&json!(2), &json!([])), "{out}");
    assert!(w.stars_of(n[0]).is_empty() && w.stars_of(n[1]).is_empty());
    assert_eq!((w.status(star), w.title(old)), ("보관".to_owned(), "옛 이름".to_owned()), "사람이 되돌린 이름은 손대지 않은 것");
}

/// 봇 묶음을 먼저 되돌린 뒤 사람이 고친 것을 되돌리면, 봇이 붙였던 연결은 다시 붙이지 않는다.
#[test]
fn undoing_a_fix_after_the_bot_set_is_gone_does_not_bring_the_bot_back() {
    let w = world("star_fix_late");
    let n = w.notes("c1", &["n0", "n1"]);
    let star = w.area(&w.bot, "b1", "봇 별", None);
    w.link(&w.bot, n[0], star);
    w.link(&w.bot, n[1], star);
    let a = w.last_set();
    w.age(a);
    let (f, _) = w.fix(json!({"items": [n[1]], "from": [star]}));
    let out = w.revert(a);
    assert_eq!((&out["links"], &out["kept"]), (&json!(1), &json!([])), "{out}");
    assert_eq!(w.status(star), "보관");
    let out = w.revert(f);
    assert_eq!(out["links"], json!(0), "{out}");
    assert_eq!(out["kept"][0]["why"], "set_reverted", "{out}");
    assert_eq!(out["kept"][0]["set"], a, "{out}");
    assert!(w.stars_of(n[1]).is_empty());
}

/// 사람이 봇이 만든 별로 노트를 옮겼으면, 그 봇 묶음을 되돌려도 그 별은 보관하지 않는다(옮긴 노트가 보관된 별에 남지 않게).
#[test]
fn a_bot_made_star_that_took_moved_notes_stays() {
    let w = world("star_fix_into");
    let mine = w.area(&w.owner, "o1", "내 별", None);
    let n = w.notes("c1", &["n0", "n1"]);
    w.link(&w.owner, n[1], mine);
    let star = w.area(&w.bot, "b1", "봇 별", None);
    w.link(&w.bot, n[0], star);
    let a = w.last_set();
    w.age(a);
    w.fix(json!({"items": [n[1]], "from": [mine], "to": star}));
    let out = w.revert(a);
    assert_eq!(
        out["kept"],
        json!([{"item_id": star, "title": "봇 별", "kind": "project", "field": "made", "why": "linked_after"}]),
        "{out}"
    );
    assert_ne!(w.status(star), "보관");
    assert_eq!((w.stars_of(n[0]), w.stars_of(n[1])), (vec![], vec![star]));
}
