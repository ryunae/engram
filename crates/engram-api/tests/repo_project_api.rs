//! 저장소 → 프로젝트(작업판 8139). 프로젝트의 칸 「저장소」가 정본이고 주인만 바꾼다. 칸이 없으면 그 저장소의
//! 취소 안 된 가장 최근 일로 추론한다. 시작 안내(GET /brief)는 고른 프로젝트와 고른 길(`project.by`)을 알린다.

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

fn ids(out: &Value) -> Vec<i64> {
    out["memories"].as_object().unwrap().values().flat_map(|r| r.as_array().unwrap().clone()).map(|m| m["id"].as_i64().unwrap()).collect()
}

#[test]
fn the_repo_field_fixes_a_repos_project_and_only_the_owner_sets_it() {
    let db = TestDb::migrated("repo_project");
    let tmp = Tmp::new("repo_project");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let bot = token(&db, 1, "mybot", &["read", "write"]);
    let owner = token(&db, 3, "user", &["read", "owner"]);
    let remote = token(&db, 4, "gem", &["remote"]);
    let call = |auth: &str, method: &str, path: &str, body: Value| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let get = |auth: &str, path: &str| {
        let (st, out) = api.call("GET", path, None, &[("Authorization", auth)]);
        assert_eq!(st, 200, "{path} {out}");
        out
    };
    let version = |id: i64| db.scalar(&format!("select version from core.items where id = {id}")).unwrap().parse::<i64>().unwrap();
    let put = |auth: &str, id: i64, changes: Value| {
        call(auth, "PUT", "/item", json!({"id": id, "expected_version": version(id), "changes": changes}))
    };
    let project = |name: &str| {
        db.scalar(&format!("select id from core.items where kind = 'project' and title = '{name}'")).unwrap().parse::<i64>().unwrap()
    };
    let repos = |id: i64| db.scalar(&format!("select props ->> '저장소' from core.items where id = {id}")).unwrap();
    for (n, name) in ["여기", "다른 것"].iter().enumerate() {
        let (st, out) = call(&owner, "POST", "/project", json!({"name": name, "source_key": format!("p{n}"), "subkind": "project"}));
        assert!(st == 200 || st == 201, "{out}");
    }
    let (here, other) = (project("여기"), project("다른 것"));
    let mut n = 0;
    let mut task = |auth: &str, project: &str| {
        n += 1;
        let (st, out) = call(
            auth,
            "POST",
            "/capture",
            json!({"source_key": format!("t{n}"), "said_by": "bot", "text": "x",
                   "items": [{"kind": "task", "title": format!("일 {n}"), "project": project, "props": {"repo": "o/mem"}}]}),
        );
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let keep = |title: &str, project: &str| {
        let body = json!({"source_key": title, "kind": "결정", "title": title, "project": project, "only_project": true});
        let (st, out) = call(&owner, "POST", "/remember", body);
        assert_eq!(st, 201, "{out}");
        out["items"][0]["id"].as_i64().unwrap()
    };
    let (mine, theirs) = (keep("여기 전용", "여기"), keep("다른 것 전용", "다른 것"));
    // 고른 프로젝트와 실린 프로젝트 전용 기억
    let picked = |path: &str| {
        let out = get(&bot, path);
        (out["project"]["name"].as_str().map(str::to_owned), out["project"]["by"].as_str().map(str::to_owned), ids(&out))
    };
    let got = |name: &str, by: &str, id: i64| (Some(name.to_owned()), Some(by.to_owned()), vec![id]);

    // 칸이 없으면 추론이다: 그 저장소의 가장 최근 일. 일이 없는 저장소와 프로젝트 없이 읽은 답에는 project 칸이 없다
    assert_eq!(picked("/brief?repo=o/mem"), (None, None, vec![]));
    task(&bot, "여기");
    assert_eq!(picked("/brief?repo=o/mem"), got("여기", "task", mine));
    assert_eq!(picked("/brief"), (None, None, vec![]));
    assert_eq!(picked(&format!("/brief?project={other}&repo=o/mem")), got("다른 것", "asked", theirs));
    // 추론은 새 일 하나로 바뀐다(H6). 그 일을 취소하면 추론에서 빠진다
    let stray = task(&bot, "다른 것");
    assert_eq!(picked("/brief?repo=o/mem"), got("다른 것", "task", theirs));
    let (st, out) = put(&bot, stray, json!({"status": "cancelled"}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(picked("/brief?repo=o/mem"), got("여기", "task", mine));

    // 칸은 주인만 적는다. 봇은 적지도, 새 프로젝트에 달아 만들지도 못한다. 다른 것은 고친다
    let (st, out) = put(&bot, other, json!({"props": {"저장소": ["o/mem"]}}));
    assert_eq!((st, out["error"].as_str()), (403, Some("not_owner")), "{out}");
    let new = json!({"name": "가로채기", "source_key": "steal", "subkind": "project", "props": {"저장소": ["o/mem"]}});
    let (st, out) = call(&bot, "POST", "/project", new);
    assert_eq!((st, out["error"].as_str()), (403, Some("not_owner")), "{out}");
    let (st, out) = put(&bot, other, json!({"body": "봇이 고친 요약"}));
    assert_eq!(st, 200, "{out}");
    // 모양이 틀리면 거절한다. 글 하나로 줘도 목록이 되고 소문자로 맞춘다. 틀이 없는 프로젝트에도 둔다
    let (st, out) = put(&owner, here, json!({"props": {"저장소": "주소 아님"}}));
    assert_eq!((st, out["error"].as_str()), (400, Some("invalid_props")), "{out}");
    let (st, out) = put(&owner, here, json!({"props": {"저장소": "O/Mem, o/two o/mem"}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(repos(here), r#"["o/mem", "o/two"]"#);

    // 칸이 있으면 봇이 다른 프로젝트에 일을 만들어도 안 흔들린다(H6). 작업판 시작 요약과 일 만들기도 같은 길이다
    task(&bot, "다른 것");
    assert_eq!(picked("/brief?repo=o/mem"), got("여기", "field", mine));
    assert_eq!(picked("/brief?repo=O/Two"), got("여기", "field", mine));
    assert_eq!(db.scalar("select core.repo_project('o/mem')").unwrap(), here.to_string());
    // 봇이 칸을 지우거나(props 통째 갈기) 바꾸지 못한다. 주인은 비운다. 비우면 다시 추론이다
    for props in [json!({}), json!({"저장소": ["o/two"]})] {
        let (st, out) = put(&bot, here, json!({"props": props}));
        assert_eq!((st, out["error"].as_str()), (403, Some("not_owner")), "{out}");
    }
    assert_eq!(repos(here), r#"["o/mem", "o/two"]"#);
    // 바깥 문은 프로젝트를 읽지 않는다
    assert_eq!(get(&remote, "/brief?repo=o/mem").get("project"), None);
    let (st, out) = put(&owner, here, json!({"props": {"저장소": ""}}));
    assert_eq!(st, 200, "{out}");
    assert_eq!(repos(here), "");
    assert_eq!(picked("/brief?repo=o/mem"), got("다른 것", "task", theirs));
}
