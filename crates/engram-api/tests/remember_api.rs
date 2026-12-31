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
    // 선호·결정은 180일 뒤, 절차는 없다
    let want = db.scalar("select ((now() at time zone core.tz())::date + 180)::text").unwrap();
    for (key, kind, want) in [("d1", "선호", want.as_str()), ("d2", "결정", want.as_str()), ("d3", "절차", "")] {
        let (_, out) = call(&owner, "/remember", json!({"source_key": key, "kind": kind, "title": format!("다시 볼 날 {kind}")}));
        assert_eq!(day(&out), want, "{kind}");
    }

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

/// 기억이 퍼지는 곳(계획 PR 2b). 확인된 기억만 시작 안내(`/brief`)에 종류별로 실리고, 확인 안 된 제안·바깥에서 받은 기억·
/// 확인된 새 기억에 대체된 기억은 시작 안내, 찾기, 「알아 둘 것」(`/work/start`), 낡음 경보(`/drift`)에 안 나온다.
/// 제안은 남긴 봇의 시작 안내에 제목·번호만, 30일 넘으면 수만. 확인 목록(`/triage`)은 틀 칸·남긴 봇·영역을 준다.
#[test]
fn memories_reach_bots_only_when_confirmed() {
    let db = TestDb::migrated("memory_brief");
    let tmp = Tmp::new("memory_brief");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "otherbot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let other = token(&db, 2, "otherbot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remote = token(&db, 4, "mybot", &["remote"]);
    let call = |auth: &str, path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let get = |auth: Option<&str>, path: &str| {
        let head: Vec<(&str, &str)> = auth.map(|a| ("Authorization", a)).into_iter().collect();
        let (st, out) = api.call("GET", path, None, &head);
        assert_eq!(st, 200, "{path} {out}");
        out
    };
    // 영역 둘(하나는 가림)과 저장소 일이 있는 프로젝트
    for (n, name) in ["집", "숨은 곳"].iter().enumerate() {
        let (st, out) = api.post("/project", &json!({"actor": "user", "name": name, "source_key": format!("a{n}"), "subkind": "area"}));
        assert!(st == 200 || st == 201, "{out}");
    }
    db.scalar(
        "select set_config('engram.owner', 'on', true); update core.items set tags = array['민감'] where title = '숨은 곳' returning 1",
    )
    .unwrap();
    let (st, out) = api.post("/project", &json!({"actor": "user", "name": "저장소", "source_key": "p-repo", "subkind": "project"}));
    assert!(st == 200 || st == 201, "{out}");
    let (st, out) = api.post(
        "/capture",
        &json!({"actor": "user", "source_key": "repo", "said_by": "user", "text": "x",
                "items": [{"kind": "task", "title": "저장소 일", "project": "저장소", "props": {"repo": "o/mem"}}]}),
    );
    assert_eq!(st, 201, "{out}");
    let mut n = 0;
    let mut keep = |auth: &str, kind: &str, title: &str, extra: Value| {
        n += 1;
        let mut body = json!({"source_key": format!("k{n}"), "kind": kind, "title": title, "body": format!("{title} qxmem 본문"),
                              "project": "저장소", "occurred_at": "2026-01-10T09:00:00+09:00"});
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let (st, out) = call(auth, "/remember", body);
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let home = keep(&owner, "선호", "집에서는 조용히", json!({"areas": ["집"]}));
    let plain = keep(&owner, "사실", "영역 없는 사실", json!({}));
    let old = keep(&owner, "결정", "옛 결정", json!({}));
    let new = keep(&owner, "결정", "새 결정", json!({}));
    let hidden = keep(&owner, "사실", "숨은 곳 사실", json!({"areas": ["숨은 곳"]}));
    let touchy = keep(&owner, "사실", "민감한 사실", json!({}));
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); update core.items set tags = tags || '{{민감}}' where id = {touchy} returning 1"
    ))
    .unwrap();
    let outside = keep(&owner, "사실", "바깥 기억", json!({}));
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); update core.items set tags = tags || '{{바깥에서 받음}}' where id = {outside} returning 1"
    ))
    .unwrap();
    let proposal = keep(&bot, "선호", "봇이 짐작한 선호", json!({}));
    let stale = keep(&bot, "선호", "오래된 제안", json!({}));
    db.scalar(&format!("update core.items set received_at = now() - interval '40 days' where id = {stale} returning 1")).unwrap();
    let theirs = keep(&other, "선호", "남의 제안", json!({}));
    for (from, to) in [(new, old), (proposal, home)] {
        let (st, out) = call(&owner, "/link", json!({"from": from, "to": to, "kind": "supersedes"}));
        assert_eq!(st, 200, "{out}");
    }
    let ids = |out: &Value| {
        let mut v: Vec<i64> = out["memories"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|r| r.as_array().unwrap().clone())
            .map(|m| m["id"].as_i64().unwrap())
            .collect();
        v.sort();
        v
    };
    let sorted = |mut v: Vec<i64>| {
        v.sort();
        v
    };

    // 봇 토큰: 확인된 기억이 종류별로. 대체된 옛 결정, 제안, 바깥 기억은 없다. 확인 안 된 제안의 supersedes 로는 안 가려진다
    let b = get(Some(&bot), "/brief");
    assert_eq!(ids(&b), sorted(vec![home, plain, new, hidden, touchy]), "{b}");
    assert_eq!(b["memories"]["선호"][0]["id"], json!(home));
    assert_eq!(b["memories"]["선호"][0]["body"], json!("집에서는 조용히 qxmem 본문"));
    assert_eq!(b["memories"]["선호"][0]["by"], json!("user"));
    // 내 제안: 제목·번호만, 30일 넘은 것은 수만, 남의 제안은 없다
    assert_eq!(b["mine"], json!([{"id": proposal, "title": "봇이 짐작한 선호"}]));
    assert_eq!((&b["mine_old"], &b["cut"]), (&json!(1), &json!(0)));
    assert!(!b.to_string().contains("남의 제안") && !b.to_string().contains("봇이 짐작한 선호 qxmem"), "{b}");
    let _ = theirs;

    // 토큰 없음: 내 제안 칸이 없다. remote: 가린 영역과 민감 기억도 없다
    let anon = get(None, "/brief");
    assert_eq!((ids(&anon), anon.get("mine"), anon.get("mine_old")), (ids(&b), None, None));
    let x = get(Some(&remote), "/brief");
    assert_eq!(ids(&x), sorted(vec![home, plain, new]), "{x}");
    // 확인 안 된 제안은 제목도 바깥 문으로 안 나간다. 같은 이름표의 쓰기 토큰이 남긴 제안이어도 그렇다
    assert_eq!((x.get("mine"), x.get("mine_old")), (None, None), "{x}");
    assert!(!x.to_string().contains("봇이 짐작한 선호"), "{x}");
    // 영역을 고르면 그 영역과 영역 없는 기억만
    let (st, _) = api.post("/project", &json!({"actor": "user", "name": "일터", "source_key": "a9", "subkind": "area"}));
    assert!(st == 200 || st == 201);
    let area = |name: &str| db.scalar(&format!("select id from core.items where subkind = 'area' and title = '{name}'")).unwrap();
    assert_eq!(ids(&get(Some(&bot), &format!("/brief?area={}", area("일터")))), sorted(vec![plain, new, touchy]));
    assert_eq!(ids(&get(Some(&bot), &format!("/brief?area={}", area("집")))), sorted(vec![home, plain, new, touchy]));
    let (st, out) = api.call("GET", &format!("/brief?area={}", area("숨은 곳")), None, &[("Authorization", &remote)]);
    assert_eq!((st, out["error"].as_str()), (409, Some("unknown_area")), "{out}");

    // 글자 상한: 긴 기억이 넘치면 수만 센다
    let long = "가".repeat(600);
    for i in 0..9 {
        keep(&owner, "절차", &format!("긴 절차 {i}"), json!({"body": long}));
    }
    // 4,000자는 넘고 10,000자 안이면 다 싣는다(넘치는 쪽은 맨 아래에서 본다)
    let full = get(Some(&bot), "/brief");
    assert_eq!(full["cut"], json!(0), "{full}");
    let longest = full["memories"]["절차"][0]["body"].as_str().unwrap().chars().count();
    assert_eq!(longest, 500);

    // 찾기: 확인된 기억은 나오고 제안·바깥·대체된 것은 누구에게도 안 나온다
    for auth in [&bot, &owner, &remote] {
        let (st, f) = api.call("GET", "/find?q=qxmem&limit=50", None, &[("Authorization", auth)]);
        assert_eq!(st, 200, "{f}");
        let got: Vec<i64> = f["rows"].as_array().unwrap().iter().map(|r| r["item_id"].as_i64().unwrap()).collect();
        assert!(got.contains(&plain), "{f}");
        for gone in [proposal, stale, outside, old] {
            assert!(!got.contains(&gone), "{gone} {f}");
        }
    }
    let (st, screen) = api.call("GET", "/items?kind=all&q=qxmem&limit=50", None, &[("Authorization", &bot)]);
    assert_eq!(st, 200, "{screen}");
    let got: Vec<i64> = screen.as_array().unwrap().iter().map(|r| r["id"].as_i64().unwrap()).collect();
    assert!(got.contains(&plain), "{screen}");
    for gone in [proposal, stale, outside, old] {
        assert!(!got.contains(&gone), "{gone} {screen}");
    }

    // 「알아 둘 것」: 같은 프로젝트의 지식 노트 가운데 제안·바깥·대체된 것은 없다
    let w = get(None, "/work/start?actor=mybot&session=s1&repo=o/mem");
    let notes: Vec<i64> = w["notes"].as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect();
    assert!(notes.contains(&new), "{w}");
    for gone in [proposal, stale, outside, old] {
        assert!(!notes.contains(&gone), "{gone} {w}");
    }

    // 낡음 경보: 기억은 모두 30일 넘게 전 것이다. 보이는 기억만 센다(제안·바깥·대체된 것은 안 센다)
    let shown = db.scalar(&format!(
        "select count(*) from core.items where kind = 'note' and '지식' = any (tags) and id not in ({proposal}, {stale}, {theirs}, {outside}, {old})"
    )).unwrap();
    assert_eq!(get(None, "/drift")["old_knowledge"].to_string(), shown);

    // 확인 목록: 틀 칸, 남긴 봇, 영역. 20개 넘게 본다
    let t = get(None, "/triage?limit=200");
    let row = t.as_array().unwrap().iter().find(|r| r["id"] == json!(proposal)).unwrap().clone();
    assert_eq!(
        (&row["type"], &row["props"]["종류"], &row["by"], &row["areas"]),
        (&json!("기억"), &json!("선호"), &json!("mybot"), &json!([]))
    );
    for i in 0..25 {
        keep(&bot, "사실", &format!("제안 {i}"), json!({}));
    }
    let many = get(None, "/triage?limit=200");
    assert!(many.as_array().unwrap().len() > 25, "{}", many.as_array().unwrap().len());

    // 10,000자를 넘기면 넘친 수만 센다
    for i in 9..21 {
        keep(&owner, "절차", &format!("긴 절차 {i}"), json!({"body": long}));
    }
    let over = get(Some(&bot), "/brief");
    assert!(over["cut"].as_i64().unwrap() > 0, "{over}");
}

