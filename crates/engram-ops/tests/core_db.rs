//! 시험 DB(`rt_core_db_*`)와 가짜 모델 서버만 쓴다.
//! 고정 데이터는 지난 3월 날짜다. 미래 시각은 거절되므로 오늘을 보는 확인만 지금 시각을 쓴다.
//!
//! 모델 쪽(E·B5~B7) 코드는 `engram-embed`(이 크레이트)와 API 실행 파일(`engram`) 안이다. 실행 파일을 가짜 모델 서버에 붙여 본다.
//! 파일 하나를 시험 여럿으로 나눴다(모델 시험은 서로 다른 DB 에서 함께 돈다).

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use common::*;
use engram_core::pg::{PgFail, lit_str};
use engram_testkit::db::{TestDb, base};
use engram_testkit::fake::{Fake, Reply, Req};
use engram_testkit::{Checks, Tmp, Value, json};

fn task(title: &str, day: &str) -> Value {
    json!({"kind": "task", "title": title, "day": day})
}

fn task_kw(title: &str, kw: Value) -> Value {
    with(&task(title, D0), kw)
}

fn one(c: &Core, items: Value, key: &str, o: Opt<'_>) -> Value {
    c.capture(&items, key, o).unwrap()["items"][0].clone()
}

fn upd(c: &Core, id: i64, v: i64, ch: Value, o: Opt<'_>) -> Value {
    c.update(id, v, &ch, o).unwrap()
}

fn note(title: &str) -> Value {
    json!({"kind": "note", "title": title})
}

fn texts_of(r: &Req) -> Vec<String> {
    r.json()["texts"].as_array().map_or_else(Vec::new, |a| a.iter().map(|t| t.as_str().unwrap_or("").to_owned()).collect())
}

fn vectors_of(texts: &[String], v: impl Fn(usize, &str) -> Value) -> Value {
    json!({"vectors": texts.iter().enumerate().map(|(i, t)| v(i, t)).collect::<Vec<_>>()})
}

