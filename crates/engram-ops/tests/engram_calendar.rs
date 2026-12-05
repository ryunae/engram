//! 일정 미리보기. `engram-calendar` 실행 파일을 가짜 API 서버에 붙여 본다. HOME 과 설정은 임시 폴더다.

use std::process::Command;
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply, Req};
use engram_testkit::{Tmp, Value, json};

fn item(id: &str, kind: &str) -> Value {
    json!({"id": id.parse::<i64>().unwrap(), "kind": kind, "title": "치과", "day": "2026-10-30", "starts_at": "15:00:00",
           "ends_at": null, "end_day": "2026-11-01", "version": 1, "body": "비밀"})
}

struct World {
    root: Tmp,
    fake: Fake,
    calls: Arc<Mutex<Vec<Req>>>,
}

impl World {
    /// `kind` 항목을 주는 서버. `None` 이면 404 not_found.
    fn new(kind: Option<&'static str>) -> World {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        let fake = Fake::start(move |r: &Req| {
            seen.lock().unwrap().push(r.clone());
            let id = r.path.split_once("id=").map_or("0", |p| p.1).to_owned();
            Some(match kind {
                Some(k) => Reply::json(200, &item(&id, k)),
                None => Reply::json(404, &json!({"error": "not_found"})),
            })
        });
        let root = Tmp::new("calendar-test");
        std::fs::write(root.join("engram.toml"), format!("engram_url = \"{}\"\n", fake.url())).unwrap();
        World { root, fake, calls }
    }

    /// `main(argv)`. (rc, 표준 출력)
    fn main(&self, argv: &[&str]) -> (i32, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_engram-calendar"))
            .args(argv)
            .env("HOME", self.root.path())
            .env("ENGRAM_CONFIG", self.root.join("engram.toml"))
            .output()
            .unwrap();
        let _ = &self.fake;
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned())
    }

    fn reason(&self, argv: &[&str]) -> String {
        let (rc, out) = self.main(argv);
        assert_eq!(rc, 0, "{argv:?}");
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["held"], json!(true));
        v["reason"].as_str().unwrap().to_owned()
    }

    fn calls(&self) -> Vec<Req> {
        self.calls.lock().unwrap().clone()
    }
}

#[test]
fn test_reasons() {
    let w = World::new(Some("event"));
    assert_eq!(w.reason(&["preview", "--id", "7", "--action", "create"]), "unconfirmed");
    assert_eq!(w.reason(&["preview", "--id", "7", "--action", "create", "--family"]), "needs_confirm");
    assert_eq!(w.reason(&["preview", "--id", "7", "--id", "8", "--action", "create"]), "needs_confirm");
    assert_eq!(w.reason(&["preview", "--id", "7", "--action", "edit"]), "needs_confirm");
    assert_eq!(w.reason(&["preview", "--id", "7", "--action", "delete"]), "needs_confirm");
    assert_eq!(w.reason(&["preview", "--id", "7", "--provider", "google", "--action", "create"]), "refused");
    // 실행 파일에서는 --id 가 꼭 있어야 해서 빈 목록이 hold 까지 못 온다(argparse 오류 2, 서버 안 부름)
    let before = w.calls().len();
    assert_eq!(w.main(&["preview", "--action", "create"]).0, 2);
    assert_eq!(w.calls().len(), before);
    let task = World::new(Some("task"));
    assert_eq!(task.reason(&["preview", "--id", "7", "--action", "create"]), "refused");
}

#[test]
fn test_get_only() {
    let w = World::new(Some("event"));
    let (rc, out) = w.main(&["preview", "--id", "7", "--action", "create"]);
    let out: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(rc, 0);
    let calls: Vec<(String, String, bool)> = w.calls().iter().map(|r| (r.method.clone(), r.path.clone(), r.body.is_empty())).collect();
    assert_eq!(calls, [("GET".to_owned(), "/item?id=7".to_owned(), true)]);
    assert_eq!(out["reason"], json!("unconfirmed"));
    assert_eq!(out["held"], json!(true));
    assert!(out["items"][0].get("body").is_none());
    assert_eq!(out["items"][0]["starts_at"], json!("15:00:00"));
    // 여러 날 일정의 끝 날짜도 미리보기에 보인다
    assert_eq!(out["items"][0]["end_day"], json!("2026-11-01"));
}

#[test]
fn test_missing_item_writes_nothing() {
    let w = World::new(None);
    let (rc, _) = w.main(&["preview", "--id", "9", "--action", "create"]);
    assert_eq!(rc, 2);
    assert!(w.calls().iter().all(|r| r.method == "GET"));
}
