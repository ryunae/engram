//! 저장소 `bin/engram-audit-daily` 의 두 띠 길(찾기 품질 `find_eval`, 운영 화면 길이 `screen_length`)을 가짜 운영 폴더로 돌린다.
//! 운영 폴더 모양(`bin/`, `state/`, `current/`)을 임시 폴더에 만들고, `current/engram-cli`·`current/screen-length` 자리에 가짜 명령을 둔다.
//! 체크아웃 인자는 origin 이 없는 빈 git 저장소라 두 길 뒤의 권고 점검은 `git fetch` 에서 멈춘다(네트워크·cargo·gh 에 닿지 않는다).
//! 실제 운영 state·API·상태 화면에는 닿지 않는다.
//! 체크아웃 자리 검사(맥이 막는 폴더 안이면 건드리지 않고 실패)와 작성자 검사도 본다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use engram_core::json::Value;
use engram_core::py::as_json;
use engram_testkit::{Checks, Tmp};

fn put(path: &Path, body: &str, exec: bool) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    if exec {
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// `engram-cli find-eval --json` 이 찍는 그 `as_json` 으로 만든다. 줄 모양이 바뀌면 스크립트가 못 읽으므로 이 시험이 실패한다.
fn eval_out(recall: f64, n: i128, missed: usize) -> String {
    let miss = Value::dict([("q", Value::Str("질의".into())), ("want", Value::List(vec![Value::int(1)])), ("got", Value::List(vec![]))]);
    as_json(&Value::dict([
        ("n", Value::int(n)),
        ("recall_at_5", Value::Float(recall)),
        ("mean_ms", Value::int(12)),
        ("p95_ms", Value::int(30)),
        ("misses", Value::List(vec![miss; missed])),
    ]))
}

struct World {
    ops: Tmp,
}

impl World {
    fn new() -> World {
        let ops = Tmp::new("audit-daily-test");
        let d = ops.path().display();
        put(
            &ops.join("bin/engram-audit-daily"),
            &fs::read_to_string(format!("{}/bin/engram-audit-daily", engram_ops::root())).unwrap(),
            true,
        );
        put(&ops.join("state/find-eval.json"), "[]", false);
        // 가짜 명령: fake/<이름>.out 을 찍고 fake/<이름>.rc 로 끝난다
        for name in ["engram-cli", "screen-length"] {
            put(
                &ops.join(format!("current/{name}")),
                &format!(
                    "#!/bin/sh\necho \"$*\" >> '{d}/fake/{name}.log'\ncat '{d}/fake/{name}.out'\nexit \"$(cat '{d}/fake/{name}.rc')\"\n"
                ),
                true,
            );
        }
        let repo = ops.join("repo");
        fs::create_dir(&repo).unwrap();
        assert!(Command::new("git").args(["init", "-q"]).current_dir(&repo).status().unwrap().success());
        World { ops }
    }

    fn fake(&self, name: &str, out: &str, rc: i32) {
        put(&self.ops.join(format!("fake/{name}.out")), out, false);
        put(&self.ops.join(format!("fake/{name}.rc")), &rc.to_string(), false);
    }

    /// 한 번 돌려 이번에 로그에 늘어난 글을 준다.
    fn run(&self) -> String {
        let before = self.log().len();
        self.run_at("repo");
        self.log()[before..].to_owned()
    }

    /// 체크아웃 인자를 `$HOME/<rel>` 로 돌려 (종료 코드, 표준 오류)를 준다.
    fn run_at(&self, rel: &str) -> (Option<i32>, String) {
        let out = Command::new("/bin/sh")
            .arg(self.ops.join("bin/engram-audit-daily"))
            .arg(self.ops.join(rel))
            .env_clear()
            .env("HOME", self.ops.path())
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    fn log(&self) -> String {
        let dir = self.ops.join("repo/target/audit-logs");
        fs::read_dir(dir).map(|rd| rd.flatten().map(|e| fs::read_to_string(e.path()).unwrap()).collect()).unwrap_or_default()
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.ops.join(rel)).unwrap_or_default()
    }

    /// 출처가 `src` 인 장애 기록 줄을 시각 없이 (종류, 글)로.
    fn incidents(&self, src: &str) -> Vec<String> {
        self.read("state/incidents.tsv")
            .lines()
            .filter_map(|l| l.split_once('\t').map(|x| x.1))
            .filter_map(|l| l.strip_prefix(&format!("{src}\t")).map(str::to_owned))
            .collect()
    }

    fn days(&self) -> Vec<String> {
        self.read("state/find-eval-days.tsv").lines().map(str::to_owned).collect()
    }
}

#[test]
fn engram_audit_daily_find_eval() {
    let mut t = Checks::new("test_engram_audit_daily_find_eval");
    let w = World::new();
    w.fake("screen-length", "{}", 0);
    let today = String::from_utf8(Command::new("date").env("TZ", "Asia/Seoul").arg("+%F").output().unwrap().stdout).unwrap();
    let today = today.trim();

    w.fake("engram-cli", &eval_out(0.95, 20, 1), 0);
    let log = w.run();
    t.check_d(
        "E1 0.9 이상 → 로그에 Recall@5, 첫 ok 는 장애 기록 없음",
        log.contains("찾기 품질 Recall@5 0.95") && w.incidents("find-eval").is_empty(),
        &log,
    );
    t.check_d(
        "E2 last-find-eval.json 에 그대로",
        w.read("state/last-find-eval.json").trim() == eval_out(0.95, 20, 1).trim(),
        w.read("state/last-find-eval.json"),
    );
    t.check_d(
        "E3 find-eval-days.tsv 에 머리 줄과 오늘 한 줄(날짜, recall, 질의 수, 놓친 수)",
        w.days() == ["날짜\trecall_at_5\t질의\t놓침".to_owned(), format!("{today}\t0.95\t20\t1")],
        format!("{:?}", w.days()),
    );
    let call = w.read("fake/engram-cli.log");
    t.check_d(
        "E4 질의 파일로 find-eval --json 을 부름",
        call.trim().starts_with("find-eval --json ") && call.trim().ends_with("state/find-eval.json"),
        &call,
    );

    w.fake("engram-cli", &eval_out(0.85, 20, 4), 0);
    w.run();
    t.check_d(
        "E5 0.9 밑 → fail 한 줄",
        w.incidents("find-eval") == ["fail\tRecall@5 0.85 < 0.9"],
        format!("{:?}", w.incidents("find-eval")),
    );
    t.check_d(
        "E6 같은 날 다시 → 오늘 줄을 바꿈(하루 한 줄)",
        w.days().len() == 2 && w.days()[1] == format!("{today}\t0.85\t20\t4"),
        format!("{:?}", w.days()),
    );

    w.fake("engram-cli", "", 1);
    w.run();
    let inc = w.incidents("find-eval");
    t.check_d("E7 못 잼(명령 실패) → fail 「잴 수 없음」", inc.last().map(String::as_str) == Some("fail\t잴 수 없음"), format!("{inc:?}"));
    t.check_d(
        "E8 못 잰 날은 날마다 줄·last-find-eval.json 을 안 건드림",
        w.days()[1] == format!("{today}\t0.85\t20\t4") && w.read("state/last-find-eval.json").contains("0.85"),
        format!("{:?}", w.days()),
    );

    // 지난 날 줄은 남고 오늘 줄만 바뀐다
    let old = "날짜\trecall_at_5\t질의\t놓침\n2026-01-01\t0.97\t18\t0\n";
    fs::write(w.ops.join("state/find-eval-days.tsv"), old).unwrap();
    w.fake("engram-cli", &eval_out(0.9, 21, 2), 0);
    w.run();
    let inc = w.incidents("find-eval");
    t.check_d("E9 딱 0.9 → ok(직전 fail 뒤라 한 줄)", inc.last().map(String::as_str) == Some("ok\tRecall@5 0.9"), format!("{inc:?}"));
    t.check_d(
        "E10 지난 날 줄은 남고 오늘 줄이 붙음",
        w.days().len() == 3 && w.days()[1] == "2026-01-01\t0.97\t18\t0" && w.days()[2] == format!("{today}\t0.9\t21\t2"),
        format!("{:?}", w.days()),
    );

    w.fake("engram-cli", &eval_out(0.0, 5, 5), 0);
    w.run();
    let inc = w.incidents("find-eval");
    t.check_d("E11 0 → fail", inc.last().map(String::as_str) == Some("fail\tRecall@5 0.0 < 0.9"), format!("{inc:?}"));

    // 질의 파일이 없으면 건너뛴다
    fs::remove_file(w.ops.join("state/find-eval.json")).unwrap();
    let calls = w.read("fake/engram-cli.log").lines().count();
    let log = w.run();
    t.check_d(
        "E12 질의 파일 없음 → 안 부르고 로그에도 없음",
        w.read("fake/engram-cli.log").lines().count() == calls && !log.contains("찾기 품질"),
        &log,
    );
}

#[test]
fn engram_audit_daily_screen_length() {
    let mut t = Checks::new("test_engram_audit_daily_screen_length");
    let w = World::new();
    fs::remove_file(w.ops.join("state/find-eval.json")).unwrap(); // 찾기 품질 길은 건너뛴다
    let last = w.ops.join("state/last-screen-length.json");
    let calls = || w.read("fake/screen-length.log").lines().count();

    w.fake("screen-length", "{\n  \"over\": [\n    \"/a\",\n    \"/b\"\n  ]\n}", 1);
    let log = w.run();
    t.check_d(
        "S1 rc 1 → fail 「8 화면 넘음: /a,/b」, 파일 남김",
        w.incidents("screen-length") == ["fail\t8 화면 넘음: /a,/b"] && last.exists(),
        &log,
    );

    w.fake("screen-length", "{}", 0);
    let n = calls();
    let log = w.run();
    t.check_d("S2 파일이 7일 안 됨 → 건너뜀(안 부름, 로그 없음)", calls() == n && !log.contains("화면 길이"), &log);

    assert!(Command::new("touch").arg("-t").arg("202001010000").arg(&last).status().unwrap().success());
    w.run();
    t.check_d(
        "S3 파일이 7일 넘음 → 다시 잼, rc 0 → ok",
        calls() == n + 1 && w.incidents("screen-length").last().map(String::as_str) == Some("ok\t모두 8 화면 이하"),
        format!("{:?}", w.incidents("screen-length")),
    );
    t.check("S4 rc 0 → 파일이 새 결과로", w.read("state/last-screen-length.json").trim() == "{}");

    fs::remove_file(&last).unwrap();
    w.fake("screen-length", "{}", 3);
    w.run();
    t.check_d(
        "S5 rc 3 → fail 「못 연 화면 있음」, 파일 남김",
        w.incidents("screen-length").last().map(String::as_str) == Some("fail\t못 연 화면 있음(state/last-screen-length.json)")
            && last.exists(),
        format!("{:?}", w.incidents("screen-length")),
    );

    fs::remove_file(&last).unwrap();
    w.fake("screen-length", "", 2);
    w.run();
    t.check_d(
        "S6 rc 2 → fail 「잴 수 없음 rc=2」, 파일 안 남김(다음 날 다시 잼)",
        w.incidents("screen-length").last().map(String::as_str) == Some("fail\t잴 수 없음 rc=2") && !last.exists(),
        format!("{:?}", w.incidents("screen-length")),
    );
    let n = calls();
    w.run();
    t.check("S7 못 잰 다음 실행은 건너뛰지 않음", calls() == n + 1);

    fs::remove_file(w.ops.join("current/screen-length")).unwrap();
    w.run();
    let inc = w.incidents("screen-length");
    t.check_d("S8 실행 파일 없음 → fail 「잴 수 없음」", inc.last().is_some_and(|l| l == "fail\t잴 수 없음 rc=127"), format!("{inc:?}"));
}

/// launchd 작업이 `~/Documents` 안 체크아웃을 건드리면 맥이 허락 창을 띄우고 git 이 멈춘다(12/19). 그런 자리는 건드리기 전에 실패로 끝난다.
#[test]
fn engram_audit_daily_checkout_place() {
    let mut t = Checks::new("test_engram_audit_daily_checkout_place");
    let w = World::new();
    w.fake("engram-cli", &eval_out(0.95, 20, 0), 0);
    w.fake("screen-length", "{}", 0);
    for (i, dir) in ["Documents", "Desktop", "Downloads"].into_iter().enumerate() {
        let rel = format!("{dir}/Dev/repo");
        fs::create_dir_all(w.ops.join(&rel)).unwrap();
        assert!(Command::new("git").args(["init", "-q"]).current_dir(w.ops.join(&rel)).status().unwrap().success());
        let (code, err) = w.run_at(&rel);
        t.check_d(&format!("P{} ~/{dir} 안 → 종료 1, 표준 오류에 까닭", i + 1), code == Some(1) && err.contains("막는 폴더"), &err);
        t.check(&format!("P{} 그 체크아웃에 아무것도 안 만듦", i + 1), !w.ops.join(&rel).join("target").exists());
    }
    t.check_d(
        "P4 장애 기록(audit)은 같은 글 한 줄, 다른 길(찾기 품질·화면 길이)은 안 돎",
        w.incidents("audit") == ["fail\t체크아웃이 Documents·Desktop·Downloads 안(밖의 사본으로 바꿀 것)"]
            && w.read("fake/engram-cli.log").is_empty(),
        format!("{:?}", w.incidents("audit")),
    );

    let log = w.run();
    t.check_d(
        "P5 밖의 체크아웃인데 작성자가 없음 → 권고 점검 앞에서 실패, 로그에 까닭",
        log.contains("의존성 권고 점검")
            && log.contains("noreply 주소가 아닙니다")
            && w.incidents("audit").last().is_some_and(|l| l.starts_with("fail\t실패 rc=1")),
        &log,
    );
    let git = |args: &[&str]| assert!(Command::new("git").args(args).current_dir(w.ops.join("repo")).status().unwrap().success());
    git(&["config", "user.email", "me@example.com"]);
    t.check("P6 작성자가 noreply 가 아님 → 같은 실패", w.run().contains("noreply 주소가 아닙니다"));
    git(&["config", "user.email", "1+me@users.noreply.github.com"]);
    let log = w.run();
    t.check_d("P7 noreply 작성자 → 작성자 검사를 지남", log.contains("의존성 권고 점검") && !log.contains("noreply 주소가 아닙니다"), &log);
}
