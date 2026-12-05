//! 영역 연결: 프로젝트는 일이 사는 곳 하나이고, 영역은 끝나지 않는 책임이라 여러 개 붙는다.
//! 프로젝트도 영역도 없는 일만 인박스다. 시험 DB(`rt_areas_*`) 하나에 함수들을 차례로 돌린다.
//! 함수 하나가 도중에 죽으면 그 함수 이름으로 실패를 적고 다음 함수로 간다.

mod common;

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

const STATES: [&str; 4] = ["todo", "blocked", "done", "cancelled"];

fn item(c: &Core, i: i64) -> Value {
    c.call(&format!("select core.item({i})"))
}

fn page(c: &Core, i: i64) -> Value {
    c.call(&format!("select core.project_page({i})"))
}

fn task_ids(p: &Value) -> BTreeSet<i64> {
    STATES.iter().flat_map(|s| ids(&p[*s])).collect()
}

fn inbox(c: &Core) -> BTreeSet<i64> {
    task_ids(&c.call("select core.no_project_page()"))
}

fn on_page(c: &Core, i: i64) -> BTreeSet<i64> {
    task_ids(&page(c, i))
}

fn listed(c: &Core, i: i64, subkind: &str) -> Value {
    let all = c.call(&format!("select core.project_list({}, true)", lit_str(subkind)));
    all.as_array().unwrap().iter().find(|r| r["id"].as_i64() == Some(i)).cloned().unwrap_or_else(|| panic!("목록에 {i} 없음"))
}

/// 이번 변경 전에 만든 일: 영역이 project_id 칸에 있다.
fn old_shape(c: &Core, task_id: i64, area_id: i64) {
    c.run(&format!("update core.items set project_id = {area_id} where id = {task_id};")).unwrap();
}

fn via(it: &Value) -> Vec<(Value, Value)> {
    it["areas"].as_array().unwrap().iter().map(|a| (a["name"].clone(), a["via"].clone())).collect()
}

fn area_ids(it: &Value) -> Vec<i64> {
    ids(&it["areas"])
}

fn n_areas(it: &Value) -> usize {
    it["areas"].as_array().map_or(0, Vec::len)
}

/// `project(c, title, subkind, **kw)`.
fn pj(c: &Core, title: &str, subkind: &str, kw: Value) -> Value {
    p(c, title, with(&json!({"subkind": subkind}), kw))
}

fn tk(c: &Core, title: &str, kw: Value) -> Value {
    o(c, "task", title, kw)
}

fn link(c: &Core, f: &Value, t: &Value) -> i64 {
    add_link(c, id(f), id(t), "area").unwrap()
}

fn test_link_only_points_at_an_area(c: &Core, ck: &mut Checks) {
    let (area, other) = (pj(c, "연결 영역", "area", json!({})), pj(c, "연결 영역 둘", "area", json!({})));
    let (pp, t) = (pj(c, "연결 프로젝트", "project", json!({})), tk(c, "연결 할 일", json!({})));
    ck.check("영역 연결은 프로젝트 행으로 잇지 못한다", fails(c, &link_sql(c, id(&t), id(&pp), "area")).as_deref() == Some("invalid_link"));
    ck.check("영역에서 영역으로 잇지 못한다", fails(c, &link_sql(c, id(&area), id(&other), "area")).as_deref() == Some("invalid_link"));
    let first = link(c, &t, &area);
    ck.check("같은 연결을 다시 보내면 같은 연결이다", link(c, &t, &area) == first);
    ck.check("연결은 일의 버전을 올리지 않는다", item(c, id(&t))["version"] == t["version"]);
    ck.check("한 일에 영역이 둘 붙는다", link(c, &t, &other) != first && n_areas(&item(c, id(&t))) == 2);
    ck.check("프로젝트 행도 영역에 이어진다", link(c, &pp, &area) > 0);
}

