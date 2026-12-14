//! 노트 공유 링크(마이그레이션 087, 스키마 share). 만들기·끊기·목록은 owner 범위의 소유자만 한다.
//! 공유본은 만든 때의 사본이다. 다시 내보내기(097)를 해야 같은 주소의 사본이 바뀐다. 링크 글자는 DB 에 있어 목록이 다시 내준다.
//! 공개 쪽이 부르는 share.view·share.image 는 링크가 살아 있을 때 그 사본만 내주고, share.view 는 열어 본 횟수를 센다. 시험 DB `rt_share_api_*` 만 쓴다. DB 역할은 만들지 않는다(클러스터 전체라서).

mod common;

use common::{Core, s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, Value, json};
use sha2::{Digest, Sha256};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn make(db: &TestDb, n: u8, actor: &str, scopes: &[&str]) -> String {
    let raw = format!("egt_{}", hex(&[n; 32]));
    let sha = hex(&Sha256::digest(raw.as_bytes()));
    let arr = scopes.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(",");
    db.scalar(&format!("select auth.token_new('{actor}', array[{arr}]::text[], 30, '시험', '{sha}', 'user')")).unwrap();
    format!("Bearer {raw}")
}

fn err(v: &Value) -> Option<&str> {
    v["error"].as_str()
}

