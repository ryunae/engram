//! 모듈 끄기(`[modules] enabled`). 꺼진 모듈의 경로는 읽기·쓰기 모두 없는 경로(404 `no_route`)이고, 코어는 그대로다.

mod common;

use common::{start_api, strs};
use engram_testkit::db::{TestDb, base};
use engram_testkit::{Tmp, json};

#[test]
fn off_modules_answer_no_route() {
    let db = TestDb::migrated("modules_api");
    let tmp = Tmp::new("modules_api");
    let mut modules = toml::Table::new();
    modules.insert("enabled".into(), strs(&["work"]));
    let conf = common::conf(&tmp, "engram.toml", &[("modules", toml::Value::Table(modules))]);
    let host = base().primary_host().to_owned();
    let api = start_api(&conf, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);

    // 원고는 꺼졌다: 읽기도 쓰기도 없는 경로
    for path in ["/ms/books", "/ms/tree?id=1"] {
        let (st, body) = api.get(path);
        assert_eq!((st, body["error"].as_str()), (404, Some("no_route")), "{path}");
    }
    let (st, body) = api.post("/ms/add", &json!({}));
    assert_eq!((st, body["error"].as_str()), (404, Some("no_route")));
    // 작업판과 코어는 그대로
    assert_eq!(api.get("/work/overview").0, 200);
    assert_eq!(api.get("/today").0, 200);
    assert_eq!(api.get("/health").0, 200);
    drop(api);

    // 설정이 없으면 모두 켜진다
    let plain = common::conf(&tmp, "plain.toml", &[]);
    let api = start_api(&plain, &db.name, &[("ENGRAM_SELF_HOST", host.as_str())], None);
    assert_eq!(api.get("/ms/books").0, 200);
}
