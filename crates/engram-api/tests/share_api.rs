//! 노트 공유 링크(마이그레이션 087, 스키마 share). 만들기·끊기·목록은 owner 범위의 소유자만 한다.
//! 공유본은 만든 때의 사본이다. 다시 내보내기(098)를 해야 같은 주소의 사본이 바뀐다. 링크 글자는 DB 에 있어 목록이 다시 내준다.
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

/// 받는 링크의 주인 쪽: 만들기 → (공개 쪽이 줄을 넣음) → 받은 줄 읽기 → 표에 넣기(비밀값은 남김) → 버리기 → 마감.
#[test]
fn form_rows_reach_the_note_only_through_accept() {
    let db = TestDb::migrated("share_form_api");
    let c = Core::new(&db);
    let tmp = Tmp::new("share_form_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let dev = make(&db, 2, "mybot", &["read", "write"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let submit = |token: &str, vals: Value| -> Value {
        let lit = vals.to_string().replace('\'', "''");
        serde_json::from_str(&db.scalar(&format!("select share.submit('{}', '{lit}'::jsonb)", sha_of(token))).unwrap()).unwrap()
    };

    let body = "모임 안내\n\n| 이름 | 참석 | 한마디 |\n| --- | --- | --- |\n| 김하나 | 참석 | 케이크 |\n\n끝 문단";
    let cap = c.capture(&json!([{"kind": "note", "title": "참석 조사", "body": body}]), "n1");
    let (note, v1) = (cap["items"][0]["id"].as_i64().unwrap(), cap["items"][0]["version"].as_i64().unwrap());
    let fields = json!([{"name": "이름", "format": "text", "required": true},
                        {"name": "참석", "format": "select", "options": ["참석", "불참"]},
                        {"name": "한마디", "format": "longtext"}]);

    // ── 범위: 봇 토큰은 다섯 경로 모두 403
    for (path, b) in [
        ("/share/form", json!({"item": note, "fields": fields})),
        ("/share/accept", json!({"link": 1, "version": 1})),
        ("/share/discard", json!({"link": 1})),
        ("/share/close", json!({"id": 1})),
        ("/share/comments", json!({"id": 1})),
    ] {
        assert_eq!(err(&post(path, b, &dev).1), Some("token_scope"), "{path}");
    }
    assert_eq!(err(&get("/shares/rows", &dev).1), Some("token_scope"));

    // ── 만들기: 칸 정의가 틀리면 거절, 맞으면 링크는 응답에만
    assert_eq!(post("/share/form", json!({"item": note}), &me).0, 400);
    let (st, e) = post("/share/form", json!({"item": note, "fields": [{"name": "참석", "format": "select"}]}), &me);
    assert_eq!((st, err(&e)), (409, Some("bad_share_fields")));
    let (st, made) = post("/share/form", json!({"item": note, "days": 7, "fields": fields}), &me);
    assert_eq!((st, made["kind"].as_str()), (201, Some("form")), "{made}");
    let (link, token) = (made["id"].as_i64().unwrap(), made["token"].as_str().unwrap().to_owned());
    assert_eq!(made["path"], format!("/s/{token}"));
    let seen = view(&db, &token);
    assert_eq!((seen["body"].as_str(), seen["open"].as_bool()), (Some(""), Some(true)), "받는 사람은 노트의 표를 못 본다: {seen}");

    // ── 공개 쪽이 줄 넷을 넣는다. 하나는 문법 기호, 하나는 비밀값
    for vals in [
        json!(["홍길동", "참석", "조금 늦어요"]),
        json!(["이두리", "불참", "[[비밀 노트]] @user | <b>굵게</b> https://x.example ![그림](/img/1)"]),
        json!(["박셋", "참석", "password = hunter2"]),
        json!(["최넷", "불참", "다음에"]),
    ] {
        assert_eq!(submit(&token, vals.clone()), json!({"ok": true}), "{vals}");
    }

    // ── 받은 줄 읽기: 넣기 전에는 노트에도 검색에도 없다
    let (st, boxes) = get(&format!("/shares/rows?item={note}"), &me);
    assert_eq!(st, 200, "{boxes}");
    let b = &boxes[0];
    assert_eq!((b["id"].as_i64(), b["received"].as_i64(), b["rows"].as_array().unwrap().len()), (Some(link), Some(4), 4));
    assert_eq!(b["rows"][0]["vals"], json!(["홍길동", "참석", "조금 늦어요"]));
    assert_eq!(b["fields"][1]["options"], json!(["참석", "불참"]));
    let ids: Vec<i64> = b["rows"].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect();
    assert_eq!(db.scalar(&format!("select strpos(body, '홍길동') from core.items where id = {note}")).unwrap(), "0");
    assert_eq!(get("/shares/rows?item=x", &me).0, 400);

    // ── 표에 넣기: 고른 줄만, 판 번호가 낡으면 아무것도 안 바뀐다
    assert_eq!(post("/share/accept", json!({"link": link}), &me).0, 400);
    assert_eq!(post("/share/accept", json!({"link": link, "version": v1, "rows": []}), &me).0, 400);
    assert_eq!(post("/share/accept", json!({"link": link, "version": v1, "rows": ["1"]}), &me).0, 400);
    assert_eq!(post("/share/accept", json!({"link": 999999, "version": v1}), &me).0, 404);
    let (st, e) = post("/share/accept", json!({"link": link, "version": v1 + 5, "rows": [ids[0]]}), &me);
    assert_eq!((st, err(&e)), (409, Some("version_conflict")), "{e}");
    assert_eq!(db.scalar("select count(*) from share.rows").unwrap(), "4");
    let (st, one) = post("/share/accept", json!({"link": link, "version": v1, "rows": [ids[0]]}), &me);
    assert_eq!((st, one["accepted"].as_i64(), one["held"].clone()), (200, Some(1), json!([])), "{one}");
    let v2 = one["item"]["item"]["version"].as_i64().or(one["item"]["version"].as_i64()).unwrap();
    assert!(v2 > v1, "{one}");

    // ── 나머지 전부: 비밀값이 든 줄은 함에 남고 이유가 온다. 바깥 글의 문법은 힘이 빠진다
    let (st, rest) = post("/share/accept", json!({"link": link, "version": v2}), &me);
    assert_eq!((st, rest["accepted"].as_i64()), (200, Some(2)), "{rest}");
    assert_eq!(rest["held"], json!([{"id": ids[2], "rule": "password"}]));
    let now: String =
        serde_json::from_str(&db.scalar(&format!("select to_jsonb(body) from core.items where id = {note}")).unwrap()).unwrap();
    let want_head = "모임 안내\n\n| 이름 | 참석 | 한마디 |\n| --- | --- | --- |\n| 김하나 | 참석 | 케이크 |\n| 홍길동 | 참석 | 조금 늦어요 |\n| 이두리 | 불참 | ";
    assert!(now.starts_with(want_head) && now.ends_with("| 최넷 | 불참 | 다음에 |\n\n끝 문단"), "{now}");
    assert!(now.contains(r"\[\[비밀 노트\]\] \@user \| \<b>굵게\</b> https:\//x.example \!\[그림\](/img/1)"), "{now}");
    assert!(!now.contains("hunter2"), "{now}");
    assert_eq!(db.scalar(&format!("select '바깥에서 받음' = any (tags) from core.items where id = {note}")).unwrap(), "t");
    assert_eq!(db.scalar("select count(*) from core.links").unwrap(), "0", "바깥 글의 [[ ]] 는 연결이 되지 않는다");
    // 걸린 줄만 다시 넣으면 넣은 것 없이 이유만 온다. 없는 줄은 share_no_rows
    let v3 = db.scalar(&format!("select version from core.items where id = {note}")).unwrap().parse::<i64>().unwrap();
    let (st, held) = post("/share/accept", json!({"link": link, "version": v3, "rows": [ids[2]]}), &me);
    assert_eq!((st, held["accepted"].as_i64(), held["held"][0]["rule"].as_str()), (200, Some(0), Some("password")), "{held}");
    assert_eq!(err(&post("/share/accept", json!({"link": link, "version": v3, "rows": [999999]}), &me).1), Some("share_no_rows"));

    // ── 버리기: 걸린 줄을 버리면 함이 빈다. 받은 줄 수는 그대로다
    let (st, gone) = post("/share/discard", json!({"link": link, "rows": [ids[2]]}), &me);
    assert_eq!((st, gone["discarded"].as_i64()), (200, Some(1)), "{gone}");
    let b = &get(&format!("/shares/rows?item={note}"), &me).1[0];
    assert_eq!((b["rows"].clone(), b["received"].as_i64()), (json!([]), Some(4)));
    assert_eq!(post("/share/discard", json!({"link": link}), &me).1["discarded"], 0);

    // ── 마감: 더 받지 않는다. 두 번째 마감과 읽는 링크 마감은 closed 가 거짓
    let (st, shut) = post("/share/close", json!({"id": link}), &me);
    assert_eq!((st, shut["closed"].as_bool()), (200, Some(true)), "{shut}");
    assert_eq!(submit(&token, json!(["늦은이", "참석", ""])), json!({"ok": false, "error": "closed"}));
    assert_eq!(view(&db, &token)["open"], false);
    assert_eq!(post("/share/close", json!({"id": link}), &me).1["closed"], false);
    let read = post("/share", json!({"item": note}), &me).1;
    assert_eq!(post("/share/close", json!({"id": read["id"]}), &me).1["closed"], false);

    // ── 읽는 링크의 의견 칸: 켜면 같은 함으로 받고, 비밀값 거르개도 같다. 받는 링크에는 못 켠다
    let (rid, rtoken) = (read["id"].as_i64().unwrap(), read["token"].as_str().unwrap().to_owned());
    assert_eq!(db.scalar(&format!("select share.submit('{}', '[\"x\"]'::jsonb) is null", sha_of(&rtoken))).unwrap(), "t");
    assert_eq!(err(&post("/share/comments", json!({"id": link}), &me).1), Some("not_found"));
    assert_eq!(post("/share/comments", json!({}), &me).0, 400);
    let (st, on) = post("/share/comments", json!({"id": rid}), &me);
    assert_eq!((st, on["open"].as_bool()), (200, Some(true)), "{on}");
    assert_eq!(view(&db, &rtoken)["open"], true);
    for vals in [json!(["잘 읽었어요 [[비밀 노트]]"]), json!(["api_key = sk-abcdefghijklmnopqrstuvwxyz012345"])] {
        assert_eq!(submit(&rtoken, vals.clone()), json!({"ok": true}), "{vals}");
    }
    let boxes = get(&format!("/shares/rows?item={note}"), &me).1;
    let b = boxes.as_array().unwrap().iter().find(|b| b["id"] == rid).unwrap_or_else(|| panic!("{boxes}"));
    assert_eq!((b["kind"].as_str(), b["rows"].as_array().unwrap().len()), (Some("read"), 2), "{b}");
    let v4 = db.scalar(&format!("select version from core.items where id = {note}")).unwrap().parse::<i64>().unwrap();
    let (st, put) = post("/share/accept", json!({"link": rid, "version": v4}), &me);
    assert_eq!((st, put["accepted"].as_i64(), put["held"].as_array().map(Vec::len)), (200, Some(1), Some(1)), "{put}");
    let now: String =
        serde_json::from_str(&db.scalar(&format!("select to_jsonb(body) from core.items where id = {note}")).unwrap()).unwrap();
    assert!(now.ends_with("| 의견 |\n| --- |\n| 잘 읽었어요 \\[\\[비밀 노트\\]\\] |") && !now.contains("sk-abc"), "{now}");
    assert_eq!(db.scalar("select count(*) from core.links").unwrap(), "0");
    assert_eq!(post("/share/close", json!({"id": rid}), &me).1["closed"], true);
    assert_eq!(submit(&rtoken, json!(["늦음"])), json!({"ok": false, "error": "closed"}));
    assert_eq!(view(&db, &rtoken)["title"], "참석 조사", "의견 칸을 닫아도 글은 열려 있다");
    assert!(get(&format!("/shares/rows?item={note}"), &me).1[0]["closed_at"].is_string());
}