fn sha_of(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// 공개 쪽이 보는 것. 없으면 Null.
fn view(db: &TestDb, token: &str) -> Value {
    let s = db.scalar(&format!("select share.view('{}')", sha_of(token))).unwrap();
    if s.is_empty() { Value::Null } else { serde_json::from_str(&s).unwrap() }
}

fn image(db: &TestDb, token: &str, n: i64) -> String {
    db.scalar(&format!("select share.image('{}', {n}) ->> 'hex'", sha_of(token))).unwrap()
}

#[test]
fn share_links_are_owner_only_snapshots() {
    let db = TestDb::migrated("share_api");
    let c = Core::new(&db);
    let tmp = Tmp::new("share_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let dev = make(&db, 2, "mybot", &["read", "write"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);

    // 그림 두 장(하나는 본문에 두 번), 없는 그림 번호 하나, 다른 노트 링크, 첨부 링크가 든 노트
    let png = "89504e470d0a1a0a0000000d49484452";
    let gif = "47494638396101000100800000ffffff";
    let img = |mime: &str, h: &str| {
        c.call(&format!("select core.image_add('{host}', {}, 'user', '{mime}', '{h}')", c.epoch))["id"].as_i64().unwrap()
    };
    let (a, b) = (img("image/png", png), img("image/gif", gif));
    let body = format!("첫 줄 ![](/img/{b}) 그리고 ![](/img/{a})\n다시 ![](/img/{b}) 없는 ![](/img/99999)\n[[다른 노트]] [파일](/file/7)");
    let cap = c.capture(&json!([{"kind": "note", "title": "공유할 노트", "body": body}]), "n1");
    let (note, v1) = (cap["items"][0]["id"].as_i64().unwrap(), cap["items"][0]["version"].as_i64().unwrap());
    let task = c.capture(&json!([{"kind": "task", "title": "할 일"}]), "t1")["items"][0]["id"].as_i64().unwrap();

    // ── 범위: 토큰 없이는 401, read·write 봇 토큰은 403
    assert_eq!(err(&api.post("/share", &json!({"actor": "user", "item": note})).1), Some("token_required"));
    assert_eq!(err(&api.get("/shares").1), Some("token_required"));
    for (path, body) in [("/share", json!({"item": note})), ("/share/refresh", json!({"id": 1})), ("/share/revoke", json!({"id": 1}))] {
        let (st, e) = post(path, body, &dev);
        assert_eq!((st, err(&e)), (403, Some("token_scope")), "{path}");
    }
    assert_eq!(err(&get("/shares", &dev).1), Some("token_scope"));
    assert_eq!(db.scalar("select count(*) from share.links").unwrap(), "0");

    // ── 만들기: 기본 7일
    let (st, made) = post("/share", json!({"item": note}), &me);
    assert_eq!(st, 201, "{made}");
    let token = made["token"].as_str().unwrap().to_owned();
    assert!(token.len() == 43 && token.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'-' || x == b'_'), "{token}");
    assert_eq!(made["path"], format!("/s/{token}"));
    assert_eq!((made["item_id"].as_i64(), made["title"].as_str(), made["images"].as_i64()), (Some(note), Some("공유할 노트"), Some(2)));
    let days = db
        .scalar(&format!("select round(extract(epoch from expires_at - created_at) / 86400) from share.links where id = {}", made["id"]))
        .unwrap();
    assert_eq!(days, "7");
    let kept = db
        .scalar(&format!("select token || '|' || encode(sha256, 'hex') || '|' || views from share.links where id = {}", made["id"]))
        .unwrap();
    assert_eq!(kept, format!("{token}|{}|0", sha_of(&token)), "링크 글자와 그 sha256 을 함께 둔다. 아직 아무도 안 열었다");

    // ── 공개 쪽이 보는 사본: 그림 번호는 나온 차례(b=1, a=2), 원본 번호와 노트 id 는 없다
    let seen = view(&db, &token);
    let sb = seen["body"].as_str().unwrap();
    assert_eq!(seen["title"], "공유할 노트");
    assert!(sb.starts_with("첫 줄 ![](/share-img/1) 그리고 ![](/share-img/2)\n다시 ![](/share-img/1) 없는 ![](/share-img/3)"), "{sb}");
    assert!(!sb.contains("/img/"), "{sb}");
    assert_eq!(seen["images"], json!([1, 2]), "없는 그림은 사본도 없다");
    assert!(seen.get("item_id").is_none() && seen.get("id").is_none(), "{seen}");
    assert_eq!((image(&db, &token, 1), image(&db, &token, 2), image(&db, &token, 3)), (gif.to_owned(), png.to_owned(), String::new()));
    assert!(view(&db, "x").is_null() && view(&db, &format!("{token}x")).is_null());
    assert_eq!(db.scalar("select share.view('not hex') is null").unwrap(), "t");
    // 열어 본 횟수: 글을 읽은 것만 센다(그림과 없는 링크는 아니다)
    assert_eq!(db.scalar(&format!("select views from share.links where id = {}", made["id"])).unwrap(), "1");

    // ── 원본을 고쳐도 공유본은 그대로
    c.update(note, v1, &json!({"title": "고친 제목", "body": "고친 본문"}));
    assert_eq!(view(&db, &token)["title"], "공유할 노트");

    // ── 기간: 0 은 끝나지 않음, 목록에 없는 값은 400, 노트가 아니면 404
    let (st, forever) = post("/share", json!({"item": note, "days": 0}), &me);
    assert_eq!((st, forever["expires_at"].clone(), forever["title"].as_str()), (201, Value::Null, Some("고친 제목")), "{forever}");
    let token2 = forever["token"].as_str().unwrap().to_owned();
    assert_ne!(token, token2);
    assert_eq!(post("/share", json!({"item": note, "days": 2}), &me).0, 400);
    assert_eq!(post("/share", json!({"item": note, "days": "7"}), &me).0, 400);
    assert_eq!(post("/share", json!({"item": task}), &me), (404, json!({"error": "not_found"})));
    assert_eq!(post("/share", json!({"item": 999999}), &me).0, 404);
    // 본문 actor 가 소유자가 아니면 owner 토큰이어도 안 된다
    assert_eq!(err(&post("/share", json!({"item": note, "actor": "mybot"}), &me).1), Some("actor_mismatch"));

    // ── 목록: 최근 것부터. 링크 글자(다시 복사), 열어 본 횟수, 사본 뒤로 노트가 바뀌었는지
    let (st, list) = get(&format!("/shares?item={note}"), &me);
    assert_eq!(st, 200);
    let rows = list.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0]["id"].clone(), rows[1]["id"].clone()), (forever["id"].clone(), made["id"].clone()));
    assert!(rows.iter().all(|r| r["expired"] == false && r["refreshed_at"].is_null()));
    assert_eq!(
        (rows[0]["token"].as_str(), rows[0]["views"].as_i64(), rows[0]["stale"].as_bool()),
        (Some(token2.as_str()), Some(0), Some(false))
    );
    assert_eq!(
        (rows[1]["token"].as_str(), rows[1]["views"].as_i64(), rows[1]["stale"].as_bool()),
        (Some(token.as_str()), Some(2), Some(true))
    );

    // ── 다시 내보내기: 같은 주소·기간·횟수 그대로, 사본만 지금 노트로. 그림 사본도 새로 뜬다
    let v2 = db.scalar(&format!("select version from core.items where id = {note}")).unwrap().parse::<i64>().unwrap();
    c.update(note, v2, &json!({"body": format!("새 본문 ![](/img/{a})")}));
    assert_eq!(view(&db, &token)["body"].as_str().map(|b| b.starts_with("첫 줄")), Some(true), "다시 내보내기 전에는 옛 사본");
    let (st, again) = post("/share/refresh", json!({"id": made["id"]}), &me);
    assert_eq!((st, again["title"].as_str(), again["images"].as_i64()), (200, Some("고친 제목"), Some(1)), "{again}");
    let seen = view(&db, &token);
    assert_eq!(
        (seen["title"].as_str(), seen["body"].as_str(), seen["images"].clone()),
        (Some("고친 제목"), Some("새 본문 ![](/share-img/1)"), json!([1]))
    );
    assert_eq!((image(&db, &token, 1), image(&db, &token, 2)), (png.to_owned(), String::new()));
    let row = get(&format!("/shares?item={note}"), &me).1[1].clone();
    assert_eq!(
        (row["token"].as_str(), row["views"].as_i64(), row["stale"].as_bool()),
        (Some(token.as_str()), Some(4), Some(false)),
        "{row}"
    );
    assert!(row["refreshed_at"].is_string() && row["expires_at"] == made["expires_at"], "{row}");
    assert_eq!(post("/share/refresh", json!({"id": 999999}), &me), (404, json!({"error": "not_found"})));
    assert_eq!(err(&post("/share/refresh", json!({"id": made["id"], "actor": "mybot"}), &me).1), Some("actor_mismatch"));
    assert_eq!(get(&format!("/shares?item={task}"), &me).1, json!([]));
    assert_eq!(get("/shares?item=x", &me).0, 400);

    // ── 끝난 링크는 안 열린다
    db.scalar(&format!(
        "update share.links set created_at = now() - interval '9 days', expires_at = now() - interval '1 day' where id = {}",
        made["id"]
    ))
    .unwrap();
    assert!(view(&db, &token).is_null());
    assert_eq!(image(&db, &token, 1), "");
    assert_eq!(get("/shares", &me).1[1]["expired"], true);

    // ── 끊기: 사본째 사라지고 그 링크는 다시 안 열린다
    let (st, gone) = post("/share/revoke", json!({"id": forever["id"]}), &me);
    assert_eq!((st, gone["revoked"].as_bool()), (200, Some(true)), "{gone}");
    assert!(view(&db, &token2).is_null());
    assert_eq!(post("/share/revoke", json!({"id": forever["id"]}), &me).1["revoked"], false);
    assert_eq!(db.scalar(&format!("select count(*) from share.images where link_id = {}", forever["id"])).unwrap(), "0");

    // ── 노트를 완전 삭제하면 공유도 지워진다
    db.scalar(&format!("select core.purge_item('{host}', {}, 'user', {note}, false, null, '시험', true)", c.epoch)).unwrap();
    assert_eq!(db.scalar("select count(*) from share.links").unwrap(), "0");
    assert_eq!(db.scalar("select count(*) from share.images").unwrap(), "0");
}

#[test]
fn share_schema_is_closed_to_public() {
    let db = TestDb::migrated("share_priv");
    // 공개 쪽 역할은 따로 grant 받는다. PUBLIC(모든 역할)은 스키마를 못 쓰니 안의 함수도 못 부른다.
    // 소유자 권한으로 도는 것은 공개 쪽이 부르는 두 함수뿐이다
    let row = db
        .scalar(
            "select has_schema_privilege('public', 'share', 'USAGE')::text || '|' || \
             string_agg(p.proname || ':' || p.prosecdef::text, ',' order by p.proname) \
             from pg_proc p where p.pronamespace = 'share'::regnamespace",
        )
        .unwrap();
    assert_eq!(row, "false|create:false,image:true,list:false,refresh:false,revoke:false,snap:false,view:true");
    // 소유자 권한으로 도는 두 함수는 search_path 를 묶어 둔다
    let paths = db
        .scalar("select string_agg(array_to_string(proconfig, ' '), ',' order by proname) from pg_proc where pronamespace = 'share'::regnamespace and prosecdef")
        .unwrap();
    assert_eq!(paths, "search_path=pg_catalog, pg_temp,search_path=pg_catalog, pg_temp");
}
