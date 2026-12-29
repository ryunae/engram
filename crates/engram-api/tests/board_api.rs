//! 시험 DB 와 빈 포트만 쓴다.
//! 버전 N 까지만 올릴 때는 `common::migrate_upto` 를 쓴다.
//! 그 출력의 "현재 버전" 은 미리 적은 원장 줄까지 세므로, 버전은 DB 원장에서 읽어 본다(foundation_api 와 같다).

mod common;

use std::collections::BTreeSet;
use std::fs::File;

use common::{Api, Core, form, ids, keyset, migrate_upto, nfd_hangul, s, start_api, strs, with};
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value, http, json};

const D0: &str = "2026-03-10";
const D1: &str = "2026-03-11";

const DOC_ROW: [&str; 7] = ["type", "received_at", "occurred_at", "actor", "document_id", "said_by", "text"];
const EVENT_ROW: [&str; 12] =
    ["type", "received_at", "occurred_at", "actor", "item_id", "kind", "title", "version", "document_id", "said_by", "project", "changes"];

fn kst(day: &str, hm: &str) -> String {
    format!("{day}T{hm}:00+09:00")
}

fn set_of(keys: &[&str]) -> BTreeSet<String> {
    keys.iter().map(|k| (*k).to_owned()).collect()
}

fn note(title: &str, tags: &[&str], body: &str) -> Value {
    json!({"kind": "note", "title": title, "tags": tags, "body": body})
}

/// `test_core_db.task(title, day=D0, **kw)`.
fn task(title: &str, day: &str) -> Value {
    json!({"kind": "task", "title": title, "day": day})
}

fn task_in(title: &str, day: &str, project: &str) -> Value {
    with(&task(title, day), json!({"project": project}))
}

/// `next((g for g in groups if g["actor"] == actor), {"total": None, "today": None, "rows": []})`.
fn group(groups: &Value, actor: &str) -> Value {
    groups
        .as_array()
        .and_then(|a| a.iter().find(|g| g["actor"] == actor))
        .cloned()
        .unwrap_or_else(|| json!({"total": null, "today": null, "rows": []}))
}

fn actors(groups: &Value) -> Vec<Value> {
    groups.as_array().map_or_else(Vec::new, |a| a.iter().map(|g| g["actor"].clone()).collect())
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn len(v: &Value) -> Option<usize> {
    v.as_array().map(Vec::len)
}

fn id(v: &Value) -> i64 {
    v["id"].as_i64().unwrap_or(-1)
}

fn has_excerpt_not_body(rows: &Value) -> bool {
    rows.as_array().is_some_and(|a| a.iter().all(|r| r.get("excerpt").is_some() && r.get("body").is_none()))
}

/// 017 의 `core.state_at` 정의를 `pg_temp.state_at_017` 로 떼어 낸다.
fn state_at_017() -> String {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../engram/migrations/017_task_assignee.sql")).unwrap();
    let start = src.find("create function core.state_at(p_cut timestamptz)").unwrap();
    let end = start + src[start..].find("\n$$;").unwrap() + "\n$$;".len();
    src[start..end].replacen("core.state_at", "pg_temp.state_at_017", 1)
}

struct T<'a> {
    api: &'a Api,
    core: &'a Core<'a>,
}

impl T<'_> {
    fn get(&self, path: &str) -> (u16, Value) {
        self.api.get(path)
    }

    /// `notes(**q)`.
    fn notes(&self, q: &[(&str, &str)]) -> (u16, Value) {
        let mut all = vec![("kind", "note")];
        all.extend_from_slice(q);
        self.get(&format!("/items?{}", form(&all)))
    }

    /// `activity(**q)`. 200 이 아니면 `[]`.
    fn activity(&self, q: &[(&str, &str)]) -> (u16, Value) {
        let (st, got) = self.get(&format!("/activity?{}", form(q)));
        (st, if st == 200 { got } else { json!([]) })
    }

    fn period(&self, lo: &str, hi: &str) -> (u16, Value) {
        self.get(&format!("/period?from={lo}&to={hi}"))
    }

    /// `one(items, key, at)`.
    fn one(&self, items: Value, key: &str, at: &str) -> Vec<Value> {
        arr(&self.core.capture_as(&items, key, "원문", "user", Some(at), "mybot")["items"])
    }

    fn purge(&self, doc: &Value) -> (u16, Value) {
        self.api.post("/purge", &json!({"actor": "user", "document_id": doc, "reason": "시험", "apply": true}))
    }

    fn pid(&self, title: &str) -> i64 {
        self.core.db.rows(&format!("select id from core.items where kind = 'project' and title = {}", lit_str(title)))[0]["id"]
            .as_i64()
            .unwrap()
    }
}

