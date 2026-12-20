//! 시험 DB 와 가짜 모델 서버만 쓴다.

mod common;

use std::collections::BTreeSet;
use std::fs::File;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{Api, Core, chars, count_missing, ids, pick, q, s, start_api, strs, truthy, with, without};
use engram_core::pg::lit_str;
use engram_testkit::db::{TestDb, base};
use engram_testkit::fake::{Fake, Reply, Req};
use engram_testkit::proc::{cargo_bin, free_port};
use engram_testkit::{Checks, Tmp, Value, json};

const EVIL: &[(&str, &str)] = common::EVIL;

fn ready() -> Reply {
    Reply::json(200, &json!({"ok": true, "embed": true, "rerank": true}))
}

fn vectors(texts: &Value, v: &Value) -> Value {
    json!({"vectors": texts.as_array().unwrap().iter().map(|_| v.clone()).collect::<Vec<_>>()})
}

/// 첫 칸만 1 인 1024차원 벡터(`[1.0] + [0.0] * 1023`). `at` 이 1 이면 둘째 칸.
fn unit(at: usize) -> Value {
    Value::Array((0..1024).map(|i| json!(if i == at { 1.0 } else { 0.0 })).collect())
}

/// `ReadyModels`. GET 만 받는다. 다른 방식은 501.
fn ready_models(r: &Req) -> Option<Reply> {
    Some(if r.method == "GET" { ready() } else { Reply::bytes(501, "text/html", "Unsupported method") })
}

/// `SlowModels`(delay 초 자고 글마다 0.1 벡터), delay 0 이면 `QuickModels`.
fn slow_models(delay: u64) -> impl Fn(&Req) -> Option<Reply> + Send + Sync {
    move |r| {
        if r.method == "GET" {
            return Some(ready());
        }
        let texts = r.json()["texts"].clone();
        std::thread::sleep(Duration::from_secs(delay));
        Some(Reply::json(200, &vectors(&texts, &Value::Array(vec![json!(0.1); 1024]))))
    }
}

/// `str` 앞 n 글자.
fn head(t: &str, n: usize) -> String {
    t.chars().take(n).collect()
}

/// `json.dumps(v, ensure_ascii=False)` 의 바이트 수. 구분자가 `", "`, `": "` 다.
fn py_dumps_len(v: &Value) -> usize {
    let v = engram_core::json::loads(&v.to_string()).unwrap();
    engram_core::json::dumps(&v, false, false).len()
}

