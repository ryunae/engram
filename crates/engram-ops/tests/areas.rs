//! 영역 연결: 프로젝트는 일이 사는 곳 하나이고, 영역은 끝나지 않는 책임이라 여러 개 붙는다.
//! 프로젝트도 영역도 없는 일만 인박스다. 시험 DB(`rt_areas_*`) 하나에 함수들을 차례로 돌린다.
//! 함수 하나가 도중에 죽으면 그 함수 이름으로 실패를 적고 다음 함수로 간다.

mod common;

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use common::*;
use engram_core::pg::{PgFail, lit_str};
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
    let only = tk(c, "옮김 다섯", json!({}));
    let ov = only["version"].as_i64().unwrap();
    c.update(id(&only), ov, &json!({"title": "옮김 다섯 고침"}), O).unwrap();
    let bad = reject(c.update(id(&only), ov, &json!({"project": "옮김 영역"}), O));
    ck.check(
        "낡은 버전으로 영역만 보내도 연결이 남지 않는다",
        bad.as_deref() == Some("version_conflict") && item(c, id(&only))["areas"] == json!([]),
    );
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

/// 큰 영역 캔버스: 작은 영역 줄에 그 영역에 바로 붙은 일·노트와, 그 영역에 area 로 이은 프로젝트의 일이 놓인다.
fn test_board_of_a_big_area(c: &Core, ck: &mut Checks) {
    let big = pj(c, "판큰 큰", "area", json!({}));
    let small = pj(c, "판큰 작은", "area", json!({"parent": big["id"]}));
    let small2 = pj(c, "판큰 작은 둘", "area", json!({"parent": big["id"]}));
    let linked = pj(c, "판큰 이은 프로젝트", "project", json!({"status": "진행중"}));
    let l1 = link(c, &linked, &small);
    let twice = pj(c, "판큰 둘에 이은 프로젝트", "project", json!({"status": "진행중"}));
    let (t1, t2) = (link(c, &twice, &small2), link(c, &twice, &small));
    let direct = tk(c, "판큰 작은에 직접", json!({"areas": ["판큰 작은"]}));
    let memo = o(c, "note", "판큰 작은에 노트", json!({"areas": ["판큰 작은"]}));
    let inside = tk(c, "판큰 이은 안", json!({"project": "판큰 이은 프로젝트"}));
    let in_twice = tk(c, "판큰 둘 안", json!({"project": "판큰 둘에 이은 프로젝트"}));
    let board = match c.try_call(&format!("select core.board_view({})", id(&big))) {
        Ok(b) => b,
        Err(e) => {
            ck.check_d("작은 영역 둘에 이은 프로젝트가 있어도 판이 열린다", false, format!("{e:?}"));
            return;
        }
    };
    let cards = board["cards"].as_array().unwrap();
    let card = |t: &Value| cards.iter().find(|x| x["id"] == t["id"]).cloned().unwrap_or_default();
    let kids: BTreeSet<i64> = ids(&board["children"]).into_iter().collect();
    ck.check_d("작은 영역이 줄이 된다", kids == BTreeSet::from([id(&small), id(&small2)]), &board["children"]);
    ck.check_d("작은 영역에 바로 붙은 일은 그 줄에 놓인다", card(&direct)["project_id"] == small["id"], card(&direct));
    ck.check_d("작은 영역에 바로 붙은 노트도", card(&memo)["project_id"] == small["id"], card(&memo));
    ck.check(
        "끊을 연결과 다시 이을 곳이 함께 온다",
        card(&direct)["area_link"] == item(c, id(&direct))["areas"][0]["link_id"] && card(&direct)["area_to"] == small["id"],
    );
    ck.check_d(
        "작은 영역에 이은 프로젝트의 일은 그 줄에 놓인다",
        card(&inside)["project_id"] == small["id"] && card(&inside)["lives"] == linked["id"] && l1 > 0,
        card(&inside),
    );
    let first = if t1 < t2 { &small2 } else { &small };
    ck.check_d(
        "작은 영역 둘에 이은 프로젝트의 일은 연결 id 가 작은 줄 하나에만",
        card(&in_twice)["project_id"] == first["id"],
        card(&in_twice),
    );
    ck.check("카드는 한 번만 나온다", cards.iter().filter(|x| x["id"] == in_twice["id"]).count() == 1);
}

