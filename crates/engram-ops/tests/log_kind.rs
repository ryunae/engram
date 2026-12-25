//! 091 작업일지 종류(log). 시험 DB `rt_logkind_*` 만 쓴다.
//!
//! M: 090 까지만 올린 DB 에 옛 모양 작업일지(노트 + 태그 작업일지)를 넣고 091 을 올리면, 같은 번호 그대로 log 가 되고
//!    연결과 바뀐 기록이 남으며, 옮긴 행이 ops.kind_moves 에 적히는지.
//! N: 091 뒤 새 작업일지(작업판 글, 화면의 남기기, 태그만 단 노트)는 log 로 들어가고, 노트 목록, 노트 찾기, 찾기(/find),
//!    날짜 보기의 노트, 연결(백링크) 어디에도 나오지 않으며, 그 일의 작업일지 칸과 날짜 보기의 한 일에는 나오는지.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Value, json, last_line};

fn item(c: &Core, id: i64) -> Value {
    c.call(&format!("select core.item({id})"))
}

/// 노트를 만들고 태그를 작업일지로 바꾼다. 고치기는 종류를 바꾸지 않으므로 091 전의 작업일지와 같은 모양(노트 + 태그)이 된다.
fn old_log(c: &Core, title: &str, body: &str) -> i64 {
    let made = o(c, "note", title, json!({"body": body}));
    let id = id(&made);
    let v = item(c, id)["version"].as_i64().unwrap();
    c.update(id, v, &json!({"tags": ["작업일지"]}), O).unwrap();
    id
}

/// 원문 글에도 같은 말을 넣는다. 찾기(/find)는 원문 글을 본다.
fn said(c: &Core, kind: &str, title: &str, kw: Value) -> i64 {
    let it = with(&json!({"kind": kind, "title": title}), kw);
    id(&c.capture(&json!([it]), &key(), Opt { text: Some(title), ..O }).unwrap()["items"][0])
}

fn kind_of(c: &Core, id: i64) -> String {
    c.scalar(&format!("select kind from core.items where id = {id}"))
}

fn list(c: &Core, kind: &str, q: Option<&str>) -> Vec<i64> {
    let v = c.call(&format!("select core.note_list(array[]::text[], {}, 200, 0, {})", q.map_or("null".to_owned(), lit_str), lit_str(kind)));
    ids(&v["items"])
}

fn find(c: &Core, q: &str) -> Vec<i64> {
    let v = c.rows(&format!("select item_id as id from search.find_items({}, 200)", lit_str(q)));
    ids(&v)
}

fn search(c: &Core, q: &str) -> Vec<i64> {
    let v = c.call(&format!("select core.item_search({}, 200)", lit_str(q)));
    ids(&v)
}

fn backlinks(c: &Core, id: i64) -> Vec<i64> {
    let v = c.call(&format!("select core.links_of({id})"));
    v["in"].as_array().unwrap().iter().map(|l| l["item"]["id"].as_i64().unwrap()).collect()
}

fn journal(c: &Core, id: i64) -> Vec<i64> {
    ids(&c.call(&format!("select core.item_journal({id})")))
}

fn work(c: &Core, name: &str, args: &str) -> Value {
    c.call(&format!("select core.work_{name}({}, {}, 'mybot', 's1', {args})", lit_str(&c.host), c.epoch))
}

