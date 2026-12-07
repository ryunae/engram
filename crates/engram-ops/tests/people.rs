//! 사람과 장소(088): 프로젝트 행의 종류 person, place. 일이 사는 곳이 아니라 with 연결로 붙는다.
//! 판, + 찾기, 부모와 영역 연결, 일의 프로젝트 칸에 들어가지 않는지 본다. 시험 DB(`rt_people_*`) 하나에 함수들을 차례로 돌린다.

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

fn with_ids(it: &Value) -> Vec<i64> {
    let mut v = ids(&it["with"]);
    v.sort();
    v
}

fn listed(c: &Core, subkind: &str) -> Vec<i64> {
    ids(&c.call(&format!("select core.project_list({}, true)", lit_str(subkind))))
}

fn test_person_row(c: &Core, ck: &mut Checks) {
    let kim = pj(c, "김원장", "person");
    let room = pj(c, "A치과 회의실", "place");
    let row = c.rows(&format!("select subkind, type from core.items where id = {}", id(&kim)));
    ck.check_d("사람은 제 틀 「사람」을 쓴다", row[0] == json!({"subkind": "person", "type": "사람"}), &row);
    ck.check_d("새 사람은 활성이다", kim["status"] == "활성", &kim["status"]);
    ck.check_d("장소는 제 틀 「장소」를 쓴다", c.scalar(&format!("select type from core.items where id = {}", id(&room))) == "장소", &room);
    ck.check("사람 목록에 나온다", listed(c, "person").contains(&id(&kim)));
    ck.check("장소 목록에 나온다", listed(c, "place").contains(&id(&room)));
    ck.check("프로젝트 목록에는 안 나온다", !listed(c, "project").contains(&id(&kim)));
    let all = c.call("select core.project_lists(array['project', 'client', 'repo', 'area'], true)");
    ck.check_d("일이 사는 곳 목록 어디에도 없다", !all.to_string().contains("김원장"), &all);
    ck.check("이름은 DB 전체에서 하나다", reject(project(c, "김원장", json!({"subkind": "project"}))).as_deref() == Some("alias_taken"));
    let kept = c.update(id(&kim), kim["version"].as_i64().unwrap(), &json!({"status": "보관"}), O);
    ck.check_d("보관할 수 있다", kept.is_ok(), format!("{kept:?}"));
    ck.check("보관한 사람은 열린 목록에 없다", !ids(&c.call("select core.project_list('person', false)")).contains(&id(&kim)));
    c.update(id(&kim), kept.unwrap()["item"]["version"].as_i64().unwrap(), &json!({"status": "활성"}), O).unwrap();
}

