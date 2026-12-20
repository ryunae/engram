//! 저장소 `bin/engram-remind.sh` 를 가짜 HOME·가짜 `engram-cli`(`today --only open,events --json` 에만 정해 둔 답을 낸다)·가짜 알림 명령으로 돌린다.
//! 곧 시작하는 것과 오늘 마감을 때맞춰 한 번씩만 알리는지, `민감` 글의 제목을 내지 않는지, 알릴 것이 없으면 파일을 안 건드리는지 본다.
//! 실제 API·DB·화면 알림에는 닿지 않는다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use engram_testkit::{Checks, Tmp};

const TODAY: &str = r#"{"date": "2026-01-02",
 "open": [{"id": 1, "kind": "task", "day": "2026-01-02", "title": "우유 \"사기\"", "tags": [], "starts_at": null},
          {"id": 2, "kind": "task", "day": "2026-01-01", "title": "밀린 것", "tags": [], "starts_at": null},
          {"id": 3, "kind": "task", "day": "2026-01-02", "title": "숨길 일", "tags": ["민감"], "starts_at": null}],
 "events": [{"id": 4, "kind": "event", "day": "2026-01-02", "title": "회의", "tags": [], "starts_at": "11:30:00"},
            {"id": 5, "kind": "event", "day": "2026-01-02", "title": "숨길 일정", "tags": ["업무", "민감"], "starts_at": "11:35:00"},
            {"id": 6, "kind": "event", "day": "2026-01-02", "title": "종일", "tags": [], "starts_at": null}]}"#;