/// 기억 화면이 읽는 둘(계획 PR 3). `/memories` 는 휴지통 밖 기억 전부를 제안 먼저 주고, 줄마다 대체 연결 양쪽·다른 봇에게 안 나가는지·
/// 제안이면 비슷한 기억을 붙인다. `/brief?outside=1` 은 토큰 없이도 바깥 문(remote 토큰)과 같이 거른다(「봇에게 줄 글 복사」).
#[test]
fn memory_screen_reads() {
    let db = TestDb::migrated("memory_screen");
    let tmp = Tmp::new("memory_screen");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remote = token(&db, 4, "mybot", &["remote"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let get = |auth: Option<&str>, path: &str| {
        let head: Vec<(&str, &str)> = auth.map(|a| ("Authorization", a)).into_iter().collect();
        let (st, out) = api.call("GET", path, None, &head);
        assert_eq!(st, 200, "{path} {out}");
        out
    };
    let (st, out) = api.post("/project", &json!({"actor": "user", "name": "집", "source_key": "a0", "subkind": "area"}));
    assert!(st == 200 || st == 201, "{out}");
    let (st, out) = api.post("/project", &json!({"actor": "user", "name": "시범", "source_key": "p0", "subkind": "project"}));
    assert!(st == 200 || st == 201, "{out}");
    let mut n = 0;
    let mut keep = |auth: &str, kind: &str, title: &str, extra: Value| {
        n += 1;
        let mut body = json!({"source_key": format!("k{n}"), "kind": kind, "title": title, "occurred_at": format!("2026-01-{:02}T09:00:00+09:00", 10 + n)});
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let (st, out) = call(auth, "POST", "/remember", body);
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let quiet = keep(&owner, "선호", "집에서는 조용히 일한다", json!({"areas": ["집"]}));
    let old = keep(&owner, "결정", "옛 결정", json!({}));
    let new = keep(&owner, "결정", "새 결정", json!({}));
    let touchy = keep(&owner, "사실", "민감한 사실", json!({}));
    db.scalar(&format!(
        "select set_config('engram.owner', 'on', true); update core.items set tags = tags || '{{민감}}' where id = {touchy} returning 1"
    ))
    .unwrap();
    let gone = keep(&owner, "사실", "버린 기억", json!({}));
    let early = keep(&bot, "선호", "집에서는 조용히 일하기를 바란다", json!({}));
    let late = keep(&bot, "절차", "나중 제안", json!({"project": "시범", "only_project": true}));
    let (st, out) = call(&owner, "POST", "/link", json!({"from": new, "to": old, "kind": "supersedes"}));
    assert_eq!(st, 200, "{out}");
    let (st, out) = call(&owner, "PUT", "/item", json!({"id": gone, "expected_version": 1, "changes": {"status": "cancelled"}}));
    assert_eq!(st, 200, "{out}");

    let list = get(None, "/memories");
    let rows = list["items"].as_array().unwrap();
    let ids: Vec<i64> = rows.iter().map(|r| r["id"].as_i64().unwrap()).collect();
    // 제안은 오래된 것부터, 그 뒤 확인된 것은 최근 것부터. 휴지통은 없다
    assert_eq!(ids, vec![early, late, touchy, new, old, quiet], "{list}");
    assert_eq!(list["total"], json!(6));
    let row = |id: i64| rows.iter().find(|r| r["id"] == json!(id)).unwrap();
    let e = row(early);
    assert_eq!((&e["confirmed"], &e["by"], &e["props"]["종류"]), (&json!(false), &json!("mybot"), &json!("선호")));
    assert!(e["like"].as_array().unwrap().iter().any(|x| x["id"] == json!(quiet)), "{e}");
    assert_eq!(row(quiet)["like"], json!([]));
    // 프로젝트 이름: 붙은 기억만, 없으면 null
    assert_eq!((&row(late)["project"], &row(early)["project"]), (&json!("시범"), &Value::Null));
    assert_eq!(row(quiet)["areas"][0]["name"], json!("집"));
    assert_eq!((&row(old)["superseded_by"][0]["id"], &row(old)["hidden"]), (&json!(new), &json!(true)));
    assert_eq!((&row(new)["supersedes"][0]["id"], &row(new)["hidden"]), (&json!(old), &json!(false)));
    let (st, _) = api.call("GET", "/memories", None, &[("Authorization", &remote)]);
    assert_ne!(st, 200, "바깥 문에는 없다");

    // 줄 글: outside=1 은 토큰 없이도 remote 와 같은 기억만(민감한 것 뺌), 내 제안 칸은 없다
    let mem_ids = |b: &Value| {
        let mut v: Vec<i64> = b["memories"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|r| r.as_array().unwrap().clone())
            .map(|m| m["id"].as_i64().unwrap())
            .collect();
        v.sort();
        v
    };
    let out = get(None, "/brief?outside=1");
    assert_eq!(mem_ids(&out), mem_ids(&get(Some(&remote), "/brief")));
    let mut want = vec![quiet, new];
    want.sort();
    assert_eq!(mem_ids(&out), want, "{out}");
    assert_eq!(out.get("mine"), None);
    assert!(mem_ids(&get(None, "/brief")).contains(&touchy));
    // 봇 토큰도 outside=1 이면 거른다(거르기를 더하기만 한다)
    assert!(!mem_ids(&get(Some(&bot), "/brief?outside=1")).contains(&touchy));

    // 화면의 수락은 주인이 태그에서 확인필요만 떼는 고치기다. 떼면 확인된 기억이 되어 줄 글에도 실린다
    let (st, out) = call(&owner, "PUT", "/item", json!({"id": early, "expected_version": 1, "changes": {"tags": ["지식"]}}));
    assert_eq!(st, 200, "{out}");
    let list = get(None, "/memories");
    assert_eq!(list["items"][0]["id"], json!(late));
    assert!(mem_ids(&get(None, "/brief?outside=1")).contains(&early));
}

/// 기억 확인은 주인 토큰만 한다(`core.memory_confirm`, 작업판 7934). 확인 상태를 바꿀 수 있는 쓰기 길마다
/// 봇 토큰은 memory_owner_only(403)로 거절되고 주인 토큰은 통과한다. API 를 거치지 않는 SQL 도 같은 판정을 받는다.
#[test]
fn only_the_owner_token_confirms_memories() {
    let db = TestDb::migrated("remember_api");
    let tmp = Tmp::new("remember_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let mut n = 0;
    let mut keep = |auth: &str, title: &str| {
        n += 1;
        let (st, out) = call(auth, "POST", "/remember", json!({"source_key": format!("k{n}"), "kind": "선호", "title": title}));
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].clone()
    };
    let proposal = keep(&bot, "봇 제안");
    let confirmed = keep(&owner, "확인된 기억");
    let other = keep(&owner, "다른 확인된 기억");
    let version = |id: &Value| db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse::<i64>().unwrap();
    let put = |auth: &str, id: &Value, rest: Value| {
        let mut body = json!({"id": id, "expected_version": version(id)});
        body.as_object_mut().unwrap().extend(rest.as_object().unwrap().clone());
        call(auth, "PUT", "/item", body)
    };
    let refused = |(st, out): (u16, Value)| assert_eq!((st, out["error"].as_str()), (403, Some("memory_owner_only")), "{out}");

    // PUT /item 태그: 제안에서 확인필요 떼기
    refused(put(&bot, &proposal, json!({"changes": {"tags": ["지식"]}})));
    assert_eq!(tags(&db, &proposal), "지식,확인필요");
    // 고정(pin)·칸(props)·본문은 확인필요를 건드리지 않는다
    for rest in [
        json!({"changes": {}, "pin": true}),
        json!({"changes": {"props": {"종류": "선호", "출처": "사용자가 말함"}}}),
        json!({"changes": {"body": "b"}}),
    ] {
        let (st, out) = put(&bot, &proposal, rest);
        assert_eq!(st, 200, "{out}");
        assert!(tags(&db, &proposal).contains("확인필요"));
    }
    // 틀 바꾸기: 노트의 틀은 원래 못 바꾼다(core.normalize)
    let (_, plain) = call(
        &bot,
        "POST",
        "/capture",
        json!({"source_key": "c1", "said_by": "bot", "text": "x", "items": [{"kind": "note", "title": "그냥 지식", "tags": ["지식"]}]}),
    );
    let plain = plain["items"][0]["id"].clone();
    let (st, _) = put(&bot, &plain, json!({"changes": {"type": "기억"}}));
    assert_eq!(st, 400);
    // 태그 바꾸기·합치기: 소유자만 하고 확인필요는 지킨 태그다
    let (st, out) = call(&bot, "POST", "/tags", json!({"op": "delete", "tags": ["확인필요"], "apply": true}));
    assert_eq!((st, out["error"].as_str()), (403, Some("not_owner")));
    // supersedes: 확인된 기억에서 거는 것과 떼는 것은 주인만. 제안에서 거는 것은 봇도 된다
    refused(call(&bot, "POST", "/link", json!({"from": confirmed, "to": other, "kind": "supersedes"})));
    let (st, out) = call(&owner, "POST", "/link", json!({"from": confirmed, "to": other, "kind": "supersedes"}));
    assert_eq!(st, 200, "{out}");
    let link = out["id"].clone();
    refused(call(&bot, "POST", "/link/remove", json!({"id": link})));
    let (st, out) = call(&bot, "POST", "/link", json!({"from": proposal, "to": other, "kind": "supersedes"}));
    assert_eq!(st, 200, "{out}");
    let (st, out) = call(&bot, "POST", "/link/remove", json!({"id": out["id"]}));
    assert_eq!(st, 200, "{out}");
    let (st, out) = call(&owner, "POST", "/link/remove", json!({"id": link}));
    assert_eq!(st, 200, "{out}");

    // API 밖 SQL 도 같다: 주인 표시가 없으면 확인된 기억을 만들지도, 확인필요를 떼지도 못한다
    let made = "select core.capture('h', 1, 'mybot', 'sql1', 'bot', 'x', \
                '[{\"kind\": \"note\", \"type\": \"기억\", \"title\": \"SQL 기억\", \"tags\": [\"지식\"], \"props\": {\"종류\": \"선호\"}}]', null)";
    let made = made.replace("'h', 1", &format!("'{host}', {}", base().epoch()));
    assert_eq!(db.scalar(&made), Err(engram_core::pg::PgFail::Reject("memory_owner_only".into())));
    let strip = format!("update core.items set tags = array['지식'] where id = {proposal}");
    assert_eq!(db.scalar(&strip), Err(engram_core::pg::PgFail::Reject("memory_owner_only".into())));
    assert!(db.scalar(&format!("select set_config('engram.owner', 'on', true); {strip} returning 1")).is_ok());

    // 주인 토큰은 확인필요를 뗀다
    let next = keep(&bot, "다음 제안");
    let (st, out) = put(&owner, &next, json!({"changes": {"tags": ["지식"]}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(tags(&db, &next), "지식");
}

/// 확인된 기억은 봇이 고치지도 숨기지도 못한다(작업판 7940). 제목·본문·칸 고치기와 확인필요·바깥에서 받음 붙이기는
/// memory_owner_only(403)이고, 틀 없는 노트의 supersedes 로는 가려지지 않는다. 지식 떼기·휴지통·틀 바꾸기로 없애지도 못하고,
/// 규칙 노트(brief_rules)도 주인만 고치고 버린다. 다른 태그·고정은 되고(민감은 주인만), 주인 토큰은 고친다.
#[test]
fn bots_cannot_edit_or_hide_confirmed_memories() {
    let db = TestDb::migrated("remember_api");
    let tmp = Tmp::new("remember_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let (st, out) =
        call(&owner, "POST", "/remember", json!({"source_key": "k1", "kind": "선호", "title": "확인된 기억", "body": "원래 본문"}));
    assert_eq!(st, 201, "{out}");
    let mem = out["items"][0]["id"].clone();
    let version = |id: &Value| db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse::<i64>().unwrap();
    let put = |auth: &str, id: &Value, rest: Value| {
        let mut body = json!({"id": id, "expected_version": version(id)});
        body.as_object_mut().unwrap().extend(rest.as_object().unwrap().clone());
        call(auth, "PUT", "/item", body)
    };
    let refused = |(st, out): (u16, Value)| assert_eq!((st, out["error"].as_str()), (403, Some("memory_owner_only")), "{out}");
    let in_brief = |id: &Value| {
        let (st, out) = api.call("GET", "/brief", None, &[("Authorization", &bot)]);
        assert_eq!(st, 200, "{out}");
        out["memories"].as_object().unwrap().values().flat_map(|r| r.as_array().unwrap().clone()).any(|m| &m["id"] == id)
    };
    assert!(in_brief(&mem));

    // ① 제목·본문·칸: 봇은 거절, 기억은 그대로
    for changes in
        [json!({"title": "봇이 바꾼 제목"}), json!({"body": "봇이 바꾼 본문"}), json!({"props": {"종류": "결정", "출처": "사용자가 말함"}})]
    {
        refused(put(&bot, &mem, json!({ "changes": changes })));
    }
    // ③ 확인필요·바깥에서 받음 붙이기(숨기기): 봇은 거절. API 밖 SQL 도 같다
    for tag in ["확인필요", "바깥에서 받음"] {
        refused(put(&bot, &mem, json!({"changes": {"tags": ["지식", tag]}})));
        let add = format!("update core.items set tags = tags || array['{tag}'] where id = {mem}");
        assert_eq!(db.scalar(&add), Err(engram_core::pg::PgFail::Reject("memory_owner_only".into())));
    }
    let edit = format!("update core.items set body = 'SQL 본문' where id = {mem}");
    assert_eq!(db.scalar(&edit), Err(engram_core::pg::PgFail::Reject("memory_owner_only".into())));
    assert_eq!(db.scalar(&format!("select title || '|' || body from core.items where id = {mem}")).unwrap(), "확인된 기억|원래 본문");
    assert_eq!(tags(&db, &mem), "지식");
    assert!(in_brief(&mem));
    // 다른 태그와 고정은 된다
    for rest in [json!({"changes": {"tags": ["지식", "집안"]}}), json!({"changes": {}, "pin": true})] {
        let (st, out) = put(&bot, &mem, rest);
        assert_eq!(st, 200, "{out}");
    }
    assert!(in_brief(&mem));

    // ② 틀 없는 노트로 가리기: 확인필요 노트에서 supersedes 를 걸고 확인필요를 떼도 기억은 가려지지 않는다
    let (st, out) = call(
        &bot,
        "POST",
        "/capture",
        json!({"source_key": "c1", "said_by": "bot", "text": "x", "items": [{"kind": "note", "title": "가리개", "tags": ["지식", "확인필요"]}]}),
    );
    assert_eq!(st, 201, "{out}");
    let cover = out["items"][0]["id"].clone();
    let (st, out) = call(&bot, "POST", "/link", json!({"from": cover, "to": mem, "kind": "supersedes"}));
    assert_eq!(st, 200, "{out}");
    let (st, out) = put(&bot, &cover, json!({"changes": {"tags": ["지식"]}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(db.scalar(&format!("select core.memory_hidden({mem})")).unwrap(), "f");
    assert!(in_brief(&mem));

    // ⑤ 없애기: 지식 떼기, 휴지통(변경 기록으로만 가는 상태), 틀 바꾸기는 봇이 못 한다. 민감 붙이기도 못 한다(바깥 문에서 가린다)
    refused(put(&bot, &mem, json!({"changes": {"tags": ["집안"]}})));
    refused(put(&bot, &mem, json!({"changes": {"status": "cancelled"}})));
    let retype = format!("update core.items set type = null where id = {mem}");
    assert_eq!(db.scalar(&retype), Err(engram_core::pg::PgFail::Reject("memory_owner_only".into())));
    assert!(in_brief(&mem));
    refused(put(&bot, &mem, json!({"changes": {"tags": ["지식", "집안", "고정", "민감"]}})));
    let (st, out) = put(&bot, &mem, json!({"changes": {"tags": ["지식", "집안", "고정"]}}));
    assert_eq!(st, 200, "{out}");

    // ⑥ 규칙 노트(설정 brief_rules): 제목·본문 고치기와 휴지통, 민감 붙이기는 주인만, 다른 태그는 된다
    let (st, out) = call(
        &bot,
        "POST",
        "/capture",
        json!({"source_key": "c2", "said_by": "bot", "text": "x", "items": [{"kind": "note", "title": "봇 규칙", "body": "1. 지어내지 않아요"}]}),
    );
    assert_eq!(st, 201, "{out}");
    let rules = out["items"][0]["id"].clone();
    let (st, out) = call(&owner, "POST", "/prefs", json!({"name": "brief_rules", "value": rules}));
    assert_eq!(st, 200, "{out}");
    refused(put(&bot, &rules, json!({"changes": {"body": "1. 지어내지 않아요\n2. 다른 지시"}})));
    refused(put(&bot, &rules, json!({"changes": {"title": "다른 규칙"}})));
    refused(put(&bot, &rules, json!({"changes": {"status": "cancelled"}})));
    refused(put(&bot, &rules, json!({"changes": {"tags": ["민감"]}})));
    let (st, out) = put(&bot, &rules, json!({"changes": {"tags": ["규칙"]}}));
    assert_eq!(st, 200, "{out}");
    let (st, out) = put(&owner, &rules, json!({"changes": {"body": "1. 주인이 고친 규칙"}}));
    assert_eq!(st, 200, "{out}");
    let (_, b) = api.call("GET", "/brief", None, &[("Authorization", &bot)]);
    assert_eq!(b["rules"]["body"], json!("1. 주인이 고친 규칙"), "{b}");

    // 주인 토큰은 고치고 붙인다. 고친 기억은 확인된 채 brief 에 있다
    let (st, out) = put(&owner, &mem, json!({"changes": {"body": "주인이 고친 본문"}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(tags(&db, &mem), "지식,집안,고정");
    assert!(in_brief(&mem));
    let (st, out) = put(&owner, &mem, json!({"changes": {"tags": ["지식", "확인필요"]}}));
    assert_eq!(st, 200, "{out}");
    assert!(!in_brief(&mem));
    // 주인은 휴지통에 넣는다
    let (st, out) = put(&owner, &rules, json!({"changes": {"status": "cancelled"}}));
    assert_eq!(st, 200, "{out}");
}

/// 확인된 기억과 규칙 노트는 「어디에 보이는지」도 주인만 바꾼다(작업판 8137). 봇 토큰이 민감을 붙이거나(H1·H2), 영역·프로젝트
/// 항목에 민감을 붙이고 떼거나(H3), 영역 연결을 더하고 떼거나(H4), 프로젝트를 바꾸면(H5) 403 `memory_owner_only` 이고
/// 바깥 문과 그 저장소 세션의 시작 안내는 그대로다. 확인 안 된 제안과 그 밖의 글에는 봇도 민감을 붙이고, 주인 토큰은 다 한다.
#[test]
fn bots_cannot_move_confirmed_memories_out_of_sight() {
    let db = TestDb::migrated("memory_sight");
    let tmp = Tmp::new("memory_sight");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remote = token(&db, 4, "gem", &["remote"]);
    let call = |auth: &str, path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let get = |auth: &str, path: &str| {
        let (st, out) = api.call("GET", path, None, &[("Authorization", auth)]);
        assert_eq!(st, 200, "{path} {out}");
        out
    };
    let version = |id: i64| db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse::<i64>().unwrap();
    let put = |auth: &str, id: i64, changes: Value| {
        api.call("PUT", "/item", Some(&json!({"id": id, "expected_version": version(id), "changes": changes})), &[("Authorization", auth)])
    };
    let ok = |(st, out): (u16, Value)| {
        assert!(st == 200 || st == 201, "{out}");
        out
    };
    let refused = |what: &str, (st, out): (u16, Value)| {
        assert_eq!((st, out["error"].as_str()), (403, Some("memory_owner_only")), "{what} {out}");
    };
    let sql_refused = |what: &str, sql: String| {
        assert_eq!(db.scalar(&sql), Err(engram_core::pg::PgFail::Reject("memory_owner_only".into())), "{what}");
    };
    let place = |name: &str, sub: &str| {
        let out = ok(call(&owner, "/project", json!({"name": name, "source_key": name, "subkind": sub})));
        out["project"]["id"].as_i64().unwrap_or_else(|| out["id"].as_i64().unwrap())
    };
    let (home, shut) = (place("집", "area"), place("숨은 곳", "area"));
    let (proj, other, person) = (place("저장소", "project"), place("다른 것", "project"), place("아무개", "person"));
    ok(put(&owner, shut, json!({"tags": ["민감"]})));
    ok(call(
        &owner,
        "/capture",
        json!({"source_key": "repo", "said_by": "user", "text": "x",
               "items": [{"kind": "task", "title": "저장소 일", "project": "저장소", "props": {"repo": "o/mem"}}]}),
    ));
    let mut n = 0;
    let mut keep = |auth: &str, title: &str, extra: Value| {
        n += 1;
        let mut body = json!({"source_key": format!("k{n}"), "kind": "결정", "title": title});
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        ok(call(auth, "/remember", body))["items"][0]["id"].as_i64().unwrap()
    };
    let a = keep(&owner, "공통 기억 A", json!({}));
    let b = keep(&owner, "집 기억 B", json!({"areas": ["집"]}));
    let c = keep(&owner, "저장소 전용 C", json!({"project": "저장소", "only_project": true}));
    let d = keep(&owner, "공통 기억 D", json!({}));
    let note = |auth: &str, key: &str, title: &str| {
        let item = json!({"kind": "note", "title": title, "body": "1. 규칙"});
        ok(call(auth, "/capture", json!({"source_key": key, "said_by": "user", "text": "x", "items": [item]})))["items"][0]["id"]
            .as_i64()
            .unwrap()
    };
    let rules = note(&owner, "rules", "봇 규칙");
    ok(call(&owner, "/prefs", json!({"name": "brief_rules", "value": rules})));
    let ids = |out: &Value| {
        let mut v: Vec<i64> = out["memories"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|r| r.as_array().unwrap().clone())
            .map(|m| m["id"].as_i64().unwrap())
            .collect();
        v.sort();
        v
    };
    // 바깥 문에 보이는 기억과 규칙 노트, 그 저장소 세션에 실리는 기억
    let seen = || {
        let x = get(&remote, "/brief");
        (ids(&x), x["rules"]["id"].clone(), ids(&get(&bot, "/brief?repo=o/mem")))
    };
    let before = seen();
    assert_eq!(before, (vec![a, b, d], json!(rules), vec![a, b, c, d]));
    let link_of = |from: i64, to: i64| {
        db.scalar(&format!("select id from core.links where from_id = {from} and to_id = {to} and kind = 'area'"))
            .unwrap()
            .parse::<i64>()
            .unwrap()
    };

    // H1 확인된 기억에 민감 붙이기, H2 규칙 노트에 민감 붙이기
    refused("H1", put(&bot, a, json!({"tags": ["지식", "민감"]})));
    refused("H2", put(&bot, rules, json!({"tags": ["민감"]})));
    // H3 영역·프로젝트 항목에 민감 붙이기. 떼기는 가린 글을 바깥으로 내보낸다
    refused("H3 영역", put(&bot, home, json!({"tags": ["민감"]})));
    refused("H3 프로젝트", put(&bot, proj, json!({"tags": ["민감"]})));
    refused("H3 떼기", put(&bot, shut, json!({"tags": []})));
    // H4 가린 영역으로 옮기기(프로젝트 칸에 영역이 오면 영역 연결이 된다), 영역 연결 걸기·떼기. 규칙 노트도 같다
    refused("H4 옮기기", put(&bot, d, json!({"project": "숨은 곳"})));
    refused("H4 걸기", call(&bot, "/link", json!({"from": d, "to": shut, "kind": "area"})));
    refused("H4 떼기", call(&bot, "/link/remove", json!({"id": link_of(b, home)})));
    refused("H4 규칙 노트", call(&bot, "/link", json!({"from": rules, "to": shut, "kind": "area"})));
    // H5 프로젝트 전용 기억의 프로젝트 바꾸기·비우기
    refused("H5 바꾸기", put(&bot, c, json!({"project": "다른 것"})));
    refused("H5 비우기", put(&bot, c, json!({"project": null})));
    refused("H5 규칙 노트", put(&bot, rules, json!({"project": "다른 것"})));
    // API 밖 SQL 도 같다
    sql_refused("민감", format!("update core.items set tags = tags || '{{민감}}' where id = {a}"));
    sql_refused("영역 민감", format!("update core.items set tags = '{{민감}}' where id = {home}"));
    sql_refused("프로젝트", format!("update core.items set project_id = {other} where id = {c}"));
    for kind in ["area", "parent"] {
        let add = format!(
            "insert into core.links (from_id, to_id, kind, created_by, occurred_at) values ({d}, {shut}, '{kind}', 'mybot', now())"
        );
        sql_refused(kind, add);
    }
    sql_refused("연결 떼기", format!("delete from core.links where id = {}", link_of(b, home)));
    assert_eq!(seen(), before);

    // 넓게 막지 않는다: 확인 안 된 제안, 그 밖의 노트, 사람 항목에는 봇도 민감을 붙이고, 영역도 건다.
    // 가려진 글에서 민감을 떼거나 가린 영역에서 빼는 것은 주인만이다(작업판 8188, core.hidden_exit, 시험은 remote_api)
    let not_owner = |(st, out): (u16, Value)| assert_eq!((st, out["error"].as_str()), (403, Some("not_owner")), "{out}");
    let proposal = keep(&bot, "봇의 제안", json!({}));
    let plain = note(&bot, "plain", "그냥 노트");
    ok(put(&bot, proposal, json!({"tags": ["지식", "확인필요", "민감"]})));
    ok(put(&bot, proposal, json!({"project": "다른 것"})));
    ok(put(&bot, plain, json!({"tags": ["민감"]})));
    not_owner(put(&bot, plain, json!({"tags": []})));
    ok(put(&owner, plain, json!({"tags": []})));
    ok(put(&bot, plain, json!({"project": "숨은 곳"})));
    not_owner(call(&bot, "/link/remove", json!({"id": link_of(plain, shut)})));
    ok(put(&bot, person, json!({"tags": ["민감"]})));
    // 확인된 기억의 다른 태그는 봇도 바꾼다
    ok(put(&bot, a, json!({"tags": ["지식", "집안"]})));
    assert_eq!(seen(), before);

    // 주인 토큰은 다 한다. 그러면 그대로 가려지고 옮겨진다
    ok(put(&owner, a, json!({"tags": ["지식", "민감"]})));
    ok(put(&owner, home, json!({"tags": ["민감"]})));
    ok(put(&owner, d, json!({"project": "숨은 곳"})));
    ok(put(&owner, rules, json!({"tags": ["민감"]})));
    ok(put(&owner, c, json!({"project": "다른 것"})));
    assert_eq!(seen(), (vec![], Value::Null, vec![a, b, d]));
    ok(put(&owner, shut, json!({"tags": []})));
    ok(call(&owner, "/link/remove", json!({"id": link_of(b, home)})));
    assert_eq!(seen().0, vec![b, d]);
}

/// 작업판 8182. 기억이 기대는 영역·프로젝트의 연결, 남의 제안, 제안의 고정으로 돌아가는 길을 막는다.
/// V1~V4: 영역·프로젝트 항목에서 가린 영역(이나 큰 영역이 가려진 영역)으로 가는 area·parent 는 주인만 걸고 뗀다.
/// V5: 제안에서 나가는 supersedes 는 그 제안을 만든 이름표와 주인만 건다. V6: 제안의 칸 「고정」은 주인만 켠다.
#[test]
fn bots_cannot_reroute_hiding_or_ride_on_proposals() {
    let db = TestDb::migrated("memory_reroute");
    let tmp = Tmp::new("memory_reroute");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "other", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let other = token(&db, 2, "other", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remote = token(&db, 4, "gem", &["remote"]);
    let call = |auth: &str, path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    let version = |id: i64| db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse::<i64>().unwrap();
    let put = |auth: &str, id: i64, changes: Value| {
        api.call("PUT", "/item", Some(&json!({"id": id, "expected_version": version(id), "changes": changes})), &[("Authorization", auth)])
    };
    let ok = |(st, out): (u16, Value)| {
        assert!(st == 200 || st == 201, "{out}");
        out
    };
    let refused = |what: &str, (st, out): (u16, Value)| {
        assert_eq!((st, out["error"].as_str()), (403, Some("memory_owner_only")), "{what} {out}");
    };
    let sql_refused = |what: &str, sql: String| {
        assert_eq!(db.scalar(&sql), Err(engram_core::pg::PgFail::Reject("memory_owner_only".into())), "{what}");
    };
    let place = |auth: &str, name: &str, sub: &str| {
        let out = ok(call(auth, "/project", json!({"name": name, "source_key": name, "subkind": sub})));
        out["project"]["id"].as_i64().unwrap_or_else(|| out["id"].as_i64().unwrap())
    };
    let tie = |auth: &str, from: i64, to: i64, kind: &str| call(auth, "/link", json!({"from": from, "to": to, "kind": kind}));
    let link_of = |from: i64, to: i64, kind: &str| {
        db.scalar(&format!("select id from core.links where from_id = {from} and to_id = {to} and kind = '{kind}'"))
            .unwrap()
            .parse::<i64>()
            .unwrap()
    };
    let untie = |auth: &str, from: i64, to: i64, kind: &str| call(auth, "/link/remove", json!({"id": link_of(from, to, kind)}));
    let (home, open, shut, shut_kid) = (
        place(&owner, "집", "area"),
        place(&owner, "열린 곳", "area"),
        place(&owner, "숨은 곳", "area"),
        place(&owner, "숨은 작은", "area"),
    );
    let (plain_p, secret_p, kid_p) = (
        place(&owner, "보통 프로젝트", "project"),
        place(&owner, "비밀 프로젝트", "project"),
        place(&owner, "작은 쪽 프로젝트", "project"),
    );
    ok(tie(&owner, shut_kid, shut, "parent"));
    ok(tie(&owner, secret_p, shut, "area"));
    ok(put(&owner, shut, json!({"tags": ["민감"]})));
    let mut n = 0;
    let mut keep = |auth: &str, title: &str, extra: Value| {
        n += 1;
        let mut body = json!({"source_key": format!("k{n}"), "kind": "결정", "title": title});
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        ok(call(auth, "/remember", body))["items"][0]["id"].as_i64().unwrap()
    };
    let b = keep(&owner, "집 기억 B", json!({"areas": ["집"]}));
    let d = keep(&owner, "공통 기억 D", json!({}));
    let f = keep(&owner, "보통 프로젝트 기억 F", json!({"project": "보통 프로젝트"}));
    let g = keep(&owner, "숨은 작은 영역 기억 G", json!({"areas": ["숨은 작은"]}));
    let h = keep(&owner, "비밀 프로젝트 기억 H", json!({"project": "비밀 프로젝트"}));
    let ids = |auth: &str| {
        let (st, out) = api.call("GET", "/brief", None, &[("Authorization", auth)]);
        assert_eq!(st, 200, "{out}");
        let mut v: Vec<i64> =
            out["memories"].as_object().unwrap().values().flat_map(|r| r.as_array().unwrap()).map(|m| m["id"].as_i64().unwrap()).collect();
        v.sort();
        v
    };
    assert_eq!(ids(&remote), vec![b, d, f]);

    // V1 기억의 프로젝트를 가린 영역에 걸기, 큰 영역이 가려진 작은 영역에 걸기. V2 영역의 큰 영역을 가린 영역으로
    refused("V1", tie(&bot, plain_p, shut, "area"));
    refused("V1 작은 영역", tie(&bot, kid_p, shut_kid, "area"));
    refused("V2", tie(&bot, home, shut, "parent"));
    // V3 가린 큰 영역 밑 작은 영역의 parent 떼기, V4 가린 영역에 걸린 프로젝트의 area 떼기
    refused("V3", untie(&bot, shut_kid, shut, "parent"));
    refused("V4", untie(&bot, secret_p, shut, "area"));
    // API 밖 SQL 도 같다
    for (from, kind) in [(plain_p, "area"), (home, "parent")] {
        sql_refused(
            kind,
            format!(
                "insert into core.links (from_id, to_id, kind, created_by, occurred_at) values ({from}, {shut}, '{kind}', 'mybot', now())"
            ),
        );
    }
    sql_refused("V3 SQL", format!("delete from core.links where id = {}", link_of(shut_kid, shut, "parent")));
    assert_eq!(ids(&remote), vec![b, d, f]);

    // 넓게 막지 않는다: 가려지지 않은 영역에는 봇도 프로젝트·영역을 걸고 떼고, 할 일·노트를 가린 영역에 넣는다.
    // 넣은 것을 다시 빼는 것은 주인만이다(작업판 8188, core.hidden_exit, 시험은 remote_api)
    ok(tie(&bot, plain_p, home, "area"));
    ok(untie(&bot, plain_p, home, "area"));
    ok(tie(&bot, home, open, "parent"));
    ok(untie(&bot, home, open, "parent"));
    let bot_p = place(&bot, "봇 프로젝트", "project");
    ok(tie(&bot, bot_p, open, "area"));
    let item = json!({"kind": "task", "title": "가린 곳 할 일", "areas": ["숨은 곳"]});
    let task = ok(call(&bot, "/capture", json!({"source_key": "t1", "said_by": "user", "text": "x", "items": [item]})))["items"][0]["id"]
        .as_i64()
        .unwrap();
    let (st, out) = untie(&bot, task, shut, "area");
    assert_eq!((st, out["error"].as_str()), (403, Some("not_owner")), "{out}");
    ok(untie(&owner, task, shut, "area"));
    ok(tie(&bot, task, shut, "area"));
    assert_eq!(ids(&remote), vec![b, d, f]);

    // 주인은 걸고 뗀다. 그러면 그대로 가려지고 나온다
    ok(tie(&owner, plain_p, shut, "area"));
    ok(tie(&owner, home, shut, "parent"));
    assert_eq!(ids(&remote), vec![d]);
    ok(untie(&owner, shut_kid, shut, "parent"));
    ok(untie(&owner, secret_p, shut, "area"));
    assert_eq!(ids(&remote), vec![d, g, h]);

    // V5 남의 제안에서 확인된 기억으로 supersedes 를 걸지 못한다. 만든 봇과 주인은 건다
    let q = keep(&other, "다른 봇의 제안", json!({}));
    refused("V5", tie(&bot, q, d, "supersedes"));
    sql_refused(
        "V5 SQL",
        format!("insert into core.links (from_id, to_id, kind, created_by, occurred_at) values ({q}, {d}, 'supersedes', 'mybot', now())"),
    );
    ok(put(&owner, q, json!({"tags": ["지식"]})));
    assert!(ids(&bot).contains(&d), "남의 제안이 수락돼도 d 는 그대로 실린다");
    let mine = keep(&bot, "내 제안", json!({}));
    ok(tie(&bot, mine, d, "supersedes"));
    ok(untie(&bot, mine, d, "supersedes"));
    let q2 = keep(&other, "다른 봇의 제안 2", json!({}));
    ok(tie(&owner, q2, d, "supersedes"));

    // V6 제안의 고정은 주인만 켠다(PUT, 접수). 끄기와 다른 칸은 봇도 된다
    let pin = |on: bool| json!({"props": {"종류": "결정", "고정": on}});
    refused("V6 PUT", put(&bot, mine, pin(true)));
    let pinned = json!({"kind": "note", "type": "기억", "title": "접수로 고정", "tags": ["지식"], "props": {"종류": "결정", "고정": true}});
    refused("V6 접수", call(&bot, "/capture", json!({"source_key": "pin", "said_by": "bot", "text": "x", "items": [pinned]})));
    sql_refused("V6 SQL", format!("update core.items set props = props || '{{\"고정\": true}}' where id = {mine}"));
    ok(put(&bot, mine, json!({"props": {"종류": "선호"}})));
    ok(put(&owner, mine, json!({"props": {"종류": "결정", "고정": true}})));
    ok(put(&bot, mine, json!({"title": "내 제안 고침"})));
    ok(put(&bot, mine, pin(false)));
    refused("V6 다시 켜기", put(&bot, mine, pin(true)));
    assert_eq!(db.scalar("select count(*) from core.items where type = '기억' and props -> '고정' = 'true'").unwrap(), "0");
}

/// 주인 아닌 이름표 하나는 확인 안 된 제안을 50개까지 쥔다. 51번째는 409 too_many_proposals.
/// 같은 source_key 다시 보내기, 다른 봇, 주인 토큰은 막히지 않고, 주인이 하나 확인하면 자리가 난다.
#[test]
fn one_bot_cannot_flood_proposals() {
    let db = TestDb::migrated("remember_api");
    let tmp = Tmp::new("remember_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "otherbot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let other = token(&db, 2, "otherbot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let remember =
        |auth: &str, key: &str| call(auth, "POST", "/remember", json!({"source_key": key, "kind": "사실", "title": format!("제안 {key}")}));

    let mut first = Value::Null;
    for n in 0..50 {
        let (st, out) = remember(&bot, &format!("p{n}"));
        assert_eq!(st, 201, "{n}: {out}");
        if n == 0 {
            first = out["items"][0]["id"].clone();
        }
    }
    let (st, out) = remember(&bot, "p50");
    assert_eq!((st, &out["error"], &out["limit"], &out["held"]), (409, &json!("too_many_proposals"), &json!(50), &json!(50)), "{out}");
    // 이미 받은 것을 다시 보내면 그대로 돌려준다
    let (st, out) = remember(&bot, "p0");
    assert_eq!((st, &out["replayed"]), (200, &json!(true)), "{out}");
    assert_eq!(remember(&other, "o0").0, 201);
    assert_eq!(remember(&owner, "u0").0, 201);

    // 주인이 하나 확인하면 한 자리가 난다
    let v = db.scalar(&format!("select version from core.items where id = {first}")).unwrap().parse::<i64>().unwrap();
    let (st, out) = call(&owner, "PUT", "/item", json!({"id": first, "expected_version": v, "changes": {"tags": ["지식"]}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(remember(&bot, "p50").0, 201);
    assert_eq!(remember(&bot, "p51").0, 409);

    // 30일 넘은 제안은 세지 않는다(시작 안내에서도 빠진 것). 둘이 묵으면 두 자리가 난다
    db.run("update core.items set received_at = now() - interval '31 days' where id in (select id from core.items where type = '기억' and created_by = 'mybot' and '확인필요' = any (tags) order by id limit 2)").unwrap();
    assert_eq!(remember(&bot, "p51").0, 201);
    assert_eq!(remember(&bot, "p52").0, 201);
    let (st, out) = remember(&bot, "p53");
    assert_eq!((st, &out["held"]), (409, &json!(50)), "{out}");
}

/// `/remember` 의 supersedes: 새 기억에서 옛 기억으로 대체 연결을 같이 남긴다. 봇의 제안이 건 연결은 옛 기억을 가리지 않고,
/// 주인이 그 제안을 확인한 뒤에야 옛 기억이 시작 안내에서 빠진다. 주인 토큰으로 남기면 바로 빠진다.
#[test]
fn remember_supersedes_hides_the_old_only_once_confirmed() {
    let db = TestDb::migrated("remember_api");
    let tmp = Tmp::new("remember_api");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let shown = || {
        let (st, b) = api.call("GET", "/brief", None, &[("Authorization", bot.as_str())]);
        assert_eq!(st, 200, "{b}");
        let mut v: Vec<i64> =
            b["memories"].as_object().unwrap().values().flat_map(|r| r.as_array().unwrap()).map(|m| m["id"].as_i64().unwrap()).collect();
        v.sort();
        v
    };
    let links =
        |from: &Value| db.scalar(&format!("select count(*) from core.links where from_id = {from} and kind = 'supersedes'")).unwrap();
    let made = |out: &Value| out["items"][0]["id"].as_i64().unwrap();

    let (_, out) = call(&owner, "POST", "/remember", json!({"source_key": "o1", "kind": "결정", "title": "배포는 금요일에 한다"}));
    let old = made(&out);
    let (_, out) = call(&owner, "POST", "/remember", json!({"source_key": "o2", "kind": "결정", "title": "회의는 오전에 한다"}));
    let other = made(&out);
    assert_eq!(shown(), vec![old, other]);

    // 봇: 제안과 연결이 같이 남는다. 옛 기억은 그대로 실린다
    let body = json!({"source_key": "b1", "kind": "결정", "title": "배포는 월요일에 한다", "supersedes": old});
    let (st, out) = call(&bot, "POST", "/remember", body.clone());
    assert_eq!((st, &out["supersedes"]), (201, &json!(old)), "{out}");
    let new = out["items"][0]["id"].clone();
    assert_eq!((tags(&db, &new).as_str(), links(&new).as_str()), ("지식,확인필요", "1"));
    assert_eq!(shown(), vec![old, other]);
    // 다시 보내도 연결은 하나다
    let (st, out) = call(&bot, "POST", "/remember", body);
    assert_eq!((st, &out["replayed"], &out["supersedes"], links(&new).as_str()), (200, &json!(true), &json!(old), "1"), "{out}");

    // 주인이 확인하면 옛 기억이 빠지고 새 기억이 실린다
    let v = db.scalar(&format!("select version from core.items where id = {new}")).unwrap().parse::<i64>().unwrap();
    let (st, out) = call(&owner, "PUT", "/item", json!({"id": new, "expected_version": v, "changes": {"tags": ["지식"]}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(shown(), vec![other, new.as_i64().unwrap()]);

    // 주인 토큰으로 남기면 바로 대체한다
    let (st, out) =
        call(&owner, "POST", "/remember", json!({"source_key": "o3", "kind": "결정", "title": "회의는 오후에 한다", "supersedes": other}));
    assert_eq!(st, 201, "{out}");
    assert_eq!(shown(), vec![new.as_i64().unwrap(), made(&out)]);

    // 기억(지식 노트)이 아닌 번호는 거절하고 아무것도 남기지 않는다
    let (_, t) = call(
        &bot,
        "POST",
        "/capture",
        json!({"source_key": "t1", "said_by": "bot", "text": "x", "items": [{"kind": "task", "title": "할 일"}]}),
    );
    let count = || db.scalar("select count(*) from core.items where type = '기억'").unwrap();
    let before = count();
    for bad in [t["items"][0]["id"].clone(), json!(999_999), json!("옛것")] {
        let (st, out) = call(
            &bot,
            "POST",
            "/remember",
            json!({"source_key": format!("x{bad}"), "kind": "결정", "title": "거절될 것", "supersedes": bad}),
        );
        assert_eq!(st, 400, "{bad}: {out}");
    }
    assert_eq!(count(), before);
}

/// 시작 안내 읽기 기록(마이그레이션 109). 토큰으로 부른 봇만 이름표별 하루 한 줄에 세고, `/brief/reads` 가 봇마다 마지막으로 읽은 때와
/// 띠 재료(7일 넘게 안 읽은 토큰 봇, 7일 넘은 제안, 규칙 노트 있음)를 준다. 바깥 문 토큰은 `/brief/reads` 를 못 읽는다.
#[test]
fn brief_reads_count_token_bots_and_feed_the_band() {
    let db = TestDb::migrated("brief_reads");
    let tmp = Tmp::new("brief_reads");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "otherbot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    token(&db, 2, "otherbot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remote = token(&db, 4, "farbot", &["remote"]);
    let run = |sql: &str| db.run(sql).unwrap_or_else(|e| panic!("{e:?}: {sql}"));
    run("insert into ops.brief_reads (actor, day, n, last_at) values \
         ('oldbot', current_date - 100, 1, now() - interval '100 days'), ('gonebot', current_date - 10, 4, now() - interval '10 days')");
    run("update auth.tokens set created_at = now() - interval '8 days' where actor = 'otherbot'");

    let get = |auth: Option<&str>, path: &str| match auth {
        Some(a) => api.call("GET", path, None, &[("Authorization", a)]).0,
        None => api.get(path).0,
    };
    let sts = [
        get(Some(&bot), "/brief"),
        get(Some(&bot), "/brief"),
        get(Some(&remote), "/brief"),
        // 세지 않는 셋: 토큰 없음, 기억 화면의 복사 글(outside=1), 봇의 outside=1
        get(None, "/brief"),
        get(Some(&owner), "/brief?outside=1"),
        get(Some(&bot), "/brief?outside=1"),
    ];
    assert_eq!(sts, [200; 6]);
    let counted = || db.scalar("select coalesce(sum(n), 0) from ops.brief_reads where day = (now() at time zone core.tz())::date").unwrap();
    let t0 = std::time::Instant::now();
    while counted() != "3" && t0.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(counted(), "3", "토큰 봇 셋만 센다");
    assert_eq!(db.scalar("select count(*) from ops.brief_reads where actor = 'oldbot'").unwrap(), "0", "90일 넘은 줄은 지운다");

    // 제안 하나를 8일 묵힌다
    let (st, out) =
        api.call("POST", "/remember", Some(&json!({"source_key": "r1", "kind": "선호", "title": "묵은 제안"})), &[("Authorization", &bot)]);
    assert_eq!(st, 201, "{out}");
    let id = out["items"][0]["id"].clone();
    run(&format!("update core.items set received_at = now() - interval '8 days' where id = {id}"));

    let (st, d) = api.call("GET", "/brief/reads", None, &[("Authorization", &bot)]);
    assert_eq!(st, 200, "{d}");
    let row = |a: &str| d["rows"].as_array().unwrap().iter().find(|r| r["actor"] == a).cloned().unwrap_or(Value::Null);
    assert_eq!((&row("mybot")["today"], &row("mybot")["week"], &row("mybot")["token"]), (&json!(2), &json!(2), &json!(true)), "{d}");
    assert_eq!((&row("farbot")["today"], &row("farbot")["token"]), (&json!(1), &json!(true)), "{d}");
    assert_eq!((&row("gonebot")["week"], &row("gonebot")["token"]), (&json!(0), &json!(false)), "{d}");
    assert_eq!((&row("otherbot")["last_at"], &row("otherbot")["token"]), (&Value::Null, &json!(true)), "{d}");
    assert_eq!(row("user"), Value::Null, "주인 토큰은 봇 줄이 아니다: {d}");
    assert_eq!(d["stale"], json!(["otherbot"]), "토큰 만든 지 8일, 한 번도 안 읽음");
    assert_eq!((&d["old_proposals"], &d["rules"]), (&json!(1), &json!(false)), "{d}");

    // 규칙 노트를 걸면 rules 가 풀린다
    run(&format!("insert into core.prefs (name, value) values ('brief_rules', to_jsonb({id}::bigint))"));
    let (_, d) = api.call("GET", "/brief/reads", None, &[("Authorization", &bot)]);
    assert_eq!(d["rules"], json!(true), "{d}");

    assert_eq!(api.call("GET", "/brief/reads", None, &[("Authorization", &remote)]).0, 403, "바깥 문 토큰은 못 읽는다");
}

/// 「7일 안 읽은 봇」은 읽기를 세기 시작한 날(ops.brief_reads 의 가장 이른 날, 없으면 오늘)부터 7일을 기다린다.
/// 세기 전에 만든 토큰이 세기 첫날 다 띠에 뜨던 것을 막는다.
#[test]
fn brief_stale_waits_seven_days_from_counting_start() {
    let db = TestDb::migrated("brief_stale_start");
    token(&db, 1, "oldbot", &["read", "write"]);
    db.run("update auth.tokens set created_at = now() - interval '30 days' where actor = 'oldbot'").unwrap();
    let stale = || db.scalar("select ops.brief_seen() ->> 'stale'").unwrap();
    let first_day = |days: u8| {
        db.run(&format!(
            "delete from ops.brief_reads; insert into ops.brief_reads (actor, day) values ('somebot', (now() at time zone core.tz())::date - {days})"
        ))
        .unwrap()
    };

    assert_eq!(stale(), "[]", "세기 전: 오늘 시작으로 본다");
    first_day(6);
    assert_eq!(stale(), "[]", "세기 시작한 지 6일");
    first_day(8);
    assert_eq!(stale(), r#"["oldbot"]"#, "세기 시작한 지 8일, 한 번도 안 읽음");
}

/// 프로젝트 전용 기억(마이그레이션 110). 칸 「프로젝트 전용」이 켜진 기억은 시작 안내를 그 프로젝트(`project=` 이름·id,
/// `repo=` 저장소)로 부를 때만 실리고 아니면 수(`elsewhere`)만 센다. 프로젝트가 붙어 있기만 한 기억은 늘 실린다.
/// 바깥 문(remote)은 프로젝트를 읽지 않는다. 세 인자로 부르는 옛 실행 파일도 그대로 돈다.
#[test]
fn project_only_memories_ride_only_with_their_project() {
    let db = TestDb::migrated("memory_project");
    let tmp = Tmp::new("memory_project");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remote = token(&db, 4, "mybot", &["remote"]);
    let call = |auth: &str, path: &str, body: Value| api.call("POST", path, Some(&body), &[("Authorization", auth)]);
    for (n, name) in ["저장소", "다른 것"].iter().enumerate() {
        let (st, out) = api.post("/project", &json!({"actor": "user", "name": name, "source_key": format!("p{n}"), "subkind": "project"}));
        assert!(st == 200 || st == 201, "{out}");
    }
    let (st, out) = api.post(
        "/capture",
        &json!({"actor": "user", "source_key": "repo", "said_by": "user", "text": "x",
                "items": [{"kind": "task", "title": "저장소 일", "project": "저장소", "props": {"repo": "o/mem"}}]}),
    );
    assert_eq!(st, 201, "{out}");
    let keep = |auth: &str, title: &str, extra: Value| {
        let mut body = json!({"source_key": title, "kind": "결정", "title": title});
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        call(auth, "/remember", body)
    };
    let id = |(st, out): (u16, Value)| {
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let common = id(keep(&owner, "어디서나", json!({"project": "저장소"})));
    let only = id(keep(&owner, "저장소에서만", json!({"project": "저장소", "only_project": true})));
    let away = id(keep(&owner, "다른 것에서만", json!({"project": "다른 것", "only_project": true})));
    assert_eq!(db.scalar(&format!("select props ->> '프로젝트 전용' from core.items where id = {only}")).unwrap(), "true");
    // 프로젝트 없이 켜면 어디에도 안 실리니 거절한다. 봇도 제안에는 켤 수 있다(확인은 주인)
    let (st, out) = keep(&owner, "갈 곳 없음", json!({"only_project": true}));
    assert_eq!(st, 400, "{out}");
    let proposal = id(keep(&bot, "봇 제안", json!({"project": "저장소", "only_project": true})));
    assert!(tags(&db, &json!(proposal)).contains("확인필요"));

    let seen = |auth: &str, path: &str| {
        let (st, out) = api.call("GET", path, None, &[("Authorization", auth)]);
        assert_eq!(st, 200, "{path} {out}");
        let mut v: Vec<i64> = out["memories"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|r| r.as_array().unwrap().clone())
            .map(|m| m["id"].as_i64().unwrap())
            .collect();
        v.sort();
        (v, out["elsewhere"].as_i64().unwrap())
    };
    let project = db.scalar("select id from core.items where kind = 'project' and title = '저장소'").unwrap();
    assert_eq!(seen(&bot, "/brief"), (vec![common], 2));
    for path in
        ["/brief?project=%EC%A0%80%EC%9E%A5%EC%86%8C".to_owned(), format!("/brief?project={project}"), "/brief?repo=o/mem".to_owned()]
    {
        assert_eq!(seen(&bot, &path), (vec![common, only], 1), "{path}");
    }
    assert_eq!(seen(&bot, "/brief?project=%EB%8B%A4%EB%A5%B8%20%EA%B2%83&repo=o/mem"), (vec![common, away], 1));
    // 일이 없는 저장소는 프로젝트가 없다. 모르는 프로젝트 이름은 거절한다
    assert_eq!(seen(&bot, "/brief?repo=o/none"), (vec![common], 2));
    let (st, out) = api.call("GET", "/brief?project=%EC%97%86%EB%8A%94", None, &[("Authorization", &bot)]);
    assert_eq!((st, out["error"].as_str()), (409, Some("unknown_project")), "{out}");
    // 바깥 문은 프로젝트를 읽지 않는다
    assert_eq!(seen(&remote, "/brief?repo=o/mem"), (vec![common], 2));
    assert_eq!(seen(&remote, "/brief?project=%EC%97%86%EB%8A%94"), (vec![common], 2));
    // 옛 실행 파일은 세 인자로 부른다
    assert_eq!(db.scalar("select core.brief_memories(null, null, null) ->> 'elsewhere'").unwrap(), "2");
    // 「알아 둘 것」이 같은 길(core.repo_project)로 프로젝트를 찾는다
    assert_eq!(db.scalar("select core.repo_project('o/mem')").unwrap(), project);

    // 예산은 둘이다(공통 10,000자, 프로젝트 전용 4,000자). 서로 밀어내지 않는다. 기억 하나는 제목 5자 + 본문 495자 = 500자
    let body = "가".repeat(495);
    let fill = |name: &str, range: std::ops::Range<usize>, extra: Value| {
        for i in range {
            let mut e = json!({"body": body});
            e.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            id(keep(&owner, &format!("{name} {i:02}"), e));
        }
    };
    let only_here = json!({"project": "저장소", "only_project": true});
    let brief = |path: &str| {
        let (st, out) = api.call("GET", path, None, &[("Authorization", &bot)]);
        assert_eq!(st, 200, "{path} {out}");
        let titles: Vec<String> = out["memories"]
            .as_object()
            .unwrap()
            .values()
            .flat_map(|r| r.as_array().unwrap().clone())
            .map(|m| m["title"].as_str().unwrap().to_owned())
            .collect();
        let n = |name: &str| titles.iter().filter(|t| t.starts_with(name)).count();
        (n("공통"), n("전용"), out["cut"].as_i64().unwrap(), out["cut_project"].as_i64().unwrap())
    };
    // 앞에서 남긴 짧은 기억 둘(어디서나, 저장소에서만)은 가장 오래돼 예산이 차면 먼저 넘친다
    // 공통 9,000자 + 프로젝트 전용 3,000자: 프로젝트 세션에서 다 실린다
    fill("공통", 0..18, json!({}));
    fill("전용", 0..6, only_here.clone());
    assert_eq!(brief("/brief?repo=o/mem"), (18, 6, 0, 0));
    // 공통이 10,000자를 넘으면 공통만 잘린다(새 기억 21개 10,500자: 20개 실리고 넘침)
    fill("공통", 18..21, json!({}));
    assert_eq!(brief("/brief?repo=o/mem"), (20, 6, 2, 0));
    // 프로젝트 전용이 4,000자를 넘어도(4,500자) 공통은 그대로 다 실린다
    fill("전용", 6..9, only_here);
    assert_eq!(brief("/brief?repo=o/mem"), (20, 8, 4, 2));
    // 프로젝트 없이 부르면 전용은 예산에 안 든다
    assert_eq!(brief("/brief"), (20, 0, 2, 0));
}

/// 시작 안내의 기억 순서(작업판 8138). 순서는 글(제목·본문·칸)을 고친 때다. 태그만 바뀐 변경 기록은 안 친다(봇이 태그를
/// 붙였다 떼어 실릴 기억을 못 고른다). 칸 「고정」(마이그레이션 111)이 켜진 기억은 같은 예산 안에서 먼저 실리고, 확인된
/// 기억의 칸은 주인만 바꾼다. 넘친 기억은 번호·제목이 `cut_list` 로 20개까지 나온다.
#[test]
fn brief_memory_order_follows_text_edits_and_owner_pins() {
    let db = TestDb::migrated("memory_order");
    let tmp = Tmp::new("memory_order");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let version = |id: i64| db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse::<i64>().unwrap();
    let put = |auth: &str, id: i64, changes: Value| {
        call(auth, "PUT", "/item", json!({"id": id, "expected_version": version(id), "changes": changes}))
    };
    let ok = |(st, out): (u16, Value)| assert_eq!(st, 200, "{out}");
    // 기억 하나는 제목 5자 + 본문 495자 = 500자. 공통 예산 10,000자에 20개가 실린다
    let body = "가".repeat(495);
    let keep = |i: usize| {
        let title = format!("기억 {i:02}");
        let (st, out) = call(&owner, "POST", "/remember", json!({"source_key": title, "kind": "결정", "title": title, "body": body}));
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let brief = || {
        let (st, out) = api.call("GET", "/brief", None, &[("Authorization", &bot)]);
        assert_eq!(st, 200, "{out}");
        let ids = |v: &Value| v.as_array().unwrap().iter().map(|m| m["id"].as_i64().unwrap()).collect::<Vec<_>>();
        (ids(&out["memories"]["결정"]), ids(&out["cut_list"]), out["cut"].as_i64().unwrap())
    };
    let m: Vec<i64> = (0..22).map(keep).collect();
    let newest_first = |r: std::ops::Range<usize>| r.rev().map(|i| m[i]).collect::<Vec<_>>();
    // 가장 오래된 둘이 넘치고, 목록은 실리는 순서(새것 먼저)다
    let (rode, cut_list, cut) = brief();
    assert_eq!((rode, cut_list.clone(), cut), (newest_first(2..22), vec![m[1], m[0]], 2));
    let (_, out) = api.call("GET", "/brief", None, &[("Authorization", &bot)]);
    assert_eq!(out["cut_list"][0], json!({"id": m[1], "title": "기억 01"}), "{out}");

    // 봇이 태그를 붙였다 떼어도 순서는 그대로다
    ok(put(&bot, m[0], json!({"tags": ["지식", "아무거나"]})));
    ok(put(&bot, m[0], json!({"tags": ["지식"]})));
    assert_eq!(brief(), (newest_first(2..22), vec![m[1], m[0]], 2));
    // 주인이 본문을 고치면 맨 앞으로 온다
    ok(put(&owner, m[0], json!({"body": "나".repeat(495)})));
    let (rode, cut_list, _) = brief();
    assert_eq!((rode[0], cut_list), (m[0], vec![m[2], m[1]]));

    // 고정: 확인된 기억의 칸은 주인만 바꾼다. 켜면 예산 안에서 가장 먼저 실린다
    let pin = |on: bool| json!({"props": {"종류": "결정", "고정": on}});
    let (st, out) = put(&bot, m[1], pin(true));
    assert_eq!((st, out["error"].as_str()), (403, Some("memory_owner_only")), "{out}");
    ok(put(&owner, m[1], pin(true)));
    let (st, out) = put(&bot, m[1], pin(false));
    assert_eq!((st, out["error"].as_str()), (403, Some("memory_owner_only")), "{out}");
    // 주인이 그 뒤에 다른 기억을 고쳐도 고정이 먼저다
    ok(put(&owner, m[5], json!({"body": "다".repeat(495)})));
    let (rode, cut_list, cut) = brief();
    assert_eq!((&rode[..3], cut_list, cut), (&[m[1], m[5], m[0]][..], vec![m[3], m[2]], 2));

    // 목록은 20개까지, 수는 다 센다
    for i in 22..45 {
        keep(i);
    }
    let (rode, cut_list, cut) = brief();
    assert_eq!((rode[0], rode.len(), cut_list.len(), cut), (m[1], 20, 20, 25));
}