fn test_not_a_home(c: &Core, ck: &mut Checks) {
    let who = pj(c, "사는 곳 아님", "person");
    let got = c.call(&format!("select core.resolve_project({})", lit_str("사는 곳 아님")));
    ck.check_d("+ 찾기는 사람을 찾지 않는다", got.get("id").is_none() && ids(&got["candidates"]).is_empty(), &got);
    let bad = |it: Value| reject(c.capture(&json!([it]), &key(), O));
    ck.check(
        "프로젝트 칸에 사람 이름을 주면 unknown_project 다",
        bad(json!({"kind": "task", "title": "x", "project": "사는 곳 아님"})).as_deref() == Some("unknown_project"),
    );
    ck.check(
        "프로젝트 칸에 사람 번호를 주면 not_a_project 다",
        bad(json!({"kind": "task", "title": "x", "project_id": who["id"]})).as_deref() == Some("not_a_project"),
    );
    let (pp, area, t) = (pj(c, "사람 옆 프로젝트", "project"), pj(c, "사람 옆 영역", "area"), o(c, "task", "사람 옆 일", json!({})));
    ck.check("사람은 부모를 갖지 않는다", fails(c, &link_sql(c, id(&who), id(&pp), "parent")).as_deref() == Some("invalid_link"));
    ck.check("사람은 부모가 되지 않는다", fails(c, &link_sql(c, id(&pp), id(&who), "parent")).as_deref() == Some("invalid_link"));
    ck.check("사람을 영역에 잇지 않는다", fails(c, &link_sql(c, id(&who), id(&area), "area")).as_deref() == Some("invalid_link"));
    ck.check("with 는 프로젝트를 가리키지 않는다", fails(c, &link_sql(c, id(&t), id(&pp), "with")).as_deref() == Some("invalid_link"));
    ck.check("with 는 영역을 가리키지 않는다", fails(c, &link_sql(c, id(&t), id(&area), "with")).as_deref() == Some("invalid_link"));
    ck.check("프로젝트 행에서 with 를 걸지 않는다", fails(c, &link_sql(c, id(&pp), id(&who), "with")).as_deref() == Some("invalid_link"));
    ck.check("일에서 사람으로는 잇는다", add_link(c, id(&t), id(&who), "with").is_ok());
    ck.check("사람 행에는 판이 없다", fails(c, &format!("select core.board_view({})", id(&who))).as_deref() == Some("not_found"));
    let v = pp["version"].as_i64().unwrap();
    ck.check(
        "프로젝트를 사람으로 바꾸지 않는다",
        reject(c.update(id(&pp), v, &json!({"subkind": "person"}), O)).as_deref() == Some("invalid_change"),
    );
    let v = who["version"].as_i64().unwrap();
    ck.check(
        "사람을 거래처로 바꾸지 않는다",
        reject(c.update(id(&who), v, &json!({"subkind": "client"}), O)).as_deref() == Some("invalid_change"),
    );
    let v = item(c, id(&who))["version"].as_i64().unwrap();
    ck.check("사람과 장소 사이는 바꾼다", c.update(id(&who), v, &json!({"subkind": "place", "type": "장소"}), O).is_ok());
}

fn test_capture_with(c: &Core, ck: &mut Checks) {
    let kim = p(c, "남기기 김원장", json!({"subkind": "person", "aliases": ["원장님"]}));
    let room = pj(c, "남기기 회의실", "place");
    let pp = pj(c, "남기기 거래처", "client");
    let k = key();
    let items = json!([{"kind": "task", "title": "원장님께 전화", "project": "남기기 거래처", "with": ["원장님", "남기기 회의실"]}]);
    let got = c.capture(&items, &k, O).unwrap();
    let it = item(c, id(&got["items"][0]));
    let mut want = vec![id(&kim), id(&room)];
    want.sort();
    ck.check_d("남기면서 사람과 장소를 이름이나 별칭으로 잇는다", with_ids(&it) == want, &it["with"]);
    ck.check("프로젝트는 그대로 사는 곳이다", it["project_id"] == pp["id"]);
    ck.check_d(
        "붙은 사람은 이름과 종류와 연결 번호를 단다",
        it["with"][0]["subkind"].is_string() && it["with"][0]["link_id"].is_i64(),
        &it["with"],
    );
    let again = c.capture(&items, &k, O).unwrap();
    ck.check("같은 출처키로 다시 보내면 연결이 늘지 않는다", truthy(&again["replayed"]) && with_ids(&item(c, id(&it))) == want);
    let note = o(c, "note", "회의 메모", json!({"with": ["남기기 김원장"]}));
    let ev = o(c, "event", "회의", json!({"day": "2026-03-10", "with": ["남기기 회의실"]}));
    ck.check("노트와 일정에도 붙는다", with_ids(&item(c, id(&note))) == [id(&kim)] && with_ids(&item(c, id(&ev))) == [id(&room)]);
    let alone = o(c, "task", "사람만 붙은 일", json!({"with": ["남기기 김원장"]}));
    let inbox = c.call("select core.no_project_page()");
    ck.check_d("사람만 붙은 일은 인박스에 남는다", ids(&inbox["todo"]).contains(&id(&alone)), &inbox["todo"]);
    let page = c.call(&format!("select core.project_page({})", id(&kim)));
    ck.check_d(
        "사람 페이지에 이어진 일이 모인다",
        ids(&page["todo"]).contains(&id(&it)) && ids(&page["todo"]).contains(&id(&alone)),
        &page["todo"],
    );
    ck.check_d("사람 페이지에 이어진 노트가 모인다", ids(&page["notes"]).contains(&id(&note)), &page["notes"]);
    ck.check_d("사람 페이지의 들어오는 연결에 with 는 따로 줄을 만들지 않는다", page["links"]["in"] == json!([]), &page["links"]);
    let rp = c.call(&format!("select core.project_page({})", id(&room)));
    ck.check_d("장소 페이지에 일정이 모인다", ids(&rp["events"]).contains(&id(&ev)), &rp["events"]);
    let pg = c.call(&format!("select core.project_page({})", id(&pp)));
    ck.check("거래처 페이지는 그대로다", ids(&pg["todo"]) == [id(&it)]);
}

