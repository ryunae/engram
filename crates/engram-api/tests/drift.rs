//! 조용한 변경(`/drift`, `ops.drift_days`). 30일 넘게 안 고친 지식 노트 수와, 칸 채우기가 본문을 바꾼 횟수·긴 노트 덮어쓰기 거절 수를 하루씩 준다.

mod common;

use std::fs::File;

use common::{s, start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Checks, Tmp, Value, json};

#[test]
fn drift() {
    let mut c = Checks::new("drift");
    let db = TestDb::migrated("drift");
    let tmp = Tmp::new("drift");
    let conf = common::conf(&tmp, "engram.toml", &[("engram_actors", strs(&["mybot", "user"])), ("owner_actor", s("user"))]);
    let log = File::create(tmp.join("api.log")).unwrap();
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], Some(&log));
    let note = |key: &str, title: &str, tags: &[&str], at: Option<&str>| {
        let mut body = json!({"actor": "mybot", "source_key": key, "said_by": "user", "text": title,
            "items": [{"kind": "note", "title": title, "body": "처음 글", "tags": tags, "project": "저장소"}]});
        if let Some(at) = at {
            body["occurred_at"] = json!(at);
        }
        let (st, got) = api.post("/capture", &body);
        assert_eq!(st, 201, "{got}");
        got["items"][0].clone()
    };
    let put = |it: &Value, version: i64, changes: Value| {
        let (st, got) = api.put("/item", &json!({"actor": "mybot", "id": it["id"], "expected_version": version, "changes": changes}));
        assert_eq!(st, 200, "{got}");
    };
    let old = "2026-01-10T09:00:00+09:00";
    // 저장소 일이 있는 프로젝트의 지식 노트만 센다(시작 요약 「알아 둘 것」과 같은 범위)
    for (key, name) in [("p-repo", "저장소"), ("p-other", "다른 곳")] {
        let (st, got) = api.post("/project", &json!({"actor": "user", "source_key": key, "name": name, "subkind": "project"}));
        assert_eq!(st, 201, "{got}");
    }
    let (st, got) = api.post(
        "/capture",
        &json!({"actor": "mybot", "source_key": "repo-task", "said_by": "user", "text": "일",
            "items": [{"kind": "task", "title": "저장소 일", "project": "저장소", "props": {"repo": "o/drift"}}]}),
    );
    assert_eq!(st, 201, "{got}");
    let (st, got) = api.post(
        "/capture",
        &json!({"actor": "mybot", "source_key": "k-other", "said_by": "user", "text": "다른 지식", "occurred_at": old,
            "items": [{"kind": "note", "title": "저장소 없는 프로젝트의 옛 지식", "body": "글", "tags": ["지식"], "project": "다른 곳"}]}),
    );
    assert_eq!(st, 201, "{got}");
    let stale = note("k-old", "낡은 지식", &["지식"], Some(old));
    note("k-new", "새 지식", &["지식"], None);
    let gone = note("k-gone", "버린 지식", &["지식"], Some(old));
    put(&gone, 1, json!({"status": "cancelled"}));
    note("m-old", "그냥 옛 메모", &[], Some(old));
    let daily = note("daily:2026-12-01:하루기록", "하루기록 2026-12-01", &["하루기록"], None);
    put(&daily, 1, json!({"body": "채우기가 바꾼 글"}));
    put(&daily, 2, json!({"body": "또 바꾼 글"}));
    put(&daily, 3, json!({"title": "하루기록 고친 제목"}));
    let plain = note("plain", "보통 노트", &[], None);
    put(&plain, 1, json!({"body": "사람이 고친 글"}));

    // 긴 노트 덮어쓰기 거절(D-7701): 오늘 둘, 어제 하나, 다른 거절은 세지 않는다. 장부에 적는 길은 rejects.rs 가 본다
    db.run(
        "insert into ops.rejections (at, actor, method, path, status, reason) values \
         (now(), 'mybot', 'PUT', '/item', 409, 'long_body_cut'), (now(), 'mybot', 'PUT', '/item', 409, 'long_body_cut'), \
         (now() - interval '1 day', 'mybot', 'PUT', '/item', 409, 'long_body_cut'), (now(), 'mybot', 'PUT', '/item', 409, 'version_conflict')",
    )
    .unwrap();
    let (st, d) = api.get("/drift");
    let rows = d["rows"].as_array().cloned().unwrap_or_default();
    c.check_d(
        "D1 저장소 프로젝트의 살아 있는 지식 노트 중 30일 넘게 안 고친 것만 센다(취소한 것, 지식 아닌 것, 새것, 다른 프로젝트는 빼고)",
        st == 200 && d["old_knowledge"] == 1,
        &d,
    );
    c.check_d(
        "D2 칸 채우기 노트(daily:)의 본문 변경만 오늘 줄에 센다. 본문 아닌 변경과 다른 노트는 빼고, 빈 날도 0 으로 7줄",
        d["days"] == 7 && rows.len() == 7 && rows[0]["fills"] == 2 && rows[1..].iter().all(|r| r["fills"] == 0),
        &d,
    );
    c.check_d(
        "D4 긴 노트 덮어쓰기 거절을 그날 줄에 센다(다른 거절은 빼고)",
        rows.len() == 7 && rows[0]["cuts"] == 2 && rows[1]["cuts"] == 1 && rows[2..].iter().all(|r| r["cuts"] == 0),
        &d,
    );
    let (st30, d30) = api.get("/drift?days=30");
    let (st_bad, _) = api.get("/drift?days=abc");
    c.check_d(
        "D3 days 는 숫자, 30 까지",
        st30 == 200 && d30["rows"].as_array().map(Vec::len) == Some(30) && st_bad == 400,
        format!("{st30} {st_bad}"),
    );

    // 띠에서 누를 목록(D-7960): 센 것과 같은 노트, 번호·제목·판·마지막으로 고친 날
    let list = d["old_notes"].as_array().cloned().unwrap_or_default();
    c.check_d(
        "D5 old_notes 는 센 노트 그대로 번호, 제목, 판, 마지막 날을 준다",
        list.len() == 1
            && list[0]["id"] == stale["id"]
            && list[0]["title"] == "낡은 지식"
            && list[0]["version"] == 1
            && list[0]["last"] == "2026-01-10",
        &d,
    );
    // 「아직 맞음」: 지금 제목 그대로를 보내 바뀌는 칸 없이 원문 한 줄만 남기는 저장(화면이 주인 토큰으로 보내는 것과 같은 모양).
    // 빈 changes 는 거절되니 같은 값을 보낸다. 본문은 그대로, 판만 오르고 목록에서 빠진다
    let (st, got) = api.put(
        "/item",
        &json!({"actor": "user", "id": stale["id"], "expected_version": 1, "changes": {"title": "낡은 지식"},
            "source_key": "dashboard:ok-1", "said_by": "user", "text": "아직 맞음"}),
    );
    let (_, after) = api.get("/drift");
    c.check_d(
        "D6 아직 맞음 뒤에는 판만 하나 오르고 본문은 그대로, 낡은 수와 목록에서 빠진다",
        st == 200
            && got["item"]["version"] == 2
            && got["item"]["body"] == "처음 글"
            && after["old_knowledge"] == 0
            && after["old_notes"] == json!([]),
        format!("{got} {after}"),
    );
}
