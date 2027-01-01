//! 일정 미리보기와 외부 달력 읽기. 미리보기는 `engram-calendar` 실행 파일을 가짜 API 서버에 붙여 본다. HOME 과 설정은 임시 폴더다.
//! 읽기(`pull`)는 맥의 달력을 부르지 않는다(읽기 도구가 낼 JSON 을 준다).

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use engram_testkit::fake::{Fake, Reply, Req};
use engram_testkit::time::Dt;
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

/// 읽기 도구(`read --start D --end D --json`)가 내는 모양.
fn read_json(events: Value) -> String {
    json!({"timezone": "Asia/Seoul", "count": events.as_array().unwrap().len(), "events": events}).to_string()
}

fn timed(calendar: &str, id: &str, title: &str, start: &str, end: &str) -> Value {
    json!({"calendar": calendar, "title": title, "all_day": false, "id": id, "recurring": false,
           "start": format!("{start}+09:00"), "end": format!("{end}+09:00"), "location": "비밀 장소", "notes": "비밀 메모"})
}

struct Pull {
    tmp: Tmp,
}

impl Pull {
    fn new() -> Pull {
        let tmp = Tmp::new("calendar-pull");
        std::fs::create_dir(tmp.join("state")).unwrap();
        std::fs::write(tmp.join("engram.toml"), format!("[paths]\nstate_dir = \"{}\"\n", tmp.join("state").display())).unwrap();
        Pull { tmp }
    }

    /// `engram-calendar pull <args>` 에 `input` 을 표준 입력으로 준다. (rc, 요약, 표준 오류)
    fn run(&self, args: &[&str], input: &str) -> (i32, Value, String) {
        let mut p = Command::new(env!("CARGO_BIN_EXE_engram-calendar"))
            .arg("pull")
            .args(args)
            .env("HOME", self.tmp.path())
            .env("ENGRAM_CONFIG", self.tmp.join("engram.toml"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // 표준 입력을 읽지 않고 끝나는 실행도 있다(읽기 도구를 띄울 때)
        let _ = std::io::Write::write_all(&mut p.stdin.take().unwrap(), input.as_bytes());
        let o = p.wait_with_output().unwrap();
        let sum = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null);
        (o.status.code().unwrap_or(-1), sum, String::from_utf8_lossy(&o.stderr).into_owned())
    }

    fn path(&self) -> PathBuf {
        self.tmp.join("state").join("calendar.json")
    }

    fn file(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.path()).unwrap()).unwrap()
    }
}

fn counts(sum: &Value) -> [i64; 5] {
    ["read", "shown", "skipped", "own", "failed"].map(|k| sum[k].as_i64().unwrap_or(-1))
}

