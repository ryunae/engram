//! S1·S2(거절 코드의 HTTP 상태)는 실행 파일 안 함수라 `src/fail.rs` 의 단위 시험에 있다.

mod common;

use std::collections::BTreeSet;
use std::fs::File;

use common::{Core, ids, nfd_hangul, q, start_api, strs, truthy, with};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

/// 거절 코드의 HTTP 상태. 이 시험이 거절을 일으키는 코드만 적는다.
fn status(code: &str) -> u16 {
    match code {
        "invalid_props" | "invalid_status" | "invalid_type" | "invalid_link" | "not_a_project" | "project_via_capture" => 400,
        "unknown_project" | "unknown_area" | "alias_taken" | "parent_exists" | "link_cycle" | "type_in_use" | "version_conflict" => 409,
        other => panic!("표에 없는 코드 {other}"),
    }
}

#[test]
fn foundation_api() {
    let mut c = Checks::new("foundation_api");
    let db = TestDb::migrated("fnd_api");
    let core = Core::new(&db);
    let count = || core.counts();
    let work = Tmp::new("fnd-api");
    let conf = common::conf(&work, "engram.toml", &[("engram_actors", strs(&["mybot", "user"]))]);
    let log = File::create(work.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let new = |key: &str, name: &str, kw: Value| with(&json!({"actor": "user", "source_key": key, "name": name, "subkind": "project"}), kw);
    let id_of = |v: &Value| v["project"]["id"].as_i64().unwrap_or(-1);
    let keys = |v: &Value| v.as_object().map_or_else(BTreeSet::new, |o| o.keys().cloned().collect::<BTreeSet<_>>());

    let (st, made) = api.post(
        "/project",
        &new("p-engram", "Engram", json!({"summary": "세컨드브레인", "due": "2026-12-31", "aliases": ["엔그램"], "status": "진행중"})),
    );
    let head = made.get("project").cloned().unwrap_or(json!({}));
    c.check_d(
        "P1 프로젝트 만들기 201, 머리에 이름·세부 종류·상태·단계·마감·요약·별칭",
        st == 201
            && !truthy(&made["replayed"])
            && head["name"] == "Engram"
            && head["subkind"] == "project"
            && head["status"] == "진행중"
            && head["stage"] == "진행중"
            && head["due"] == "2026-12-31"
            && head["summary"] == "세컨드브레인"
            && head["aliases"] == json!(["엔그램"]),
        format!("{st} {made}"),
    );
    let engram = head["id"].as_i64().unwrap_or(-1);
    let n0 = count();
    let (st, again) = api.post(
        "/project",
        &new("p-engram", "Engram", json!({"summary": "세컨드브레인", "due": "2026-12-31", "aliases": ["엔그램"], "status": "진행중"})),
    );
    c.check_d(
        "P2 같은 출처키 다시 보내기 200 replayed, 같은 id, 행 수 그대로",
        st == 200 && truthy(&again["replayed"]) && id_of(&again) == engram && count() == n0,
        st,
    );
    let home = id_of(&api.post("/project", &new("p-home", "가계", json!({"subkind": "area"}))).1);
    let child = api.post("/project", &new("p-screen", "Engram 화면", json!({"parent": engram}))).1["project"].clone();
    c.check_d(
        "P3 부모를 주면 부모 연결과 함께 만든다",
        child["parent"] == json!({"id": engram, "name": "Engram", "subkind": "project"}),
        &child["parent"],
    );
    let child = child["id"].as_i64().unwrap_or(-1);
    api.post("/project", &new("p-old", "옛 일", json!({"status": "완료"})));
    let client = id_of(&api.post("/project", &new("p-client", "별빛필라테스", json!({"subkind": "client"}))).1);

    let names = |path: &str| -> Vec<String> {
        api.get(path).1.as_array().map_or_else(Vec::new, |a| a.iter().map(|p| p["name"].as_str().unwrap_or("").to_owned()).collect())
    };
    let (st, ps) = api.get("/projects");
    let want_keys = ["id", "name", "subkind", "type", "status", "stage", "due", "todo", "blocked", "done", "cancelled"];
    c.check_d(
        "L1 목록 기본은 계획중·진행중 프로젝트만, id·세부 종류·상태·단계·마감·할 일 수",
        st == 200 && names("/projects") == ["Engram", "Engram 화면"] && want_keys.iter().all(|k| ps[0].get(*k).is_some()),
        &ps,
    );
    let lists = (names("/projects?all=1"), names("/projects?subkind=client"), names("/projects?subkind=area"));
    c.check_d(
        "L2 all=1 은 모든 단계, subkind 는 그 세부 종류만",
        lists == (vec!["Engram".into(), "Engram 화면".into(), "옛 일".into()], vec!["별빛필라테스".into()], vec!["가계".into()]),
        format!("{lists:?}"),
    );
    let bad: Vec<u16> = ["/projects?subkind=nope", "/projects?all=yes", "/project?id=x", "/project", "/links?id=", "/resolve"]
        .iter()
        .map(|p| api.get(p).0)
        .collect();
    c.check_d("L3 잘못된 물음은 400", bad == [400; 6], format!("{bad:?}"));

    let (st, pg) = api.get(&format!("/project?id={engram}"));
    let (s2, pn) = api.get(&format!("/project?name={}", q(" 엔그램 ")));
    c.check_d(
        "V1 프로젝트 보기는 id 와 이름·별칭 모두, 머리는 project 아래, 상태별 할 일·메모·작업일지·연결",
        st == 200
            && s2 == 200
            && pg == pn
            && pg["project"]["children"][0]["id"] == child
            && ["todo", "blocked", "done", "cancelled", "notes", "journal", "links"].iter().all(|k| pg.get(*k).is_some()),
        format!("{st} {s2}"),
    );
    let (st, r) = api.get(&format!("/resolve?name={}", q("엔그램")));
    c.check_d("V2 이름 찾기는 그 프로젝트의 머리", st == 200 && r["id"] == engram && r["name"] == "Engram", format!("{st} {r}"));
    let (st, r) = api.get(&format!("/resolve?name={}", q("엔그")));
    let (s2, r2) = api.get(&format!("/project?name={}", q("엔그")));
    c.check_d(
        "V3 없는 이름은 409 unknown_project 와 후보",
        st == 409
            && s2 == 409
            && r["error"] == "unknown_project"
            && r2["error"] == "unknown_project"
            && ids(&r["candidates"]) == [engram]
            && r2["candidates"] == r["candidates"],
        format!("{st} {r} {s2}"),
    );
    c.check("V4 없는 id 는 404", api.get("/project?id=999999").0 == 404);

    let (st, b) = api.post("/alias", &json!({"actor": "user", "id": engram, "alias": "brain"}));
    let (_, pg) = api.get(&format!("/project?id={engram}"));
    let aliases = |pg: &Value| -> Vec<String> {
        pg["project"]["aliases"].as_array().map_or_else(Vec::new, |a| a.iter().map(|x| x.as_str().unwrap_or("").to_owned()).collect())
    };
    let mut sorted = aliases(&pg);
    sorted.sort();
    c.check_d(
        "A1 별칭 붙이기 200, 머리에 보임",
        st == 200 && b == json!({"id": engram, "alias": "brain"}) && sorted == ["brain", "엔그램"],
        format!("{st} {b} {sorted:?}"),
    );
    let n0 = count();
    let (st, b) = api.post("/alias", &json!({"actor": "user", "id": home, "alias": " ENGRAM"}));
    c.check_d(
        "A2 대소문자·앞뒤 공백만 다른 별칭은 409 alias_taken",
        st == 409 && b["error"] == "alias_taken" && count() == n0,
        format!("{st} {b}"),
    );
    let (st, b) = api.post("/project", &new("p-taken", "요리", json!({"subkind": "drawer", "aliases": [" 가계", "ENGRAM"]})));
    c.check_d(
        "A2b 이름이 겹쳐 못 만든 프로젝트 행은 409 alias_taken 과 그 이름을 쓰는 행을 후보로 받는다",
        st == 409
            && b["error"] == "alias_taken"
            && b["name"] == "요리"
            && b["candidates"]
                == json!([{"id": engram, "name": "Engram", "kind": "project", "subkind": "project"},
                          {"id": home, "name": "가계", "kind": "project", "subkind": "area"}])
            && count() == n0,
        format!("{st} {b}"),
    );
    // 서랍은 종류를 적어 물을 때만 나온다. 기본 목록(프로젝트)과 다른 종류의 목록에는 섞이지 않는다
    let (st, b) = api.post("/project", &new("p-drawer", "레시피 서랍", json!({"subkind": "drawer"})));
    let drawer = b["project"]["id"].as_i64().unwrap_or(0);
    let listed = |path: &str| {
        let (st, got) = api.get(path);
        (st, got.to_string().contains("레시피 서랍"))
    };
    let (_, both) = api.get("/projects?subkinds=project,drawer");
    c.check_d(
        "A2c 서랍 목록은 subkind=drawer 로 읽고, 다른 목록에는 없다",
        (st == 200 || st == 201)
            && api
                .get("/projects?subkind=drawer")
                .1
                .as_array()
                .is_some_and(|l| l.len() == 1 && l[0]["id"] == drawer && l[0]["subkind"] == "drawer")
            && both["drawer"][0]["id"] == drawer
            && !both["project"].to_string().contains("레시피 서랍")
            && [
                "/projects",
                "/projects?all=1",
                "/projects?subkind=area&all=1",
                "/projects?subkinds=project,client,repo,area,person,place&all=1",
            ]
            .iter()
            .all(|p| listed(p) == (200, false)),
        format!("{st} {b} {both}"),
    );
    let (st, b) = api.get(&format!("/board?id={drawer}"));
    c.check_d("A2d 서랍의 판은 없다", st == 404 && b["error"] == "not_found", format!("{st} {b}"));
    let (st, b) = api.post("/alias/remove", &json!({"actor": "user", "id": engram, "alias": "BRAIN"}));
    let (_, pg) = api.get(&format!("/project?id={engram}"));
    c.check_d("A3 별칭 떼기 200", st == 200 && aliases(&pg) == ["엔그램"], format!("{st} {b}"));
    let (st, b) = api.post("/alias/remove", &json!({"actor": "user", "id": engram, "alias": "brain"}));
    c.check_d("A4 없는 별칭 떼기 404", st == 404 && b["error"] == "not_found", format!("{st} {b}"));

    let (st, b) = api.post("/link", &json!({"actor": "user", "from": engram, "to": home, "kind": "parent"}));
    let link = b.get("id").cloned().unwrap_or(Value::Null);
    let (_, again) = api.post("/link", &json!({"actor": "user", "from": engram, "to": home, "kind": "parent"}));
    let (s2, lo) = api.get(&format!("/links?id={engram}"));
    let (_, li) = api.get(&format!("/links?id={home}"));
    c.check_d(
        "K1 연결 200 과 id, 같은 연결은 같은 id, 나가는·들어오는 쪽에 보임",
        st == 200
            && link.is_i64()
            && again["id"] == link
            && s2 == 200
            && ids(&lo["out"]) == [link.as_i64().unwrap_or(-2)]
            && lo["out"][0]["item"]["id"] == home
            && ids(&li["in"]) == [link.as_i64().unwrap_or(-2)]
            && li["in"][0]["label"] == "하위",
        format!("{st} {b} {lo}"),
    );
    let mut rejects: Vec<(&str, (u16, Value))> = vec![
        ("parent_exists", api.post("/link", &json!({"actor": "user", "from": engram, "to": client, "kind": "parent"}))),
        ("link_cycle", api.post("/link", &json!({"actor": "user", "from": home, "to": child, "kind": "parent"}))),
        ("invalid_link", api.post("/link", &json!({"actor": "user", "from": engram, "to": home, "kind": "nope"}))),
    ];
    let (st, b) = api.post("/link/remove", &json!({"actor": "user", "id": link}));
    let (s2, _) = api.post("/link/remove", &json!({"actor": "user", "id": link}));
    let (_, lo) = api.get(&format!("/links?id={engram}"));
    c.check_d(
        "K2 연결 끊기 200, 다시 끊어도 200, 목록에서 빠짐",
        st == 200 && s2 == 200 && b == json!({"id": link}) && lo["out"] == json!([]),
        format!("{st} {s2} {lo}"),
    );
    c.check("K3 없는 연결 끊기 404", api.post("/link/remove", &json!({"actor": "user", "id": 999999})).0 == 404);

    let types = api.get("/types");
    let type_names = |types: &Value| types.as_array().map_or_else(Vec::new, |a| a.iter().map(|t| t["name"].clone()).collect::<Vec<_>>());
    c.check_d(
        "T1 틀 목록 200, 처음엔 마이그레이션이 넣은 틀만 있음(108 기억, 088 사람, 장소, 128 일기)",
        types.0 == 200 && type_names(&types.1) == [json!("기억"), json!("사람"), json!("일기"), json!("장소")],
        format!("{types:?}"),
    );
    let repo_type = json!({"actor": "user", "name": "dev-project", "kind": "project", "subkinds": ["repo"],
        "statuses": [{"value": "운영중", "stage": "진행중"}, {"value": "중단", "stage": "보류"}],
        "props": [{"name": "stack", "format": "text", "aliases": ["기술"]}]});
    let first = api.put("/type", &repo_type);
    let second = api.put("/type", &repo_type);
    let (_, types) = api.get("/types");
    let v1 = (200, json!({"name": "dev-project", "version": 1}));
    c.check_d(
        "T2 틀 넣기 200 과 버전, 같은 틀은 같은 버전, 목록에 보임",
        first == v1
            && second == v1
            // 이름 정렬은 DB 로캘을 따른다(맥은 한글이 앞에 올 수 있다). 순서 없이 본다
            && {
                let mut got = type_names(&types);
                got.sort_by_key(|v| v.to_string());
                got == [json!("dev-project"), json!("기억"), json!("사람"), json!("일기"), json!("장소")]
            }
            && types.as_array().and_then(|a| a.iter().find(|t| t["name"] == "dev-project")).map(|t| &t["statuses"]) == Some(&repo_type["statuses"]),
        format!("{first:?} {types}"),
    );
    let (st, repo) = api.post(
        "/project",
        &new("p-repo", "engram-repo", json!({"subkind": "repo", "type": "dev-project", "status": "운영중", "props": {"기술": "python"}})),
    );
    c.check_d(
        "T3 틀이 있는 프로젝트: 틀의 상태와 속성 별칭이 정식 이름으로",
        st == 201 && repo["project"]["stage"] == "진행중" && repo["project"]["props"] == json!({"stack": "python"}),
        format!("{st} {repo}"),
    );
    rejects.extend([
        (
            "invalid_props",
            api.post("/project", &new("r1", "틀 밖 속성", json!({"subkind": "repo", "type": "dev-project", "props": {"x": 1}}))),
        ),
        ("invalid_status", api.post("/project", &new("r2", "없는 상태", json!({"status": "운영중"})))),
        ("invalid_type", api.put("/type", &with(&repo_type, json!({"name": "bad", "kind": "nope"})))),
        (
            "type_in_use",
            api.put("/type", &with(&repo_type, json!({"statuses": [{"value": "중단", "stage": "보류"}], "expected_version": 1}))),
        ),
        ("version_conflict", api.put("/type", &with(&repo_type, json!({"props": [], "expected_version": 9})))),
    ]);

    let cap = json!({"actor": "mybot", "source_key": "c1", "said_by": "user", "text": "말", "items": [{"kind": "task", "title": "할 일", "project": "엔그램"}]});
    let (st, made) = api.post("/capture", &cap);
    let task = if st == 201 { made["items"][0].clone() } else { json!({}) };
    c.check_d(
        "C1 남기기의 project 는 이름·별칭으로 찾아 project_id",
        st == 201 && task["project_id"] == engram && task["project"] == "Engram",
        format!("{st} {made}"),
    );
    let task_id = task["id"].as_i64().unwrap_or(-1);
    let (st, u) = api.put("/item", &json!({"actor": "mybot", "id": task_id, "expected_version": 1, "changes": {"project": "Engram 화면"}}));
    c.check_d(
        "C2 남기기 응답의 항목과 PUT /item 의 항목은 키가 같다",
        st == 200 && keys(&task) == keys(&u["item"]) && u["item"]["project_id"] == child,
        format!("{st} {:?}", keys(&task).symmetric_difference(&keys(&u["item"])).collect::<Vec<_>>()),
    );
    let (st, u) = api.put("/item", &json!({"actor": "mybot", "id": task_id, "expected_version": 2, "changes": {"project": "가계"}}));
    c.check_d(
        "C2-1 프로젝트 칸에 영역이 오면 프로젝트는 그대로이고 영역이 붙는다",
        st == 200 && u["item"]["project_id"] == child && ids(&u["item"]["areas"]) == [home] && truthy(&u["noop"]),
        format!("{st} {u}"),
    );
    let n0 = count();
    let (st, b) =
        api.post("/capture", &with(&cap, json!({"source_key": "c2", "items": [{"kind": "task", "title": "x", "project": "엔그"}]})));
    c.check_d(
        "test_capture_unknown_project_returns_candidates: 409, 후보, 아무것도 쓰지 않음",
        st == 409 && b["error"] == "unknown_project" && b["project"] == "엔그" && ids(&b["candidates"]) == [engram] && count() == n0,
        format!("{st} {b}"),
    );
    let (st, b) = api.put("/item", &json!({"actor": "mybot", "id": task_id, "expected_version": 2, "changes": {"project": "없는 곳"}}));
    c.check_d(
        "C3 바꾸기도 없는 프로젝트면 409 와 후보",
        st == 409 && b["error"] == "unknown_project" && b["candidates"] == json!([]) && count() == n0,
        format!("{st} {b}"),
    );
    let (st, b) = api.post(
        "/capture",
        &with(&cap, json!({"source_key": "a1", "items": [{"kind": "task", "title": "x", "project": "Engram", "areas": ["가"]}]})),
    );
    c.check_d(
        "A1 모르는 영역은 409 unknown_area, 그 이름과 영역 후보, 아무것도 쓰지 않음",
        st == 409
            && b["error"] == "unknown_area"
            && b["area"] == "가"
            && ids(&b["candidates"]) == [home]
            && b.get("project").is_none()
            && count() == n0,
        format!("{st} {b}"),
    );
    let today = core.scalar("select (now() at time zone core.tz())::date");
    let (st, b) = api.post(
        "/capture",
        &with(&cap, json!({"source_key": "a2", "items": [{"kind": "task", "title": "가계 일", "day": today, "areas": ["가계"]}]})),
    );
    let tagged = if st == 201 { b["items"][0].clone() } else { json!({}) };
    c.check_d("A2 영역을 실어 남긴다", st == 201 && tagged["project_id"].is_null() && ids(&tagged["areas"]) == [home], format!("{st} {b}"));
    let row_of = |b: &Value| b["tasks"].as_array().and_then(|a| a.iter().find(|t| t["id"] == tagged["id"])).cloned().unwrap_or(json!({}));
    let (st, b) = api.get("/today");
    let row = row_of(&b);
    c.check_d("A3 오늘 목록의 프로젝트 없는 일에 영역 이름이 온다", st == 200 && row["project"].is_null() && row["area"] == "가계", &row);
    let (st, b) = api.get(&format!("/period?from={today}&to={today}"));
    let row = row_of(&b);
    c.check_d("A4 기간 목록에도 영역 이름이 온다", st == 200 && row["area"] == "가계", &row);
    let (st, b) = api.post("/link", &json!({"actor": "mybot", "from": task_id, "to": engram, "kind": "area"}));
    c.check_d("A5 프로젝트로 영역 연결을 이으면 400", st == 400 && b["error"] == "invalid_link", format!("{st} {b}"));
    rejects.extend([
        (
            "project_via_capture",
            api.post("/capture", &with(&cap, json!({"source_key": "c3", "items": [{"kind": "project", "title": "x"}]}))),
        ),
        (
            "not_a_project",
            api.post(
                "/capture",
                &with(&cap, json!({"source_key": "c4", "items": [{"kind": "task", "title": "x", "project_id": task_id}]})),
            ),
        ),
    ]);
    c.check_d(
        "C4 거절 코드마다 그 HTTP 상태와 이유",
        rejects.iter().all(|(k, r)| r.0 == status(k) && r.1["error"] == *k),
        format!("{:?}", rejects.iter().filter(|(k, r)| r.0 != status(k) || r.1["error"] != *k).collect::<Vec<_>>()),
    );

    let listed = (names("/projects"), names("/projects?all=1"));
    c.check_d(
        "N1 모든 할 일에 프로젝트가 있으면 (없음) 묶음이 없다",
        !listed.0.iter().chain(&listed.1).any(|n| n == "(없음)"),
        format!("{listed:?}"),
    );
    let (_, made) = api.post(
        "/capture",
        &with(
            &cap,
            json!({"source_key": "n1", "items": [
                {"kind": "task", "title": "날짜 없는 일"}, {"kind": "task", "title": "늦은 일", "day": "2026-03-12"},
                {"kind": "task", "title": "이른 일", "day": "2026-03-11"}, {"kind": "task", "title": "막힌 일"},
                {"kind": "task", "title": "엔그램 일", "project": "Engram"}]}),
        ),
    );
    let free = ids(&made["items"]);
    api.put("/item", &json!({"actor": "mybot", "id": free[0], "expected_version": 1, "changes": {"status": "done"}}));
    api.put("/item", &json!({"actor": "mybot", "id": free[3], "expected_version": 1, "changes": {"status": "blocked"}}));
    let bucket = json!({"id": null, "name": "(없음)", "subkind": null, "type": null, "status": null, "stage": null, "due": null,
        "todo": 2, "blocked": 1, "done": 1, "cancelled": 0, "last_at": null});
    let lists: Vec<Value> = ["/projects", "/projects?all=1", "/projects?subkind=project"].iter().map(|p| api.get(p).1).collect();
    let rows = |ps: &Value| ps.as_array().cloned().unwrap_or_default();
    c.check_d(
        "N2 (없음) 묶음은 맨 뒤, 프로젝트 없는 할 일 수, all 과 subkind=project 에도",
        lists.iter().all(|ps| rows(ps).last() == Some(&bucket) && rows(ps).iter().filter(|p| p["name"] == "(없음)").count() == 1)
            && rows(&lists[0]).iter().find(|p| p["name"] == "Engram").is_some_and(|p| p["todo"] == 1),
        format!("{:?}", lists.iter().map(|ps| rows(ps).last().cloned()).collect::<Vec<_>>()),
    );
    let lists: Vec<Vec<String>> = ["client", "area", "repo"].iter().map(|k| names(&format!("/projects?subkind={k}"))).collect();
    c.check_d("N3 client·area·repo 목록에는 (없음) 묶음이 없다", lists.iter().flatten().all(|n| n != "(없음)"), format!("{lists:?}"));
    let one = |path: &str| api.get(path).1;
    let mut same = Vec::new();
    for all in ["", "&all=1"] {
        let (st, got) = api.get(&format!("/projects?subkinds=project,client,area,repo{all}"));
        let keys: Vec<&String> = got.as_object().map(|o| o.keys().collect()).unwrap_or_default();
        let plain = if all.is_empty() { "/projects".to_owned() } else { "/projects?all=1".to_owned() };
        same.push(
            st == 200
                && keys == ["project", "client", "area", "repo"]
                && got["project"] == one(&plain)
                && ["client", "area", "repo"].iter().all(|k| got[*k] == one(&format!("/projects?subkind={k}{all}"))),
        );
    }
    let bad: Vec<u16> = ["/projects?subkinds=project,nope", "/projects?subkinds=client,client", "/projects?subkinds=area&subkind=area"]
        .iter()
        .map(|p| api.get(p).0)
        .collect();
    c.check_d(
        "N3b subkinds 로 여러 틀을 한 번에: 물은 차례의 {틀: 목록}, 틀마다 따로 물은 답과 같다(all 도). 모르는 틀·겹침·subkind 함께는 400",
        same == [true, true] && bad == [400; 3],
        format!("{same:?} {bad:?}"),
    );
    // 저장소 탭(PR 5): labels=1 이면 줄마다 영역 이름표(area_path, 「큰 › 작은」). 묻지 않으면 칸이 없다
    let made = |key: &str, name: &str, kw: Value| {
        api.post("/project", &with(&json!({"actor": "user", "source_key": key, "name": name, "subkind": "area"}), kw)).1["project"]["id"]
            .clone()
    };
    let big = made("n3c-big", "이름표 큰", json!({}));
    let small = made("n3c-small", "이름표 작은", json!({"parent": big}));
    let repo = made("n3c-repo", "이름표 저장소", json!({"subkind": "repo"}));
    let tied = api.post("/link", &json!({"actor": "user", "from": repo, "to": small, "kind": "area"})).0;
    let row = |path: &str, k: &str| {
        let got = api.get(path).1;
        let list = if k.is_empty() { got } else { got[k].clone() };
        list.as_array().and_then(|l| l.iter().find(|r| r["id"] == repo).cloned()).unwrap_or_default()
    };
    let (many, one, plain) = (
        row("/projects?subkinds=project,repo,area&labels=1", "repo"),
        row("/projects?subkind=repo&labels=1", ""),
        row("/projects?subkinds=project,repo,area", "repo"),
    );
    c.check_d(
        "N3c labels=1 이면 저장소 줄에 「큰 › 작은」 영역 이름표, 안 물으면 칸이 없다",
        tied == 200
            && many["area_path"] == "이름표 큰 › 이름표 작은"
            && one["area_path"] == many["area_path"]
            && plain.get("area_path").is_none(),
        format!("{tied} {many} {one} {plain}"),
    );
    let (st, pn) = api.get(&format!("/project?name={}", q("(없음)")));
    let (_, pg) = api.get(&format!("/project?id={engram}"));
    let want_keys: BTreeSet<String> =
        ["project", "todo", "blocked", "done", "cancelled", "done_total", "cancelled_total"].map(String::from).into();
    c.check_d(
        "N4 (없음) 보기는 project null 과 상태별 할 일, 날짜순(없으면 뒤)·id순, 닫힌 묶음의 전체 수",
        st == 200
            && keys(&pn) == want_keys
            && pn["project"].is_null()
            && (&pn["done_total"], &pn["cancelled_total"]) == (&json!(1), &json!(0))
            && ids(&pn["todo"]) == [free[2], free[1]]
            && ids(&pn["blocked"]) == [free[3]]
            && ids(&pn["done"]) == [free[0]]
            && pn["cancelled"] == json!([])
            && keys(&pn["todo"][0]) == keys(&pg["todo"][0]),
        format!("{st} {pn}"),
    );
    let n0 = count();
    let invalid = (400, json!({"error": "invalid_change"}));
    let got: Vec<(u16, Value)> =
        ["(없음)", " (없음) "].iter().enumerate().map(|(i, n)| api.post("/project", &new(&format!("none-{i}"), n, json!({})))).collect();
    c.check_d(
        "N5 이름이 (없음) 인 프로젝트 만들기는 400 invalid_change, 아무것도 쓰지 않음",
        got.iter().all(|r| *r == invalid) && count() == n0,
        format!("{got:?}"),
    );
    let ver = pg["project"]["version"].clone();
    let rename = |n: &str| api.put("/item", &json!({"actor": "user", "id": engram, "expected_version": ver, "changes": {"title": n}}));
    let mut got = vec![api.post("/alias", &json!({"actor": "user", "id": engram, "alias": " (없음) "}))];
    got.extend(["(없음)", " (없음) "].map(rename));
    c.check_d(
        "N6 별칭 더하기·프로젝트 이름 바꾸기도 (없음) 은 400 invalid_change, 아무것도 쓰지 않음",
        got.iter().all(|r| *r == invalid) && count() == n0,
        format!("{got:?}"),
    );
    let written = || (count(), core.scalar("select count(*) from core.alias_events"));
    let w0 = written();
    let inbox = ["인박스".to_owned(), " 인박스 ".to_owned(), nfd_hangul("인박스")];
    let mut got: Vec<(u16, Value)> =
        inbox.iter().enumerate().map(|(i, n)| api.post("/project", &new(&format!("inbox-{i}"), n, json!({})))).collect();
    got.extend(inbox.iter().map(|n| api.post("/alias", &json!({"actor": "user", "id": engram, "alias": n}))));
    got.extend(inbox.iter().map(|n| rename(n)));
    c.check_d(
        "N7 인박스 는 앞뒤 공백과 NFD 도 프로젝트 만들기·별칭 더하기·이름 바꾸기 모두 400 invalid_change, 아무것도 쓰지 않음",
        got.iter().all(|r| *r == invalid) && written() == w0,
        format!("{got:?}"),
    );
    let (st, inbox_view) = api.get(&format!("/project?name={}", q("인박스")));
    let (s2, none_view) = api.get(&format!("/project?name={}", q("(없음)")));
    c.check_d(
        "N8 /project?name=인박스 는 /project?name=(없음) 과 같은 본문",
        st == 200 && s2 == 200 && inbox_view == none_view,
        format!("{st} {s2} {inbox_view}"),
    );
    let closed =
        core.capture(&Value::Array((0..53).map(|i| json!({"kind": "task", "title": format!("닫은 일 {i}")})).collect()), "n11")["items"]
            .clone();
    let closed = ids(&closed);
    for (i, id) in closed.iter().enumerate() {
        core.update(*id, 1, &json!({"status": if i < 2 { "cancelled" } else { "done" }}));
    }
    let (st, pn) = api.get(&format!("/project?name={}", q("(없음)")));
    let bucket = rows(&api.get("/projects").1).last().cloned().unwrap_or(Value::Null);
    let mut done = ids(&pn["done"]);
    done.sort();
    let mut want_done = closed[3..].to_vec();
    want_done.sort();
    c.check_d(
        "N11 (없음) 보기의 완료·취소은 id 큰 50개씩과 전체 수, 열린 줄은 그대로, /projects 수는 전체",
        st == 200
            && done == want_done
            && ids(&pn["cancelled"]) == closed[..2]
            && (&pn["done_total"], &pn["cancelled_total"]) == (&json!(52), &json!(2))
            && ids(&pn["todo"]) == [free[2], free[1]]
            && ids(&pn["blocked"]) == [free[3]]
            && ["todo", "blocked", "done", "cancelled"].map(|k| bucket[k].clone()) == [json!(2), json!(1), json!(52), json!(2)],
        format!("{} {} {} {bucket}", done.len(), pn["done_total"], pn["cancelled_total"]),
    );

    let past = |d: &str, hm: &str| format!("{d}T{hm}:00+09:00");
    let seeded = api.post("/project", &with(&new("d-seed", "날짜 시험", json!({})), json!({"occurred_at": past("2026-02-03", "09:00")}))).1
        ["project"]
        .clone();
    api.put(
        "/item",
        &json!({"actor": "user", "id": seeded["id"], "expected_version": 1, "changes": {"status": "완료"},
                "occurred_at": past("2026-02-05", "10:00"), "source_key": "d-status", "text": "상태 바꿈 원문"}),
    );
    api.post(
        "/capture",
        &with(&cap, json!({"source_key": "d-task", "occurred_at": past("2026-02-07", "11:00"), "items": [{"kind": "task", "title": "날짜 할 일", "day": "2026-02-07"}]})),
    );
    let (st, got) = api.get("/days");
    let has = |d: &str| got.as_array().is_some_and(|a| a.contains(&json!(d)));
    c.check_d(
        "D1 /days 는 프로젝트 행을 만든 날·상태만 바꾼 날을 빼고 할 일 있는 날은 남긴다",
        st == 200 && !has("2026-02-03") && !has("2026-02-05") && has("2026-02-07"),
        format!("{st} {got}"),
    );

    let n0 = count();
    let writes: Vec<(&str, &str, Value)> = vec![
        ("POST", "/project", new("w1", "새것", json!({}))),
        ("POST", "/alias", json!({"actor": "user", "id": engram, "alias": "w"})),
        ("POST", "/alias/remove", json!({"actor": "user", "id": engram, "alias": "엔그램"})),
        ("POST", "/link", json!({"actor": "user", "from": child, "to": home, "kind": "related"})),
        ("POST", "/link/remove", json!({"actor": "user", "id": link})),
        ("PUT", "/type", with(&repo_type, json!({"name": "w"}))),
    ];
    let mut got: Vec<(String, (u16, Value))> =
        writes.iter().map(|(m, p, b)| (p.to_string(), api.call(m, p, Some(b), common::EVIL))).collect();
    for p in [
        "/projects".to_owned(),
        format!("/project?id={engram}"),
        "/resolve?name=x".to_owned(),
        "/types".to_owned(),
        format!("/links?id={engram}"),
    ] {
        let r = api.call("GET", &p, None, common::EVIL);
        got.push((p, r));
    }
    c.check_d(
        "H1 다른 사이트의 요청은 새 경로 모두 403 bad_origin, 행 수 그대로",
        got.iter().all(|(_, r)| *r == (403, json!({"error": "bad_origin"}))) && count() == n0,
        format!("{:?}", got.iter().filter(|(_, r)| r.0 != 403).map(|(p, r)| (p, r.0)).collect::<Vec<_>>()),
    );
    let got: Vec<(&str, (u16, Value))> =
        writes.iter().map(|(m, p, b)| (*p, api.call(m, p, Some(&with(b, json!({"actor": "mallory"}))), &[]))).collect();
    c.check_d(
        "H2 모르는 actor 는 새 쓰기 모두 400 unknown_actor",
        got.iter().all(|(_, r)| *r == (400, json!({"error": "unknown_actor"}))) && count() == n0,
        format!("{:?}", got.iter().filter(|(_, r)| r.0 != 400).collect::<Vec<_>>()),
    );
    let naive = "2026-03-10T09:00:00";
    let got: Vec<Value> = writes
        .iter()
        .filter(|(_, p, _)| ["/project", "/link", "/link/remove"].contains(p))
        .map(|(m, p, b)| api.call(m, p, Some(&with(b, json!({"occurred_at": naive}))), &[]).1["error"].clone())
        .collect();
    c.check_d(
        "H3 시각에 오프셋이 없으면 400 invalid_occurred_at",
        got == vec![json!("invalid_occurred_at"); 3] && count() == n0,
        format!("{got:?}"),
    );
    let got = [
        api.post("/project", &with(&new("w2", "x", json!({})), json!({"parent": "1"}))).0,
        api.post("/link", &with(&writes[3].2, json!({"from": 1u64 << 63}))).0,
        api.put("/type", &with(&repo_type, json!({"subkinds": "repo"}))).0,
        api.post("/alias", &json!({"actor": "user", "id": engram})).0,
    ];
    c.check_d("H4 모양이 틀린 본문은 400", got == [400; 4] && count() == n0, format!("{got:?}"));

    let at_21 = || {
        let db22 = TestDb::empty("fnd_api_022");
        let out = common::migrate_upto(&db22, 21);
        (db22, out)
    };
    let (db22, to21) = at_21();
    let v21 = common::version(&db22);
    Core::new(&db22).seed_projects(&["인박스"]);
    let stuck = common::migrate_upto(&db22, 22);
    let version = common::version(&db22);
    let stuck_out = String::from_utf8_lossy(&stuck.stdout).into_owned();
    c.check_d(
        "N9 프로젝트 제목이 인박스 인 버전 21 DB 에 022 를 올리면 실패하고 버전이 21 그대로",
        to21.status.success()
            && v21 == "21"
            && stuck.status.code() == Some(1)
            && stuck_out.contains("실패 022_inbox_name.sql")
            && version == "21",
        format!("{:?} {:?} {version}", stuck.status.code(), stuck_out.lines().last()),
    );
    drop(db22);
    let (db22, _) = at_21();
    let once = common::migrate_upto(&db22, 22);
    let v_once = common::version(&db22);
    let again = common::migrate_upto(&db22, 22);
    let v_again = common::version(&db22);
    let (once, again) = (String::from_utf8_lossy(&once.stdout).into_owned(), String::from_utf8_lossy(&again.stdout).into_owned());
    c.check_d(
        "N10 빈 버전 21 DB 에는 022 가 한 번 들고, 다시 돌리면 새로 적용 0개",
        once.contains("새로 적용 1개,") && v_once == "22" && again.contains("새로 적용 0개,") && v_again == "22",
        format!("{:?} {:?} {v_once} {v_again}", once.lines().last(), again.lines().last()),
    );
}