#[test]
fn upgrade_091() {
    let mut ck = Checks::new("log_kind M");
    let db = TestDb::empty("logkind_up");
    let c = Core::new(&db);
    let up = migrate_upto(&db, Some(90));
    ck.check_d("M0 090 까지만 적용", up.status.success() && version(&db) <= 90, last_line(&stdout(&up)));
    // 090 에는 함수 파일이 깔리지 않는다. 지금 함수를 깔아 옛 데이터를 넣는다(종류 검사는 아직 090 의 것).
    let f = std::process::Command::new(env!("CARGO_BIN_EXE_engram-migrate"))
        .args(["--config", &base().path.to_string_lossy(), "--db", &db.name, "--functions-only"])
        .output()
        .unwrap();
    ck.check_d("M1 함수만 깔기", f.status.success(), last_line(&stdout(&f)));
    // 094 전이라 옛 9칸 update_item 이 새 10칸과 함께 남는다. 9칸 호출이 옛 본문으로 가지 않게 094 가 하는 대로 지운다.
    db.admin("drop function core.update_item(text, integer, text, bigint, integer, jsonb, text, text, text)");

    c.seed_projects(&["A"]);
    let t = id(&o(&c, "task", "옛 일", json!({"project": "A"})));
    let log = old_log(&c, "옛 작업일지 qxlog", &format!("한 일 qxlog\n\n[[#{t}]]"));
    let note = id(&o(&c, "note", "사람 노트 qxlog", json!({"tags": ["메모"], "body": format!("[[#{log}]] 를 본다")})));
    let before = (item(&c, log), c.rows(&format!("select * from core.item_events where item_id = {log} order by version")));
    let links_before = c.rows(&format!("select id, from_id, to_id, kind from core.links where {log} in (from_id, to_id) order by id"));
    ck.check("M2 091 전에는 작업일지가 노트다", kind_of(&c, log) == "note" && kind_of(&c, note) == "note");

    let up = migrate_upto(&db, None);
    ck.check_d("M3 091 적용", up.status.success() && version(&db) >= 91, last_line(&stdout(&up)));
    let after = item(&c, log);
    let mut was = before.0.clone();
    was["kind"] = json!("log");
    ck.check_d("M4 같은 번호, 같은 제목, 본문, 태그, 판이고 종류만 log", after == was, &after);
    // 091 뒤 마이그레이션이 더한 칸(117 의 묶음 번호 set_id)은 옛 줄에서 비어 있는지만 보고 뺀 채 견준다
    let mut events = c.rows(&format!("select * from core.item_events where item_id = {log} order by version"));
    let later_empty =
        events.as_array_mut().unwrap().iter_mut().all(|r| r.as_object_mut().unwrap().remove("set_id").is_none_or(|v| v.is_null()));
    ck.check(
        "M5 바뀐 기록과 연결이 그대로다",
        later_empty
            && events == before.1
            && c.rows(&format!("select id, from_id, to_id, kind from core.links where {log} in (from_id, to_id) order by id"))
                == links_before,
    );
    ck.check("M6 사람 노트는 노트 그대로", kind_of(&c, note) == "note");
    let moved = c.rows("select item_id, from_kind, to_kind from ops.kind_moves");
    ck.check_d("M7 옮긴 행이 ops.kind_moves 에 한 줄", moved == json!([{"item_id": log, "from_kind": "note", "to_kind": "log"}]), &moved);
    ck.check_d(
        "M8 노트 목록에서 빠지고 log 목록에 있다",
        !list(&c, "note", None).contains(&log) && list(&c, "log", None) == vec![log],
        format!("{:?}", list(&c, "log", None)),
    );
    ck.check_d("M9 그 일의 작업일지 칸에 그대로 나온다", journal(&c, t) == vec![log], format!("{:?}", journal(&c, t)));
    ck.check_d("M10 그 일의 연결(백링크)에는 없다", !backlinks(&c, t).contains(&log), format!("{:?}", backlinks(&c, t)));
    ck.check_d("M11 노트가 건 [[#번호]] 연결은 남는다", backlinks(&c, log).contains(&note), format!("{:?}", backlinks(&c, log)));
    let bad = c.run(&format!("update core.items set kind = 'note' where id = {log}"));
    ck.check("M12 종류 고정 트리거가 다시 켜져 있다", reject(bad).as_deref() == Some("invalid_change"));
}