fn log_of(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

/// 로그에 `needle` 이 나올 때까지 15초 기다린다.
fn wait_log(p: &Path, needle: &str) -> String {
    poll(150, Duration::from_millis(100), || log_of(p), |l| l.contains(needle))
}

fn host_env() -> String {
    base().primary_host().to_owned()
}

#[test]
fn core_db() {
    let mut ck = Checks::new("core_db");
    let db = TestDb::migrated("core_db");
    let c = Core::new(&db);
    c.seed_projects(&["A", "B", "engram", "엔그램"]);

    let t1 = id(&one(&c, json!([task("T1", D0)]), "s1", at(&kst(D0, "09:00"))));
    upd(&c, t1, 1, json!({"status": "done"}), at(&kst(D1, "10:00")));
    ck.check(
        "S1 다음 날 끝낸 할 일: 그날은 안 완료, 다음 날은 완료",
        sections(&c.day(D0), t1) == ["open"] && sections(&c.day(D1), t1) == ["done"],
    );

    let t2 = id(&one(&c, json!([task("T2", D0)]), "s2", at(&kst(D0, "09:00"))));
    upd(&c, t2, 1, json!({"status": "done"}), at(&kst(D0, "21:00")));
    ck.check(
        "S2 다음 날 '어제 끝냈어': 그날 완료, 다음 날 없음",
        sections(&c.day(D0), t2) == ["done"] && sections(&c.day(D1), t2).is_empty(),
    );

    let t3 = id(&one(&c, json!([task_kw("T3", json!({"project": "A"}))]), "s3", at(&kst(D0, "09:00"))));
    upd(&c, t3, 1, json!({"project": "B"}), at(&kst(D2, "09:00")));
    ck.check("S3 나중에 고친 프로젝트가 지난 날에도 보임", row(&c.day(D0), "open", t3)["project"] == "B");

    let n1 = one(&c, json!([note("N1")]), "s4", at(&kst(D0, "23:58")));
    let v0 = c.day(D0);
    ck.check(
        "S4 23:58 에 한 말은 그날 메모(날짜 기본값 = 일어난 날)",
        n1["day"] == D0 && sections(&v0, id(&n1)) == ["notes"] && sections(&c.day(D1), id(&n1)).is_empty(),
    );

    let t4 = id(&one(&c, json!([task("T4", D0)]), "s5", at(&kst(D0, "09:00"))));
    upd(&c, t4, 1, json!({"day": D2}), at(&kst(D1, "10:00")));
    upd(&c, t4, 2, json!({"status": "done"}), at(&kst(D0, "21:00")));
    ck.check(
        "S5 날짜를 옮긴 뒤 과거로 완료: 그날 완료, 뒤 날에는 없음",
        sections(&c.day(D0), t4) == ["done"] && sections(&c.day(D1), t4).is_empty() && sections(&c.day(D2), t4).is_empty(),
    );

    let t5 = id(&one(&c, json!([task("T5", D0)]), "s6a", at(&kst(D1, "10:00"))));
    let t5b = id(&one(&c, json!([task("T5b", D0)]), "s6b", at(&kst(D0, "09:00"))));
    let e1 = id(&one(&c, json!([{"kind": "event", "title": "E1", "day": D0}]), "s6c", at(&kst(D1, "10:00"))));
    let e1b = id(&one(&c, json!([{"kind": "event", "title": "E1b", "day": D0, "starts_at": "14:00"}]), "s6d", at(&kst(D0, "09:00"))));
    let (v0, v1) = (c.day(D0), c.day(D1));
    ck.check(
        "S6 지나서 만든 할 일은 만든 시각 전 날에 없고, 약속 날짜의 일정은 기록 시각이 다음 날이어도 그 날에 있다",
        sections(&v0, t5).is_empty()
            && sections(&v1, t5) == ["open"]
            && truthy(&row(&v1, "open", t5)["overdue"])
            && sections(&v0, t5b) == ["open"]
            && sections(&v0, e1) == ["events"]
            && sections(&v1, e1).is_empty()
            && sections(&v0, e1b) == ["events"]
            && row(&v0, "events", e1b)["starts_at"] == "14:00:00",
    );
    let e1c = id(&one(
        &c,
        json!([{"kind": "event", "title": "E1c", "day": D0, "starts_at": "15:00", "ends_at": "15:30"}]),
        "s6e",
        at(&kst(D0, "09:00")),
    ));
    let moved = upd(&c, e1c, 1, json!({"starts_at": "16:00", "ends_at": "16:30"}), at(&kst(D1, "09:00")));
    let shown = row(&c.day(D0), "events", e1c);
    ck.check(
        "S6b 그날 화면의 일정 시각과 버전은 항목과 같다",
        shown["starts_at"] == moved["item"]["starts_at"]
            && shown["starts_at"] == "16:00:00"
            && shown["ends_at"] == moved["item"]["ends_at"]
            && shown["ends_at"] == "16:30:00"
            && shown["version"] == moved["item"]["version"],
    );
    let own = id(&one(&c, json!([task("맡기", D0)]), "as1", at(&kst(D0, "09:00"))));
    let as_ = |hm: &str, actor: &'static str, v: i64, ch: Value| c.update(own, v, &ch, Opt { at: Some(&kst(D0, hm)), actor, ..O });
    let took = as_("10:00", "mybot", 1, json!({"assignee": "mybot"})).unwrap();
    let again = as_("11:00", "mybot", 2, json!({"assignee": "mybot"})).unwrap();
    let stolen = reject(as_("12:00", "codex", 2, json!({"assignee": "codex"})));
    let cleared = reject(as_("12:00", "codex", 2, json!({"assignee": ""})));
    let other_name = reject(as_("12:00", "mybot", 2, json!({"assignee": "codex"})));
    ck.check(
        "A1 빈 할 일은 자기 이름표로 맡고, 다시 맡으면 그대로이며 상태는 할 일이다",
        took["item"]["assignee"] == "mybot"
            && took["item"]["status"] == "todo"
            && took["item"]["version"] == 2
            && truthy(&again["noop"])
            && again["item"]["version"] == 2
            && stolen.as_deref() == Some("claimed")
            && cleared.as_deref() == Some("claimed")
            && other_name.as_deref() == Some("invalid_change"),
    );
    let let_go = as_("13:00", "mybot", 2, json!({"assignee": ""})).unwrap();
    ck.check("A2 맡은 사람만 내려놓는다", !truthy(&let_go["item"]["assignee"]) && let_go["item"]["version"] == 3);
    let later = id(&one(&c, json!([task("나중 맡기", D0)]), "as2", at(&kst(D0, "09:00"))));
    upd(&c, later, 1, json!({"assignee": "mybot"}), at(&kst(D1, "10:00")));
    let past = row(&c.day(D0), "open", later);
    let now = c.call(&format!("select core.item({later})"));
    ck.check("A3 지난 날 담당은 그날 끝 전이고 항목 담당은 지금 값이다", !truthy(&past["assignee"]) && now["assignee"] == "mybot");
    let ev = id(&one(&c, json!([{"kind": "event", "title": "일정 담당", "day": D0}]), "as3", at(&kst(D0, "09:00"))));
    ck.check(
        "A4 일정 담당은 invalid_change",
        reject(c.update(ev, 1, &json!({"assignee": "mybot"}), at(&kst(D0, "10:00")))).as_deref() == Some("invalid_change"),
    );

    let before = c.counts();
    let mut got = Vec::new();
    for table in ["core.item_events", "core.documents"] {
        for sql in [format!("update {table} set actor = 'x'"), format!("delete from {table}"), format!("truncate {table} cascade")] {
            got.push(reject(c.run(&(sql + ";"))));
        }
    }
    ck.check_d(
        "S7 기록과 원문은 고치기·지우기·비우기 모두 거절",
        got.iter().all(|g| g.as_deref() == Some("history_append_only")) && got.len() == 6 && c.counts() == before,
        format!("{got:?}"),
    );

    let t6 = id(&one(&c, json!([task("T6", D0)]), "s8", at(&kst(D0, "09:00"))));
    upd(&c, t6, 1, json!({"status": "blocked"}), at(&kst(D1, "09:00")));
    let r = upd(&c, t6, 2, json!({"status": "done"}), at(&kst(D0, "21:00")));
    let v1 = c.day(D1);
    ck.check_d(
        "S8 늦게 온 과거 완료: 지금 상태는 막힘이고 superseded 로 알림, 그날 완료, 다음 날 막힘으로 넘어감",
        r["item"]["status"] == "blocked"
            && r["superseded"] == json!(["status"])
            && r["item"]["version"] == 3
            && sections(&c.day(D0), t6) == ["done"]
            && truthy(&row(&v1, "open", t6)["blocked"]),
        &r["superseded"],
    );

    let t7 = id(&one(&c, json!([task("T7", D0)]), "occ", at(&kst(D1, "09:00"))));
    ck.check(
        "O1 만든 시각보다 이른 변경은 before_creation",
        reject(c.update(t7, 1, &json!({"status": "done"}), at(&kst(D0, "09:00")))).as_deref() == Some("before_creation"),
    );
    let utc_in = |minutes: i64| {
        c.scalar(&format!("select to_char((now() + interval '{minutes} minutes') at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')"))
    };
    let (in2, in10) = (utc_in(2), utc_in(10));
    let r = upd(&c, t7, 1, json!({"status": "blocked"}), at(&in2));
    let clamped = c.rows(&format!("select occurred_at <= received_at as ok from core.item_events where item_id = {t7} and version = 2"));
    ck.check("O2 2분 뒤 시각은 지금으로 당김", r["item"]["status"] == "blocked" && clamped == json!([{"ok": true}]));
    ck.check(
        "O3 10분 뒤 시각은 future_occurred_at",
        reject(c.update(t7, 2, &json!({"status": "todo"}), at(&in10))).as_deref() == Some("future_occurred_at"),
    );
    let bad: Vec<Option<String>> = ["2026-03-10T09:00:00", "2026-03-10", "2026-02-30T09:00:00+09:00", "어제"]
        .iter()
        .enumerate()
        .map(|(i, v)| reject(c.capture(&json!([task("X", D0)]), &format!("occ-{i}"), at(v))))
        .collect();
    ck.check_d(
        "O4 오프셋 없는 시각·날짜만·없는 날·글자는 invalid_occurred_at",
        bad.iter().all(|b| b.as_deref() == Some("invalid_occurred_at")),
        format!("{bad:?}"),
    );

    let t8 = id(&one(&c, json!([task("T8", D0)]), "rep", at(&kst(D0, "09:00"))));
    upd(&c, t8, 1, json!({"status": "done"}), at(&kst(D1, "09:00")));
    upd(&c, t8, 2, json!({"status": "done"}), at(&kst(D0, "21:00")));
    let done0: Vec<Value> = c.day(D0)["done"].as_array().unwrap().iter().filter(|x| x["id"] == t8).cloned().collect();
    ck.check(
        "R1 늦게 온 과거 완료과 먼저 온 완료이 둘 다 있어도 그날 한 번, 다음 날 없음",
        done0.len() == 1 && done0[0]["done_at"] == kst(D0, "21:00") && sections(&c.day(D1), t8).is_empty(),
    );
    let t9 = id(&one(&c, json!([task("T9", D0)]), "rep2", at(&kst(D0, "09:00"))));
    upd(&c, t9, 1, json!({"status": "done"}), at(&kst(D0, "15:00")));
    let r = upd(&c, t9, 2, json!({"status": "done"}), at(&kst(D1, "09:00")));
    ck.check(
        "R2 이미 끝난 할 일에 다시 완료은 아무것도 안 씀, 끝난 날·시각 그대로",
        truthy(&r["noop"])
            && r["item"]["version"] == 2
            && row(&c.day(D0), "done", t9)["done_at"] == kst(D0, "15:00")
            && sections(&c.day(D1), t9).is_empty(),
    );
    let t11 = id(&one(&c, json!([task("T11", D0)]), "redo", at(&kst(D0, "09:00"))));
    upd(&c, t11, 1, json!({"status": "done"}), at(&kst(D0, "21:00")));
    upd(&c, t11, 2, json!({"status": "todo"}), at(&kst(D1, "09:00")));
    upd(&c, t11, 3, json!({"status": "done"}), at(&kst(D1, "10:00")));
    let (v0, v1) = (c.day(D0), c.day(D1));
    ck.check_d(
        "R3 어제 끝냈다가 오늘 다시 열고 다시 완료: 오늘 10:00 에 완료, 어제는 21:00 에 완료 그대로",
        sections(&v1, t11) == ["done"]
            && row(&v1, "done", t11)["done_at"] == kst(D1, "10:00")
            && sections(&v0, t11) == ["done"]
            && row(&v0, "done", t11)["done_at"] == kst(D0, "21:00"),
        format!("{:?}", sections(&v1, t11)),
    );

    let e2 = id(&one(&c, json!([{"kind": "event", "title": "E2", "day": D0}]), "cx1", at(&kst(D0, "08:00"))));
    let n2 = id(&one(&c, json!([note("N2")]), "cx2", at(&kst(D0, "08:00"))));
    let t10 = id(&one(&c, json!([task("T10", D0)]), "cx3", at(&kst(D0, "08:00"))));
    for it in [e2, n2, t10] {
        upd(&c, it, 1, json!({"status": "cancelled"}), at(&kst(D0, "10:00")));
    }
    let v0 = c.day(D0);
    ck.check("X1 취소한 일정·메모·할 일은 그날 어디에도 없음", [e2, n2, t10].iter().all(|i| sections(&v0, *i).is_empty()));

    let items = json!([task_kw("할 일 하나", json!({"project": "engram"})), {"kind": "note", "title": "회고", "tags": ["회고"]}]);
    let said = Opt { text: Some("오늘 엔그램 뒤집었다가 다시 해서 힘들었다"), ..O };
    let first = c.capture(&items, "rk", said).unwrap();
    let n_before = c.counts();
    let again = c.capture(&items, "rk", said).unwrap();
    ck.check(
        "K1 같은 출처키·같은 내용 다시 보내기: replayed, 같은 id, 행 수 그대로",
        !truthy(&first["replayed"])
            && truthy(&again["replayed"])
            && again["document_id"] == first["document_id"]
            && ids(&again["items"]) == ids(&first["items"])
            && c.counts() == n_before,
    );
    ck.check(
        "K2 같은 출처키·다른 내용은 source_key_reused, 행 수 그대로",
        reject(c.capture(&items, "rk", Opt { text: Some("다른 말"), ..O })).as_deref() == Some("source_key_reused")
            && c.counts() == n_before,
    );
    let other = c.capture(&items, "rk", Opt { text: Some("다른 봇의 말"), actor: "codex", ..O }).unwrap();
    ck.check("K3 출처키는 봇마다 따로", !truthy(&other["replayed"]) && other["document_id"] != first["document_id"]);
    let tk = id(&first["items"][0]);
    let u1 = upd(&c, tk, 1, json!({"status": "done"}), Opt { key: Some("u1"), text: Some("1번 끝"), ..O });
    let u2 = upd(&c, tk, 1, json!({"status": "done"}), Opt { key: Some("u1"), text: Some("1번 끝"), ..O });
    let ev = c.rows(&format!(
        "select e.version, d.text, d.said_by from core.item_events e join core.documents d on d.id = e.document_id where e.item_id = {tk} and e.version > 1"
    ));
    ck.check_d(
        "K4 바꾸기도 출처키로 한 번만: 원문 1행이 기록에 이어지고 다시 보내면 replayed",
        !truthy(&u1["replayed"]) && truthy(&u2["replayed"]) && ev == json!([{"version": 2, "text": "1번 끝", "said_by": "user"}]),
        &ev,
    );
    ck.check(
        "K5 같은 출처키로 다른 바꾸기는 source_key_reused",
        reject(c.update(tk, 2, &json!({"status": "todo"}), Opt { key: Some("u1"), text: Some("1번 다시"), ..O })).as_deref()
            == Some("source_key_reused"),
    );

    let slow = format!(
        "begin; select core.capture({}, {}, 'mybot', 'cc', 'user', 'x', {}::jsonb, null)::text; select pg_sleep(1); commit;",
        lit_str(&c.host),
        c.epoch,
        lit_str(&json!([task("동시", D0)]).to_string())
    );
    let (slow_out, fast) = std::thread::scope(|s| {
        let h = s.spawn(|| db.run(&slow).unwrap());
        std::thread::sleep(Duration::from_millis(400));
        let fast = c.capture(&json!([task("동시", D0)]), "cc", Opt { text: Some("x"), ..O }).unwrap();
        (h.join().unwrap(), fast)
    });
    let slow_v: Value = serde_json::from_str(slow_out.trim().lines().next().unwrap()).unwrap();
    let n_docs = c.scalar("select count(*) from core.documents where source_key = 'cc'");
    ck.check(
        "K6 같은 출처키 동시 요청: 원문 1행, 둘이 같은 id, 늦은 쪽이 replayed",
        n_docs == "1" && slow_v["document_id"] == fast["document_id"] && !truthy(&slow_v["replayed"]) && truthy(&fast["replayed"]),
    );

    let tc = id(&one(&c, json!([task("CAS", D0)]), "cas", at(&kst(D0, "09:00"))));
    let ok = upd(&c, tc, 1, json!({"title": "CAS 2"}), O);
    let n_before = c.counts();
    let stale = reject(c.update(tc, 1, &json!({"title": "LOST"}), O));
    ck.check(
        "C1 맞는 버전은 +1, 낡은 버전은 version_conflict 이고 아무것도 안 생김",
        ok["item"]["version"] == 2 && stale.as_deref() == Some("version_conflict") && c.counts() == n_before,
    );
    let same = upd(&c, tc, 1, json!({"title": "CAS 2", "status": "todo"}), O);
    ck.check(
        "C2 바뀔 것 없는 요청은 낡은 버전이어도 noop, 쓴 것 없음",
        truthy(&same["noop"]) && same["item"]["version"] == 2 && c.counts() == n_before,
    );
    ck.check("C3 없는 항목은 not_found", reject(c.update(999999, 1, &json!({"status": "done"}), O)).as_deref() == Some("not_found"));

    let n_before = c.counts();
    c.run("select kb.set_read_only(true);").unwrap();
    let ro = reject(c.capture(&json!([task("RO", D0)]), "ro", O));
    let ro2 = reject(c.update(tc, 2, &json!({"title": "RO"}), O));
    c.run("select kb.set_read_only(false);").unwrap();
    let ep = reject(c.capture(&json!([task("EP", D0)]), "ep", Opt { epoch: Some(c.epoch + 1), ..O }));
    ck.check_d(
        "G1 읽기 전용은 read_only, 다른 epoch 는 epoch_mismatch, 행 수 그대로",
        ro.as_deref() == Some("read_only") && ro2 == ro && ep.as_deref() == Some("epoch_mismatch") && c.counts() == n_before,
        format!("{ro:?} {ro2:?} {ep:?}"),
    );

    let bad_items: Vec<(&str, Value)> = vec![
        ("할 일에 active", json!([task_kw("x", json!({"status": "active"}))])),
        ("날짜 없는 일정", json!([{"kind": "event", "title": "x"}])),
        ("일정 날짜 null", json!([{"kind": "event", "title": "x", "day": null}])),
        ("메모에 done", json!([{"kind": "note", "title": "x", "status": "done"}])),
        ("모르는 kind", json!([{"kind": "memo", "title": "x"}])),
        ("kind 없음", json!([{"title": "x"}])),
        ("제목 없음", json!([{"kind": "task"}])),
        ("빈 제목", json!([task("", D0)])),
        ("모르는 칸", json!([task_kw("x", json!({"priority": 1}))])),
        ("없는 날", json!([task("x", "2026-02-30")])),
        ("할 일에 시각", json!([task_kw("x", json!({"starts_at": "09:00"}))])),
        ("태그가 글자", json!([task_kw("x", json!({"tags": "a"}))])),
        ("빈 목록", json!([])),
    ];
    let mut got: Vec<(String, Option<String>)> =
        bad_items.iter().map(|(k, v)| (k.to_string(), reject(c.capture(v, &format!("bad-{k}"), O)))).collect();
    let bad_changes: Vec<(&str, Value)> = vec![
        ("상태 null", json!({"status": null})),
        ("kind 바꾸기", json!({"kind": "note"})),
        ("빈 변경", json!({})),
        ("모르는 상태", json!({"status": "doing"})),
        ("빈 프로젝트", json!({"project": ""})),
        ("날짜 형식", json!({"day": "3/10"})),
    ];
    got.extend(bad_changes.iter().map(|(k, v)| (k.to_string(), reject(c.update(tc, 2, v, O)))));
    let n_after = c.counts();
    let off: Vec<&(String, Option<String>)> = got.iter().filter(|g| g.1.as_deref() != Some("invalid_change")).collect();
    ck.check_d("V1 잘못된 항목·변경은 모두 invalid_change, 행 수 그대로", off.is_empty() && n_after == n_before, format!("{off:?}"));
    let kind_fixed = reject(c.run(&format!("update core.items set kind = 'note' where id = {tc};")));
    ck.check("V2 kind 는 DB 에서도 못 바꿈", kind_fixed.as_deref() == Some("invalid_change"));
    let said = matches!(c.capture(&json!([task("x", D0)]), "bad-said", Opt { said_by: "robot", ..O }), Err(PgFail::Error));
    ck.check("V3 said_by 는 user·bot 만(제약)", said && c.counts() == n_before);

    let today = today();
    let today_items = c.capture(&json!([task_kw("오늘 할 일", json!({"day": null, "project": "엔그램"})), {"kind": "note", "title": "오늘 남긴 말", "tags": ["작업일지"]}]), "today", O).unwrap();
    let tv = c.call("select core.today()");
    let kinds: BTreeSet<(String, Option<i64>)> = tv["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["type"].as_str().unwrap_or("").to_owned(), x.get("item_id").and_then(Value::as_i64)))
        .collect();
    ck.check_d(
        "T1 오늘 보기: 오늘 날짜, 오늘 받은 원문과 기록이 변경 기록에, 날짜 없는 할 일 수, 작업일지는 logs",
        tv["date"] == today.as_str()
            && kinds.contains(&("document".to_owned(), None))
            && kinds.contains(&("event".to_owned(), Some(id(&today_items["items"][0]))))
            && tv["undated"] == 1
            && sections(&tv, id(&today_items["items"][1])) == ["logs"],
        &tv["undated"],
    );
    let projects = c.call("select core.projects()");
    let names: Vec<&str> = projects.as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap_or("")).collect();
    let pj_row = projects.as_array().unwrap().iter().find(|p| p["name"] == "엔그램").cloned().unwrap_or(Value::Null);
    ck.check_d(
        "P1 프로젝트 목록: 쓰인 이름과 상태별 수, 프로젝트 없는 할 일은 (없음) 맨 뒤",
        names.last() == Some(&"(없음)")
            && ["B", "engram", "엔그램"].iter().all(|n| names.contains(n))
            && !names.contains(&"A")
            && pj_row["todo"] == 1,
        format!("{names:?}"),
    );
    let pj = c.call(&format!("select core.project({})", lit_str("엔그램")));
    let none = c.call(&format!("select core.project({})", lit_str("(없음)")));
    let none_ids: BTreeSet<i64> = ["todo", "blocked", "done", "cancelled"].iter().flat_map(|s| ids(&none[*s])).collect();
    let titles: Vec<&Value> = pj["todo"].as_array().unwrap().iter().map(|x| &x["title"]).collect();
    ck.check(
        "P2 프로젝트 보기: 날짜 없는 할 일 포함 상태별, (없음)에 프로젝트 없는 할 일",
        titles == [&json!("오늘 할 일")] && pj["done"] == json!([]) && none_ids.contains(&t1) && !none_ids.contains(&t3),
    );
    let days: Vec<String> = c.call("select core.days()").as_array().unwrap().iter().map(|d| d.as_str().unwrap().to_owned()).collect();
    let mut sorted = days.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    ck.check_d(
        "P3 기록이 있는 날짜, 최근부터",
        days.first() == Some(&today) && days.contains(&D0.to_owned()) && days.contains(&D2.to_owned()) && days == sorted,
        format!("{days:?}"),
    );

    // E1·E2: 원문 임베딩은 `engram-embed` 실행 파일이다. 인코더 자리에 가짜 모델 서버를 둔다.
    let milk = c.capture(&json!([task("우유", D0)]), "emb-1", Opt { text: Some("우유 사기"), ..O }).unwrap();
    let other = c.capture(&json!([task("같은 말", D0)]), "emb-2", Opt { text: Some("우유 사기"), actor: "other", ..O }).unwrap();
    let seen: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let s2 = seen.clone();
    let models = Fake::start(move |r| {
        let texts = texts_of(r);
        s2.lock().unwrap().push(texts.clone());
        Some(Reply::json(200, &vectors_of(&texts, |i, _| Value::Array(vec![json!((i + 1) as f64); 1024]))))
    });
    let tmp = Tmp::new("core-db");
    let embed = |url: &str| {
        let cfg = conf(&tmp, "embed.toml", Some(url), &[]);
        Command::new(env!("CARGO_BIN_EXE_engram-embed")).args(["--config", &cfg.to_string_lossy(), "--db", &db.name]).output().unwrap()
    };
    let out = embed(&models.url());
    let n: usize = regex::Regex::new(r"임베딩 (\d+)개").unwrap().captures(&stdout(&out)).map_or(0, |m| m[1].parse().unwrap());
    let rows = c.rows("select document_id, chunk_no, model, vector_dims(embedding) as dim from search.embeddings order by document_id");
    let want: BTreeSet<String> = [&milk["document_id"], &other["document_id"]].iter().map(|v| v.to_string()).collect();
    let got: Vec<&Value> = rows.as_array().unwrap().iter().filter(|r| want.contains(&r["document_id"].to_string())).collect();
    let first_call = seen.lock().unwrap().first().cloned().unwrap_or_default();
    let set = |k: &str| got.iter().map(|r| r[k].to_string()).collect::<BTreeSet<_>>();
    ck.check_d(
        "E1 원문마다 1024차원 한 줄, 글은 앞머리 없이 인코더에 전달",
        n == first_call.len()
            && n > 0
            && first_call.iter().filter(|t| *t == "우유 사기").count() == 2
            && first_call.iter().all(|t| !t.starts_with("passage:"))
            && got.len() == 2
            && set("chunk_no") == BTreeSet::from(["0".to_owned()])
            && set("model") == BTreeSet::from([json!(MODEL).to_string()])
            && set("dim") == BTreeSet::from(["1024".to_owned()]),
        format!("{got:?}"),
    );
    drop(models);
    let bad = Fake::start(|_| Some(Reply::json(200, &json!({"vectors": [[0.0, 0.0]]}))));
    let before = c.scalar("select count(*) from search.embeddings");
    let out = embed(&bad.url());
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    ck.check_d(
        "E2 차원이 다르면 행 수가 그대로",
        !out.status.success() && err.contains("ValueError") && c.scalar("select count(*) from search.embeddings") == before,
        format!("{before} {}", err.trim()),
    );
    drop(bad);

    let fresh = one(&c, json!([task("검색용", &today)]), "emb-say", O);
    let said = upd(
        &c,
        id(&fresh),
        fresh["version"].as_i64().unwrap(),
        json!({"status": "done"}),
        Opt { key: Some("say-done"), text: Some("qxvum9cliupd"), ..O },
    );
    let found = c.rows("select item_id, document_text from search.find_items('qxvum9cliupd', 20)");
    ck.check_d(
        "B1 끝낸 말에 붙은 글은 그 항목으로 찾는다",
        !truthy(&said["noop"])
            && found.as_array().unwrap().iter().any(|r| r["item_id"] == id(&fresh) && r["document_text"] == "qxvum9cliupd"),
        &found,
    );
    // 노트는 지금 제목·본문으로 찾는다. 원문에만 있는 말로 찾는 길은 할 일로 본다
    let nt = one(&c, json!([task("그대로", &today)]), "emb-note", O);
    let again = upd(
        &c,
        id(&nt),
        nt["version"].as_i64().unwrap(),
        json!({"title": "그대로"}),
        Opt { key: Some("say-noop"), text: Some("qxvum9noop"), ..O },
    );
    let found2 = c.rows("select item_id, document_text from search.find_items('qxvum9noop', 20)");
    ck.check_d(
        "B2 칸이 그대로여도 말은 원문으로 남고 그 항목으로 찾는다",
        !truthy(&again["noop"])
            && again["item"]["version"] == nt["version"].as_i64().unwrap() + 1
            && found2.as_array().unwrap().iter().any(|r| r["item_id"] == id(&nt) && r["document_text"] == "qxvum9noop"),
        &found2,
    );
    let noted = |title: &str, body: &str| json!([{"kind": "note", "title": title, "body": body}]);
    let tea = id(&one(&c, noted("차", "오늘 말차를 마셨다"), "emb-tea", Opt { text: Some("오늘 말차를 마셨다"), ..O }));
    let meet = id(&one(&c, noted("회", "회의 - 장소 미정"), "emb-meet", Opt { text: Some("회의 - 장소 미정"), ..O }));
    let qmark = c.rows("select item_id from search.find_items('마셨다?', 20)");
    let hyphen = c.rows("select item_id from search.find_items('회의 - 장소', 20)");
    ck.check_d(
        "B3 물음표와 붙임표는 글 그대로 맞는다",
        qmark.as_array().unwrap().iter().any(|r| r["item_id"] == tea) && hyphen.as_array().unwrap().iter().any(|r| r["item_id"] == meet),
        json!({"q": qmark, "h": hyphen}),
    );
    let tie_ids: Vec<i64> = (0..21)
        .map(|i| id(&one(&c, json!([task(&format!("tie{i}"), &today)]), &format!("tie-{i}"), Opt { text: Some("qxvum9tie"), ..O })))
        .collect();
    let top: BTreeSet<i64> = c
        .rows("select item_id from search.find_items('qxvum9tie', 20)")
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["item_id"].as_i64().unwrap())
        .collect();
    ck.check_d(
        "B4 같은 점수면 방금 남긴 항목이 기본 20에 있다",
        top.contains(tie_ids.iter().max().unwrap()) && top.len() == 20,
        format!("{top:?}"),
    );
    let gone: Vec<i64> = [note("버린 노트"), json!({"kind": "event", "title": "버린 일정", "day": today}), task("버린 일", &today)]
        .into_iter()
        .enumerate()
        .map(|(i, it)| {
            let it = one(&c, json!([it]), &format!("gone-{i}"), Opt { text: Some("qxvum9gone"), ..O });
            upd(&c, id(&it), it["version"].as_i64().unwrap(), json!({"status": "cancelled"}), O);
            id(&it)
        })
        .collect();
    let left = ids(&c.rows("select item_id as id from search.find_items('qxvum9gone', 20)"));
    ck.check_d("B4b 휴지통 노트와 일정은 찾지 않고 취소한 할 일은 찾는다", left == [gone[2]], format!("{gone:?} {left:?}"));
}