/// 캔버스 고르기는 영역 페이지의 children 으로 「하위가 모두 저장소」를 본다. area 로 이은 저장소도 거기 든다.
fn test_repo_only_area_children(c: &Core, ck: &mut Checks) {
    let big = pj(c, "저장 큰", "area", json!({}));
    let small = pj(c, "저장 작은", "area", json!({"parent": big["id"]}));
    let repo = pj(c, "저장 저장소", "repo", json!({}));
    link(c, &repo, &small);
    let kids = page(c, id(&small))["project"]["children"].clone();
    ck.check_d(
        "area 로 이은 저장소가 작은 영역의 하위로 나온다",
        kids.as_array().is_some_and(|k| k.len() == 1 && k[0]["id"] == repo["id"] && k[0]["subkind"] == "repo"),
        &kids,
    );
    let up = page(c, id(&big))["project"]["children"].clone();
    ck.check_d(
        "큰 영역의 하위는 작은 영역이다",
        up.as_array().is_some_and(|k| k.iter().any(|x| x["id"] == small["id"] && x["subkind"] == "area")),
        &up,
    );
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

fn parent(c: &Core, child: &Value, up: &Value) -> Result<i64, PgFail> {
    add_link(c, id(child), id(up), "parent")
}

fn changes_of(c: &Core, i: i64) -> Value {
    c.call(&format!("select core.item_changes({i}, 50)"))
}

fn labels(c: &Core, items: &[&Value], hide: &[&str]) -> Vec<(i64, String)> {
    let ids: Vec<String> = items.iter().map(|t| id(t).to_string()).collect();
    let hide: Vec<String> = hide.iter().map(|h| lit_str(h)).collect();
    let rows = c.rows(&format!(
        "select * from core.area_labels(array[{}]::bigint[], array[{}]::text[]) order by id",
        ids.join(","),
        hide.join(",")
    ));
    // 둘 이상이면 영역 이름 순서라 견줄 때는 조각을 정렬한다
    let sorted = |t: &str| {
        let mut parts: Vec<&str> = t.split(", ").collect();
        parts.sort();
        parts.join(", ")
    };
    rows.as_array().unwrap().iter().map(|r| (r["id"].as_i64().unwrap(), sorted(r["area_path"].as_str().unwrap()))).collect()
}

fn test_big_area_gathers_small(c: &Core, ck: &mut Checks) {
    let big = pj(c, "두단 큰", "area", json!({}));
    let small = pj(c, "두단 작은", "area", json!({"parent": big["id"]}));
    let linked = pj(c, "두단 이은 프로젝트", "project", json!({}));
    link(c, &linked, &small);
    pj(c, "두단 밑 프로젝트", "project", json!({"parent": small["id"]}));
    let direct = tk(c, "두단 작은에 직접", json!({"areas": ["두단 작은"]}));
    let in_linked = tk(c, "두단 이은 안", json!({"project": "두단 이은 프로젝트"}));
    let in_under = tk(c, "두단 밑 안", json!({"project": "두단 밑 프로젝트"}));
    let old = tk(c, "두단 예전 모양", json!({}));
    old_shape(c, id(&old), id(&small));
    let on_big = tk(c, "두단 큰에 직접", json!({"areas": ["두단 큰"]}));
    let both = tk(c, "두단 둘 다", json!({"areas": ["두단 큰", "두단 작은"]}));
    let got = on_page(c, id(&big));
    let four: BTreeSet<i64> = [&direct, &in_linked, &in_under, &old].iter().map(|t| id(t)).collect();
    ck.check_d("큰 영역에 자식 영역 것 4갈래가 다 나온다", four.is_subset(&got), format!("{got:?}"));
    ck.check_d("큰 영역에 직접 붙은 것도 나온다", got.contains(&id(&on_big)) && got.contains(&id(&both)), format!("{got:?}"));
    let todo = ids(&page(c, id(&big))["todo"]);
    ck.check("둘 다 이은 일은 한 번만 나온다", todo.iter().filter(|&&i| i == id(&both)).count() == 1);
    ck.check("작은 영역 페이지에 큰 영역 일은 없다", !on_page(c, id(&small)).contains(&id(&on_big)));
    ck.check("프로젝트 페이지는 그대로다", on_page(c, id(&linked)) == BTreeSet::from([id(&in_linked)]));
    let row = listed(c, id(&big), "area");
    ck.check_d("목록의 수가 페이지와 같다", row["todo"].as_u64() == Some(got.len() as u64), &row);
    let lists = c.call("select core.project_lists(array['project','client','repo','area','person','place'])");
    let dash = lists["area"].as_array().unwrap().iter().find(|r| r["id"] == big["id"]).cloned().unwrap_or_default();
    ck.check_d("대시보드 묶음의 수도 같다", dash["todo"].as_u64() == Some(got.len() as u64), &dash);
}

fn test_depth_is_two(c: &Core, ck: &mut Checks) {
    let big = pj(c, "깊이 큰", "area", json!({}));
    let small = pj(c, "깊이 작은", "area", json!({"parent": big["id"]}));
    let other = pj(c, "깊이 다른 큰", "area", json!({}));
    let third = pj(c, "깊이 셋째", "area", json!({}));
    let bad = |f: &Value, t: &Value| fails(c, &link_sql(c, id(f), id(t), "parent"));
    ck.check("세 단계는 거절한다", bad(&third, &small).as_deref() == Some("invalid_link"));
    let pp = pj(c, "깊이 프로젝트", "project", json!({}));
    ck.check("영역을 프로젝트 밑에 두지 않는다", bad(&third, &pp).as_deref() == Some("invalid_link"));
    ck.check("자식 있는 영역은 남의 자식이 못 된다", bad(&big, &other).as_deref() == Some("invalid_link"));
    ck.check("맨 위 영역 밑에는 된다", parent(c, &third, &other).is_ok());
    let sub = |t: &Value, to: &str| reject(c.update(id(t), item(c, id(t))["version"].as_i64().unwrap(), &json!({"subkind": to}), O));
    let under = pj(c, "깊이 작은 밑 프로젝트", "project", json!({"parent": small["id"]}));
    ck.check("작은 영역 밑 프로젝트는 영역이 못 된다", sub(&under, "area").as_deref() == Some("invalid_change"));
    let tied = pj(c, "깊이 이은 프로젝트", "project", json!({}));
    link(c, &tied, &other);
    ck.check("영역 연결 가진 프로젝트는 영역이 못 된다", sub(&tied, "area").as_deref() == Some("invalid_change"));
    ck.check("자식 있는 영역은 프로젝트가 못 된다", sub(&big, "project").as_deref() == Some("invalid_change"));
    ck.check("거절되면 종류는 그대로다", item(c, id(&big))["subkind"] == "area" && item(c, id(&under))["subkind"] == "project");
    let fine = pj(c, "깊이 큰 밑 프로젝트", "project", json!({"parent": big["id"]}));
    ck.check("맨 위 영역 밑 프로젝트는 작은 영역이 된다", sub(&fine, "area").is_none() && item(c, id(&fine))["subkind"] == "area");
    let mv = c.try_call(&format!(
        "select to_jsonb(core.move_under({}, {}, 'admin', {}, {}))",
        lit_str(&c.host),
        c.epoch,
        id(&third),
        id(&small)
    ));
    let up = c.scalar(&format!("select to_id from core.links where from_id = {} and kind = 'parent'", id(&third)));
    ck.check_d(
        "move_under 가 거절되면 옛 부모가 남는다",
        reject(mv).as_deref() == Some("invalid_link") && up == id(&other).to_string(),
        &up,
    );
}

/// 화면(PR 5)이 읽는 재료: 자식 영역의 남은 일 수, 할 일 줄의 작은 영역, 목록의 parent_id, 빈 부모로 떼기.
fn test_area_screen_data(c: &Core, ck: &mut Checks) {
    let big = pj(c, "화면 큰", "area", json!({}));
    let small = pj(c, "화면 작은", "area", json!({"parent": big["id"]}));
    let linked = pj(c, "화면 이은 프로젝트", "project", json!({}));
    link(c, &linked, &small);
    let mine = pj(c, "화면 큰 프로젝트", "project", json!({"parent": big["id"]}));
    let in_small = tk(c, "화면 작은 프로젝트 일", json!({"project": "화면 이은 프로젝트"}));
    let direct = tk(c, "화면 작은에 직접", json!({"areas": ["화면 작은"]}));
    tk(c, "화면 작은 끝난 일", json!({"areas": ["화면 작은"], "status": "done"}));
    let on_big = tk(c, "화면 큰 프로젝트 일", json!({"project": "화면 큰 프로젝트"}));
    let pg = page(c, id(&big));
    let kids = pg["project"]["children"].as_array().unwrap();
    let kid = |x: &Value| kids.iter().find(|k| k["id"] == x["id"]).cloned().unwrap_or_default();
    ck.check_d("자식 영역 줄에 남은 일 수", kid(&small)["open"].as_i64() == Some(2), kid(&small));
    ck.check_d("영역이 아닌 하위 줄에는 남은 일 수가 없다", kid(&mine).get("open").is_none(), kid(&mine));
    let todo = pg["todo"].as_array().unwrap();
    let row = |t: &Value| todo.iter().find(|r| r["id"] == t["id"]).cloned().unwrap_or_default();
    ck.check_d("작은 영역 프로젝트의 일에 작은 영역 이름", row(&in_small)["sub_area"] == small["title"], row(&in_small));
    ck.check_d("작은 영역에 직접 붙은 일에도", row(&direct)["sub_area"] == small["title"], row(&direct));
    ck.check_d("큰 영역 프로젝트의 일에는 없다", row(&on_big).get("sub_area").is_none(), row(&on_big));
    let plain = page(c, id(&linked));
    ck.check_d("프로젝트 페이지의 일에는 없다", plain["todo"][0].get("sub_area").is_none(), &plain["todo"]);
    ck.check_d("목록의 작은 영역 줄에 parent_id", listed(c, id(&small), "area")["parent_id"] == big["id"], listed(c, id(&small), "area"));
    ck.check("목록의 큰 영역 줄은 parent_id 가 비었다", listed(c, id(&big), "area")["parent_id"].is_null());
    let move_under = |child: &Value, up: &str| {
        c.try_call(&format!(
            "select coalesce(to_jsonb(core.move_under({}, {}, 'admin', {}, {up})), 'null')",
            lit_str(&c.host),
            c.epoch,
            id(child)
        ))
    };
    let up_of = |x: &Value| c.scalar(&format!("select count(*) from core.links where from_id = {} and kind = 'parent'", id(x)));
    let gone = move_under(&small, "null");
    ck.check_d("빈 부모는 떼기만 한다", gone.as_ref().is_ok_and(Value::is_null) && up_of(&small) == "0", format!("{gone:?}"));
    ck.check("부모가 없을 때 빈 부모도 된다", move_under(&small, "null").is_ok_and(|v| v.is_null()));
    ck.check("뗀 뒤 큰 영역 페이지에 작은 영역 일이 없다", !on_page(c, id(&big)).contains(&id(&direct)));
}

fn test_unlinked_from_small_shows_on_big(c: &Core, ck: &mut Checks) {
    let big = pj(c, "기록 큰", "area", json!({}));
    let small = pj(c, "기록 작은", "area", json!({"parent": big["id"]}));
    let t = tk(c, "기록 작은 일", json!({}));
    let lk = link(c, &t, &small);
    remove_link(c, lk).unwrap();
    let rows = changes_of(c, id(&big));
    let gone = rows.as_array().unwrap().iter().any(|r| r["changes"]["area_removed"] == small["title"]);
    ck.check_d("작은 영역에서 뗀 기록이 큰 영역 기록에 나온다", gone, &rows);
}

fn test_areas_of_two_levels(c: &Core, ck: &mut Checks) {
    let big = pj(c, "칩 큰", "area", json!({}));
    let small = pj(c, "칩 작은", "area", json!({"parent": big["id"]}));
    let t = tk(c, "칩 작은 일", json!({"areas": ["칩 작은"]}));
    let a = item(c, id(&t))["areas"].clone();
    ck.check_d(
        "작은 영역 줄에 큰 영역이 붙는다",
        a.as_array().unwrap().len() == 1 && a[0]["parent"] == json!({"id": big["id"], "name": "칩 큰"}),
        &a,
    );
    let top = tk(c, "칩 큰 일", json!({"areas": ["칩 큰"]}));
    ck.check("맨 위 영역 줄은 부모가 비었다", item(c, id(&top))["areas"][0]["parent"].is_null());
    let both = tk(c, "칩 둘 다", json!({"areas": ["칩 큰", "칩 작은", "칩 큰"]}));
    let got: BTreeSet<i64> = area_ids(&item(c, id(&both))).into_iter().collect();
    ck.check("같은 영역은 한 번이다", area_ids(&item(c, id(&both))).len() == 2 && got == BTreeSet::from([id(&big), id(&small)]));
    let pp = pj(c, "칩 프로젝트", "project", json!({}));
    link(c, &pp, &small);
    let inside = tk(c, "칩 안쪽", json!({"project": "칩 프로젝트", "areas": ["칩 작은"]}));
    let a = item(c, id(&inside))["areas"].clone();
    ck.check_d("직접 연결이 먼저다", a.as_array().unwrap().len() == 1 && a[0]["via"].is_null() && !a[0]["link_id"].is_null(), &a);
}

fn test_area_labels(c: &Core, ck: &mut Checks) {
    let big = pj(c, "표 큰", "area", json!({}));
    let sm = pj(c, "표 작은", "area", json!({"parent": big["id"]}));
    pj(c, "표 홀로", "area", json!({}));
    let hid = pj(c, "표 가린", "area", json!({}));
    pj(c, "표 가린 밑", "area", json!({"parent": hid["id"]}));
    // 영역에 민감을 붙이는 것도, 가린 영역 밑에 영역을 거는 것도 주인만이다(core.memory_confirm). 그래서 밑 영역을 먼저 만든다
    let veil = "do $$ begin perform set_config('engram.owner', 'on', true); update core.items set tags = '{민감}' where id = ID; end $$;";
    c.run(&veil.replace("ID", &id(&hid).to_string())).unwrap();
    let small = tk(c, "표 작은 일", json!({"areas": ["표 작은"]}));
    let top = tk(c, "표 큰 일", json!({"areas": ["표 큰"]}));
    let none = tk(c, "표 없는 일", json!({}));
    let two = tk(c, "표 둘", json!({"areas": ["표 작은", "표 홀로"]}));
    let pp = pj(c, "표 프로젝트", "project", json!({}));
    link(c, &pp, &sm);
    let inside = tk(c, "표 안쪽", json!({"project": "표 프로젝트"}));
    let mixed = tk(c, "표 섞임", json!({"areas": ["표 가린 밑", "표 작은"]}));
    let veiled = tk(c, "표 가린 일", json!({"areas": ["표 가린"]}));
    let all = [&small, &top, &none, &two, &inside, &mixed, &veiled];
    let s = |v: &str| v.to_owned();
    let want_open = vec![
        (id(&small), s("표 큰 › 표 작은")),
        (id(&top), s("표 큰")),
        (id(&two), s("표 큰 › 표 작은, 표 홀로")),
        (id(&inside), s("표 큰 › 표 작은")),
        (id(&mixed), s("표 가린 › 표 가린 밑, 표 큰 › 표 작은")),
        (id(&veiled), s("표 가린")),
    ];
    let got = labels(c, &all, &[]);
    ck.check_d("이름표는 「큰 › 작은」이고 영역 없는 일은 줄이 없다", got == want_open, format!("{got:?}"));
    let want_hidden = vec![
        (id(&small), s("표 큰 › 표 작은")),
        (id(&top), s("표 큰")),
        (id(&two), s("표 큰 › 표 작은, 표 홀로")),
        (id(&inside), s("표 큰 › 표 작은")),
        (id(&mixed), s("표 큰 › 표 작은")),
    ];
    let got = labels(c, &all, &["민감"]);
    ck.check_d("가린 영역과 그 자식은 이름표에서 빠진다", got == want_hidden, format!("{got:?}"));
}

fn test_archived_area_is_not_a_name(c: &Core, ck: &mut Checks) {
    let shelved = pj(c, "보관 영역", "area", json!({"status": "보관"}));
    let open = pj(c, "보관 영역 아님", "area", json!({}));
    let shelved_pj = pj(c, "보관 프로젝트 이름", "project", json!({"status": "보관"}));
    let call = |f: &str, q: &str| c.call(&format!("select core.{f}({}{})", lit_str(q), if f == "area_pick" { ", '{}'" } else { "" }));
    let bad = reject(c.capture(&json!([{"kind": "task", "title": "x", "areas": ["보관 영역"]}]), &key(), O));
    ck.check("보관한 영역 이름으로 붙이면 unknown_area 다", bad.as_deref() == Some("unknown_area"));
    for f in ["resolve_area", "area_pick"] {
        let got = call(f, "보관 영역");
        ck.check_d(
            format!("{f}: 보관한 영역은 풀리지 않고 후보에도 없다"),
            got.get("id").is_none() && ids(&got["candidates"]) == [id(&open)],
            format!("{got}"),
        );
        ck.check(format!("{f}: 보관 안 한 영역은 그대로 풀린다"), call(f, "보관 영역 아님")["id"] == open["id"]);
    }
    ck.check("area_pick: 보관한 영역의 번호도 풀리지 않는다", call("area_pick", &shelved["id"].to_string()).get("id").is_none());
    ck.check("보관한 프로젝트 이름 풀기는 그대로다", call("resolve_project", "보관 프로젝트 이름")["id"] == shelved_pj["id"]);
}

type T = fn(&Core, &mut Checks);

#[test]
fn areas() {
    let tests: Vec<(&str, T)> = vec![
        ("test_link_only_points_at_an_area", test_link_only_points_at_an_area),
        ("test_capture_carries_areas", test_capture_carries_areas),
        ("test_unknown_area_leaves_nothing", test_unknown_area_leaves_nothing),
        ("test_archived_area_is_not_a_name", test_archived_area_is_not_a_name),
        ("test_area_in_project_slot_becomes_a_link", test_area_in_project_slot_becomes_a_link),
        ("test_update_keeps_the_project", test_update_keeps_the_project),
        ("test_replay_of_an_area_update", test_replay_of_an_area_update),
        ("test_inbox_needs_neither", test_inbox_needs_neither),
        ("test_area_page_gathers", test_area_page_gathers),
        ("test_board_of_an_area", test_board_of_an_area),
        ("test_board_of_a_big_area", test_board_of_a_big_area),
        ("test_repo_only_area_children", test_repo_only_area_children),
        ("test_parent_of_a_project_stays_apart", test_parent_of_a_project_stays_apart),
        ("test_item_says_how_the_area_came", test_item_says_how_the_area_came),
        ("test_purge_stops_at_area_links", test_purge_stops_at_area_links),
        ("test_area_changes_are_visible", test_area_changes_are_visible),
        ("test_big_area_gathers_small", test_big_area_gathers_small),
        ("test_depth_is_two", test_depth_is_two),
        ("test_unlinked_from_small_shows_on_big", test_unlinked_from_small_shows_on_big),
        ("test_areas_of_two_levels", test_areas_of_two_levels),
        ("test_area_labels", test_area_labels),
        ("test_area_screen_data", test_area_screen_data),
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

/// 큰 영역 3 · 작은 영역 10 · 프로젝트 150 · 할 일 2,000 에서 대시보드 묶음, 큰 영역 페이지, 할 일 목록이 각 0.5초 안이다.
/// 운영 모양을 따라 작은 영역 하나에 area 로 이은 거래처 58 · 저장소 35 · 끝난 일 12,000 을 더한다
/// (`member_ids` 가 줄마다 items 를 다 훑던 회귀를 이 크기에서 잡는다).
#[test]
fn areas_speed() {
    let db = TestDb::migrated("areas_speed");
    let c = Core::new(&db);
    let bigs: Vec<Value> = (0..3).map(|b| pj(&c, &format!("속도 큰 {b}"), "area", json!({}))).collect();
    let smalls: Vec<Value> = (0..10).map(|s| pj(&c, &format!("속도 작은 {s}"), "area", json!({"parent": bigs[s % 3]["id"]}))).collect();
    for n in 0..150 {
        let pp = pj(&c, &format!("속도 프로젝트 {n}"), "project", json!({}));
        if n % 2 == 0 {
            link(&c, &pp, &smalls[n % 10]);
        } else {
            parent(&c, &pp, &smalls[n % 10]).unwrap();
        }
    }
    let clients: Vec<Value> = (0..58).map(|n| pj(&c, &format!("속도 거래처 {n}"), "client", json!({}))).collect();
    for cl in &clients {
        link(&c, cl, &smalls[0]);
    }
    for n in 0..35 {
        pj(&c, &format!("속도 저장소 {n}"), "repo", json!({}));
    }
    // 끝난 일 1,000 은 거래처에, 나머지 11,000 은 영역 밖 저장소에 둔다(전체 행 수가 줄마다 훑는 값을 키운다)
    for chunk in 0..60 {
        let items: Vec<Value> = (0..200)
            .map(|k| {
                let n = chunk * 200 + k;
                let home = if n < 1000 { format!("속도 거래처 {}", n % 58) } else { format!("속도 저장소 {}", n % 35) };
                json!({"kind": "task", "title": format!("속도 끝난 일 {n}"), "status": "done", "project": home})
            })
            .collect();
        c.capture(&Value::Array(items), &key(), O).unwrap();
    }
    for chunk in 0..10 {
        let items: Vec<Value> = (0..200)
            .map(|k| {
                let n = chunk * 200 + k;
                match n % 3 {
                    0 => json!({"kind": "task", "title": format!("속도 일 {n}"), "project": format!("속도 프로젝트 {}", n % 150)}),
                    1 => json!({"kind": "task", "title": format!("속도 일 {n}"), "areas": [format!("속도 작은 {}", n % 10)]}),
                    _ => json!({"kind": "task", "title": format!("속도 일 {n}")}),
                }
            })
            .collect();
        c.capture(&Value::Array(items), &key(), O).unwrap();
    }
    // 운영 DB 처럼 통계를 둔다(자동 analyze). 통계 없는 플래너는 운영과 다른 계획을 골라 회귀를 가린다
    c.run("analyze").unwrap();
    let big = id(&bigs[0]);
    let mut ck = Checks::new("areas_speed");
    let time = |sql: &str| {
        c.call(sql);
        let t = Instant::now();
        c.call(sql);
        t.elapsed()
    };
    let limit = Duration::from_millis(500);
    for (name, sql) in [
        ("대시보드 묶음(project_lists)", "select core.project_lists(array['project','client','repo','area','person','place'])".to_owned()),
        ("큰 영역 페이지(project_page)", format!("select core.project_page({big})")),
        (
            "큰 영역 할 일과 이름표(todos)",
            format!(
                "with t as materialized (select a.id from core.state_at('infinity') a \
                  where a.kind = 'task' and a.status in ('todo', 'blocked') and not core.work_task(a.id) \
                    and a.id in (select core.member_ids({big}))) \
                 select jsonb_build_object('n', (select count(*) from t), 'labels', \
                   (select jsonb_agg(l) from core.area_labels(array(select id from t limit 500), '{{}}') l))"
            ),
        ),
    ] {
        let took = time(&sql);
        ck.check_d(format!("{name} 0.5초 안"), took < limit, format!("{took:?}"));
    }
    // 시험 행은 운영보다 좁아 시간만으로는 경계에서 흔들린다. 프로젝트 줄마다 items 를 다 훑지 않는지 계획으로 본다
    let plan: Value = serde_json::from_str(
        &db.admin("explain (format json) select count(*) from core.items p, lateral core.member_ids(p.id) m(id) where p.kind = 'project'"),
    )
    .unwrap();
    let mut scans = Vec::new();
    seq_scans(&plan, &mut scans);
    ck.check_d("대시보드가 줄마다 items 를 다 훑지 않는다(member_ids)", scans == ["p"], format!("{scans:?}"));
}

/// 계획에서 items 를 순차로 훑는 노드의 별칭들.
fn seq_scans(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            if o.get("Node Type").and_then(Value::as_str) == Some("Seq Scan")
                && o.get("Relation Name").and_then(Value::as_str) == Some("items")
            {
                out.push(o.get("Alias").and_then(Value::as_str).unwrap_or_default().to_owned());
            }
            o.values().for_each(|x| seq_scans(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| seq_scans(x, out)),
        _ => {}
    }
}