#[test]
fn log_nowhere() {
    let mut ck = Checks::new("log_kind N");
    let db = TestDb::migrated("logkind_new");
    let c = Core::new(&db);
    c.seed_projects(&["A"]);
    let t = id(&o(&c, "task", "할 일 qxnew", json!({"project": "A"})));
    work(&c, "claim", &format!("{t}, null, false, null, null"));
    work(&c, "post", &format!("{t}, '{{}}'::jsonb, null, '작업판 글 qxnew', false"));
    let posted = journal(&c, t);
    ck.check_d(
        "N1 작업판 글은 log 로 남고 그 일의 작업일지 칸에 나온다",
        posted.len() == 1 && kind_of(&c, posted[0]) == "log",
        format!("{:?}", posted),
    );
    let tagged = said(&c, "note", "태그만 단 qxnew", json!({"tags": ["작업일지"]}));
    ck.check("N2 태그 작업일지를 단 노트는 log 로 들어간다(옛 봇 프롬프트)", kind_of(&c, tagged) == "log");
    let note = said(&c, "note", "사람 노트 qxnew", json!({"tags": ["메모"]}));
    let logs = [posted[0], tagged];

    let shown = list(&c, "note", None);
    ck.check_d("N3 노트 목록에 log 가 없다", shown.contains(&note) && !logs.iter().any(|l| shown.contains(l)), format!("{:?}", shown));
    let hit = list(&c, "note", Some("qxnew"));
    ck.check_d("N4 노트 낱말 찾기에 log 가 없다", hit == vec![note], format!("{:?}", hit));
    let mut l = list(&c, "log", None);
    l.sort();
    ck.check_d("N5 log 목록에는 둘 다", l == logs.to_vec(), format!("{:?}", l));
    let s = search(&c, "qxnew");
    ck.check_d(
        "N6 화면 찾기(item_search)에 log 가 없다",
        s.contains(&note) && s.contains(&t) && !logs.iter().any(|l| s.contains(l)),
        format!("{:?}", s),
    );
    let f = find(&c, "qxnew");
    ck.check_d("N7 찾기(/find)에 log 가 없다", f.contains(&note) && !logs.iter().any(|l| f.contains(l)), format!("{:?}", f));
    ck.check_d(
        "N8 그 일의 연결(백링크)에 log 가 없다",
        !backlinks(&c, t).iter().any(|i| logs.contains(i)),
        format!("{:?}", backlinks(&c, t)),
    );
    let day = c.call("select core.day_view((now() at time zone core.tz())::date)");
    let (notes, dlogs) = (ids(&day["notes"]), ids(&day["logs"]));
    ck.check_d(
        "N9 날짜 보기의 노트에는 없고 logs 에 있다",
        notes.contains(&note) && !logs.iter().any(|l| notes.contains(l)) && logs.iter().all(|l| dlogs.contains(l)),
        &day["logs"],
    );
    let rel = add_link(&c, tagged, t, "related");
    ck.check_d("N10a 작업일지에서 일로 관련 연결을 걸 수 있다(연결 종류가 log 를 받는다)", rel.is_ok(), format!("{rel:?}"));
    ck.check_d(
        "N10b 그 연결도 일의 연결 칸이 아니라 작업일지 칸에 나온다",
        journal(&c, t).contains(&tagged) && !backlinks(&c, t).contains(&tagged),
        format!("{:?}", journal(&c, t)),
    );
    // 화면의 작업일지 페이지는 노트처럼 고치고 지운다(iset, drop, restore). DB 가 log 를 받아야 한다
    let ver = |i: i64| c.scalar(&format!("select version from core.items where id = {i}")).parse::<i64>().unwrap();
    let fixed =
        c.update(tagged, ver(tagged), &json!({"title": "고친 작업일지 qxnew", "body": "본문 고침", "tags": ["작업일지", "검토"]}), O);
    let dropped = c.update(tagged, ver(tagged), &json!({"status": "cancelled"}), O);
    let back = c.update(tagged, ver(tagged), &json!({"status": "active"}), O);
    ck.check_d(
        "N11 작업일지의 제목, 태그를 고치고 지웠다 되살린다(종류는 log 그대로)",
        fixed.is_ok()
            && dropped.is_ok()
            && back.is_ok()
            && kind_of(&c, tagged) == "log"
            && c.rows(&format!("select title, status, tags from core.state_at('infinity') where id = {tagged}"))
                == json!([{"title": "고친 작업일지 qxnew", "status": "active", "tags": ["작업일지", "검토"]}]),
        format!("{fixed:?} {dropped:?} {back:?}"),
    );
    let decided = said(&c, "note", "결정 qxrule", json!({"tags": ["결정기록"]}));
    let looped = said(&c, "note", "원인 qxrule", json!({"tags": ["개선루프", "원인"]}));
    let kept = said(&c, "note", "지식 qxrule", json!({"tags": ["지식"]}));
    ck.check(
        "N2b 결정기록, 개선루프 태그 노트도 log 로 들어가고 지식 노트는 노트 그대로",
        kind_of(&c, decided) == "log" && kind_of(&c, looped) == "log" && kind_of(&c, kept) == "note",
    );
    let kinds = c.scalar("select array_to_string(core.kinds(), ',')");
    ck.check_d("N10 종류 목록에 log", kinds.split(',').any(|k| k == "log"), &kinds);
}
