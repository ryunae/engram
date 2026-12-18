//! 프로젝트 하나를 보는 캔버스의 읽기와 프로젝트 묶기. 시험 DB 만 쓴다.

mod common;

use std::collections::BTreeSet;
use std::fs::File;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Api, Core, s, start_api, strs, truthy, with};
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

struct B<'a> {
    api: &'a Api,
    core: &'a Core<'a>,
    seq: AtomicUsize,
}

impl B<'_> {
    fn key(&self) -> String {
        format!("canvas-{}", self.seq.fetch_add(1, Ordering::SeqCst))
    }

    /// `project(c, name, subkind="project", status="진행중", parent=None)`.
    fn project(&self, name: &str, subkind: &str, status: &str, parent: Option<i64>) -> i64 {
        let c = self.core;
        c.call(&format!(
            "select core.create_project({}, {}, 'admin', {}, {}, null, {}, null, null, null, {}, null, null, null, null, {}, null)",
            lit_str(&c.host),
            c.epoch,
            lit_str(name),
            lit_str(subkind),
            lit_str(status),
            parent.map_or("null".to_owned(), |p| p.to_string()),
            lit_str(&self.key())
        ))["project"]["id"]
            .as_i64()
            .unwrap()
    }

    fn proj(&self, name: &str) -> i64 {
        self.project(name, "project", "진행중", None)
    }

    /// `task(c, title, project_name=None, **kw)`.
    fn task(&self, title: &str, project: Option<&str>, kw: Value) -> i64 {
        let mut row = json!({"kind": "task", "title": title});
        if let Some(p) = project {
            row["project"] = json!(p);
        }
        self.core.capture(&json!([with(&row, kw)]), &self.key())["items"][0]["id"].as_i64().unwrap()
    }

    /// `note(c, title, project_name=None, tags=("메모",))`.
    fn note(&self, title: &str, project: Option<&str>, tags: &[&str]) -> i64 {
        let mut row = json!({"kind": "note", "title": title, "body": "본문은 판에 싣지 않는다", "tags": tags});
        if let Some(p) = project {
            row["project"] = json!(p);
        }
        self.core.capture(&json!([row]), &self.key())["items"][0]["id"].as_i64().unwrap()
    }

    /// `board(root)`. 실패면 `{"status": s, **got}`.
    fn board(&self, root: i64) -> Value {
        let (st, got) = self.api.get(&format!("/board?id={root}"));
        if st == 200 { got } else { with(&json!({"status": st}), got) }
    }

    fn adopt(&self, child: i64, parent: i64, actor: &str) -> (u16, Value) {
        self.api.post("/parent", &json!({"actor": actor, "id": child, "parent": parent}))
    }

    fn spots(&self, root: i64, value: Value, actor: &str) -> (u16, Value) {
        self.api.post("/board/spots", &json!({"actor": actor, "id": root, "spots": value}))
    }

    fn parents(&self, child: i64) -> Value {
        self.core.db.rows(&format!("select to_id from core.links where from_id = {child} and kind = 'parent'"))
    }
}

/// `card(v, item_id)`, `kid(v, item_id)`. 없으면 null.
fn find(v: &Value, list: &str, id: i64) -> Value {
    v[list].as_array().and_then(|a| a.iter().find(|r| r["id"] == id)).cloned().unwrap_or(Value::Null)
}

fn card(v: &Value, id: i64) -> Value {
    find(v, "cards", id)
}

fn kid(v: &Value, id: i64) -> Value {
    find(v, "children", id)
}

fn titles(v: &Value) -> Vec<String> {
    v["cards"].as_array().map_or_else(Vec::new, |a| a.iter().map(|r| r["title"].as_str().unwrap_or("").to_owned()).collect())
}

