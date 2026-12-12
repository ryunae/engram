//! 원문 지우기(core.purge_document)와 덧붙이기만 표. 시험 DB(`rt_purge_*`)만 쓴다.
//!
//! `held` 는 관리자 psql 하나에 트랜잭션을 열어 둔다. 그동안 다른 스레드가 앱 사용자로 부르고, 잠금을 기다리는 연결 수를 본다.
//! `embed_documents` 는 늘 같은 벡터를 내는 인코더라 그 함수가 보내는 SQL 을 그대로 보낸다(`common::embed_docs`).
//! P8: API(`engram`)를 가짜 모델 서버에 붙이고, 그 서버가 순서를 매기는 요청을 받으면 원문을 지운다.
//! P10: 충돌 뒤 `core.item(` 만 빈 답을 내게 한다. 관리자 트랜잭션이 `core.documents` 를 잠가
//! API 의 `select core.item(` 이 그 잠금을 기다리게 하고(그 문장이 기다리는 것을 확인한다), 그 사이 같은 트랜잭션에서 항목을 지운 뒤 커밋한다.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use common::*;
use engram_core::pg::{Pg, PgFail, lit_str};
use engram_testkit::db::{TestDb, admin, base, block};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::{Checks, Tmp, Value, http, json};

const DIRECT: &str = "begin; select set_config('engram.purge', txid_current()::text, true); {} commit;";

fn direct(sql: &str) -> String {
    DIRECT.replace("{}", sql)
}

fn purge_doc(c: &Core, doc: i64, apply: bool) -> R {
    c.try_call(&format!("select core.purge_document({}, {}, 'user', {doc}, {}, {apply})", lit_str(&c.host), c.epoch, lit_str("잘못 넣음")))
}

/// 관리자 psql 에 연 트랜잭션. 값이 사라질 때 커밋한다.
struct Held {
    p: Child,
    inp: Option<ChildStdin>,
    out: BufReader<ChildStdout>,
}

impl Held {
    fn open(db: &str, sql: &str) -> Held {
        let mut p = Command::new(base().pg_bin().join("psql"))
            .args(["-X", "-At", "-q", "-v", "ON_ERROR_STOP=1", "-d", db])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (inp, out) = (p.stdin.take(), BufReader::new(p.stdout.take().unwrap()));
        let mut h = Held { p, inp, out };
        h.send(&format!("begin;\n{sql}"));
        h
    }

    /// 문장을 보내고 한 줄을 읽는다. 문장이 끝나 잠금을 쥔 뒤에야 한 줄이 온다.
    fn send(&mut self, sql: &str) -> String {
        let inp = self.inp.as_mut().unwrap();
        writeln!(inp, "{sql}").unwrap();
        inp.flush().unwrap();
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        line
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(mut inp) = self.inp.take()
            && self.p.try_wait().ok().flatten().is_none()
        {
            let _ = inp.write_all(b"commit;\n");
        }
        let end = Instant::now() + Duration::from_secs(30);
        while self.p.try_wait().ok().flatten().is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.p.kill();
        let _ = self.p.wait();
    }
}

/// `bg` 의 결과 사전: `{"ok": 값}`, `{"reject": 이유}`, `{"error": …}`.
fn outcome(r: R) -> Value {
    match r {
        Ok(v) => json!({"ok": v}),
        Err(PgFail::Reject(code)) => json!({"reject": code}),
        Err(e) => json!({"error": format!("{e:?}")}),
    }
}

