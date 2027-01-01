//! 최근 마이그레이션(049 노트 목록 offset, 050 작업 kind, 057 막힌 일 문지기, 061 찾기 창)과 적용 차례. 시험 DB `rt_recent_*` 만 쓴다.
//!
//! P: 049 가 더한 offset 으로 노트 목록을 이어 받기.
//! U: 048 까지만 올린 DB 에 옛 함수로 데이터를 넣고 049, 050 을 차례로 올린 뒤, 있던 데이터와 옛 코드가 부르던 모양이 그대로인지.
//! G: 056 까지만 올린 DB 에 일을 넣고 057 을 올린 뒤, 있던 일이 그대로이고 막힌 일만 다른 봇에게 열리는지.
//! T: 127 까지만 올린 DB 에 같은 이름의 틀과 글을 넣고 128 을 올린 뒤, 칸과 글은 그대로이고 태그만 정해지는지.
//! W: 060 까지만 올린 DB 에 글을 넣고 061 을 올린 뒤, 찾은 줄과 순서는 그대로이고 긴 원문만 창으로 줄어드는지.
//! S: 한 번에 하나씩 올린 DB 와 한꺼번에 올린 DB 의 스키마가 같은지.
//! 앞 번호까지만 올리기는 `common::migrate_upto`(`--upto`)다.

mod common;

use common::*;
use engram_core::pg::lit_str;
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Value, json, last_line};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../engram/migrations");

/// `core.note_list`. `offset` 이 없으면 049 전 코드처럼 세 인자로 부른다.
fn notes(c: &Core, tags: &[&str], q: Option<&str>, limit: i64, offset: Option<&str>) -> R {
    let tags: Vec<String> = tags.iter().map(|t| lit_str(t)).collect();
    c.try_call(&format!(
        "select core.note_list(array[{}]::text[], {}, {limit}{})",
        tags.join(", "),
        q.map_or("null".to_owned(), lit_str),
        offset.map_or(String::new(), |o| format!(", {o}"))
    ))
}

fn item_ids(v: &Value) -> Vec<i64> {
    ids(&v["items"])
}

/// 작업 명령. `core.work_<name>(호스트, epoch, 'mybot', 's1', …)`.
fn work(c: &Core, name: &str, args: &str) -> R {
    c.try_call(&format!("select core.work_{name}({}, {}, 'mybot', 's1', {args})", lit_str(&c.host), c.epoch))
}

fn claim(c: &Core, it: &Value) -> R {
    work(c, "claim", &format!("{}, null, false, null, null", it["id"]))
}

fn post(c: &Core, it: &Value, fields: Value) -> R {
    work(c, "post", &format!("{}, {}::jsonb, null, '기록', false", it["id"], lit_str(&fields.to_string())))
}

fn info(c: &Core, it: &Value) -> Value {
    c.call(&format!("select to_jsonb(t) from core.work_tasks(array[{}]::bigint[]) t", it["id"]))
}

/// 작업 틀의 칸과 판, 틀 기록 수.
fn frame(c: &Core) -> Value {
    c.rows(
        "select t.props, t.version, (select count(*) from core.type_events e where e.name = t.name) as events \
         from core.types t where t.name = core.work_frame()",
    )[0]
    .clone()
}

fn kind_props(frame: &Value) -> Vec<&Value> {
    frame["props"].as_array().unwrap().iter().filter(|p| p["name"] == "kind").collect()
}

