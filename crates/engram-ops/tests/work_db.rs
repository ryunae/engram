//! 작업판 규칙. 시험 DB(`rt_work_db_*`, 옛 판 `rt_work_db_old_*`)만 쓴다.
//!
//! W0: 번호가 같은 파일을 받는 `apply` 는 `engram-migrate` 안에 있어,
//! 번호가 같은 두 파일을 둔 모듈 폴더(`--module --module-dir`)로 실행 파일을 돌린다. 코어와 모듈은 같은 `apply` 를 지난다.
//! W15·W16: 앞 번호까지만 올리기는 `common::migrate_upto` 다.
//! W50: 스레드 여섯에서 같은 세션의 명령을 겹쳐 보낸다. 부를 때마다 새 연결이다.

mod common;

use std::collections::BTreeSet;
use std::process::Command;

use common::*;
use engram_core::pg::{PgFail, lit_opt, lit_str};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

/// 작업 명령을 보내는 이름표와 세션. `owner` 는 post·done·release 의 마지막 인자다.
#[derive(Clone, Copy)]
struct By {
    actor: &'static str,
    session: &'static str,
    owner: bool,
}

const ME: By = By { actor: "mybot", session: "s1", owner: false };
const CODEX: By = By { actor: "codex", session: "c1", owner: false };
const OWNER: By = By { actor: "user", session: "", owner: true };

const fn by(actor: &'static str, session: &'static str) -> By {
    By { actor, session, owner: false }
}

/// 값을 SQL 글로: 사전·목록은 jsonb, null 은 null, 참·수는 그대로, 글자는 lit.
fn sql(v: &Value) -> String {
    match v {
        Value::Object(_) | Value::Array(_) => format!("{}::jsonb", lit_str(&v.to_string())),
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => lit_str(s),
    }
}

fn work(c: &Core, name: &str, b: By, args: &[Value]) -> R {
    let args: Vec<String> = args.iter().map(sql).collect();
    c.try_call(&format!(
        "select core.work_{name}({}, {}, {}, {}, {})",
        lit_str(&c.host),
        c.epoch,
        lit_str(b.actor),
        lit_str(b.session),
        args.join(", ")
    ))
}

fn claim_x(c: &Core, it: &Value, b: By, ttl: Value, force: bool, text: Value) -> R {
    work(c, "claim", b, &[it["id"].clone(), ttl, json!(force), Value::Null, text])
}

fn claim(c: &Core, it: &Value, b: By) -> R {
    claim_x(c, it, b, Value::Null, false, Value::Null)
}

fn post_k(c: &Core, it: &Value, fields: Value, text: &str, b: By, key: Value) -> R {
    work(c, "post", b, &[it["id"].clone(), fields, key, json!(text), json!(b.owner)])
}

fn post(c: &Core, it: &Value, fields: Value, b: By) -> R {
    post_k(c, it, fields, "기록", b, Value::Null)
}

fn finish(c: &Core, it: &Value, evidence: &str, b: By) -> R {
    work(c, "done", b, &[it["id"].clone(), json!(evidence), Value::Null, Value::Null, json!(b.owner)])
}

fn release(c: &Core, it: &Value, b: By, text: Value) -> R {
    work(c, "release", b, &[it["id"].clone(), Value::Null, text, json!(b.owner)])
}

fn touch(c: &Core, b: By, ttl: Value, end: bool) -> R {
    work(c, "touch", b, &[ttl, json!(end)])
}

fn info(c: &Core, it: &Value) -> Value {
    c.call(&format!("select to_jsonb(t) from core.work_tasks(array[{}]::bigint[]) t", it["id"]))
}

fn claims(c: &Core, it: &Value) -> Value {
    c.rows(&format!("select actor, session, until, claimed_at, ttl_seconds from core.claims where item_id = {}", it["id"]))
}

fn expire(c: &Core, it: &Value) {
    c.run(&format!("update core.claims set until = now() - interval '1 minute' where item_id = {};", it["id"])).unwrap();
}

fn journal(c: &Core, it: &Value) -> Value {
    c.call(&format!("select core.item_journal({})", it["id"]))
}

fn rj(r: R) -> Option<String> {
    reject(r)
}

fn is(r: Option<String>, code: &str) -> bool {
    r.as_deref() == Some(code)
}

fn sorted(mut v: Vec<i64>) -> Vec<i64> {
    v.sort();
    v
}

fn set(v: &Value) -> BTreeSet<i64> {
    ids(v).into_iter().collect()
}

/// W0. 번호가 같은 두 파일을 둔 모듈 폴더. 2 로 멈추고 원장도 표도 남지 않는다.
fn twin_numbers_stop_before_anything_runs(db: &TestDb) -> (bool, String) {
    let tmp = Tmp::new("work-twin");
    std::fs::write(tmp.join("034_tags.sql"), "create table public.twin_tags (id int);\n").unwrap();
    std::fs::write(tmp.join("034_work_board.sql"), "create table public.twin_board (id int);\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_engram-migrate"))
        .args([
            "--config",
            &base().path.to_string_lossy(),
            "--db",
            &db.name,
            "--module",
            "twin",
            "--module-dir",
            &tmp.path().to_string_lossy(),
        ])
        .output()
        .unwrap();
    let said = stdout(&out);
    let nothing = db.scalar("select count(*) = 0 and to_regclass('public.twin_tags') is null and to_regclass('public.twin_board') is null from public.module_migrations").unwrap();
    (out.status.code() == Some(2) && said.contains("멈춤: 번호가 같은 마이그레이션이 있음: [34]") && nothing == "t", said)
}