#[test]
fn share_schema_is_closed_to_public() {
    let db = TestDb::migrated("share_priv");
    // 공개 쪽 역할은 따로 grant 받는다. PUBLIC(모든 역할)은 스키마를 못 쓰니 안의 함수도 못 부른다.
    // 소유자 권한으로 도는 것은 공개 쪽이 부르는 세 함수뿐이다(읽기 둘과, 받는 링크에 한 줄 넣는 submit)
    let row = db
        .scalar(
            "select has_schema_privilege('public', 'share', 'USAGE')::text || '|' || \
             string_agg(p.proname || ':' || p.prosecdef::text, ',' order by p.proname) \
             from pg_proc p where p.pronamespace = 'share'::regnamespace",
        )
        .unwrap();
    assert_eq!(
        row,
        "false|accept:false,auto:false,auto_sync:false,close:false,comment_open:false,create:false,discard:false,form_create:false,form_create_for_type:false,image:true,inbox:false,list:false,refresh:false,revoke:false,snap:false,submit:true,view:true"
    );
    // 소유자 권한으로 도는 세 함수는 search_path 를 묶어 둔다
    let paths = db
        .scalar("select string_agg(array_to_string(proconfig, ' '), ',' order by proname) from pg_proc where pronamespace = 'share'::regnamespace and prosecdef")
        .unwrap();
    assert_eq!(paths, "search_path=pg_catalog, pg_temp,search_path=pg_catalog, pg_temp,search_path=pg_catalog, pg_temp");
}