#[test]
fn note_list_offset() {
    let mut ck = Checks::new("recent_migrations P");
    let db = TestDb::migrated("recent_page");
    let c = Core::new(&db);
    // 205개: 한 번에 내는 상한(200)을 넘긴다. 7개마다 찾을 낱말을 넣는다.
    let many: Vec<Value> = (0..205)
        .map(|n| json!({"kind": "note", "title": format!("이어 받기 {n}"), "tags": ["메모"], "body": if n % 7 == 0 { "qxpage 가 든 줄" } else { "그냥 줄" }}))
        .collect();
    c.capture(&json!(many), "page-notes", at(&kst(D1, "14:00"))).unwrap();
    let list = |q: Option<&str>, limit: i64, offset: Option<&str>| notes(&c, &[], q, limit, offset).unwrap();

    let full = list(None, 200, Some("0"));
    let pages: Vec<Value> = [0, 60, 120, 180].iter().map(|o| list(None, 60, Some(&o.to_string()))).collect();
    let joined: Vec<i64> = pages.iter().flat_map(item_ids).collect();
    let mut uniq = joined.clone();
    uniq.sort();
    uniq.dedup();
    ck.check_d(
        "P1 60개씩 이어 받으면 205개가 겹치지도 빠지지도 않고, 앞 200개는 한 번에 받은 차례와 같다",
        joined.len() == 205 && uniq.len() == 205 && joined[..200] == item_ids(&full)[..],
        format!("{} {}", joined.len(), uniq.len()),
    );
    ck.check("P2 어느 쪽을 받아도 total 과 태그 요약은 같다", pages.iter().all(|p| p["total"] == 205 && p["tags"] == full["tags"]));
    let (end, far, huge) = (list(None, 50, Some("205")), list(None, 50, Some("1000")), list(None, 50, Some("2000000000")));
    ck.check_d(
        "P3 끝을 넘긴 offset 은 빈 목록이고 total 은 그대로(아주 큰 값도 오류가 아니다)",
        [&end, &far, &huge].iter().all(|v| v["items"] == json!([]) && v["total"] == 205),
        format!("{} {} {}", end["total"], far["total"], huge["total"]),
    );
    let old = list(None, 50, None);
    ck.check(
        "P4 세 인자(049 전 코드)·0·null·음수 offset 은 모두 첫 쪽이다",
        ["0", "null", "-5"].iter().all(|o| list(None, 50, Some(o)) == old) && item_ids(&old)[..] == item_ids(&full)[..50],
    );
    let tail = list(None, 1000, Some("5"));
    ck.check_d(
        "P5 limit 상한 200 은 offset 과 함께여도 그대로고, 그 뒤 200개를 낸다",
        item_ids(&tail)[..] == joined[5..205],
        item_ids(&tail).len(),
    );
    let hits = list(Some("qxpage"), 200, None);
    let (h1, h2) = (list(Some("qxpage"), 10, Some("10")), list(Some("qxpage"), 10, Some("20")));
    ck.check_d(
        "P6 찾기 결과도 같은 차례로 이어 받는다(30개 가운데 11~20째, 21~30째)",
        hits["total"] == 30
            && h1["total"] == 30
            && item_ids(&h1)[..] == item_ids(&hits)[10..20]
            && item_ids(&h2)[..] == item_ids(&hits)[20..30],
        format!("{} {:?}", hits["total"], item_ids(&h1)),
    );
    let tagged = notes(&c, &["메모"], None, 200, None).unwrap();
    let t2 = notes(&c, &["메모"], None, 40, Some("190")).unwrap();
    ck.check_d(
        "P7 태그로 고른 목록도 이어 받는다(191째부터 남은 15개)",
        t2["total"] == 205 && item_ids(&t2)[..10] == item_ids(&tagged)[190..] && item_ids(&t2)[..] == joined[190..],
        item_ids(&t2).len(),
    );
    let overloads = c.scalar(
        "select count(*) from pg_proc p join pg_namespace n on n.oid = p.pronamespace where n.nspname = 'core' and p.proname = 'note_list'",
    );
    ck.check_d("P8 note_list 는 하나뿐이다(세 인자 호출이 옛 함수와 헷갈리지 않는다)", overloads == "1", &overloads);
}