#[test]
fn work_db() {
    let mut ck = Checks::new("work_db");
    let db = TestDb::migrated("work_db");
    let (twin, said) = twin_numbers_stop_before_anything_runs(&db);
    ck.check_d("W0 같은 번호의 마이그레이션은 아무것도 적용하지 않고 멈춘다", twin, said.trim());
    let c = Core::new(&db);
    let (host, epoch) = (c.host.clone(), c.epoch);
    let cap = |items: Value, key: &str, o: Opt| c.capture(&items, key, o);
    let one = |items: Value, key: &str| cap(items, key, O).unwrap()["items"][0].clone();
    let upd = |it: &Value, v: i64, ch: Value, o: Opt| c.update(id(it), v, &ch, o);
    let as_ = |actor: &'static str| Opt { actor, ..O };
    let props = |it: &Value| c.call(&format!("select core.item({})", it["id"]))["props"].clone();
    c.seed_projects(&["A", "B"]);

    let [t1, t2, t3] = ["t1", "t2", "t3"].map(|n| one(json!([task(n, json!({"project": "A"}))]), n));
    let link_k = |f: &Value, t: &Value, kind: &str| -> Result<String, PgFail> {
        c.db.scalar(&format!(
            "select core.add_link({}, {epoch}, 'mybot', {}, {}, {}, '{{}}', null)",
            lit_str(&host),
            f["id"],
            t["id"],
            lit_str(kind)
        ))
    };
    let link = |f: &Value, t: &Value| link_k(f, t, "depends_on");
    link(&t1, &t2).unwrap();
    link(&t2, &t3).unwrap();
    ck.check("W1 고리는 거절", is(reject(link(&t3, &t1)), "link_cycle"));
    let n = one(json!([{"kind": "note", "title": "n", "project": "A"}]), "n1");
    ck.check("W2 노트는 선후가 아니다", is(reject(link(&n, &t1)), "invalid_link"));
    let d = upd(&t1, t1["version"].as_i64().unwrap(), json!({"props": {"repo": "o/n", "pr": "https://x.test/1"}}), O).unwrap();
    ck.check("W3 틀 없는 할 일도 작업 칸을 받는다", d["item"]["props"]["repo"] == "o/n");
    ck.check("W4 없는 칸은 거절", is(rj(upd(&t1, 2, json!({"props": {"nope": "x"}}), O)), "invalid_props"));
    ck.check("W5 pr 은 주소만", is(rj(upd(&t1, 2, json!({"props": {"pr": "PR 12"}}), O)), "invalid_props"));

    let put = |name: &str, props: Value, ver: Option<i64>| {
        c.scalar(&format!(
            "select core.put_type({}, {epoch}, 'mybot', {}, 'task', null, '[]', {}::jsonb, {})",
            lit_str(&host),
            lit_str(name),
            lit_str(&props.to_string()),
            ver.map_or("null".to_owned(), |v| v.to_string())
        ))
    };
    put("심부름", json!([{"name": "장소", "format": "text"}]), None);
    let typed =
        one(json!([task("틀 있는 일", json!({"project": "A", "type": "심부름", "props": {"장소": "역", "repo": "o/n"}}))]), "typed");
    ck.check_d("W6 틀 있는 할 일은 두 틀을 합쳐 받는다", props(&typed) == json!({"장소": "역", "repo": "o/n"}), props(&typed));
    ck.check(
        "W7 틀을 다시 올려도 작업 칸 때문에 막히지 않는다",
        put("심부름", json!([{"name": "장소", "format": "text"}, {"name": "비용", "format": "number"}]), Some(1)) == "2",
    );
    put("코드", json!([{"name": "pr", "format": "text"}]), None);
    let own = one(json!([task("틀이 pr 을 정의", json!({"project": "A", "type": "코드", "props": {"pr": "PR 12"}}))]), "own");
    ck.check_d("W8 틀이 같은 이름을 정의하면 그 틀을 따른다", props(&own) == json!({"pr": "PR 12"}), props(&own));
    let cased = upd(&t2, 1, json!({"props": {"repo": "Alice/Engram"}}), O).unwrap();
    ck.check_d("W9a repo 는 소문자로 맞춘다", cased["item"]["props"]["repo"] == "alice/engram", &cased["item"]["props"]);
    ck.check(
        "W9b repo 는 owner/name 모양만 받는다",
        is(rj(upd(&t2, 2, json!({"props": {"repo": "https://github.com/o/n"}}), O)), "invalid_props"),
    );
    ck.check(
        "W9 노트는 작업 칸을 받지 않는다",
        is(rj(cap(json!([{"kind": "note", "title": "x", "props": {"repo": "o/n"}}]), "n2", O)), "invalid_props"),
    );

    let t = one(json!([task("맡기", json!({"project": "A"}))]), "w10");
    upd(&t, 1, json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    let got = c.rows(&format!("select actor, session from core.claims where item_id = {}", t["id"]));
    ck.check_d("W10 기존 맡기는 세션 없는 잡기다", got == json!([{"actor": "mybot", "session": ""}]), &got);
    ck.check("W11 살아 있으면 남이 못 맡는다", is(rj(upd(&t, 2, json!({"assignee": "codex"}), as_("codex"))), "claimed"));
    expire(&c, &t);
    let moved = upd(&t, 2, json!({"assignee": "codex"}), as_("codex")).unwrap();
    ck.check("W12 만료되면 넘겨받는다", moved["item"]["assignee"] == "codex");
    upd(&t, 3, json!({"status": "done"}), as_("codex")).unwrap();
    let n_claims = |it: &Value| c.scalar(&format!("select count(*) from core.claims where item_id = {}", it["id"]));
    ck.check("W13 끝나면 잡기 줄이 없다", n_claims(&t) == "0");

    let u = one(json!([task("내려놓기", json!({"project": "A"}))]), "w14");
    upd(&u, 1, json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    upd(&u, 2, json!({"assignee": ""}), as_("mybot")).unwrap();
    ck.check("W14 내려놓으면 잡기 줄이 없다", n_claims(&u) == "0");

    for (args, want) in [
        (json!(["done", "", "", false, false]), "done"),
        (json!(["cancelled", "", "", false, true]), "cancelled"),
        (json!(["blocked", "", "x", true, false]), "blocked"),
        (json!(["todo", "u", "x", true, false]), "doing"),
        (json!(["todo", "u", "x", false, false]), "review"),
        (json!(["todo", "", "x", false, false]), "expired"),
        (json!(["todo", "", "", false, true]), "waiting"),
        (json!(["todo", "", "", false, false]), "ready"),
    ] {
        let args: Vec<String> = args.as_array().unwrap().iter().map(sql).collect();
        let got = c.scalar(&format!("select core.work_stage({})", args.join(", ")));
        ck.check_d(format!("W20 단계 {want}"), got == want, got);
    }

    c.seed_projects(&["C", "D", "E"]);
    let pid = |name: &str| c.call(&format!("select core.resolve_project({})", lit_str(name)))["id"].as_i64().unwrap();
    let view = |name: &str| c.call(&format!("select core.work_view({}, null)", pid(name)));
    let row = |v: &Value, it: &Value| {
        v["items"].as_array().unwrap().iter().find(|r| r["id"] == it["id"]).cloned().unwrap_or_else(|| panic!("StopIteration {}", it["id"]))
    };
    let [before, after] = ["앞", "뒤"].map(|n| one(json!([task(n, json!({"project": "C"}))]), &format!("c-{n}")));
    link(&after, &before).unwrap();
    ck.check(
        "W21a 안 끝난 선행이 있으면 대기",
        row(&view("C"), &after)["stage"] == "waiting" && row(&view("C"), &after)["waiting"] == json!([before["id"]]),
    );
    upd(&before, 1, json!({"status": "cancelled"}), O).unwrap();
    ck.check_d("W21 취소된 선행은 풀린 것이다", row(&view("C"), &after)["stage"] == "ready", row(&view("C"), &after));

    let (far, near) = (
        one(json!([task("다른 프로젝트 선행", json!({"project": "D"}))]), "far"),
        one(json!([task("이쪽", json!({"project": "C"}))]), "near"),
    );
    link(&near, &far).unwrap();
    let v = view("C");
    ck.check_d(
        "W22 다른 프로젝트 선행은 outside 에 나오고 대기다",
        ids(&v["outside"]).contains(&id(&far)) && row(&v, &near)["stage"] == "waiting",
        &v["outside"],
    );
    c.run(&format!("select kb.set_purge_open({}, {epoch}, true);", lit_str(&host))).unwrap();
    c.scalar(&format!("select core.purge_item({}, {epoch}, 'mybot', {}, false, null, '시험', true)", lit_str(&host), far["id"]));
    ck.check_d("W23 선행을 지우면 뒤의 일은 할 수 있다", row(&view("C"), &near)["stage"] == "ready", row(&view("C"), &near));

    let many: Vec<Value> = (0..301).map(|i| task(&format!("많은 {i}"), json!({"project": "E"}))).collect();
    let many = cap(Value::Array(many), "many", O).unwrap()["items"].clone();
    upd(&many[0], 1, json!({"status": "done"}), O).unwrap();
    let v = view("E");
    let items = v["items"].as_array().unwrap();
    ck.check_d(
        "W24 301개면 300개와 나머지 수, 열린 일이 먼저다",
        items.len() == 300 && v["more"] == 1 && items.last().unwrap()["status"] == "todo" && !ids(&v["items"]).contains(&id(&many[0])),
        format!("({}, {})", items.len(), v["more"]),
    );

    c.seed_projects(&["F"]);
    let start = |actor: &str, session: &str, repo: Option<&str>| {
        c.call(&format!("select core.work_start({}, {}, {}, 8)", lit_str(actor), lit_str(session), lit_opt(repo)))
    };
    let srt = |rows: &Value| sorted(ids(rows));
    let mk = |n: &str, props: Value| {
        let kw = if props.as_object().unwrap().is_empty() { json!({"project": "F"}) } else { json!({"project": "F", "props": props}) };
        one(json!([task(n, kw)]), &format!("f-{n}"))
    };
    let here = mk("여기", json!({"repo": "o/w25"}));
    mk("저기", json!({"repo": "o/w25x"}));
    let mine_for = mk("내 지정", json!({"for": "mybot"}));
    mk("남 지정", json!({"repo": "o/w25", "for": "codex"}));
    mk("사람 할 일", json!({}));
    let s = start("mybot", "s1", Some("o/w25"));
    ck.check_d(
        "W25 ready 는 이 저장소 일과 나에게 지정된 일뿐이다",
        srt(&s["ready"]) == sorted(vec![id(&here), id(&mine_for)]),
        format!("{:?}", srt(&s["ready"])),
    );
    ck.check_d("W25a 지정된 일은 assigned 에 있다", srt(&s["assigned"]) == [id(&mine_for)], format!("{:?}", srt(&s["assigned"])));
    let held = mk("잡은 일", json!({"repo": "o/w25x"}));
    upd(&held, 1, json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    let mine = srt(&start("mybot", "s1", Some("o/w25"))["mine"]);
    ck.check_d("W25b 다른 저장소의 내 일은 안 보인다", mine.is_empty(), format!("{mine:?}"));
    ck.check("W25c 그 저장소에서는 내 일이다", srt(&start("mybot", "s1", Some("o/w25x"))["mine"]) == [id(&held)]);
    let empty = start("nobody", "", None);
    ck.check_d("W25d 저장소도 지정도 없으면 비어 있다", !empty.as_object().unwrap().values().any(truthy), &empty);
    expire(&c, &held);
    let got = start("codex", "s2", Some("o/w25x"))["ready"].clone();
    let stages: Vec<&Value> = got.as_array().unwrap().iter().filter(|r| r["id"] == held["id"]).map(|r| &r["stage"]).collect();
    ck.check_d("W25e 만료된 일은 다른 봇에게 할 수 있는 일로 보이고 단계는 만료다", stages == [&json!("expired")], &got);
    let gate = mk("안 끝난 앞일", json!({"repo": "o/w25y"}));
    let late = mk("앞일을 기다리는 만료", json!({"repo": "o/w25y"}));
    upd(&late, 1, json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    link(&late, &gate).unwrap();
    expire(&c, &late);
    ck.check("W25f 잡을 수 없는 만료 일은 권하지 않는다", !srt(&start("codex", "s2", Some("o/w25y"))["ready"]).contains(&id(&late)));
    let wait = mk("담당 없는 검토 일", json!({"repo": "o/w25q", "pr": "https://x.test/4"}));
    ck.check("W25g 이 저장소의 검토는 담당이 없어도 확인 대기다", srt(&start("mybot", "s1", Some("o/w25q"))["check"]) == [id(&wait)]);
    let note = |n: &str, tags: Value| one(json!([{"kind": "note", "title": n, "project": "F", "tags": tags}]), &format!("fn-{n}"));
    let known = note("알아 둘 것", json!(["지식"]));
    note("그냥 메모", json!([]));
    let gone = note("버린 지식", json!(["지식"]));
    upd(&gone, 1, json!({"status": "cancelled"}), O).unwrap();
    let notes = start("mybot", "s1", Some("o/w25"))["notes"].clone();
    ck.check_d(
        "W25h 이 저장소 프로젝트의 살아 있는 지식 노트 제목이 온다",
        notes == json!([{"id": known["id"], "title": "알아 둘 것", "days": 0}]),
        &notes,
    );
    let none = start("mybot", "s1", Some("o/없는"))["notes"].clone();
    ck.check_d("W25i 일이 없는 저장소에는 노트가 없다", none == json!([]), &none);
    let newer: Vec<Value> = (0..12).map(|i| note(&format!("지식 {i}"), json!(["지식"]))).collect();
    let notes = start("mybot", "s1", Some("o/w25"))["notes"].clone();
    ck.check_d("W25j 최근 12개까지, 번호 순이다", ids(&notes) == ids(&json!(newer)), &notes);
    let old_at = |n: &str| {
        let kw = json!({"project": "F", "props": {"repo": "o/w25s"}});
        cap(json!([task(n, kw)]), &format!("s-{n}"), at("2026-03-10T09:00:00+09:00")).unwrap()["items"][0].clone()
    };
    let (still, moved, closed) = (old_at("오래 멈춘 일"), old_at("글을 남긴 옛 일"), old_at("닫은 옛 일"));
    upd(&closed, 1, json!({"status": "done"}), at("2026-03-11T09:00:00+09:00")).unwrap();
    claim(&c, &moved, by("mybot", "s1")).unwrap();
    post(&c, &moved, json!({}), by("mybot", "s1")).unwrap();
    mk("새 일", json!({"repo": "o/w25s"}));
    let stale = start("mybot", "s1", Some("o/w25s"))["stale"].clone();
    ck.check_d(
        "W25k 14일 넘게 안 움직인 열린 일만 센다(닫은 일, 글을 남긴 일, 새 일은 빼고). 일은 그대로 열려 있다",
        stale == 1 && info(&c, &still)["status"] == "todo",
        &stale,
    );
    let redo = mk("재작업", json!({"repo": "o/w25z"}));
    upd(&redo, 1, json!({"assignee": "mybot", "props": {"repo": "o/w25z", "pr": "https://x.test/2"}}), as_("mybot")).unwrap();
    expire(&c, &redo);
    ck.check("W28 재작업이 기한을 넘기면 검토가 아니라 만료다", info(&c, &redo)["stage"] == "expired");

    let now = || c.call("select core.work_now('user')");
    c.seed_projects(&["G"]);
    let g = |n: &str| one(json!([task(n, json!({"project": "G"}))]), &format!("g-{n}"));
    let [live, stuck, review, lapsed, quiet, proved, nobody] = ["살아", "막힘", "검토", "만료", "증거없음", "증거있음", "담당없음"].map(g);
    let old = cap(json!([task("옛일", json!({"project": "G"}))]), "g-옛일", at("2026-03-10T09:00:00+09:00")).unwrap()["items"][0].clone();
    for t in [&live, &stuck, &review, &lapsed, &quiet, &proved, &old] {
        upd(t, 1, json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    }
    upd(&stuck, 2, json!({"status": "blocked"}), as_("mybot")).unwrap();
    upd(&review, 2, json!({"props": {"pr": "https://x.test/9"}}), as_("mybot")).unwrap();
    c.run(&format!("delete from core.claims where item_id in ({}, {});", review["id"], lapsed["id"])).unwrap();
    upd(&quiet, 2, json!({"status": "done"}), as_("mybot")).unwrap();
    upd(&proved, 2, json!({"props": {"evidence": "시험 통과"}}), as_("mybot")).unwrap();
    upd(&proved, 3, json!({"status": "done"}), as_("mybot")).unwrap();
    upd(&nobody, 1, json!({"status": "done"}), O).unwrap();
    upd(&old, 2, json!({"status": "done"}), Opt { at: Some("2026-03-12T09:00:00+09:00"), actor: "mybot", ..O }).unwrap();
    let got = now();
    let seen = set(&got["check"]);
    let mine_ids = BTreeSet::from([id(&stuck), id(&review), id(&lapsed), id(&quiet)]);
    ck.check_d(
        "W26 확인 필요는 담당 있는 막힘, 검토, 만료, 14일 안 증거 없는 완료뿐이다",
        mine_ids.is_subset(&seen) && [&live, &proved, &nobody, &old].iter().all(|t| !seen.contains(&id(t))),
        format!("{seen:?}"),
    );
    let (by_user, by_word) = (g("사용자가 닫음"), g("사용자 말로 닫음"));
    for t in [&by_user, &by_word] {
        upd(t, 1, json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    }
    upd(&by_user, 2, json!({"status": "done"}), as_("user")).unwrap();
    upd(&by_word, 2, json!({"status": "done"}), Opt { key: Some("닫아"), text: Some("이건 끝났어, 닫아"), ..as_("mybot") }).unwrap();
    let seen = set(&now()["check"]);
    ck.check_d(
        "W26d 사람이 닫은 완료(소유자 이름표, 사용자 말이 붙은 바꿈)는 증거 없어도 안 뜬다. 봇 혼자 닫은 것만 뜬다",
        seen.contains(&id(&quiet)) && !seen.contains(&id(&by_user)) && !seen.contains(&id(&by_word)),
        format!("{seen:?}"),
    );
    let loose = g("담당 없는 검토");
    upd(&loose, 1, json!({"props": {"pr": "https://x.test/3"}}), O).unwrap();
    ck.check("W26b 담당 없는 검토도 확인 필요에 뜬다", set(&now()["check"]).contains(&id(&loose)));
    let (plain, noted) = (g("사람이 막은 일"), g("봇이 막힌 일"));
    upd(&plain, 1, json!({"status": "blocked"}), O).unwrap();
    upd(&noted, 1, json!({"status": "blocked", "props": {"blocked_on": "키가 없다"}}), O).unwrap();
    let seen = set(&now()["check"]);
    ck.check_d(
        "W26c 담당도 이유도 없는 막힘은 사람 일이라 안 뜬다",
        !seen.contains(&id(&plain)) && seen.contains(&id(&noted)),
        format!("{seen:?}"),
    );
    let doing = set(&got["now"]);
    ck.check("W26a 지금 하는 일은 살아 있는 잡기다", doing.contains(&id(&live)) && !doing.contains(&id(&lapsed)));

    let (said, silent) = (g("글 남긴 일"), g("글 없는 일"));
    for t in [&said, &silent] {
        upd(t, 1, json!({"assignee": "mybot"}), as_("mybot")).unwrap();
        c.run(&format!("update core.claims set session = 'u1', claimed_at = now() - interval '1 hour' where item_id = {};", t["id"]))
            .unwrap();
    }
    one(json!([{"kind": "note", "title": "썼다", "body": format!("[[#{}]]", said["id"]), "tags": ["작업일지"], "project": "G"}]), "said");
    let got = c.call("select core.work_unsaid('mybot', 'u1')");
    ck.check_d("W27 잡은 뒤 글이 없는 일만 낸다", ids(&got) == [id(&silent)], &got);

    c.seed_projects(&["H"]);
    let h = |n: &str, kw: Value| one(json!([task(n, with(&json!({"project": "H"}), kw))]), &format!("h-{n}"));
    let h0 = |n: &str| h(n, json!({}));

    let (first, second) = (h0("앞일"), h0("뒷일"));
    link(&second, &first).unwrap();
    ck.check(
        "W30 선행이 안 끝나면 waiting 이고 아무것도 안 바뀐다",
        is(rj(claim(&c, &second, ME)), "waiting") && info(&c, &second)["version"] == 1 && claims(&c, &second) == json!([]),
    );
    let a1 = claim(&c, &first, ME).unwrap();
    let was = claims(&c, &first);
    ck.check("W31 같은 이름표 다른 세션은 claimed", is(rj(claim(&c, &first, by("mybot", "s2"))), "claimed"));
    let again = claim(&c, &first, ME).unwrap();
    ck.check_d(
        "W31a 같은 세션은 다시 잡아도 그대로다",
        again["already"] == true
            && a1["already"] == false
            && claims(&c, &first)[0]["claimed_at"] == was[0]["claimed_at"]
            && info(&c, &first)["version"] == 2,
        &again,
    );
    ck.check("W31b 잡으면 진행이다", info(&c, &first)["stage"] == "doing" && info(&c, &first)["session"] == "s1");

    let kept = h("지정된 일", json!({"props": {"for": "codex"}}));
    ck.check("W32 다른 봇에게 지정된 일은 reserved", is(rj(claim(&c, &kept, ME)), "reserved"));
    claim(&c, &kept, CODEX).unwrap();
    expire(&c, &kept);
    ck.check("W32a 지정된 일은 만료돼도 그 봇 몫이다", is(rj(claim(&c, &kept, ME)), "reserved"));
    let forced = claim_x(&c, &kept, by("user", ""), Value::Null, true, Value::Null).unwrap();
    ck.check("W32b force 는 지정을 넘고 넘겨받은 이름을 남긴다", forced["took_from"] == "codex" && forced["item"]["assignee"] == "user");
    ck.check("W32c force 는 선행을 못 넘는다", is(rj(claim_x(&c, &second, by("user", ""), Value::Null, true, Value::Null)), "waiting"));

    let lost = h0("맡았다 잠긴 일");
    claim_x(&c, &lost, CODEX, Value::Null, false, json!("여기까지 했다")).unwrap();
    expire(&c, &lost);
    let took = claim(&c, &lost, ME).unwrap();
    let body = journal(&c, &lost).as_array().unwrap().last().cloned().unwrap();
    ck.check_d(
        "W33 넘겨받으면 작업일지에 앞 담당이 남는다",
        body["title"].as_str().unwrap_or("").contains("codex") && took["took_from"] == "codex",
        &body,
    );
    let handed = h0("인계 일");
    claim(&c, &handed, CODEX).unwrap();
    release(&c, &handed, CODEX, json!("마지막 인계 글")).unwrap();
    ck.check("W33a 내려놓은 일을 잡으면 답에 마지막 글이 있다", claim(&c, &handed, ME).unwrap()["item"]["last_note"] == "마지막 인계 글");

    let prd = h0("피알 일");
    claim(&c, &prd, ME).unwrap();
    let out = post(&c, &prd, json!({"branch": "claude/x", "pr": "https://x.test/5"}), ME).unwrap();
    ck.check(
        "W34 pr 을 쓰면 잡기 줄이 지워지고 검토다",
        claims(&c, &prd) == json!([]) && info(&c, &prd)["stage"] == "review" && out["item"]["props"]["branch"] == "claude/x",
    );
    claim(&c, &prd, ME).unwrap();
    ck.check("W34a 다시 잡으면 진행이다", info(&c, &prd)["stage"] == "doing");
    post(&c, &prd, json!({"pr": ""}), ME).unwrap();
    let pp = info(&c, &prd)["props"].clone();
    ck.check("W34b pr 을 비우면 칸이 사라진다", pp.get("pr").is_none() && pp["branch"] == "claude/x");

    let blk = h0("막히는 일");
    claim(&c, &blk, ME).unwrap();
    post(&c, &blk, json!({"blocked_on": "키가 없다"}), ME).unwrap();
    ck.check("W35 막힘을 쓰면 blocked 다", info(&c, &blk)["status"] == "blocked" && info(&c, &blk)["props"]["blocked_on"] == "키가 없다");
    ck.check("W35a 막힌 일은 못 잡는다", is(rj(claim(&c, &blk, CODEX)), "blocked"));
    post(&c, &blk, json!({"unblock": true}), ME).unwrap();
    ck.check(
        "W35b 풀면 todo 고 이유가 사라진다",
        info(&c, &blk)["status"] == "todo" && info(&c, &blk)["props"].get("blocked_on").is_none(),
    );
    ck.check("W35c 모르는 칸은 거절", is(rj(post(&c, &blk, json!({"nope": 1}), ME)), "invalid_change"));
    ck.check("W35d 막히지 않은 일에 종류만 쓰면 거절", is(rj(post(&c, &blk, json!({"kind": "hold"}), ME)), "invalid_change"));
    ck.check("W35e 모르는 종류는 거절", is(rj(post(&c, &blk, json!({"blocked_on": "정해 달라", "kind": "later"}), ME)), "invalid_change"));
    post(&c, &blk, json!({"blocked_on": "정해 달라", "kind": "decision"}), ME).unwrap();
    ck.check("W35f 이유와 종류를 함께 쓴다", info(&c, &blk)["status"] == "blocked" && info(&c, &blk)["props"]["kind"] == "decision");
    post(&c, &blk, json!({"kind": "hold"}), ME).unwrap();
    let kp = info(&c, &blk)["props"].clone();
    ck.check("W35g 막힌 일은 종류만 바꿀 수 있다", kp["kind"] == "hold" && kp["blocked_on"] == "정해 달라");
    post(&c, &blk, json!({"blocked_on": "키가 없다"}), ME).unwrap();
    ck.check("W35h 이유만 새로 쓰면 종류는 지워진다", info(&c, &blk)["props"].get("kind").is_none());
    post(&c, &blk, json!({"kind": "hold"}), ME).unwrap();
    ck.check("W35i 풀 때 종류를 같이 주면 거절", is(rj(post(&c, &blk, json!({"unblock": true, "kind": "hold"}), ME)), "invalid_change"));
    post(&c, &blk, json!({"unblock": true}), ME).unwrap();
    let kp = info(&c, &blk)["props"].clone();
    ck.check("W35j 풀면 이유와 종류가 함께 사라진다", kp.get("kind").is_none() && kp.get("blocked_on").is_none());
    ck.check("W35d post 는 글이 필수다", is(rj(post_k(&c, &blk, json!({}), "  ", ME, Value::Null)), "invalid_change"));

    let fin = h0("끝낼 일");
    claim(&c, &fin, ME).unwrap();
    ck.check("W36 빈 증거는 invalid_change", is(rj(finish(&c, &fin, " ", ME)), "invalid_change"));
    finish(&c, &fin, "시험 통과", ME).unwrap();
    let v = info(&c, &fin);
    ck.check("W36a 완료, 증거, 잡기 없음", v["status"] == "done" && v["props"]["evidence"] == "시험 통과" && claims(&c, &fin) == json!([]));
    finish(&c, &fin, "시험 통과", ME).unwrap();
    ck.check("W36b 같은 증거로 다시 보내도 같은 답이다", info(&c, &fin)["version"] == v["version"]);
    ck.check("W36c 다른 증거면 done 으로 거절", is(rj(finish(&c, &fin, "다른 증거", ME)), "done"));
    ck.check("W36d 끝난 일의 칸은 못 바꾼다", is(rj(post(&c, &fin, json!({"branch": "x"}), ME)), "done"));
    ck.check("W36e 끝난 일은 못 잡는다", is(rj(claim_x(&c, &fin, ME, Value::Null, true, Value::Null)), "done"));

    let his = h0("남의 일");
    claim(&c, &his, CODEX).unwrap();
    let three = [rj(post(&c, &his, json!({}), ME)), rj(finish(&c, &his, "시험 통과", ME)), rj(release(&c, &his, ME, Value::Null))];
    ck.check("W37 남의 살아 있는 일에 post, done, release 는 claimed", three.iter().all(|r| is(r.clone(), "claimed")));
    ck.check("W37a 같은 이름표 다른 세션도 claimed", is(rj(post(&c, &his, json!({}), by("codex", "c2"))), "claimed"));
    post(&c, &his, json!({}), OWNER).unwrap();
    release(&c, &his, OWNER, Value::Null).unwrap();
    ck.check("W37b 소유자는 된다", info(&c, &his)["assignee"].is_null() && claims(&c, &his) == json!([]));

    let (long, gone) = (h0("긴 일"), h0("죽은 일"));
    claim_x(&c, &long, ME, json!(86400), false, Value::Null).unwrap();
    ck.check("W38 기한 길이를 고른다", claims(&c, &long)[0]["ttl_seconds"] == 86400);
    let evs = |it: &Value| c.scalar(&format!("select count(*) from core.item_events where item_id = {}", it["id"]));
    let hour_left =
        |it: &Value| c.run(&format!("update core.claims set until = now() + interval '1 hour' where item_id = {};", it["id"])).unwrap();
    let until = |it: &Value| claims(&c, it)[0]["until"].as_str().unwrap().to_owned();
    let long_until = |cmp: &str| c.scalar(&format!("select until {cmp} from core.claims where item_id = {}", long["id"]));
    hour_left(&long);
    let before = (info(&c, &long)["version"].clone(), evs(&long), until(&long));
    let got = touch(&c, ME, Value::Null, false).unwrap();
    ck.check_d(
        "W38a touch 는 기한만 늘리고 기록이 없다",
        got["touched"].as_i64().unwrap_or(0) >= 1
            && (info(&c, &long)["version"].clone(), evs(&long)) == (before.0.clone(), before.1.clone())
            && until(&long) > before.2,
        &got,
    );
    ck.check("W38b 연장은 잡을 때 고른 길이다", long_until("> now() + interval '23 hours'") == "t");
    hour_left(&long);
    post_k(&c, &prd, json!({}), "다른 일 기록", OWNER, Value::Null).unwrap();
    claim(&c, &gone, ME).unwrap();
    ck.check("W38c 작업 명령도 그 세션의 기한을 고른 길이로 늘린다", long_until("> now() + interval '23 hours'") == "t");
    expire(&c, &gone);
    touch(&c, ME, Value::Null, false).unwrap();
    ck.check("W38d 같은 세션이 돌아오면 만료 줄을 되살린다", info(&c, &gone)["stage"] == "doing");
    expire(&c, &gone);
    touch(&c, by("mybot", "s9"), Value::Null, false).unwrap();
    ck.check("W38e 다른 세션의 touch 는 안 늘린다", info(&c, &gone)["stage"] == "expired");
    let none = h0("세션 없는 일");
    claim(&c, &none, by("mybot", "")).unwrap();
    expire(&c, &none);
    touch(&c, by("mybot", ""), Value::Null, false).unwrap();
    ck.check("W38f 빈 세션은 만료 줄을 못 되살린다", info(&c, &none)["stage"] == "expired");
    touch(&c, ME, Value::Null, true).unwrap();
    ck.check("W38g 세션 끝은 기한을 600초 안으로 당긴다", long_until("<= now() + interval '600 seconds'") == "t");
    ck.check(
        "W38h 끝난 뒤 돌아와도 되살린다",
        touch(&c, ME, Value::Null, false).unwrap()["touched"].as_i64().unwrap_or(0) >= 1
            && long_until("> now() + interval '23 hours'") == "t",
    );
    ck.check(
        "W38i ttl 범위 밖은 거절",
        is(rj(claim_x(&c, &h0("범위"), ME, json!(59), false, Value::Null)), "invalid_change")
            && is(rj(touch(&c, ME, json!(259201), false)), "invalid_change"),
    );

    let pj = pid("H");
    let add = |items: Value, key: &str| work(&c, "add", ME, &[items, json!(key), Value::Null]);
    let batch = json!([{"key": "a", "title": "가", "project_id": pj, "repo": "o/h", "ref": "D-1"},
                       {"key": "b", "title": "나", "project_id": pj, "repo": "o/h", "for": "codex", "after": ["a"]},
                       {"key": "c", "title": "다", "project_id": pj, "after": ["b", first["id"]]}]);
    let made = add(batch.clone(), "add-1").unwrap();
    let got: Vec<(String, i64)> =
        made["items"].as_array().unwrap().iter().map(|r| (r["key"].as_str().unwrap().to_owned(), id(r))).collect();
    let of = |k: &str| got.iter().find(|g| g.0 == k).unwrap().1;
    let task_row = |k: &str| c.call(&format!("select to_jsonb(t) from core.work_tasks(array[{}]::bigint[]) t", of(k)));
    let (ra, rb, rc) = (task_row("a"), task_row("b"), task_row("c"));
    ck.check_d(
        "W39 일 여러 개와 선행을 한 번에 만든다",
        rb["deps"] == json!([of("a")])
            && rc["deps"] == json!(sorted(vec![of("b"), id(&first)]))
            && rb["props"] == json!({"repo": "o/h", "for": "codex"})
            && ra["props"]["ref"] == "D-1",
        &rb,
    );
    let again = add(batch, "add-1").unwrap();
    ck.check("W39a 같은 키 재시도는 같은 답이다", again["replayed"] == true && again["items"] == made["items"]);
    let counts = c.counts();
    let cycle = rj(add(
        json!([{"key": "x", "title": "x", "project_id": pj, "after": ["y"]}, {"key": "y", "title": "y", "project_id": pj, "after": ["x"]}]),
        "add-2",
    ));
    ck.check("W39b 고리가 있으면 항목도 원문도 안 남는다", is(cycle, "link_cycle") && c.counts() == counts);
    ck.check(
        "W39c 모르는 after 는 거절",
        is(rj(add(json!([{"key": "x", "title": "x", "project_id": pj, "after": ["없음"]}]), "add-3")), "invalid_change"),
    );
    let hundred: Vec<Value> = (0..101).map(|i| json!({"title": i.to_string(), "project_id": pj})).collect();
    ck.check("W39d 100개를 넘으면 거절", is(rj(add(Value::Array(hundred), "add-4")), "invalid_change"));

    let kept2 = h0("재시도 일");
    claim(&c, &kept2, ME).unwrap();
    post_k(&c, &kept2, json!({"branch": "b1"}), "한 번만", ME, json!("p-1")).unwrap();
    post_k(&c, &kept2, json!({"branch": "b1"}), "한 번만", ME, json!("p-1")).unwrap();
    ck.check("W40 같은 키로 다시 보내도 작업일지는 하나다", journal(&c, &kept2).as_array().unwrap().len() == 1);
    ck.check("W40a 같은 키에 다른 글은 거절", is(rj(post_k(&c, &kept2, json!({}), "다른 글", ME, json!("p-1"))), "source_key_reused"));
    let other_job = h0("다른 재시도 일");
    claim(&c, &other_job, ME).unwrap();
    ck.check(
        "W40b 같은 키로 다른 일을 기록하면 거절",
        is(rj(post_k(&c, &other_job, json!({}), "한 번만", ME, json!("p-1"))), "source_key_reused"),
    );
    ck.check(
        "W40c 같은 키로 다른 연산을 하면 거절",
        is(
            rj(work(&c, "done", ME, &[kept2["id"].clone(), json!("증거"), json!("p-1"), json!("한 번만"), json!(false)])),
            "source_key_reused",
        ),
    );

    let back = h0("다시 열 일");
    claim(&c, &back, CODEX).unwrap();
    post(&c, &back, json!({"pr": "https://x.test/8"}), CODEX).unwrap();
    finish(&c, &back, "시험 통과", CODEX).unwrap();
    let ver = info(&c, &back)["version"].as_i64().unwrap();
    upd(&back, ver, json!({"status": "todo"}), as_("user")).unwrap();
    let v = info(&c, &back);
    ck.check_d("W41 다시 연 일은 만료로 보이고 담당은 남는다", v["stage"] == "expired" && v["assignee"] == "codex", &v);
    ck.check_d("W41a 지난 pr 과 증거는 비운다", v["props"].get("pr").is_none() && v["props"].get("evidence").is_none(), &v["props"]);
    ck.check("W41b 다른 봇이 넘겨받는다", claim(&c, &back, ME).unwrap()["took_from"] == "codex");

    let crowd: Vec<Value> = (0..200).map(|i| task(&format!("겹침 {i}"), json!({"project": "H"}))).collect();
    let crowd = cap(Value::Array(crowd), "crowd", O).unwrap()["items"].as_array().unwrap().clone();
    let all: Vec<String> = crowd.iter().map(|x| x["id"].to_string()).collect();
    c.run(&format!(
        "insert into core.claims (item_id, actor, session, until) select unnest(array[{}]::bigint[]), 'mybot', 'crowd', now() + interval '1 hour';",
        all.join(",")
    ))
    .unwrap();
    let last = crowd.last().unwrap();
    upd(last, 1, json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    c.run(&format!("update core.claims set session = 'crowd' where item_id = {};", last["id"])).unwrap();
    let racer = |f: &(dyn Fn() -> R + Sync)| (0..25).filter_map(|_| f().err()).collect::<Vec<PgFail>>();
    let touching = || touch(&c, by("mybot", "crowd"), Value::Null, false);
    let claiming = || claim(&c, last, by("mybot", "crowd"));
    let errs: Vec<PgFail> = std::thread::scope(|s| {
        let mut jobs = Vec::new();
        for _ in 0..3 {
            jobs.push(s.spawn(|| racer(&touching)));
        }
        for _ in 0..3 {
            jobs.push(s.spawn(|| racer(&claiming)));
        }
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    ck.check_d("W50 같은 세션의 명령이 겹쳐도 교착이 없다", errs.is_empty(), format!("{:?}", &errs[..errs.len().min(2)]));

    let old_db = TestDb::empty("work_db_old");
    let other = CODEX;
    let free = h0("아무도 안 잡은 일");
    let three = [rj(post(&c, &free, json!({}), ME)), rj(finish(&c, &free, "시험 통과", ME)), rj(release(&c, &free, ME, Value::Null))];
    ck.check("W100 잡지 않은 일에 post, done, release 는 not_claimed", three.iter().all(|r| is(r.clone(), "not_claimed")));
    ck.check("W101 소유자는 잡지 않은 일에도 쓴다", rj(post(&c, &free, json!({}), OWNER)).is_none());
    let old = h0("기한 지난 남의 일");
    claim(&c, &old, other).unwrap();
    expire(&c, &old);
    ck.check("W102 기한 지난 남의 일은 not_claimed", is(rj(post(&c, &old, json!({}), ME)), "not_claimed"));
    claim(&c, &old, ME).unwrap();
    ck.check("W103 넘겨받으면 쓴다", rj(post(&c, &old, json!({}), ME)).is_none());
    let mine = h0("기한 지난 내 일");
    claim(&c, &mine, ME).unwrap();
    expire(&c, &mine);
    ck.check("W104 같은 봇은 다른 세션에서도 기한 지난 일에 쓴다", rj(post(&c, &mine, json!({}), by("mybot", "s9"))).is_none());
    let review = h0("검토 일");
    claim(&c, &review, ME).unwrap();
    post(&c, &review, json!({"pr": "https://x.test/pull/1"}), ME).unwrap();
    ck.check(
        "W105 검토 일은 다른 봇도 기록한다",
        info(&c, &review)["stage"] == "review" && rj(post(&c, &review, json!({}), other)).is_none(),
    );
    ck.check(
        "W106 검토 일은 다른 봇도 끝낸다",
        rj(finish(&c, &review, "시험 통과", other)).is_none() && info(&c, &review)["status"] == "done",
    );
    let redo = h0("고치다 멈춘 일");
    claim(&c, &redo, ME).unwrap();
    post(&c, &redo, json!({"pr": "https://x.test/pull/2"}), ME).unwrap();
    claim(&c, &redo, ME).unwrap();
    expire(&c, &redo);
    ck.check(
        "W107 고치다 기한이 지난 일은 검토가 아니다",
        info(&c, &redo)["stage"] == "expired" && is(rj(finish(&c, &redo, "시험 통과", other)), "not_claimed"),
    );
    let stuck = h0("막힌 일");
    claim(&c, &stuck, ME).unwrap();
    post(&c, &stuck, json!({"blocked_on": "키 없음"}), ME).unwrap();
    ck.check(
        "W108 막힌 남의 일도 잡기가 살아 있으면 claimed",
        is(rj(post(&c, &stuck, json!({"unblock": true}), other)), "claimed") && info(&c, &stuck)["status"] == "blocked",
    );
    expire(&c, &stuck);
    let said = rj(post(&c, &stuck, json!({}), other));
    let freed = rj(post(&c, &stuck, json!({"unblock": true}), other));
    let now = info(&c, &stuck);
    ck.check_d(
        "W108a 막힌 남의 일은 살아 있는 잡기가 없으면 다른 봇이 글을 쓰고 푼다",
        said.is_none() && freed.is_none() && now["status"] == "todo" && now["props"].get("blocked_on").is_none(),
        format!("{said:?} {freed:?} {}", now["status"]),
    );
    let took = claim(&c, &stuck, other).unwrap();
    let body = journal(&c, &stuck).as_array().unwrap().last().cloned().unwrap();
    ck.check_d(
        "W108b 푼 뒤에는 기한 지난 일이고, 다른 봇이 넘겨받으면 앞 담당이 작업일지에 남는다",
        now["stage"] == "expired"
            && now["assignee"] == "mybot"
            && took["took_from"] == "mybot"
            && took["item"]["assignee"] == "codex"
            && body["title"].as_str().unwrap_or("").contains("mybot에게서 넘겨받음"),
        &body,
    );
    let shut = h0("막힌 채 닫는 일");
    claim(&c, &shut, ME).unwrap();
    post(&c, &shut, json!({"blocked_on": "키 없음"}), ME).unwrap();
    expire(&c, &shut);
    ck.check(
        "W108c 막힌 남의 일은 다른 봇이 닫을 수 있고, 잡지는 못한다",
        is(rj(claim(&c, &shut, other)), "blocked")
            && rj(finish(&c, &shut, "필요 없어짐", other)).is_none()
            && info(&c, &shut)["status"] == "done",
    );
    let ended = h0("끝난 일");
    claim(&c, &ended, ME).unwrap();
    finish(&c, &ended, "시험 통과", ME).unwrap();
    ck.check("W109 끝난 남의 일은 not_claimed", is(rj(post(&c, &ended, json!({}), other)), "not_claimed"));

    let old = migrate_upto(&old_db, Some(34));
    let tail = |o: &std::process::Output| {
        let s = stdout(o);
        s.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect::<String>()
    };
    ck.check_d("W15 앞 단계 마이그레이션", old.status.success(), if old.status.success() { String::new() } else { tail(&old) });
    let oc = Core::new(&old_db);
    let [held, closed] = ["열림", "닫힘"].map(|n| oc.capture(&json!([task(n, json!({}))]), n, O).unwrap()["items"][0].clone());
    oc.update(id(&held), 1, &json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    oc.update(id(&closed), 1, &json!({"assignee": "mybot"}), as_("mybot")).unwrap();
    oc.update(id(&closed), 2, &json!({"status": "done"}), as_("mybot")).unwrap();
    let up = migrate_upto(&old_db, Some(35));
    let rows = oc.rows("select item_id, actor, session, until > now() + interval '1 hour' as long from core.claims");
    ck.check_d(
        "W16 마이그레이션이 담당 있는 열린 일만 채운다",
        up.status.success() && rows == json!([{"item_id": held["id"], "actor": "mybot", "session": "", "long": true}]),
        &rows,
    );

    put_type(
        &c,
        "개발줄",
        "project",
        &["repo", "project"],
        &statuses(&common_statuses()),
        &json!([{"name": "dev_path", "format": "text"}]),
        None,
    )
    .unwrap();
    let row_id = |name: &str, sub: &str, values: Value| {
        c.call(&format!(
            "select core.create_project({}, {epoch}, 'admin', {}, {}, '개발줄', null, null, null, null, null, {}::jsonb, null, null, null, {}, null)",
            lit_str(&host),
            lit_str(name),
            lit_str(sub),
            lit_str(&values.to_string()),
            lit_str(&format!("lane-{name}"))
        ))["project"]["id"]
            .as_i64()
            .unwrap()
    };
    row_id("저장소R", "repo", json!({}));
    let lane = row_id("경로행", "project", json!({"dev_path": "/tmp/lane"}));
    c.seed_projects(&["경로없음"]);
    let on_lane = id(&one(json!([task("줄에 사는 일", json!({"project": "경로행"}))]), "ov1"));
    let elsewhere = id(&one(json!([task("다른 곳의 일", json!({"project": "경로없음"}))]), "ov2"));
    let with_repo = id(&one(json!([task("저장소 칸의 일", json!({"project": "경로없음", "props": {"repo": "o/ov"}}))]), "ov3"));
    let ended = one(json!([task("끝난 일", json!({"project": "경로행"}))]), "ov4");
    let dropped = one(json!([task("취소한 일", json!({"project": "경로행"}))]), "ov5");
    upd(&ended, 1, json!({"status": "done"}), O).unwrap();
    upd(&dropped, 1, json!({"status": "cancelled"}), O).unwrap();
    let when = |days: i64| c.scalar(&format!("select (now() - interval '{days} days')::text"));
    let note = |title: &str, days: i64, target: i64| {
        let at_ = when(days);
        cap(json!([{"kind": "note", "title": title, "tags": ["작업일지"], "body": format!("[[#{target}]]")}]), title, at(&at_)).unwrap();
    };
    note("엊그제 일지", 3, with_repo);
    note("어제 일지", 1, on_lane);
    note("오늘 일지", 0, with_repo);
    let ov = c.call("select core.work_overview()");
    let lanes = ov["lanes"].as_array().unwrap();
    let by_title = |t: &str| lanes.iter().find(|r| r["title"] == t).cloned();
    let titles: BTreeSet<&str> = lanes.iter().map(|r| r["title"].as_str().unwrap()).collect();
    let tids = set(&ov["tasks"]);
    ck.check_d(
        "W90 줄은 저장소 행과 경로 있는 행이다",
        titles.contains("저장소R") && titles.contains("경로행") && !titles.contains("경로없음"),
        format!("{titles:?}"),
    );
    ck.check_d(
        "W91 경로는 그대로 온다",
        by_title("경로행").is_some_and(|r| r["dev_path"] == "/tmp/lane") && by_title("저장소R").is_some_and(|r| r["dev_path"].is_null()),
        format!("{:?} {:?}", by_title("경로행"), by_title("저장소R")),
    );
    ck.check_d(
        "W92 열린 일만 온다. repo 칸이 있거나 줄에 사는 일이다",
        tids.contains(&on_lane) && tids.contains(&with_repo) && ![id(&ended), id(&dropped), elsewhere].iter().any(|i| tids.contains(i)),
        format!("{tids:?}"),
    );
    let first_task = ov["tasks"][0].as_object().cloned().unwrap_or_default();
    ck.check_d(
        "W93 일은 work_tasks 모양이다",
        ["stage", "assignee", "props", "waiting"].iter().all(|k| first_task.contains_key(*k)),
        &ov["tasks"][0],
    );
    // 앞 시험의 일지도 오늘 것이다
    let logs: Vec<&Value> =
        ov["logs"].as_array().unwrap().iter().filter(|r| r["title"].as_str().unwrap_or("").ends_with(" 일지")).collect();
    let titles: Vec<&str> = logs.iter().map(|r| r["title"].as_str().unwrap()).collect();
    ck.check_d("W94 어제와 오늘의 작업일지만 온다", titles == ["오늘 일지", "어제 일지"], format!("{titles:?}"));
    ck.check_d(
        "W95 일지는 그 일의 repo와 project_id를 함께 준다",
        logs.len() == 2 && logs[0]["repo"] == "o/ov" && logs[1]["repo"].is_null() && logs[1]["project_id"] == lane,
        format!("{logs:?}"),
    );

    c.seed_projects(&["개인"]);
    let today = c.scalar("select (now() at time zone core.tz())::date::text");
    let mine_open = id(&one(json!([task("개인 오늘 일", json!({"day": today, "project": "개인"}))]), "pv1"));
    let mine_none = id(&one(json!([{"kind": "task", "title": "개인 날짜 없는 일", "project": "개인"}]), "pv2"));
    let work_open = id(&one(json!([task("작업판 오늘 일", json!({"day": today, "project": "개인", "props": {"repo": "o/pv"}}))]), "pv3"));
    let work_none =
        id(&one(json!([{"kind": "task", "title": "작업판 날짜 없는 일", "project": "개인", "props": {"repo": "o/pv"}}]), "pv4"));
    let mine_done = one(json!([task("개인 끝낸 일", json!({"day": today, "project": "개인"}))]), "pv5");
    let work_done = one(json!([task("작업판 끝낸 일", json!({"day": today, "project": "개인", "props": {"repo": "o/pv"}}))]), "pv6");
    upd(&mine_done, 1, json!({"status": "done"}), O).unwrap();
    upd(&work_done, 1, json!({"status": "done"}), O).unwrap();
    let (mine_done, work_done) = (id(&mine_done), id(&work_done));
    let d = c.call("select core.today()");
    let p = c.call(&format!("select core.period_view({}::date, {}::date, 1000)", lit_str(&today), lit_str(&today)));
    let (open_ids, done_ids) = (set(&d["open"]), set(&d["done"]));
    let (task_ids, undated_ids) = (set(&p["tasks"]), set(&p["undated"]));
    ck.check_d(
        "W110 오늘 할 일에 작업판 일이 없다",
        open_ids.contains(&mine_open) && !open_ids.contains(&work_open),
        format!("{open_ids:?}"),
    );
    ck.check_d(
        "W111 오늘 끝낸 일에 작업판 일이 없다",
        done_ids.contains(&mine_done) && !done_ids.contains(&work_done),
        format!("{done_ids:?}"),
    );
    ck.check_d(
        "W112 날짜 없는 수에 작업판 일을 세지 않는다",
        d["undated"].as_u64() == Some(p["undated"].as_array().unwrap().len() as u64) && !undated_ids.contains(&work_none),
        format!("({}, {undated_ids:?})", d["undated"]),
    );
    ck.check_d(
        "W113 대시보드 기간에 작업판 일이 없다",
        task_ids.contains(&mine_open) && task_ids.contains(&mine_done) && !task_ids.contains(&work_open) && !task_ids.contains(&work_done),
        format!("{task_ids:?}"),
    );
    ck.check_d(
        "W114 대시보드 날짜 없는 일에 개인 일은 남는다",
        undated_ids.contains(&mine_none) && p["undated_total"].as_u64() == Some(undated_ids.len() as u64),
        format!("{undated_ids:?}"),
    );
    let rows = set(&c.call("select core.work_overview()")["tasks"]);
    ck.check_d("W115 작업판에서는 그대로 보인다", rows.contains(&work_open) && rows.contains(&work_none), format!("{rows:?}"));
    ck.check("W116 지우지 않는다", c.call(&format!("select core.item({work_none})"))["status"] == "todo");
}