fn test_capture_carries_areas(c: &Core, ck: &mut Checks) {
    let area = pj(c, "남기기 영역", "area", json!({"aliases": ["남기기 별칭"]}));
    let other = pj(c, "남기기 영역 둘", "area", json!({}));
    let pp = pj(c, "남기기 프로젝트", "project", json!({}));
    let k = key();
    let items = json!([{"kind": "task", "title": "둘 다", "project": "남기기 프로젝트", "areas": ["남기기 별칭", "남기기 영역 둘"]}]);
    let got = c.capture(&items, &k, O).unwrap();
    let it = item(c, id(&got["items"][0]));
    let mut got_areas = area_ids(&it);
    got_areas.sort();
    let mut want = vec![id(&area), id(&other)];
    want.sort();
    ck.check("남기면서 영역을 이름이나 별칭으로 붙인다", got_areas == want);
    ck.check("프로젝트는 그대로 사는 곳이다", it["project_id"] == pp["id"]);
    let again = c.capture(&items, &k, O).unwrap();
    ck.check(
        "같은 출처키로 다시 보내면 연결이 늘지 않는다",
        truthy(&again["replayed"]) && n_areas(&item(c, id(&it))) == 2 && again["items"][0]["id"] == it["id"],
    );
    let note = o(c, "note", "노트에도", json!({"areas": ["남기기 영역"]}));
    let event = o(c, "event", "일정에도", json!({"day": "2026-03-10", "areas": ["남기기 영역"]}));
    ck.check("노트와 일정에도 붙는다", n_areas(&item(c, id(&note))) == 1 && n_areas(&item(c, id(&event))) == 1);
}

fn test_unknown_area_leaves_nothing(c: &Core, ck: &mut Checks) {
    pj(c, "거절 프로젝트", "project", json!({}));
    let before = c.counts();
    let bad = |areas: Value| reject(c.capture(&json!([{"kind": "task", "title": "x", "areas": areas}]), &key(), O));
    ck.check("모르는 영역이면 unknown_area 다", bad(json!(["없는 영역"])).as_deref() == Some("unknown_area"));
    ck.check("프로젝트 이름은 영역이 아니다", bad(json!(["거절 프로젝트"])).as_deref() == Some("unknown_area"));
    ck.check("목록이 아니면 invalid_change 다", bad(json!("없는 영역")).as_deref() == Some("invalid_change"));
    ck.check("글자가 아니면 invalid_change 다", bad(json!([3])).as_deref() == Some("invalid_change"));
    let after = c.counts();
    ck.check_d("거절되면 아무것도 남지 않는다", after == before, format!("{before} {after}"));
    let area = pj(c, "후보 영역이다", "area", json!({}));
    let pp = pj(c, "후보 영역이다 프로젝트", "project", json!({}));
    let got = c.call(&format!("select core.resolve_area({})", lit_str("후보 영역")));
    // 답의 열쇠는 글자라 프로젝트 번호를 글자로 바꿔 찾는다
    ck.check("영역 후보에는 영역만 나온다", ids(&got["candidates"]) == [id(&area)] && got.get(pp["id"].to_string()).is_none());
    ck.check(
        "맞는 이름은 번호를 준다",
        c.call(&format!("select core.resolve_area({})", lit_str("후보 영역이다"))) == json!({"id": area["id"]}),
    );
    ck.check(
        "프로젝트 이름은 영역으로 찾지 못한다",
        c.call(&format!("select core.resolve_area({})", lit_str("후보 영역이다 프로젝트"))).get("id").is_none(),
    );
}

fn test_area_in_project_slot_becomes_a_link(c: &Core, ck: &mut Checks) {
    let area = pj(c, "칸 영역", "area", json!({}));
    let by_name = tk(c, "이름으로", json!({"project": "칸 영역"}));
    let by_id = tk(c, "번호로", json!({"project_id": area["id"]}));
    for t in [&by_name, &by_id] {
        let it = item(c, id(t));
        ck.check("프로젝트 칸의 영역은 영역 연결이 된다", it["project_id"].is_null() && area_ids(&it) == [id(&area)]);
    }
    let same = tk(c, "겹침", json!({"project": "칸 영역", "areas": ["칸 영역"]}));
    ck.check("+이름 @이름 이 같으면 연결은 하나다", area_ids(&item(c, id(&same))) == [id(&area)]);
    let got = inbox(c);
    ck.check("인박스에 없다", [&by_name, &by_id, &same].iter().all(|t| !got.contains(&id(t))));
}