#[test]
fn upgrade_049_050() {
    let mut ck = Checks::new("recent_migrations U");
    let db = TestDb::empty("recent_up");
    let c = Core::new(&db);
    let up48 = migrate_upto(&db, Some(48));
    ck.check_d("U0 001~048 만 적용", up48.status.success() && version(&db) == 48, last_line(&stdout(&up48)));

    c.seed_projects(&["A"]);
    let many: Vec<Value> = (0..30)
        .map(|n| {
            let tags: &[&str] = if n % 3 == 0 { &["회고"] } else { &["메모"] };
            json!({"kind": "note", "title": format!("옛 노트 {n}"), "tags": tags, "body": if n % 2 == 0 { "qxold 가 든 줄" } else { "그냥 줄" }})
        })
        .collect();
    c.capture(&json!(many), "old-notes", at(&kst(D0, "10:00"))).unwrap();
    let mk = |n: &str| c.capture(&json!([task(n, json!({"project": "A"}))]), n, O).unwrap()["items"][0].clone();
    let (blk, open) = (mk("옛 막힌 일"), mk("옛 열린 일"));
    claim(&c, &blk).unwrap();
    post(&c, &blk, json!({"blocked_on": "키가 없다"})).unwrap();
    claim(&c, &open).unwrap();
    post(&c, &open, json!({"branch": "claude/x"})).unwrap();

    let note_reads = || {
        [
            notes(&c, &[], None, 50, None),
            notes(&c, &[], Some("qxold"), 50, None),
            notes(&c, &["회고"], None, 5, None),
            notes(&c, &["메모"], Some("qxold"), 200, None),
        ]
        .map(Result::unwrap)
    };
    let task_reads = || [info(&c, &blk), info(&c, &open), c.call("select core.work_board(null)")];
    let (n48, t48, f48) = (note_reads(), task_reads(), frame(&c));
    ck.check_d(
        "U1 048 에는 offset 인자도 kind 칸도 없다(옛 판이 맞다)",
        notes(&c, &[], None, 50, Some("0")).is_err()
            && reject(post(&c, &blk, json!({"kind": "hold"}))).as_deref() == Some("invalid_change")
            && kind_props(&f48).is_empty(),
        &f48["version"],
    );

    let up49 = migrate_upto(&db, Some(49));
    ck.check_d(
        "U2 049 만 새로 적용",
        up49.status.success() && stdout(&up49).contains("새로 적용 1개") && version(&db) == 49,
        last_line(&stdout(&up49)),
    );
    let n49 = note_reads();
    ck.check("U3 049 뒤에도 세 인자로 부른 노트 목록·찾기·태그 응답이 같다", n49 == n48);
    let paged = [notes(&c, &[], None, 7, Some("0")).unwrap(), notes(&c, &[], None, 7, Some("7")).unwrap()];
    ck.check(
        "U4 049 뒤에는 옛 노트를 offset 으로 이어 받는다",
        [item_ids(&paged[0]), item_ids(&paged[1])].concat()[..] == item_ids(&n48[0])[..14],
    );

    let up50 = migrate_upto(&db, Some(50));
    ck.check_d(
        "U5 050 만 새로 적용",
        up50.status.success() && stdout(&up50).contains("새로 적용 1개") && version(&db) == 50,
        last_line(&stdout(&up50)),
    );
    ck.check("U6 050 뒤에도 있던 일(막힌 일, 열린 일)과 작업판, 노트 목록이 그대로다", task_reads() == t48 && note_reads() == n48);
    let f50 = frame(&c);
    let mut want = f48["props"].as_array().unwrap().clone();
    want.push(json!({"name": "kind", "format": "select", "options": ["hold", "decision"]}));
    let logged = c.rows(&format!(
        "select actor, definition -> 'props' as props from core.type_events where name = core.work_frame() and version = {}",
        f50["version"]
    ));
    ck.check_d(
        "U7 작업 틀에 kind 칸이 맨 뒤에 하나 붙고, 판이 1 오르고, 틀 기록이 한 줄 남는다",
        f50["props"] == json!(want)
            && f50["version"].as_i64() == f48["version"].as_i64().map(|v| v + 1)
            && f50["events"].as_i64() == f48["events"].as_i64().map(|v| v + 1)
            && logged == json!([{"actor": "system", "props": want}]),
        format!("{} {logged}", f50["version"]),
    );

    // 원장을 거치지 않고 050 을 한 번 더 돌린다(손으로 다시 돌리거나 복원 뒤 다시 적용한 경우).
    let body = std::fs::read_to_string(format!("{DIR}/050_work_kind.sql")).unwrap();
    let again = c.run(&body);
    let f50b = frame(&c);
    ck.check_d("U8 050 을 다시 돌려도 kind 칸·판·틀 기록이 늘지 않는다", again.is_ok() && f50b == f50, &f50b["version"]);

    post(&c, &blk, json!({"kind": "decision"})).unwrap();
    let kp = info(&c, &blk)["props"].clone();
    ck.check_d(
        "U9 050 전에 막힌 일에 종류만 붙일 수 있고 이유는 그대로다",
        kp["kind"] == "decision" && kp["blocked_on"] == "키가 없다",
        &kp,
    );

    // 되돌림 호환: 050 을 모르는 옛 코드가 부르는 모양(글만 쓰기, 제목 고치기, 이유만 새로 쓰기, 풀기).
    post(&c, &blk, json!({})).unwrap();
    let v = info(&c, &blk)["version"].as_i64().unwrap();
    let renamed = c.update(id(&blk), v, &json!({"title": "옛 코드가 고친 제목"}), O);
    let kept = info(&c, &blk);
    ck.check_d(
        "U10 옛 코드가 글만 쓰거나 제목을 고쳐도 종류가 남는다",
        renamed.is_ok() && kept["title"] == "옛 코드가 고친 제목" && kept["props"]["kind"] == "decision" && kept["status"] == "blocked",
        format!("{:?} {}", reject(renamed), kept["props"]),
    );
    ck.check(
        "U11 일반 고치기로 모르는 종류를 넣으면 거절",
        reject(c.update(id(&blk), kept["version"].as_i64().unwrap(), &json!({"props": {"kind": "later"}}), O)).as_deref()
            == Some("invalid_props"),
    );
    post(&c, &blk, json!({"unblock": true})).unwrap();
    let freed = info(&c, &blk);
    ck.check_d(
        "U12 옛 코드가 풀면 이유와 종류가 함께 사라지고 todo 다",
        freed["status"] == "todo" && freed["props"].get("kind").is_none() && freed["props"].get("blocked_on").is_none(),
        &freed["props"],
    );
}