fn test_spots(c: &mut Checks, b: &B) {
    let (p, t) = (b.proj("자리를 옮길 프로젝트"), b.proj("다른 프로젝트"));
    let board = |r: i64| b.api.get(&format!("/board?id={r}")).1;
    c.check("BV25 옮긴 적 없으면 자리가 비어 있다", board(p)["spots"] == json!({}));
    let mut two = json!({"open": [10, 20]});
    two[format!("k{t}")] = json!([300, 0]);
    c.check("BV26 저장한 자리를 그대로 돌려준다", b.spots(p, two.clone(), "user").0 == 200 && board(p)["spots"] == two);
    c.check("BV27 다른 판의 자리는 그대로다", board(t)["spots"] == json!({}));
    b.spots(p, json!({"done": [0, 0]}), "user");
    c.check("BV28 저장은 통째로 바꾼다", board(p)["spots"] == json!({"done": [0, 0]}));
    c.check(
        "BV29 비우면 줄이 사라진다",
        b.spots(p, json!({}), "user").0 == 200
            && board(p)["spots"] == json!({})
            && b.core.scalar(&format!("select count(*) from core.board_spots where root = {p}")) == "0",
    );
    c.check("BV30 없는 프로젝트는 404", b.spots(99999999, json!({"open": [0, 0]}), "user").0 == 404);
    c.check("BV31 모르는 actor 는 400", b.spots(p, json!({"open": [0, 0]}), "stranger").0 == 400);
    c.check("BV32 자리가 객체가 아니면 400", b.spots(p, json!([1]), "user").0 == 400);
}

/// 카드 자리(044). 열쇠 몇 개만 바꾸는 쓰기와, 자리를 준 카드가 상한 밖에서도 판에 나오는 것.
fn test_card_spots(c: &mut Checks, b: &B) {
    let p = b.proj("카드를 놓을 프로젝트");
    let board = |r: i64| b.api.get(&format!("/board?id={r}")).1;
    let patch = |root: i64, set: Value, drop: Value, actor: &str| {
        b.api.post("/board/spots/patch", &json!({"actor": actor, "id": root, "set": set, "drop": drop})).0
    };
    c.check(
        "BV40 줄이 없어도 열쇠 하나로 생긴다",
        patch(p, json!({"c11": [5, 6]}), json!([]), "user") == 200 && board(p)["spots"] == json!({"c11": [5, 6]}),
    );
    patch(p, json!({"c12": [7, 8], "own": [100, 0]}), json!([]), "user");
    c.check("BV41 다른 열쇠는 그대로 두고 더한다", board(p)["spots"] == json!({"c11": [5, 6], "c12": [7, 8], "own": [100, 0]}));
    patch(p, json!({"c11": [1, 1]}), json!(["c12", "없는 열쇠"]), "user");
    c.check("BV42 한 번에 바꾸고 지운다", board(p)["spots"] == json!({"c11": [1, 1], "own": [100, 0]}));
    c.check(
        "BV43 마지막 열쇠를 지우면 줄이 사라진다",
        patch(p, json!({}), json!(["c11", "own"]), "user") == 200
            && board(p)["spots"] == json!({})
            && b.core.scalar(&format!("select count(*) from core.board_spots where root = {p}")) == "0",
    );
    c.check("BV44 없는 프로젝트는 404", patch(99999999, json!({"c1": [0, 0]}), json!([]), "user") == 404);
    c.check("BV45 모르는 actor 는 400", patch(p, json!({"c1": [0, 0]}), json!([]), "stranger") == 400);
    c.check("BV46 set 이 객체가 아니면 400", patch(p, json!([1]), json!([]), "user") == 400);
    c.check(
        "BV47 drop 이 글자 목록이 아니면 400",
        patch(p, json!({}), json!({}), "user") == 400 && patch(p, json!({}), json!([1]), "user") == 400,
    );
    let many: serde_json::Map<String, Value> = (0..2001).map(|n| (format!("c{n}"), json!([0, 0]))).collect();
    c.check(
        "BV48 열쇠가 2000 개를 넘으면 거절하고 아무것도 안 남긴다",
        patch(p, Value::Object(many), json!([]), "user") == 400 && board(p)["spots"] == json!({}),
    );
    // 하위 프로젝트(화이트보드 줄)의 남은 일은 30 개까지만 판에 나온다. 자리를 준 일은 그 밖이어도 나온다
    let top = b.proj("상한을 볼 판");
    let kid_id = b.project("상한을 볼 하위", "project", "진행중", Some(top));
    let ids: Vec<i64> = (0..32).map(|n| b.task(&format!("하위 일 {n}"), Some("상한을 볼 하위"), json!({}))).collect();
    let shown = |v: &Value| ids.iter().filter(|id| card(v, **id) != Value::Null).count();
    let before = board(top);
    let hidden = *ids.iter().find(|id| card(&before, **id) == Value::Null).unwrap();
    c.check("BV49 자리를 주기 전에는 30 개만 나오고 2 개가 남는다", shown(&before) == 30 && kid(&before, kid_id)["more"] == 2);
    patch(top, json!({format!("c{hidden}"): [40, 40]}), json!([]), "user");
    let after = board(top);
    c.check(
        "BV50 자리를 준 카드는 상한 밖이어도 나오고 남은 수가 준다",
        shown(&after) == 31 && card(&after, hidden) != Value::Null && kid(&after, kid_id)["more"] == 1,
    );
}