/// 가짜 모델 서버의 모드. 질의 벡터(`query`)와 순서 매기기(`rerank`)를 따로 바꾼다.
#[derive(Default)]
struct Modes {
    query: &'static str,
    rerank: &'static str,
    docs: bool,
    reranked: Vec<(String, Vec<String>)>,
}

#[test]
fn core_db_search() {
    let mut ck = Checks::new("core_db_search");
    let db = TestDb::migrated("core_db_search");
    let c = Core::new(&db);
    let tmp = Tmp::new("core-db-search");
    let host = host_env();
    let menv = [("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")];
    let today = today();
    // 원문 단위로 묶이는 것은 원문으로 찾는 할 일이다(노트는 지금 글로 찾는다)
    let a = c.capture(&json!([task("가", &today)]), "ord-a", Opt { text: Some("첫째 글 qxord"), ..O }).unwrap();
    let b = c.capture(&json!([task("다", &today), task("나", &today)]), "ord-b", Opt { text: Some("둘째 글 qxord"), ..O }).unwrap();

    let modes: Arc<Mutex<Modes>> = Arc::new(Mutex::new(Modes { query: "ok", rerank: "order", ..Default::default() }));
    let m2 = modes.clone();
    let models = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &ready()));
        }
        let (texts, req) = (texts_of(r), r.json());
        if r.path == "/rerank" {
            let mode = {
                let mut m = m2.lock().unwrap();
                m.reranked.push((req["query"].as_str().unwrap_or("").to_owned(), texts.clone()));
                m.rerank
            };
            let score = |t: &String| match mode {
                "order" if t.contains("첫째") => 0.9,
                "order" if t.contains("둘째") => 0.2,
                "pick" if t == "전혀다른글자" || t == "qxvum9vecq" => 1.0,
                _ => 0.0,
            };
            return Some(match mode {
                "null" => Reply::json(200, &json!({"scores": null})),
                _ => Reply::json(200, &json!({"scores": texts.iter().map(score).collect::<Vec<_>>()})),
            });
        }
        if req["kind"] == "document" {
            if !m2.lock().unwrap().docs {
                return Some(Reply::bytes(503, "text/html", "Service Unavailable"));
            }
            return Some(Reply::json(200, &vectors_of(&texts, |_, t| unit(usize::from(t != "전혀다른글자")))));
        }
        let mode = m2.lock().unwrap().query;
        match mode {
            "drop" => None,
            "hang" => {
                std::thread::sleep(Duration::from_secs(13));
                None
            }
            "nofield" => Some(Reply::json(200, &json!({}))),
            "null" => Some(Reply::json(200, &json!({"vectors": null}))),
            _ => Some(Reply::json(200, &vectors_of(&texts, |_, _| unit(0)))),
        }
    });
    let mconf = conf(&tmp, "models.toml", Some(&models.url()), &[]);
    let log = tmp.join("api.log");
    let api = start_api(&mconf, Some(&db.name), &menv, &log);
    wait_log(&log, "빈 벡터 채움");

    // E3: 찾은 줄의 순서 매기기. 벡터가 없는 DB 라 순서 매기기에는 키워드로 찾은 줄만 간다.
    let hits = c.rows("select item_id, document_id, title, document_text, score from search.find_items('qxord', 200)");
    let mut docs_in_order: Vec<String> = Vec::new();
    for h in hits.as_array().unwrap() {
        let t = h["document_text"].as_str().unwrap().to_owned();
        if !docs_in_order.contains(&t) {
            docs_in_order.push(t);
        }
    }
    let (st, found) = api.get("/find?q=qxord");
    let rows = found["rows"].as_array().cloned().unwrap_or_default();
    let mut b_ids = ids(&b["items"]);
    b_ids.sort();
    let seen = modes.lock().unwrap().reranked.last().cloned().unwrap_or_default();
    let scores: Vec<f64> = rows.iter().map(|r| r["score"].as_f64().unwrap_or(-1.0)).collect();
    ck.check_d(
        "E3 리랭커는 원문 단위로 순서를 바꾸고 같은 원문의 항목은 id 순",
        st == 200
            && seen.0 == "qxord"
            && seen.1 == docs_in_order
            && docs_in_order.len() == 2
            && rows.iter().map(|r| r["item_id"].as_i64().unwrap()).collect::<Vec<_>>() == [id(&a["items"][0]), b_ids[0], b_ids[1]]
            && scores == [0.9, 0.2, 0.2],
        format!("{seen:?} {rows:?}"),
    );

    // B5: 키워드 원문과 가까운 벡터 원문. `engram-embed` 는 전부 넣고, 그 밖의 원문은 먼 벡터다.
    let far = c.capture(&json!([task("벡터만", &today), note("벡터 휴지통")]), "vec-far", Opt { text: Some("전혀다른글자"), ..O }).unwrap();
    let near = c.capture(&json!([task("키워드만", &today)]), "vec-kw", Opt { text: Some("qxvum9vecq"), ..O }).unwrap();
    let (far_id, near_id) = (id(&far["items"][0]), id(&near["items"][0]));
    let trash = far["items"][1].clone();
    upd(&c, id(&trash), trash["version"].as_i64().unwrap(), json!({"status": "cancelled"}), O);
    modes.lock().unwrap().docs = true;
    let ecfg = conf(&tmp, "embed.toml", Some(&models.url()), &[]);
    let out =
        Command::new(env!("CARGO_BIN_EXE_engram-embed")).args(["--config", &ecfg.to_string_lossy(), "--db", &db.name]).output().unwrap();
    assert!(out.status.success(), "engram-embed: {}", String::from_utf8_lossy(&out.stderr));
    modes.lock().unwrap().rerank = "pick";
    let find = |api: &Api| {
        let (_, v) = api.get("/find?q=qxvum9vecq");
        (
            v["rows"].as_array().map_or_else(Vec::new, |a| a.iter().map(|r| r["item_id"].as_i64().unwrap()).collect::<Vec<_>>()),
            v["partial"].clone(),
        )
    };
    let (whole, partial) = find(&api);
    ck.check_d(
        "B5 키워드 원문과 가까운 벡터 원문을 한 목록으로 돌려준다",
        whole.contains(&far_id) && whole.contains(&near_id) && partial == false,
        format!("{whole:?}"),
    );
    let rows = api.get("/find?q=qxvum9vecq").1["rows"].clone();
    ck.check_d(
        "B5a 벡터로도 휴지통 노트는 찾지 않고 줄마다 상태가 붙는다",
        !whole.contains(&id(&trash)) && rows.as_array().unwrap().iter().any(|r| r["item_id"] == near_id && r["status"] == "todo"),
        &rows,
    );
    // 네 실패를 모델 서버의 네 모양으로 낸다: 답 없이 끊음(URLError), 시간 초과(TimeoutError, 10초), 칸 없는 답(ValueError), null 답(TypeError).
    for (name, mode) in [("URLError", "drop"), ("TimeoutError", "hang"), ("ValueError", "nofield"), ("TypeError", "null")] {
        modes.lock().unwrap().query = mode;
        let (got, partial) = find(&api);
        ck.check_d(
            format!("B5b 질의 벡터가 실패하면({name}) 키워드로 찾은 것을 주고 모델이 빠졌다고 알린다"),
            got == [near_id] && partial == true,
            format!("{got:?} {partial}"),
        );
    }
    {
        let mut m = modes.lock().unwrap();
        m.query = "ok";
        m.rerank = "null";
    }
    let (got, partial) = find(&api);
    ck.check_d(
        "B5c 순서 매기기만 실패하면 키워드와 벡터로 찾은 것을 키워드부터 돌려준다",
        got.first() == Some(&near_id) && got.contains(&far_id) && partial == true,
        format!("{got:?}"),
    );
    // B5d(질의 벡터 없이 순서 매기기만 붙은 App)는 옮기지 않는다. Rust API 는 모델 서버 하나로 임베딩과 리랭커가 함께 붙거나 함께 없다(models.rs `Models`).
    let plain_conf = conf(&tmp, "plain.toml", None, &[]);
    let plain = start_api(&plain_conf, Some(&db.name), &[("ENGRAM_SELF_HOST", host.as_str())], &tmp.join("plain.log"));
    ck.check("B5e 모델을 안 쓰는 설치는 키워드 결과가 온전한 답이다", find(&plain).1 == false);
    drop(plain);

    // B6: --db 로 띄운 API 는 설정이 참이어도 모델 서버를 부르지 않고, --db 없이 띄우면 붙는다.
    let asked: Arc<Mutex<usize>> = Arc::default();
    let a2 = asked.clone();
    let counting = Fake::start(move |r| {
        *a2.lock().unwrap() += 1;
        Some(if r.method == "GET" { Reply::json(200, &ready()) } else { Reply::bytes(503, "text/html", "Service Unavailable") })
    });
    let ccfg = conf(&tmp, "b6.toml", Some(&counting.url()), &[]);
    let me = [("ENGRAM_SELF_HOST", host.as_str())];
    let test_db = start_api(&ccfg, Some(&db.name), &me, &tmp.join("b6.log"));
    let skipped = test_db.get("/health").1["embed"] == false && *asked.lock().unwrap() == 0;
    drop(test_db);
    let named = conf(&tmp, "b6-named.toml", Some(&counting.url()), &[("db.name", toml::Value::String(db.name.clone()))]);
    let real_like = start_api(&named, None, &me, &tmp.join("b6-named.log"));
    let attached = real_like.get("/health").1["embed"] == true;
    drop(real_like);
    drop(counting);
    ck.check_d("B6 시험 db 는 설정이 참이어도 모델을 올리지 않는다", skipped && attached, format!("{skipped} {attached}"));

    // B7: 127.0.0.1 밖 주소는 API 가 뜨지 않고, 아무도 없는 주소는 준비되지 않았다.
    let far_cfg = conf(&tmp, "b7.toml", Some("http://example.com:9"), &[]);
    let mut refused = Command::new(engram_testkit::proc::cargo_bin("engram-api", "engram"));
    refused
        .args(["--config", &far_cfg.to_string_lossy(), "--db", &db.name, "--port", &engram_testkit::proc::free_port().to_string()])
        .env_remove("ENGRAM_SELF_HOST")
        .envs(menv)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    let mut p = engram_testkit::proc::Proc::spawn(&mut refused);
    let code = poll(100, Duration::from_millis(100), || p.exited(), Option::is_some);
    let mut err = String::new();
    if code.is_some()
        && let Some(e) = p.0.stderr.as_mut()
    {
        std::io::Read::read_to_string(e, &mut err).unwrap();
    }
    drop(p);
    let nine = conf(&tmp, "b7-nine.toml", Some("http://127.0.0.1:9"), &[]);
    let lonely = start_api(&nine, Some(&db.name), &menv, &tmp.join("b7.log"));
    let not_ready = lonely.get("/health").1["embed"] == false;
    drop(lonely);
    ck.check_d(
        "B7 모델 주소는 127.0.0.1 만 허용하고, 안 떠 있으면 준비되지 않았다",
        code.is_some_and(|c| c != 0) && err.contains("models_url 은 http://127.0.0.1:포트 만 허용") && not_ready,
        format!("{code:?} {} {not_ready}", err.trim()),
    );
    // B7b: 상수를 견준다. 모델 기다림은 engram-api/src/models.rs, 봇의 기다림은 engram-cli/src/main.rs 에 있다.
    let secs = |src: &str, name: &str| -> f64 {
        let re = regex::Regex::new(&format!(r"const {name}: \w+ = ([0-9.]+);")).unwrap();
        re.captures(src).unwrap_or_else(|| panic!("{name} 없음"))[1].parse().unwrap()
    };
    let models_src = include_str!("../../engram-api/src/models.rs");
    let cli_src = include_str!("../../engram-cli/src/main.rs");
    let (enc, rer, timeout) = (secs(models_src, "ENCODE_SECONDS"), secs(models_src, "RERANK_SECONDS"), secs(cli_src, "TIMEOUT"));
    ck.check_d("B7b 검색 안의 모델 기다림은 합쳐도 봇의 기다림보다 짧다", enc + rer < timeout, format!("{enc} {rer} {timeout}"));

    // B7d: 모델 서버의 칸 없는 답·잘린 답. API 는 예외 이름을 `검색 모델 보류 <이름>` 줄로 남긴다.
    let nofield = Fake::start(|r| {
        Some(if r.method == "GET" {
            Reply::json(200, &ready())
        } else if r.json()["kind"] == "document" {
            Reply::bytes(503, "text/html", "Service Unavailable")
        } else {
            Reply::json(200, &json!({}))
        })
    });
    let cut = raw_models(usize::MAX, |path, body| {
        if path == "/health" {
            json_bytes(&ready())
        } else if path == "/rerank" {
            b"HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: 99\r\n\r\n{}".to_vec()
        } else if body["kind"] == "document" {
            b"HTTP/1.0 503 X\r\nContent-Length: 0\r\n\r\n".to_vec()
        } else {
            json_bytes(&json!({"vectors": [unit(0)]}))
        }
    });
    for (name, want, url) in [("칸 없는 답", "ValueError", nofield.url()), ("잘린 답", "OSError", format!("http://127.0.0.1:{cut}"))]
    {
        let cfg = conf(&tmp, &format!("b7d-{want}.toml"), Some(&url), &[]);
        let l = tmp.join(format!("b7d-{want}.log"));
        let odd = start_api(&cfg, Some(&db.name), &menv, &l);
        wait_log(&l, "빈 벡터 채움");
        let (_, partial) = find(&odd);
        let said = log_of(&l);
        drop(odd);
        ck.check_d(
            format!("B7d 모델 서버의 {name}은 {want} 하나로 온다"),
            said.lines().filter(|x| x.starts_with("검색 모델 보류")).collect::<Vec<_>>() == [format!("검색 모델 보류 {want}")]
                && partial == true,
            said.lines().filter(|x| x.starts_with("검색 모델 보류")).collect::<Vec<_>>().join(" / "),
        );
    }
    drop(api);
}