#[test]
fn upgrade_057() {
    let mut ck = Checks::new("recent_migrations G");
    let db = TestDb::empty("recent_guard");
    let c = Core::new(&db);
    let up56 = migrate_upto(&db, Some(56));
    ck.check_d("G0 001~056 만 적용", up56.status.success() && version(&db) == 56, last_line(&stdout(&up56)));

    c.seed_projects(&["A"]);
    let mk = |n: &str| c.capture(&json!([task(n, json!({"project": "A"}))]), n, O).unwrap()["items"][0].clone();
    let (blk, open) = (mk("옛 막힌 일"), mk("옛 열린 일"));
    claim(&c, &blk).unwrap();
    post(&c, &blk, json!({"blocked_on": "키가 없다"})).unwrap();
    claim(&c, &open).unwrap();
    post(&c, &open, json!({"branch": "claude/x"})).unwrap();
    c.run("update core.claims set until = now() - interval '1 minute';").unwrap();
    // 담당(mybot)이 아닌 봇이 쓴다
    let codex = |it: &Value, fields: Value| {
        c.try_call(&format!(
            "select core.work_post({}, {}, 'codex', 'c1', {}, {}::jsonb, null, '다른 봇의 글', false)",
            lit_str(&c.host),
            c.epoch,
            it["id"],
            lit_str(&fields.to_string())
        ))
    };
    let task_reads = || [info(&c, &blk), info(&c, &open), c.call("select core.work_board(null)")];
    let t56 = task_reads();
    ck.check(
        "G1 056 에서는 막힌 남의 일을 다른 봇이 못 푼다(옛 판이 맞다)",
        reject(codex(&blk, json!({"unblock": true}))).as_deref() == Some("not_claimed") && task_reads() == t56,
    );

    let up57 = migrate_upto(&db, Some(57));
    ck.check_d(
        "G2 057 만 새로 적용",
        up57.status.success() && stdout(&up57).contains("새로 적용 1개") && version(&db) == 57,
        last_line(&stdout(&up57)),
    );
    ck.check("G3 057 뒤에도 있던 일(막힌 일, 열린 일)과 작업판이 그대로다", task_reads() == t56);
    ck.check(
        "G4 057 뒤에도 막히지 않은 남의 일은 not_claimed 고 바뀌지 않는다",
        reject(codex(&open, json!({}))).as_deref() == Some("not_claimed") && task_reads() == t56,
    );
    let freed = codex(&blk, json!({"unblock": true}));
    let now = info(&c, &blk);
    ck.check_d(
        "G5 057 뒤에는 056 때 막힌 일을 다른 봇이 풀고, 담당은 옛 봇 그대로라 기한 지난 일이 된다",
        freed.is_ok() && now["status"] == "todo" && now["stage"] == "expired" && now["assignee"] == "mybot" && info(&c, &open) == t56[1],
        format!("{:?} {}", reject(freed), now["stage"]),
    );
}

