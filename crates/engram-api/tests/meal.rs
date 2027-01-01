//! 식단 넣기(POST /meal, meal 범위). 그날 「식단」 노트의 끼니 칸에 더하기만 하고, 답에는 날짜·끼니·넣었는지만 있다. 시험 DB 와 빈 포트만 쓴다.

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

#[test]
fn meal_adds_to_the_day_and_answers_only_counts() {
    let db = TestDb::migrated("meal");
    let core = Core::new(&db);
    let tmp = Tmp::new("meal");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["pickle", "mybot", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let app = make(&db, 2, "pickle", &["work", "meal"]);
    let reader = make(&db, 3, "mybot", &["read", "work"]);
    let inbox = make(&db, 4, "mybot", &["ledger_inbox"]);
    let call = |method: &str, path: &str, body: Value, auth: &str| api.call(method, path, Some(&body), &[("Authorization", auth)]);
    let props = json!(["아침", "점심", "저녁", "간식"].map(|n| json!({"name": n, "format": "text"})));
    assert_eq!(call("PUT", "/type", json!({"actor": "user", "name": "식단", "kind": "note", "props": props}), &me).0, 200);
    let today = core.call("select to_jsonb((now() at time zone core.tz())::date)").as_str().unwrap().to_owned();
    let day = "2026-12-30";
    let note = |d: &str| {
        let rows = db.rows(&format!(
            "select i.props, i.version, i.title from core.items i join core.documents d on d.id = i.document_id \
             where d.source_key = 'daily:{d}:식단'"
        ));
        rows.as_array().and_then(|a| a.first().cloned()).unwrap_or(Value::Null)
    };
    let meal = |body: Value, auth: &str| call("POST", "/meal", body, auth);

    // 토큰이 없거나 meal 범위가 없으면 못 넣는다(write 는 meal 을 품는다)
    assert_eq!(api.post("/meal", &json!({"actor": "pickle", "slot": "점심", "food": "김밥"})).0, 401);
    for t in [&reader, &inbox] {
        let (st, out) = meal(json!({"actor": "mybot", "slot": "점심", "food": "김밥"}), t);
        assert_eq!((st, out["error"].as_str()), (403, Some("token_scope")), "{out}");
    }
    assert!(note(day).is_null());

    // 첫 넣기는 노트를 만든다. 답은 날짜·끼니·넣었는지뿐이다
    let (st, out) = meal(json!({"actor": "pickle", "slot": "점심", "food": " 김밥 ,라면, 김밥", "day": day}), &app);
    assert_eq!((st, out), (200, json!({"day": day, "slot": "점심", "added": true})));
    let n = note(day);
    assert_eq!((n["props"].clone(), n["title"].clone()), (json!({"점심": "김밥, 라면"}), json!(format!("식단 {day}"))));
    // 더하기만: 있는 것은 두고 없는 것만 뒤에 붙인다. 다른 끼니는 그대로다
    assert_eq!(meal(json!({"actor": "pickle", "slot": "점심", "food": "라면, 된장국", "day": day}), &app).1["added"], json!(true));
    assert_eq!(meal(json!({"actor": "pickle", "slot": "저녁", "food": "국수", "day": day}), &app).1["added"], json!(true));
    assert_eq!(note(day)["props"], json!({"점심": "김밥, 라면, 된장국", "저녁": "국수"}));
    let v = note(day)["version"].clone();
    let (st, out) = meal(json!({"actor": "pickle", "slot": "점심", "food": "김밥", "day": day}), &app);
    assert_eq!((st, out), (200, json!({"day": day, "slot": "점심", "added": false})));
    assert_eq!(note(day)["version"], v, "이미 적힌 것은 쓰지 않는다");
    // 주인이 /daily 로 갈아 끼운 칸에도 더하기만 한다
    let set = json!({"actor": "user", "type": "식단", "day": day, "set": {"아침": "토스트"}, "source_key": "u:1", "text": "아침 토스트"});
    assert_eq!(call("POST", "/daily", set, &me).0, 200);
    assert_eq!(meal(json!({"actor": "user", "slot": "아침", "food": "커피", "day": day, "text": "아침 커피"}), &me).0, 200);
    assert_eq!(note(day)["props"]["아침"], "토스트, 커피");

    // 날을 빼면 오늘(core.tz)
    let (st, out) = meal(json!({"actor": "pickle", "slot": "간식", "food": "사과"}), &app);
    assert_eq!((st, out), (200, json!({"day": today, "slot": "간식", "added": true})));

    // 칸이 틀리면 거절: 없는 끼니, 빈 음식, 200자 넘김(더한 뒤 길이도), 날짜 모양, 이름표가 토큰과 다름
    let long = "가".repeat(190);
    let bad = [
        json!({"actor": "pickle", "slot": "야식", "food": "라면", "day": day}),
        json!({"actor": "pickle", "slot": "점심", "food": " , ", "day": day}),
        json!({"actor": "pickle", "slot": "점심", "food": "가".repeat(201), "day": day}),
        json!({"actor": "pickle", "slot": "점심", "food": long, "day": day}),
        json!({"actor": "pickle", "slot": "점심", "food": "라면", "day": "12/30"}),
        json!({"actor": "pickle", "slot": "점심"}),
    ];
    for body in bad {
        let (st, out) = meal(body.clone(), &app);
        assert!(st == 400 || st == 409, "{body} {st} {out}");
    }
    assert_eq!(note(day)["props"]["점심"], "김밥, 라면, 된장국");
}

/// 새 식단 노트에는 예전 식단 노트 절반 이상에 붙은 영역이 저절로 붙는다(`/meal`, `/daily` 둘 다). 영역이 없거나 보관됐어도 끼니는 들어간다.
#[test]
fn new_meal_notes_take_the_usual_area() {
    let db = TestDb::migrated("meal");
    let tmp = Tmp::new("meal");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["pickle", "user"])), ("owner_actor", s("user"))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    let me = make(&db, 1, "user", &["owner"]);
    let app = make(&db, 2, "pickle", &["work", "meal"]);
    let call = |method: &str, path: &str, body: Value, auth: &str| {
        let (st, out) = api.call(method, path, Some(&body), &[("Authorization", auth)]);
        assert!(st < 300, "{path} {body} {st} {out}");
        out
    };
    for name in ["식단", "하루"] {
        let props = json!([{"name": "점심", "format": "text"}]);
        call("PUT", "/type", json!({"actor": "user", "name": name, "kind": "note", "props": props}), &me);
    }
    let area = |name: &str| {
        let made =
            call("POST", "/project", json!({"actor": "user", "name": name, "source_key": format!("a:{name}"), "subkind": "area"}), &me);
        made["project"]["id"].as_i64().unwrap()
    };
    let (usual, trip) = (area("먹은 기록"), area("여행"));
    let meal = |day: &str| {
        let out = call("POST", "/meal", json!({"actor": "pickle", "slot": "점심", "food": "김밥", "day": day}), &app);
        assert_eq!(out, json!({"day": day, "slot": "점심", "added": true}), "답에는 영역을 싣지 않는다");
    };
    let daily = |typ: &str, day: &str| {
        let body = json!({"actor": "user", "type": typ, "day": day, "set": {"점심": "김밥"}, "source_key": format!("u:{typ}:{day}"), "text": "점심 김밥"});
        call("POST", "/daily", body, &me);
    };
    let note = |typ: &str, day: &str| {
        db.scalar(&format!(
            "select i.id from core.items i join core.documents d on d.id = i.document_id where d.source_key = 'daily:{day}:{typ}'"
        ))
        .unwrap()
        .parse::<i64>()
        .unwrap()
    };
    let areas = |typ: &str, day: &str| {
        let rows =
            db.rows(&format!("select l.to_id from core.links l where l.from_id = {} and l.kind = 'area' order by 1", note(typ, day)));
        rows.as_array().unwrap().iter().map(|r| r["to_id"].as_i64().unwrap()).collect::<Vec<_>>()
    };
    let link = |from: i64, to: i64| drop(call("POST", "/link", json!({"actor": "user", "from": from, "to": to, "kind": "area"}), &me));

    // 이어받을 영역이 아직 없으면 영역 없이 들어간다
    for day in ["2026-12-01", "2026-12-02", "2026-12-03", "2026-12-04"] {
        meal(day);
        assert!(areas("식단", day).is_empty(), "{day}");
    }
    // 세 날에 늘 붙는 영역, 한 날에만 다른 영역. 영역이 안 붙은 날(12-04)은 세지 않는다
    for day in ["2026-12-01", "2026-12-02", "2026-12-03"] {
        link(note("식단", day), usual);
    }
    link(note("식단", "2026-12-03"), trip);
    meal("2026-12-05");
    daily("식단", "2026-12-06");
    daily("하루", "2026-12-06");
    assert_eq!(areas("식단", "2026-12-05"), [usual]);
    assert_eq!(areas("식단", "2026-12-06"), [usual]);
    assert!(areas("하루", "2026-12-06").is_empty(), "다른 틀은 그대로다");
    // 이미 있는 노트에 더할 때는 영역을 건드리지 않는다
    call("POST", "/meal", json!({"actor": "pickle", "slot": "점심", "food": "국수", "day": "2026-12-04"}), &app);
    assert!(areas("식단", "2026-12-04").is_empty());

    // 보관한 영역은 이어받지 않고, 끼니는 그대로 들어간다
    let changes = json!({"status": "보관"});
    call(
        "PUT",
        "/item",
        json!({"actor": "user", "id": usual, "expected_version": 1, "changes": changes, "source_key": "shelve", "text": "보관"}),
        &me,
    );
    meal("2026-12-07");
    assert!(areas("식단", "2026-12-07").is_empty());
}
