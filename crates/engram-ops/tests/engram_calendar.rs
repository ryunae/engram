//! 일정 미리보기와 캘린더 읽기. 미리보기는 `engram-calendar` 실행 파일을 가짜 API 서버에 붙여 본다. HOME 과 설정은 임시 폴더다.
//! 읽기(`import`)는 시험 DB(`rt_`)에 진짜 API 를 빈 포트로 띄워 끝까지 본다. 맥 캘린더는 부르지 않는다(읽기 도구가 낼 JSON 을 준다).

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use common::{conf, start_api};
use engram_testkit::db::{TestDb, base};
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

/// 읽기 도구(`read --days N --json`)가 내는 모양.
fn read_json(events: Value) -> String {
    json!({"timezone": "Asia/Seoul", "range": ["2026-12-19", "2027-01-17"], "count": events.as_array().unwrap().len(), "events": events})
        .to_string()
}

fn timed(id: &str, title: &str, start: &str, end: &str) -> Value {
    json!({"calendar": "iCloud/개인", "title": title, "all_day": false, "id": id, "recurring": false,
           "start": format!("{start}+09:00"), "end": format!("{end}+09:00")})
}

struct Import {
    db: TestDb,
    tmp: Tmp,
    conf: PathBuf,
    _api: common::Api,
}

impl Import {
    fn new() -> Import {
        let db = TestDb::migrated("calendar");
        let tmp = Tmp::new("calendar-import");
        let host = base().primary_host().to_owned();
        let api =
            start_api(&conf(&tmp, "api.toml", None, &[]), Some(&db.name), &[("ENGRAM_SELF_HOST", host.as_str())], &tmp.join("api.log"));
        let over = [
            ("db.name", toml::Value::String(db.name.clone())),
            ("engram_url", toml::Value::String(format!("http://127.0.0.1:{}", api.port))),
            ("token_dir", toml::Value::String(tmp.join("no-tokens").to_string_lossy().into_owned())),
        ];
        let conf = conf(&tmp, "tool.toml", None, &over);
        Import { db, tmp, conf, _api: api }
    }

    /// `engram-calendar import <args>` 에 `input` 을 표준 입력으로 준다. (rc, 요약, 표준 오류)
    fn run(&self, args: &[&str], input: &str) -> (i32, Value, String) {
        let mut p = Command::new(env!("CARGO_BIN_EXE_engram-calendar"))
            .args(["import", "--config", &self.conf.to_string_lossy()])
            .args(args)
            .env_remove("ENGRAM_TOKEN")
            .env_remove("ENGRAM_TOKEN_FILE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut p.stdin.take().unwrap(), input.as_bytes()).unwrap();
        let o = p.wait_with_output().unwrap();
        let sum = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null);
        (o.status.code().unwrap_or(-1), sum, String::from_utf8_lossy(&o.stderr).into_owned())
    }

    /// 출처 키로 넣은 일정의 지금 모습.
    fn item(&self, key: &str) -> Value {
        self.db.call(&format!(
            "select core.item(i.id) from core.documents d join core.items i on i.document_id = d.id where d.source_key = '{key}'"
        ))
    }

    fn events(&self) -> String {
        self.db.scalar("select count(*) from core.items where kind = 'event'").unwrap()
    }
}

fn counts(sum: &Value) -> [i64; 5] {
    ["created", "updated", "same", "own", "failed"].map(|k| sum[k].as_i64().unwrap_or(-1))
}