fn put(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

struct World {
    home: Tmp,
}

impl World {
    fn new() -> World {
        let home = Tmp::new("engram-remind-test");
        put(
            &home.join("engram/current/engram-cli"),
            "#!/bin/sh\n[ \"$*\" = 'today --only open,events --json' ] && cat \"$HOME/today.json\"\n",
        );
        put(&home.join("notify"), "#!/bin/sh\nprintf '%s|%s\\n' \"$1\" \"$2\" >> \"$HOME/notify.log\"\n");
        fs::write(home.join("today.json"), TODAY).unwrap();
        World { home }
    }

    /// 그 시각(HH:MM)에 한 번 돌린다.
    fn at(&self, now: &str, extra: &[(&str, &str)]) -> i32 {
        self.run(now, extra).0
    }

    /// [`World::at`] 과 같되 표준 오류도 준다.
    fn run(&self, now: &str, extra: &[(&str, &str)]) -> (i32, String) {
        let mut cmd = Command::new("/bin/bash");
        cmd.arg(format!("{}/bin/engram-remind.sh", engram_ops::root()))
            .env_clear()
            .env("HOME", self.home.path())
            .env("PATH", "/usr/bin:/bin")
            .env("REMIND_NOW", now)
            .env("REMIND_NOTIFY_CMD", self.home.join("notify"));
        let out = cmd.envs(extra.iter().copied()).output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    fn sent(&self) -> Vec<String> {
        fs::read_to_string(self.home.join("notify.log")).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    fn state(&self) -> String {
        fs::read_to_string(self.home.join("engram/state/remind-sent.txt")).unwrap_or_default()
    }
}

#[test]
fn engram_remind() {
    let mut t = Checks::new("test_engram_remind");
    let w = World::new();

    let rc = w.at("08:59", &[]);
    t.check_d(
        "R1 아침 시각 전이고 곧 시작하는 것도 없으면 알리지 않고 상태 폴더도 만들지 않는다",
        rc == 0 && w.sent().is_empty() && !w.home.join("engram/state").exists(),
        format!("rc={rc} {:?}", w.sent()),
    );
    w.at("09:00", &[]);
    t.check_d(
        "R2 아침에 시각 없는 오늘 것을 한 줄로 묶는다. 밀린 것은 빼고, 민감 글은 수에만 넣고 제목은 뺀다",
        w.sent() == ["Engram 오늘 마감|할 일 2개, 일정 1개: 종일, 우유 \"사기\""],
        format!("{:?}", w.sent()),
    );
    w.at("09:01", &[]);
    w.at("11:19", &[]);
    t.check_d("R3 아침 알림은 하루 한 번이고, 시작 11분 전에는 아직 알리지 않는다", w.sent().len() == 1, format!("{:?}", w.sent()));
    w.at("11:20", &[]);
    w.at("11:21", &[]);
    t.check_d(
        "R4 시작 10분 전에 한 번만 알린다",
        w.sent().len() == 2 && w.sent()[1] == "Engram 곧 시작|11:30 회의",
        format!("{:?}", w.sent()),
    );
    w.at("11:26", &[]);
    t.check_d(
        "R5 민감 일정은 제목 대신 「일정 1개」",
        w.sent().len() == 3 && w.sent()[2] == "Engram 곧 시작|11:35 일정 1개" && !w.sent().concat().contains("숨길"),
        format!("{:?}", w.sent()),
    );
    t.check_d(
        "R6 보낸 것을 날짜·id·시각으로 적는다",
        w.state() == "2026-01-02 morning\n2026-01-02 4 11:30:00\n2026-01-02 5 11:35:00\n",
        w.state(),
    );

    // 시각이 바뀌면 다시 알리고, 날이 바뀌면 어제 줄을 버린다
    fs::write(w.home.join("today.json"), TODAY.replace("11:30:00", "11:40:00")).unwrap();
    w.at("11:32", &[]);
    t.check_d(
        "R7 시각을 옮긴 일정은 새 시각으로 다시 알린다",
        w.sent().last().is_some_and(|l| l == "Engram 곧 시작|11:40 회의"),
        format!("{:?}", w.sent()),
    );
    fs::write(w.home.join("today.json"), TODAY.replace("2026-01-02", "2026-01-03")).unwrap();
    w.at("09:30", &[]);
    t.check_d("R8 다음 날에는 그날 줄만 남는다", w.state() == "2026-01-03 morning\n", w.state());

    // 늦게 깬 맥, 때 바꾸기, 못 읽은 때
    let w = World::new();
    w.at("11:39", &[("REMIND_MORNING", "23:00")]);
    t.check_d(
        "R9 시작 뒤 10분 안이면 늦게라도 알리고, REMIND_MORNING 전에는 아침 알림이 없다",
        w.sent() == ["Engram 곧 시작|11:30 회의", "Engram 곧 시작|11:35 일정 1개"],
        format!("{:?}", w.sent()),
    );
    let w = World::new();
    w.at("11:00", &[("REMIND_LEAD", "30"), ("REMIND_MORNING", "23:00")]);
    t.check_d("R10 REMIND_LEAD 로 몇 분 전인지 바꾼다", w.sent() == ["Engram 곧 시작|11:30 회의"], format!("{:?}", w.sent()));
    // 못 한 때: API 에 안 닿은 것만 조용히 넘기고, 나머지는 까닭 한 줄과 rc 1(감시가 장애 기록에 남긴다)
    let w = World::new();
    fs::write(w.home.join("today.json"), "db_error").unwrap();
    let (rc, err) = w.run("11:25", &[]);
    t.check_d(
        "R11 답이 JSON 이 아니면 알리지 않고 rc 1, 까닭 한 줄",
        rc == 1 && w.sent().is_empty() && w.state().is_empty() && err == "today 답에 날짜가 없음\n",
        format!("rc={rc} {err:?}"),
    );
    for code in ["5", "6"] {
        put(&w.home.join("engram/current/engram-cli"), &format!("#!/bin/sh\nexit {code}\n"));
        let (rc, err) = w.run("11:25", &[]);
        t.check_d(format!("R12 API 에 안 닿으면(engram-cli rc {code}) 조용히 rc 0"), rc == 0 && err.is_empty(), format!("rc={rc} {err:?}"));
    }
    put(&w.home.join("engram/current/engram-cli"), "#!/bin/sh\nexit 2\n");
    let (rc, err) = w.run("11:25", &[]);
    t.check_d(
        "R13 engram-cli 가 다른 까닭으로 실패하면 rc 1",
        rc == 1 && err == "today 읽기 실패(engram-cli rc=2)\n",
        format!("rc={rc} {err:?}"),
    );
    fs::remove_file(w.home.join("engram/current/engram-cli")).unwrap();
    let (rc, err) = w.run("11:25", &[]);
    t.check_d("R14 engram-cli 가 없으면 rc 1", rc == 1 && w.sent().is_empty() && err == "engram-cli 없음\n", format!("rc={rc} {err:?}"));
    let w = World::new();
    put(&w.home.join("notify"), "#!/bin/sh\nexit 1\n");
    let (rc, err) = w.run("11:25", &[]);
    t.check_d(
        "R15 알림을 못 띄우면 rc 1. 같은 알림을 매분 다시 시도하지 않게 보낸 것으로는 적는다",
        rc == 1 && err == "화면 알림을 띄우지 못함\n" && w.state().contains("2026-01-02 4 11:30:00"),
        format!("rc={rc} {err:?} {}", w.state()),
    );

    // 감시가 launchd 이름표(REMIND_LAUNCHD)를 넘길 때만 움직인다. 손으로 돌리면 engram-cli 가 없어도 아무 일도 없다.
    // XPC_SERVICE_NAME 은 보지 않는다(macOS /bin/bash 가 자식에게 0 을 넘겨 감시 안에서는 늘 안 맞는다)
    let w = World::new();
    fs::remove_file(w.home.join("engram/current/engram-cli")).unwrap();
    let bare = |extra: &[(&str, &str)]| {
        let mut cmd = Command::new("/bin/bash");
        cmd.arg(format!("{}/bin/engram-remind.sh", engram_ops::root()))
            .env_clear()
            .env("HOME", w.home.path())
            .env("PATH", "/usr/bin:/bin")
            .env("REMIND_NOW", "11:25");
        cmd.envs(extra.iter().copied()).output().unwrap().status.code()
    };
    let rc = bare(&[]);
    t.check_d("R16 감시 밖에서 돌리면 아무것도 하지 않는다", rc == Some(0) && w.state().is_empty(), format!("rc={rc:?}"));
    let rc = bare(&[("REMIND_LAUNCHD", "com.example.pg-watchdog")]);
    t.check_d("R17 감시가 launchd 이름표를 넘기면 움직인다(여기서는 engram-cli 가 없어 rc 1)", rc == Some(1), format!("rc={rc:?}"));
}