#[test]
fn core_api() {
    let mut c = Checks::new("core_api");
    let db = TestDb::migrated("core_api");
    let core = Core::new(&db);
    let count = || core.counts();
    core.seed_projects(&["engram", "가계부", "Engram 화면"]);
    let work = Tmp::new("core-api");
    let actors = || ("engram_actors", strs(&["mybot", "user"]));
    let conf = common::conf(&work, "engram.toml", &[actors(), ("owner_actor", s("user"))]);
    let log_path = work.join("api.log");
    let log = File::create(&log_path).unwrap();
    let logged = || std::fs::read_to_string(&log_path).unwrap();
    let host = base().primary_host().to_owned();
    let me = [("ENGRAM_SELF_HOST", host.as_str())];
    let models_env = [("ENGRAM_SELF_HOST", host.as_str()), ("ENGRAM_MODELS", "1")];
    let models_conf =
        |name: &str, url: String| common::conf(&work, name, &[actors(), ("models", toml::Value::Boolean(true)), ("models_url", s(&url))]);
    let mut procs: Vec<Api> = Vec::new();
    let api = start_api(&conf, &db.name, &me, Some(&log));
    let today = common::today_kst();
    let item = |id: i64| core.call(&format!("select core.item({id})"));
    let latest_doc =
        |id: i64| core.scalar(&format!("select document_id from core.item_events where item_id = {id} order by version desc limit 1"));

    let cap = json!({"actor": "mybot", "source_key": "mybot:chat1:msg1", "said_by": "user",
        "text": "오늘 엔그램 관련해서 프로젝트 뒤집었다가 다시 해서 너무 힘들었다.",
        "items": [{"kind": "task", "title": "엔그램 다시 세우기", "project": "engram", "day": today},
                  {"kind": "note", "title": "엔그램 뒤집었다 다시 함", "tags": ["회고"]}]});
    let (st, first) = api.post("/capture", &cap);
    let kinds: Vec<&Value> = first["items"].as_array().map_or_else(Vec::new, |a| a.iter().map(|i| &i["kind"]).collect());
    c.check_d(
        "A1 새로 남기기 201, 할 일과 메모",
        st == 201 && !truthy(&first["replayed"]) && kinds == [&json!("task"), &json!("note")],
        st,
    );
    let (task_id, note_id) = (ids(&first["items"])[0], ids(&first["items"])[1]);
    let word = "엔그램";
    let (st, found) = api.get(&format!("/find?q={}", q(word)));
    let rows = found["rows"].as_array().cloned().unwrap_or_default();
    let matched: Vec<&Value> = rows.iter().filter(|r| [task_id, note_id].contains(&r["item_id"].as_i64().unwrap_or(-1))).collect();
    let set = |vs: Vec<&Value>| vs.into_iter().map(|v| v.to_string()).collect::<BTreeSet<_>>();
    c.check_d(
        "F1 find 는 엔그램으로 할 일과 메모, 같은 document_id, 발췌는 할 일이 원문(짧은 한 줄이라 원문과 같다)이고 메모는 지금 글(제목), document_text 는 없다",
        st == 200
            && set(matched.iter().map(|r| &r["item_id"]).collect()) == set(vec![&json!(task_id), &json!(note_id)])
            && matched.len() == 2
            && set(matched.iter().map(|r| &r["document_id"]).collect()).len() == 1
            && matched[0]["document_id"] == first["document_id"]
            && set(matched.iter().map(|r| &r["excerpt"]).collect()) == set(vec![&cap["text"], &cap["items"][1]["title"]])
            && !rows.iter().any(|r| r.get("document_text").is_some()),
        json!(rows),
    );
    let found_id = matched.first().map_or(-1, |r| r["item_id"].as_i64().unwrap_or(-1));
    let (st, got) = api.get(&format!("/item?id={found_id}"));
    let missing = api.get("/item?id=999999");
    let bad_id = api.get("/item?id=abc");
    c.check_d(
        "I1 GET /item 은 find 의 item_id 로 core.item 에 쪽 칸만 더한 것(짧은 본문은 1/1쪽), 없는 id 는 404 not_found, id=abc 는 400",
        st == 200
            && got == with(&item(found_id), json!({"body_parts": 1, "body_part": 1}))
            && got["id"] == found_id
            && missing == (404, json!({"error": "not_found"}))
            && bad_id.0 == 400
            && bad_id.1["error"] == "bad_request",
        format!("{st} {missing:?} {bad_id:?}"),
    );
    let (st, other) = api.post(
        "/capture",
        &json!({"actor": "user", "source_key": "user:same-text", "said_by": "user", "text": cap["text"],
                "items": [{"kind": "task", "title": "다른 제목", "day": "2099-01-01"}]}),
    );
    let new_id = ids(&other["items"]).first().copied().unwrap_or(-1);
    let (s2, found) = api.get(&format!("/find?q={}", q(word)));
    let by = |id: i64| found["rows"].as_array().and_then(|a| a.iter().find(|r| r["item_id"] == id)).cloned();
    c.check_d(
        "F2 find 는 같은 글의 다른 행위자 항목을 더하고 document_id 는 다르다",
        st == 201
            && s2 == 200
            && [task_id, note_id, new_id].iter().all(|&i| by(i).is_some())
            && by(new_id).is_some_and(|r| r["document_id"] != first["document_id"]),
        &found["rows"],
    );
    let mut said: Vec<(Value, (&str, &str))> = Vec::new();
    for (key, actor, said_by, items) in
        [("mybot:who1", "mybot", "user", vec!["qxprov 첫 메모", "qxprov 둘째 메모"]), ("user:who2", "user", "bot", vec!["qxprov 봇 메모"])]
    {
        let (_, made) = api.post(
            "/capture",
            &json!({"actor": actor, "source_key": key, "said_by": said_by, "text": format!("qxprov {key}"),
                    "occurred_at": "2026-03-05T09:00:00+09:00",
                    "items": items.iter().map(|t| json!({"kind": "note", "title": t})).collect::<Vec<_>>()}),
        );
        said.push((made["document_id"].clone(), (said_by, actor)));
    }
    let (st, found) = api.get("/find?q=qxprov");
    let rows = found["rows"].as_array().cloned().unwrap_or_default();
    let (s2, none) = api.get("/find?q=qxprovnone");
    let said_of = |doc: &Value| said.iter().find(|(d, _)| d == doc).map(|x| x.1);
    c.check_d(
        "F2b find 의 줄마다 said_by·actor 가 자기 원문의 값이다(원문 둘, 한 원문의 두 항목 줄 모두), 찾은 게 없으면 빈 목록",
        st == 200
            && rows.len() == 3
            && set(rows.iter().map(|r| &r["document_id"]).collect()) == set(said.iter().map(|x| &x.0).collect())
            && rows.iter().all(|r| said_of(&r["document_id"]).is_some_and(|(sb, a)| r["said_by"] == sb && r["actor"] == a))
            && (s2, none.clone()) == (200, json!({"rows": [], "partial": false})),
        format!("{st} {rows:?} {s2} {none}"),
    );
    // 노트는 원문이 아니라 지금 제목·본문으로 찾는다. 할 일은 예전처럼 원문으로 찾는다
    let now_cap = with(
        &cap,
        json!({"source_key": "now-note", "said_by": "bot", "text": "qxnoteold 처음에 한 말",
               "items": [{"kind": "note", "title": "지금 글 노트", "body": "qxnotefirst 처음 본문"},
                         {"kind": "task", "title": "지금 글 할 일", "day": today}]}),
    );
    let made = api.post("/capture", &now_cap).1;
    let (now_note, now_task) = (ids(&made["items"])[0], ids(&made["items"])[1]);
    let hit = |w: &str| -> Vec<(i64, Value, Value)> {
        api.get(&format!("/find?q={w}")).1["rows"].as_array().map_or_else(Vec::new, |a| {
            a.iter().map(|r| (r["item_id"].as_i64().unwrap_or(-1), r["document_id"].clone(), r["excerpt"].clone())).collect()
        })
    };
    let by_old = hit("qxnoteold");
    let by_first = hit("qxnotefirst");
    // 화면에서 고치듯 원문 없이 본문만 바꾼다
    let (s_edit, _) =
        api.put("/item", &json!({"actor": "mybot", "id": now_note, "expected_version": 1, "changes": {"body": "qxnotesecond 고친 본문"}}));
    let (gone_first, by_second) = (hit("qxnotefirst"), hit("qxnotesecond"));
    c.check_d(
        "N1 노트는 지금 제목·본문으로 찾는다: 원문에만 있는 말로는 할 일만 나오고, 원문 없이 고치면 옛 본문의 말로는 안 나오고 \
         새 본문의 말로 나오며 발췌도 지금 글이고 document_id 는 처음 원문이다",
        by_old.iter().map(|r| r.0).collect::<Vec<_>>() == [now_task]
            && by_first.iter().map(|r| r.0).collect::<Vec<_>>() == [now_note]
            && s_edit == 200
            && gone_first.is_empty()
            && by_second == [(now_note, made["document_id"].clone(), json!("qxnotesecond 고친 본문"))],
        format!("{by_old:?} {by_first:?} {s_edit} {gone_first:?} {by_second:?}"),
    );

    let (st, b) = api.get("/find");
    c.check_d("F3 find 에 q 없음 400 bad_request", st == 400 && b["error"] == "bad_request", &b);
    let n0 = count();
    let (st, again) = api.post("/capture", &cap);
    c.check(
        "A2 같은 출처키 다시 보내기 200 replayed, 같은 id, 행 수 그대로",
        st == 200 && truthy(&again["replayed"]) && ids(&again["items"]) == [task_id, note_id] && count() == n0,
    );
    let (st, b) = api.post("/capture", &with(&cap, json!({"text": "다른 말"})));
    c.check("A3 같은 출처키·다른 내용 409 source_key_reused", st == 409 && b["error"] == "source_key_reused" && count() == n0);
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let future = engram_testkit::time::Dt(unix + 600).fmt("%Y-%m-%dT%H:%M:%SZ");
    let bad = [
        ("모르는 actor", with(&cap, json!({"source_key": "b1", "actor": "mallory"})), "unknown_actor"),
        ("said_by 없음", with(&without(&cap, "said_by"), json!({"source_key": "b2"})), "bad_request"),
        ("items 없음", with(&cap, json!({"source_key": "b3", "items": []})), "bad_request"),
        ("잘못된 항목", with(&cap, json!({"source_key": "b4", "items": [{"kind": "event", "title": "날짜 없음"}]})), "invalid_change"),
        ("미래 시각", with(&cap, json!({"source_key": "b5", "occurred_at": future})), "future_occurred_at"),
        ("오프셋 없음", with(&cap, json!({"source_key": "b6", "occurred_at": "2026-03-10T09:00:00"})), "invalid_occurred_at"),
    ];
    let got: Vec<(&str, (u16, Value), &str)> = bad.iter().map(|(k, body, code)| (*k, api.post("/capture", body), *code)).collect();
    c.check_d(
        "A4 잘못된 남기기는 400 과 이유 코드, 행 수 그대로",
        got.iter().all(|(_, r, code)| r.0 == 400 && r.1["error"] == *code) && count() == n0,
        format!("{:?}", got.iter().filter(|g| g.1.0 != 400).collect::<Vec<_>>()),
    );

    // 규칙에 걸리는 값은 여기서 이어 붙여 만든다. 저장소에 진짜처럼 보이는 값을 두지 않는다.
    let samples = [
        ("private_key", "-----BEGIN ".to_owned() + "RSA PRIVATE KEY-----\nabc"),
        ("github_token", "gh".to_owned() + "p_" + &"A1".repeat(18)),
        ("api_key", "s".to_owned() + "k-" + "proj" + &"x9".repeat(12)),
        ("aws_access_key", "AK".to_owned() + "IA" + "ABCDEFGH23456789"),
        ("slack_token", "xo".to_owned() + "xb-" + "1234567890-abc"),
        ("password", "db pass".to_owned() + "word=" + "hunter2"),
    ];
    let place = |i: usize, v: &str| match i % 3 {
        0 => json!({"text": v}),
        1 => json!({"items": [{"kind": "note", "title": v}]}),
        _ => json!({"items": [{"kind": "note", "title": "x", "tags": [v]}]}),
    };
    let mut hits = Vec::new();
    for (i, (rule, value)) in samples.iter().enumerate() {
        let (st, b) = api.post("/capture", &with(&with(&cap, json!({"source_key": format!("sec{i}")})), place(i, value)));
        let keys: BTreeSet<&str> = b.as_object().map_or_else(BTreeSet::new, |o| o.keys().map(String::as_str).collect());
        hits.push(st == 422 && b["rule"] == *rule && keys == BTreeSet::from(["error", "rule"]));
    }
    let (st, b) = api.put("/item", &json!({"actor": "mybot", "id": task_id, "expected_version": 1, "changes": {"body": samples[1].1}}));
    hits.push(st == 422 && b["rule"] == "github_token");
    let text = logged();
    c.check_d(
        "A5 비밀값은 규칙마다 422 와 규칙 이름만, 원문·기록 그대로, 로그에 값 없음",
        hits.iter().all(|h| *h)
            && count() == n0
            && samples.iter().all(|(_, v)| !text.contains(v.as_str()))
            && samples.iter().all(|(r, _)| text.contains(&format!("secret {r}"))),
        format!("{hits:?}"),
    );
    let plain = api.post(
        "/capture",
        &with(&cap, json!({"source_key": "plain", "said_by": "bot", "text": "비밀번호 바꾸기, task-runner 정리, password 재설정", "items": [{"kind": "note", "title": "봇이 쓴 메모"}]})),
    );
    c.check_d("A6 비밀값이 아닌 말은 받음", plain.0 == 201, plain.0);
    // 응답 한 줄 로그는 상태 코드 뒤에 걸린 시간(밀리초)을 적는다. 느린 경로를 로그만 보고 찾는다
    let text = logged();
    let timed = |want: &str| {
        text.lines().filter_map(|l| l.split_once(want)).any(|(_, rest)| {
            rest.split(' ')
                .next()
                .and_then(|t| t.strip_suffix("ms"))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
    };
    c.check_d("A7 로그 줄에 걸린 시간", timed(" POST /capture 201 ") && timed(" POST /capture 422 "), text.lines().last().unwrap_or(""));
    // 찾기는 전체 시간 뒤에 SQL 과 순서 매기기(모델)에 걸린 시간을 따로 적는다
    let find_line = text.lines().find_map(|l| l.split_once(" GET /find 200 ")).map_or("", |(_, rest)| rest);
    let ms = |t: &str, lead: &str| {
        t.strip_prefix(lead).and_then(|t| t.strip_suffix("ms")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let parts: Vec<&str> = find_line.split(' ').collect();
    c.check_d(
        "A7b 찾기 로그 줄 끝에 sql 과 rank 밀리초",
        parts.len() == 3 && ms(parts[0], "") && ms(parts[1], "sql=") && ms(parts[2], "rank="),
        find_line,
    );

    let (st, b) = api.put(
        "/item",
        &json!({"actor": "mybot", "id": task_id, "expected_version": 1, "changes": {"status": "done"}, "source_key": "mybot:chat1:msg2", "text": "1번 끝."}),
    );
    c.check_d(
        "B1 맞는 버전 200, 고친 뒤 상태",
        st == 200 && b["item"]["status"] == "done" && b["item"]["version"] == 2 && !truthy(&b["noop"]) && b["superseded"] == json!([]),
        st,
    );
    let (st, b) = api.put("/item", &json!({"actor": "mybot", "id": task_id, "expected_version": 1, "changes": {"title": "LOST"}}));
    c.check_d(
        "B2 낡은 버전 409 version_conflict 와 지금 상태",
        st == 409 && b["error"] == "version_conflict" && b["item"]["version"] == 2 && b["item"]["title"] == "엔그램 다시 세우기",
        st,
    );
    let upd = json!({"actor": "mybot", "id": task_id, "expected_version": 2});
    let n0 = count();
    let bad = [
        ("모르는 actor", with(&upd, json!({"actor": "mallory", "changes": {"status": "todo"}})), "unknown_actor"),
        ("할 일에 active", with(&upd, json!({"changes": {"status": "active"}})), "invalid_change"),
        ("changes 없음", upd.clone(), "bad_request"),
        ("출처키만", with(&upd, json!({"changes": {"status": "todo"}, "source_key": "k"})), "bad_request"),
        ("만들기 전", with(&upd, json!({"changes": {"status": "todo"}, "occurred_at": "2026-01-01T09:00:00+09:00"})), "before_creation"),
        ("id 없음", with(&upd, json!({"id": "1", "changes": {"status": "todo"}})), "bad_request"),
    ];
    let got: Vec<(&str, (u16, Value), &str)> = bad.iter().map(|(k, body, code)| (*k, api.put("/item", body), *code)).collect();
    c.check_d(
        "B3 잘못된 바꾸기는 400 과 이유 코드, 행 수 그대로",
        got.iter().all(|(_, r, code)| r.0 == 400 && r.1["error"] == *code) && count() == n0,
        format!("{:?}", got.iter().filter(|g| g.1.0 != 400 || g.1.1["error"] != g.2).collect::<Vec<_>>()),
    );
    let (st, b) = api.put("/item", &json!({"actor": "mybot", "id": 999999, "expected_version": 1, "changes": {"status": "done"}}));
    c.check("B4 없는 항목 404 not_found", st == 404 && b["error"] == "not_found");
    let item_body = |changes: &str| {
        format!("{{\"actor\": \"mybot\", \"id\": {task_id}, \"expected_version\": 2, \"changes\": {changes}}}").into_bytes()
    };
    let n0 = count();
    let todo = json!({"status": "todo"});
    let bad: Vec<(&str, &str, &str, Option<Vec<u8>>)> = vec![
        ("버전 2^31", "PUT", "/item", Some(with(&upd, json!({"expected_version": 1u64 << 31, "changes": todo})).to_string().into_bytes())),
        ("20자리 id", "PUT", "/item", Some(with(&upd, json!({"id": 10u64.pow(19), "changes": todo})).to_string().into_bytes())),
        ("NaN", "PUT", "/item", Some(item_body("{\"title\": NaN}"))),
        ("Infinity", "PUT", "/item", Some(item_body("{\"body\": Infinity}"))),
        ("-Infinity", "PUT", "/item", Some(item_body("{\"body\": -Infinity}"))),
        ("1e400", "PUT", "/item", Some(item_body("{\"body\": 1e400}"))),
        ("값에 NUL", "PUT", "/item", Some(with(&upd, json!({"changes": {"title": "a\u{0}b"}})).to_string().into_bytes())),
        ("키에 NUL", "PUT", "/item", Some(with(&upd, json!({"changes": {"ti\u{0}tle": "a"}})).to_string().into_bytes())),
        ("남기기에 NUL", "POST", "/capture", Some(with(&cap, json!({"source_key": "nul", "text": "a\u{0}b"})).to_string().into_bytes())),
        ("주소에 NUL", "GET", "/project?name=%00", None),
    ];
    let got: Vec<(&str, (u16, Value))> = bad.iter().map(|(k, m, p, b)| (*k, api.bytes(m, p, b.as_deref(), &[]))).collect();
    let edge = (
        api.put("/item", &with(&upd, json!({"id": i64::MAX, "changes": todo}))).0,
        api.put("/item", &with(&upd, json!({"expected_version": (1i64 << 31) - 1, "changes": todo}))).0,
    );
    c.check_d(
        "B6 정수 범위 밖·NaN·Infinity·NUL 은 400 bad_request 와 이유, 행 수 그대로, 범위 끝 값은 받음",
        got.iter().all(|(_, v)| v.0 == 400 && v.1["error"] == "bad_request" && truthy(&v.1["detail"]))
            && count() == n0
            && edge == (404, 409),
        format!("{:?} {edge:?}", got.iter().filter(|g| g.1.0 != 400).collect::<Vec<_>>()),
    );
    let (_, made) = api.post(
        "/capture",
        &with(&cap, json!({"source_key": "s8", "occurred_at": "2026-03-10T09:00:00+09:00", "items": [{"kind": "task", "title": "S8", "day": "2026-03-10"}]})),
    );
    let s8 = ids(&made["items"])[0];
    api.put("/item", &json!({"actor": "mybot", "id": s8, "expected_version": 1, "changes": {"status": "blocked"}, "occurred_at": "2026-03-11T09:00:00+09:00"}));
    let (st, b) = api.put("/item", &json!({"actor": "mybot", "id": s8, "expected_version": 2, "changes": {"status": "done"}, "occurred_at": "2026-03-10T21:00:00+09:00"}));
    c.check_d(
        "B5 늦게 온 과거 완료: 200, 지금 상태 막힘, superseded",
        st == 200 && b["item"]["status"] == "blocked" && b["superseded"] == json!(["status"]),
        &b["superseded"],
    );

    let (st, t) = api.get("/today");
    let types: BTreeSet<&str> =
        t["changes"].as_array().map_or_else(BTreeSet::new, |a| a.iter().filter_map(|x| x["type"].as_str()).collect());
    c.check_d(
        "R1 오늘: 끝낸 할 일은 누가와 함께 done, 메모는 notes, 변경 기록에 원문과 기록",
        st == 200
            && t["date"] == today.as_str()
            && ids(&t["done"]) == [task_id]
            && t["done"][0]["done_by"] == "mybot"
            && ids(&t["notes"]).contains(&note_id)
            && types.contains("document")
            && types.contains("event"),
        st,
    );
    let j = &t["journal"];
    c.check_d(
        "R2 저널: 한 일 = 끝낸 할 일, 남긴 말 = 사용자 말에서 나온 메모, 안 끝난 일 = open",
        ids(&j["done"]) == [task_id] && ids(&j["said"]) == [note_id] && j["open"] == t["open"],
        format!("{:?} {:?}", ids(&j["done"]), ids(&j["said"])),
    );
    let key = |it: &Value| (it["project"].is_null(), it["project"].as_str().unwrap_or("").to_owned(), it["id"].as_i64().unwrap_or(-1));
    let (s1, t1) = api.get("/today?changes_limit=1");
    let (s2, _) = api.get("/today?changes_limit=x");
    let mut sorted: Vec<Value> = t["done"].as_array().into_iter().chain(t["open"].as_array()).flatten().cloned().collect();
    sorted.sort_by_key(key);
    let changes = t["changes"].as_array().cloned().unwrap_or_default();
    let mut newest = changes.clone();
    newest.sort_by(|a, b| b["received_at"].as_str().cmp(&a["received_at"].as_str()));
    let nos: Vec<i64> = t["tasks"].as_array().map_or_else(Vec::new, |a| a.iter().map(|it| it["no"].as_i64().unwrap_or(-1)).collect());
    c.check_d(
        "R8 할 일은 표시 순서와 번호 no, 변경 기록은 최근 것부터 changes_limit 개와 전체 개수",
        t["tasks"] == Value::Array(sorted)
            && nos == (1..=nos.len() as i64).collect::<Vec<_>>()
            && t["changes_total"] == changes.len()
            && changes.len() > 1
            && changes == newest
            && s1 == 200
            && t1["changes"] == json!(changes[..1.min(changes.len())])
            && t1["changes_total"] == t["changes_total"]
            && s2 == 400,
        format!("{s1} {s2} {} {nos:?}", t["changes_total"]),
    );
    let (s3, lite) = api.get("/today?only=open,events");
    let (s4, _) = api.get("/today?only=open,changes");
    c.check_d(
        "R8b only=open,events 는 날짜와 그 두 칸만, 줄은 전체 답과 같고 답은 더 작다. 고를 수 없는 칸은 400",
        s3 == 200
            && lite
                .as_object()
                .is_some_and(|o| o.keys().map(String::as_str).collect::<BTreeSet<_>>() == BTreeSet::from(["date", "events", "open"]))
            && [&lite["date"], &lite["open"], &lite["events"]] == [&t["date"], &t["open"], &t["events"]]
            && lite.to_string().len() < t.to_string().len()
            && s4 == 400,
        format!("{s3} {s4} {lite}"),
    );
    let (st, d10) = api.get("/day?date=2026-03-10");
    let (s2, d11) = api.get("/day?date=2026-03-11");
    c.check_d(
        "R3 지난 날: 3/10 에 완료, 3/11 에 막힘으로 넘어감, 저널 포함",
        st == 200
            && s2 == 200
            && ids(&d10["done"]) == [s8]
            && ids(&d11["open"]) == [s8]
            && truthy(&d11["open"][0]["blocked"])
            && ids(&d10["journal"]["done"]) == [s8]
            && d10["tasks"][0]["no"] == 1,
        format!("{st} {s2}"),
    );
    let (_, made) = api.post(
        "/capture",
        &with(&cap, json!({"source_key": "redo", "occurred_at": "2026-03-20T09:00:00+09:00", "items": [{"kind": "task", "title": "다시 완료한 일", "day": "2026-03-20"}]})),
    );
    let redo = ids(&made["items"])[0];
    for (v, (st, at)) in [("done", "2026-03-20T21:00"), ("todo", "2026-03-21T09:00"), ("done", "2026-03-21T10:00")].into_iter().enumerate()
    {
        api.put("/item", &json!({"actor": "mybot", "id": redo, "expected_version": v + 1, "changes": {"status": st}, "occurred_at": format!("{at}:00+09:00")}));
    }
    let (_, r20) = api.get("/day?date=2026-03-20");
    let (_, r21) = api.get("/day?date=2026-03-21");
    let done_at = |d: &Value| -> Vec<Value> {
        d["done"].as_array().map_or_else(Vec::new, |a| a.iter().filter(|t| t["id"] == redo).map(|t| t["done_at"].clone()).collect())
    };
    c.check_d(
        "R9 다시 열었다 같은 날 다시 완료한 일: 그날 완료(10:00), 전날도 완료(21:00)",
        done_at(&r21) == [json!("2026-03-21T10:00:00+09:00")]
            && ids(&r21["journal"]["done"]).contains(&redo)
            && ids(&r21["tasks"]).contains(&redo)
            && done_at(&r20) == [json!("2026-03-20T21:00:00+09:00")],
        format!("{:?} {:?}", done_at(&r20), done_at(&r21)),
    );
    let bad_dates: Vec<u16> =
        ["/day".to_owned(), "/day?date=2026-02-30".to_owned(), format!("/day?date={}", q("어제")), "/day?date=2026-3-1".to_owned()]
            .iter()
            .map(|p| api.get(p).0)
            .collect();
    c.check_d("R4 날짜가 틀리면 400", bad_dates.iter().all(|s| *s == 400), format!("{bad_dates:?}"));
    let (st, ps) = api.get("/projects");
    let names = |ps: &Value| -> Vec<Value> { ps.as_array().map_or_else(Vec::new, |a| a.iter().map(|p| p["name"].clone()).collect()) };
    let engram_row = ps.as_array().and_then(|a| a.iter().find(|p| p["name"] == "engram")).cloned().unwrap_or(Value::Null);
    c.check_d(
        "R5 프로젝트 목록 200, (없음) 맨 뒤",
        st == 200 && names(&ps).last() == Some(&json!("(없음)")) && engram_row["done"] == 1,
        format!("{:?}", names(&ps)),
    );
    api.post(
        "/capture",
        &with(
            &cap,
            json!({"source_key": "order", "items": [{"kind": "task", "title": "가계부 정리", "project": "가계부", "day": today},
                                                       {"kind": "task", "title": "엔그램 화면", "project": "Engram 화면", "day": today}]}),
        ),
    );
    let (_, t) = api.get("/today");
    let (_, ps) = api.get("/projects");
    let groups = |items: &Value| -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        for it in items.as_array().into_iter().flatten() {
            if !out.contains(&it["project"]) {
                out.push(it["project"].clone());
            }
        }
        out
    };
    let order = json!([groups(&t["tasks"]), groups(&t["open"]), groups(&t["journal"]["open"]), names(&ps)]);
    c.check_d(
        "R10 한 화면의 프로젝트 순서는 하나: 할 일 묶음, 안 끝난 일, 저널, 프로젝트 목록",
        order
            == json!([
                ["Engram 화면", "engram", "가계부", null],
                ["Engram 화면", "가계부", null],
                ["Engram 화면", "가계부", null],
                ["Engram 화면", "engram", "가계부", "(없음)"]
            ]),
        &order,
    );
    let (st, pj) = api.get("/project?name=engram");
    let (s2, pn) = api.get(&format!("/project?name={}", q("(없음)")));
    let (s3, _) = api.get("/project");
    c.check_d(
        "R6 프로젝트 보기 200 상태별, 이름 없으면 400",
        st == 200 && s2 == 200 && ids(&pj["done"]) == [task_id] && ids(&pn["blocked"]) == [s8] && s3 == 400,
        format!("{st} {s2} {s3}"),
    );
    let (st, days) = api.get("/days");
    c.check_d(
        "R7 기록이 있는 날짜 200, 최근부터",
        st == 200 && days[0] == today.as_str() && days.as_array().is_some_and(|a| a.contains(&json!("2026-03-10"))),
        &days,
    );

    let ask = |title: &str, tags: Option<Value>| json!({"kind": "note", "title": title, "tags": tags.unwrap_or(json!(["확인필요"])), "body": "후보 1: 가\n후보 2: 나"});
    let (_, newer) = api.post(
        "/capture",
        &with(&cap, json!({"source_key": "t-new", "occurred_at": "2026-03-12T09:00:00+09:00", "items": [ask("나중 메모", Some(json!(["확인필요", "물음1"])))]})),
    );
    let (_, older) = api.post(
        "/capture",
        &with(
            &cap,
            json!({"source_key": "t-old", "occurred_at": "2026-03-11T09:00:00+09:00",
                   "items": [ask("먼저 메모", None), ask("취소된 메모", None),
                             {"kind": "task", "title": "확인필요 할 일", "tags": ["확인필요"]},
                             {"kind": "note", "title": "태그 없는 메모"}]}),
        ),
    );
    let (first_ask, gone) = (ids(&older["items"])[0], ids(&older["items"])[1]);
    api.put("/item", &json!({"actor": "mybot", "id": gone, "expected_version": 1, "changes": {"status": "cancelled"}}));
    let (st, tri) = api.get("/triage");
    c.check_d(
        "T1 확인필요는 유효한 메모만, 오래된 것부터, id·버전·제목·본문·태그·시각·틀·칸·남긴 봇·영역",
        st == 200
            && ids(&tri) == [first_ask, ids(&newer["items"])[0]]
            && tri[0]
                == json!({"id": first_ask, "version": 1, "title": "먼저 메모", "body": "후보 1: 가\n후보 2: 나",
                          "tags": ["확인필요"], "occurred_at": "2026-03-11T09:00:00+09:00",
                          "type": null, "props": {}, "by": "mybot", "areas": []}),
        &tri,
    );
    api.post(
        "/capture",
        &with(&cap, json!({"source_key": "t-many", "occurred_at": "2026-03-13T09:00:00+09:00", "items": (0..25).map(|i| ask(&format!("메모 {i}"), None)).collect::<Vec<_>>()})),
    );
    let sizes: Vec<(u16, Value)> = ["", "?limit=1", "?limit=50", "?limit=x"].iter().map(|qs| api.get(&format!("/triage{qs}"))).collect();
    let shape: Vec<usize> = sizes.iter().map(|(st, b)| if *st == 200 { b.as_array().map_or(0, Vec::len) } else { *st as usize }).collect();
    c.check_d(
        "T2 기본 5개, limit 1 은 가장 오래된 것, 20 넘게(많아야 200) 다 보임, 숫자가 아니면 400",
        shape == [5, 1, 27, 400] && ids(&sizes[1].1) == [first_ask],
        format!("{:?}", sizes.iter().map(|x| x.0).collect::<Vec<_>>()),
    );

    let (st, made_log) = api.post(
        "/capture",
        &json!({"actor": "mybot", "source_key": "mybot:log1", "said_by": "bot", "text": "엔그램 qxlogtoday 정리함",
                "items": [{"kind": "note", "title": "엔그램 qxlogtoday 정리함", "tags": ["작업일지"]}]}),
    );
    let log_id = ids(&made_log["items"]).first().copied().unwrap_or(-1);
    let (_, t2) = api.get("/today");
    let (_, lf) = api.get("/find?q=qxlogtoday");
    c.check_d(
        "R2b 태그 작업일지를 단 노트는 작업일지(log)로 들어가 저널의 한 일에만 있고, 노트와 찾기에는 없다",
        st == 201
            && made_log["items"][0]["kind"] == "log"
            && ids(&t2["journal"]["done"]).contains(&log_id)
            && !ids(&t2["notes"]).contains(&log_id)
            && lf["rows"] == json!([]),
        format!("{st} {:?} {}", ids(&t2["journal"]["done"]), lf),
    );
    let long_text = "가".repeat(25000) + "qxlimit" + &"나".repeat(24993);
    let (_, big) = api.post(
        "/capture",
        &with(&cap, json!({"source_key": "long1", "said_by": "bot", "text": long_text, "items": [{"kind": "note", "title": "긴 노트", "body": long_text}]})),
    );
    let big_id = ids(&big["items"])[0];
    let (st, found) = api.get("/find?q=qxlimit");
    let hits = found["rows"].clone();
    let row = hits.as_array().and_then(|a| a.iter().find(|r| r["item_id"] == big_id)).cloned().unwrap_or(json!({}));
    let size = py_dumps_len(&hits);
    c.check_d(
        "L1 5만 자 한 줄을 찾으면 발췌에 낱말이 있고 166자 이하, 응답 전체는 5,000바이트 미만",
        st == 200 && row["excerpt"].as_str().unwrap_or("").contains("qxlimit") && chars(&row["excerpt"]) <= 166 && size < 5000,
        format!("{st} {} {size}", chars(&row["excerpt"])),
    );
    let (st, tv) = api.get("/today");
    let (note, short) = (pick(&tv["notes"], big_id), pick(&tv["notes"], note_id));
    let doc = tv["changes"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["type"] == "document" && x["document_id"] == big["document_id"]))
        .cloned()
        .unwrap_or(json!({}));
    c.check_d(
        "L2 오늘 화면: 긴 본문·원문은 300자와 body_cut·text_cut, 짧은 본문엔 표시 없음, 어디에도 301자 이어진 긴 글이 없다",
        st == 200
            && (chars(&note["body"]), &note["body_cut"]) == (300, &json!(true))
            && (chars(&doc["text"]), &doc["text_cut"]) == (300, &json!(true))
            && short["body"] == ""
            && short.get("body_cut").is_none()
            && !tv.to_string().contains(&"가".repeat(301)),
        format!("{st} {} {}", chars(&note["body"]), chars(&doc["text"])),
    );
    let full = item(big_id)["body"].as_str().unwrap_or("").to_owned();
    let want = full.chars().count().div_ceil(8000);
    let pages: Vec<(u16, Value)> = (1..=want).map(|k| api.get(&format!("/item?id={big_id}&part={k}"))).collect();
    let bad: Vec<(u16, Value)> =
        ["0".to_owned(), (want + 1).to_string(), "x".to_owned()].iter().map(|p| api.get(&format!("/item?id={big_id}&part={p}"))).collect();
    let first_page = api.get(&format!("/item?id={big_id}"));
    let lens: Vec<usize> = pages.iter().map(|(_, b)| chars(&b["body"])).collect();
    let mut want_lens = vec![8000; want.saturating_sub(1)];
    want_lens.push(full.chars().count() - 8000 * want.saturating_sub(1));
    c.check_d(
        "L3 항목은 8,000자 쪽으로: part 없으면 1쪽, 쪽 수·번호, 마지막은 나머지, 이어 붙이면 본문, 범위 밖·숫자 아님은 400",
        want == 7
            && Some(&first_page) == pages.first()
            && pages.iter().all(|(s, _)| *s == 200)
            && pages.iter().map(|(_, b)| b["body_part"].as_u64().unwrap_or(0) as usize).collect::<Vec<_>>()
                == (1..=want).collect::<Vec<_>>()
            && pages.iter().all(|(_, b)| b["body_parts"] == want)
            && lens == want_lens
            && pages.iter().map(|(_, b)| b["body"].as_str().unwrap_or("")).collect::<String>() == full
            && bad.iter().all(|(s, b)| *s == 400 && b["error"] == "bad_request" && truthy(&b["detail"])),
        format!("{lens:?} {:?}", bad.iter().map(|(s, b)| (s, &b["error"])).collect::<Vec<_>>()),
    );
    let long_aim = format!("## 앞절\n{}\n## 뒤절\n{}", "가".repeat(8100), "나".repeat(5000));
    let sec_req = with(
        &cap,
        json!({"source_key": "sec1", "said_by": "bot", "text": "절 링크", "items": [
            {"kind": "note", "title": "긴 절 대상", "body": long_aim},
            {"kind": "note", "title": "긴 절 부름", "body": "[[긴 절 대상#뒤절]]"}]}),
    );
    let (st, wrote) = api.post("/capture", &sec_req);
    let aim_id = ids(&wrote["items"])[0];
    let (s2, secs) = api.get("/section_refs");
    let aim = secs["targets"].as_array().and_then(|ts| ts.iter().find(|t| t["id"] == aim_id)).cloned().unwrap_or(Value::Null);
    let pages: Vec<Value> = (1..=2).map(|k| api.get(&format!("/item?id={aim_id}&part={k}")).1["body"].clone()).collect();
    c.check_d(
        "S1 절 링크 대상 본문은 /item 과 같은 8,000자 쪽들로 모두 온다(쪽마다 /item?part= 의 본문과 같다)",
        (st, s2) == (201, 200)
            && aim["body_pages"] == json!(pages)
            && aim["body_pages"].as_array().map(|p| p.iter().map(|x| x.as_str().unwrap_or("")).collect::<String>())
                == Some(long_aim.clone())
            && aim.get("body").is_none(),
        format!("{st} {s2} {aim}").chars().take(300).collect::<String>(),
    );
    let echo_text = "다".repeat(20000);
    let echo_req = with(
        &cap,
        json!({"source_key": "echo1", "said_by": "bot", "text": "짧은 말 셋", "items": [{"kind": "note", "title": "긴 글 되받기", "body": echo_text}]}),
    );
    let (st, wrote) = api.post("/capture", &echo_req);
    let (s2, again) = api.post("/capture", &echo_req);
    let echo_id = ids(&wrote["items"])[0];
    let shape = |it: &Value| (chars(&it["body"]), it["body_parts"].clone(), it["body_part"].clone());
    let page1 = (8000, json!(3), json!(1));
    c.check_d(
        "L8 긴 글을 남긴 봇에게는 첫 쪽만(남기기와 다시 보내기 둘 다), DB 의 본문은 그대로",
        (st, s2) == (201, 200)
            && shape(&wrote["items"][0]) == page1
            && shape(&again["items"][0]) == page1
            && item(echo_id)["body"] == echo_text.as_str(),
        format!("{st} {s2} {:?}", shape(&wrote["items"][0])),
    );
    let put = api.put("/item", &json!({"actor": "mybot", "id": echo_id, "expected_version": 1, "changes": {"title": "제목만 바꿈"}}));
    let same = api.put("/item", &json!({"actor": "mybot", "id": echo_id, "expected_version": 2, "changes": {"title": "제목만 바꿈"}}));
    let stale = api.put("/item", &json!({"actor": "mybot", "id": echo_id, "expected_version": 1, "changes": {"title": "낡은 버전"}}));
    c.check_d(
        "L9 긴 글을 고친 봇에게도 첫 쪽만: PUT /item 응답, 바뀐 것 없음(noop), 409 version_conflict 의 item",
        [put.0, same.0, stale.0] == [200, 200, 409]
            && (&put.1["noop"], &same.1["noop"]) == (&json!(false), &json!(true))
            && stale.1["error"] == "version_conflict"
            && [&put, &same, &stale].iter().all(|r| shape(&r.1["item"]) == page1)
            && item(echo_id)["body"] == echo_text.as_str(),
        format!("{:?}", [&put, &same, &stale].iter().map(|r| (r.0, shape(&r.1["item"]))).collect::<Vec<_>>()),
    );
    let (_, held) = api.post(
        "/capture",
        &with(
            &cap,
            json!({"source_key": "long2", "said_by": "bot", "text": "짧은 말",
                   "items": [{"kind": "task", "title": "긴 할 일", "project": "engram", "body": long_text},
                             {"kind": "task", "title": "프로젝트 없는 긴 할 일", "body": long_text}]}),
        ),
    );
    let (proj_task, bare_task) = (ids(&held["items"])[0], ids(&held["items"])[1]);
    let cut = |x: &Value| chars(&x["body"]) == 300 && x["body_cut"] == true;
    let (st, dv) = api.get(&format!("/day?date={today}"));
    c.check_d("L4 그날 화면도 긴 본문은 300자와 body_cut", st == 200 && cut(&pick(&dv["notes"], big_id)), st);
    let by_name = api.get("/project?name=engram");
    let by_id = api.get(&format!("/project?id={}", by_name.1["project"]["id"]));
    let bare = api.get(&format!("/project?name={}", q("(없음)")));
    c.check_d(
        "L5 프로젝트 보기는 이름·id·(없음) 모두 긴 본문을 300자와 body_cut 으로",
        [by_name.0, by_id.0, bare.0] == [200; 3]
            && cut(&pick(&by_name.1["todo"], proj_task))
            && cut(&pick(&by_id.1["todo"], proj_task))
            && cut(&pick(&bare.1["todo"], bare_task)),
        format!("{:?}", [by_name.0, by_id.0, bare.0]),
    );
    let (_, asked) = api.post(
        "/capture",
        &with(
            &cap,
            json!({"source_key": "long3", "said_by": "bot", "text": "짧은 말 둘", "occurred_at": "2026-03-01T09:00:00+09:00",
                   "items": [{"kind": "note", "title": "긴 확인 메모", "tags": ["확인필요"], "body": long_text}]}),
        ),
    );
    let (st, tri) = api.get("/triage?limit=1");
    c.check_d("L6 확인 메모도 긴 본문은 300자와 body_cut", st == 200 && ids(&tri) == ids(&asked["items"]) && cut(&tri[0]), st);
    // 발췌로 먼저 줄이면 둘 다 비슷한 길이가 되어 점수가 같아지고 먼저 남긴 글이 앞에 온다.
    for (key, text, title) in
        [("rank1", format!("qxrank {}", "가".repeat(300)), "옛 짧은 글"), ("rank2", format!("qxrank {}", "가".repeat(49000)), "새 긴 글")]
    {
        api.post(
            "/capture",
            &with(
                &cap,
                json!({"source_key": key, "said_by": "bot", "text": text, "items": [{"kind": "note", "title": title, "body": text}]}),
            ),
        );
    }
    let lengths: Arc<Mutex<Vec<Vec<usize>>>> = Arc::default();
    let seen = lengths.clone();
    let rank_models = Fake::start(move |r| {
        if r.method == "GET" {
            return Some(ready());
        }
        let req = r.json();
        let texts: Vec<String> = req["texts"].as_array().unwrap().iter().map(|t| t.as_str().unwrap().to_owned()).collect();
        if r.path == "/embed" {
            if req["kind"] == "document" {
                // 붙은 직후의 채우기가 L7 의 DB 를 바꾸지 못하게. 질의 벡터만 준다
                return Some(Reply::bytes(503, "text/html", "Service Unavailable"));
            }
            return Some(Reply::json(200, &vectors(&req["texts"], &unit(0))));
        }
        seen.lock().unwrap().push(texts.iter().map(|t| t.chars().count()).collect());
        Some(Reply::json(200, &json!({"scores": texts.iter().map(|t| t.chars().count() as f64).collect::<Vec<_>>()})))
    });
    let rconf = models_conf("rank.toml", rank_models.url());
    let ranker = start_api(&rconf, &db.name, &models_env, Some(&log));
    let (st, ranked) = ranker.get("/find?q=qxrank");
    let ranked = ranked["rows"].as_array().cloned().unwrap_or_default();
    drop(rank_models);
    procs.push(ranker);
    let longest = lengths.lock().unwrap().iter().max().cloned().unwrap_or(vec![0]);
    let mut longest_sorted = longest.clone();
    longest_sorted.sort();
    c.check_d(
        "L7 리랭커는 낱말이 든 조각(긴 글은 낱말 둘레 600자)으로 순서를 매기고, 응답은 발췌만 166자 이하로 준다",
        st == 200
            && ranked.iter().map(|r| r["title"].clone()).collect::<Vec<_>>() == [json!("새 긴 글"), json!("옛 짧은 글")]
            && longest_sorted == [315, 600]
            && ranked.iter().all(|r| {
                r["excerpt"].as_str().unwrap_or("").contains("qxrank") && chars(&r["excerpt"]) <= 166 && r.get("document_text").is_none()
            }),
        format!("{st} {:?} {:?}", ranked.iter().map(|r| &r["title"]).collect::<Vec<_>>(), lengths.lock().unwrap()),
    );

    let n0 = count();
    let mut refused = vec![
        api.call("POST", "/capture", Some(&with(&cap, json!({"source_key": "evil"}))), EVIL),
        api.call("PUT", "/item", Some(&with(&upd, json!({"changes": {"status": "todo"}}))), EVIL),
    ];
    for p in ["/today", "/day?date=2026-03-10", "/projects", "/project?name=engram", "/days", "/triage", "/item?id=1"] {
        refused.push(api.call("GET", p, None, EVIL));
    }
    refused.push(api.call("POST", "/purge", Some(&json!({"actor": "user", "document_id": 1, "reason": "evil", "apply": true})), EVIL));
    refused.push(api.call("POST", "/purge-switch", Some(&json!({"actor": "user", "open": false})), EVIL));
    c.check_d(
        "H1 다른 사이트의 요청은 모든 새 경로에서 403, 행 수 그대로",
        refused.iter().all(|r| *r == (403, json!({"error": "bad_origin"}))) && count() == n0,
        format!("{:?}", refused.iter().map(|r| r.0).collect::<Vec<_>>()),
    );

    // M3·M4 는 M1·M2 의 API 가 뜨기 전에 한다. 모델이 붙은 API 가 먼저 DB 를 채우면 M4 가 채울 것이 없다.
    let m3_docs: Vec<String> = (1..=2)
        .map(|i| {
            api.post("/capture", &with(&cap, json!({"source_key": format!("m3-{i}"), "text": format!("벡터 없는 말 {i}"), "items": [{"kind": "note", "title": format!("벡터 없는 메모 {i}")}]})))
                .1["document_id"]
                .to_string()
        })
        .collect();
    let total: i64 = core.scalar("select count(*) from core.documents").parse().unwrap();
    let missing = count_missing(&db);
    c.check_d(
        "M3 모델 없는 API 에 원문 둘을 남기면 빠진 원문 수가 시험 DB 의 원문 수와 같다(2 이상)",
        missing == total && total >= 2,
        format!("{missing} {total}"),
    );
    let quick = Fake::start(slow_models(0));
    let kconf = models_conf("quick.toml", quick.url());
    let filler = start_api(&kconf, &db.name, &models_env, Some(&log));
    let still = common::poll(75, Duration::from_millis(200), || filler.get("/health").1["embed_missing"].clone(), |v| *v == 0);
    procs.push(filler);
    let has = core.scalar(&format!(
        "select count(*) from search.embeddings where chunk_no = 0 and model = {} and document_id in ({})",
        lit_str(common::MODEL),
        m3_docs.join(", ")
    ));
    let end_line = format!("빈 벡터 채움 {total} 건너뜀 0\n");
    common::poll(25, Duration::from_millis(200), logged, |l| l.contains(&end_line));
    drop(quick);
    c.check_d(
        "M4 모델 서버가 붙은 API 를 같은 DB 로 하나 더 띄우면 15초 안에 embed_missing 이 0, 위 두 원문의 벡터가 생기고 끝 줄이 남는다",
        still == 0 && has == "2" && logged().contains(&end_line),
        format!("{still} {has} {end_line:?}"),
    );

    let late = free_port();
    let mconf = models_conf("models.toml", format!("http://127.0.0.1:{late}"));
    let waiter = start_api(&mconf, &db.name, &models_env, Some(&log));
    let before = waiter.get("/health").1;
    let hang = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hung = hang.clone();
    let models = Fake::on_port(late, move |r| {
        if hung.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(5));
        }
        ready_models(r)
    });
    let after = common::poll(100, Duration::from_millis(100), || waiter.get("/health").1, |h| truthy(&h["embed"]) && truthy(&h["rerank"]));
    hang.store(true, std::sync::atomic::Ordering::SeqCst);
    let t_hung = Instant::now();
    let (hung_st, hung_health) = waiter.get("/health");
    let hung_took = t_hung.elapsed().as_secs_f64();
    drop(models);
    let (off_st, off) = waiter.get("/health");
    procs.push(waiter);
    c.check_d(
        "M1b 붙은 모델 서버가 답 없이 물고 있어도 /health 는 2초 안에 200 이고 embed·rerank 가 false, 모델 서버를 끄면 다음 /health 도 false",
        hung_st == 200
            && hung_took < 2.0
            && hung_health["ok"] == true
            && hung_health["embed"] == false
            && hung_health["rerank"] == false
            && off_st == 200
            && off["embed"] == false
            && off["rerank"] == false,
        format!("hung {hung_st} {hung_took:.1}초 {} {} off {off_st} {} {}", hung_health["embed"], hung_health["rerank"], off["embed"], off["rerank"]),
    );
    c.check_d(
        "M1 모델 서버가 API보다 늦게 준비돼도 10초 안에 붙는다(부팅 순서)",
        before["embed"] == false && after["embed"] == true && after["rerank"] == true,
        format!("before {} {} after {} {}", before["embed"], before["rerank"], after["embed"], after["rerank"]),
    );

    let slow = Fake::start(slow_models(5));
    let sconf = models_conf("slow.toml", slow.url());
    let sleepy = start_api(&sconf, &db.name, &models_env, Some(&log));
    let t0 = Instant::now();
    let (st, made) = sleepy.post("/capture", &with(&cap, json!({"source_key": "m2"})));
    let took = t0.elapsed().as_secs_f64();
    let made_doc = made["document_id"].as_i64().unwrap_or(0);
    let rows = common::poll(
        75,
        Duration::from_millis(200),
        || core.scalar(&format!("select count(*) from search.embeddings where document_id = {made_doc}")),
        |r| r != "0",
    );
    let item5 = made["items"][0].clone();
    let t0 = Instant::now();
    let (s5, put5) = sleepy.put(
        "/item",
        &json!({"actor": "mybot", "id": item5["id"], "expected_version": item5["version"], "changes": {"status": "done"}, "source_key": "m5", "text": "5번 끝."}),
    );
    let took5 = t0.elapsed().as_secs_f64();
    let doc5 = latest_doc(item5["id"].as_i64().unwrap_or(0));
    let doc5_or0 = if doc5.is_empty() { "0".to_owned() } else { doc5.clone() };
    let rows5 = common::poll(
        75,
        Duration::from_millis(200),
        || {
            core.scalar(&format!(
                "select count(*) from search.embeddings where document_id = {doc5_or0} and chunk_no = 0 and model = {}",
                lit_str(common::MODEL)
            ))
        },
        |r| r != "0",
    );
    drop(slow);
    procs.push(sleepy);
    c.check_d(
        "M2 모델 서버가 5초 자도 남기기는 2초 안에 201, 벡터는 15초 안에 뒤에서 생긴다",
        st == 201 && took < 2.0 && rows == "1",
        format!("status {st} took {took:.1} rows {rows}"),
    );
    c.check_d(
        "M5 모델 서버가 5초 자도 새 원문을 만드는 PUT /item 은 2초 안에 200, 그 원문의 벡터는 15초 안에 뒤에서 생긴다",
        s5 == 200 && put5["noop"] == false && !doc5.is_empty() && doc5 != made_doc.to_string() && took5 < 2.0 && rows5 == "1",
        format!("status {s5} took {took5:.1} document {doc5} rows {rows5}"),
    );
    let zero = logged().matches("빈 벡터 채움 0 건너뜀 0\n").count();
    c.check_d(
        "M6 채울 것이 없어도 끝 줄 `빈 벡터 채움 0 건너뜀 0` 이 남는다(바로 붙은 M2 의 API 와 늦게 붙은 M1 의 API 둘 다)",
        zero == 2,
        zero,
    );
    let gone_db = format!("rt_core_api_gone_{}", engram_testkit::unique());
    let t_gone = std::time::Instant::now();
    let gone = start_api(&conf, &gone_db, &[me[0], ("ENGRAM_DB_WAIT", "2")], Some(&log));
    let waited = t_gone.elapsed().as_secs_f64();
    let (st, down) = gone.get("/health");
    procs.push(gone);
    c.check_d(
        "M7 DB 에 닿지 못하면 2초(시험 값) 기다린 뒤 듣고, /health 는 503 에 db down 이고 embed_missing 칸을 내지 않는다",
        waited >= 2.0
            && logged().contains("DB 없이 시작 ")
            && st == 503
            && down["ok"] == false
            && down["db"] == "down"
            && down.get("embed_missing").is_none(),
        format!("{st} {down} waited {waited:.1}"),
    );

    let chunky = Fake::start(|r| {
        if r.method == "GET" {
            return Some(ready());
        }
        let req = r.json();
        let texts: Vec<String> = req["texts"].as_array().unwrap().iter().map(|t| head(t.as_str().unwrap(), 8192)).collect();
        if r.path == "/rerank" {
            return Some(Reply::json(
                200,
                &json!({"scores": texts.iter().map(|t| t.matches("qxdeep").count() as f64).collect::<Vec<_>>()}),
            ));
        }
        if req["kind"] == "query" {
            return Some(Reply::json(200, &vectors(&req["texts"], &unit(0))));
        }
        if texts.iter().any(|t| t.contains("qxpoison")) {
            return Some(Reply::bytes(500, "text/html", "Internal Server Error"));
        }
        Some(Reply::json(200, &json!({"vectors": texts.iter().map(|t| unit(usize::from(!t.contains("qxdeep")))).collect::<Vec<_>>()})))
    });
    let cconf = models_conf("chunk.toml", chunky.url());
    let capi = start_api(&cconf, &db.name, &models_env, Some(&log));
    let chunk_rows = |doc: &str| -> Vec<i64> {
        db.rows(&format!(
            "select chunk_no from search.embeddings where document_id = {doc} and model = {} order by chunk_no",
            lit_str(common::MODEL)
        ))
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["chunk_no"].as_i64().unwrap())
        .collect()
    };
    let say = |key: &str, text: &str, extra: Value| {
        with(&with(&cap, json!({"source_key": key, "text": text, "items": [{"kind": "note", "title": key}]})), extra)
    };
    let (st, big) = capi.post("/capture", &say("chunk-10k", &format!("😀{}\n", "가".repeat(1998)).repeat(5), json!({})));
    let big_doc = big["document_id"].to_string();
    let got = common::poll(75, Duration::from_millis(200), || chunk_rows(&big_doc), |g| g.len() >= 5);
    let whole = capi.get("/health").1["embed_missing"].clone();
    c.check_d(
        "M8 이모지가 든 1만 자 원문 하나를 남기면 15초 안에 조각 5행(chunk_no 0~4)이 생기고 /health 의 embed_missing 이 0",
        st == 201 && got == [0, 1, 2, 3, 4] && whole == 0,
        format!("{st} {got:?} {whole}"),
    );
    db.run(&format!("delete from search.embeddings where document_id = {big_doc} and chunk_no = 4;")).unwrap();
    let partial = count_missing(&db);
    c.check_d("M9 조각 4행만 남은 원문은 빠진 원문 수에 1로 센다", chunk_rows(&big_doc) == [0, 1, 2, 3] && partial == 1, partial);

    let (s_cap, later) = capi.post(
        "/capture",
        &with(&cap, json!({"source_key": "no-index", "text": "나중에 채울 말", "index": false, "items": [{"kind": "task", "title": "나중 벡터", "day": today}]})),
    );
    let task = later["items"][0].clone();
    let (s_put, _) = capi.put(
        "/item",
        &json!({"actor": "mybot", "id": task["id"], "expected_version": task["version"], "index": false,
                "changes": {"status": "done"}, "source_key": "no-index-done", "text": "나중에 채울 끝"}),
    );
    let later_docs = [later["document_id"].to_string(), latest_doc(task["id"].as_i64().unwrap_or(0))];
    let bad_index: Vec<u16> = [json!("false"), json!(0), Value::Null]
        .into_iter()
        .map(|v| capi.post("/capture", &say("bad-index", "불리언이 아닌 index", json!({"index": v}))).0)
        .collect();
    std::thread::sleep(Duration::from_secs(2));
    let later_rows: Vec<Vec<i64>> = later_docs.iter().map(|d| chunk_rows(d)).collect();

    let plain: Vec<String> = (0..3)
        .map(|i| api.post("/capture", &say(&format!("fill-{i}"), &format!("채울 말 {i}"), json!({}))).1["document_id"].to_string())
        .collect();
    let poison = api.post("/capture", &say("poison", "qxpoison 모델이 못 읽는 말", json!({}))).1["document_id"].to_string();
    let deep_text = "가".repeat(9000) + " qxdeep qxdeep qxdeep " + &"나".repeat(978);
    // 노트는 지금 글로 찾는다. 긴 원문을 찾는 길은 할 일로 본다
    let deep_item = json!({"items": [{"kind": "task", "title": "deep", "day": today}]});
    let deep = api.post("/capture", &say("deep", &deep_text, deep_item)).1["document_id"].clone();
    let before = count_missing(&db);
    let fill_path = work.join("fill.log");
    let fill_log = File::create(&fill_path).unwrap();
    let refill = start_api(&cconf, &db.name, &models_env, Some(&fill_log));
    let filled_text = || std::fs::read_to_string(&fill_path).unwrap();
    let left = common::poll(
        75,
        Duration::from_millis(200),
        || refill.get("/health").1["embed_missing"].clone(),
        |l| *l == 1 && filled_text().contains("건너뜀"),
    );
    procs.push(refill);
    let said = filled_text();
    let filled: Vec<Vec<i64>> = plain.iter().chain(&later_docs).map(|d| chunk_rows(d)).collect();
    c.check_d(
        "M10 모델 서버가 원문 하나(qxpoison)에만 500 을 주면 다시 띄운 API 가 15초 안에 나머지를 채운다. \
         로그에 그 원문의 `임베딩 보류 document=<id>` 한 줄과 `빈 벡터 채움 7 건너뜀 1`, embed_missing 은 1, 조각이 모자랐던 원문은 다시 5행",
        before == 8
            && left == 1
            && said.matches("임베딩 보류").count() == 1
            && said.contains(&format!("임베딩 보류 document={poison}\n"))
            && said.contains("빈 벡터 채움 7 건너뜀 1\n")
            && chunk_rows(&poison).is_empty()
            && chunk_rows(&big_doc) == [0, 1, 2, 3, 4]
            && filled == vec![vec![0]; 5]
            && chunk_rows(&deep.to_string()).len() == 5,
        format!("{before} {left} {said:?} {filled:?}"),
    );
    c.check_d(
        "M11 \"index\": false 로 남긴 원문(남기기 201·바꾸기 200)은 2초 뒤에도 벡터가 없고 다음 부팅의 채우기에서 찬다. index 가 불리언이 아니면 400",
        (s_cap, s_put) == (201, 200) && later_rows == [Vec::<i64>::new(), vec![]] && bad_index == [400; 3] && filled[3..] == [vec![0], vec![0]],
        format!("{s_cap} {s_put} {later_rows:?} {bad_index:?} {:?}", &filled[3..]),
    );

    // 모델 서버가 잠깐 죽어 놓친 원문은 다시 띄우지 않아도 찬다. /health 가 빈 벡터를 셀 때 채우기를 다시 건다.
    // 간격을 1초로 준 API 를 띄워, 부팅 채우기가 끝난 뒤에 생긴 빈 원문이 /health 만으로 차는지 본다
    let again_env = [models_env[0], models_env[1], ("ENGRAM_REFILL_SECONDS", "1")];
    let again = start_api(&cconf, &db.name, &again_env, None);
    // 빈 벡터 수는 60초 동안 기억한다. 부팅 채우기가 끝나기를 /health 없이 기다려야 첫 /health 가 새로 센다
    std::thread::sleep(Duration::from_secs(3));
    let missed = again.post("/capture", &say("missed", "모델이 죽은 사이의 말", json!({"index": false}))).1["document_id"].to_string();
    let empty_first = chunk_rows(&missed).is_empty();
    let refilled = common::poll(
        100,
        Duration::from_millis(200),
        || {
            again.get("/health");
            json!(chunk_rows(&missed))
        },
        |rows| *rows == json!([0]),
    );
    procs.push(again);
    c.check_d(
        "M12 부팅 채우기가 끝난 뒤에 생긴 빈 원문은 API 를 다시 띄우지 않아도 /health 가 셀 때 다시 채운다",
        empty_first && refilled == json!([0]),
        format!("{empty_first} {refilled}"),
    );

    // 노트의 벡터는 지금 글로 만든다. 원문에는 qxdeep 이 없고 본문에만 있다(가짜 모델은 qxdeep 이 든 글만 질의와 가깝게 준다)
    let vec_note = capi.post(
        "/capture",
        &with(&cap, json!({"source_key": "vec-note", "text": "원문에는 없는 말", "items": [{"kind": "note", "title": "벡터 노트", "body": "지금 글 qxdeep"}]})),
    )
    .1;
    let vec_id = ids(&vec_note["items"])[0];
    let fresh = || {
        db.scalar(&format!(
            "select count(*) from search.note_embeddings n join core.items i on i.id = n.item_id \
             where i.id = {vec_id} and n.model = {} and n.text_md5 = md5(search.note_text(i.title, i.body))",
            lit_str(common::MODEL)
        ))
        .unwrap()
    };
    let score_of = || {
        capi.get("/find?q=qxsynonym").1["rows"]
            .as_array()
            .and_then(|a| a.iter().find(|r| r["item_id"] == vec_id))
            .map(|r| r["score"].clone())
    };
    let made_vec = common::poll(75, Duration::from_millis(200), fresh, |n| n == "1");
    let near_before = score_of();
    // 원문 없이 본문만 고쳐도 벡터를 다시 만든다
    capi.put("/item", &json!({"actor": "mybot", "id": vec_id, "expected_version": 1, "changes": {"body": "고친 글"}}));
    let stale = fresh();
    let remade = common::poll(75, Duration::from_millis(200), fresh, |n| n == "1");
    let near_after = score_of();
    c.check_d(
        "N2 노트는 지금 글의 벡터로 찾는다: 본문에만 qxdeep 이 있는 노트가 벡터만으로(qxsynonym) 리랭커 점수 1로 나오고, \
         원문 없이 본문을 고치면 15초 안에 벡터를 다시 만들어 그 점수로는 더 안 나온다",
        made_vec == "1" && near_before == Some(json!(1.0)) && remade == "1" && near_after != Some(json!(1.0)),
        format!("{made_vec} {near_before:?} {stale} {remade} {near_after:?}"),
    );

    let found: Vec<(u16, Vec<Value>)> = ["qxdeep", "qxsynonym"]
        .iter()
        .map(|w| {
            let (st, b) = capi.get(&format!("/find?q={w}"));
            (st, b["rows"].as_array().cloned().unwrap_or_default())
        })
        .collect();
    drop(chunky);
    procs.push(capi);
    let tops: Vec<Value> =
        found.iter().map(|(st, rows)| if *st == 200 && !rows.is_empty() { rows[0]["document_id"].clone() } else { Value::Null }).collect();
    c.check_d(
        "F5 낱말이 9,000자 뒤에 있는 1만 자 원문이 키워드(qxdeep)로도 벡터만(qxsynonym)으로도 리랭커를 거쳐 /find 첫 줄이고, \
         봇이 받는 줄에는 조각 글도 원문 글도 없다",
        tops == [deep.clone(), deep.clone()]
            && found[0].1.first().is_some_and(|r| r["excerpt"].as_str().unwrap_or("").contains("qxdeep"))
            && found.iter().all(|(_, rows)| rows.iter().all(|r| r.get("chunk_text").is_none() && r.get("document_text").is_none())),
        format!("{tops:?} {deep}"),
    );
    // 가짜 모델에서 qxdeep 이 없는 글은 질의와 직각(코사인 거리 1)이다. 리랭커 점수는 qxdeep 수라 0 이다
    let near_only = &found[1].1;
    c.check_d(
        "F6 뜻 찾기는 거리 하한보다 먼 조각을 뺀다: 벡터만으로 찾은(qxsynonym) 줄은 모두 질의와 가까운 글(리랭커 점수 1 이상)",
        !near_only.is_empty() && near_only.iter().all(|r| r["score"].as_f64().is_some_and(|x| x >= 1.0)),
        format!("{:?}", near_only.iter().map(|r| (&r["title"], &r["score"])).collect::<Vec<_>>()),
    );

    let word = "qxpurge";
    let leave = |key: &str| {
        api.post(
            "/capture",
            &json!({"actor": "mybot", "source_key": key, "said_by": "user", "text": format!("{word} 잘못 남긴 말 {key}"), "items": [{"kind": "note", "title": format!("지울 메모 {key}"), "body": format!("{word} 잘못 남긴 말 {key}")}]}),
        )
        .1
    };
    let rows_of = |doc: &Value| {
        core.call(&format!(
            "select (select count(*) from core.documents where id = {doc}) + (select count(*) from core.items where document_id = {doc}) \
             + (select count(*) from core.item_events where document_id = {doc})"
        ))
    };
    let purge = |actor: &str, doc: &Value, extra: Value| {
        api.post("/purge", &with(&json!({"actor": actor, "document_id": doc, "reason": "시험 삭제"}), extra))
    };
    let p1 = leave("purge1");
    let (d1, n1) = (p1["document_id"].clone(), ids(&p1["items"])[0]);
    let preview = json!({"document_id": d1, "items": [n1], "entangled": [], "applied": false,
        "counts": {"items": 1, "item_events": 1, "links": 0, "link_events": 0, "aliases": 0, "alias_events": 0, "embeddings": 0}});
    let not_owner = (403, json!({"error": "not_owner"}));
    let by_bot = [purge("mybot", &d1, json!({})), purge("mybot", &d1, json!({"apply": true}))];
    let by_owner = purge("user", &d1, json!({}));
    c.check_d(
        "P8 소유자가 아닌 이름표(mybot)는 미리 보기도 지우기도 403 not_owner, 소유자(user)의 미리 보기는 200 applied false 이고 아무것도 안 지워짐",
        by_bot.iter().all(|r| *r == not_owner) && by_owner == (200, preview.clone()) && rows_of(&d1) == 3,
        format!("{by_bot:?} {by_owner:?}"),
    );
    let ok = json!({"actor": "user", "document_id": d1, "reason": "시험 삭제"});
    let bad = [
        ("모르는 actor", with(&ok, json!({"actor": "mallory"})), "unknown_actor"),
        ("document_id 없음", without(&ok, "document_id"), "bad_request"),
        ("document_id 0", with(&ok, json!({"document_id": 0})), "bad_request"),
        ("document_id 문자열", with(&ok, json!({"document_id": d1.to_string()})), "bad_request"),
        ("reason 없음", without(&ok, "reason"), "bad_request"),
        ("reason 빈 글", with(&ok, json!({"reason": ""})), "bad_request"),
        ("reason 공백만", with(&ok, json!({"reason": "  "})), "bad_request"),
        ("reason 이 비밀값", with(&ok, json!({"reason": samples[1].1})), "secret"),
    ];
    let got: Vec<(&str, (u16, Value), &str)> = bad.iter().map(|(k, body, code)| (*k, api.post("/purge", body), *code)).collect();
    let loose: Vec<(u16, Value)> = [json!("true"), json!(1), json!(false), Value::Null]
        .into_iter()
        .map(|v| api.post("/purge", &with(&ok, json!({"apply": v}))))
        .collect();
    let missing = purge("user", &json!(999999), json!({"apply": true}));
    c.check_d(
        "P8b 잘못된 요청은 400(모르는 actor 는 unknown_actor)·422(비밀값)와 이유 코드, 없는 원문은 404, apply 가 JSON true 가 아니면 미리 보기, 아무것도 안 지워짐",
        got.iter().all(|(_, r, code)| [400, 422].contains(&r.0) && r.1["error"] == *code)
            && got[7].1.0 == 422
            && loose.iter().all(|r| *r == (200, preview.clone()))
            && missing == (404, json!({"error": "not_found"}))
            && rows_of(&d1) == 3,
        format!("{:?} {loose:?} {missing:?}", got.iter().filter(|g| g.1.1["error"] != g.2).collect::<Vec<_>>()),
    );
    let mut quiet = Vec::new();
    for extra in [vec![], vec![("owner_actor", s(""))]] {
        let port_tag = engram_testkit::unique();
        let mut over = vec![("engram_actors", strs(&["mybot", "user", ""]))];
        over.extend(extra);
        let qconf = common::conf_without(&work, &format!("owner-{port_tag}.toml"), &["owner_actor"], &over);
        let qapi = start_api(&qconf, &db.name, &me, Some(&log));
        for (path, body) in [
            ("/purge", with(&ok, json!({"apply": true}))),
            ("/purge", ok.clone()),
            ("/purge-switch", json!({"actor": "user", "open": false})),
            ("/purge", with(&ok, json!({"actor": "", "apply": true}))),
            ("/purge-switch", json!({"actor": "", "open": false})),
        ] {
            quiet.push(qapi.post(path, &body));
        }
        procs.push(qapi);
    }
    c.check_d(
        "P8c 설정에 owner_actor 가 없거나 비어 있으면 누구도(이름표 user·빈 이름표 포함) 지우기·미리 보기·스위치 모두 403 not_owner, 아무것도 안 바뀜",
        quiet.len() == 10 && quiet.iter().all(|r| *r == not_owner) && rows_of(&d1) == 3 && api.get("/health").1["purge_open"] == true,
        format!("{quiet:?}"),
    );

    let (_, found) = api.get(&format!("/find?q={word}"));
    let item_ids = |f: &Value| -> Vec<i64> {
        f["rows"].as_array().map_or_else(Vec::new, |a| a.iter().map(|r| r["item_id"].as_i64().unwrap_or(-1)).collect())
    };
    let listed = item_ids(&found);
    let (s2, applied) = purge("user", &d1, json!({"apply": true}));
    let (s3, item_n1) = api.get(&format!("/item?id={n1}"));
    let (s4, found) = api.get(&format!("/find?q={word}"));
    let purge_id = applied.get("purge_id").cloned().unwrap_or(Value::Null);
    let record = core.call(&format!(
        "select count(*) from core.purges where document_id = {d1} and item_ids = array[{n1}]::bigint[] and actor = 'user' and reason = '시험 삭제' and id = {}",
        purge_id.as_i64().unwrap_or(0)
    ));
    let gone = item_n1.get("purged").cloned().unwrap_or(json!({}));
    c.check_d(
        "P9 소유자가 지우면 200 applied true 와 지운 기록 번호, 그 뒤 /item 은 404 와 지운 기록, /find 에서 그 항목이 사라지고, 원문·항목·기록은 DB 에서 0, 지운 기록은 한 줄",
        listed.contains(&n1)
            && s2 == 200
            && applied == with(&preview, json!({"applied": true, "purge_id": purge_id}))
            && purge_id.is_i64()
            && gone["purged_at"].as_str().is_some_and(|t| t.ends_with("+09:00"))
            && (s3, item_n1.clone())
                == (404, json!({"error": "not_found", "purged": {"purge_id": purge_id, "purged_at": gone["purged_at"], "actor": "user", "reason": "시험 삭제"}}))
            && s4 == 200
            && !item_ids(&found).contains(&n1)
            && rows_of(&d1) == 0
            && record == 1,
        format!("{} {s2} {applied} {s3} {item_n1} {s4} {record}", listed.contains(&n1)),
    );

    let is_open = || api.get("/health").1["purge_open"].clone();
    let d2 = leave("purge2")["document_id"].clone();
    let was = is_open();
    let switched = [
        api.post("/purge-switch", &json!({"actor": "mybot", "open": false})),
        api.post("/purge-switch", &json!({"actor": "user", "open": "false"})),
        api.post("/purge-switch", &json!({"actor": "user"})),
    ];
    let still_open = is_open();
    let off = api.post("/purge-switch", &json!({"actor": "user", "open": false}));
    let off_health = is_open();
    let (closed, closed_preview) = (purge("user", &d2, json!({"apply": true})), purge("user", &d2, json!({})));
    let on = api.post("/purge-switch", &json!({"actor": "user", "open": true}));
    let on_health = is_open();
    c.check_d(
        "P10 스위치는 소유자만(mybot 403·open 이 불리언이 아니면 400), off 뒤 /health purge_open false 이고 지우기는 409 purge_closed 에 미리 보기는 200, 다시 on 이면 true",
        was == true
            && switched.iter().map(|r| r.0).collect::<Vec<_>>() == [403, 400, 400]
            && switched[0].1 == not_owner.1
            && still_open == true
            && off == (200, json!({"purge_open": false}))
            && off_health == false
            && closed == (409, json!({"error": "purge_closed"}))
            && closed_preview.0 == 200
            && closed_preview.1["applied"] == false
            && rows_of(&d2) == 3
            && on == (200, json!({"purge_open": true}))
            && on_health == true,
        format!("{was} {switched:?} {still_open} {off:?} {off_health} {closed:?} {} {on:?} {on_health}", closed_preview.0),
    );

    let t11 = ids(
        &api.post(
            "/capture",
            &json!({"actor": "mybot", "source_key": "purge3", "said_by": "user", "text": "얽힐 할 일", "items": [{"kind": "task", "title": "얽힐 할 일", "day": today}]}),
        )
        .1["items"],
    )[0];
    api.put("/item", &json!({"actor": "mybot", "id": t11, "expected_version": 1, "changes": {"status": "done"}, "source_key": "purge3-done", "text": "끝냈어"}));
    let d11 = core.call(&format!("select document_id from core.item_events where item_id = {t11} and version = 2"));
    let (st, look) = purge("user", &d11, json!({}));
    let (s2, refused_body) = purge("user", &d11, json!({"apply": true}));
    c.check_d(
        "P11 다른 항목을 바꾼 원문을 지우려 하면 409 purge_entangled 이고 본문의 entangled 는 미리 보기와 같다(event_on_other_item), 아무것도 안 지워짐",
        st == 200
            && look["entangled"] == json!([{"item_id": t11, "why": "event_on_other_item"}])
            && look["applied"] == false
            && s2 == 409
            && refused_body == json!({"error": "purge_entangled", "entangled": look["entangled"]})
            && rows_of(&d11) == 2
            && core.call(&format!("select count(*) from core.items where id = {t11}")) == 1,
        format!("{st} {look} {s2} {refused_body}"),
    );

    let seps = "\u{2028}\u{2029}\u{0085}";
    let (title, body) = ("줄\u{2028}나눔\u{2029}문단\u{0085}다음", format!("본문 첫{seps}둘째\n셋째{seps}"));
    let (st, made) = api.post(
        "/capture",
        &json!({"actor": "mybot", "source_key": "line-seps", "said_by": "user", "text": format!("원문{seps}끝"), "items": [{"kind": "note", "title": title, "body": body}]}),
    );
    let sep_id = core.call(&format!("select id from core.items where title = {}", lit_str(title)));
    let (s_t, tv) = api.get("/today");
    let (s_d, dv) = api.get(&format!("/day?date={today}"));
    let (s_i, it) = api.get(&format!("/item?id={sep_id}"));
    let cli_conf = work.join("cli.toml");
    std::fs::write(&cli_conf, format!("engram_url = \"http://127.0.0.1:{}\"\n", api.port)).unwrap();
    let cli_bin = cargo_bin("engram-cli", "engram-cli");
    let runs: Vec<std::process::Output> =
        [vec!["today"], vec!["today", "--json"], vec!["get", &sep_id.to_string()], vec!["get", &sep_id.to_string(), "--json"]]
            .iter()
            .map(|args| {
                Command::new(&cli_bin).args(args).current_dir(work.path()).env_clear().env("ENGRAM_CONFIG", &cli_conf).output().unwrap()
            })
            .collect();
    let got: Value = if runs[3].status.success() { serde_json::from_slice(&runs[3].stdout).unwrap_or(json!({})) } else { json!({}) };
    let titles = |rows: &Value| -> Vec<Value> {
        rows.as_array().map_or_else(Vec::new, |a| a.iter().filter(|r| r["id"] == sep_id).map(|r| r["title"].clone()).collect())
    };
    c.check_d(
        "U1 제목·본문에 U+2028·U+2029·U+0085 가 든 메모를 남기면 201, 그 뒤 /today·/day·/item 이 200 이고 글자가 그대로, \
         CLI today·get 은 0 으로 끝나고 --json get 의 제목·본문이 그대로",
        st == 201
            && (s_t, s_d, s_i) == (200, 200, 200)
            && made["items"][0]["title"] == title
            && titles(&tv["notes"]) == [json!(title)]
            && titles(&dv["notes"]) == [json!(title)]
            && (&it["title"], &it["body"]) == (&json!(title), &json!(body))
            && runs.iter().all(|r| r.status.code() == Some(0))
            && (&got["title"], &got["body"]) == (&json!(title), &json!(body)),
        format!(
            "{st} {s_t} {s_d} {s_i} {:?}",
            runs.iter()
                .map(|r| (r.status.code(), String::from_utf8_lossy(&r.stderr).chars().rev().take(200).collect::<String>()))
                .collect::<Vec<_>>()
        ),
    );
    drop(procs);
}