fn test_update_keeps_the_project(c: &Core, ck: &mut Checks) {
    let (area, pp) = (pj(c, "옮김 영역", "area", json!({})), pj(c, "옮김 프로젝트", "project", json!({})));
    let t = tk(c, "옮김", json!({"project": "옮김 프로젝트"}));
    let ver = t["version"].as_i64().unwrap();
    let out = c.update(id(&t), ver, &json!({"project": "옮김 영역"}), O).unwrap();
    let it = item(c, id(&t));
    ck.check("set --project 영역은 프로젝트를 덮어쓰지 않는다", it["project_id"] == pp["id"] && out["item"]["project_id"] == pp["id"]);
    ck.check("영역은 연결로 붙는다", area_ids(&it) == [id(&area)] && area_ids(&out["item"]) == [id(&area)]);
    ck.check("일의 버전은 그대로다", it["version"] == t["version"] && truthy(&out["noop"]));
    let loose = tk(c, "옮김 둘", json!({}));
    c.update(id(&loose), loose["version"].as_i64().unwrap(), &json!({"project_id": area["id"], "title": "옮김 둘 고침"}), O).unwrap();
    let it = item(c, id(&loose));
    ck.check(
        "프로젝트 없는 일은 연결로 붙고 다른 칸은 바뀐다",
        it["project_id"].is_null() && it["title"] == "옮김 둘 고침" && n_areas(&it) == 1,
    );
    let worded = tk(c, "옮김 셋", json!({"project": "옮김 프로젝트"}));
    let k = key();
    c.update(
        id(&worded),
        worded["version"].as_i64().unwrap(),
        &json!({"project": "옮김 영역"}),
        Opt { key: Some(&k), text: Some("이거 그 영역이야"), ..O },
    )
    .unwrap();
    ck.check("사용자의 말은 남는다", c.scalar(&format!("select count(*) from core.documents where source_key = {}", lit_str(&k))) == "1");
    let stale = tk(c, "옮김 넷", json!({}));
    let sv = stale["version"].as_i64().unwrap();
    c.update(id(&stale), sv, &json!({"title": "옮김 넷 고침"}), O).unwrap();
    let bad = reject(c.update(id(&stale), sv, &json!({"title": "다시", "project": "옮김 영역"}), O));
    ck.check("낡은 버전이면 연결도 남지 않는다", bad.as_deref() == Some("version_conflict") && item(c, id(&stale))["areas"] == json!([]));
}

fn test_replay_of_an_area_update(c: &Core, ck: &mut Checks) {
    pj(c, "재전송 영역", "area", json!({}));
    pj(c, "재전송 프로젝트", "project", json!({}));
    let q = pj(c, "재전송 다른 프로젝트", "project", json!({}));
    let t = tk(c, "재전송", json!({"project": "재전송 프로젝트"}));
    let ver = t["version"].as_i64().unwrap();
    let k = key();
    let said = Opt { key: Some(&k), text: Some("그 영역이야"), ..O };
    let first = c.update(id(&t), ver, &json!({"project": "재전송 영역"}), said).unwrap();
    ck.check_d("처음 붙이면 붙였다고 답한다", truthy(&first["area_added"]) && !truthy(&first["replayed"]), &first);
    remove_link(c, first["item"]["areas"][0]["link_id"].as_i64().unwrap()).unwrap();
    let again = c.update(id(&t), ver, &json!({"project": "재전송 영역"}), said).unwrap();
    ck.check_d(
        "다시 보내도 뗀 영역을 도로 붙이지 않는다",
        truthy(&again["replayed"]) && !truthy(&again["area_added"]) && again["item"]["areas"] == json!([]),
        &again,
    );
    c.update(id(&t), again["item"]["version"].as_i64().unwrap(), &json!({"project": "재전송 다른 프로젝트"}), O).unwrap();
    let later = c.update(id(&t), ver, &json!({"project": "재전송 영역"}), said).unwrap();
    ck.check_d("그 사이 프로젝트가 바뀌어도 같은 재전송이다", truthy(&later["replayed"]) && later["item"]["project_id"] == q["id"], &later);
    let plain = c.update(id(&t), later["item"]["version"].as_i64().unwrap(), &json!({"title": "재전송 고침"}), O).unwrap();
    ck.check_d("영역이 아닌 고치기는 붙였다고 하지 않는다", !truthy(&plain["area_added"]), &plain);
}

fn test_inbox_needs_neither(c: &Core, ck: &mut Checks) {
    let area = pj(c, "인박스 영역", "area", json!({}));
    let (plain, tagged) = (tk(c, "그냥 일", json!({})), tk(c, "영역 일", json!({"areas": ["인박스 영역"]})));
    let old = tk(c, "예전 일", json!({}));
    old_shape(c, id(&old), id(&area));
    let got = inbox(c);
    ck.check("둘 다 없는 일은 인박스다", got.contains(&id(&plain)));
    ck.check("영역만 있어도 인박스에서 빠진다", !got.contains(&id(&tagged)));
    ck.check("예전 모양도 인박스에 없다", !got.contains(&id(&old)));
    remove_link(c, item(c, id(&tagged))["areas"][0]["link_id"].as_i64().unwrap()).unwrap();
    ck.check("영역을 떼면 인박스로 돌아온다", inbox(c).contains(&id(&tagged)));
}