/// B7c: 접속은 받고 답은 안 하는 모델 서버. 기다림이 상수(질의 10초, 순서 15초)라 그만큼 기다린다.
/// 둘을 함께 돌린다. 가짜 서버는 30초 뒤에야 끊으므로, 제한에 여유 8초를 더한 것(18초·23초)보다 빨리 끝나면
/// 서버가 끊어서가 아니라 제한에 걸려 끝난 것이다. 여유가 2초였을 때는 검사가 바쁜 맥에서 12~19초가 나와 떨어졌다.
#[test]
fn core_db_timeouts() {
    let mut ck = Checks::new("core_db_timeouts");
    let db = TestDb::migrated("core_db_hang");
    let c = Core::new(&db);
    c.capture(&json!([{"kind": "note", "title": "멈춤", "body": "qxhang 멈춘 서버"}]), "hang", Opt { text: Some("qxhang 멈춘 서버"), ..O })
        .unwrap();
    let tmp = Tmp::new("core-db-hang");
    let host = host_env();
    let menv = [("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")];
    let hung = |where_: &'static str| {
        Fake::start(move |r| {
            if r.method == "GET" {
                return Some(Reply::json(200, &ready()));
            }
            let kind = if r.path == "/rerank" { "rerank".to_owned() } else { r.json()["kind"].as_str().unwrap_or("").to_owned() };
            if kind == "document" {
                return Some(Reply::bytes(503, "text/html", "Service Unavailable"));
            }
            if kind == where_ {
                std::thread::sleep(Duration::from_secs(30));
                return None;
            }
            Some(Reply::json(200, &json!({"vectors": [unit(0)]})))
        })
    };
    let runs: Vec<(f64, f64, String, Value)> = std::thread::scope(|s| {
        let hs: Vec<_> = [("query", 10.0), ("rerank", 15.0)]
            .into_iter()
            .map(|(where_, limit)| {
                let (tmp, db, menv) = (&tmp, &db, &menv);
                s.spawn(move || {
                    let models = hung(where_);
                    let cfg = conf(tmp, &format!("{where_}.toml"), Some(&models.url()), &[]);
                    let l = tmp.join(format!("{where_}.log"));
                    let api = start_api(&cfg, Some(&db.name), menv, &l);
                    wait_log(&l, "빈 벡터 채움");
                    let t0 = Instant::now();
                    let (_, v) = api.get("/find?q=qxhang");
                    let took = t0.elapsed().as_secs_f64();
                    drop(api);
                    (took, limit, log_of(&l), v["partial"].clone())
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (took, limit, said, partial) in runs {
        ck.check_d(
            "B7c 답 없는 모델 서버는 시간 초과로 끊는다",
            took >= limit - 1.0 && took < limit + 8.0 && said.contains("검색 모델 보류 OSError\n") && partial == true,
            format!("{took:.1}초 {partial}"),
        );
    }
}

/// E5~E8: 빈 벡터 채우기.
/// 모델이 붙은 API 가 부팅 때 채우기를 한 번 돌고(`fill_missing`), 쓰기마다 그 원문을 넣는다(`index_later`).
/// 그래서 채우기 한 번 = API 하나를 띄워 끝 줄을 기다리는 것이다. 빠진 원문의 순서는 채우기가 모델 서버에 보낸 글로 본다.
#[test]
fn core_db_fill() {
    let mut ck = Checks::new("core_db_fill");
    let db = TestDb::migrated("core_db_fill");
    let c = Core::new(&db);
    let tmp = Tmp::new("core-db-fill");
    let host = host_env();
    let menv = [("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")];
    let me = [("ENGRAM_SELF_HOST", host.as_str())];
    let today = today();
    let n_log = Mutex::new(0);
    let fresh_log = || {
        let mut n = n_log.lock().unwrap();
        *n += 1;
        tmp.join(format!("fill-{n}.log"))
    };
    let missing = |api: &Api| api.get("/health").1["embed_missing"].clone();
    let doc_of =
        |text: &str| -> i64 { c.scalar(&format!("select id from core.documents where text = {}", lit_str(text))).parse().unwrap() };
    c.capture(&json!([note("시작")]), "seed", Opt { text: Some("시작 원문"), ..O }).unwrap();

    let miss: Vec<i64> = (0..4)
        .map(|i| {
            c.capture(
                &json!([task(&format!("빈 벡터 {i}"), &today)]),
                &format!("miss-{i}"),
                Opt { text: Some(&format!("빈 벡터 시험 {i}")), ..O },
            )
            .unwrap()["document_id"]
                .as_i64()
                .unwrap()
        })
        .collect();
    let vec = format!("'[{}]'::vector", vec!["0.1"; 1024].join(","));
    c.run(&format!(
        "insert into search.embeddings (document_id, chunk_no, model, embedding) values ({}, 1, {m}, {vec}), ({}, 0, 'other-model', {vec}), ({}, 0, {m}, {vec});",
        miss[1],
        miss[2],
        miss[3],
        m = lit_str(MODEL)
    ))
    .unwrap();
    // 첫 묶음만 보고 모두 500 으로 돌려 DB 를 그대로 둔다.
    let calls: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let k = calls.clone();
    let failing = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &ready()));
        }
        k.lock().unwrap().push(texts_of(r));
        Some(Reply::bytes(500, "text/html", "Internal Server Error"))
    });
    let l = fresh_log();
    let api = start_api(&conf(&tmp, "e5.toml", Some(&failing.url()), &[]), Some(&db.name), &menv, &l);
    wait_log(&l, "빈 벡터 채움");
    let gap: Vec<i64> = calls.lock().unwrap().first().cloned().unwrap_or_default().iter().map(|t| doc_of(t)).collect();
    let count = missing(&api);
    drop(api);
    drop(failing);
    let mut sorted = gap.clone();
    sorted.sort();
    ck.check_d(
        "E5 벡터 없는 원문은 MODEL 의 조각 행이 모자란 것(다른 모델이나 짧은 글의 1번 조각만 있으면 빠진 것), 오래된 것부터, limit 은 앞에서 자르고 count_missing 은 그 수",
        miss.iter().filter(|d| gap.contains(d)).copied().collect::<Vec<_>>() == miss[..3]
            && !gap.contains(&miss[3])
            && gap == sorted
            && count == gap.len(),
        format!("{miss:?} {gap:?} {count}"),
    );
    // E5 의 `limit` 은 옮기지 않는다. Rust 채우기는 빠진 원문 전부를 id 순으로 한 번에 읽고, limit 을 받는 길이 없다.

    // E6: 쓰기 길(API 가 방금 남긴 원문을 넣음)과 채우기 길(다른 API 의 부팅 채우기)이 같은 원문을 같은 때에 넣는다.
    // 경주 원문의 요청은 둘이 다 올 때까지 모델 서버에서 붙잡는다.
    const RACE: &str = "경주 원문 qxrace";
    let gate: Arc<(Mutex<usize>, Condvar)> = Arc::default();
    let g = gate.clone();
    let racing = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &ready()));
        }
        let texts = texts_of(r);
        if texts.iter().any(|t| t == RACE) {
            let (n, cv) = &*g;
            let mut n = n.lock().unwrap();
            *n += 1;
            cv.notify_all();
            let _ = cv.wait_timeout_while(n, Duration::from_secs(10), |n| *n < 2).unwrap();
        }
        Some(Reply::json(200, &vectors_of(&texts, |_, _| Value::Array(vec![json!(0.3); 1024]))))
    });
    let rconf = conf(&tmp, "e6.toml", Some(&racing.url()), &[]);
    let (wl, fl) = (fresh_log(), fresh_log());
    let writer = start_api(&rconf, Some(&db.name), &menv, &wl);
    wait_log(&wl, "빈 벡터 채움");
    let (st, made) = writer.post(
        "/capture",
        &json!({"actor": "mybot", "source_key": "race", "said_by": "user", "text": RACE, "items": [{"kind": "note", "title": "경주"}]}),
    );
    let first = made["document_id"].as_i64().unwrap_or(0);
    poll(100, Duration::from_millis(100), || *gate.0.lock().unwrap(), |n| *n >= 1);
    let filler = start_api(&rconf, Some(&db.name), &menv, &fl);
    wait_log(&fl, "빈 벡터 채움");
    std::thread::sleep(Duration::from_secs(1));
    let rows = c.scalar(&format!("select count(*) from search.embeddings where document_id = {first}"));
    let (wsaid, fsaid) = (log_of(&wl), log_of(&fl));
    let left = missing(&filler);
    drop(writer);
    drop(filler);
    drop(racing);
    ck.check_d(
        "E6 채우기 길과 쓰기 길이 같은 원문을 같은 때에 넣어도 `임베딩 보류` 줄 없이 행은 하나, 이어서 빠진 원문은 없다",
        st == 201
            && *gate.0.lock().unwrap() == 2
            && rows == "1"
            && !wsaid.contains("임베딩 보류")
            && !fsaid.contains("임베딩 보류")
            && fsaid.contains("빈 벡터 채움 1 건너뜀 0")
            && left == 0,
        format!("{st} {rows} {:?} {:?} {left}", fill_lines(&wsaid), fill_lines(&fsaid)),
    );

    // E7: 묶음이 실패하면 하나씩 다시 넣고 혼자 실패한 원문만 건너뛴다.
    let todo: Vec<i64> = (0..70)
        .map(|i| {
            c.capture(
                &json!([task(&format!("더 빈 벡터 {i}"), &today)]),
                &format!("miss-more-{i}"),
                Opt { text: Some(&format!("더 빈 벡터 시험 {i}")), ..O },
            )
            .unwrap()["document_id"]
                .as_i64()
                .unwrap()
        })
        .collect();
    let bad = todo[40];
    let bad_text = c.scalar(&format!("select text from core.documents where id = {bad}"));
    let state: Arc<Mutex<(bool, Vec<Vec<String>>)>> = Arc::new(Mutex::new((true, Vec::new())));
    let s2 = state.clone();
    let bt = bad_text.clone();
    let batching = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &ready()));
        }
        let texts = texts_of(r);
        let broken = {
            let mut s = s2.lock().unwrap();
            s.1.push(texts.clone());
            s.0
        };
        if broken && texts.contains(&bt) {
            return Some(Reply::bytes(500, "text/html", "Internal Server Error"));
        }
        Some(Reply::json(200, &vectors_of(&texts, |_, _| Value::Array(vec![json!(0.2); 1024]))))
    });
    let bconf = conf(&tmp, "e7.toml", Some(&batching.url()), &[]);
    let fill = || {
        state.lock().unwrap().1.clear();
        let l = fresh_log();
        let api = start_api(&bconf, Some(&db.name), &menv, &l);
        let said = wait_log(&l, "빈 벡터 채움");
        let left = missing(&api);
        drop(api);
        let asked = state.lock().unwrap().1.clone();
        (asked, fill_lines(&said), left)
    };
    let (skipped_calls, skipped_log, _) = fill();
    let unfilled: Vec<i64> = todo
        .iter()
        .copied()
        .filter(|d| c.scalar(&format!("select count(*) from search.embeddings where document_id = {d}")) == "0")
        .collect();
    state.lock().unwrap().0 = false;
    let (filled_calls, filled_log, _) = fill();
    let (zero_calls, zero_log, left) = fill();
    drop(batching);
    let sizes = |calls: &[Vec<String>]| calls.iter().map(Vec::len).collect::<Vec<_>>();
    let mut want_sizes = vec![70];
    want_sizes.extend([1; 70]);
    ck.check_d(
        "E7 채우기는 묶음이 실패하면 하나씩 다시 넣고, 혼자 실패한 원문만 `임베딩 보류 document=<id>` 한 줄로 건너뛰며 끝 줄은 `빈 벡터 채움 <수> 건너뜀 <수>`, \
         이어 채우면 건너뛴 것을 넣고, 채울 게 없어도 `빈 벡터 채움 0 건너뜀 0`",
        sizes(&skipped_calls) == want_sizes
            && unfilled == [bad]
            && skipped_log == [format!("임베딩 보류 document={bad}"), "빈 벡터 채움 69 건너뜀 1".to_owned()]
            && sizes(&filled_calls) == [1]
            && filled_calls[0] == [bad_text.clone()]
            && filled_log == ["빈 벡터 채움 1 건너뜀 0"]
            && zero_calls.is_empty()
            && zero_log == ["빈 벡터 채움 0 건너뜀 0"]
            && left == 0,
        format!("{:?} {} {skipped_log:?} {:?} {filled_log:?} {zero_log:?} {left}", &sizes(&skipped_calls)[..3.min(skipped_calls.len())], skipped_calls.len(), sizes(&filled_calls)),
    );

    // E8: 모델 서버가 연결을 거절하거나 답 없이 끊으면 첫 묶음에서 멈춘다.
    // 문서 임베딩 기다림이 120초 상수라 "답 없이 멈춤"은 "요청을 읽고 답 없이 끊음"으로 낸다. 둘 다 같은 Transport 오류 길이다.
    let gone: Vec<i64> = (0..3)
        .map(|i| {
            c.capture(
                &json!([task(&format!("서버 없음 {i}"), &today)]),
                &format!("gone-{i}"),
                Opt { text: Some(&format!("서버 없음 {i}")), ..O },
            )
            .unwrap()["document_id"]
                .as_i64()
                .unwrap()
        })
        .collect();
    let refused = raw_models(1, |_, _| json_bytes(&ready()));
    let asked: Arc<Mutex<Vec<usize>>> = Arc::default();
    let a2 = asked.clone();
    let silent = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &ready()));
        }
        a2.lock().unwrap().push(texts_of(r).len());
        None
    });
    let mut gone_logs = Vec::new();
    for url in [format!("http://127.0.0.1:{refused}"), silent.url()] {
        let l = fresh_log();
        let api = start_api(&conf(&tmp, "e8.toml", Some(&url), &[]), Some(&db.name), &menv, &l);
        wait_log(&l, "임베딩 보류");
        std::thread::sleep(Duration::from_millis(300));
        gone_logs.push(fill_lines(&log_of(&l)));
        drop(api);
    }
    drop(silent);
    let plain = start_api(&conf(&tmp, "e8-plain.toml", None, &[]), Some(&db.name), &me, &fresh_log());
    let left = missing(&plain);
    drop(plain);
    let empty: Vec<i64> = gone
        .iter()
        .copied()
        .filter(|d| c.scalar(&format!("select count(*) from search.embeddings where document_id = {d}")) == "0")
        .collect();
    ck.check_d(
        "E8 모델 서버가 연결을 거절하거나 답 없이 멈추면 채우기는 첫 묶음에서 `임베딩 보류 빈 벡터 채우기 멈춤` 한 줄만 남기고 멈추며, 남은 원문은 그대로 빠진 채다",
        gone_logs == vec![vec!["임베딩 보류 빈 벡터 채우기 멈춤".to_owned()]; 2] && *asked.lock().unwrap() == [3] && empty == gone && left == 3,
        format!("{gone_logs:?} {:?} {empty:?} {left}", asked.lock().unwrap()),
    );
}