fn test_tables_gone(c: &mut Checks, b: &B) {
    let left = b.core.scalar(
        "select count(*) from pg_class k join pg_namespace n on n.oid = k.relnamespace \
         where n.nspname = 'core' and k.relname in ('canvases', 'canvas_cards')",
    );
    c.check_d("BV0 자리를 저장하던 표는 없다", left == "0", left);
}

fn test_refuses_what_is_not_a_board(c: &mut Checks, b: &B) {
    let t = b.task("할 일 하나", None, json!({}));
    c.check("BV1 없는 번호나 프로젝트가 아닌 항목은 404", b.board(99999999)["status"] == 404 && b.board(t)["status"] == 404);
}

fn test_project_board(c: &mut Checks, b: &B) {
    let pid = b.proj("혼자 프로젝트");
    let me = Some("혼자 프로젝트");
    let t = b.task("남은 일", me, json!({"day": "2026-11-09"}));
    let blocked = b.task("막힌 일", me, json!({}));
    b.core.update(blocked, 1, &json!({"status": "blocked"}));
    let n = b.note("작업 노트", me, &["메모"]);
    let log = b.note("작업일지 한 줄", me, &["작업일지"]);
    let done = b.task("완료한 일", me, json!({}));
    b.core.update(done, 1, &json!({"status": "done"}));
    let gone = b.task("버린 일", me, json!({}));
    b.core.update(gone, 1, &json!({"status": "cancelled"}));
    let other = b.task("인박스 일", None, json!({}));
    let v = b.board(pid);
    let root = &v["root"];
    c.check_d(
        "BV2 판의 주인 정보가 온다",
        root["name"] == "혼자 프로젝트" && root["subkind"] == "project" && root["stage"] == "진행중",
        root,
    );
    c.check_d(
        "BV3 프로젝트의 할 일과 노트가 카드로 오고, 버린 것과 다른 곳의 항목과 작업일지는 안 온다",
        [t, blocked, n, done].iter().all(|i| truthy(&card(&v, *i)))
            && !truthy(&card(&v, gone))
            && !truthy(&card(&v, other))
            && !truthy(&card(&v, log)),
        format!("{:?}", titles(&v)),
    );
    let row = card(&v, t);
    let note_card = card(&v, n);
    c.check_d(
        "BV4 카드에는 고치기에 필요한 값이 있고 본문은 없다",
        [&row["kind"], &row["title"], &row["status"], &row["day"], &row["version"], &row["project_id"]]
            == [&json!("task"), &json!("남은 일"), &json!("todo"), &json!("2026-11-09"), &json!(1), &json!(pid)]
            && note_card.is_object()
            && note_card.get("body").is_none()
            && note_card["tags"] == json!(["메모"]),
        &row,
    );
    c.check_d(
        "BV5 주인 구역의 수를 준다",
        [&root["open"], &root["notes"], &root["done"], &root["more"]] == [&json!(2), &json!(1), &json!(1), &json!(0)],
        root,
    );
    c.check_d("BV6 묶인 프로젝트가 없으면 children 이 비어 있다", v["children"] == json!([]), &v["children"]);
}

