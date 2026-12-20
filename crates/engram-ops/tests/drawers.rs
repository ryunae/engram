//! 서랍: 프로젝트 행의 종류 drawer. 할 일 없는 노트 묶음이 사는 곳이다.
//! 평면(부모는 영역만, 누구의 부모도 아님), 할 일·일정은 못 삶, 이름이 겹치면 그 이름을 쓰는 행을 돌려줌.
//! 시험 DB(`rt_drawers_*`) 하나에 함수들을 차례로 돌린다.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

fn item(c: &Core, i: i64) -> Value {
    c.call(&format!("select core.item({i})"))
}

fn pj(c: &Core, title: &str, subkind: &str) -> Value {
    p(c, title, json!({"subkind": subkind}))
}

/// 종류를 바꾼다. 거절 코드, 통과하면 `None`.
fn turn(c: &Core, i: i64, subkind: &str) -> Option<String> {
    let v = item(c, i)["version"].as_i64().unwrap();
    reject(c.update(i, v, &json!({"subkind": subkind}), O))
}

fn test_drawer_row(c: &Core, ck: &mut Checks) {
    let d = pj(c, "요리", "drawer");
    ck.check_d("서랍은 프로젝트 행의 종류다", d["kind"] == "project" && d["subkind"] == "drawer", &d);
    let listed = |k: &str| ids(&c.call(&format!("select core.project_list({}, true)", lit_str(k))));
    ck.check("서랍 목록에 나온다", listed("drawer").contains(&id(&d)));
    ck.check("프로젝트 목록에는 안 나온다", !listed("project").contains(&id(&d)));
    let all = c.call("select core.project_lists(array['project', 'client', 'repo', 'area'], true)");
    ck.check_d("일이 사는 곳 목록 어디에도 없다", !all.to_string().contains("요리"), &all);
}

fn test_notes_only(c: &Core, ck: &mut Checks) {
    let area = pj(c, "살림", "area");
    pj(c, "살림 프로젝트", "project");
    let d = p(c, "살림 서랍", json!({"subkind": "drawer", "parent": id(&area)}));
    let note = o(c, "note", "된장국", json!({"project": "살림 서랍"}));
    ck.check_d("노트는 이름으로 서랍에 넣는다", note["project_id"] == d["id"], &note);
    let members = c.call(&format!("select coalesce(jsonb_agg(m), '[]') from core.member_ids({}) m", id(&area)));
    ck.check_d("서랍의 노트는 그 영역에 모인다", members.as_array().unwrap().contains(&note["id"]), &members);
    ck.check_d("노트의 영역에 서랍을 거친 영역이 뜬다", ids(&item(c, id(&note))["areas"]) == [id(&area)], &item(c, id(&note))["areas"]);

    let before = c.counts();
    let bad = |it: Value| reject(c.capture(&json!([it]), &key(), O));
    for kind in ["task", "event"] {
        let it = json!({"kind": kind, "title": "x", "day": "2026-03-10"});
        ck.check(
            format!("{kind} 는 서랍 이름으로 못 넣는다"),
            bad(with(&it, json!({"project": "살림 서랍"}))).as_deref() == Some("not_a_project"),
        );
        ck.check(
            format!("{kind} 는 서랍 번호로 못 넣는다"),
            bad(with(&it, json!({"project_id": d["id"]}))).as_deref() == Some("not_a_project"),
        );
    }
    ck.check_d("거절되면 아무것도 남지 않는다", c.counts() == before, format!("{before} {}", c.counts()));

    let t = o(c, "task", "살림 일", json!({"project": "살림 프로젝트"}));
    let moved = c.update(id(&t), t["version"].as_i64().unwrap(), &json!({"project_id": d["id"]}), O);
    ck.check("있던 할 일도 서랍으로 못 옮긴다", reject(moved).as_deref() == Some("not_a_project"));
    let loose = o(c, "note", "옮길 노트", json!({"project": "살림 프로젝트"}));
    let moved = c.update(id(&loose), loose["version"].as_i64().unwrap(), &json!({"project_id": d["id"]}), O);
    ck.check_d("있던 노트는 서랍으로 옮긴다", moved.is_ok(), format!("{moved:?}"));
}

