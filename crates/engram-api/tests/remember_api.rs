//! 기억 모양(마이그레이션 108, 계획 3-다). 틀 「기억」, supersedes 연결, POST /remember, 비슷한 기억 찾기.
//! 확인 여부는 토큰이 정한다: owner 토큰만 확인됨이고, 봇이 출처를 「사용자가 말함」으로 적거나 칸을 속여도 제안이다.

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

fn tags(db: &TestDb, id: &Value) -> String {
    db.scalar(&format!("select array_to_string(tags, ',') from core.items where id = {id}")).unwrap()
}

#[test]
fn memories_are_proposals_unless_the_owner_token_says_so() {
    let db = TestDb::migrated("remember_api");
    let tmp = Tmp::new("remember_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "otherbot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let other = token(&db, 2, "otherbot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remote = token(&db, 4, "mybot", &["remote"]);
    let call = |auth: &str, path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", auth)]);

    // 주인 토큰으로 남긴 것만 확인됨
    let (st, mine) =
        call(&owner, "/remember", json!({"source_key": "m1", "kind": "선호", "title": "다크모드를 좋아한다", "body": "화면은 어두운 색"}));
    assert_eq!(st, 201, "{mine}");
    let old = mine["items"][0]["id"].clone();
    assert_eq!(tags(&db, &old), "지식");
    assert_eq!(db.scalar(&format!("select type || ' ' || (props ->> '종류') from core.items where id = {old}")).unwrap(), "기억 선호");
    assert_eq!(mine["similar"], json!([]));

    // 봇 토큰은 출처를 「사용자가 말함」이라 적고 owner_token 칸을 속여도 제안이다
    let forged =
        json!({"source_key": "b1", "kind": "선호", "title": "사용자는 다크 모드 선호", "source": "사용자가 말함", "owner_token": true});
    let (st, out) = call(&bot, "/remember", forged.clone());
    assert_eq!(st, 201, "{out}");
    let new = out["items"][0]["id"].clone();
    assert_eq!(tags(&db, &new), "지식,확인필요");
    assert_eq!(db.scalar("select said_by from core.documents where source_key = 'b1'").unwrap(), "bot");
    // 비슷한 기억: 주인의 확인된 기억이 나오고 자기 자신은 안 나온다
    assert_eq!(out["similar"], json!([{"id": old, "title": "다크모드를 좋아한다", "kind": "선호", "confirmed": true}]), "{out}");

    // 같은 source_key 는 다시 만들지 않는다
    let (st, again) = call(&bot, "/remember", forged);
    assert_eq!((st, &again["replayed"], &again["items"][0]["id"]), (200, &json!(true), &new));
    assert_eq!(db.scalar("select count(*) from core.items where type = '기억'").unwrap(), "2");

    // 남의 확인 안 된 제안은 비슷한 기억에 안 나온다
    let (_, theirs) = call(&other, "/remember", json!({"source_key": "o1", "kind": "선호", "title": "다크 모드 선호"}));
    assert_eq!(theirs["similar"], json!([{"id": old, "title": "다크모드를 좋아한다", "kind": "선호", "confirmed": true}]), "{theirs}");

    // 접수(capture)로 틀 「기억」을 바로 넣어도 같다. 토큰이 없어도 제안이다
    let raw = json!({"source_key": "c1", "said_by": "user", "text": "x", "owner_token": true,
                     "items": [{"kind": "note", "type": "기억", "title": "커피는 라떼", "tags": ["지식"], "props": {"종류": "선호"}}]});
    let (st, out) = call(&bot, "/capture", raw.clone());
    assert_eq!(st, 201, "{out}");
    assert_eq!(tags(&db, &out["items"][0]["id"]), "지식,확인필요");
    let (st, out) = api.post(
        "/capture",
        &json!({"actor": "user", "source_key": "c2", "said_by": "user", "text": "x", "owner_token": true,
        "items": [{"kind": "note", "type": "기억", "title": "차는 녹차", "props": {"종류": "선호"}}]}),
    );
    assert_eq!(st, 201, "{out}");
    assert_eq!(tags(&db, &out["items"][0]["id"]), "확인필요");
    let (st, out) = api.post("/remember", &json!({"actor": "user", "source_key": "n1", "kind": "결정", "title": "토큰 없이"}));
    assert_eq!((st, tags(&db, &out["items"][0]["id"])), (201, "지식,확인필요".to_owned()));
    // 틀 없는 노트는 그대로다
    let (_, out) = call(
        &bot,
        "/capture",
        json!({"source_key": "c3", "said_by": "bot", "text": "x", "items": [{"kind": "note", "title": "그냥 노트"}]}),
    );
    assert_eq!(tags(&db, &out["items"][0]["id"]), "");

    // 사실은 다시 볼 날이 90일 뒤, 준 날은 그대로
    let (_, fact) = call(&owner, "/remember", json!({"source_key": "f1", "kind": "사실", "title": "집 공유기는 5층"}));
    let want = db.scalar("select ((now() at time zone core.tz())::date + 90)::text").unwrap();
    let day = |v: &Value| db.scalar(&format!("select props ->> '다시 볼 날' from core.items where id = {}", v["items"][0]["id"])).unwrap();
    assert_eq!(day(&fact), want);
    let (_, fact) = call(&owner, "/remember", json!({"source_key": "f2", "kind": "사실", "title": "차 번호", "review_on": "2027-01-02"}));
    assert_eq!(day(&fact), "2027-01-02");

    // 거절: 모르는 종류, 비밀값, 바깥 문 토큰
    let (st, _) = call(&bot, "/remember", json!({"source_key": "x1", "kind": "느낌", "title": "t"}));
    assert_eq!(st, 400);
    let (st, out) = call(&bot, "/remember", json!({"source_key": "x2", "kind": "사실", "title": "비번", "body": "password=hunter2"}));
    assert_eq!((st, out["error"].as_str()), (422, Some("secret")));
    let (st, out) = call(&remote, "/remember", json!({"source_key": "x3", "kind": "사실", "title": "t"}));
    assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")));

    // 새 기억이 옛 기억을 대체한다(note → note). 일이나 일정에는 못 건다
    let (st, out) = call(&bot, "/link", json!({"from": new, "to": old, "kind": "supersedes"}));
    assert_eq!(st, 200, "{out}");
    let task = db.scalar("select id from core.items where kind <> 'note' limit 1").ok().filter(|x| !x.is_empty());
    let (_, t) =
        call(&bot, "/capture", json!({"source_key": "t1", "said_by": "bot", "text": "x", "items": [{"kind": "task", "title": "할 일"}]}));
    let task = task.map_or_else(|| t["items"][0]["id"].clone(), |x| json!(x.parse::<i64>().unwrap()));
    let (st, _) = call(&bot, "/link", json!({"from": new, "to": task, "kind": "supersedes"}));
    assert_ne!(st, 200);
}
