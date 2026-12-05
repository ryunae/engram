//! 이름 변경 전과 후의 동작 핀. `unittest` 시험 하나가 `#[test]` 하나다.
//!
//! `self_host`, `main` 과 DB 없는 `App` 손잡이는 API 실행 파일(`engram`) 안이라
//! 실행 파일을 띄워 HTTP 로 본다. DB 를 부르면 터지는 자리는 빈 시험 DB(`rt_pin_*`)에 둔 가짜 `core.move_under` 다.
//! 수가 아닌 글을 돌려 API(`POST /parent`)가 예상 못 한 오류(500 internal)를 내게 한다.

mod common;

use std::process::Command;

use common::*;
use engram_core::json::Value as J;
use engram_core::pg::lit;
use engram_testkit::db::TestDb;
use engram_testkit::http::{Resp, request};
use engram_testkit::proc::{cargo_bin, free_port};
use engram_testkit::{Tmp, Value, json};

const FAKE_WRITE: &str = "create schema core; \
    create function core.move_under(text, integer, text, bigint, bigint) returns text language sql as $$ select 'boom' $$;";

/// DB 없는 `App` 손잡이 자리. 이름은 PinHost, 쓰기는 가짜 함수에 닿는다.
struct Pin {
    api: Api,
    log: std::path::PathBuf,
    _db: TestDb,
    _tmp: Tmp,
}

fn serve(allowed: &[&str]) -> Pin {
    let db = TestDb::empty("pin");
    db.run(FAKE_WRITE).unwrap();
    let tmp = Tmp::new("pin");
    let hosts = toml::Value::Array(allowed.iter().map(|h| toml::Value::String((*h).to_owned())).collect());
    let cfg = conf(&tmp, "pin.toml", None, &[("primary_host", toml::Value::String("PinHost".into())), ("engram_allowed_hosts", hosts)]);
    let log = tmp.join("api.log");
    let api = start_api(&cfg, Some(&db.name), &[("ENGRAM_SELF_HOST", "PinHost")], &log);
    Pin { api, log, _db: db, _tmp: tmp }
}

