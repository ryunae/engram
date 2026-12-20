//! 태그 관리. 시험 DB(`rt_tags_*`)만 쓴다.
//! API(`engram`)를 띄워 경로(`/tags`, `/tags/undo`, `/capture`, `PUT /item`)를 HTTP 로 부른다.
//! TG16: API 는 설정을 띄울 때 읽어, `bot_new_tags = "review"` 인 설정으로 API 하나를 더 띄운다.
//! TG17: CLI 의 요청 만들기는 `engram_cli::commands::{parser, request}` 다.

mod common;

use std::collections::BTreeSet;

use common::*;
use engram_cli::commands::{Steps, parser, request};
use engram_testkit::db::TestDb;
use engram_testkit::{Checks, Tmp, Value, http, json};

fn note(title: &str, tags: &[&str]) -> Value {
    json!({"kind": "note", "title": title, "body": title, "tags": tags})
}

/// 거절 이유, 통과하면 None.
fn refused((code, body): (u16, Value)) -> Option<String> {
    (code != 200).then(|| body["error"].as_str().unwrap_or("").to_owned())
}

/// `COMMANDS[" ".join(argv[:2])][2](parser().parse_args(argv))` → (메서드, 경로, 본문).
fn ask(argv: &[&str]) -> (String, String, Value) {
    let argv: Vec<String> = argv.iter().map(|s| (*s).to_owned()).collect();
    let Ok(a) = parser().parse(&argv) else { panic!("CLI 가 못 읽음: {argv:?}") };
    let name = format!("{} {}", a.str("cmd").unwrap_or(""), a.str("leaf").unwrap_or(""));
    match request(&name, &a) {
        Ok(Steps::Call(method, path, body)) => (method.to_owned(), path, body.map_or(Value::Null, |b| serde_json::from_slice(&b).unwrap())),
        _ => panic!("요청이 아님: {name}"),
    }
}