/// E9: /health 의 embed_missing 셈 기억.
/// 셈과 시계를 바꿔 끼울 수 없어, 센 뒤 DB 에 빠진 원문을 더해 다음 답이 옛 수인지(셈 한 번) 새 수인지(다시 셈)로 본다. 60초는 실제로 기다린다.
#[test]
fn core_db_health() {
    let mut ck = Checks::new("core_db_health");
    let db = TestDb::migrated("core_db_health");
    let c = Core::new(&db);
    let tmp = Tmp::new("core-db-health");
    let host = host_env();
    let menv = [("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")];
    let today = today();
    let mut n = 0;
    let mut add = || {
        n += 1;
        c.capture(&json!([task(&format!("셈 {n}"), &today)]), &format!("count-{n}"), Opt { text: Some(&format!("셈 원문 {n}")), ..O })
            .unwrap();
    };
    for _ in 0..3 {
        add();
    }
    let open: Arc<(Mutex<bool>, Condvar)> = Arc::default();
    let o2 = open.clone();
    let models = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(Reply::json(200, &ready()));
        }
        let (m, cv) = &*o2;
        let _ = cv.wait_timeout_while(m.lock().unwrap(), Duration::from_secs(20), |o| !*o).unwrap();
        Some(Reply::json(200, &vectors_of(&texts_of(r), |_, _| Value::Array(vec![json!(0.4); 1024]))))
    });
    let l = tmp.join("api.log");
    let api = start_api(&conf(&tmp, "health.toml", Some(&models.url()), &[]), Some(&db.name), &menv, &l);
    let missing = || api.get("/health").1["embed_missing"].as_i64().unwrap_or(-1);
    let first = missing();
    add();
    let twice = [first, missing()];
    {
        let (m, cv) = &*open;
        *m.lock().unwrap() = true;
        cv.notify_all();
    }
    wait_log(&l, "빈 벡터 채움");
    let after_fill = missing();
    let counted_at = Instant::now();
    add();
    let cached = missing();
    std::thread::sleep(Duration::from_secs(61).saturating_sub(counted_at.elapsed()));
    let after_minute = missing();
    drop(api);
    drop(models);
    ck.check_d(
        "E9 /health 의 embed_missing 은 60초 안에 두 번 불러도 한 번만 세고, 채우기가 묶음을 넣으면 다음 /health 가 새 수를 보이며, 60초가 지나면 다시 센다",
        twice == [3, 3] && after_fill == 1 && cached == 1 && after_minute == 2 && fill_lines(&log_of(&l)) == ["빈 벡터 채움 3 건너뜀 0"],
        format!("{twice:?} {after_fill} {cached} {after_minute} {:?}", fill_lines(&log_of(&l))),
    );
}