impl Pin {
    fn call(&self, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> Resp {
        request(self.api.port, method, path, body, headers)
    }

    /// `(상태, error)`.
    fn answer(&self, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> (u16, Value) {
        let r = self.call(method, path, body, headers);
        let err = serde_json::from_slice::<Value>(&r.body).ok().and_then(|v| v.get("error").cloned()).unwrap_or(Value::Null);
        (r.status, err)
    }
}

fn write_with(extra: Value) -> Vec<u8> {
    with(&json!({"actor": "mybot", "id": 1, "parent": 2}), extra).to_string().into_bytes()
}

#[test]
fn test_lit() {
    assert_eq!(lit(&J::Null).unwrap(), "null");
    assert_eq!(lit(&J::Bool(true)).unwrap(), "true");
    assert_eq!(lit(&J::Bool(false)).unwrap(), "false");
    assert_eq!(lit(&J::int(3)).unwrap(), "3");
    assert_eq!(lit(&J::List(vec![])).unwrap(), "array[]::text[]");
    let encoded = lit(&J::str("가")).unwrap();
    assert!(encoded.starts_with("convert_from(decode('"));
    assert!(encoded.contains("base64"));
    assert!(encoded.ends_with(", 'UTF8')"));
    assert!(lit(&J::List(vec![J::str("a")])).unwrap().contains("::text[]"));
}

#[test]
fn test_self_host_env() {
    let pin = serve(&[]);
    let log = std::fs::read_to_string(&pin.log).unwrap();
    assert!(log.contains("self_host=PinHost"), "{log}");
}

const PIN_CONFIG: &str = "primary_host = \"PinHost\"\nepoch = 1\nengram_url = \"{url}\"\n\n[db]\nhost = \"127.0.0.1\"\nport = 5432\n\
    name = \"rt_pin_none\"\nuser = \"knowledge_app\"\npassword_file = \"~/pin.pw\"\npg_bin = \"{pg_bin}\"\n\n[paths]\n\
    state_dir = \"~/engram/state\"\nbackup_dir = \"~/engram/backups\"\ntmp_dir = \"~/engram/tmp\"\n";

#[test]
fn test_load_config_expands_home() {
    let tmp = Tmp::new("pin-config");
    let path = tmp.join("engram.toml");
    std::fs::write(&path, PIN_CONFIG.replace("{url}", "http://127.0.0.1:8765").replace("{pg_bin}", "/opt/homebrew/opt/postgresql@18/bin"))
        .unwrap();
    let raw = engram_core::config::load_config(&path.to_string_lossy()).unwrap();
    assert_eq!(raw["primary_host"].as_str(), Some("PinHost"));
    assert_eq!(raw["epoch"].as_integer(), Some(1));
    let state = raw["paths"]["state_dir"].as_str().unwrap();
    assert_eq!(engram_core::expand(state), engram_core::home().unwrap().join("engram/state"));
}

#[test]
fn test_rejects_non_loopback() {
    let tmp = Tmp::new("pin-loopback");
    let path = tmp.join("engram.toml");
    std::fs::write(&path, PIN_CONFIG.replace("{url}", "http://10.0.0.8:8765").replace("{pg_bin}", "/bin")).unwrap();
    // 혹시 검사가 깨져도 운영 포트를 잡지 않게 빈 포트를 준다. 주소 검사는 engram_url 의 호스트를 본다
    let out = Command::new(cargo_bin("engram-api", "engram"))
        .args(["--config", &path.to_string_lossy(), "--port", &free_port().to_string()])
        .env_remove("ENGRAM_SELF_HOST")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{}", String::from_utf8_lossy(&out.stdout));
}

/// 잘못된 입력은 400, 예상 못 한 오류는 500. 응답 없이 끊기거나 멈추지 않는다.
#[test]
fn test_every_request_gets_answer() {
    let pin = serve(&[]);
    assert_eq!(pin.call("GET", "/item?id=abc", None, &[]).status, 400);
    assert_eq!(pin.call("POST", "/parent", Some(&write_with(json!({"id": {}}))), &[]).status, 400);
    assert_eq!(pin.call("POST", "/parent", Some(&write_with(json!({"parent": "2"}))), &[]).status, 400);
    assert_eq!(pin.call("POST", "/parent", Some(b"\xff"), &[]).status, 400);
    assert_eq!(pin.call("POST", "/parent", None, &[("Content-Length", "-1")]).status, 400);
    assert_eq!(pin.answer("POST", "/parent", Some(&write_with(json!({}))), &[]), (500, json!("internal")));
}

#[test]
fn test_refuses_other_sites() {
    let pin = serve(&["Box.example.ts.net"]);
    // 문을 지나면 400(id), 못 지나면 403
    let gate = |headers: &[(&str, &str)]| pin.answer("GET", "/item?id=abc", None, headers);
    let note = write_with(json!({}));
    assert_eq!(gate(&[("Host", "evil.example:8765")]), (403, json!("bad_host")));
    assert_eq!(gate(&[("Origin", "http://evil.example")]), (403, json!("bad_origin")));
    assert_eq!(gate(&[("Origin", "null")]), (403, json!("bad_origin")));
    assert_eq!(pin.answer("POST", "/parent", Some(&note), &[("Origin", "http://evil.example")]), (403, json!("bad_origin")));
    assert_eq!(gate(&[]).0, 400); // 봇·CLI·curl
    assert_eq!(gate(&[("Origin", "http://127.0.0.1:8766")]), (403, json!("bad_origin")));
    assert_eq!(
        pin.answer("POST", "/parent", Some(&note), &[("Origin", "http://127.0.0.1:5173"), ("Content-Type", "text/plain")]),
        (403, json!("bad_origin"))
    );
    assert_eq!(gate(&[("Host", "localhost:18765")]).0, 400); // 다른 포트(SSH 터널)
    assert_eq!(gate(&[("Host", "box.example.ts.net")]).0, 400); // engram_allowed_hosts
}