#[test]
fn tags() {
    let mut ck = Checks::new("tags");
    let db = TestDb::migrated("tags");
    let c = Core::new(&db);
    let tmp = Tmp::new("tags-api");
    let host = c.host.clone();
    let env = [("ENGRAM_SELF_HOST", host.as_str())];
    let owner = ("owner_actor", toml::Value::String("user".into()));
    let api = start_api(&conf(&tmp, "api.toml", None, std::slice::from_ref(&owner)), Some(&db.name), &env, &tmp.join("api.log"));
    let tags_of = |it: &Value| c.call(&format!("select core.item({})", it["id"]))["tags"].clone();
    let op = |kw: Value| api.post("/tags", &with(&json!({"actor": "user"}), kw));
    let run = |kw: Value| op(with(&json!({"apply": true}), kw)).1;
    let peek = |kw: Value| op(kw).1;
    let listed = |q: &str| {
        let (_, got) = api.get(&format!("/tags{q}"));
        got["tags"].as_array().unwrap().iter().map(|t| (t["tag"].as_str().unwrap().to_owned(), t.clone())).collect::<Vec<_>>()
    };
    let tag = |q: &str, name: &str| listed(q).into_iter().find(|t| t.0 == name).map(|t| t.1);
    let aliases = || api.get("/tags").1["aliases"].clone();
    let alias_map =
        || aliases().as_array().unwrap().iter().map(|x| (x["alias"].as_str().unwrap().to_owned(), x["tag"].clone())).collect::<Vec<_>>();
    let alias_names = || alias_map().into_iter().map(|x| x.0).collect::<BTreeSet<_>>();
    let capture = |api: &Api, body: Value| api.post("/capture", &body).1["items"][0].clone();

    let made = c
        .capture(&json!([note("카페 글", &["카페", "메모"]), note("제주 글", &["까페", "제주"]), note("보통 글", &["메모"])]), "a", O)
        .unwrap();
    let [cafe, jeju, plain] = [0, 1, 2].map(|i| made["items"][i].clone());
    c.capture(&json!([{"kind": "task", "title": "카페 가기", "tags": ["카페"]}]), "b", O).unwrap();

    let (cafe_t, memo_t) = (tag("", "카페").unwrap_or_default(), tag("", "메모").unwrap_or_default());
    ck.check_d(
        "TG1 태그 목록: 종류별 수와 보호 표시",
        cafe_t["n"] == 2 && cafe_t["tasks"] == 1 && cafe_t["notes"] == 1 && memo_t["protected"] == true && cafe_t["protected"] == false,
        format!("{:?}", listed("")),
    );
    let few: BTreeSet<String> = listed("?max=1").into_iter().map(|t| t.0).collect();
    ck.check_d("TG2 사용 횟수로 거른다", few == BTreeSet::from(["까페".to_owned(), "제주".to_owned()]), format!("{few:?}"));

    let before = c.counts();
    let seen = peek(json!({"op": "merge", "tags": ["까페"], "target": "카페"}));
    ck.check_d(
        "TG3 미리 보기는 수와 예시만 내고 아무것도 바꾸지 않는다",
        seen["count"] == 1
            && seen["applied"] == false
            && seen["samples"] == json!(["제주 글"])
            && c.counts() == before
            && tags_of(&jeju) == json!(["까페", "제주"]),
        &seen,
    );

    let out = run(json!({"op": "merge", "tags": ["까페"], "target": "카페"}));
    let it = c.call(&format!("select core.item({})", jeju["id"]));
    let events = c.call(&format!("select jsonb_agg(actor) from core.item_events where item_id = {}", jeju["id"]));
    ck.check_d(
        "TG4 병합: 태그가 합쳐지고 변경 기록이 남고 버전이 오른다",
        out["count"] == 1
            && it["tags"] == json!(["카페", "제주"])
            && it["version"] == 2
            && events.as_array().and_then(|e| e.last()) == Some(&json!("user")),
        format!("({out}, {it}, {events})"),
    );

    run(json!({"op": "merge", "tags": ["카페", "제주"], "target": "장소"}));
    ck.check_d(
        "TG5 여럿을 합치면 겹친 태그는 하나가 된다",
        tags_of(&jeju) == json!(["장소"]) && tags_of(&cafe) == json!(["장소", "메모"]),
        format!("({}, {})", tags_of(&jeju), tags_of(&cafe)),
    );

    let mut am = alias_map();
    am.sort_by(|a, b| a.0.cmp(&b.0));
    let want = vec![("까페".to_owned(), json!("장소")), ("제주".to_owned(), json!("장소")), ("카페".to_owned(), json!("장소"))];
    ck.check_d("TG6 합친 옛 이름은 새 이름을 가리키고, 사슬은 끝 이름으로 당겨진다", am == want, aliases());

    let written = capture(
        &api,
        json!({"actor": "mybot", "source_key": "c", "said_by": "user", "text": "새 글", "items": [note("새 글", &["까페", "메모"])]}),
    );
    let (_, put) = http::call(
        api.port,
        "PUT",
        "/item",
        Some(&json!({"actor": "mybot", "id": plain["id"], "expected_version": 1, "changes": {"tags": ["제주"]}})),
    );
    ck.check_d(
        "TG7 옛 이름으로 쓰면 새 이름으로 들어간다",
        written["tags"] == json!(["장소", "메모"]) && put["item"]["tags"] == json!(["장소"]),
        format!("({written}, {put})"),
    );

    let renamed = run(json!({"op": "rename", "tags": ["장소"], "target": "제주"}));
    ck.check_d(
        "TG8 옛 이름으로 다시 바꾸면 그 별칭은 사라진다",
        !alias_names().contains("제주") && tags_of(&jeju) == json!(["제주"]),
        format!("({renamed}, {})", aliases()),
    );

    let undo = |op_id: &Value| api.post("/tags/undo", &json!({"actor": "user", "op_id": op_id}));
    let undone = undo(&renamed["op_id"]).1;
    let names = alias_names();
    ck.check_d(
        "TG9 되돌리기: 태그와 별칭이 돌아오고 두 번은 안 된다",
        undone["count"].as_i64().unwrap_or(0) >= 1
            && tags_of(&jeju) == json!(["장소"])
            && names.contains("까페")
            && names.contains("카페")
            && refused(undo(&renamed["op_id"])).as_deref() == Some("tag_undone"),
        &undone,
    );

    let one = c.capture(&json!([note("둘째", &["지울것", "남길것"])]), "d", O).unwrap()["items"][0].clone();
    let dropped = run(json!({"op": "delete", "tags": ["지울것"]}));
    c.update(id(&one), 2, &json!({"tags": ["남길것", "뒤에 더함"]}), O).unwrap();
    undo(&dropped["op_id"]);
    let got: BTreeSet<String> = tags_of(&one).as_array().unwrap().iter().map(|t| t.as_str().unwrap().to_owned()).collect();
    ck.check_d(
        "TG10 삭제는 태그만 떼고, 되돌려도 그 뒤에 더한 태그는 지키며 별칭을 만들지 않는다",
        got == BTreeSet::from(["남길것", "뒤에 더함", "지울것"].map(str::to_owned))
            && dropped["count"] == 1
            && !alias_names().contains("지울것"),
        format!("{got:?}"),
    );

    c.capture(&json!([note("제주 카페 묶음", &["묶음"]), note("서울 묶음", &["묶음", "서울"])]), "e", O).unwrap();
    let added = run(json!({"op": "add", "scope": ["묶음", "서울"], "target": "여행"}));
    let searched = run(json!({"op": "add", "scope": ["묶음"], "q": "제주", "target": "섬"}));
    ck.check_d(
        "TG11 추가: 고른 태그를 모두 가진 항목이나 그 안의 검색 결과에만 더한다",
        added["count"] == 1 && searched["count"] == 1,
        format!("({added}, {searched})"),
    );
    let all = |kw: Value| refused(op(with(&json!({"apply": true}), kw)));
    ck.check("TG12 범위 없는 추가는 받지 않는다", all(json!({"op": "add", "target": "전부"})).as_deref() == Some("tag_no_scope"));

    ck.check(
        "TG13 보호 태그는 바꾸거나 지울 수 없고, 그리로 합치는 건 된다",
        all(json!({"op": "delete", "tags": ["메모"]})).as_deref() == Some("tag_protected")
            && all(json!({"op": "rename", "tags": ["메모"], "target": "글"})).as_deref() == Some("tag_protected")
            && run(json!({"op": "merge", "tags": ["서울"], "target": "메모"}))["count"] == 1,
    );
    ck.check(
        "TG14 소유자만 한다",
        refused(api.post("/tags", &json!({"actor": "mybot", "op": "delete", "tags": ["여행"], "apply": true}))).as_deref()
            == Some("not_owner"),
    );
    ck.check(
        "TG15 자기 자신으로 합치지 못한다",
        all(json!({"op": "rename", "tags": ["여행"], "target": "여행"})).as_deref() == Some("tag_same"),
    );
    c.capture(&json!([note("남길 태그 글", &["남길"]), note("합칠 태그 글", &["합칠"])]), "keep", O).unwrap();
    let kept = run(json!({"op": "merge", "tags": ["남길", "합칠"], "target": "남길"}));
    ck.check_d(
        "TG18 고른 태그 하나로 합치면 그 태그는 남고 나머지만 바뀐다",
        kept["count"] == 1 && tag("", "남길").is_some_and(|t| t["n"] == 2) && tag("", "합칠").is_none() && !alias_names().contains("남길"),
        &kept,
    );

    let (method, path, body) = ask(&["tag", "merge", "가", "나", "--into", "다", "--actor", "user", "--apply"]);
    ck.check_d(
        "TG17 CLI 는 같은 API 를 부르고 기본은 미리 보기다",
        (method.as_str(), path.as_str()) == ("POST", "/tags")
            && body == json!({"actor": "user", "op": "merge", "tags": ["가", "나"], "target": "다", "scope": [], "apply": true})
            && ask(&["tag", "delete", "가", "--actor", "user"]).2["apply"] == false
            && ask(&["tag", "add", "다", "--scope", "가", "--actor", "user"]).2["scope"] == json!(["가"])
            && ask(&["tag", "undo", "3", "--actor", "user"]).1 == "/tags/undo",
        &body,
    );

    let both: Vec<Value> = (0..4).map(|i| note(&format!("짝 {i}"), &["짝하나", "짝둘", "메모"])).collect();
    c.capture(&Value::Array(both), "p", O).unwrap();
    c.capture(&json!([note("혼자", &["짝하나"]), note("가끔 1", &["가끔", "드물게"]), note("가끔 2", &["가끔", "드물게"])]), "q", O)
        .unwrap();
    let pairs = api.get("/tags").1["pairs"].clone();
    let mut pair = [pairs[0]["a"].as_str().unwrap_or(""), pairs[0]["b"].as_str().unwrap_or("")];
    pair.sort_unstable();
    ck.check_d(
        "TG19 자주 같이 붙는 쌍: 3번 이상이고 많이 쓴 쪽의 80% 이상, 보호 태그는 뺀다",
        pairs.as_array().is_some_and(|p| p.len() == 1) && pair == ["짝둘", "짝하나"] && pairs[0]["n"] == 4,
        &pairs,
    );

    // 중첩 태그(노트 3-1): 저장은 글자 그대로, 읽을 때 윗가지까지 편다(core.tag_paths)
    let paths = |tags: &str| c.call(&format!("select to_jsonb(array(select unnest(core.tag_paths('{tags}'::text[])) order by 1))"));
    ck.check_d(
        "TG20 윗가지: `/` 앞까지마다 하나, 맨 앞 `/` 는 안 가르고, 같은 이름은 한 번",
        paths("{a/b/c,a/d,x,/y,z/}") == json!(["/y", "a", "a/b", "a/b/c", "a/d", "x", "z", "z/"]) && paths("{}") == json!([]),
        paths("{a/b/c,a/d,x,/y,z/}"),
    );
    let nest = c
        .capture(
            &json!([
                note("겹 파스타", &["겹요리/메인", "겹요리/면"]),
                note("겹 빵", &["겹요리/후식"]),
                note("겹 책", &["겹요리책"]),
                note("겹 고정", &["고정/겹"])
            ]),
            "nest",
            O,
        )
        .unwrap();
    let [pasta, bread, _book, pin] = [0, 1, 2, 3].map(|i| id(&nest["items"][i]));
    let listed_by = |tags: &str| c.call(&format!("select core.note_list('{tags}'::text[], null, 50)"));
    let n_of = |rows: &Value, name: &str| rows.as_array().unwrap().iter().find(|t| t["tag"] == name).map(|t| t["n"].clone());
    let (up, down, tree) = (listed_by("{겹요리}"), listed_by("{겹요리/메인}"), c.call("select core.note_tree()"));
    ck.check_d(
        "TG21 태그로 거르면 아랫가지도 잡힌다. 앞 글자만 같은 태그는 아니다. 저장된 태그는 그대로다",
        ids(&up["items"]) == [bread, pasta]
            && up["total"] == 2
            && ids(&down["items"]) == [pasta]
            && ids(&listed_by("{겹요리,겹요리/후식}")["items"]) == [bread]
            && ids(&listed_by("{메인}")["items"]).is_empty()
            && down["items"][0]["tags"] == json!(["겹요리/메인", "겹요리/면"])
            && down["items"][0].get("paths").is_none(),
        format!("({up}, {down})"),
    );
    ck.check_d(
        "TG22 가지의 수는 윗가지에도 센다. 아랫가지 둘을 단 노트는 윗가지에 한 번이고, 눌렀을 때의 목록 수와 같다",
        n_of(&tree["tags"], "겹요리") == Some(json!(2))
            && n_of(&tree["tags"], "겹요리/메인") == Some(json!(1))
            && n_of(&tree["tags"], "겹요리책") == Some(json!(1))
            && n_of(&listed_by("{}")["tags"], "겹요리") == Some(json!(2))
            && n_of(&up["tags"], "겹요리/후식") == Some(json!(1)),
        format!("({}, {})", tree["tags"], up["tags"]),
    );
    ck.check_d(
        "TG23 고정 밑의 태그: 고정 목록과 고정 수에 들고, 태그 가지에는 제 이름으로만 선다",
        ids(&listed_by("{고정}")["items"]).contains(&pin)
            && tree["pinned"] == listed_by("{고정}")["total"]
            && n_of(&tree["tags"], "고정").is_none()
            && n_of(&tree["tags"], "고정/겹") == Some(json!(1)),
        format!("({}, {})", tree["pinned"], tree["tags"]),
    );

    let review = start_api(
        &conf(&tmp, "review.toml", None, &[owner, ("bot_new_tags", toml::Value::String("review".into()))]),
        Some(&db.name),
        &env,
        &tmp.join("review.log"),
    );
    let say = |actor: &str, key: &str, title: &str, tags: &[&str]| {
        capture(&review, json!({"actor": actor, "source_key": key, "said_by": "user", "text": title, "items": [note(title, tags)]}))
    };
    let fresh = say("mybot", "f", "봇 글", &["처음 보는 태그"]);
    let known = say("mybot", "g", "봇 글 둘", &["메모"]);
    let mine = say("user", "h", "내 글", &["주인 태그"]);
    ck.check_d(
        "TG16 봇이 처음 쓰는 태그는 확인필요가 붙고, 있는 태그와 주인의 새 태그는 그대로다",
        fresh["tags"] == json!(["처음 보는 태그", "확인필요"]) && known["tags"] == json!(["메모"]) && mine["tags"] == json!(["주인 태그"]),
        format!("({fresh}, {known}, {mine})"),
    );
}
