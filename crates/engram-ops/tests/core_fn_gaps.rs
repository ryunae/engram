//! DB 함수 가운데 API 시험으로만 지나가서 DB 쪽 규칙이 직접 확인되지 않던 것. 시험 DB `rt_fn_gaps_*` 만 쓴다.
//!
//! W: 쓰기 문지기. `(p_self_host, p_epoch, …)` 로 시작하는 함수를 DB 에서 전부 찾아, 다른 epoch·다른 호스트·읽기 전용에서 모두 거절하는지.
//!    `core.prefs`, `core.board_spots` 처럼 표에 문지기 트리거가 없는 곳은 함수 첫 줄의 `core.gate` 가 유일한 막이다.
//! Q: 빈 검색어. API 가 먼저 걸러서 DB 의 `empty_query` 는 어느 시험도 지나지 않았다.
//! F: 화면 값(`core.pref_set`, `core.pref_list`). API 는 이름 둘만 받지만 DB 규칙은 따로다.
//! M: `core.move_under` 가 고리로 거절될 때, 먼저 푼 옛 묶음이 되돌아오는지.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json};

/// 문지기 인자로 시작하는 함수와, 나머지 인자를 null 로 채운 호출문(`{h}`, `{e}` 자리에 호스트와 epoch).
fn gated(c: &Core) -> Vec<(String, String)> {
    let rows = c.rows(
        "select p.oid::regprocedure::text as sig, \
                format('select %s({h}, {e}%s)', p.oid::regproc, \
                       (select coalesce(string_agg(format(', null::%s', format_type(t.t, null)), '' order by t.ord), '') \
                          from unnest(p.proargtypes::oid[]) with ordinality t(t, ord) where t.ord > 2)) as call, \
                p.proisstrict as strict \
           from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
          where n.nspname in ('core', 'notes', 'search', 'kb', 'ops', 'share') and p.proargnames[1:2] = array['p_self_host', 'p_epoch'] \
          order by 1",
    );
    rows.as_array()
        .unwrap()
        .iter()
        .map(|r| {
            assert!(r["strict"] == false, "strict 함수는 null 인자로 문지기를 못 본다: {}", r["sig"]);
            (r["sig"].as_str().unwrap().to_owned(), r["call"].as_str().unwrap().to_owned())
        })
        .collect()
}

/// 문지기가 지킬 표의 행 수.
fn sizes(c: &Core) -> Value {
    c.rows(
        "select (select count(*) from core.documents) as docs, (select count(*) from core.items) as items, \
                (select count(*) from core.item_events) as events, (select count(*) from core.links) as links, \
                (select count(*) from core.prefs) as prefs, (select count(*) from core.board_spots) as spots",
    )[0]
    .clone()
}

/// 기대한 거절이 아닌 함수들.
fn leaks(c: &Core, fns: &[(String, String)], host: &str, epoch: i64, want: &str) -> Vec<String> {
    fns.iter()
        .filter_map(|(sig, call)| {
            let sql = call.replace("{h}", &lit_str(host)).replace("{e}", &epoch.to_string());
            let got = reject(c.run(&sql));
            (got.as_deref() != Some(want)).then(|| format!("{sig}: {got:?}"))
        })
        .collect()
}

#[test]
fn write_gate_covers_every_write_function() {
    let mut ck = Checks::new("core_fn_gaps gate");
    let db = TestDb::migrated("fn_gaps_gate");
    let c = Core::new(&db);
    let fns = gated(&c);
    let has = |name: &str| fns.iter().any(|(sig, _)| sig.starts_with(&format!("{name}(")));
    ck.check_d(
        "W1 문지기 인자로 시작하는 함수를 DB 에서 찾는다(화면 값·판 자리·태그·작업판 포함)",
        fns.len() >= 25
            && ["core.pref_set", "core.set_board_spots", "core.patch_board_spots", "core.move_under", "core.tag_apply", "core.work_add"]
                .iter()
                .all(|n| has(n)),
        format!("{}개", fns.len()),
    );
    let before = sizes(&c);

    let ep = leaks(&c, &fns, &c.host, c.epoch + 1, "epoch_mismatch");
    ck.check_d("W2 다른 epoch 로 부르면 전부 epoch_mismatch", ep.is_empty(), ep.join(" | "));
    let host = leaks(&c, &fns, "other-host", c.epoch, "host_mismatch");
    ck.check_d("W3 다른 호스트로 부르면 전부 host_mismatch", host.is_empty(), host.join(" | "));
    c.run("select kb.set_read_only(true);").unwrap();
    let ro = leaks(&c, &fns, &c.host, c.epoch, "read_only");
    c.run("select kb.set_read_only(false);").unwrap();
    ck.check_d("W4 읽기 전용이면 전부 read_only", ro.is_empty(), ro.join(" | "));
    ck.check_d("W5 거절된 호출은 아무것도 남기지 않는다", sizes(&c) == before, format!("{before} → {}", sizes(&c)));
}

