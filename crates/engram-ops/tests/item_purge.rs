//! 항목 완전 삭제(core.purge_item)와 옛 변경 기록 지우기(core.clear_history).
//! 시험 DB(`rt_item_purge_*`)만 쓴다. A1~A5 는 API(`engram`)를 띄워 경로를 HTTP 로 부른다.
//! 주인과 손님은 시험 설정에 적는다(`owner_actor = "user"`, `engram_actors = ["mybot", "user"]`).

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value, json};

const OLD_DAY: &str = "2026-10-01";
const NEW_DAY: &str = "2026-10-09";

fn purge_k(c: &Core, item: i64, apply: bool, contents: bool, inside: Option<i64>) -> R {
    c.try_call(&format!(
        "select core.purge_item({}, {}, 'user', {item}, {contents}, {}, '시험 정리', {apply})",
        lit_str(&c.host),
        c.epoch,
        inside.map_or("null".to_owned(), |n| n.to_string())
    ))
}

fn purge(c: &Core, item: i64, apply: bool) -> R {
    purge_k(c, item, apply, false, None)
}

fn clear(c: &Core, item: Option<i64>, before: Option<&str>, apply: bool) -> R {
    c.try_call(&format!(
        "select core.clear_history({}, {}, 'user', {}, {}::timestamptz, '기록 정리', {apply})",
        lit_str(&c.host),
        c.epoch,
        item.map_or("null".to_owned(), |n| n.to_string()),
        engram_core::pg::lit_opt(before)
    ))
}

/// 지금 값. 기록을 지워도 그대로여야 한다.
fn now(c: &Core, item: i64) -> Value {
    let it = c.call(&format!("select core.item({item})"));
    let mut out = json!({});
    for k in ["title", "body", "status", "day", "project_id", "tags", "version", "starts_at", "ends_at"] {
        out[k] = it.get(k).cloned().unwrap_or(Value::Null);
    }
    out
}

fn events(c: &Core, item: i64) -> Value {
    c.call(&format!(
        "select coalesce(jsonb_agg(jsonb_build_object('v', version, 'c', changes) order by version), '[]') from core.item_events where item_id = {item}"
    ))
}

fn first_id(v: &Value) -> i64 {
    id(&v["items"][0])
}