fn test_flat(c: &Core, ck: &mut Checks) {
    let (area, pp, cl) = (pj(c, "평면 영역", "area"), pj(c, "평면 프로젝트", "project"), pj(c, "평면 거래처", "client"));
    let (d, d2) = (pj(c, "평면 서랍", "drawer"), pj(c, "평면 서랍 둘", "drawer"));
    let no = |f: &Value, t: &Value| fails(c, &link_sql(c, id(f), id(t), "parent")).as_deref() == Some("invalid_link");
    ck.check("서랍은 프로젝트 밑에 못 선다", no(&d, &pp));
    ck.check("서랍은 거래처 밑에 못 선다", no(&d, &cl));
    ck.check("서랍은 서랍 밑에 못 선다", no(&d, &d2));
    ck.check("프로젝트는 서랍 밑에 못 선다", no(&pp, &d));
    ck.check("거래처는 서랍 밑에 못 선다", no(&cl, &d));
    ck.check("영역은 서랍 밑에 못 선다", no(&area, &d));
    ck.check("서랍의 부모는 영역이다", add_link(c, id(&d), id(&area), "parent").is_ok());
    ck.check("서랍을 영역에 잇는다", add_link(c, id(&d2), id(&area), "area").is_ok());
    let before = c.counts();
    let under = |parent: &Value| reject(project(c, "밑에 만들 것", json!({"subkind": "project", "parent": id(parent)})));
    ck.check("서랍 밑에 프로젝트를 만들지 못한다", under(&d).as_deref() == Some("invalid_link"));
    let made = reject(project(c, "프로젝트 밑 서랍", json!({"subkind": "drawer", "parent": id(&pp)})));
    ck.check("프로젝트 밑에 서랍을 만들지 못한다", made.as_deref() == Some("invalid_link"));
    ck.check_d("거절되면 아무것도 남지 않는다", c.counts() == before, format!("{before} {}", c.counts()));
}

fn test_change_kind(c: &Core, ck: &mut Checks) {
    let area = pj(c, "바꿈 영역", "area");
    let plain = p(c, "노트만 든 프로젝트", json!({"subkind": "project", "parent": id(&area)}));
    o(c, "note", "바꿈 노트", json!({"project": "노트만 든 프로젝트"}));
    let got = turn(c, id(&plain), "drawer");
    ck.check_d("노트만 든 프로젝트는 서랍으로 바꾼다", got.is_none(), format!("{got:?}"));
    ck.check("서랍이 된 뒤에는 할 일을 안 받는다", {
        let it = json!([{"kind": "task", "title": "x", "project": "노트만 든 프로젝트"}]);
        reject(c.capture(&it, &key(), O)).as_deref() == Some("not_a_project")
    });
    ck.check("서랍을 밑에 둔 영역은 프로젝트로 못 바꾼다", turn(c, id(&area), "project").as_deref() == Some("invalid_change"));
    ck.check("서랍은 프로젝트로 되돌린다", turn(c, id(&plain), "project").is_none());

    let busy = pj(c, "일이 든 프로젝트", "project");
    o(c, "task", "바꿈 일", json!({"project": "일이 든 프로젝트"}));
    ck.check("할 일이 든 프로젝트는 서랍으로 못 바꾼다", turn(c, id(&busy), "drawer").as_deref() == Some("invalid_change"));
    let top = pj(c, "하위가 있는 프로젝트", "project");
    let kid = p(c, "하위 프로젝트", json!({"subkind": "project", "parent": id(&top)}));
    ck.check("하위가 있는 프로젝트는 서랍으로 못 바꾼다", turn(c, id(&top), "drawer").as_deref() == Some("invalid_change"));
    ck.check("프로젝트 밑의 프로젝트는 서랍으로 못 바꾼다", turn(c, id(&kid), "drawer").as_deref() == Some("invalid_change"));
    let who = pj(c, "바꿈 사람", "person");
    ck.check("사람은 서랍으로 못 바꾼다", turn(c, id(&who), "drawer").as_deref() == Some("invalid_change"));
}

fn test_name_taken(c: &Core, ck: &mut Checks) {
    let area = pj(c, "티블렌딩", "area");
    let note = o(c, "note", "옛 제목 노트", json!({"aliases": ["차 노트"]}));
    let before = c.counts();
    let made = reject(project(c, " 티블렌딩", json!({"subkind": "drawer"})));
    ck.check_d("있는 이름으로는 서랍을 못 만든다", made.as_deref() == Some("alias_taken") && c.counts() == before, format!("{made:?}"));
    let held = |names: Value| c.call(&format!("select core.name_holders({}::jsonb)", lit_str(&names.to_string())));
    let got = held(json!([" 티블렌딩", "차  노트", "없는 이름"]));
    ck.check_d(
        "그 이름을 쓰는 행을 종류와 함께 돌려준다",
        got == json!([{"id": area["id"], "name": "티블렌딩", "kind": "project", "subkind": "area"},
                      {"id": note["id"], "name": "옛 제목 노트", "kind": "note", "subkind": null}]),
        &got,
    );
    ck.check("비슷한 이름은 후보가 아니다", held(json!(["티블"])) == json!([]));
}

type T = fn(&Core, &mut Checks);

#[test]
fn drawers() {
    let tests: Vec<(&str, T)> = vec![
        ("test_drawer_row", test_drawer_row),
        ("test_notes_only", test_notes_only),
        ("test_flat", test_flat),
        ("test_change_kind", test_change_kind),
        ("test_name_taken", test_name_taken),
    ];
    let mut ck = Checks::new("drawers");
    let db = TestDb::migrated("drawers");
    let c = Core::new(&db);
    c.capture(&json!([{"kind": "note", "title": "시작"}]), "seed", O).unwrap();
    for (name, t) in tests {
        if let Err(e) = catch_unwind(AssertUnwindSafe(|| t(&c, &mut ck))) {
            let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            ck.check_d(name, false, msg);
        }
    }
}