/// 자동 반영(102). 켠 읽는 링크는 노트가 저장될 때마다(누가 저장하든) 사본이 따라 바뀐다. 기본은 끔이고 켜고 끄기는 소유자만 한다.
/// 민감 태그·휴지통은 자동 반영을 끄고, 사본 뜨기가 실패해도 노트 저장은 된다.
#[test]
fn auto_links_follow_the_note() {
    let db = TestDb::migrated("share_auto_api");
    let c = Core::new(&db);
    let tmp = Tmp::new("share_auto_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let dev = make(&db, 2, "mybot", &["read", "write"]);
    let get = |path: &str, auth: &str| api.call("GET", path, None, &[("Authorization", auth)]);
    let post = |path: &str, body: Value, auth: &str| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let img = |mime: &str, h: &str| {
        c.call(&format!("select core.image_add('{host}', {}, 'user', '{mime}', '{h}')", c.epoch))["id"].as_i64().unwrap()
    };
    let (png, gif) = ("89504e470d0a1a0a0000000d49484452", "47494638396101000100800000ffffff");
    let (a, b) = (img("image/png", png), img("image/gif", gif));
    let ver = |id: i64| db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse::<i64>().unwrap();
    // 봇(mybot)의 저장과 소유자(user)의 저장. 둘 다 반영된다
    let save = |id: i64, changes: Value| c.update(id, ver(id), &changes);
    let save_user = |id: i64, changes: Value| {
        c.call(&format!(
            "select core.update_item('{host}', {}, 'user', {id}, {}, '{}'::jsonb, null, null, null)",
            c.epoch,
            ver(id),
            changes.to_string().replace('\'', "''")
        ))
    };
    let row = |item: i64, link: &Value| {
        get(&format!("/shares?item={item}"), &me).1.as_array().unwrap().iter().find(|r| r["id"] == *link).cloned().unwrap()
    };
    let xmin = |link: &Value| {
        db.scalar(&format!("select string_agg(xmin::text, ',' order by n) from share.images where link_id = {link}")).unwrap()
    };
    let auto = |link: &Value, on: bool| post("/share/auto", json!({"id": link, "on": on}), &me);

    let note = c.capture(&json!([{"kind": "note", "title": "따라갈 노트", "body": format!("첫째 ![](/img/{a}) 없는 ![](/img/99999)")}]), "n1")
        ["items"][0]["id"]
        .as_i64()
        .unwrap();
    let l1 = post("/share", json!({"item": note}), &me).1;
    let l2 = post("/share", json!({"item": note}), &me).1;
    let (id1, t1, t2) = (l1["id"].clone(), l1["token"].as_str().unwrap().to_owned(), l2["token"].as_str().unwrap().to_owned());

    // ── 기본은 끔: 노트를 고쳐도 사본은 그대로
    save(note, json!({"body": format!("둘째 ![](/img/{a}) 없는 ![](/img/99999)")}));
    assert!(view(&db, &t1)["body"].as_str().unwrap().starts_with("첫째"));
    let r = row(note, &id1);
    assert_eq!((r["auto"].as_bool(), r["stale"].as_bool()), (Some(false), Some(true)), "{r}");

    // ── 켜기는 소유자만. 켜면 그 자리에서 지금 글이 된다
    let (st, e) = post("/share/auto", json!({"id": id1, "on": true}), &dev);
    assert_eq!((st, err(&e)), (403, Some("token_scope")));
    assert_eq!(err(&post("/share/auto", json!({"id": id1, "on": true, "actor": "mybot"}), &me).1), Some("actor_mismatch"));
    assert_eq!(post("/share/auto", json!({"id": id1}), &me).0, 400);
    assert_eq!(post("/share/auto", json!({"id": id1, "on": 1}), &me).0, 400);
    assert_eq!(auto(&json!(999999), true), (404, json!({"error": "not_found"})));
    assert_eq!(db.scalar(&format!("select auto from share.links where id = {id1}")).unwrap(), "f");
    assert_eq!(auto(&id1, true), (200, json!({"id": id1, "auto": true})));
    assert!(view(&db, &t1)["body"].as_str().unwrap().starts_with("둘째"));

    // ── 봇의 저장: 제목·본문이 따라간다. 그림 목록이 그대로면 그림 줄은 다시 쓰지 않고, 본문의 그림 주소는 늘 바꾼다(없는 그림 번호도)
    let (x0, before) = (xmin(&id1), row(note, &id1));
    save(note, json!({"title": "고친 제목", "body": format!("셋째 ![](/img/{a}) 없는 ![](/img/99999)")}));
    let seen = view(&db, &t1);
    assert_eq!(
        (seen["title"].as_str(), seen["body"].as_str(), seen["images"].clone()),
        (Some("고친 제목"), Some("셋째 ![](/share-img/1) 없는 ![](/share-img/2)"), json!([1]))
    );
    assert_eq!(xmin(&id1), x0, "그림 목록이 같으면 그림 사본을 다시 쓰지 않는다");
    assert_eq!(image(&db, &t1, 1), png);
    let r = row(note, &id1);
    assert_eq!((r["auto"].as_bool(), r["stale"].as_bool()), (Some(true), Some(false)), "{r}");
    assert!(r["token"] == before["token"] && r["expires_at"] == before["expires_at"] && r["refreshed_at"].is_string(), "{r}");
    assert_eq!(r["views"].as_i64(), before["views"].as_i64().map(|n| n + 1), "열어 본 횟수는 저장으로 바뀌지 않는다(방금 한 번 열었다)");

    // ── 소유자의 저장: 그림이 바뀌면 사본 그림도 새로 뜬다
    save_user(note, json!({"body": format!("넷째 ![](/img/{b}) ![](/img/{a})")}));
    let seen = view(&db, &t1);
    assert_eq!((seen["body"].as_str(), seen["images"].clone()), (Some("넷째 ![](/share-img/1) ![](/share-img/2)"), json!([1, 2])));
    assert_eq!((image(&db, &t1, 1), image(&db, &t1, 2)), (gif.to_owned(), png.to_owned()));
    // 태그만 바꾼 저장도 사본의 판 번호를 맞춘다(「노트가 바뀜」이 뜨지 않는다)
    save(note, json!({"tags": ["메모"]}));
    assert_eq!(row(note, &id1)["stale"], false);

    // ── 같은 노트의 켜지 않은 링크는 그대로
    assert!(view(&db, &t2)["body"].as_str().unwrap().starts_with("첫째"));

    // ── 의견 칸과 같이: 자동 반영 뒤에도 의견 칸이 남는다
    assert_eq!(post("/share/comments", json!({"id": id1}), &me).0, 200);
    save(note, json!({"body": "다섯째"}));
    let seen = view(&db, &t1);
    assert_eq!((seen["body"].as_str(), seen["open"].as_bool(), seen["fields"].is_array()), (Some("다섯째"), Some(true), true), "{seen}");

    // ── 102 전에 뜬 사본(src 없음): 본문에서 그림이 다 빠지면 다시 내보낼 때 옛 그림 사본도 지워진다
    let id2 = l2["id"].clone();
    db.scalar(&format!("update share.images set src = null where link_id = {id2}")).unwrap();
    assert_eq!(db.scalar(&format!("select count(*) from share.images where link_id = {id2} and src is null")).unwrap(), "1");
    assert_eq!(post("/share/refresh", json!({"id": id2}), &me).1["images"], 0);
    assert_eq!((view(&db, &t2)["images"].clone(), image(&db, &t2, 1)), (json!([]), String::new()));

    // ── 사본 뜨기가 실패해도(그림 51장) 노트 저장은 된다. 사본은 옛 글, 다음 저장에 다시 따라온다
    let many = (1001..=1051).map(|n| format!("![](/img/{n})")).collect::<Vec<_>>().join(" ");
    let out = save(note, json!({"body": many}));
    assert_eq!(out["item"]["body"], many, "{out}");
    assert_eq!(view(&db, &t1)["body"], "다섯째");
    let r = row(note, &id1);
    assert_eq!((r["auto"].as_bool(), r["stale"].as_bool()), (Some(true), Some(true)), "{r}");
    assert_eq!(err(&post("/share/refresh", json!({"id": id1}), &me).1), Some("share_too_many_images"));
    save(note, json!({"body": "여섯째"}));
    assert_eq!((view(&db, &t1)["body"].as_str(), row(note, &id1)["stale"].as_bool()), (Some("여섯째"), Some(false)));

    // ── 끄면 다음 저장은 안 나간다. 다시 켜면 바로 나간다
    assert_eq!(auto(&id1, false), (200, json!({"id": id1, "auto": false})));
    save(note, json!({"body": "일곱째"}));
    assert_eq!(view(&db, &t1)["body"], "여섯째");
    assert_eq!(auto(&id1, true).0, 200);
    assert_eq!(view(&db, &t1)["body"], "일곱째");

    // ── 민감 태그: 붙인 저장부터 안 나가고 자동 반영이 꺼진다. 민감 노트에는 못 켠다. 태그를 떼도 저절로 다시 켜지지 않는다
    save(note, json!({"tags": ["민감"], "body": "숨길 글"}));
    assert_eq!(view(&db, &t1)["body"], "일곱째");
    assert_eq!(row(note, &id1)["auto"], false);
    assert_eq!(err(&auto(&id1, true).1), Some("share_sensitive"));
    // 손으로 만들기·다시 내보내기도 거절. 있던 링크는 옛 사본 그대로 남는다
    assert_eq!(post("/share", json!({"item": note}), &me), (409, json!({"error": "share_sensitive"})));
    assert_eq!(post("/share/refresh", json!({"id": id1}), &me), (409, json!({"error": "share_sensitive"})));
    assert_eq!(
        post("/share/form", json!({"item": note, "fields": [{"name": "이름", "format": "text"}]}), &me),
        (409, json!({"error": "share_sensitive"}))
    );
    assert_eq!(view(&db, &t1)["body"], "일곱째");
    // 민감 떼기는 주인만 한다(작업판 8188, core.hidden_exit)
    let changes = json!({"tags": [], "body": "여덟째"});
    let untag = json!({"id": note, "expected_version": ver(note), "changes": changes});
    assert_eq!(api.call("PUT", "/item", Some(&untag), &[("Authorization", &me)]).0, 200);
    assert_eq!((view(&db, &t1)["body"].as_str(), row(note, &id1)["auto"].as_bool()), (Some("일곱째"), Some(false)));
    assert_eq!(auto(&id1, true).0, 200);
    assert_eq!(view(&db, &t1)["body"], "여덟째");

    // ── 휴지통: 보내면 자동 반영이 꺼지고 링크 글은 마지막 사본 그대로. 휴지통 노트에는 못 켠다
    save(note, json!({"status": "cancelled"}));
    assert_eq!((view(&db, &t1)["body"].as_str(), row(note, &id1)["auto"].as_bool()), (Some("여덟째"), Some(false)));
    assert_eq!(auto(&id1, true), (404, json!({"error": "not_found"})));

    // ── 받는 링크와 끝난 링크에는 못 켠다(원고 글은 링크를 못 만들고, 노트의 틀은 나중에 바뀌지 않는다)
    let other = c.capture(&json!([{"kind": "note", "title": "둘째 노트", "body": "글"}]), "n2")["items"][0]["id"].as_i64().unwrap();
    let form = post("/share/form", json!({"item": other, "fields": [{"name": "이름", "format": "text"}]}), &me).1;
    assert_eq!(auto(&form["id"], true), (404, json!({"error": "not_found"})));
    let old = post("/share", json!({"item": other}), &me).1;
    db.scalar(&format!(
        "update share.links set created_at = now() - interval '9 days', expires_at = now() - interval '1 day' where id = {}",
        old["id"]
    ))
    .unwrap();
    assert_eq!(auto(&old["id"], true), (404, json!({"error": "not_found"})));
}

/// 틀로 받는 링크(099). 질문은 틀의 칸에서 뜨고, 받은 줄은 `share.accept` 가 그 틀의 항목으로 만든다.
/// 공개 쪽은 그대로 `share.submit` 만 부른다. 틀 검사·비밀값 거르개에 걸린 줄은 함에 남는다.
#[test]
fn form_rows_become_items_of_a_type() {
    let db = TestDb::migrated("share_type_api");
    let c = Core::new(&db);
    let tmp = Tmp::new("share_type_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let (host, ep) = (base().primary_host().to_owned(), base().epoch());
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let get = |path: &str| api.call("GET", path, None, &[("Authorization", &me)]);
    let post = |path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", &me)]);
    let submit = |token: &str, vals: Value| -> Value {
        let lit = vals.to_string().replace('\'', "''");
        serde_json::from_str(&db.scalar(&format!("select share.submit('{}', '{lit}'::jsonb)", sha_of(token))).unwrap()).unwrap()
    };
    let put_type = |name: &str, kind: &str, props: Value| {
        let lit = props.to_string().replace('\'', "''");
        db.scalar(&format!("select core.put_type('{host}', {ep}, 'user', '{name}', '{kind}', null, '[]', '{lit}'::jsonb, null)")).unwrap();
    };
    put_type(
        "독서",
        "note",
        json!([{"name": "저자", "format": "text", "required": true}, {"name": "쪽수", "format": "number"},
               {"name": "읽은 날", "format": "date"}, {"name": "별점", "format": "select", "options": ["상", "중", "하"]},
               {"name": "다 읽음", "format": "check"}, {"name": "갈래", "format": "multiselect", "options": ["소설", "과학", "역사"]},
               {"name": "링크", "format": "url"}, {"name": "관련", "format": "ref", "ref_kind": "note"},
               {"name": "메모", "format": "text", "hidden": true}]),
    );
    put_type("묶인 틀", "note", json!([{"name": "관련", "format": "ref", "required": true}]));
    put_type("제목 칸 틀", "note", json!([{"name": "제목", "format": "text"}]));
    put_type("모임", "event", json!([]));
    let cap = c.capture(&json!([{"kind": "note", "title": "독서 모임", "body": "안내"}]), "n1");
    let (note, v1) = (cap["items"][0]["id"].as_i64().unwrap(), cap["items"][0]["version"].as_i64().unwrap());

    // ── 만들기: 못 쓰는 틀은 거절. 칸과 틀을 같이 보내도 거절
    for bad in ["없는 틀", "작업", "묶인 틀", "제목 칸 틀", "모임"] {
        let (st, e) = post("/share/form", json!({"item": note, "type": bad}));
        assert_eq!((st, err(&e)), (409, Some("share_type_unfit")), "{bad}: {e}");
    }
    assert_eq!(post("/share/form", json!({"item": note, "type": "독서", "fields": [{"name": "a", "format": "text"}]})).0, 400);
    assert_eq!(post("/share/form", json!({"item": note, "type": 3})).0, 400);
    assert_eq!(db.scalar("select count(*) from share.links").unwrap(), "0");
    let (st, made) = post("/share/form", json!({"item": note, "days": 7, "type": "독서"}));
    assert_eq!((st, made["type"].as_str(), made["kind"].as_str()), (201, Some("독서"), Some("form")), "{made}");
    let (link, token) = (made["id"].as_i64().unwrap(), made["token"].as_str().unwrap().to_owned());
    // 질문: 제목이 맨 앞, 틀의 칸이 차례대로. 다른 항목을 가리키는 칸과 숨긴 칸은 없다
    assert_eq!(
        view(&db, &token)["fields"],
        json!([{"name": "제목", "format": "text", "required": true}, {"name": "저자", "format": "text", "required": true},
               {"name": "쪽수", "format": "number", "required": false}, {"name": "읽은 날", "format": "date", "required": false},
               {"name": "별점", "format": "select", "options": ["상", "중", "하"], "required": false},
               {"name": "다 읽음", "format": "select", "options": ["예", "아니오"], "required": false},
               {"name": "갈래", "format": "text", "required": false}, {"name": "링크", "format": "text", "required": false}])
    );

    // ── 공개 쪽이 줄 다섯을 넣는다(받는 쪽 검사는 칸 정의만 본다)
    assert_eq!(submit(&token, json!(["제목만"]))["error"], "bad", "꼭 채우는 저자가 빔");
    for vals in [
        json!(["코스모스 [[비밀 노트]] @user", "칼 세이건", "719", "2026-12-01", "상", "예", "과학, 역사", "https://example.com/a"]),
        json!(["짧은 책", "아무개"]),
        json!(["주소가 틀린 책", "아무개", "", "", "", "아니오", "", "주소 아님"]),
        json!(["갈래가 틀린 책", "아무개", "", "", "", "", "요리"]),
        json!(["비밀이 든 책", "password = hunter2"]),
    ] {
        assert_eq!(submit(&token, vals.clone()), json!({"ok": true}), "{vals}");
    }
    let boxes = get(&format!("/shares/rows?item={note}")).1;
    assert_eq!((boxes[0]["type"].as_str(), boxes[0]["rows"].as_array().unwrap().len()), (Some("독서"), 5), "{boxes}");
    let ids: Vec<i64> = boxes[0]["rows"].as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect();
    assert_eq!(get(&format!("/shares?item={note}")).1[0]["type"], "독서");
    assert_eq!(db.scalar("select count(*) from core.items where type = '독서'").unwrap(), "0", "넣기 전에는 항목이 없다");

    // ── 항목으로 넣기: 판 번호 없이. 맞는 줄만 항목이 되고, 틀에 안 맞는 줄과 비밀값이 든 줄은 함에 남는다
    let (st, out) = post("/share/accept", json!({"link": link}));
    assert_eq!((st, out["accepted"].as_i64(), out["type"].as_str()), (200, Some(2), Some("독서")), "{out}");
    assert_eq!(out["failed"], json!([ids[2], ids[3]]));
    assert_eq!(out["held"], json!([{"id": ids[4], "rule": "password"}]));
    let items: Value = serde_json::from_str(
        &db.scalar("select jsonb_agg(jsonb_build_object('kind', kind, 'title', title, 'props', props, 'tags', tags, 'by', created_by) order by id) from core.items where type = '독서'")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        items,
        json!([{"kind": "note", "title": "코스모스 [[비밀 노트]] @user", "tags": ["바깥에서 받음"], "by": "user",
                "props": {"저자": "칼 세이건", "쪽수": 719, "읽은 날": "2026-12-01", "별점": "상", "다 읽음": true,
                          "갈래": ["과학", "역사"], "링크": "https://example.com/a"}},
               {"kind": "note", "title": "짧은 책", "tags": ["바깥에서 받음"], "by": "user", "props": {"저자": "아무개"}}])
    );
    assert_eq!(db.scalar("select count(*) from core.links").unwrap(), "0", "바깥 글의 [[ ]] 와 @ 는 연결이 되지 않는다");
    assert_eq!(db.scalar(&format!("select version from core.items where id = {note}")).unwrap(), v1.to_string(), "노트는 그대로다");
    assert_eq!(
        db.scalar("select string_agg(id::text, ',' order by id) from share.rows").unwrap(),
        format!("{},{},{}", ids[2], ids[3], ids[4])
    );
    // 다시 눌러도 남은 줄은 그대로 남고 항목이 더 생기지 않는다. 고른 줄만 넣기도 같다
    let (st, again) = post("/share/accept", json!({"link": link, "rows": [ids[2]]}));
    assert_eq!((st, again["accepted"].as_i64(), again["failed"].clone()), (200, Some(0), json!([ids[2]])), "{again}");
    assert_eq!(db.scalar("select count(*) from core.items where type = '독서'").unwrap(), "2");
    assert_eq!(err(&post("/share/accept", json!({"link": link, "rows": [999999]})).1), Some("share_no_rows"));

    // ── 틀이 바뀌어 칸이 없어지면 그 칸을 채운 줄은 남는다. 버리면 함이 빈다
    assert_eq!(submit(&token, json!(["나중 책", "아무개", "10"])), json!({"ok": true}));
    put_type_again(&db, &host, ep);
    let (_, late) = post("/share/accept", json!({"link": link}));
    assert_eq!((late["accepted"].as_i64(), late["failed"].as_array().map(Vec::len)), (Some(0), Some(3)), "{late}");
    assert_eq!(post("/share/discard", json!({"link": link})).1["discarded"], 4);

    // ── 노트의 표로 받는 링크는 전처럼 판 번호가 꼭 있어야 한다
    let plain = post("/share/form", json!({"item": note, "fields": [{"name": "이름", "format": "text"}]})).1;
    assert_eq!(submit(plain["token"].as_str().unwrap(), json!(["홍"])), json!({"ok": true}));
    let (st, e) = post("/share/accept", json!({"link": plain["id"]}));
    assert_eq!((st, err(&e)), (400, Some("invalid_change")), "{e}");
    assert_eq!(post("/share/accept", json!({"link": plain["id"], "version": v1})).1["accepted"], 1);
}

/// 「독서」 틀에서 쪽수 칸을 뺀다(틀을 쓰는 항목에 쪽수가 없게 먼저 비운다). 나머지 칸은 그대로 둔다.
fn put_type_again(db: &TestDb, host: &str, ep: i64) {
    db.scalar("update core.items set props = props - '쪽수' where type = '독서'").unwrap();
    db.scalar(&format!(
        "select core.put_type('{host}', {ep}, 'user', name, kind, null, '[]', \
         (select jsonb_agg(p order by n) from jsonb_array_elements(props) with ordinality x(p, n) where p ->> 'name' <> '쪽수'), version) \
         from core.types where name = '독서'"
    ))
    .unwrap();
}