fn test_area_page_gathers(c: &Core, ck: &mut Checks) {
    let area = pj(c, "페이지 영역 둘", "area", json!({}));
    let pp = pj(c, "페이지 프로젝트 둘", "project", json!({}));
    let q = pj(c, "페이지 프로젝트 셋", "project", json!({"parent": area["id"]}));
    link(c, &pp, &area);
    let other = pj(c, "페이지 다른 프로젝트", "project", json!({}));
    let direct = tk(c, "직접", json!({"areas": ["페이지 영역 둘"]}));
    let inside = tk(c, "프로젝트 안", json!({"project": "페이지 프로젝트 둘"}));
    let both = tk(c, "둘 다", json!({"project": "페이지 프로젝트 둘", "areas": ["페이지 영역 둘"]}));
    let under = tk(c, "부모로 든 프로젝트 안", json!({"project": "페이지 프로젝트 셋"}));
    let old = tk(c, "예전 모양", json!({}));
    old_shape(c, id(&old), id(&area));
    let away = tk(c, "남의 일", json!({"project": "페이지 다른 프로젝트"}));
    let note = o(c, "note", "프로젝트 안 노트", json!({"project": "페이지 프로젝트 둘"}));
    let log = o(c, "note", "작업일지", json!({"project": "페이지 프로젝트 둘", "tags": ["작업일지"]}));
    let ev = o(c, "event", "영역 일정", json!({"day": "2026-03-10", "areas": ["페이지 영역 둘"]}));
    let got = page(c, id(&area));
    let on = on_page(c, id(&area));
    let want: BTreeSet<i64> = [&direct, &inside, &both, &under, &old].iter().map(|t| id(t)).collect();
    ck.check_d("영역 페이지에 할 일이 모인다", want == on, format!("{on:?}"));
    ck.check("상관없는 일은 없다", !on.contains(&id(&away)));
    ck.check("겹쳐 든 일은 한 번만 나온다", ids(&got["todo"]).iter().filter(|&&i| i == id(&both)).count() == 1);
    ck.check("프로젝트 안 노트가 나온다", ids(&got["notes"]).contains(&id(&note)));
    ck.check("작업일지가 나온다", ids(&got["journal"]).contains(&id(&log)));
    ck.check("일정이 나온다", ids(&got["events"]).contains(&id(&ev)));
    let children = ids(&got["project"]["children"]);
    ck.check("이어진 프로젝트가 하위에 나온다", children.contains(&id(&pp)) && children.contains(&id(&q)));
    let poured: Vec<&Value> = got["links"]["in"].as_array().unwrap().iter().filter(|x| x["kind"] == "area").collect();
    ck.check_d("연결 칸에 일이 쏟아지지 않는다", poured.is_empty(), &got["links"]["in"]);
    let row = listed(c, id(&area), "area");
    ck.check_d("목록의 수가 페이지와 같다", row["todo"].as_u64() == Some(on.len() as u64), &row);
    ck.check(
        "프로젝트 페이지는 그대로다",
        on_page(c, id(&pp)) == BTreeSet::from([id(&inside), id(&both)]) && listed(c, id(&pp), "project")["todo"] == 2,
    );
    ck.check("남의 프로젝트도 그대로다", on_page(c, id(&other)) == BTreeSet::from([id(&away)]));
}