#[test]
fn test_import() {
    let w = Import::new();
    let host = base().primary_host();
    let first = json!([
        timed("CAL:A", "치과", "2026-12-21T15:00:00", "2026-12-21T16:00:00"),
        {"calendar": "iCloud/개인", "title": "여행", "all_day": true, "id": "CAL:B", "recurring": false, "start": "2026-12-24", "end": "2026-12-26"},
        {"calendar": "iCloud/개인", "title": "운동", "all_day": false, "id": "CAL:C", "recurring": true, "occurrence": "2026-12-22",
         "start": "2026-12-22T07:00:00+09:00", "end": "2026-12-22T08:00:00+09:00"},
        {"calendar": "iCloud/개인", "title": "운동", "all_day": false, "id": "CAL:C", "recurring": true, "occurrence": "2026-12-29",
         "start": "2026-12-29T07:00:00+09:00", "end": "2026-12-29T08:00:00+09:00"},
        timed("CAL:D", "알림", "2026-12-23T09:00:00", "2026-12-23T09:00:00"),
        timed("CAL:E", "밤샘", "2026-12-30T23:00:00", "2026-12-31T01:00:00"),
        // Engram 이 낸 구독 일정이 맥 캘린더를 돌아 다시 온 것
        timed("SUB:engram-7-20261102@engram", "되돌아온 일정", "2026-12-21T10:00:00", "2026-12-21T11:00:00"),
    ]);

    // 미리 보기는 아무것도 쓰지 않는다
    let (rc, sum, err) = w.run(&["--actor", "mybot", "--dry-run"], &read_json(first.clone()));
    assert_eq!((rc, counts(&sum), sum["dry_run"].clone()), (0, [6, 0, 0, 1, 0], json!(true)), "{err}");
    assert_eq!(w.events(), "0");

    let (rc, sum, err) = w.run(&["--actor", "mybot"], &read_json(first.clone()));
    assert_eq!((rc, counts(&sum), sum["read"].clone()), (0, [6, 0, 0, 1, 0], json!(7)), "{err}");
    assert_eq!(w.events(), "6");
    let a = w.item("calendar:CAL:A");
    assert_eq!(
        [&a["kind"], &a["title"], &a["day"], &a["end_day"], &a["starts_at"], &a["ends_at"], &a["tz"], &a["said_by"]],
        [
            &json!("event"),
            &json!("치과"),
            &json!("2026-12-21"),
            &Value::Null,
            &json!("15:00:00"),
            &json!("16:00:00"),
            &Value::Null,
            &json!("bot")
        ]
    );
    let b = w.item("calendar:CAL:B");
    assert_eq!(
        [&b["day"], &b["end_day"], &b["starts_at"], &b["ends_at"]],
        [&json!("2026-12-24"), &json!("2026-12-26"), &Value::Null, &Value::Null]
    );
    // 반복 일정은 회차마다 한 줄
    assert_eq!(w.item("calendar:CAL:C:2026-12-22")["day"], json!("2026-12-22"));
    assert_eq!(w.item("calendar:CAL:C:2026-12-29")["day"], json!("2026-12-29"));
    // 길이가 없는 일정은 끝을 비운다. 자정을 넘기면 끝 날짜가 붙는다
    assert_eq!(w.item("calendar:CAL:D")["ends_at"], Value::Null);
    let e = w.item("calendar:CAL:E");
    assert_eq!([&e["end_day"], &e["ends_at"]], [&json!("2026-12-31"), &json!("01:00:00")]);

    // 같은 것을 다시 읽으면 만들지도 고치지도 않는다
    let (rc, sum, err) = w.run(&["--actor", "mybot"], &read_json(first.clone()));
    assert_eq!((rc, counts(&sum)), (0, [0, 0, 6, 1, 0]), "{err}");
    assert_eq!((w.events(), w.item("calendar:CAL:A")["version"].clone()), ("6".to_owned(), json!(1)));

    // Engram 에서 붙인 본문은 캘린더가 바뀌어도 남는다. 바뀐 칸만 고친다
    let id = a["id"].as_i64().unwrap();
    w.db.call(&format!(
        "select core.update_item('{host}', {}, 'user', {id}, 1, '{{\"body\": \"진료 뒤 약국\"}}'::jsonb, null, null, null)",
        base().epoch()
    ));
    let mut second = first.clone();
    second[0] = timed("CAL:A", "치과 정기검진", "2026-12-22T10:30:00", "2026-12-22T11:00:00");
    let (rc, sum, err) = w.run(&["--actor", "mybot", "--dry-run"], &read_json(second.clone()));
    assert_eq!((rc, counts(&sum)), (0, [0, 1, 5, 1, 0]), "{err}");
    assert_eq!(w.item("calendar:CAL:A")["title"], json!("치과"), "미리 보기는 고치지 않는다");
    let (rc, sum, err) = w.run(&["--actor", "mybot"], &read_json(second.clone()));
    assert_eq!((rc, counts(&sum)), (0, [0, 1, 5, 1, 0]), "{err}");
    let a = w.item("calendar:CAL:A");
    assert_eq!(
        [&a["id"], &a["title"], &a["day"], &a["starts_at"], &a["ends_at"], &a["body"], &a["version"]],
        [
            &json!(id),
            &json!("치과 정기검진"),
            &json!("2026-12-22"),
            &json!("10:30:00"),
            &json!("11:00:00"),
            &json!("진료 뒤 약국"),
            &json!(3)
        ]
    );
    assert_eq!(w.events(), "6");

    // Engram 에서 지운 일정은 원문까지 지워진다. 캘린더에 남아 있으면 다음 읽기에 다시 생긴다
    let d = w.item("calendar:CAL:D")["id"].as_i64().unwrap();
    w.db.call(&format!("select core.purge_item('{host}', {}, 'user', {d}, false, 0, '시험 정리', true)", base().epoch()));
    assert_eq!(w.events(), "5");
    let (rc, sum, err) = w.run(&["--actor", "mybot"], &read_json(second.clone()));
    assert_eq!((rc, counts(&sum), w.events()), (0, [1, 0, 5, 1, 0], "6".to_owned()), "{err}");

    // 거절된 일정은 실패로 세고 다음으로 간다. 없는 영역은 만들지 않는다
    let more = json!([timed("CAL:F", "새 일정", "2027-01-05T10:00:00", "2027-01-05T11:00:00"), {"title": "id 없는 일정"}]);
    let (rc, sum, err) = w.run(&["--actor", "mybot", "--area", "없는영역"], &read_json(more.clone()));
    assert_eq!((rc, counts(&sum), w.events()), (1, [0, 0, 0, 0, 2], "6".to_owned()), "{err}");
    assert!(err.contains("unknown_area") && err.contains("id 가 없음"), "{err}");

    // 읽기 도구를 직접 띄운다: `<도구> read --days N --json`
    let reader = w.tmp.join("reader");
    let body = read_json(json!([more[0].clone()]));
    std::fs::write(w.tmp.join("out.json"), &body).unwrap();
    std::fs::write(&reader, format!("#!/bin/sh\necho \"$*\" >'{0}/args'\ncat '{0}/out.json'\n", w.tmp.path().display())).unwrap();
    std::fs::set_permissions(&reader, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (rc, sum, err) = w.run(&["--actor", "mybot", "--reader", &reader.to_string_lossy(), "--days", "7"], "");
    assert_eq!((rc, counts(&sum), w.events()), (0, [1, 0, 0, 0, 0], "7".to_owned()), "{err}");
    assert_eq!(std::fs::read_to_string(w.tmp.join("args")).unwrap().trim(), "read --days 7 --json");

    // 읽기 도구가 실패하거나 JSON 이 아니면 아무것도 쓰지 않고 끝난다
    std::fs::write(&reader, "#!/bin/sh\necho '캘린더 권한 없음' >&2\nexit 2\n").unwrap();
    let (rc, _, err) = w.run(&["--actor", "mybot", "--reader", &reader.to_string_lossy()], "");
    assert!(rc == 1 && err.contains("캘린더 권한 없음"), "{rc} {err}");
    let (rc, _, err) = w.run(&["--actor", "mybot"], "<html>");
    assert!(rc == 1 && err.contains("JSON"), "{rc} {err}");
    assert_eq!(w.events(), "7");
}