#[test]
fn test_pull() {
    let w = Pull::new();
    let first = json!([
        timed("iCloud/개인", "A", "치과", "2026-12-21T15:00:00", "2026-12-21T16:00:00"),
        {"calendar": format!("me{}gmail.com/개인", '@'), "title": "여행", "all_day": true, "id": "B", "start": "2026-12-24", "end": "2026-12-26"},
        {"calendar": "iCloud/가족", "title": "생신", "all_day": true, "id": "C", "start": "2026-12-28", "end": "2026-12-28"},
        // 길이가 없는 일정, 밤을 넘기는 일정, 자정에 끝나는 일정
        timed("iCloud/개인", "D", "알림", "2026-12-23T09:00:00", "2026-12-23T09:00:00"),
        timed("iCloud/개인", "E", "밤샘", "2026-12-30T23:00:00", "2026-12-31T01:00:00"),
        timed("iCloud/개인", "F", "송년회", "2026-12-31T20:00:00", "2027-01-01T00:00:00"),
        timed("네이버/내 캘린더", "G", "겹치는 일정", "2026-12-21T15:00:00", "2026-12-21T16:00:00"),
        // Engram 이 낸 구독 일정이 맥의 달력을 돌아 다시 온 것
        timed("구독/Engram", "SUB:engram-7-20261102@engram", "되돌아온 일정", "2026-12-21T10:00:00", "2026-12-21T11:00:00"),
    ]);
    let (rc, sum, err) = w.run(&["--skip", "네이버", "--skip", "공휴일"], &read_json(first));
    assert_eq!((rc, counts(&sum)), (0, [8, 6, 1, 1, 0]), "{err}");
    assert_eq!(sum["calendars"], json!({"가족": 1, "개인 | 구글": 1, "개인 | 아이클라우드": 4}));

    let got = w.file();
    assert_eq!(got["calendars"], json!(["가족", "개인 | 구글", "개인 | 아이클라우드"]));
    assert_eq!(got["timezone"], json!("Asia/Seoul"));
    assert!(got["read_at"].as_str().unwrap().ends_with("+09:00"));
    let row = |i: usize| ["title", "calendar", "day", "end_day", "starts_at", "ends_at"].map(|k| got["events"][i][k].clone());
    let want = |t: &str, c: &str, rest: [Value; 4]| {
        let [a, b, x, y] = rest;
        [json!(t), json!(c), a, b, x, y]
    };
    let none = || Value::Null;
    let mine = "개인 | 아이클라우드";
    assert_eq!(row(0), want("치과", mine, [json!("2026-12-21"), none(), json!("15:00:00"), json!("16:00:00")]));
    assert_eq!(row(1), want("여행", "개인 | 구글", [json!("2026-12-24"), json!("2026-12-26"), none(), none()]));
    assert_eq!(row(2), want("생신", "가족", [json!("2026-12-28"), none(), none(), none()]));
    assert_eq!(row(3), want("알림", mine, [json!("2026-12-23"), none(), json!("09:00:00"), none()]));
    assert_eq!(row(4), want("밤샘", mine, [json!("2026-12-30"), json!("2026-12-31"), json!("23:00:00"), json!("01:00:00")]));
    assert_eq!(row(5), want("송년회", mine, [json!("2026-12-31"), none(), json!("20:00:00"), json!("24:00:00")]));
    // 메일 주소, 장소, 메모는 파일에 남지 않고, 파일은 주인만 읽는다
    let text = std::fs::read_to_string(w.path()).unwrap();
    assert!(!text.contains('@') && !text.contains("비밀"), "{text}");
    assert_eq!(std::fs::metadata(w.path()).unwrap().permissions().mode() & 0o777, 0o600);

    // 달력에서 지운 일정은 다음 읽기에 사라진다. 못 읽은 일정은 세고 나머지는 쓴다
    let more = json!([timed("iCloud/개인", "A", "치과", "2026-12-22T15:00:00", "2026-12-22T16:00:00"), {"title": "날짜 없는 일정"}]);
    let (rc, sum, err) = w.run(&[], &read_json(more.clone()));
    assert_eq!((rc, counts(&sum)), (1, [2, 1, 0, 0, 1]), "{err}");
    assert_eq!((w.file()["events"].as_array().unwrap().len(), w.file()["calendars"].clone()), (1, json!(["개인"])));

    // 같은 일정이 두 계정에 있으면 일정이 많은 달력 것만 한 번 보인다. 때나 제목이 다르면 둘 다, 한 달력 안의 것은 그대로
    let twice = json!([
        timed("Google/가족", "g1", "모임", "2026-12-21T15:00:00", "2026-12-21T16:00:00"),
        timed("iCloud/가족", "i1", "모임", "2026-12-21T15:00:00", "2026-12-21T16:00:00"),
        timed("iCloud/가족", "i2", "모임", "2026-12-22T15:00:00", "2026-12-22T16:00:00"),
        timed("iCloud/가족", "i3", "모임", "2026-12-22T15:00:00", "2026-12-22T16:00:00"),
        timed("Google/가족", "g2", "모임", "2026-12-23T15:00:00", "2026-12-23T16:00:00"),
        timed("Google/업무", "g3", "모임", "2026-12-22T15:00:00", "2026-12-22T16:00:00"),
    ]);
    let (rc, sum, err) = w.run(&[], &read_json(twice));
    assert_eq!((rc, counts(&sum), sum["same"].clone()), (0, [6, 4, 0, 0, 0], json!(2)), "{err}");
    assert_eq!(sum["calendars"], json!({"가족 | 구글": 1, "가족 | 아이클라우드": 3}));

    // 읽기 도구를 직접 띄운다: `<도구> read --start D --end D --json`
    let reader = w.tmp.join("reader");
    std::fs::write(w.tmp.join("out.json"), read_json(json!([]))).unwrap();
    std::fs::write(&reader, format!("#!/bin/sh\necho \"$*\" >'{0}/args'\ncat '{0}/out.json'\n", w.tmp.path().display())).unwrap();
    std::fs::set_permissions(&reader, std::fs::Permissions::from_mode(0o755)).unwrap();
    let today = Dt::now_kst();
    let (rc, sum, err) = w.run(&["--reader", &reader.to_string_lossy(), "--past", "7", "--days", "30"], "");
    assert_eq!((rc, counts(&sum)), (0, [0, 0, 0, 0, 0]), "{err}");
    let day = |n: i64| today.days(n).fmt("%Y-%m-%d");
    assert_eq!(std::fs::read_to_string(w.tmp.join("args")).unwrap().trim(), format!("read --start {} --end {} --json", day(-7), day(30)));

    // 읽기 도구가 실패하거나 JSON 이 아니면 앞의 파일을 그대로 둔다
    let before = std::fs::read(w.path()).unwrap();
    std::fs::write(&reader, "#!/bin/sh\necho '캘린더 권한 없음' >&2\nexit 2\n").unwrap();
    let (rc, _, err) = w.run(&["--reader", &reader.to_string_lossy()], "");
    assert!(rc == 1 && err.contains("캘린더 권한 없음"), "{rc} {err}");
    let (rc, _, err) = w.run(&[], "<html>");
    assert!(rc == 1 && err.contains("JSON"), "{rc} {err}");
    assert_eq!(std::fs::read(w.path()).unwrap(), before);
}