fn test_board_of_an_area(c: &Core, ck: &mut Checks) {
    let area = pj(c, "판 영역", "area", json!({}));
    let client = pj(c, "판 거래처", "client", json!({}));
    let pp = pj(c, "판 프로젝트", "project", json!({"status": "진행중", "parent": client["id"]}));
    let q = pj(c, "판 부모로 묶은 프로젝트", "project", json!({"status": "진행중", "parent": area["id"]}));
    let other = pj(c, "판 다른 프로젝트", "project", json!({"status": "진행중"}));
    link(c, &pp, &area);
    ck.check("영역에 이어도 원래 부모는 그대로다", page(c, id(&pp))["project"]["parent"]["id"] == client["id"]);
    let direct = tk(c, "판 직접", json!({"areas": ["판 영역"]}));
    let inside = tk(c, "판 안쪽", json!({"project": "판 프로젝트"}));
    let elsewhere = tk(c, "판 다른 곳", json!({"project": "판 다른 프로젝트", "areas": ["판 영역"]}));
    let away = tk(c, "판 남의 일", json!({"project": "판 다른 프로젝트"}));
    let board = c.call(&format!("select core.board_view({})", id(&area)));
    let cards = board["cards"].as_array().unwrap();
    let card = |t: &Value| cards.iter().find(|x| x["id"] == t["id"]).cloned().unwrap_or_else(|| panic!("KeyError: {}", t["id"]));
    ck.check("연결로 붙은 일은 영역 구역에 놓인다", card(&direct)["project_id"] == area["id"] && card(&direct)["lives"].is_null());
    ck.check("끊을 연결이 함께 온다", card(&direct)["area_link"] == item(c, id(&direct))["areas"][0]["link_id"]);
    ck.check("이어진 프로젝트의 일은 그 구역에 놓인다", card(&inside)["project_id"] == pp["id"]);
    ck.check(
        "다른 데 사는 일은 실제 프로젝트를 안다",
        card(&elsewhere)["project_id"] == area["id"] && card(&elsewhere)["lives"] == other["id"],
    );
    ck.check("상관없는 일은 없다", !ids(&board["cards"]).contains(&id(&away)));
    let kids: BTreeSet<i64> = ids(&board["children"]).into_iter().collect();
    ck.check_d("연결과 부모로 든 프로젝트가 구역이 된다", kids == BTreeSet::from([id(&pp), id(&q)]), &board["children"]);
    let plain = c.call(&format!("select core.board_view({})", id(&client)));
    let kids: BTreeSet<i64> = ids(&plain["children"]).into_iter().collect();
    ck.check_d("거래처 판의 일은 그대로다", plain["root"]["id"] == client["id"] && kids == BTreeSet::from([id(&pp)]), &plain["children"]);
}

fn test_parent_of_a_project_stays_apart(c: &Core, ck: &mut Checks) {
    let client = pj(c, "거래처 부모", "client", json!({}));
    let pp = pj(c, "거래처 밑 프로젝트", "project", json!({"parent": client["id"]}));
    let t = tk(c, "거래처 밑 일", json!({"project": "거래처 밑 프로젝트"}));
    ck.check("거래처 페이지는 하위 프로젝트의 일을 모으지 않는다", !on_page(c, id(&client)).contains(&id(&t)));
    ck.check("프로젝트 페이지에는 나온다", on_page(c, id(&pp)).contains(&id(&t)));
}

fn test_item_says_how_the_area_came(c: &Core, ck: &mut Checks) {
    let (area, other) = (pj(c, "구분 영역", "area", json!({})), pj(c, "구분 영역 둘", "area", json!({})));
    let pp = pj(c, "구분 프로젝트", "project", json!({}));
    pj(c, "구분 프로젝트 둘", "project", json!({"parent": other["id"]}));
    link(c, &pp, &area);
    let inside = tk(c, "따라옴", json!({"project": "구분 프로젝트"}));
    let pair = |a: &str, via: Value| vec![(json!(a), via)];
    ck.check("프로젝트에서 따라온 영역은 프로젝트 이름을 단다", via(&item(c, id(&inside))) == pair("구분 영역", json!("구분 프로젝트")));
    ck.check("따라온 영역은 끊을 연결이 없다", item(c, id(&inside))["areas"][0]["link_id"].is_null());
    link(c, &inside, &area);
    ck.check("직접도 붙으면 직접으로 나온다", via(&item(c, id(&inside))) == pair("구분 영역", Value::Null));
    let under = tk(c, "부모로 따라옴", json!({"project": "구분 프로젝트 둘"}));
    ck.check("부모로 든 프로젝트의 일도 따라온다", via(&item(c, id(&under))) == pair("구분 영역 둘", json!("구분 프로젝트 둘")));
    ck.check("프로젝트 머리에 영역이 나온다", ids(&page(c, id(&pp))["project"]["areas"]) == [id(&area)]);
    ck.check("영역이 없으면 빈 목록이다", item(c, id(&tk(c, "없음", json!({}))))["areas"] == json!([]));
}

