//! 일반 제안(마이그레이션 116). 봇이 태그·본문·칸 바꾸기를 제안하고, 기억은 접수가 제안을 만든다.
//! 받아들이기·그대로 두기·나중에는 주인만, 받아들이기는 사람이 본 항목 판으로만 고친다.

mod common;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn token(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

fn ver_of(db: &TestDb, id: &Value) -> i64 {
    db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse().unwrap()
}

#[test]
fn bots_propose_and_the_owner_decides() {
    let db = TestDb::migrated("proposals_api");
    let tmp = Tmp::new("proposals_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let get = |auth: &str, path: &str| api.call("GET", path, None, &[("Authorization", auth)]);

    let (st, out) = call(
        &owner,
        "/capture",
        json!({"source_key": "n1", "said_by": "user", "text": "x", "items": [
            {"kind": "note", "title": "아침 생각", "body": "# 아침 생각\n\n오늘은 예시 글입니다.\n", "tags": ["생각"]},
            {"kind": "task", "title": "보고서 보내기"}]}),
    );
    assert_eq!(st, 201, "{out}");
    let note = out["items"][0]["id"].clone();
    let task = out["items"][1]["id"].clone();

    // 봇의 기억은 기억 제안이 된다(같은 접수를 다시 보내도 하나)
    let mem = json!({"source_key": "m1", "kind": "선호", "title": "차는 녹차", "body": "따뜻한 녹차"});
    let (st, out) = call(&bot, "/remember", mem.clone());
    assert_eq!(st, 201, "{out}");
    let memory = out["items"][0]["id"].clone();
    call(&bot, "/remember", mem);
    assert_eq!(db.scalar(&format!("select count(*) from core.proposals where item_id = {memory}")).unwrap(), "1");

    // 제안: 태그, 본문 한 곳, 칸
    let (st, tags) = call(
        &bot,
        "/proposals",
        json!({"item_id": note, "kind": "tags", "change": {"add": ["예시"]}, "why": "비슷한 글에 붙어 있음", "source_key": "p1"}),
    );
    assert_eq!(st, 201, "{tags}");
    assert_eq!((tags["status"].as_str(), tags["actor"].as_str(), tags["base_version"].as_i64()), (Some("open"), Some("mybot"), Some(1)));
    let (st, again) = call(
        &bot,
        "/proposals",
        json!({"item_id": note, "kind": "tags", "change": {"add": ["예시"]}, "why": "비슷한 글에 붙어 있음", "source_key": "p1"}),
    );
    assert_eq!((st, &again["id"], &again["replayed"]), (200, &tags["id"], &json!(true)));
    let (st, text) =
        call(&bot, "/proposals", json!({"item_id": note, "kind": "text", "change": {"find": "예시 글", "replace": "보기 글"}}));
    assert_eq!(st, 201, "{text}");
    let (st, change) =
        call(&bot, "/proposals", json!({"item_id": task, "kind": "change", "change": {"day": "2026-12-30"}, "why": "마감이 30일"}));
    assert_eq!(st, 201, "{change}");

    // 거절되는 제안
    for (body, why) in [
        (json!({"item_id": note, "kind": "text", "change": {"find": "없는 글", "replace": "x"}}), "text_not_found"),
        (json!({"item_id": note, "kind": "text", "change": {"find": " ", "replace": "_"}}), "text_ambiguous"),
        (json!({"item_id": note, "kind": "tags", "change": {"add": ["생각"]}}), "invalid_change"),
        (json!({"item_id": note, "kind": "tags", "change": {"add": ["확인필요"]}}), "invalid_change"),
        (json!({"item_id": note, "kind": "memory", "change": {}}), "invalid_change"),
        (json!({"item_id": task, "kind": "change", "change": {"body": "x"}}), "invalid_change"),
        (json!({"item_id": 999_999, "kind": "tags", "change": {"add": ["x"]}}), "not_found"),
        (json!({"item_id": note, "kind": "tags", "change": {"add": ["예시"]}, "source_key": "p1", "why": "다른 글"}), "source_key_reused"),
    ] {
        let (st, out) = call(&bot, "/proposals", body.clone());
        assert_ne!(st / 100, 2, "{body} {out}");
        if why != "source_key_reused" {
            assert_eq!(out["error"], why, "{body}");
        }
    }

    // 목록: 오래된 것부터, 항목의 지금 제목·판과 함께
    let (st, list) = get(&bot, "/proposals?limit=2");
    assert_eq!(st, 200, "{list}");
    assert_eq!(list["total"], 4);
    let rows = list["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0]["kind"].as_str(), &rows[0]["item"]["id"]), (Some("memory"), &memory));
    assert_eq!((rows[1]["kind"].as_str(), rows[1]["item"]["title"].as_str()), (Some("tags"), Some("아침 생각")));
    let (_, mine) = get(&bot, &format!("/proposals?item={note}"));
    assert_eq!(mine["total"], 2);

    // 하나: 본문 바꾸기는 찾는 글 앞뒤를 싣는다. 본문 전체는 싣지 않는다
    let (st, one) = get(&bot, &format!("/proposal?id={}", text["id"]));
    assert_eq!(st, 200, "{one}");
    assert_eq!(
        (one["item"]["found"].as_i64(), one["item"]["before"].as_str(), one["item"]["after"].as_str()),
        (Some(1), Some("# 아침 생각\n\n오늘은 "), Some("입니다.\n"))
    );
    assert!(one["item"].get("body").is_none() && one["live"] == json!(true));
    let (_, m) = get(&bot, &format!("/proposal?id={}", rows[0]["id"]));
    assert_eq!(m["item"]["body"], "따뜻한 녹차");

    // 고르기는 주인만
    let (st, out) = call(&bot, "/proposals/accept", json!({"id": tags["id"], "version": 1}));
    assert_eq!((st, out["error"].as_str()), (403, Some("not_owner")));

    // 받아들이기: 태그를 더한다. 같은 노트의 본문 제안은 옛 판이면 못 받아들인다
    let (st, out) = call(&owner, "/proposals/accept", json!({"id": tags["id"], "version": 1}));
    assert_eq!(st, 200, "{out}");
    assert_eq!((out["status"].as_str(), out["decided_by"].as_str()), (Some("accepted"), Some("user")));
    assert_eq!(out["item"]["tags"], json!(["생각", "예시"]));
    let (st, out) = call(&owner, "/proposals/accept", json!({"id": tags["id"], "version": 2}));
    assert_eq!((st, out["error"].as_str()), (409, Some("proposal_closed")));
    let (st, out) = call(&owner, "/proposals/accept", json!({"id": text["id"], "version": 1}));
    assert_eq!((st, out["error"].as_str()), (409, Some("version_conflict")));
    // 고쳐서 받아들이기: 바꿀 글을 사람이 고친다
    let (st, out) =
        call(&owner, "/proposals/accept", json!({"id": text["id"], "version": ver_of(&db, &note), "change": {"replace": "고친 글"}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(out["item"]["body"], "# 아침 생각\n\n오늘은 고친 글입니다.\n");
    assert_eq!(out["applied"], json!({"body": "# 아침 생각\n\n오늘은 고친 글입니다.\n"}));

    // 나중에: 다음 날 8시까지 목록에서 빠진다
    let (st, out) = call(&owner, "/proposals/later", json!({"id": change["id"]}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(
        db.scalar(&format!(
            "select to_char(later_until at time zone 'Asia/Seoul', 'HH24:MI') from core.proposals where id = {}",
            change["id"]
        ))
        .unwrap(),
        "08:00"
    );
    let (_, list) = get(&owner, "/proposals");
    assert_eq!(list["total"], 1, "{list}");
    let (_, one) = get(&owner, &format!("/proposal?id={}", change["id"]));
    assert_eq!((one["later"].as_bool(), one["status"].as_str()), (Some(true), Some("open")));
    // 미룬 것도 받아들일 수 있다
    let (st, out) = call(&owner, "/proposals/accept", json!({"id": change["id"], "version": ver_of(&db, &task)}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(out["item"]["day"], "2026-12-30");

    // 기억 제안 고쳐서 받아들이기: 확인필요를 떼고 제목을 바꾼다
    let mp = rows[0]["id"].clone();
    let (st, out) =
        call(&owner, "/proposals/accept", json!({"id": mp, "version": ver_of(&db, &memory), "change": {"title": "녹차를 좋아한다"}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!((out["item"]["tags"].clone(), out["item"]["title"].as_str()), (json!(["지식"]), Some("녹차를 좋아한다")));

    // 칸 제안의 틀 칸은 바꿀 칸만: 받아들여도 다른 칸(종류)은 그대로, null 은 그 칸을 뺀다
    let (st, pc) = call(&bot, "/proposals", json!({"item_id": memory, "kind": "change", "change": {"props": {"출처": "문서에서 옴"}}}));
    assert_eq!(st, 201, "{pc}");
    let (st, out) = call(&owner, "/proposals/accept", json!({"id": pc["id"], "version": ver_of(&db, &memory)}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(
        (out["item"]["props"]["종류"].as_str(), out["item"]["props"]["출처"].as_str()),
        (Some("선호"), Some("문서에서 옴")),
        "{out}"
    );
    let (_, pc) = call(&bot, "/proposals", json!({"item_id": memory, "kind": "change", "change": {"props": {"출처": null}}}));
    let (st, out) = call(&owner, "/proposals/accept", json!({"id": pc["id"], "version": ver_of(&db, &memory)}));
    assert_eq!(st, 200, "{out}");
    assert!(out["item"]["props"].get("출처").is_none() && out["item"]["props"]["종류"] == "선호", "{out}");

    // 그대로 두기: 기억은 그만둠이 되고 다른 제안은 항목을 건드리지 않는다
    let (_, out) = call(&bot, "/remember", json!({"source_key": "m2", "kind": "사실", "title": "예시 사실"}));
    let m2 = out["items"][0]["id"].clone();
    let p2 = db.scalar(&format!("select id from core.proposals where item_id = {m2}")).unwrap();
    let (st, out) = call(&owner, "/proposals/reject", json!({"id": p2.parse::<i64>().unwrap(), "note": "틀림"}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(
        (out["status"].as_str(), out["decision_note"].as_str(), out["item"]["status"].as_str()),
        (Some("rejected"), Some("틀림"), Some("cancelled"))
    );
    let (_, t2) = call(&bot, "/proposals", json!({"item_id": note, "kind": "tags", "change": {"remove": ["예시"]}}));
    let before = ver_of(&db, &note);
    let (st, out) = call(&owner, "/proposals/reject", json!({"id": t2["id"]}));
    assert_eq!((st, out["status"].as_str()), (200, Some("rejected")));
    assert_eq!(ver_of(&db, &note), before, "태그 제안을 그대로 두면 노트는 그대로");

    // 옛 화면에서 기억을 먼저 받아들이면(확인필요 떼기) 제안은 목록에서 빠지고 고를 수 없다
    let (_, out) = call(&bot, "/remember", json!({"source_key": "m3", "kind": "사실", "title": "또 다른 사실"}));
    let m3 = out["items"][0]["id"].clone();
    let (st, out) = api.call(
        "PUT",
        "/item",
        Some(&json!({"id": m3, "expected_version": 1, "changes": {"tags": ["지식"]}})),
        &[("Authorization", owner.as_str())],
    );
    assert_eq!(st, 200, "{out}");
    let (_, list) = get(&owner, "/proposals");
    assert_eq!(list["total"], 0, "{list}");
    let p3: i64 = db.scalar(&format!("select id from core.proposals where item_id = {m3}")).unwrap().parse().unwrap();
    let (st, out) = call(&owner, "/proposals/accept", json!({"id": p3, "version": 2}));
    assert_eq!((st, out["error"].as_str()), (409, Some("proposal_stale")));
}

/// 제안 표를 만드는 마이그레이션은 지금 남아 있는 기억 제안(확인필요가 붙은 살아 있는 틀 「기억」)을 옮긴다.
/// 그 앞 판의 DB 에는 접수 말고 고치기 함수가 없어서, 끝까지 올린 DB 에서 표를 비우고 마이그레이션의 옮기기 문장만 다시 돌린다.
#[test]
fn migration_moves_open_memory_proposals() {
    let db = TestDb::migrated("proposals_migrate");
    let host = base().primary_host().to_owned();
    let cap = |key: &str, title: &str, tags: &str| {
        // 확인된 기억은 주인 쓰기(engram.owner)로만 생긴다
        let (who, owner) = if tags.contains("확인필요") { ("mybot", "off") } else { ("user", "on") };
        db.scalar(&format!(
            "select set_config('engram.owner', '{owner}', false); select (core.capture('{host}', 1, '{who}', '{key}', 'bot', 'x', \
             '[{{\"kind\": \"note\", \"type\": \"기억\", \"title\": \"{title}\", \"tags\": {tags}, \"props\": {{\"종류\": \"사실\"}}}}]'::jsonb, null) \
             -> 'items' -> 0 ->> 'id')"
        ))
        .unwrap()
    };
    let open = cap("a", "열린 제안", r#"["지식", "확인필요"]"#);
    let done = cap("b", "확인된 기억", r#"["지식"]"#);
    let gone = cap("c", "버린 제안", r#"["지식", "확인필요"]"#);
    db.scalar(&format!(
        "select core.update_item('{host}', 1, 'user', {gone}, 1, '{{\"status\": \"cancelled\"}}'::jsonb, null, null, null, 'user')"
    ))
    .unwrap();
    assert_eq!(db.scalar("select count(*) from core.proposals").unwrap(), "0", "접수 함수만 부르면 제안은 API 가 만든다");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engram/migrations");
    let file =
        std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.to_string_lossy().ends_with("_proposals.sql")).unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    let insert = &text[text.find("insert into core.proposals").unwrap()..];
    db.run(insert).unwrap();
    db.run(insert).unwrap();
    assert_eq!(
        db.scalar("select string_agg(item_id || ' ' || kind || ' ' || actor || ' ' || status, ',') from core.proposals").unwrap(),
        format!("{open} memory mybot open")
    );
    assert_ne!(open, done);
}