#[test]
fn empty_query_is_rejected_in_db() {
    let mut ck = Checks::new("core_fn_gaps query");
    let db = TestDb::migrated("fn_gaps_query");
    let c = Core::new(&db);
    let find = |f: &str, q: &str| reject(c.run(&format!("select count(*) from search.{f}({q}, 5);")));
    let empty = Some("empty_query".to_owned());
    for f in ["find", "find_items"] {
        let got: Vec<_> = ["''", "'   '", "null"].iter().map(|q| find(f, q)).collect();
        ck.check_d(format!("Q1 search.{f}: 빈 글, 빈칸뿐, null 은 empty_query"), got.iter().all(|g| *g == empty), format!("{got:?}"));
    }
    let marks = find("find_items", r#"' ?"? '"#);
    ck.check_d("Q2 search.find_items: 물음표와 따옴표뿐이면 empty_query", marks == empty, format!("{marks:?}"));
    let word = find("find_items", "'qxnothinghere'");
    ck.check_d("Q3 글자가 있으면 결과가 없어도 통과한다", word.is_none(), format!("{word:?}"));
}

#[test]
fn prefs_in_db() {
    let mut ck = Checks::new("core_fn_gaps prefs");
    let db = TestDb::migrated("fn_gaps_prefs");
    let c = Core::new(&db);
    let set_at = |epoch: i64, name: &str, value: Value| {
        c.run(&format!(
            "select core.pref_set({}, {epoch}, 'user', {}, {}::jsonb);",
            lit_str(&c.host),
            lit_str(name),
            lit_str(&value.to_string())
        ))
    };
    let set = |name: &str, value: Value| set_at(c.epoch, name, value);
    let list = || c.call("select core.pref_list()");
    let stamp = |name: &str| c.scalar(&format!("select updated_at from core.prefs where name = {}", lit_str(name)));

    ck.check("F1 정한 적 없으면 빈 사전", list() == json!({}));
    set("nav", json!(["/tasks", "/"])).unwrap();
    set("day_cards", json!(["done"])).unwrap();
    ck.check_d("F2 이름마다 따로 담긴다", list() == json!({"nav": ["/tasks", "/"], "day_cards": ["done"]}), list());
    let first = stamp("nav");
    set("nav", json!(["/"])).unwrap();
    ck.check_d(
        "F3 같은 이름은 값을 바꾸고 행은 하나, 고친 때가 바뀌고 다른 이름은 그대로",
        list() == json!({"nav": ["/"], "day_cards": ["done"]})
            && c.scalar("select count(*) from core.prefs") == "2"
            && stamp("nav") != first,
        list(),
    );
    let nested = json!({"a": [1, {"b": null}], "글": "값"});
    set("x", nested.clone()).unwrap();
    ck.check_d("F4 JSON 값은 모양 그대로 돌아온다", list()["x"] == nested, list());
    let stale = reject(set_at(c.epoch + 1, "nav", json!(["/stale"])));
    ck.check_d(
        "F5 다른 epoch 의 쓰기는 거절되고 값이 그대로다",
        stale.as_deref() == Some("epoch_mismatch") && list()["nav"] == json!(["/"]),
        format!("{stale:?} {}", list()),
    );
    let null = set("nav", Value::Null);
    ck.check_d("F6 JSON null 은 값으로 담긴다(SQL null 이 아니다)", null.is_ok() && list()["nav"] == Value::Null, format!("{null:?}"));
    let sql_null = c.run(&format!("select core.pref_set({}, {}, 'user', 'nav', null);", lit_str(&c.host), c.epoch));
    ck.check_d(
        "F7 SQL null 값은 실패하고 앞의 값이 남는다",
        sql_null.is_err() && c.scalar("select count(*) from core.prefs where name = 'nav'") == "1",
        format!("{sql_null:?}"),
    );
}

#[test]
fn move_under_cycle_keeps_old_parent() {
    let mut ck = Checks::new("core_fn_gaps move");
    let db = TestDb::migrated("fn_gaps_move");
    let c = Core::new(&db);
    let mv = |child: i64, parent: i64| {
        c.db.scalar(&format!("select core.move_under({}, {}, 'user', {child}, {parent})", lit_str(&c.host), c.epoch))
    };
    let parents = |child: i64| c.rows(&format!("select id, to_id from core.links where from_id = {child} and kind = 'parent'"));
    let events = || c.scalar("select count(*) from core.link_events");
    let [top, mid, leaf] = ["맨 위", "가운데", "맨 아래"].map(|t| id(&p(&c, t, json!({}))));

    let first = mv(mid, top).unwrap();
    mv(leaf, mid).unwrap();
    let (held, n) = (parents(mid), events());
    let again = mv(mid, top).unwrap();
    ck.check_d(
        "M1 같은 곳에 또 묶으면 같은 연결을 돌려주고 기록이 늘지 않는다",
        again == first && parents(mid) == held && events() == n,
        format!("{first} {again} {}", events()),
    );
    let cycle = reject(mv(mid, leaf));
    ck.check_d(
        "M2 자기 아래 프로젝트 밑으로 옮기면 link_cycle 이고, 먼저 푼 옛 묶음과 기록이 그대로다",
        cycle.as_deref() == Some("link_cycle") && parents(mid) == held && events() == n,
        format!("{cycle:?} {} {}", parents(mid), events()),
    );
    let gone = reject(mv(mid, 99_999_999));
    ck.check_d(
        "M3 없는 프로젝트 밑으로 옮기면 거절되고 옛 묶음이 그대로다",
        gone.as_deref() == Some("invalid_link") && parents(mid) == held && events() == n,
        format!("{gone:?} {}", parents(mid)),
    );
}