/// 127 까지만 올린 DB 에 사람이 만든 「일기」 틀과 글이 이미 있어도 128 이 칸과 글을 그대로 두고 태그만 정하는지.
#[test]
fn upgrade_128() {
    let mut ck = Checks::new("recent_migrations T");
    let db = TestDb::empty("recent_type_tags");
    let c = Core::new(&db);
    let before = migrate_upto(&db, Some(127));
    ck.check_d("T0 127 까지만 적용", before.status.success() && version(&db) == 127, last_line(&stdout(&before)));
    c.run(
        "insert into core.types (name, kind, props, updated_by) values ('일기', 'note', '[{\"name\": \"날씨\", \"format\": \"text\"}]', 'mybot'); \
         insert into core.type_events (name, version, actor, definition) values ('일기', 1, 'mybot', '{}');",
    )
    .unwrap();
    let old =
        c.capture(&json!([{"kind": "note", "type": "일기", "title": "옛 일기", "tags": ["메모"]}]), "old", O).unwrap()["items"][0].clone();
    let up = migrate_upto(&db, Some(128));
    ck.check_d("T1 128 만 새로 적용", up.status.success() && version(&db) == 128, last_line(&stdout(&up)));
    let now = c.rows(
        "select t.props, t.tags, t.version, (select count(*) from core.type_events e where e.name = t.name) as events \
         from core.types t where t.name = '일기'",
    )[0]
    .clone();
    ck.check_d(
        "T2 있던 틀은 칸과 판이 그대로이고 태그만 정해진다",
        now == json!({"props": [{"name": "날씨", "format": "text"}], "tags": ["민감"], "version": 1, "events": 1}),
        now.to_string(),
    );
    ck.check("T3 있던 글의 태그는 그대로다", c.scalar(&format!("select tags::text from core.items where id = {}", old["id"])) == "{메모}");
}