#[test]
fn board_api() {
    let mut c = Checks::new("board_api");
    let db = TestDb::empty("board_api");
    let core = Core::new(&db);
    let work = Tmp::new("board-api");
    let conf = common::conf(&work, "engram.toml", &[("engram_actors", strs(&["mybot", "user", "other"])), ("owner_actor", s("user"))]);
    let log = File::create(work.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();

    let upto20 = migrate_upto(&db, 20);
    let v20 = common::version(&db);
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let t = T { api: &api, core: &core };

    // note_reads_across_021
    let mut long_body: String =
        (1..30000).map(|n| format!("긴 노트의 {n}번째 줄이에요.\n{}", if n == 12000 { "qxlong 이 든 가운데 줄\n" } else { "" })).collect();
    long_body.push_str(&"끝 줄".repeat(200000));
    let long_body: String = long_body.chars().take(500000).collect();
    let long_id = id(&core.capture_as(
        &json!([note("오십만 자 노트", &["지식"], &long_body)]),
        "nl:long",
        "원문",
        "user",
        Some(&kst(D0, "09:00")),
        "mybot",
    )["items"][0]);
    let shorts: Vec<Value> = (0..20)
        .map(|k| {
            let tags: &[&str] = if k % 3 != 0 { &["메모"] } else { &["회고"] };
            note(&format!("짧은 노트 {k}"), tags, &format!("첫 줄\n{} {k}", if k % 2 == 0 { "qxlong 이 든 짧은 줄" } else { "그냥 줄" }))
        })
        .collect();
    core.capture_as(&json!(shorts), "nl:short", "원문", "user", Some(&kst(D0, "10:00")), "mybot");
    // 지금 API 는 036 의 태그 목록 모양으로 부른다. 옛 판에서는 같은 모양을 옛 함수로 잇는다.
    db.admin(
        "create function core.note_list(p_tags text[], p_q text, p_limit integer) returns jsonb \
         language sql as 'select core.note_list(p_tags[1], p_q, p_limit)'",
    );
    let reads = || [t.notes(&[("q", "qxlong")]), t.notes(&[("q", "qxlong"), ("limit", "5")]), t.notes(&[]), t.notes(&[("tag", "회고")])];
    let before = reads();
    let up = migrate_upto(&db, 21);
    let v21 = common::version(&db);
    let after = reads();
    db.admin("drop function core.note_list(text[], text, integer)");
    let [(s1, hit), (s2, five), (s3, plain), (s4, tagged)] = &before;
    let long_row = common::pick(&hit["items"], long_id);
    c.check_d(
        "NL1 오십만 자 노트 하나와 짧은 노트 스물의 /items?kind=note 결과가 021 전후로 같다(q, q 와 limit, q 없음, tag)",
        upto20.status.success()
            && v20 == "20"
            && up.status.success()
            && v21 == "21"
            && after == before
            && [*s1, *s2, *s3, *s4] == [200; 4]
            && hit["total"] == 11
            && len(&five["items"]) == Some(5)
            && plain["total"] == 21
            && tagged["total"] == 7
            && long_row["excerpt"] == "qxlong 이 든 가운데 줄",
        format!("{v20} {v21} {} {:?} {} {}", after == before, [s1, s2, s3, s4], hit["total"], long_row["excerpt"]),
    );

    // activity_size_across_023
    let up22 = migrate_upto(&db, 22);
    let v22 = common::version(&db);
    let told = arr(&core.capture_as(
        &json!([task("크기 할 일 하나", D1), task("크기 할 일 둘", D1), task("크기 할 일 셋", D1)]),
        "sz:told",
        "오늘 할 일 셋 넣어 줘",
        "user",
        None,
        "mybot",
    )["items"]);
    core.update(id(&told[0]), 1, &json!({"status": "done"}));
    core.update_as(id(&told[1]), 1, &json!({"day": D0}), None, Some("sz:moved"), Some("둘째는 하루 당겨 줘"));
    core.capture_as(
        &json!([note("봇 메모 하나", &["메모"], "봇이 스스로 남긴 메모다."), note("봇 메모 둘", &["작업일지"], "한 일을 적었다.")]),
        "sz:own",
        "봇 메모",
        "bot",
        None,
        "mybot",
    );
    core.capture_as(&json!([task("다른 봇 할 일", D1)]), "sz:other", "원문", "user", None, "other");
    let gone = core.capture_as(&json!([note("지울 메모", &["메모"], "")]), "sz:gone", "지울 말", "user", None, "mybot");
    api.post("/purge", &json!({"actor": "user", "document_id": gone["document_id"], "reason": "크기 시험", "apply": true}));
    let activity_bytes = || http::request(api.port, "GET", "/activity?days=7&per_actor=30", None, &[]).body.len();
    let small = activity_bytes();
    let up23 = migrate_upto(&db, 23);
    let v23 = common::version(&db);
    let big = activity_bytes();
    c.check_d(
        "SB5 023 을 넣으면 /activity?days=7&per_actor=30 본문이 6% 안쪽으로만 는다",
        up22.status.success() && v22 == "22" && up23.status.success() && v23 == "23" && small < big && big as f64 <= small as f64 * 1.06,
        format!("{v22} {v23} {small} {big} {:.4}", big as f64 / small as f64),
    );

    // fresh_db: 같은 이름으로 지우고 다시 만든다. 띄운 API 는 요청마다 새로 잇는다.
    let fresh = TestDb::named(&db.name);
    let out = fresh.migrate(&base().path);
    assert!(out.status.success(), "마이그레이션 실패: {}", String::from_utf8_lossy(&out.stdout));

    let d1 = core.capture_as(&json!([task("봇 할 일 하나", D1)]), "a1", "원문", "bot", Some(&kst(D1, "08:00")), "mybot");
    let d2 = core.capture_as(&json!([task("봇 할 일 둘", D1)]), "a2", &"긴 원문 ".repeat(80), "user", Some(&kst(D1, "08:10")), "mybot");
    core.capture_as(&json!([task("다른 봇 할 일", D1)]), "a3", "원문", "user", Some(&kst(D1, "08:20")), "other");
    let (st, groups) = t.activity(&[("days", "7")]);
    let mine = group(&groups, "mybot");
    let rows = &mine["rows"];
    let doc_cut: BTreeSet<String> = set_of(&DOC_ROW).into_iter().chain(["text_cut".to_owned()]).collect();
    let shape: Vec<(Value, Value)> = arr(rows).iter().map(|r| (r["type"].clone(), r["document_id"].clone())).collect();
    c.check_d(
        "A1 이름표로 묶고 늦게 움직인 묶음이 위, mybot 은 원문 2와 기록 2, 오늘 4, 줄은 받은 시각 늦은 것부터 day_view 줄 모양, 긴 원문은 잘린다",
        st == 200
            && actors(&groups) == [json!("other"), json!("mybot")]
            && (&mine["total"], &mine["today"]) == (&json!(4), &json!(4))
            && shape
                == [
                    (json!("event"), d2["document_id"].clone()),
                    (json!("document"), d2["document_id"].clone()),
                    (json!("event"), d1["document_id"].clone()),
                    (json!("document"), d1["document_id"].clone()),
                ]
            && keyset(&rows[0]) == set_of(&EVENT_ROW)
            && keyset(&rows[1]) == doc_cut
            && common::chars(&rows[1]["text"]) == 300
            && keyset(&rows[3]) == set_of(&DOC_ROW)
            && rows[3]["said_by"] == "bot"
            && mine["last_at"] == rows[0]["received_at"]
            && group(&groups, "other")["total"] == 2,
        format!("{st} {groups}"),
    );

    let (st, cut) = t.activity(&[("days", "7"), ("per_actor", "1")]);
    c.check_d(
        "A2 per_actor=1 이면 묶음마다 맨 위 한 줄, total 은 그대로",
        st == 200
            && arr(&cut).iter().map(|g| len(&g["rows"])).collect::<Vec<_>>() == [Some(1), Some(1)]
            && group(&cut, "mybot")["total"] == 4
            && group(&cut, "mybot")["rows"] == json!(arr(rows).into_iter().take(1).collect::<Vec<_>>()),
        format!("{st} {cut}"),
    );

    let (st, only) = t.activity(&[("actor", "other")]);
    let x65 = "x".repeat(65);
    let bad = [
        t.activity(&[("actor", "a b")]).0,
        t.activity(&[("actor", &x65)]).0,
        t.activity(&[("days", "x")]).0,
        t.activity(&[("per_actor", "x")]).0,
    ];
    c.check_d(
        "A3 actor=other 면 그 묶음 하나, 이름표 꼴이 아니거나(a b, 65자) 숫자가 아니면 400",
        st == 200 && actors(&only) == [json!("other")] && bad == [400; 4],
        format!("{st} {only} {bad:?}"),
    );

    let gone_item = id(&d1["items"][0]);
    let (st, purged) = t.purge(&d1["document_id"]);
    let (s2, after) = t.activity(&[("days", "7")]);
    let mine = group(&after, "mybot");
    let purges: Vec<(Value, Value)> = arr(&after)
        .iter()
        .flat_map(|g| arr(&g["rows"]).into_iter().filter(|r| r["type"] == "purge").map(|r| (g["actor"].clone(), r)).collect::<Vec<_>>())
        .collect();
    let at = purges.first().map_or(Value::Null, |p| p.1["received_at"].clone());
    let want = json!({"type": "purge", "received_at": at, "occurred_at": at, "actor": "mybot", "said_by": "bot", "purged_by": "user",
                      "document_id": d1["document_id"], "items": 1, "reason": "시험", "purge_id": purged.get("purge_id")});
    c.check_d(
        "A4 user 가 mybot 원문을 지우면 지움 줄은 원문을 남긴 mybot 묶음에만 지운 사람과 함께 뜨고, 그 원문의 원문 줄과 기록 줄은 없다",
        st == 200
            && s2 == 200
            && actors(&after) == [json!("mybot"), json!("other")]
            && purges == [(json!("mybot"), want)]
            && mine["total"] == 3
            && mine["rows"][0]["type"] == "purge"
            && !arr(&mine["rows"]).iter().any(|r| r["type"] != "purge" && r["document_id"] == d1["document_id"]),
        format!("{st} {purged} {after}"),
    );

    let (st, why) = t.get(&format!("/item?id={gone_item}"));
    let never = t.get("/item?id=999999");
    c.check_d(
        "A5 지운 항목의 /item 은 404 not_found 와 지운 기록(번호, +09:00 시각, 지운 사람, 이유), 없던 id 는 그대로 not_found 만",
        st == 404
            && why == json!({"error": "not_found", "purged": {"purge_id": purged.get("purge_id"), "purged_at": at, "actor": "user", "reason": "시험"}})
            && at.as_str().is_some_and(|a| a.ends_with("+09:00"))
            && never == (404, json!({"error": "not_found"})),
        format!("{st} {why} {never:?}"),
    );
    let r1 = t.one(json!([note("첫 회고", &["회고"], "")]), "n1", &kst(D0, "21:00"))[0].clone();
    let memo = t.one(json!([note("장보기 메모", &["메모"], "")]), "n2", &kst(D0, "22:00"))[0].clone();
    let r2 = t.one(json!([note("둘째 회고", &["회고"], "")]), "n3", &kst(D1, "21:00"))[0].clone();
    let log_note = t.one(json!([note("작업일지 한 줄", &["작업일지"], "")]), "n4", &kst(D1, "22:00"))[0].clone();
    let gone = t.one(json!([note("취소한 회고", &["회고"], "")]), "n5", &kst(D1, "23:00"))[0].clone();
    core.update_as(id(&gone), 1, &json!({"status": "cancelled"}), Some(&kst(D1, "23:30")), None, None);
    t.one(json!([task("회고 쓰기", D1)]), "t1", &kst(D1, "09:00"));

    let order = |who: &str, kw: Value| api.post("/prefs", &with(&json!({"actor": who}), kw));
    let empty_prefs = t.get("/prefs");
    let saved = order("user", json!({"name": "nav", "value": ["/tasks", "/"]}));
    let by_bot = order("mybot", json!({"name": "nav", "value": ["/"]}));
    let (odd_name, odd_value) =
        (order("user", json!({"name": "other", "value": []})), order("user", json!({"name": "nav", "value": "/tasks"})));
    c.check_d(
        "PF1 화면 순서는 소유자만 저장하고 이름과 모양을 가린다",
        empty_prefs == (200, json!({}))
            && saved.0 == 200
            && by_bot.1["error"] == "not_owner"
            && odd_name.0 == 400
            && odd_value.0 == 400
            && t.get("/prefs") == (200, json!({"nav": ["/tasks", "/"]})),
        format!("{empty_prefs:?} {saved:?} {by_bot:?} {odd_name:?} {odd_value:?}"),
    );
    let tabs = order("user", json!({"name": "tabs", "value": ["/inbox", "/notes"]}));
    c.check_d(
        "PF2 폰 아래 탭(tabs)도 같은 길로 저장한다",
        tabs.0 == 200 && t.get("/prefs") == (200, json!({"nav": ["/tasks", "/"], "tabs": ["/inbox", "/notes"]})),
        format!("{tabs:?}"),
    );

    // 1×1 PNG. 바이트는 소문자 16진 글자로 주고받는다
    let dot = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360f8cfc0f01f00050001ff89993d1d0000000049454e44ae426082";
    let put = |who: &str, mime: &str, hex: &str| api.post("/image", &json!({"actor": who, "mime": mime, "hex": hex}));
    let first = put("user", "image/png", dot);
    let again = put("mybot", "image/png", dot);
    let read = t.get(&format!("/image?id={}", first.1["id"]));
    let odd = [put("user", "image/svg+xml", dot), put("user", "image/png", &dot.to_uppercase()), put("user", "image/png", &dot[1..])];
    let (ghost, fake, none) = (put("ghost", "image/png", dot), put("user", "image/jpeg", dot), t.get("/image?id=999999"));
    c.check_d(
        "IM1 이미지는 종류와 16진 글자를 가려 받고, 같은 바이트는 같은 번호이며, 머리 바이트가 종류와 다르면 DB 가 거절한다",
        first.0 == 200
            && first.1["bytes"] == dot.len() / 2
            && again.1["id"] == first.1["id"]
            && read == (200, json!({"id": first.1["id"], "mime": "image/png", "hex": dot}))
            && odd.iter().all(|o| o.0 == 400)
            && ghost.1["error"] == "unknown_actor"
            && fake.1["error"] == "bad_image"
            && none == (404, json!({"error": "not_found"})),
        format!("{first:?} {again:?} {odd:?} {ghost:?} {fake:?} {none:?}"),
    );
    let usage = api.get("/health").1["images"].clone();
    c.check_d(
        "IM2 /health 의 images 가 그림 장수와 바이트 합을 낸다",
        usage == json!({"n": 1, "bytes": dot.len() / 2}),
        format!("{usage}"),
    );
    let send =
        |who: &str, name: &str, hex: &str| api.post("/file", &json!({"actor": who, "name": name, "mime": "application/pdf", "hex": hex}));
    let doc = send("user", "보고서.pdf", "255044462d");
    let doc_read = t.get(&format!("/file?id={}", doc.1["id"]));
    let doc_odd = [send("user", "", "00"), send("user", "a/b", "00"), send("user", "a", "AB"), send("user", "a", "0")];
    let doc_big = send("user", "a", &"00".repeat(10 * 1024 * 1024 + 1));
    let doc_sweep = api.post("/file/sweep", &json!({"actor": "mybot", "apply": false}));
    c.check_d(
        "FL1 파일은 이름과 16진 글자를 가려 받아 그대로 돌려주고, 10MB 를 넘으면 받지 않으며, 치우기는 소유자만 한다",
        doc.0 == 200
            && doc.1["name"] == "보고서.pdf"
            && doc_read
                == (200, json!({"id": doc.1["id"], "name": "보고서.pdf", "mime": "application/pdf", "bytes": 5, "hex": "255044462d"}))
            && doc_odd.iter().all(|o| o.0 == 400)
            && doc_big.0 == 400
            && doc_sweep.1["error"] == "not_owner"
            && t.get("/file?id=999999") == (404, json!({"error": "not_found"})),
        format!("{doc:?} {doc_read:?} {doc_odd:?} {} {doc_sweep:?}", doc_big.0),
    );
    let sweep = |who: &str, apply: bool| api.post("/image/sweep", &json!({"actor": who, "apply": apply}));
    let (by_bot, look, marked) = (sweep("mybot", true), sweep("user", false), sweep("user", true));
    let listed = |v: &Value| v["unused"].as_array().is_some_and(|u| u.len() == 1 && u[0]["id"] == first.1["id"]);
    c.check_d(
        "IM2 안 쓰는 그림 치우기는 소유자만 하고, 미리 보기는 표식을 달지 않으며, 처음 돌리면 표식만 달고 그림은 남는다",
        by_bot.1["error"] == "not_owner"
            && look.0 == 200
            && listed(&look.1)
            && look.1["unused"][0]["since"] == Value::Null
            && marked.1["marked"] == 1
            && marked.1["deleted"] == 0
            && marked.1["unused"][0]["since"] != Value::Null
            && t.get(&format!("/image?id={}", first.1["id"])).0 == 200,
        format!("{by_bot:?} {look:?} {marked:?}"),
    );

    let (st, got) = t.notes(&[]);
    let logs_all = t.get("/items?kind=log");
    let rows = if st == 200 { got["items"].clone() } else { json!([]) };
    let retro = if st == 200 { arr(&got["tags"]).into_iter().find(|t| t["tag"] == "회고").unwrap_or(Value::Null) } else { Value::Null };
    c.check_d(
        "N1 목록은 회고를 뺀 유효한 노트를 늦은 것부터 주고, 줄마다 body 대신 excerpt, 취소한 노트와 할 일과 작업일지는 없다, 회고 태그 줄은 2개와 마지막 날",
        st == 200
            && got["total"] == 1
            && ids(&rows) == [id(&memo)]
            && log_note["kind"] == "log"
            && ids(&logs_all.1["items"]) == [id(&log_note)]
            && has_excerpt_not_body(&rows)
            && retro == json!({"tag": "회고", "n": 2, "last_day": D1, "last_day_n": 1})
            && set_of(&["id", "title", "excerpt", "tags", "day", "occurred_at", "created_by", "project"]).is_subset(&keyset(&rows[0])),
        format!("{st} {got}"),
    );

    let (s2, picked) = t.notes(&[("tag", "회고")]);
    c.check_d(
        "N2 tag=회고 는 회고 둘만, total 2, tags 는 그 노트에 함께 쓰인 태그만 다시 센다",
        s2 == 200 && ids(&picked["items"]) == [id(&r2), id(&r1)] && picked["total"] == 2 && picked["tags"] == json!([retro]),
        format!("{s2} {picked}"),
    );

    let hit =
        t.one(json!([note("셋째 줄에 낱말", &["메모"], "첫 줄은 그냥 글\n둘째 줄도\n셋째 줄에 qxnote 가 있다")]), "n6", &kst(D1, "12:00"))
            [0]
        .clone();
    t.one(json!([task("qxnote 할 일", D1)]), "t2", &kst(D1, "12:30"));
    let (s3, found) = t.notes(&[("q", "qxnote")]);
    c.check_d(
        "N3 q=qxnote 는 셋째 줄에만 낱말이 든 노트를 그 줄 발췌와 함께 주고, 같은 낱말의 할 일은 없다",
        s3 == 200
            && ids(&found["items"]) == [id(&hit)]
            && found["total"] == 1
            && found["items"][0]["excerpt"] == "셋째 줄에 qxnote 가 있다",
        format!("{s3} {found}"),
    );

    let nfd = t.one(json!([note(&nfd_hangul("회의록 정리"), &["메모"], "")]), "n7", &kst(D1, "13:00"))[0].clone();
    let (s4, composed) = t.notes(&[("q", "회의록")]);
    c.check_d(
        "N4 제목을 NFD 로 넣은 노트를 완성형 낱말 회의록으로 찾는다",
        s4 == 200 && ids(&composed["items"]) == [id(&nfd)],
        format!("{s4} {composed}"),
    );

    let many: Vec<Value> = (0..205).map(|n| note(&format!("많은 노트 {n}"), &["메모"], "")).collect();
    t.one(json!(many), "n8", &kst(D1, "14:00"));
    let (bad_kind, missing_kind) = (t.get("/items?kind=task"), t.get("/items"));
    let long_q = t.notes(&[("q", &"가".repeat(201))]);
    let (s5, capped) = t.notes(&[("limit", "1000")]);
    let (s6, usual) = t.notes(&[]);
    c.check_d(
        "N5 kind 는 note 만(task·없음 400), 201자 q 400, limit=1000 이어도 200줄, 기본은 50줄",
        bad_kind.0 == 400
            && missing_kind.0 == 400
            && long_q.0 == 400
            && s5 == 200
            && len(&capped["items"]) == Some(200)
            && capped["total"] == 208
            && s6 == 200
            && len(&usual["items"]) == Some(50),
        format!("{bad_kind:?} {missing_kind:?} {long_q:?} {s5} {:?} {} {s6}", len(&capped["items"]), capped["total"]),
    );

    // 이어 받기(offset). 208개를 80개씩 받아 한 번에 받은 목록과 맞춘다(200 상한 때문에 한 번에 받기는 두 쪽이다).
    let part = |limit: &str, offset: &str| t.notes(&[("limit", limit), ("offset", offset)]);
    let whole: Vec<i64> = [ids(&capped["items"]), ids(&part("200", "200").1["items"])].concat();
    let walked: Vec<i64> = ["0", "80", "160"].iter().flat_map(|o| ids(&part("80", o).1["items"])).collect();
    c.check_d(
        "N5a offset 으로 80개씩 이어 받으면 겹치거나 빠지지 않고 차례가 같다",
        whole.len() == 208 && whole.iter().collect::<BTreeSet<_>>().len() == 208 && walked == whole,
        format!("{} {}", whole.len(), walked.len()),
    );
    let (past, edge) = (part("50", "208"), part("50", "207"));
    c.check_d(
        "N5b 끝을 넘긴 offset 은 빈 목록이고 total 은 그대로, 마지막 한 줄은 offset=207",
        past.0 == 200 && len(&past.1["items"]) == Some(0) && past.1["total"] == 208 && ids(&edge.1["items"]) == whole[207..],
        format!("{past:?} {:?}", ids(&edge.1["items"])),
    );
    let (word, minus, huge) = (part("50", "abc"), part("50", "-5"), part("50", "99999999999999999999"));
    c.check_d(
        "N5c offset 이 숫자가 아니면 400, 음수는 처음부터, 아주 큰 수는 빈 목록",
        word.0 == 400 && ids(&minus.1["items"]) == whole[..50] && huge.0 == 200 && len(&huge.1["items"]) == Some(0),
        format!("{word:?} {} {}", minus.0, huge.0),
    );
    let tagged = |limit: &str, offset: &str| t.notes(&[("tag", "메모"), ("q", "많은"), ("limit", limit), ("offset", offset)]).1;
    let (all_hits, tail) = (tagged("200", "0"), tagged("200", "200"));
    let stepped: Vec<i64> = ["0", "150"].iter().flat_map(|o| ids(&tagged("150", o)["items"])).collect();
    c.check_d(
        "N5d 태그와 찾기를 함께 써도 이어 받기가 맞고 total 은 걸러진 수다",
        all_hits["total"] == 205 && len(&tail["items"]) == Some(5) && stepped == [ids(&all_hits["items"]), ids(&tail["items"])].concat(),
        format!("{} {:?} {}", all_hits["total"], len(&tail["items"]), stepped.len()),
    );

    let tk = t.one(json!([task("작업일지 달 일", D1)]), "j0", &kst(D1, "08:00"))[0].clone();
    let tid = id(&tk);
    let a_log = t.one(json!([note("작업일지 가", &["작업일지"], &format!("[[#{tid}]] 에 붙인 첫 줄\n둘째 줄"))]), "j1", &kst(D1, "10:00"))
        [0]
    .clone();
    let three = t.one(
        json!([
            note("작업일지 나", &["작업일지"], "\n먼저 한 일\n둘째 줄"),
            note("일반 노트", &["메모"], ""),
            note("취소한 작업일지", &["작업일지"], "")
        ]),
        "j2",
        &kst(D1, "09:00"),
    );
    let (b_log, plain, gone_log) = (id(&three[0]), id(&three[1]), id(&three[2]));
    let linked: Vec<u16> = [(b_log, tid), (tid, plain), (gone_log, tid)]
        .iter()
        .map(|(f, to)| api.post("/link", &json!({"actor": "mybot", "from": f, "to": to, "kind": "related"})).0)
        .collect();
    core.update_as(gone_log, 1, &json!({"status": "cancelled"}), Some(&kst(D1, "11:00")), None, None);
    let (st, logs) = t.get(&format!("/journal?id={tid}"));
    c.check_d(
        "J1 작업일지는 본문 [[#T]] 와 related 연결 모두, 일어난 시각 순서, body 대신 첫 내용 줄 excerpt, 일반 노트와 취소한 작업일지는 없다",
        linked == [200; 3]
            && st == 200
            && ids(&logs) == [b_log, id(&a_log)]
            && has_excerpt_not_body(&logs)
            && logs[0]["excerpt"] == "먼저 한 일"
            && set_of(&["id", "title", "excerpt", "tags", "day", "occurred_at", "created_by"]).is_subset(&keyset(&logs[0])),
        format!("{linked:?} {st} {logs}"),
    );

    let lone = t.one(json!([task("작업일지 없는 일", D1)]), "j3", &kst(D1, "08:30"))[0].clone();
    let (alone, missing) = (t.get(&format!("/journal?id={}", id(&lone))), t.get("/journal?id=999999"));
    c.check_d(
        "J2 이어진 작업일지가 없는 할 일과 없는 id 는 []",
        alone == (200, json!([])) && missing == (200, json!([])),
        format!("{alone:?} {missing:?}"),
    );

    let (st, around) = t.get(&format!("/links?id={tid}"));
    let status_of: Vec<(i64, Value)> = {
        let mut v: Vec<(i64, Value)> = arr(&around["in"])
            .iter()
            .chain(arr(&around["out"]).iter())
            .map(|x| (id(&x["item"]), x["item"].get("status").cloned().unwrap_or(Value::Null)))
            .collect();
        v.sort_by_key(|x| x.0);
        v.dedup_by_key(|x| x.0);
        v
    };
    let (_, from_log) = t.get(&format!("/links?id={b_log}"));
    c.check_d(
        "J3 /links 의 상대 항목에 지금 상태가 붙는다. 그 일로 들어오는 작업일지 연결은 작업일지 칸에 있으니 /links 에는 없고, 작업일지 쪽에서는 보인다",
        st == 200
            && status_of == vec![(plain, json!("active"))]
            && arr(&from_log["out"]).iter().any(|x| id(&x["item"]) == tid && x["item"]["status"] == "todo"),
        format!("{st} {around} {from_log}"),
    );

    core.seed_projects(&["작업 가", "작업 나"]);
    let pid_ga = t.pid("작업 가");
    let both = t.one(json!([task_in("가 할 일", D1, "작업 가"), task_in("나 할 일", D1, "작업 나")]), "c0", &kst(D1, "08:00"));
    let (work_a, work_b) = (id(&both[0]), id(&both[1]));
    core.update_as(work_b, 1, &json!({"title": "나 할 일 고침"}), Some(&kst(D1, "09:00")), None, None);
    core.update_as(work_a, 1, &json!({"status": "done"}), Some(&kst(D1, "10:00")), None, None);
    let (st, rows) = t.get(&format!("/changes?id={pid_ga}"));
    c.check_d(
        "C1 프로젝트의 변경 기록은 그 프로젝트와 속한 항목만 받은 시각 늦은 것부터, day_view 의 event 줄 모양, project_id 는 이름으로",
        st == 200
            && arr(&rows).iter().map(|r| (r["item_id"].clone(), r["version"].clone())).collect::<Vec<_>>()
                == [(json!(work_a), json!(2)), (json!(work_a), json!(1)), (json!(pid_ga), json!(1))]
            && arr(&rows).iter().all(|r| r["type"] == "event" && keyset(r) == set_of(&EVENT_ROW))
            && rows[0]["changes"] == json!({"status": "done"})
            && rows[0]["project"] == json!({"id": pid_ga, "title": "작업 가"}) // 프로젝트를 안 건드린 기록에도 그 항목의 프로젝트가 온다
            && rows[2]["project"].is_null()
            && rows[1]["changes"]["project"] == "작업 가"
            && rows[1]["changes"].get("project_id").is_none(),
        format!("{st} {rows}"),
    );

    let one_row = t.get(&format!("/changes?id={pid_ga}&limit=1"));
    c.check_d(
        "C2 limit=1 이면 맨 위 한 줄, 없는 id 는 [], 숫자가 아닌 id 는 400",
        st == 200
            && one_row == (200, json!(arr(&rows).into_iter().take(1).collect::<Vec<_>>()))
            && t.get("/changes?id=999999") == (200, json!([]))
            && t.get("/changes?id=x").0 == 400,
        format!("{one_row:?}"),
    );

    // 노트 옛 판(074). 본문을 고칠 때마다 그때의 본문이 변경 기록에 남고, 판 번호로 꺼내고 되돌린다
    let old = id(&t.one(json!([note("옛 판 노트", &[], "첫 글")]), "v0", &kst(D1, "11:00"))[0]);
    let put = |ev: i64, more: Value| {
        let mut body = json!({"actor": "mybot", "id": old, "expected_version": ev});
        body.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        t.api.put("/item", &body)
    };
    let second = put(1, json!({"changes": {"body": "둘째 글"}}));
    let retitled = put(2, json!({"changes": {"title": "옛 판 노트 고침"}}));
    let (st, versions) = t.get(&format!("/item/versions?id={old}"));
    c.check_d(
        "V1 /item/versions 는 본문이 바뀐 판만 새 판부터 준다(제목만 고친 3판은 없다). 본문은 싣지 않는다",
        second.0 == 200
            && retitled.0 == 200
            && st == 200
            && arr(&versions).iter().map(|r| (r["version"].clone(), r["chars"].clone(), r["actor"].clone())).collect::<Vec<_>>()
                == [(json!(2), json!(4), json!("mybot")), (json!(1), json!(3), json!("mybot"))]
            && arr(&versions).iter().all(|r| r.get("body").is_none() && r["at"].is_string())
            && t.get(&format!("/item/versions?id={old}&limit=1")).1 == json!([versions[0].clone()])
            && t.get("/item/versions?id=999999") == (200, json!([]))
            && t.get("/item/versions?id=x").0 == 400,
        format!("{second:?} {retitled:?} {st} {versions}"),
    );
    let (first, at_three) = (t.get(&format!("/item/version?id={old}&v=1")), t.get(&format!("/item/version?id={old}&v=3")));
    c.check_d(
        "V2 /item/version 은 그 판 때의 본문과 지금 판을 준다. 본문을 안 바꾼 판은 그 앞에서 마지막으로 바뀐 본문이다",
        first.0 == 200
            && (&first.1["body"], &first.1["version"], &first.1["current"], &first.1["body_parts"])
                == (&json!("첫 글"), &json!(1), &json!(3), &json!(1))
            && (&at_three.1["body"], &at_three.1["version"]) == (&json!("둘째 글"), &json!(2))
            && t.get(&format!("/item/version?id={old}&v=0")).0 == 404
            && t.get(&format!("/item/version?id={old}")).0 == 400
            && t.get("/item/version?id=999999&v=1").0 == 404,
        format!("{first:?} {at_three:?}"),
    );
    let (cmp, cmp_now) = (t.get(&format!("/item/version/compare?id={old}&v=1")), t.get(&format!("/item/version/compare?id={old}&v=3")));
    c.check_d(
        "V2b /item/version/compare 는 그 판의 본문과 지금 본문의 다른 줄(before 가 그 판)을 준다. 본문은 싣지 않고, 같으면 조각이 없다",
        cmp.0 == 200
            && (&cmp.1["version"], &cmp.1["current"], &cmp.1["same"]) == (&json!(1), &json!(3), &json!(false))
            && cmp.1["pieces"] == json!([{"n": 1, "line": 1, "removed": 1, "added": 1, "before": "첫 글", "after": "둘째 글"}])
            && cmp.1.get("body").is_none()
            && cmp.1.get("now").is_none()
            && (&cmp_now.1["same"], &cmp_now.1["pieces"]) == (&json!(true), &json!([]))
            && t.get(&format!("/item/version/compare?id={old}&v=0")).0 == 404
            && t.get(&format!("/item/version/compare?id={old}")).0 == 400
            && t.get("/item/version/compare?id=999999&v=1").0 == 404,
        format!("{cmp:?} {cmp_now:?}"),
    );
    c.check_d(
        "V2c /item/version/compare 는 pieces 옆에 같은 차례로 줄 안 바뀐 글자 범위(marks)를 준다",
        cmp.1["marks"] == json!([{"before": [[0, 1]], "after": [[0, 2]]}]) && cmp_now.1["marks"] == json!([]),
        format!("{:?} {:?}", cmp.1["marks"], cmp_now.1["marks"]),
    );
    let stale = put(2, json!({"changes": {}, "body_from_version": 1}));
    let both = put(3, json!({"changes": {"body": "x"}, "body_from_version": 1}));
    let none = put(3, json!({"changes": {}, "body_from_version": 0}));
    let back = put(3, json!({"changes": {}, "body_from_version": 1}));
    let now = t.get(&format!("/item?id={old}"));
    let after = t.get(&format!("/item/versions?id={old}"));
    c.check_d(
        "V3 body_from_version 은 본문만 그 판의 것으로 바꾸고 새 판을 만든다. 본 판이 다르면 409, body 와 함께는 400, 없는 판은 거절",
        stale.0 == 409
            && both.0 == 400
            && none.0 == 400
            && back.0 == 200
            && (&now.1["body"], &now.1["version"], &now.1["title"]) == (&json!("첫 글"), &json!(4), &json!("옛 판 노트 고침"))
            && arr(&after.1).iter().map(|r| r["version"].clone()).collect::<Vec<_>>() == [json!(4), json!(2), json!(1)],
        format!("{stale:?} {both:?} {none:?} {back:?} {now:?}"),
    );

    let (st, seeded) = t.activity(&[("actor", "admin")]);
    let mut kinds: Vec<(String, Option<String>)> = arr(&seeded[0]["rows"])
        .iter()
        .map(|r| (r["type"].as_str().unwrap_or("").to_owned(), r.get("kind").and_then(Value::as_str).map(str::to_owned)))
        .collect();
    kinds.sort();
    let doc = ("document".to_owned(), None);
    let ev = ("event".to_owned(), Some("project".to_owned()));
    c.check_d(
        "A6 프로젝트를 만든 원문과 기록도 빼지 않는다",
        st == 200 && kinds == [doc.clone(), doc, ev.clone(), ev],
        format!("{st} {seeded}"),
    );

    let now = Dt::now_kst();
    let today = Dt(now.0.div_euclid(86400) * 86400);
    let midnight = today;
    let iso_t = |d: Dt| d.fmt("%Y-%m-%dT%H:%M:%S+09:00");
    let ago = |days: i64, minutes: i64| iso_t(Dt(now.0 - days * 86400 - minutes * 60));
    let iso = |n: i64| today.days(n).fmt("%Y-%m-%d");
    let monday = today.days(-common::weekday(today));
    let last_week = (monday.days(-7).fmt("%Y-%m-%d"), monday.days(-1).fmt("%Y-%m-%d"));
    let since = |minutes: i64| iso_t(Dt(now.0 - minutes * 60).max(midnight));
    let made = |title: &str, at: &str, kw: Value| {
        t.one(json!([with(&json!({"kind": "task", "title": title}), kw)]), &format!("pv:{title}"), at)[0].clone()
    };
    let mv = |it: &Value, steps: &[(Value, String)]| {
        let mut v = it["version"].as_i64().unwrap();
        for (changes, at) in steps {
            v = core.update_as(id(it), v, changes, Some(at), None, None)["item"]["version"].as_i64().unwrap();
        }
    };
    let picked = |view: &Value, items: &[&Value]| -> BTreeSet<i64> {
        let mine: BTreeSet<i64> = items.iter().map(|it| id(it)).collect();
        ids(&view["tasks"]).into_iter().filter(|i| mine.contains(i)).collect()
    };

    let dated = made("기간 안 날짜", &ago(1, 0), json!({"day": iso(0)}));
    let done_today = made("오늘 끝낸 옛 일", &ago(12, 0), json!({"day": iso(-10)}));
    mv(&done_today, &[(json!({"status": "done"}), since(5))]);
    let moved_out = made("오늘에서 민 일", &ago(1, 0), json!({"day": iso(0)}));
    mv(&moved_out, &[(json!({"day": iso(2)}), since(4))]);
    let stale = made("두 주 앞의 열린 일", &ago(20, 0), json!({"day": monday.days(-14).fmt("%Y-%m-%d")}));
    let later = made("나중 날짜", &ago(1, 0), json!({"day": iso(5)}));
    let gone_task = made("취소한 오늘 일", &ago(1, 0), json!({"day": iso(0)}));
    mv(&gone_task, &[(json!({"status": "cancelled"}), since(3))]);
    let (s1, day_view) = t.period(&iso(0), &iso(0));
    let (s2, past) = t.period(&last_week.0, &last_week.1);
    let row = common::pick(&day_view["tasks"], id(&moved_out));
    c.check_d(
        "PV1 오늘 기간은 기간 안 날짜, 기간 안에 완료, 옛 날짜가 기간 안인 밀기, 오늘을 품은 기간의 이른 열린 할 일을 들고, \
         나중 날짜와 취소한 것은 없다. 오늘을 품지 않은 지난 주에는 이른 열린 할 일이 없다",
        s1 == 200
            && s2 == 200
            && picked(&day_view, &[&dated, &done_today, &moved_out, &stale, &later, &gone_task])
                == [id(&dated), id(&done_today), id(&moved_out), id(&stale)].into()
            && picked(&past, &[&stale]).is_empty()
            && keyset(&row) == set_of(&["id", "title", "status", "day", "done_at", "moves", "left", "project"])
            && row["left"] == json!([{"from": iso(0), "to": iso(2)}])
            && [&day_view["from"], &day_view["to"], &day_view["today"]] == [&json!(iso(0)); 3],
        format!("{s1} {} {s2} {}", day_view["tasks"], past["tasks"]),
    );

    let kept = made("만들 때 날짜", &ago(1, 0), json!({"day": iso(0)}));
    let thrice = made("세 번 민 일", &ago(4, 0), json!({"day": iso(-3)}));
    mv(&thrice, &[(json!({"day": iso(-2)}), ago(3, 0)), (json!({"day": iso(-1)}), ago(2, 0)), (json!({"day": iso(0)}), ago(1, 0))]);
    let pulled = made("앞당긴 일", &ago(2, 0), json!({"day": iso(3)}));
    mv(&pulled, &[(json!({"day": iso(0)}), ago(1, 0))]);
    let cleared = made("날짜 지운 일", &ago(2, 0), json!({"day": iso(-1)}));
    mv(&cleared, &[(json!({"day": null}), ago(1, 0)), (json!({"day": iso(0)}), ago(0, 2))]);
    let (s1, wide) = t.period(&iso(-3), &iso(0));
    let (s2, middle) = t.period(&iso(-2), &iso(-1));
    let moves: Vec<Value> = [&kept, &thrice, &pulled, &cleared]
        .iter()
        .map(|it| common::pick(&wide["tasks"], id(it)).get("moves").cloned().unwrap_or(Value::Null))
        .collect();
    let left = common::pick(&middle["tasks"], id(&thrice)).get("left").cloned().unwrap_or(Value::Null);
    c.check_d(
        "PV2 밀림은 날짜를 뒤로 민 기록만 센다. 만들 때 날짜 0, 뒤로 셋 3, 앞당김 0, 지웠다 다시 단 날짜 0, \
         left 는 옛 날짜가 기간 안인 것만",
        s1 == 200
            && s2 == 200
            && moves == [json!(0), json!(3), json!(0), json!(0)]
            && left == json!([{"from": iso(-2), "to": iso(-1)}, {"from": iso(-1), "to": iso(0)}]),
        format!("{s1} {moves:?} {s2} {left}"),
    );

    let evs = t.one(
        json!([
            {"kind": "event", "title": "열 시 일정", "day": iso(0), "starts_at": "10:00"},
            {"kind": "event", "title": "종일 일정", "day": iso(0)},
            {"kind": "event", "title": "아홉 시 일정", "day": iso(0), "starts_at": "09:00", "ends_at": "09:30"},
            {"kind": "event", "title": "취소한 일정", "day": iso(0), "starts_at": "08:00"},
            {"kind": "event", "title": "내일 일정", "day": iso(1), "starts_at": "08:00"}
        ]),
        "pv:events",
        &ago(1, 0),
    );
    core.update_as(id(&evs[3]), 1, &json!({"status": "cancelled"}), Some(&ago(0, 1)), None, None);
    let day_notes = t.one(
        json!([
            note("오늘 회고 가", &["회고"], ""),
            note("오늘 메모", &["메모"], ""),
            note("오늘 회고 나", &["회고"], ""),
            note("취소한 오늘 노트", &["회고"], "")
        ]),
        "pv:notes",
        &since(30),
    );
    core.update_as(id(&day_notes[3]), 1, &json!({"status": "cancelled"}), Some(&since(1)), None, None);
    t.one(json!([note("어제 회고", &["회고"], "")]), "pv:yesterday", &ago(1, 0));
    let (st, got) = t.period(&iso(0), &iso(0));
    let capped = core.call(&format!("select core.period_view({}::date, {}::date, 2)", lit_str(&iso(0)), lit_str(&iso(0))));
    c.check_d(
        "PV3 일정은 취소한 것 없이 날짜, 종일 먼저, 시작 시각 차례, 노트는 기간 안 유효한 것, note_tags 는 기간 안만 세고, \
         notes 는 p_limit 개, notes_total 은 전체",
        st == 200
            && ids(&got["events"]) == [id(&evs[1]), id(&evs[2]), id(&evs[0])]
            && keyset(&got["events"][0]) == set_of(&["id", "title", "day", "starts_at", "ends_at"])
            && got["events"][1]["starts_at"] == "09:00:00"
            && got["events"][0].get("starts_at") == Some(&Value::Null)
            && ids(&got["notes"]) == day_notes[..3].iter().map(id).collect::<Vec<_>>()
            && keyset(&got["notes"][0]) == set_of(&["id", "title", "tags", "day"])
            && got["notes_total"] == 3
            && got["note_tags"] == json!([{"tag": "회고", "n": 2}, {"tag": "메모", "n": 1}])
            && len(&capped["notes"]) == Some(2)
            && capped["notes_total"] == 3,
        format!("{st} {} {} {} {}", got["events"], got["notes"], got["note_tags"], capped["notes_total"]),
    );

    let bad = [
        t.period(&iso(1), &iso(0)).0,
        t.period(&iso(-42), &iso(0)).0,
        t.period("2026-02-30", "2026-03-01").0,
        t.period("x", &iso(0)).0,
        t.get(&format!("/period?from={}", iso(0))).0,
    ];
    c.check_d(
        "PV4 from 이 to 보다 늦거나, 43일이거나, 틀린 날짜거나 빠지면 400, 42일은 200",
        bad == [400; 5] && t.period(&iso(-41), &iso(0)).0 == 200,
        format!("{bad:?}"),
    );

    let marked = t.one(
        json!([
            {"kind": "task", "title": "찾기표지 할 일", "day": iso(0)},
            {"kind": "event", "title": "찾기표지 일정", "day": iso(0), "starts_at": "11:00"},
            note("찾기표지 노트", &["메모"], "첫 줄\n찾기표지 가 든 둘째 줄"),
            {"kind": "task", "title": "찾기표지 취소한 일", "day": iso(0)},
            {"kind": "event", "title": "찾기표지 취소한 일정", "day": iso(0), "starts_at": "12:00"},
            note("찾기표지 버린 노트", &["메모"], "본문")
        ]),
        "is:marked",
        &ago(0, 20),
    );
    for gone in &marked[3..] {
        core.update_as(id(gone), 1, &json!({"status": "cancelled"}), Some(&ago(0, 1)), None, None);
    }
    core.seed_projects(&["찾기표지 프로젝트"]);
    let all = |q: &str| t.get(&format!("/items?{}", form(&[("kind", "all"), ("q", q)])));
    let (st, found) = all("찾기표지");
    let by_kind = |k: &str| arr(&found).into_iter().find(|r| r["kind"] == k).unwrap_or(Value::Null);
    let kinds: BTreeSet<String> = arr(&found).iter().map(|r| r["kind"].as_str().unwrap_or("").to_owned()).collect();
    c.check_d(
        "IS1 kind=all 은 찾기표지로 할 일, 일정, 노트 셋과 취소한 할 일(status 가 cancelled)을 주고 프로젝트와 휴지통에 든 일정·노트는 없다. \
         줄은 body 대신 excerpt",
        st == 200
            && len(&found) == Some(4)
            && kinds == set_of(&["task", "event", "note"])
            && ids(&found).into_iter().collect::<BTreeSet<_>>() == marked[..4].iter().map(id).collect()
            && arr(&found).iter().filter(|r| r["status"] == "cancelled").map(id).collect::<Vec<_>>() == [id(&marked[3])]
            && arr(&found).iter().all(|r| keyset(r) == set_of(&["id", "kind", "title", "excerpt", "tags", "status", "day", "starts_at"]))
            && by_kind("note")["excerpt"] == "찾기표지 가 든 둘째 줄"
            && by_kind("event")["starts_at"] == "11:00:00",
        format!("{st} {found}"),
    );

    let nfd = t.one(json!([{"kind": "task", "title": nfd_hangul("결재서류 올리기"), "day": iso(0)}]), "is:nfd", &ago(0, 10))[0].clone();
    let (st, composed) = all("결재서류");
    c.check_d("IS2 kind=all 이 NFD 제목을 NFC 낱말로 찾는다", st == 200 && ids(&composed) == [id(&nfd)], format!("{st} {composed}"));

    let refused = [t.get("/items?kind=all").0, t.get("/items?kind=all&q=").0, all(&"가".repeat(201)).0];
    c.check_d("IS3 kind=all 에 q 가 없거나 비거나 201자면 400", refused == [400; 3], format!("{refused:?}"));

    // 075: only 로 종류를 거르고 offset 으로 이어 읽는다. 차례가 같아 쪽이 겹치지 않는다
    let pick = |extra: &str| t.get(&format!("/items?{}{extra}", form(&[("kind", "all"), ("q", "찾기표지")])));
    let kinds_of = |v: &Value| arr(v).iter().map(|r| r["kind"].as_str().unwrap_or("").to_owned()).collect::<Vec<_>>();
    let (tasks, two) = (pick("&only=task"), pick("&only=task&only=note"));
    let paged: Vec<Value> = (0..5).flat_map(|n| ids(&pick(&format!("&limit=1&offset={n}")).1)).map(|i| json!(i)).collect();
    let bad_only = [pick("&only=project").0, pick("&only=").0, pick("&offset=x").0];
    c.check_d(
        "IS5 kind=all 의 only 는 그 종류만 주고(되풀이하면 여럿), offset 은 그만큼 건너뛴다. 한 줄씩 이어 읽으면 한 번에 읽은 차례와 같고 끝을 넘으면 빈다. \
         모르는 종류와 숫자가 아닌 offset 은 400",
        tasks.0 == 200
            && kinds_of(&tasks.1) == ["task", "task"]
            && kinds_of(&two.1).iter().cloned().collect::<BTreeSet<_>>() == set_of(&["task", "note"])
            && paged == ids(&found).into_iter().map(|i| json!(i)).collect::<Vec<_>>()
            && bad_only == [400, 200, 400],
        format!("{tasks:?} {two:?} {paged:?} {bad_only:?}"),
    );

    let (st, only_note) = t.notes(&[("q", "찾기표지")]);
    let (s2, still) = t.notes(&[("q", "qxnote")]);
    c.check_d(
        "IS4 kind=note 는 그대로 노트만, 같은 모양으로 준다",
        st == 200
            && only_note["total"] == 1
            && ids(&only_note["items"]) == [id(&marked[2])]
            && keyset(&only_note) == set_of(&["total", "tags", "items"])
            && s2 == 200
            && ids(&still["items"]) == [id(&hit)]
            && t.get("/items?kind=task").0 == 400,
        format!("{st} {only_note} {s2} {still}"),
    );

    core.seed_projects(&["기록 줄 가"]);
    let cr_pid = t.pid("기록 줄 가");
    let cr = core.capture_as(
        &json!([with(&note("기록 줄 노트", &["메모"], &"본".repeat(400)), json!({"project": "기록 줄 가"}))]),
        "cr:1",
        &"원".repeat(400),
        "user",
        None,
        "mybot",
    );
    let (cr_item, cr_doc) = (cr["items"][0]["id"].clone(), cr["document_id"].clone());
    let today_s = today.fmt("%Y-%m-%d");
    let (s1, day) = t.get(&format!("/day?date={today_s}"));
    let (s2, project_rows) = t.get(&format!("/changes?id={cr_pid}"));
    let (s3, acted) = t.activity(&[("actor", "mybot"), ("per_actor", "200")]);
    let reads: [(&str, Value); 3] = [
        ("/day", day["changes"].clone()),
        ("/changes", if s2 == 200 { project_rows } else { json!([]) }),
        ("/activity", acted[0]["rows"].clone()),
    ];
    let ev: Vec<Value> = reads
        .iter()
        .map(|(_, rows)| {
            arr(rows).into_iter().find(|r| r["type"] == "event" && r["item_id"] == cr_item && r["version"] == 1).unwrap_or(json!({}))
        })
        .collect();
    let doc: Vec<Value> = [&reads[0].1, &reads[2].1]
        .iter()
        .map(|rows| arr(rows).into_iter().find(|r| r["type"] == "document" && r["document_id"] == cr_doc).unwrap_or(json!({})))
        .collect();
    let raw = |rows: &[Value]| rows.iter().map(Value::to_string).collect::<BTreeSet<_>>();
    c.check_d(
        "CR1 /day, /changes, /activity 의 같은 기록 줄과 /day, /activity 의 같은 원문 줄이 바이트까지 같다",
        [s1, s2, s3] == [200; 3]
            && ev.iter().all(common::truthy)
            && doc.iter().all(common::truthy)
            && raw(&ev).len() == 1
            && raw(&doc).len() == 1
            && ev[0]["changes"]["project"] == "기록 줄 가",
        format!("{s1} {s2} {s3} {:?} {:?}", raw(&ev), raw(&doc)),
    );
    c.check_d(
        "CR2 400자 본문 노트의 기록 줄은 세 읽기 모두 changes.body 300자와 body_cut true",
        ev.iter().all(|r| common::chars(&r["changes"]["body"]) == 300 && r["changes"]["body_cut"] == true),
        format!("{:?}", ev.iter().map(|r| (common::chars(&r["changes"]["body"]), r["changes"]["body_cut"].clone())).collect::<Vec<_>>()),
    );
    c.check_d(
        "CR3 400자 원문 줄의 text 는 /day 와 /activity 에서 300자와 text_cut true",
        doc.iter().all(|r| common::chars(&r["text"]) == 300 && r["text_cut"] == true),
        format!("{:?}", doc.iter().map(|r| (common::chars(&r["text"]), r["text_cut"].clone())).collect::<Vec<_>>()),
    );

    let st_task = t.one(json!([task("상태 시험 할 일", D0)]), "st:task", &kst(D0, "08:00"))[0].clone();
    let st_event =
        t.one(json!([{"kind": "event", "title": "상태 시험 일정", "day": D0, "starts_at": "10:00"}]), "st:event", &kst(D0, "08:00"))[0]
            .clone();
    mv(
        &st_task,
        &[
            (json!({"day": D1}), kst(D0, "09:00")),
            (json!({"assignee": "mybot"}), kst(D0, "10:00")),
            (json!({"status": "blocked"}), kst(D0, "11:00")),
            (json!({"status": "done"}), kst(D0, "12:00")),
            (json!({"assignee": null}), kst(D0, "13:00")),
        ],
    );
    mv(
        &st_event,
        &[
            (json!({"starts_at": "11:00"}), kst(D0, "09:00")),
            (json!({"ends_at": "12:00"}), kst(D0, "10:00")),
            (json!({"day": D1}), kst(D0, "11:00")),
            (json!({"status": "cancelled"}), kst(D0, "12:00")),
        ],
    );
    let cuts = (7..14).map(|h| lit_str(&kst(D0, &format!("{h:02}:30")))).collect::<Vec<_>>().join(", ") + ", 'infinity'";
    let both_ids = format!("{}, {}", id(&st_task), id(&st_event));
    // 054 가 끝에 더한 end_day, 055 의 repeat, 056 의 tz 는 017 정의에 없다. 이 일정에는 셋 다 없어 빼고 견준다
    let pick = |f: &str| {
        format!(
            "(select coalesce(jsonb_agg(to_jsonb(s) - 'end_day' - 'repeat' - 'tz' order by s.id), '[]') from {f}(v.cut) s where s.id in ({both_ids}))"
        )
    };
    let pairs = core.call(&format!(
        "{}\nselect jsonb_agg(jsonb_build_array({}, {}) order by v.cut) from unnest(array[{cuts}]::timestamptz[]) v(cut)",
        state_at_017(),
        pick("pg_temp.state_at_017"),
        pick("core.state_at")
    ));
    let state = |i: usize, row: usize| -> Value {
        let r = &pairs[i][1][row];
        json!({"status": r["status"], "day": r["day"], "starts_at": r["starts_at"], "ends_at": r["ends_at"], "assignee": r["assignee"]})
    };
    let differ = arr(&pairs).iter().filter(|p| p[0] != p[1]).count();
    c.check_d(
        "ST1 상태, 날짜, 시작, 끝, 맡은 이를 차례로 바꾼 할 일과 일정의 core.state_at 이 자른 때마다 017 정의와 같다",
        len(&pairs) == Some(8)
            && differ == 0
            && pairs[0] == json!([[], []])
            && state(3, 0) == json!({"status": "todo", "day": D1, "starts_at": null, "ends_at": null, "assignee": "mybot"})
            && state(7, 0) == json!({"status": "done", "day": D1, "starts_at": null, "ends_at": null, "assignee": null})
            && state(7, 1) == json!({"status": "cancelled", "day": D1, "starts_at": "11:00:00", "ends_at": "12:00:00", "assignee": null}),
        format!("{differ} {} {}", state(7, 0), state(7, 1)),
    );

    core.seed_projects(&["시킴 가"]);
    let sb_pid = t.pid("시킴 가");
    let told = core.capture_as(
        &json!([
            task_in("시킨 할 일 하나", D1, "시킴 가"),
            task_in("시킨 할 일 둘", D1, "시킴 가"),
            task_in("시킨 할 일 셋", D1, "시킴 가")
        ]),
        "sb:told",
        "할 일 셋 넣어 줘",
        "user",
        None,
        "mybot",
    );
    let told = arr(&told["items"]);
    let (t1, t2, t3) = (&told[0], &told[1], &told[2]);
    let own = core.capture_as(&json!([note("봇이 남긴 노트 qxsaid", &["메모"], "")]), "sb:own", "봇 메모", "bot", None, "mybot")["items"]
        [0]
    .clone();
    let put = |actor: &str, it: &Value, changes: Value, kw: Value| {
        api.put("/item", &with(&json!({"actor": actor, "id": it["id"], "expected_version": it["version"], "changes": changes}), kw))
    };
    let bare = put("mybot", t1, json!({"title": "시킨 할 일 하나 고침"}), json!({}));
    let keyed = put("mybot", t2, json!({"status": "done"}), json!({"source_key": "sb:done", "text": "둘째 끝냈어"}));
    let plain_done = put("mybot", t3, json!({"status": "done"}), json!({}));
    let logs: Vec<Value> = ["user", "bot"]
        .iter()
        .map(|who| {
            core.capture_as(
                &json!([note(&format!("작업일지 {who}"), &["작업일지"], &format!("[[#{}]] {who} 쪽", id(t1)))]),
                &format!("sb:log:{who}"),
                "원문",
                who,
                None,
                "mybot",
            )["items"][0]
                .clone()
        })
        .collect();
    let heard = core.capture(&json!([note("사용자 말 노트 qxsaid", &["메모"], "")]), "sb:heard")["items"][0].clone();
    let (s1, sday) = t.get(&format!("/day?date={today_s}"));
    let (s2, sproject) = t.get(&format!("/changes?id={sb_pid}&limit=100"));
    let (s3, sact) = t.activity(&[("actor", "mybot"), ("per_actor", "200")]);
    let said = |rows: &Value, it: &Value, v: i64| -> Value {
        arr(rows)
            .into_iter()
            .find(|r| r["type"] == "event" && r["item_id"] == it["id"] && r["version"] == v)
            .map_or(json!("줄 없음"), |r| r.get("said_by").cloned().unwrap_or(json!("없음")))
    };
    let reads = [sday["changes"].clone(), if s2 == 200 { sproject } else { json!([]) }, sact[0]["rows"].clone()];
    let want = [(t1, 1, json!("user")), (t1, 2, Value::Null), (t2, 2, json!("user")), (t3, 2, Value::Null)];
    let got: Vec<Vec<Value>> = reads.iter().map(|rows| want.iter().map(|(it, v, _)| said(rows, it, *v)).collect()).collect();
    let want_said: Vec<Value> = want.iter().map(|w| w.2.clone()).collect();
    c.check_d(
        "SB1 변경 기록 줄의 said_by 는 원문이 있는 쓰기면 그 원문 값이고 원문 없는 PUT /item 은 null 이다(/day, /changes, /activity)",
        [s1, s2, s3] == [200; 3]
            && [bare.0, keyed.0, plain_done.0] == [200; 3]
            && got.iter().all(|v| *v == want_said)
            && said(&reads[2], &own, 1) == "bot"
            && said(&reads[0], &logs[0], 1) == "user",
        format!("{got:?} {bare:?} {keyed:?}"),
    );

    let items: Vec<(u16, Value)> = [t1, &own, &heard].iter().map(|it| t.get(&format!("/item?id={}", id(it)))).collect();
    let (s4, journal) = t.get(&format!("/journal?id={}", id(t1)));
    let (s5, found) = t.notes(&[("q", "qxsaid")]);
    let mut found_said: Vec<(i64, Value)> =
        arr(&found["items"]).iter().map(|r| (id(r), r.get("said_by").cloned().unwrap_or(Value::Null))).collect();
    found_said.sort_by_key(|x| x.0);
    let mut want_found = vec![(id(&own), json!("bot")), (id(&heard), json!("user"))];
    want_found.sort_by_key(|x| x.0);
    c.check_d(
        "SB2 /item 의 said_by 는 그 항목을 만든 원문 값이고, /journal 과 /items?kind=note 의 줄마다 said_by 가 있다",
        items.iter().all(|x| x.0 == 200)
            && items.iter().map(|x| x.1.get("said_by").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>()
                == [json!("user"), json!("bot"), json!("user")]
            && s4 == 200
            && arr(&journal).iter().map(|r| (id(r), r.get("said_by").cloned().unwrap_or(Value::Null))).collect::<Vec<_>>()
                == [(id(&logs[0]), json!("user")), (id(&logs[1]), json!("bot"))]
            && s5 == 200
            && found_said == want_found,
        format!("{items:?} {journal} {found}"),
    );

    let done_said = |it: &Value| {
        arr(&sday["done"]).into_iter().find(|r| r["id"] == it["id"]).map(|r| r.get("done_said_by").cloned().unwrap_or(json!("없음")))
    };
    c.check_d(
        "SB3 /day 의 끝낸 줄 done_said_by 는 완료 기록 원문의 said_by 이고, 원문 없이 끝냈으면 null 이다",
        done_said(t2) == Some(json!("user")) && done_said(t3) == Some(Value::Null),
        format!("{:?} {:?}", done_said(t2), done_said(t3)),
    );

    let in_project = |title: &str, tags: &[&str], said_by: &str| {
        id(&core.capture_as(
            &json!([with(&note(title, tags, ""), json!({"project": "시킴 가"}))]),
            &format!("sb:p:{title}"),
            "원문",
            said_by,
            None,
            "mybot",
        )["items"][0])
    };
    let mut want_notes = vec![
        (in_project("시킨 프로젝트 노트", &["메모"], "user"), json!("user")),
        (in_project("봇 프로젝트 노트", &["메모"], "bot"), json!("bot")),
    ];
    let mut want_logs = vec![
        (in_project("시킨 프로젝트 작업일지", &["작업일지"], "user"), json!("user")),
        (in_project("봇 프로젝트 작업일지", &["작업일지"], "bot"), json!("bot")),
    ];
    want_notes.sort_by_key(|x| x.0);
    want_logs.sort_by_key(|x| x.0);
    let (s7, ppage) = t.get(&format!("/project?id={sb_pid}"));
    let said_of = |rows: &Value| {
        let mut v: Vec<(i64, Value)> = arr(rows).iter().map(|r| (id(r), r.get("said_by").cloned().unwrap_or(json!("없음")))).collect();
        v.sort_by_key(|x| x.0);
        v.dedup_by_key(|x| x.0);
        v
    };
    c.check_d(
        "SB6 /project 의 노트와 작업일지 줄마다 그 노트를 만든 원문의 said_by 가 있다",
        s7 == 200 && said_of(&ppage["notes"]) == want_notes && said_of(&ppage["journal"]) == want_logs,
        format!("{s7} {:?} {:?}", said_of(&ppage["notes"]), said_of(&ppage["journal"])),
    );

    let other = |items: Value, key: &str, said_by: &str| core.capture_as(&items, key, key, said_by, None, "other");
    let made_o = other(json!([task("다른 봇 시킨 일", D1), task("다른 봇 시킨 일 둘", D1)]), "sb:o1", "user");
    other(json!([note("다른 봇 스스로", &["메모"], "")]), "sb:o2", "bot");
    put("other", &made_o["items"][0], json!({"status": "done"}), json!({}));
    put("other", &made_o["items"][1], json!({"day": D0}), json!({"source_key": "sb:o3", "text": "하루 당겨 줘"}));
    let doomed = other(json!([note("지울 사용자 말", &["메모"], "")]), "sb:o4", "user");
    t.purge(&doomed["document_id"]);
    let old = other(json!([note("이틀 전 사용자 말", &["메모"], "")]), "sb:o5", "user");
    db.admin(&format!(
        "set session_replication_role = replica; update core.documents set received_at = received_at - interval '2 days' where id = {}",
        old["document_id"]
    ));
    let (s6, oact) = t.activity(&[("actor", "other"), ("per_actor", "200")]);
    let g = if oact.as_array().is_some_and(|a| !a.is_empty()) { oact[0].clone() } else { json!({}) };
    let rows = arr(&g["rows"]);
    let user_rows: Vec<&Value> = rows.iter().filter(|r| r["said_by"] == "user").collect();
    let types: BTreeSet<String> = user_rows.iter().map(|r| r["type"].as_str().unwrap_or("").to_owned()).collect();
    let n_user = user_rows.len() as i64;
    c.check_d(
        "SB4 /activity 의 asked 는 그 이름표 줄 중 said_by 가 user 인 수(원문, 변경 기록, 지움 모두)이고 asked_today 는 그중 오늘 받은 수다",
        s6 == 200
            && g["total"] == rows.len() as i64
            && types == set_of(&["document", "event", "purge"])
            && g["asked"] == n_user
            && g["asked_today"] == n_user - 1
            && user_rows.iter().filter(|r| r["received_at"].as_str().is_none_or(|a| !a.starts_with(&today_s))).count() == 1,
        format!("{s6} {} {} {} {n_user}", g["total"], g["asked"], g["asked_today"]),
    );
    // 봇이 스스로 한 손질은 said_by 를 bot 으로 보낸다. 원문과 변경 기록 줄은 늘지만 시킨 수는 그대로다
    let by_bot = put(
        "other",
        &old["items"][0],
        json!({"title": "이틀 전 사용자 말 고침"}),
        json!({"source_key": "sb:o6", "text": "제목 정리", "said_by": "bot"}),
    );
    let odd = put("other", &by_bot.1["item"], json!({"title": "x"}), json!({"source_key": "sb:o7", "text": "t", "said_by": "robot"}));
    let (s8, oact2) = t.activity(&[("actor", "other"), ("per_actor", "200")]);
    c.check_d(
        "SB8 PUT /item 의 said_by 가 bot 이면 그 원문과 변경 기록은 asked 에 세지 않는다. user·bot 밖의 값은 400 이다",
        by_bot.0 == 200
            && odd.0 == 400
            && s8 == 200
            && oact2[0]["asked"] == g["asked"]
            && oact2[0]["total"].as_i64() == g["total"].as_i64().map(|n| n + 2),
        format!("{} {} {s8} {} {}", by_bot.0, odd.0, oact2[0]["asked"], oact2[0]["total"]),
    );

    let (s7, pv) = t.period(D1, D1);
    let named = |i: i64| arr(&pv["tasks"]).into_iter().find(|x| id(x) == i).map(|x| x.get("project").cloned().unwrap_or(json!("칸 없음")));
    c.check_d(
        "PV7 기간 보기의 할 일 줄에 지금 프로젝트 이름이 있고(025), 프로젝트 없는 할 일은 null 이다",
        s7 == 200
            && named(work_a) == Some(json!("작업 가"))
            && named(work_b) == Some(json!("작업 나"))
            && named(id(&d2["items"][0])) == Some(Value::Null),
        format!("{s7} {}", pv["tasks"]),
    );

    // 막힘 종류와 앞일: 안 끝난 할 일 줄에만 붙고, 끝내거나 그만둔 앞일은 뺀다. 없으면 칸이 없다
    let made = arr(&core.capture_as(
        &json!([
            task("막힌 결정 일", D1),
            task("그냥 막힌 일", D1),
            task("앞일 기다림", D1),
            task("먼저 할 일", D1),
            task("끝낸 앞일", D1)
        ]),
        "wm:1",
        "막힘과 앞일",
        "user",
        Some(&kst(D1, "07:00")),
        "user",
    )["items"]);
    let (decide, stuck, waits, first, gone) = (&made[0], &made[1], &made[2], &made[3], &made[4]);
    mv(decide, &[(json!({"status": "blocked", "props": {"kind": "decision"}}), kst(D1, "07:10"))]);
    mv(stuck, &[(json!({"status": "blocked"}), kst(D1, "07:10"))]);
    mv(gone, &[(json!({"status": "done"}), kst(D1, "07:10"))]);
    for to in [first, gone] {
        t.api.post("/link", &json!({"actor": "user", "from": id(waits), "to": id(to), "kind": "depends_on"}));
    }
    let row = |v: &Value, k: &str, it: &Value| arr(&v[k]).into_iter().find(|x| id(x) == id(it)).unwrap_or(json!({}));
    let (s9, pv) = t.period(D1, D1);
    let (s10, day) = t.get(&format!("/day?date={D1}"));
    let marks = |r: Value| json!([r.get("block_kind"), r.get("before")]);
    let want_before = json!([{"id": id(first), "title": "먼저 할 일"}]);
    c.check_d(
        "PV8 기간 보기와 하루 보기의 안 끝난 할 일 줄에 막힘 종류(block_kind, hold·decision 만)와 안 끝난 앞일(before)이 붙고, \
         종류가 없는 막힌 일, 끝낸 앞일, 끝낸 일에는 칸이 없다",
        s9 == 200
            && s10 == 200
            && marks(row(&pv, "tasks", decide)) == json!(["decision", null])
            && marks(row(&pv, "tasks", stuck)) == json!([null, null])
            && marks(row(&pv, "tasks", waits)) == json!([null, want_before])
            && marks(row(&pv, "tasks", first)) == json!([null, null])
            && marks(row(&pv, "tasks", gone)) == json!([null, null])
            && marks(row(&day, "tasks", decide)) == json!(["decision", null])
            && marks(row(&day, "tasks", waits)) == json!([null, want_before]),
        format!("{s9} {s10} {} {}", pv["tasks"], day["tasks"]),
    );
    drop(api);
}