/// 틀 없는 노트의 제목은 본문 첫 줄 「# 제목」이다(2026-12-07). 본문을 고치면 제목이, 제목을 고치면 본문 첫 줄이 따라간다.
#[test]
fn core_db_title_line() {
    let mut ck = Checks::new("core_db");
    let db = TestDb::migrated("core_db_title");
    let c = Core::new(&db);
    let at0 = kst(D0, "09:00");
    let item = |id: i64| c.call(&format!("select core.item({id})"));

    let n1 =
        one(&c, json!([{"kind": "note", "title": "클로드 스킬 통합 관리", "body": "# 스킬 사용법 (봇 포함)\n\n본문"}]), "t1", at(&at0));
    ck.check_d("H1 제목과 첫 # 줄이 다르게 오면 첫 줄을 제목으로", n1["title"] == json!("스킬 사용법 (봇 포함)"), &n1["title"]);

    let n2 = one(&c, json!([{"kind": "note", "body": "#  본문만 #\n둘째 줄"}]), "t2", at(&at0));
    ck.check_d("H2 제목 없이 본문만 와도 첫 # 줄이 제목, 닫는 #는 뺌", n2["title"] == json!("본문만"), &n2["title"]);

    let n3 = one(&c, json!([{"kind": "note", "title": "그냥 제목", "body": "## 둘째 크기\n#태그"}]), "t3", at(&at0));
    ck.check_d("H3 첫 줄이 # 하나+빈칸이 아니면 제목은 따로", n3["title"] == json!("그냥 제목"), &n3["title"]);
    let rej = c.capture(&json!([{"kind": "note", "body": "제목 줄 없음"}]), "t3b", at(&at0));
    ck.check("H3b 제목도 # 줄도 없으면 예전처럼 거절", rej.is_err());

    let (i1, t1) = (id(&n1), kst(D0, "10:00"));
    let r = upd(&c, i1, 1, json!({"body": "# 고친 제목\n\n본문"}), at(&t1));
    ck.check_d("U1 본문 첫 줄을 고치면 제목도 바뀜", r["item"]["title"] == json!("고친 제목"), &r["item"]);

    let t2 = kst(D0, "11:00");
    let r = upd(&c, i1, 2, json!({"title": "제목 칸에서 고침"}), at(&t2));
    ck.check_d(
        "U2 제목만 고치면 본문 첫 줄이 따라 바뀌고 나머지 줄은 그대로",
        r["item"]["title"] == json!("제목 칸에서 고침") && r["item"]["body"] == json!("# 제목 칸에서 고침\n\n본문"),
        &r["item"],
    );

    let t3 = kst(D0, "12:00");
    let r = upd(&c, i1, 3, json!({"title": "둘 다", "body": "# 본문이 이김\n끝"}), at(&t3));
    ck.check_d(
        "U3 제목과 본문이 같이 오면 본문 첫 줄을 따르고 superseded 에 title",
        r["item"]["title"] == json!("본문이 이김") && r["superseded"] == json!(["title"]),
        &r,
    );

    let i3 = id(&n3);
    let r = upd(&c, i3, 1, json!({"title": "따로 제목"}), at(&t1));
    ck.check_d(
        "U4 # 줄 없는 본문은 제목만 바뀌고 본문은 그대로",
        r["item"]["title"] == json!("따로 제목") && r["item"]["body"] == json!("## 둘째 크기\n#태그"),
        &r["item"],
    );

    let r = upd(&c, i3, 2, json!({"body": "# 이제 첫 줄 제목\n본문"}), at(&t2));
    ck.check_d("U5 나중에 # 줄을 넣으면 그때부터 제목이 따라감", r["item"]["title"] == json!("이제 첫 줄 제목"), &r["item"]);

    let i2 = id(&n2);
    let r = upd(&c, i2, 1, json!({"title": "줄\n바꿈"}), at(&t1));
    ck.check_d(
        "U6 제목의 줄바꿈은 빈칸이 되어 본문 첫 줄 하나로 남음",
        r["item"]["title"] == json!("줄 바꿈") && r["item"]["body"] == json!("# 줄 바꿈\n둘째 줄"),
        &r["item"],
    );

    let tk = one(&c, json!([{"kind": "task", "title": "할 일 제목", "day": D0, "body": "# 다른 줄"}]), "t4", at(&at0));
    ck.check_d("K1 할 일은 본문 # 줄과 상관없음", tk["title"] == json!("할 일 제목"), &tk["title"]);

    let jn = one(&c, json!([{"kind": "note", "title": "작업 기록", "tags": ["작업일지"], "body": "# 다른 줄\n글"}]), "t6", at(&at0));
    let r = upd(&c, id(&jn), 1, json!({"body": "# 또 다른 줄\n글"}), at(&t1));
    ck.check_d(
        "K4 작업일지 노트는 제목을 본문 첫 줄로 바꾸지 않음",
        jn["title"] == json!("작업 기록") && r["item"]["title"] == json!("작업 기록"),
        &r["item"],
    );

    // 틀 있는 노트(원고 글 등)는 제외한다. 노트 틀을 하나 만들어 본다
    c.scalar(&format!(
        "select core.put_type({}, {}, 'admin', '시험 노트 틀', 'note', '{{}}', '[]', '[]', null)::text",
        lit_str(&c.host),
        c.epoch
    ));
    let typed = one(&c, json!([{"kind": "note", "type": "시험 노트 틀", "title": "장면 이름", "body": "# 장 제목\n글"}]), "t5", at(&at0));
    ck.check_d("K2 틀 있는 노트는 제목을 바꾸지 않음", typed["title"] == json!("장면 이름"), &typed["title"]);
    let r = upd(&c, id(&typed), 1, json!({"title": "새 장면 이름"}), at(&t1));
    ck.check_d("K3 틀 있는 노트의 제목 고치기는 본문을 건드리지 않음", r["item"]["body"] == json!("# 장 제목\n글"), &r["item"]);

    ck.check_d("V1 노트 판 기록의 본문은 고친 본문", item(i1)["version"] == json!(4), &item(i1)["version"]);
}