/// brew 가 PostgreSQL 을 올려 DB 함수가 모두 실패하는 때를 흉내 낸다. DB 에는 닿으므로 평범한 SQL 만 보면 정상이다.
#[test]
fn core_api_functions_down() {
    let mut c = Checks::new("core_api_functions_down");
    let db = TestDb::migrated("core_api_fn");
    let work = Tmp::new("core-api-fn");
    let host = base().primary_host().to_owned();
    let conf = common::conf(&work, "engram.toml", &[]);
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let (st, up) = api.get("/health?strict=1");
    c.check_d(
        "M13 DB 함수가 답하면 /health?strict=1 이 200 이고 functions·writable 이 true",
        st == 200 && up["ok"] == true && up["db"] == "up" && up["functions"] == true && up["writable"] == true,
        format!("{st} {up}"),
    );
    db.run("drop function core.item(bigint);").unwrap();
    let (st, down) = api.get("/health");
    c.check_d(
        "M14 core.item 을 지우면 /health 가 503 에 db up, functions false, writable false, write_block_reason functions_down",
        st == 503
            && down["ok"] == false
            && down["db"] == "up"
            && down["functions"] == false
            && down["writable"] == false
            && down["write_block_reason"] == "functions_down"
            && down["embed_missing"].is_number(),
        format!("{st} {down}"),
    );
}