fn test_children(c: &mut Checks, b: &B) {
    let area = b.project("큰 영역", "area", "진행중", None);
    let own = b.task("영역에 바로 붙은 일", Some("큰 영역"), json!({}));
    let live = b.project("진행 프로젝트", "project", "진행중", Some(area));
    let plan = b.project("계획 프로젝트", "project", "계획중", Some(area));
    let held = b.project("보류 프로젝트", "project", "보류", Some(area));
    let done = b.project("완료 프로젝트", "project", "완료", Some(area));
    let t = b.task("진행 프로젝트의 일", Some("진행 프로젝트"), json!({}));
    let d = b.task("완료 프로젝트의 일", Some("완료 프로젝트"), json!({}));
    let grand = b.project("손주 프로젝트", "project", "진행중", Some(live));
    let g = b.task("손주의 일", Some("손주 프로젝트"), json!({}));
    let v = b.board(area);
    let has_kid = |v: &Value, id| truthy(&kid(v, id));
    let has_card = |v: &Value, id| truthy(&card(v, id));
    c.check_d(
        "BV7 묶인 프로젝트 중 진행 중·계획 중만 구역으로 온다",
        has_kid(&v, live) && has_kid(&v, plan) && !has_kid(&v, held) && !has_kid(&v, done),
        &v["children"],
    );
    c.check_d(
        "BV8 이 프로젝트의 항목과 묶인 프로젝트의 카드가 오고, 완료 프로젝트의 카드는 안 온다",
        has_card(&v, own) && has_card(&v, t) && !has_card(&v, d),
        format!("{:?}", titles(&v)),
    );
    // 화이트보드: 손주는 줄이 없고, 그 일은 부모(하위) 줄의 카드로 온다. 사는 곳(lives)과 이름표는 손주다
    let gc = card(&v, g);
    c.check_d(
        "BV9 손주는 구역이 없고 그 일은 하위 줄의 카드로 온다",
        !has_kid(&v, grand) && gc["project_id"] == json!(live) && gc["lives"] == json!(grand) && gc["lives_name"] == "손주 프로젝트",
        &gc,
    );
    let row = kid(&v, live);
    c.check_d(
        "BV10 구역에 연결 번호와 수가 있다",
        truthy(&row["parent_link"])
            // 손주의 일도 이 줄의 카드라 남은 일이 2(자기 1 + 손주 1)다
            && [&row["open"], &row["notes"], &row["done"], &row["more"]] == [&json!(2), &json!(0), &json!(0), &json!(0)],
        &row,
    );
    let version: i64 = b.core.scalar(&format!("select version from core.items where id = {live}")).parse().unwrap();
    b.core.update(live, version, &json!({"status": "완료"}));
    let v = b.board(area);
    c.check_d("BV11 프로젝트를 완료하면 손대지 않아도 판에서 빠진다", !has_kid(&v, live) && !has_card(&v, t), &v["children"]);
    b.core.update(live, version + 1, &json!({"status": "진행중"}));
    let v = b.board(area);
    c.check("BV12 다시 진행하면 돌아온다", has_kid(&v, live) && has_card(&v, t));
}

fn test_caps(c: &mut Checks, b: &B) {
    let root = b.project("큰 주인", "area", "진행중", None);
    let child = b.project("큰 하위", "project", "진행중", Some(root));
    for (name, n_open, n_notes, n_done) in [("큰 주인", 62, 31, 13), ("큰 하위", 31, 16, 13)] {
        let open: Vec<Value> = (0..n_open).map(|k| json!({"kind": "task", "title": format!("{name} 일 {k}"), "project": name})).collect();
        b.core.capture(&json!(open), &b.key());
        for k in 0..n_notes {
            b.note(&format!("{name} 노트 {k}"), Some(name), &["메모"]);
        }
        let ends: Vec<Value> = (0..n_done).map(|k| json!({"kind": "task", "title": format!("{name} 끝 {k}"), "project": name})).collect();
        let made = b.core.capture(&json!(ends), &b.key())["items"].clone();
        for it in made.as_array().unwrap() {
            b.core.update(it["id"].as_i64().unwrap(), 1, &json!({"status": "done"}));
        }
    }
    let v = b.board(root);
    let cards = v["cards"].as_array().cloned().unwrap_or_default();
    let mine: Vec<&Value> = cards.iter().filter(|r| r["project_id"] == root).collect();
    let kids: Vec<&Value> = cards.iter().filter(|r| r["project_id"] == child).collect();
    let is_open = |r: &Value| r["kind"] == "task" && r["status"] == "todo";
    let is_note = |r: &Value| r["kind"] == "note";
    let is_done = |r: &Value| r["status"] == "done";
    let count = |rows: &[&Value]| {
        let n = |f: &dyn Fn(&Value) -> bool| rows.iter().filter(|r| f(r)).count();
        (n(&is_open), n(&is_note), n(&is_done))
    };
    c.check_d(
        "BV13 판 주인의 카드는 남은 일 60, 노트 30, 완료한 일 12 까지 온다",
        count(&mine) == (60, 30, 12) && v["root"]["more"] == 4,
        format!("{} {}", mine.len(), v["root"]),
    );
    let k = kid(&v, child);
    c.check_d(
        "BV14 묶인 프로젝트(화이트보드 줄)의 카드는 30, 15, 12 까지 오고 나머지는 수만 온다",
        count(&kids) == (30, 15, 12) && k["more"] == 3 && [&k["open"], &k["notes"], &k["done"]] == [&json!(31), &json!(16), &json!(13)],
        &k,
    );
    let newest: BTreeSet<String> = kids.iter().filter(|r| is_note(r)).map(|r| r["title"].as_str().unwrap_or("").to_owned()).collect();
    let want: BTreeSet<String> = (1..=15).map(|k| format!("큰 하위 노트 {k}")).collect();
    c.check_d("BV15 잘릴 때는 최근 노트부터 남는다", newest == want, format!("{newest:?}"));
}