fn test_unknown_with_leaves_nothing(c: &Core, ck: &mut Checks) {
    pj(c, "거절 프로젝트 행", "project");
    let kim = pj(c, "후보 김민수", "person");
    let before = c.counts();
    let bad = |w: Value| reject(c.capture(&json!([{"kind": "task", "title": "x", "with": w}]), &key(), O));
    ck.check("모르는 이름이면 unknown_with 다", bad(json!(["없는 사람"])).as_deref() == Some("unknown_with"));
    ck.check("프로젝트 이름은 사람이 아니다", bad(json!(["거절 프로젝트 행"])).as_deref() == Some("unknown_with"));
    ck.check("목록이 아니면 invalid_change 다", bad(json!("후보 김민수")).as_deref() == Some("invalid_change"));
    ck.check("글자가 아니면 invalid_change 다", bad(json!([3])).as_deref() == Some("invalid_change"));
    let after = c.counts();
    ck.check_d("거절되면 아무것도 남지 않는다", after == before, format!("{before} {after}"));
    let got = c.call(&format!("select core.resolve_who({})", lit_str("김민수")));
    ck.check_d("후보에는 사람과 장소만 나온다", ids(&got["candidates"]) == [id(&kim)], &got);
    ck.check(
        "맞는 이름은 번호를 준다",
        c.call(&format!("select core.resolve_who({})", lit_str("후보 김민수"))) == json!({"id": kim["id"]}),
    );
}

type T = fn(&Core, &mut Checks);
/// 사람 탭은 최근에 이어진 사람이 위다. 사람의 마지막 기록에는 그 사람을 잇거나 본문에서 언급한 때가 든다. 틀 칸(소속)도 목록에 실린다.
fn test_list_last_and_props(c: &Core, ck: &mut Checks) {
    let org = pj(c, "목록 거래처", "client");
    let kim = p(c, "목록 김원장", json!({"subkind": "person", "props": {"소속": id(&org)}}));
    let row = |c: &Core| -> Value {
        let all = c.call("select core.project_list('person', true)");
        all.as_array().unwrap().iter().find(|r| r["id"] == kim["id"]).cloned().unwrap_or(Value::Null)
    };
    ck.check_d("목록 줄에 틀 칸이 실린다", row(c)["props"] == json!({"소속": id(&org)}), row(c));
    let before = row(c)["last_at"].clone();
    o(c, "task", "목록 전화", json!({"with": ["목록 김원장"]}));
    let k = id(&kim);
    let same = c.call(&format!(
        "select to_jsonb((r ->> 'last_at')::timestamptz = (select max(occurred_at) from core.links where to_id = {k} and kind = 'with'))
           from jsonb_array_elements(core.project_list('person', true)) r where (r ->> 'id')::bigint = {k}"
    ));
    ck.check_d("잇는 때가 마지막 기록이 된다", same == json!(true) && row(c)["last_at"] != before, format!("{before} {}", row(c)));
}

#[test]
fn people() {
    let tests: Vec<(&str, T)> = vec![
        ("test_person_row", test_person_row),
        ("test_not_a_home", test_not_a_home),
        ("test_capture_with", test_capture_with),
        ("test_unknown_with_leaves_nothing", test_unknown_with_leaves_nothing),
        ("test_list_last_and_props", test_list_last_and_props),
    ];
    let mut ck = Checks::new("people");
    let db = TestDb::migrated("people");
    let c = Core::new(&db);
    c.capture(&json!([{"kind": "note", "title": "시작"}]), "seed", O).unwrap();
    for (name, t) in tests {
        if let Err(e) = catch_unwind(AssertUnwindSafe(|| t(&c, &mut ck))) {
            let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            ck.check_d(name, false, msg);
        }
    }
}