/// 이 DB 에서 잠금을 기다리는 연결이 `n` 개가 될 때까지 30초 본다. `like` 가 있으면 그 문장만 센다.
fn wait_locks_q(db: &str, n: usize, like: Option<&str>) -> bool {
    let only = like.map_or(String::new(), |l| format!(" and query like {}", lit_str(l)));
    let sql = format!("select count(*) from pg_stat_activity where datname = current_database() and wait_event_type = 'Lock'{only}");
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end {
        if admin(db, &sql).unwrap() == n.to_string() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn wait_locks(db: &str, n: usize) -> bool {
    wait_locks_q(db, n, None)
}

fn applied(out: &Value) -> bool {
    out["ok"]["applied"] == true
}

#[test]
fn purge() {
    let mut ck = Checks::new("purge");
    let db = TestDb::migrated("purge");
    let c = Core::new(&db);
    let (host, epoch) = (c.host.clone(), c.epoch);
    let name = db.name.clone();
    let rows = || purge_rows(&c);
    let n = |sql: &str| c.scalar(sql);
    let cap = |items: Value, key: &str, o: Opt| c.capture(&items, key, o).unwrap();
    let note = |title: &str| json!([{"kind": "note", "title": title}]);

    let x = id(&cap(json!([task("남을 일", json!({}))]), "p1-x", O)["items"][0]);
    let d = cap(
        json!([{"kind": "note", "title": "잘못 넣은 메모", "body": format!("[[#{x}]] 참고")}]),
        "p1-d",
        Opt { text: Some("잘못 넣은 말"), ..O },
    );
    let (doc, note_id) = (d["document_id"].as_i64().unwrap(), id(&d["items"][0]));
    c.run(&format!("select core.add_alias({}, {epoch}, 'mybot', {note_id}, {});", lit_str(&host), lit_str("지울 별칭"))).unwrap();
    c.run(&format!("select core.add_link({}, {epoch}, 'mybot', {x}, {note_id}, 'related', '{{}}', null);", lit_str(&host))).unwrap();
    embed_docs(&c, &[doc]);

    let before = rows();
    let pv = purge_doc(&c, doc, false).unwrap();
    ck.check_d(
        "P1 미리 보기: 지울 항목과 행 수만 돌려주고 아무것도 바꾸지 않는다",
        pv["items"] == json!([note_id])
            && pv["counts"]["items"] == 1
            && pv["applied"] == false
            && pv["counts"]
                == json!({"items": 1, "item_events": 1, "links": 2, "link_events": 2, "aliases": 1, "alias_events": 1, "embeddings": 1})
            && pv["entangled"] == json!([])
            && pv.get("purge_id").is_none()
            && rows() == before,
        &pv,
    );

    let opened = n("select purge_open from kb.meta");
    let got = purge_doc(&c, doc, true).unwrap();
    let after = rows();
    let left = n(&format!(
        "select (select count(*) from core.documents where id = {doc}) + (select count(*) from core.items where id = {note_id}) \
         + (select count(*) from core.item_events where item_id = {note_id}) \
         + (select count(*) from core.links where {note_id} in (from_id, to_id)) \
         + (select count(*) from core.link_events where {note_id} in (from_id, to_id)) \
         + (select count(*) from core.aliases where item_id = {note_id}) \
         + (select count(*) from core.alias_events where item_id = {note_id}) \
         + (select count(*) from search.embeddings where document_id = {doc})"
    ));
    let rec = c.rows("select id, document_id, item_ids, counts, actor, reason from core.purges");
    let cols: Vec<String> = c
        .rows("select column_name from information_schema.columns where table_schema = 'core' and table_name = 'purges'")
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["column_name"].as_str().unwrap().to_owned())
        .collect();
    ck.check_d(
        "P2 지우기: 원문·노트·변경 기록·링크·별칭·임베딩이 0, 딴 원문의 항목은 그대로, 지운 사실은 내용 없이 한 줄",
        opened == "t"
            && got["applied"] == true
            && left == "0"
            && diff(&before, &after) == with(&json!({"documents": 1}), pv["counts"].clone())
            && n(&format!("select count(*) from core.items where id = {x}")) == "1"
            && rec == json!([{"id": got["purge_id"], "document_id": doc, "item_ids": [note_id], "counts": pv["counts"], "actor": "user", "reason": "잘못 넣음"}])
            && !cols.is_empty()
            && !cols.iter().any(|c| c == "text" || c == "title"),
        json!({"got": got, "left": left, "rec": rec, "cols": cols}),
    );

    let g = cap(note("두 번 지울 메모"), "p2b-g", O);
    let (gdoc, gnote) = (g["document_id"].as_i64().unwrap(), id(&g["items"][0]));
    let (paused, queued, first, second) = std::thread::scope(|s| {
        let h = Held::open(&name, &format!("select count(*) from (select 1 from core.items where id = {gnote} for update) s;"));
        let th1 = s.spawn(|| outcome(purge_doc(&c, gdoc, true)));
        let paused = wait_locks(&name, 1);
        let th2 = s.spawn(|| outcome(purge_doc(&c, gdoc, true)));
        let queued = wait_locks(&name, 2);
        drop(h);
        (paused, queued, th1.join().unwrap(), th2.join().unwrap())
    });
    let n_g = n(&format!("select count(*) from core.purges where document_id = {gdoc}"));
    ck.check_d(
        "P2b 같은 원문을 지우는 두 요청이 줄을 서면 뒤의 것은 not_found, 지운 기록은 한 줄",
        paused && queued && applied(&first) && second["reject"] == "not_found" && n_g == "1",
        format!("{paused} {queued} {first} {second} {n_g}"),
    );

    let hdoc = cap(note("되돌아갈 메모"), "p2c-h", O)["document_id"].as_i64().unwrap();
    let same_tx = reject(c.run(&format!(
        "begin; select core.purge_document({}, {epoch}, 'user', {hdoc}, {}, true); delete from core.item_events where item_id = {x}; commit;",
        lit_str(&host),
        lit_str("잘못 넣음")
    )));
    ck.check_d(
        "P2c 지운 뒤 같은 트랜잭션의 직접 DELETE 는 history_append_only 이고 지우기도 함께 되돌아간다",
        same_tx.as_deref() == Some("history_append_only")
            && n(&format!("select count(*) from core.documents where id = {hdoc}")) == "1"
            && n(&format!("select count(*) from core.item_events where item_id = {x}")) == "1",
        format!("{same_tx:?}"),
    );

    let bdoc = cap(note("봇이 남긴 메모"), "p2d-b", Opt { said_by: "bot", actor: "mybot", ..O })["document_id"].as_i64().unwrap();
    let udoc = cap(note("사람이 남긴 메모"), "p2d-u", Opt { said_by: "user", actor: "otherbot", ..O })["document_id"].as_i64().unwrap();
    purge_doc(&c, bdoc, true).unwrap();
    purge_doc(&c, udoc, true).unwrap();
    let named = c.rows(&format!(
        "select document_id, actor, to_jsonb(p)->>'document_actor' as document_actor, to_jsonb(p)->>'document_said_by' as document_said_by \
         from core.purges p where document_id in ({bdoc}, {udoc}) order by document_id"
    ));
    ck.check_d(
        "P2d 지운 기록에 원래 원문의 이름표와 말한 쪽이 남는다",
        named
            == json!([{"document_id": bdoc, "actor": "user", "document_actor": "mybot", "document_said_by": "bot"},
                      {"document_id": udoc, "actor": "user", "document_actor": "otherbot", "document_said_by": "user"}]),
        &named,
    );

    let [s1, s2] = [1, 2].map(|k| cap(note(&format!("연결을 나눈 메모 {k}")), &format!("p2e-{k}"), O));
    c.run(&format!(
        "select core.add_link({}, {epoch}, 'mybot', {}, {}, 'related', '{{}}', null);",
        lit_str(&host),
        s1["items"][0]["id"],
        s2["items"][0]["id"]
    ))
    .unwrap();
    let before = rows();
    let (queued, out) = std::thread::scope(|s| {
        let h = Held::open(
            &name,
            &format!(
                "select core.purge_document({}, {epoch}, 'user', {}, {}, true);",
                lit_str(&host),
                s1["document_id"],
                lit_str("잘못 넣음")
            ),
        );
        let th = s.spawn(|| outcome(purge_doc(&c, s2["document_id"].as_i64().unwrap(), true)));
        let queued = wait_locks(&name, 1);
        drop(h);
        (queued, th.join().unwrap())
    });
    let recs = c.rows(&format!("select counts from core.purges where document_id in ({}, {})", s1["document_id"], s2["document_id"]));
    let recs = recs.as_array().unwrap();
    let mut summed = json!({});
    if let Some(r0) = recs.first() {
        for k in r0["counts"].as_object().unwrap().keys() {
            summed[k] = json!(recs.iter().map(|r| r["counts"][k].as_i64().unwrap()).sum::<i64>());
        }
    }
    ck.check_d(
        "P2e 한 연결을 나눈 두 원문을 함께 지우면 뒤의 것은 앞의 것이 끝난 뒤에 세어, 지운 기록의 행 수를 더하면 실제로 지운 행 수다",
        queued && applied(&out) && recs.len() == 2 && diff(&before, &rows()) == with(&json!({"documents": 2}), summed),
        format!("{queued} {out} {recs:?}"),
    );

    let f = cap(note("닫힌 뒤 메모"), "p3-f", O);
    let (fdoc, fnote) = (f["document_id"].as_i64().unwrap(), id(&f["items"][0]));
    let closed = n(&format!("select kb.set_purge_open({}, {epoch}, false)", lit_str(&host)));
    let before = rows();
    let refused = reject(purge_doc(&c, fdoc, true));
    let pv3 = purge_doc(&c, fdoc, false).unwrap();
    ck.check_d(
        "P3 닫힘: 지우기는 purge_closed, 미리 보기는 그대로 된다",
        closed == "f"
            && refused.as_deref() == Some("purge_closed")
            && pv3["items"] == json!([fnote])
            && pv3["applied"] == false
            && rows() == before,
        format!("{closed} {refused:?} {pv3}"),
    );

    let wrong = Core { db: &db, host: "MacBook-Test".to_owned(), epoch };
    let h1 = reject(purge_doc(&wrong, fdoc, true));
    let h2 = reject(c.db.scalar(&format!("select kb.set_purge_open('MacBook-Test', {epoch}, true)")));
    ck.check_d(
        "P3b 다른 기기 이름으로는 지우기도 스위치 열기도 host_mismatch",
        h1.as_deref() == Some("host_mismatch") && h2 == h1 && n("select purge_open from kb.meta") == "f" && rows() == before,
        format!("{h1:?} {h2:?}"),
    );

    let flag_on = reject(c.run(&direct(&format!("delete from core.documents where id = {fdoc};"))));
    let reopened = n(&format!("select kb.set_purge_open({}, {epoch}, true)", lit_str(&host)));
    let no_flag = reject(c.run(&format!("delete from core.documents where id = {fdoc};")));
    let session = reject(c.run(&format!("set engram.purge = 'on'; delete from core.item_events where item_id = {fnote};")));
    ck.check_d(
        "P4 직접 DELETE: 닫혔으면 표식이 있어도, 열렸어도 표식이 없거나 세션에 켜 둔 'on' 이면 history_append_only",
        flag_on.as_deref() == Some("history_append_only")
            && no_flag == flag_on
            && session == flag_on
            && reopened == "t"
            && rows() == before,
        format!("{flag_on:?} {no_flag:?} {session:?}"),
    );

    c.seed_projects(&["얽힌 프로젝트"]);
    let pdoc: i64 =
        n(&format!("select document_id from core.items where kind = 'project' and title = {}", lit_str("얽힌 프로젝트"))).parse().unwrap();
    let t = id(&cap(json!([task("프로젝트 할 일", json!({"project": "얽힌 프로젝트"}))]), "p5-b", O)["items"][0]);
    let before = rows();
    let r5 = reject(purge_doc(&c, pdoc, true));
    let pv5 = purge_doc(&c, pdoc, false).unwrap();
    ck.check_d(
        "P5 프로젝트로 얽힘: purge_entangled, 미리 보기 entangled 는 그 할 일(project_of), 아무것도 안 지워짐",
        r5.as_deref() == Some("purge_entangled") && pv5["entangled"] == json!([{"item_id": t, "why": "project_of"}]) && rows() == before,
        format!("{r5:?} {pv5}"),
    );

    let project_sql = |name: &str, parent: Option<i64>, key: &str| {
        format!(
            "select core.create_project({}, {epoch}, 'admin', {}, 'project', null, null, null, null, null, {}, null, null, null, null, {}, null);",
            lit_str(&host),
            lit_str(name),
            parent.map_or("null".to_owned(), |p| p.to_string()),
            lit_str(key)
        )
    };
    let project = |name: &str, parent: Option<i64>, key: &str| c.try_call(&project_sql(name, parent, key));
    let doc_of = |v: &Value| v["document_id"].as_i64().unwrap();
    let pa = project("부모 프로젝트", None, "p5b-a").unwrap();
    let child = project("하위 프로젝트", pa["project"]["id"].as_i64(), "p5b-b").unwrap()["project"]["id"].clone();
    let before = rows();
    let pv5b = purge_doc(&c, doc_of(&pa), false).unwrap();
    let r5b = reject(purge_doc(&c, doc_of(&pa), true));
    ck.check_d(
        "P5b 하위 프로젝트로 얽힘: 미리 보기 entangled 는 그 하위 프로젝트(parent_of), 지우기는 purge_entangled, 아무것도 안 지워짐",
        pv5b["entangled"] == json!([{"item_id": child, "why": "parent_of"}])
            && r5b.as_deref() == Some("purge_entangled")
            && rows() == before,
        format!("{r5b:?} {pv5b}"),
    );

    let pc = project("부모 프로젝트 2", None, "p5c-a").unwrap();
    let pv_before = purge_doc(&c, doc_of(&pc), false).unwrap();
    let (paused, out) = std::thread::scope(|s| {
        let h = Held::open(&name, &project_sql("하위 프로젝트 2", pc["project"]["id"].as_i64(), "p5c-b"));
        let th = s.spawn(|| outcome(purge_doc(&c, doc_of(&pc), true)));
        let paused = wait_locks(&name, 1);
        drop(h);
        (paused, th.join().unwrap())
    });
    let child2: i64 =
        n(&format!("select id from core.items where kind = 'project' and title = {}", lit_str("하위 프로젝트 2"))).parse().unwrap();
    let pv_after = purge_doc(&c, doc_of(&pc), false).unwrap();
    ck.check_d(
        "P5c 지우기가 잠그기 전에 커밋된 하위 프로젝트는 얽힘(parent_of)이고, 지우기는 purge_entangled, 아무것도 안 지워짐",
        paused
            && out["reject"] == "purge_entangled"
            && pv_after["items"] == pv_before["items"]
            && pv_after["counts"] == with(&pv_before["counts"], json!({"links": 1, "link_events": 1}))
            && pv_after["entangled"] == json!([{"item_id": child2, "why": "parent_of"}]),
        format!("{paused} {out} {pv_after}"),
    );

    let pd = project("부모 프로젝트 3", None, "p5d-a").unwrap();
    let ddoc = doc_of(&pd);
    embed_docs(&c, &[ddoc]);
    let before = rows();
    let (paused, queued, out1, out2) = std::thread::scope(|s| {
        let h =
            Held::open(&name, &format!("select count(*) from (select 1 from search.embeddings where document_id = {ddoc} for update) s;"));
        let th1 = s.spawn(|| outcome(purge_doc(&c, ddoc, true)));
        let paused = wait_locks(&name, 1);
        let th2 = s.spawn(|| outcome(project("하위 프로젝트 3", pd["project"]["id"].as_i64(), "p5d-b")));
        let queued = wait_locks(&name, 2);
        drop(h);
        (paused, queued, th1.join().unwrap(), th2.join().unwrap())
    });
    let counts = out1["ok"]["counts"].clone();
    let rec = c.rows(&format!("select counts from core.purges where document_id = {ddoc}"));
    ck.check_d(
        "P5d 지우기가 잠근 뒤에 만드는 하위 프로젝트는 기다렸다가 실패하고, 지운 기록의 행 수는 실제로 지운 행 수와 같다",
        paused
            && queued
            && applied(&out1)
            && out2 == json!({"reject": "not_found"})
            && diff(&before, &rows()) == with(&json!({"documents": 1}), counts.clone())
            && rec == json!([{"counts": counts}]),
        format!("{paused} {queued} {out1} {out2}"),
    );

    let t6 = cap(json!([task("끝낼 일", json!({}))]), "p6-a", O)["items"][0]["id"].as_i64().unwrap();
    c.update(t6, 1, &json!({"status": "done"}), Opt { key: Some("p6-c"), text: Some("끝냈어"), ..O }).unwrap();
    let cdoc: i64 = n(&format!("select document_id from core.item_events where item_id = {t6} and version = 2")).parse().unwrap();
    let before = rows();
    let pv6 = purge_doc(&c, cdoc, false).unwrap();
    let r6 = reject(purge_doc(&c, cdoc, true));
    ck.check_d(
        "P6 다른 원문의 항목을 바꾼 원문: entangled 는 그 할 일(event_on_other_item), 지우기는 purge_entangled",
        pv6["items"] == json!([])
            && pv6["entangled"] == json!([{"item_id": t6, "why": "event_on_other_item"}])
            && r6.as_deref() == Some("purge_entangled")
            && rows() == before,
        format!("{r6:?} {pv6}"),
    );

    let n_purges = n("select count(*) from core.purges");
    let before = rows();
    let got7: Vec<Option<String>> = [
        "delete from core.purges;",
        "update core.purges set reason = 'x';",
        "truncate core.purges;",
        "update core.item_events set actor = 'x';",
        "truncate core.item_events;",
    ]
    .iter()
    .map(|s| reject(c.run(&direct(s))))
    .collect();
    ck.check_d(
        "P7 열린 스위치와 표식에도 지운 기록의 지우기·고치기·비우기, 변경 기록의 고치기·비우기는 history_append_only",
        n("select purge_open from kb.meta") == "t"
            && got7.iter().all(|r| r.as_deref() == Some("history_append_only"))
            && n_purges != "0"
            && n("select count(*) from core.purges") == n_purges
            && rows() == before,
        format!("{got7:?}"),
    );

    c.run(
        "create schema probe; create table probe.history (id int); create table core.probe_history (id int); \
         insert into probe.history values (1); insert into core.probe_history values (1); \
         create trigger history_append_only before update or delete on probe.history \
         for each row execute function core.reject('history_append_only'); \
         create trigger history_append_only before update or delete on core.probe_history \
         for each row execute function core.reject('history_append_only');",
    )
    .unwrap();
    let in_core = reject(c.run(&direct("delete from core.probe_history;")));
    let outside = reject(c.run(&direct("delete from probe.history;")));
    let kept = n("select (select count(*) from probe.history) || '/' || (select count(*) from core.probe_history)");
    ck.check_d(
        "P7b 모듈 스키마의 덧붙이기만 표는 열린 스위치와 표식에도 history_append_only(같은 표가 core 에 있으면 지워짐)",
        in_core.is_none() && outside.as_deref() == Some("history_append_only") && kept == "1/0",
        format!("{in_core:?} {outside:?} {kept}"),
    );

    let stay = cap(
        json!([{"kind": "note", "title": "남을 검색 메모", "body": "qxrace 남을 말"}]),
        "p8-a",
        Opt { text: Some("qxrace 남을 말"), said_by: "bot", actor: "otherbot", ..O },
    );
    let gone = cap(
        json!([{"kind": "note", "title": "지울 검색 메모", "body": "qxrace 지울 말"}]),
        "p8-b",
        Opt { text: Some("qxrace 지울 말"), ..O },
    );
    // 순서를 매기는 요청을 받으면 그 사이에 원문을 지운다. 문서 임베딩은 거절해 벡터로 찾는 원문이 늘지 않게 한다
    let purge_sql =
        format!("select core.purge_document({}, {epoch}, 'user', {}, {}, true)", lit_str(&host), gone["document_id"], lit_str("잘못 넣음"));
    let (dbn, sqln) = (name.clone(), purge_sql.clone());
    let models = Fake::start(move |r| {
        let body = r.json();
        match r.path.as_str() {
            "/health" => Some(Reply::json(200, &ready())),
            "/embed" if body["kind"] == "query" => Some(Reply::json(200, &json!({"vectors": [unit(0)]}))),
            "/embed" => Some(Reply::json(500, &json!({"error": "시험"}))),
            "/rerank" => {
                let _ = block(Pg::new(base().db(), Some(&dbn)).unwrap().scalar(&sqln));
                let n = body["texts"].as_array().map_or(0, Vec::len);
                Some(Reply::json(200, &json!({"scores": vec![1.0; n]})))
            }
            _ => Some(Reply::json(404, &json!({}))),
        }
    });
    let tmp = Tmp::new("purge-api");
    let api = start_api(
        &conf(&tmp, "api.toml", Some(&models.url()), &[]),
        Some(&name),
        &[("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")],
        &tmp.join("api.log"),
    );
    let (status, found) = api.get("/find?q=qxrace");
    let seen: Vec<Value> = found["rows"]
        .as_array()
        .map_or_else(Vec::new, |a| a.iter().map(|r| json!([r["document_id"], r["item_id"], r["said_by"], r["actor"]])).collect());
    ck.check_d(
        "P8 순서를 매기는 사이 지워진 원문의 줄은 빠지고, 남은 원문의 줄은 그 원문의 말한 쪽과 이름표를 단다",
        status == 200 && seen == [json!([stay["document_id"], stay["items"][0]["id"], "bot", "otherbot"])],
        &found,
    );

    let area = create_project(&c, "지우는 중 이을 영역", &json!({"subkind": "area"})).unwrap()["project"].clone();
    let area_doc: i64 = n(&format!("select document_id from core.items where id = {}", area["id"])).parse().unwrap();
    let racer = cap(json!([task("지우는 중 이을 일", json!({}))]), "p9", O)["items"][0].clone();
    let (waited, out) = std::thread::scope(|s| {
        let h = Held::open(
            &name,
            &format!("select core.purge_document({}, {epoch}, 'user', {area_doc}, {}, true);", lit_str(&host), lit_str("지움")),
        );
        let th = s.spawn(|| outcome(add_link(&c, id(&racer), id(&area), "area").map(|n| json!(n))));
        let waited = wait_locks(&name, 1);
        drop(h);
        (waited, th.join().unwrap())
    });
    ck.check_d(
        "P9 지우는 중인 영역에 잇던 요청은 기다렸다가 없는 항목이라고 답을 받는다",
        waited
            && out == json!({"reject": "not_found"})
            && n(&format!("select count(*) from core.links where from_id = {}", racer["id"])) == "0",
        &out,
    );

    let stale = cap(json!([task("충돌 뒤 지워질 일", json!({}))]), "p10", O)["items"][0].clone();
    let change = json!({"actor": "mybot", "id": stale["id"], "expected_version": stale["version"].as_i64().unwrap() + 1, "changes": {"title": "늦은 고침"}});
    let (asked, (code, body)) = std::thread::scope(|s| {
        let mut h = Held::open(&name, "lock table core.documents in access exclusive mode; select 'locked';");
        let th = s.spawn(|| http::call(api.port, "PUT", "/item", Some(&change)));
        let asked = wait_locks_q(&name, 1, Some("select core.item(%"));
        h.send(&format!("select core.purge_item({}, {epoch}, 'user', {}, false, null, '시험', true);", lit_str(&host), stale["id"]));
        drop(h);
        (asked, th.join().unwrap())
    });
    ck.check_d(
        "P10 충돌을 답하는 사이 항목이 지워지면 없는 항목이라고 답한다",
        asked && code == 404 && body["error"] == "not_found",
        format!("{asked} {code} {body}"),
    );
}