fn test_links(c: &mut Checks, b: &B) {
    let area = b.project("연결 영역", "area", "진행중", None);
    let k = b.project("연결 하위", "project", "진행중", Some(area));
    let a = b.task("연결 일 가", Some("연결 영역"), json!({}));
    let bb = b.task("연결 일 나", Some("연결 하위"), json!({}));
    let far = b.task("판 밖의 일", None, json!({}));
    let made: Vec<u16> = [(a, bb), (a, k), (a, far)]
        .iter()
        .map(|(x, y)| b.api.post("/link", &json!({"actor": "user", "from": x, "to": y, "kind": "related"})).0)
        .collect();
    let v = b.board(area);
    let links = v["links"].as_array().cloned().unwrap_or_default();
    let at = |x: i64, y: i64| links.iter().find(|r| r["from"] == x && r["to"] == y);
    c.check_d(
        "BV16 판에 나온 카드와 구역 사이의 연결만 오고, 부모 연결은 안 온다",
        made == [200; 3]
            && at(a, bb).is_some()
            && at(a, k).is_some()
            && at(a, far).is_none()
            && at(a, bb).is_some_and(|r| r["label"] == "관련")
            && links.iter().all(|r| r["kind"] != "parent"),
        &v["links"],
    );
}

fn test_adopt(c: &mut Checks, b: &B) {
    let (one, two) = (b.project("묶을 영역 하나", "area", "진행중", None), b.project("묶을 영역 둘", "client", "진행중", None));
    let p = b.proj("옮겨 다닐 프로젝트");
    let (st, got) = b.adopt(p, one, "user");
    c.check_d(
        "BV17 프로젝트를 영역 아래로 묶으면 그 판에 구역으로 나온다",
        st == 200 && truthy(&got["link"]) && truthy(&kid(&b.board(one), p)),
        format!("{st} {got}"),
    );
    let again = b.adopt(p, one, "user");
    c.check_d(
        "BV18 같은 곳에 또 묶어도 하나다",
        again.0 == 200 && again.1["link"] == got["link"] && b.parents(p).as_array().map(Vec::len) == Some(1),
        format!("{again:?}"),
    );
    let (s2, got2) = b.adopt(p, two, "user");
    c.check_d(
        "BV19 다른 곳에 묶으면 앞의 묶음이 풀린다",
        s2 == 200 && !truthy(&kid(&b.board(one), p)) && truthy(&kid(&b.board(two), p)) && b.parents(p) == json!([{"to_id": two}]),
        format!("{s2} {got2} {}", b.parents(p)),
    );
    let events = b.core.scalar(&format!("select count(*) from core.link_events where from_id = {p} and kind = 'parent'"));
    c.check_d("BV20 묶고 푸는 일은 연결 기록에 남는다", events == "3", events);
    let lp = b.adopt(two, p, "user");
    c.check_d(
        "BV21 고리가 생기면 409 이고 앞의 묶음이 그대로다",
        lp.0 == 409 && lp.1["error"] == "link_cycle" && b.parents(two) == json!([]),
        format!("{lp:?}"),
    );
    let mine = b.adopt(p, p, "user");
    let t = b.task("묶을 수 없는 할 일", None, json!({}));
    let wrong = b.adopt(t, one, "user");
    c.check_d("BV22 자기 자신이나 프로젝트가 아닌 것은 400", mine.0 == 400 && wrong.0 == 400, format!("{mine:?} {wrong:?}"));
    c.check("BV23 모르는 actor 는 400", b.adopt(p, one, "stranger").0 == 400);
    c.check_d(
        "BV24 없는 프로젝트는 400 이고 묶음이 그대로다",
        b.adopt(p, 99999999, "user").0 == 400 && b.parents(p) == json!([{"to_id": two}]),
        b.parents(p),
    );
    // 작은 영역 페이지의 「큰 영역 없음」(PR 5): 빈 부모는 떼기만 하고 link 는 null 이다. 묶음이 없을 때도 된다
    let free = |child: i64| b.api.post("/parent", &json!({"actor": "user", "id": child, "parent": null}));
    let (s3, got3) = free(p);
    let (s4, got4) = free(p);
    c.check_d(
        "BV51 빈 부모는 떼기만 한다",
        s3 == 200 && got3 == json!({"link": null}) && b.parents(p) == json!([]) && s4 == 200 && got4 == json!({"link": null}),
        format!("{s3} {got3} {s4} {got4} {}", b.parents(p)),
    );
}