#[test]
fn upgrade_061() {
    let mut ck = Checks::new("recent_migrations W");
    let db = TestDb::empty("recent_window");
    let c = Core::new(&db);
    let up60 = migrate_upto(&db, Some(60));
    ck.check_d("W0 001~060 만 적용", up60.status.success() && version(&db) == 60, last_line(&stdout(&up60)));

    let note = |title: &str| json!({"kind": "note", "title": title, "tags": ["메모"]});
    let say = |key: &str, text: &str, items: Value| c.capture(&items, key, Opt { text: Some(text), ..O }).unwrap();
    let short = "qxwin 이 든 짧은 말";
    // 1만 자. 낱말은 9,002자째부터라 다섯째 조각(8,001자째부터)에 있다
    let long = format!("{} qxwin {}", "가".repeat(9000), "나".repeat(993));
    say("win-short", short, json!([note("짧은 글"), note("같은 말의 둘째 글")]));
    let long_doc = say("win-long", &long, json!([note("긴 글")]))["document_id"].clone();
    let other = say("win-other", "다른 말", json!([note("고친 글")]))["items"][0].clone();
    let said = "고치면서 한 말에 qxwin 이 있다";
    c.update(
        id(&other),
        other["version"].as_i64().unwrap(),
        &json!({"title": "고친 글 2"}),
        Opt { key: Some("win-upd"), text: Some(said), ..O },
    )
    .unwrap();
    let lines = || c.rows("select item_id, document_id, title, score from search.find_items('qxwin', 20)");
    let texts = || {
        let rows = c.rows("select document_id, document_text from search.find_items('qxwin', 20)");
        let of = |long: bool| -> Vec<String> {
            let all = rows.as_array().unwrap().iter();
            all.filter(|r| (r["document_id"] == long_doc) == long).map(|r| r["document_text"].as_str().unwrap().to_owned()).collect()
        };
        (of(true), of(false))
    };
    let (l60, (long60, short60)) = (lines(), texts());
    ck.check_d(
        "W1 060 은 네 줄(같은 말의 두 글, 긴 글, 고치면서 한 말)을 찾고 긴 글은 원문 전체를 준다(옛 판이 맞다)",
        l60.as_array().unwrap().len() == 4
            && long60 == [long.clone()]
            && short60 == [said, short, short]
            && c.try_call("select to_jsonb(search.excerpt('가', '가'))").is_err(),
        &l60,
    );

    let up61 = migrate_upto(&db, Some(61));
    ck.check_d(
        "W2 061 만 새로 적용",
        up61.status.success() && stdout(&up61).contains("새로 적용 1개") && version(&db) == 61,
        last_line(&stdout(&up61)),
    );
    let (long61, short61) = texts();
    ck.check_d("W3 061 뒤에도 찾은 줄의 항목, 원문, 점수, 순서가 그대로다", lines() == l60, lines());
    // 조각 안에서 낱말은 1,002자째다. 150자 앞(원문의 8,852자째)부터 600자다
    let window: String = long.chars().skip(8851).take(600).collect();
    ck.check_d(
        "W4 061 뒤에는 긴 글만 낱말 150자 앞부터 600자로 오고, 짧은 글은 원문 그대로다",
        long61 == [window] && short61 == short60,
        format!("{:?}", long61.iter().map(|t| t.chars().count()).collect::<Vec<_>>()),
    );
    let cut = c.scalar(&format!("select search.excerpt(text, 'qxwin') from core.documents where id = {long_doc}"));
    let whole = c.scalar("select search.excerpt(text, 'qxwin') from core.documents where source_key = 'win-short'");
    ck.check_d(
        "W5 발췌는 낱말을 가운데 둔 160자와 양쪽 …, 짧은 말은 그대로다",
        cut == format!("…{} qxwin {}…", "가".repeat(77), "나".repeat(76)) && whole == short,
        &cut,
    );
}