#[test]
fn item_purge() {
    let mut ck = Checks::new("item_purge");
    let db = TestDb::migrated("item_purge");
    let c = Core::new(&db);
    let one = |sql: &str| c.scalar(sql);
    let cap = |items: Value, key: &str, o: Opt| c.capture(&items, key, o).unwrap();
    let upd = |i: i64, v: i64, ch: Value, o: Opt| c.update(i, v, &ch, o).unwrap()["item"].clone();
    let t0 = |title: &str| json!([task(title, json!({}))]);

    let d = cap(t0("지울 일"), "i1", Opt { text: Some("지울 일 원문"), ..O });
    let (doc, gone) = (d["document_id"].as_i64().unwrap(), first_id(&d));
    let other = first_id(&cap(t0("남을 일"), "i2", O));
    add_link(&c, other, gone, "related").unwrap();
    embed_docs(&c, &[doc]);

    let before = purge_rows(&c);
    let pv = purge(&c, gone, false).unwrap();
    ck.check_d(
        "I1 미리 보기: 지울 것만 세고 아무것도 바꾸지 않는다",
        pv["applied"] == false
            && pv["items"] == json!([gone])
            && pv["moved"] == json!([])
            && pv["inside"] == 0
            && pv["counts"]["items"] == 1
            && pv["counts"]["item_events"] == 1
            && pv["counts"]["links"] == 1
            && pv["counts"]["documents"] == 1
            && pv["counts"]["embeddings"].as_i64().unwrap_or(0) >= 1
            && purge_rows(&c) == before,
        &pv,
    );

    let done = purge(&c, gone, true).unwrap();
    ck.check_d(
        "I2 지우면 항목, 기록, 연결, 원문, 벡터가 사라지고 다른 항목은 남는다",
        done["applied"] == true
            && truthy(&done["purge_id"])
            && one(&format!("select count(*) from core.items where id = {gone}")) == "0"
            && one(&format!("select count(*) from core.item_events where item_id = {gone}")) == "0"
            && one(&format!("select count(*) from core.links where to_id = {gone}")) == "0"
            && one(&format!("select count(*) from core.documents where id = {doc}")) == "0"
            && one(&format!("select count(*) from search.embeddings where document_id = {doc}")) == "0"
            && one(&format!("select count(*) from core.items where id = {other}")) == "1",
        &done,
    );
    ck.check(
        "I3 지운 일은 내용 없이 수만 남는다",
        one(&format!("select kind || '|' || item_ids::text from core.purges where id = {}", done["purge_id"]))
            == format!("item|{{{gone}}}")
            && !one(&format!("select to_jsonb(p)::text from core.purges p where id = {}", done["purge_id"])).contains("지울 일"),
    );

    let two = cap(
        json!([task("같이 태어난 일 하나", json!({})), task("같이 태어난 일 둘", json!({}))]),
        "i4",
        Opt { text: Some("두 일 원문"), ..O },
    );
    let (a_id, b_id, shared) = (id(&two["items"][0]), id(&two["items"][1]), two["document_id"].clone());
    let keep_doc = purge(&c, a_id, true).unwrap();
    ck.check_d(
        "I4 원문을 나눠 쓰는 일을 지우면 원문은 남고 그 일만 사라진다",
        one(&format!("select count(*) from core.documents where id = {shared}")) == "1"
            && one(&format!("select count(*) from core.items where id = {b_id}")) == "1"
            && keep_doc["counts"]["documents"] == 0,
        &keep_doc,
    );

    let pj = create_project(&c, "시험 프로젝트", &json!({"aliases": ["시험 별칭"]})).unwrap()["project"].clone();
    let t1 = first_id(&cap(json!([task("안의 일", json!({"project": "시험 프로젝트"}))]), "i5", O));
    let n1 = first_id(&cap(json!([{"kind": "note", "title": "안의 노트", "project": "시험 프로젝트"}]), "i6", O));
    let pv = purge(&c, id(&pj), false).unwrap();
    ck.check_d(
        "I5 프로젝트 미리 보기는 안의 항목 수를 알린다",
        pv["inside"] == 2 && pv["moved"] == json!([t1, n1]) && pv["items"] == json!([pj["id"]]),
        &pv,
    );
    let out = purge(&c, id(&pj), true).unwrap();
    ck.check_d(
        "I6 프로젝트만 지우면 안의 항목은 인박스로 가고 기록이 남는다",
        one(&format!("select count(*) from core.items where id = {}", pj["id"])) == "0"
            && c.call(&format!("select core.item({t1})"))["project_id"].is_null()
            && events(&c, t1).as_array().unwrap().iter().any(|e| e["c"].get("project_id").is_some())
            && one(&format!("select count(*) from core.aliases where alias = {}", lit_str("시험 별칭"))) == "0",
        &out,
    );

    let p2 = id(&create_project(&c, "모두 지울 프로젝트", &json!({})).unwrap()["project"]);
    let inner: Vec<i64> = (0..3)
        .map(|i| {
            first_id(&cap(json!([task(&format!("모두 지울 일 {i}"), json!({"project": "모두 지울 프로젝트"}))]), &format!("i7-{i}"), O))
        })
        .collect();
    let keep = first_id(&cap(t0("프로젝트 밖의 일"), "i7-x", O));
    let out = purge_k(&c, p2, true, true, None).unwrap();
    let mut got: Vec<i64> = out["items"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
    got.sort();
    let mut want = vec![p2];
    want.extend(&inner);
    want.sort();
    let list = inner.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    ck.check_d(
        "I7 안의 항목까지 지우면 프로젝트와 항목이 모두 사라지고 밖의 일은 남는다",
        one(&format!("select count(*) from core.items where id = any (array[{p2}, {list}])")) == "0"
            && one(&format!("select count(*) from core.items where id = {keep}")) == "1"
            && got == want,
        &out,
    );

    let p3 = id(&create_project(&c, "늘어나는 프로젝트", &json!({})).unwrap()["project"]);
    let seen = first_id(&cap(json!([task("봐 둔 일", json!({"project": "늘어나는 프로젝트"}))]), "i7b", O));
    let looked = purge(&c, p3, false).unwrap()["inside"].as_i64().unwrap();
    let late = first_id(&cap(json!([task("봇이 뒤에 넣은 일", json!({"project": "늘어나는 프로젝트"}))]), "i7c", O));
    let changed = reject(purge_k(&c, p3, true, true, Some(looked)));
    let three = format!("select count(*) from core.items where id in ({p3}, {seen}, {late})");
    ck.check_d(
        "I7b 본 수와 안의 항목 수가 다르면 지우지 않는다",
        changed.as_deref() == Some("purge_changed") && one(&three) == "3",
        format!("{changed:?}"),
    );
    purge_k(&c, p3, true, true, Some(looked + 1)).unwrap();
    ck.check("I7c 수가 맞으면 지운다", one(&three) == "0");

    let area = id(&create_project(&c, "시험 영역", &json!({"subkind": "area"})).unwrap()["project"]);
    let linked = first_id(&cap(t0("영역에 든 일"), "i8", O));
    add_link(&c, linked, area, "area").unwrap();
    purge(&c, area, true).unwrap();
    ck.check(
        "I8 영역을 지워도 거기 잇던 일은 남고 연결만 사라진다",
        one(&format!("select count(*) from core.items where id = {linked}")) == "1"
            && one(&format!("select count(*) from core.links where from_id = {linked}")) == "0",
    );

    let switch = |open: bool| c.run(&format!("select kb.set_purge_open({}, {}, {open});", lit_str(&c.host), c.epoch)).unwrap();
    switch(false);
    let closed = reject(purge(&c, keep, true));
    let looks = purge(&c, keep, false).unwrap();
    let cleared = reject(clear(&c, Some(keep), None, true));
    switch(true);
    ck.check_d(
        "I9 스위치가 꺼져 있으면 지우지 못하고 미리 보기는 된다",
        closed.as_deref() == Some("purge_closed") && cleared == closed && looks["applied"] == false,
        format!("({closed:?}, {cleared:?})"),
    );
    ck.check(
        "I10 없는 항목은 not_found",
        reject(purge(&c, 999999, false)).as_deref() == Some("not_found")
            && reject(clear(&c, Some(999999), None, false)).as_deref() == Some("not_found"),
    );

    let t = cap(json!([task("기록 많은 일", json!({"day": OLD_DAY}))]), "h1", O)["items"][0].clone();
    let mut v = t["version"].as_i64().unwrap();
    for changes in [
        json!({"title": "고친 제목"}),
        json!({"body": "첫 본문 비밀글"}),
        json!({"body": "둘째 본문"}),
        json!({"day": NEW_DAY}),
        json!({"tags": ["표시"]}),
        json!({"title": "마지막 제목", "status": "done"}),
    ] {
        v = upd(id(&t), v, changes, O)["version"].as_i64().unwrap();
    }
    let (state, n) = (now(&c, id(&t)), events(&c, id(&t)).as_array().unwrap().len() as i64);
    let before = purge_rows(&c);
    let pv = clear(&c, Some(id(&t)), None, false).unwrap();
    ck.check_d(
        "H1 미리 보기는 지울 줄 수만 세고 아무것도 바꾸지 않는다",
        pv["applied"] == false && pv["counts"]["item_events"] == n - 2 && pv["counts"]["kept"] == 2 && purge_rows(&c) == before,
        &pv,
    );
    let out = clear(&c, Some(id(&t)), None, true).unwrap();
    let kept = events(&c, id(&t));
    ck.check_d("H2 기록을 지워도 지금 값은 그대로다", now(&c, id(&t)) == state, format!("({}, {state})", now(&c, id(&t))));
    let cs: Vec<Value> = kept.as_array().unwrap().iter().map(|e| e["c"].clone()).collect();
    ck.check_d(
        "H3 상태와 날짜의 마지막 줄만 남고 그 줄에서도 다른 값은 빠진다",
        cs == [json!({"day": NEW_DAY}), json!({"status": "done"})],
        &kept,
    );
    ck.check_d("H4 옛 본문이 기록에서 사라진다", !events(&c, id(&t)).to_string().contains("첫 본문 비밀글"), &kept);
    ck.check_d("H5 지운 일은 수만 남는다", one(&format!("select kind from core.purges where id = {}", out["purge_id"])) == "history", &out);
    let sv = state["version"].as_i64().unwrap();
    let v2 = upd(id(&t), sv, json!({"title": "지운 뒤 고침"}), O);
    ck.check_d("H6 지운 뒤에도 고칠 수 있다", v2["title"] == "지운 뒤 고침" && v2["version"] == sv + 1, &v2);
    let day = c.call(&format!("select core.day_view({}::date, 50)", lit_str(OLD_DAY)));
    ck.check_d("H7 지난 날 화면이 깨지지 않는다", day.get("open").is_some(), day.to_string().chars().take(200).collect::<String>());

    let e1 = cap(json!([{"kind": "event", "title": "시각 있는 일정", "day": OLD_DAY, "starts_at": "10:00", "ends_at": "11:00"}]), "h8", O)
        ["items"][0]
        .clone();
    let e2 = upd(id(&e1), e1["version"].as_i64().unwrap(), json!({"title": "일정 제목 고침"}), O);
    let kept_event = now(&c, id(&e1));
    clear(&c, Some(id(&e1)), None, true).unwrap();
    ck.check_d("H8 일정의 시각도 그대로다", now(&c, id(&e1)) == kept_event && e2["version"] == kept_event["version"], now(&c, id(&e1)));

    let r = cap(t0("기간으로 지울 일"), "h9", at("2026-09-01T09:00:00+09:00"))["items"][0].clone();
    let u = upd(id(&r), r["version"].as_i64().unwrap(), json!({"title": "옛 고침"}), at("2026-09-02T09:00:00+09:00"));
    upd(id(&r), u["version"].as_i64().unwrap(), json!({"title": "새 고침"}), at("2026-10-02T09:00:00+09:00"));
    let before_n = events(&c, id(&r)).as_array().unwrap().len();
    clear(&c, Some(id(&r)), Some("2026-09-15T00:00:00+09:00"), true).unwrap();
    let titles: Vec<Value> =
        events(&c, id(&r)).as_array().unwrap().iter().map(|e| e["c"].get("title").cloned().unwrap_or(Value::Null)).collect();
    ck.check_d(
        "H9 날짜를 주면 그 이전 기록만 지운다",
        !titles.contains(&json!("옛 고침")) && titles.contains(&json!("새 고침")) && titles.len() < before_n,
        format!("{titles:?}"),
    );

    let s = cap(t0("원문을 준 일"), "h10", O)["items"][0].clone();
    let sid = id(&s);
    let u = upd(
        sid,
        s["version"].as_i64().unwrap(),
        json!({"title": "원문으로 고침"}),
        Opt { key: Some("h10-src"), text: Some("고칠 때 준 원문"), ..O },
    );
    upd(
        sid,
        u["version"].as_i64().unwrap(),
        json!({"title": "둘째 원문으로 고침"}),
        Opt { key: Some("h10-new"), text: Some("둘째 원문"), ..O },
    );
    let source = one("select id from core.documents where source_key = 'h10-src'");
    let newest = one("select id from core.documents where source_key = 'h10-new'");
    let last_v = |e: Value| e.as_array().unwrap().last().unwrap()["v"].clone();
    let last_row = last_v(events(&c, sid));
    clear(&c, Some(sid), None, true).unwrap();
    ck.check(
        "H10 기록이 가리키던 옛 원문은 쓰는 곳이 없으면 사라진다",
        one(&format!("select count(*) from core.documents where id = {source}")) == "0",
    );
    ck.check(
        "H10b 가장 새로운 원문은 남아서 가져오기가 지금 판을 알아본다",
        one(&format!("select count(*) from core.item_events where item_id = {sid} and document_id = {newest}")) == "1",
    );
    ck.check_d("H10c 마지막 줄이 남아 최근 활동 시각이 그대로다", last_v(events(&c, sid)) == last_row, events(&c, sid));
    let born = one(&format!("select document_id from core.items where id = {sid}"));
    ck.check("H11 항목이 태어난 원문은 남는다", one(&format!("select count(*) from core.documents where id = {born}")) == "1");

    ck.check("H12 전체 지우기는 날짜가 있어야 한다", reject(clear(&c, None, None, false)).as_deref() == Some("invalid_change"));
    // 기록은 시험을 돌리는 지금 생기니, 박힌 날짜 대신 내일(KST)을 준다. 박힌 날이 지나면 앞의 기록이 0이 됐다
    let tomorrow = Dt::now_kst().days(1).fmt("%Y-%m-%dT%H:%M:%S+09:00");
    let whole = clear(&c, None, Some(&tomorrow), false).unwrap();
    ck.check_d(
        "H13 날짜를 주면 전체를 미리 볼 수 있다",
        whole["applied"] == false && whole["counts"]["items"].as_i64().unwrap_or(0) >= 1,
        &whole,
    );

    let tmp = Tmp::new("item-purge-api");
    let api = start_api(
        &conf(&tmp, "api.toml", None, &[("owner_actor", toml::Value::String("user".into()))]),
        Some(&db.name),
        &[("ENGRAM_SELF_HOST", c.host.as_str())],
        &tmp.join("api.log"),
    );
    let (me, guest) = ("user", "mybot");
    let fresh = first_id(&cap(t0("API 로 지울 일"), "a1", O));
    let (_, looked) = api.post("/purge-item", &json!({"actor": me, "id": fresh, "reason": "시험"}));
    let (_, half) = api.post("/purge-item", &json!({"actor": me, "id": fresh, "reason": "시험", "apply": "true"}));
    ck.check_d("A1 apply 가 JSON true 가 아니면 미리 보기다", looked["applied"] == false && half["applied"] == false, &half);
    let p_guest = api.post("/purge-item", &json!({"actor": guest, "id": fresh, "reason": "시험", "apply": true}));
    let c_guest = api.post("/clear-history", &json!({"actor": guest, "id": fresh, "reason": "시험", "apply": true}));
    ck.check(
        "A2 소유자가 아니면 못 지운다",
        (p_guest.0, &p_guest.1["error"]) == (403, &json!("not_owner")) && (c_guest.0, &c_guest.1["error"]) == (403, &json!("not_owner")),
    );
    let bad = [
        ("/purge-item", json!({"actor": me, "id": fresh, "reason": " "})),
        ("/purge-item", json!({"actor": me, "id": fresh, "reason": "r", "contents": "yes"})),
        ("/clear-history", json!({"actor": me, "reason": "r"})),
        ("/clear-history", json!({"actor": me, "reason": "r", "before": "어제"})),
        ("/clear-history", json!({"actor": me, "reason": "r", "before": "2026-13-45"})),
    ];
    let wrong: Vec<bool> = bad.iter().filter_map(|(path, body)| (api.post(path, body).0 == 400).then_some(true)).collect();
    ck.check_d("A3 이유가 없거나 값이 틀리면 400", wrong.len() == bad.len(), format!("{wrong:?}"));
    let (_, gone_now) = api.post("/purge-item", &json!({"actor": me, "id": fresh, "reason": "시험", "apply": true}));
    let (code, read) = api.get(&format!("/item?id={fresh}"));
    ck.check_d(
        "A4 지운 항목을 읽으면 지운 기록을 알린다",
        gone_now["applied"] == true && code == 404 && read["purged"]["purge_id"] == gone_now["purge_id"],
        &gone_now,
    );
    let (_, whole) = api.post("/clear-history", &json!({"actor": me, "reason": "시험", "before": "2026-09-15"}));
    ck.check_d("A5 날짜로 전체를 미리 본다", whole["applied"] == false, &whole);

    let direct = reject(c.run(&format!("delete from core.item_events where item_id = {keep};")));
    let direct2 = reject(c.run(&format!("update core.item_events set changes = '{{}}' where item_id = {keep};")));
    ck.check_d(
        "H14 지우기 함수 밖에서는 기록을 지우거나 고칠 수 없다",
        direct.as_deref() == Some("history_append_only") && direct2 == direct,
        format!("({direct:?}, {direct2:?})"),
    );
}