/// 화이트보드 판 자료: 저장소 하위는 빠지고, 끝낸 시각·줄 활동·연결 props 가 온다.
fn test_whiteboard(c: &mut Checks, b: &B) {
    let area = b.project("화이트 영역", "area", "진행중", None);
    let repo = b.project("화이트 저장소", "repo", "진행중", Some(area));
    let busy = b.project("바쁜 거래처", "project", "진행중", Some(area));
    let quiet = b.project("조용한 거래처", "project", "진행중", Some(area));
    let kept = b.project("놓아 둔 거래처", "project", "진행중", Some(area));
    let open = b.task("남은 일", Some("바쁜 거래처"), json!({}));
    let fin = b.task("끝낸 일", Some("바쁜 거래처"), json!({}));
    b.core.update(fin, 1, &json!({"status": "done"}));
    let long_ago = "2026-01-02T10:00:00+09:00";
    b.core.capture_as(
        &json!([{"kind": "note", "title": "오래된 메모", "project": "조용한 거래처"}]),
        &b.key(),
        "오래된 메모",
        "user",
        Some(long_ago),
        "user",
    );
    let old = b.core.capture_as(
        &json!([{"kind": "note", "title": "놓은 메모", "project": "놓아 둔 거래처"}]),
        &b.key(),
        "놓은 메모",
        "user",
        Some(long_ago),
        "user",
    )["items"][0]["id"]
        .as_i64()
        .unwrap();
    b.spots(area, json!({format!("c{old}"): [40, 60]}), "user");
    let (st, _) = b.api.post("/link", &json!({"actor": "user", "from": open, "to": fin, "kind": "related", "props": {"via": "canvas"}}));
    let v = b.board(area);
    c.check_d("BV30 저장소 하위는 판에 없다", !truthy(&kid(&v, repo)), &v["children"]);
    c.check_d(
        "BV31 끝낸 일에 끝낸 시각, 남은 일은 null",
        card(&v, fin)["done_at"].is_string() && card(&v, open)["done_at"].is_null(),
        &v["cards"],
    );
    c.check_d(
        "BV32 줄 활동: 남은 일이 있거나 놓아 둔 카드가 있으면 true, 오래 조용하면 false",
        kid(&v, busy)["active"] == json!(true) && kid(&v, quiet)["active"] == json!(false) && kid(&v, kept)["active"] == json!(true),
        &v["children"],
    );
    let link = v["links"].as_array().and_then(|l| l.iter().find(|r| r["from"] == open && r["to"] == fin)).cloned().unwrap_or_default();
    c.check_d("BV33 연결에 props 가 온다", st == 200 && link["props"] == json!({"via": "canvas"}), &v["links"]);
}

#[test]
fn canvas() {
    let mut c = Checks::new("canvas");
    let db = TestDb::migrated("canvas");
    let core = Core::new(&db);
    let work = Tmp::new("canvas");
    let conf = common::conf(&work, "engram.toml", &[("engram_actors", strs(&["mybot", "user", "admin"])), ("owner_actor", s("user"))]);
    let log = File::create(work.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    core.capture(&json!([{"kind": "note", "title": "시작", "tags": ["메모"]}]), "seed");
    let b = B { api: &api, core: &core, seq: AtomicUsize::new(0) };
    test_tables_gone(&mut c, &b);
    test_refuses_what_is_not_a_board(&mut c, &b);
    test_project_board(&mut c, &b);
    test_children(&mut c, &b);
    test_caps(&mut c, &b);
    test_links(&mut c, &b);
    test_spots(&mut c, &b);
    test_card_spots(&mut c, &b);
    test_adopt(&mut c, &b);
    test_whiteboard(&mut c, &b);
}