/// 스키마 지문. 함수 본문, 열, 제약, 색인, 트리거, 뷰, 씨앗 틀, 원장.
fn fingerprint(db: &TestDb) -> Vec<(&'static str, String)> {
    const IN: &str = "in ('kb', 'ops', 'search', 'core')";
    let parts: [(&str, String); 8] = [
        (
            "함수",
            format!(
                "select coalesce(string_agg(pg_get_functiondef(p.oid), E'\\n' order by p.oid::regprocedure::text), '') \
                 from pg_proc p join pg_namespace n on n.oid = p.pronamespace where n.nspname {IN} and p.prokind in ('f', 'p')"
            ),
        ),
        (
            "열",
            format!(
                "select coalesce(string_agg(concat_ws(' ', table_schema, table_name, ordinal_position, column_name, data_type, udt_name, \
                 is_nullable, column_default, is_generated, generation_expression), E'\\n' order by table_schema, table_name, ordinal_position), '') \
                 from information_schema.columns where table_schema {IN}"
            ),
        ),
        (
            "제약",
            format!(
                "select coalesce(string_agg(concat_ws(' ', n.nspname, c.conrelid::regclass, c.conname, pg_get_constraintdef(c.oid)), E'\\n' \
                 order by n.nspname, c.conrelid::regclass::text, c.conname), '') \
                 from pg_constraint c join pg_namespace n on n.oid = c.connamespace where n.nspname {IN}"
            ),
        ),
        (
            "색인",
            format!(
                "select coalesce(string_agg(indexdef, E'\\n' order by schemaname, indexname), '') from pg_indexes where schemaname {IN}"
            ),
        ),
        (
            "트리거",
            format!(
                "select coalesce(string_agg(pg_get_triggerdef(t.oid), E'\\n' order by c.relname, t.tgname), '') \
                 from pg_trigger t join pg_class c on c.oid = t.tgrelid join pg_namespace n on n.oid = c.relnamespace \
                 where n.nspname {IN} and not t.tgisinternal"
            ),
        ),
        (
            "뷰",
            format!(
                "select coalesce(string_agg(concat_ws(' ', schemaname, viewname, definition), E'\\n' order by schemaname, viewname), '') from pg_views where schemaname {IN}"
            ),
        ),
        (
            "틀",
            "select coalesce(string_agg(concat_ws(' ', name, kind, version, props::text), E'\\n' order by name), '') from core.types"
                .to_owned(),
        ),
        (
            "원장",
            "select string_agg(concat_ws(' ', version, name, sha256), E'\\n' order by version) from public.schema_migrations".to_owned(),
        ),
    ];
    parts.into_iter().map(|(name, sql)| (name, db.admin(&sql))).collect()
}

#[test]
fn stepwise_equals_oneshot() {
    let mut ck = Checks::new("recent_migrations S");
    // 번호는 이어지지 않는다(034 가 없다). 파일 이름의 번호를 그대로 쓴다.
    let mut numbers: Vec<i64> =
        std::fs::read_dir(DIR).unwrap().flatten().filter_map(|e| e.file_name().to_string_lossy().get(..3)?.parse().ok()).collect();
    numbers.sort();
    let n = numbers.len();
    let whole = TestDb::migrated("recent_whole");
    let steps = TestDb::empty("recent_steps");
    let odd: Vec<String> = numbers
        .iter()
        .filter_map(|&v| {
            let out = migrate_upto(&steps, Some(v));
            let said = stdout(&out);
            (!(out.status.success() && said.contains("새로 적용 1개") && version(&steps) == v))
                .then(|| format!("{v:03}: {}", last_line(&said)))
        })
        .collect();
    ck.check_d(format!("S1 마이그레이션 {n}개를 하나씩 올리면 번마다 하나만 새로 적용된다"), odd.is_empty(), odd.join(" / "));
    let (a, b) = (fingerprint(&whole), fingerprint(&steps));
    let differ: Vec<&str> = a.iter().zip(&b).filter(|(x, y)| x.1 != y.1).map(|(x, _)| x.0).collect();
    ck.check_d(
        "S2 하나씩 올린 DB 와 한꺼번에 올린 DB 는 함수·열·제약·색인·트리거·뷰·씨앗 틀·원장이 같다",
        differ.is_empty() && a.iter().all(|p| !p.1.is_empty() || p.0 == "트리거" || p.0 == "뷰"),
        differ.join(", "),
    );
    let again = steps.migrate(&engram_testkit::db::base().path);
    ck.check_d(
        "S3 다 올린 뒤 다시 돌리면 0개고 스키마가 그대로다",
        again.status.success() && stdout(&again).contains("새로 적용 0개") && fingerprint(&steps) == b,
        last_line(&stdout(&again)),
    );
}