fn test_purge_stops_at_area_links(c: &Core, ck: &mut Checks) {
    let made = pj(c, "지울 영역", "area", json!({}));
    let t = tk(c, "영역에 든 일", json!({"areas": ["지울 영역"]}));
    let doc = item(c, id(&made))["document_id"].clone();
    let got = c.call(&format!("select core.purge_document({}, {}, 'admin', {doc}, '시험', false)", lit_str(&c.host), c.epoch));
    let want = json!({"item_id": t["id"], "why": "area_of"});
    ck.check_d("연결로 든 일이 있으면 얽힘으로 나온다", got["entangled"].as_array().unwrap().contains(&want), &got["entangled"]);
}

fn test_area_changes_are_visible(c: &Core, ck: &mut Checks) {
    let area = pj(c, "기록 영역", "area", json!({}));
    let t = tk(c, "기록 일", json!({}));
    let link_id = c.scalar(&format!(
        "select core.add_link({}, {}, 'areabot', {}, {}, 'area', '{{}}'::jsonb, null)",
        lit_str(&c.host),
        c.epoch,
        id(&t),
        id(&area)
    ));
    let changes = |i: i64| c.call(&format!("select core.item_changes({i}, 20)"));
    let has = |rows: &Value, k: &str| rows.as_array().unwrap().iter().any(|r| r["changes"][k] == "기록 영역");
    let rows = changes(id(&t));
    ck.check_d(
        "일의 변경 기록에 영역을 붙인 봇이 나온다",
        rows.as_array().unwrap().iter().any(|r| r["actor"] == "areabot" && r["changes"]["area"] == "기록 영역"),
        &rows,
    );
    let feed = c.call("select core.activity(1, 20, null)");
    let feed = feed.as_array().unwrap().iter().find(|a| a["actor"] == "areabot").cloned().unwrap_or_else(|| panic!("StopIteration"));
    ck.check_d("봇이 한 일에 나온다", feed["total"] == 1 && feed["rows"][0]["changes"] == json!({"area": "기록 영역"}), &feed);
    c.run(&format!("select core.remove_link({}, {}, 'areabot', {link_id}, null);", lit_str(&c.host), c.epoch)).unwrap();
    let rows = changes(id(&t));
    ck.check_d("뗀 기록도 나온다", has(&rows, "area_removed"), &rows);
    let pp = pj(c, "기록 프로젝트", "project", json!({}));
    let inside = tk(c, "기록 안쪽 일", json!({"project": "기록 프로젝트"}));
    link(c, &inside, &area);
    let rows = changes(id(&pp));
    ck.check_d("프로젝트 기록에 안쪽 일의 영역 변경이 나온다", has(&rows, "area"), &rows);
    let day = c.scalar("select (now() at time zone core.tz())::date");
    let rows = c.day(&day)["changes"].clone();
    ck.check("하루 기록에도 나온다", has(&rows, "area"));
}

type T = fn(&Core, &mut Checks);

#[test]
fn areas() {
    let tests: Vec<(&str, T)> = vec![
        ("test_link_only_points_at_an_area", test_link_only_points_at_an_area),
        ("test_capture_carries_areas", test_capture_carries_areas),
        ("test_unknown_area_leaves_nothing", test_unknown_area_leaves_nothing),
        ("test_area_in_project_slot_becomes_a_link", test_area_in_project_slot_becomes_a_link),
        ("test_update_keeps_the_project", test_update_keeps_the_project),
        ("test_replay_of_an_area_update", test_replay_of_an_area_update),
        ("test_inbox_needs_neither", test_inbox_needs_neither),
        ("test_area_page_gathers", test_area_page_gathers),
        ("test_board_of_an_area", test_board_of_an_area),
        ("test_parent_of_a_project_stays_apart", test_parent_of_a_project_stays_apart),
        ("test_item_says_how_the_area_came", test_item_says_how_the_area_came),
        ("test_purge_stops_at_area_links", test_purge_stops_at_area_links),
        ("test_area_changes_are_visible", test_area_changes_are_visible),
    ];
    let mut ck = Checks::new("areas");
    let db = TestDb::migrated("areas");
    let c = Core::new(&db);
    c.capture(&json!([{"kind": "note", "title": "시작"}]), "seed", O).unwrap();
    for (name, t) in tests {
        if let Err(e) = catch_unwind(AssertUnwindSafe(|| t(&c, &mut ck))) {
            let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            ck.check_d(name, false, msg);
        }
    }
}
