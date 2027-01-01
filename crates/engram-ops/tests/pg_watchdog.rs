//! 저장소 `bin/pg-watchdog.sh` 를 가짜 HOME·가짜 명령(pg_isready, curl, launchctl)으로 돌린다.
//! Postgres 는 답하는데 API `/health` 가 `"functions": false` 를 연속 2번 주면 ALERT 와 장애 기록 한 줄만 내고 재시작하지 않는지,
//! API 에 안 닿거나 `functions` 칸이 없는 옛 API 에는 아무 파일도 건드리지 않는지 본다. 실제 Postgres·API 에는 닿지 않는다.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use engram_core::json::{Value, dumps};
use engram_testkit::{Checks, Tmp};
use indexmap::IndexMap;

const URL: &str = "http://127.0.0.1:1/health";

fn put(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// API 가 `/health` 본문을 만드는 그 `dumps` 로 만든다. 띄어쓰기가 바뀌면 감시가 못 알아보므로 이 시험이 실패한다.
fn health(functions: Option<bool>) -> String {
    let mut m = IndexMap::new();
    m.insert("ok".to_owned(), Value::Bool(functions != Some(false)));
    m.insert("db".to_owned(), Value::Str("up".to_owned()));
    if let Some(f) = functions {
        m.insert("functions".to_owned(), Value::Bool(f));
    }
    m.insert("writable".to_owned(), Value::Bool(functions != Some(false)));
    dumps(&Value::Dict(m), false, false)
}

struct World {
    home: Tmp,
    /// 없으면 `HEALTH_URL` 을 주지 않는다(설정 파일에서 읽는 길)
    url: Option<&'static str>,
}

impl World {
    fn new() -> World {
        let home = Tmp::new("pg-watchdog-test");
        let fake = home.join("fake");
        let d = fake.display();
        put(&fake.join("pg_isready"), &format!("#!/bin/sh\n[ ! -e '{d}/pg-down' ]\n"));
        put(&fake.join("curl"), &format!("#!/bin/sh\necho \"$*\" >> '{d}/curl.log'\ncat '{d}/body'\nexit \"$(cat '{d}/rc')\"\n"));
        put(&fake.join("launchctl"), &format!("#!/bin/sh\necho \"$*\" >> '{d}/launchctl.log'\n"));
        World { home, url: Some(URL) }
    }

    /// 가짜 curl 이 다음부터 줄 답. `None` 이면 API 에 안 닿은 것(curl rc 7, 본문 없음).
    fn api(&self, body: Option<String>) {
        fs::write(self.home.join("fake/rc"), if body.is_some() { "0" } else { "7" }).unwrap();
        fs::write(self.home.join("fake/body"), body.unwrap_or_default()).unwrap();
    }

    /// 감시를 한 번 돌린다(launchd 의 1분 한 번).
    fn tick(&self) -> i32 {
        self.tick_with(&[])
    }

    fn tick_with(&self, extra: &[(&str, &str)]) -> i32 {
        let fake = self.home.join("fake");
        let mut cmd = Command::new("/bin/bash");
        cmd.arg(format!("{}/bin/pg-watchdog.sh", engram_ops::root()))
            .env_clear()
            .env("HOME", self.home.path())
            .env("PATH", format!("{}:/usr/bin:/bin", fake.display()))
            .env("PGBIN", &fake)
            // 부팅 직후 예외와 재시작 뒤 기다림을 끈다
            .env("WATCHDOG_UPTIME", "9999")
            .env("WATCHDOG_WAIT", "0")
            .env("ENGRAM_DUMP_CMD", fake.join("dump"));
        if let Some(u) = self.url {
            cmd.env("HEALTH_URL", u);
        }
        cmd.envs(extra.iter().copied()).output().unwrap().status.code().unwrap_or(-1)
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.home.join(rel)).unwrap_or_default()
    }

    fn alerts(&self) -> usize {
        self.read("engram/state/ALERT").matches("ALERT DB 함수 실패").count()
    }

    fn incidents(&self) -> Vec<String> {
        self.read("engram/state/incidents.tsv").lines().map(|l| l.split_once('\t').map_or(l, |x| x.1).to_owned()).collect()
    }

    fn restarts(&self) -> usize {
        self.read("fake/launchctl.log").lines().count() + self.read("engram/state/pg-restarts.log").lines().count()
    }

    /// 감시가 남긴 것이 하나도 없다: 상태 폴더가 비었고 로그도 없다.
    fn untouched(&self) -> bool {
        fs::read_dir(self.home.join("engram/state")).unwrap().count() == 0 && !self.home.join("engram/logs").exists()
    }
}

#[test]
fn pg_watchdog_functions() {
    let mut t = Checks::new("test_pg_watchdog");
    let fail = "pg-watchdog\tfail\tDB 함수 실패";

    let w = World::new();
    w.api(Some(health(Some(false))));
    let rc = w.tick();
    t.check_d("F1 함수 실패 1번 → ALERT·장애 기록 없음", rc == 0 && w.alerts() == 0 && w.incidents().is_empty(), format!("rc={rc}"));
    w.tick();
    let inc = w.incidents();
    t.check_d(
        "F2 함수 실패 연속 2번 → ALERT 한 덩이와 장애 기록 fail 한 줄",
        w.alerts() == 1 && inc.len() == 1 && inc[0].starts_with(fail),
        format!("{inc:?}"),
    );
    t.check_d("F3 재시작 명령 0번(launchctl 안 부름, 재시작 기록 없음)", w.restarts() == 0, w.read("fake/launchctl.log"));
    let curl = w.read("fake/curl.log");
    t.check_d(
        "F4 /health 를 5초 한도로 HEALTH_URL 에서 읽음",
        curl.lines().count() == 2 && curl.lines().all(|l| l.contains("-m 5") && l.ends_with(URL)),
        &curl,
    );
    w.tick();
    w.api(None);
    w.tick();
    t.check_d(
        "F5 계속 실패하거나 API 가 잠깐 내려가도 ALERT·장애 기록이 늘지 않음",
        w.alerts() == 1 && w.incidents().len() == 1,
        format!("{:?}", w.incidents()),
    );
    w.api(Some(health(Some(true))));
    w.tick();
    w.tick();
    let inc = w.incidents();
    t.check_d(
        "F6 함수가 돌아오면 ok 한 줄(DB 함수 회복), 세던 파일 지움, 그 뒤로는 조용함",
        inc.len() == 2 && inc[1] == "pg-watchdog\tok\tDB 함수 회복" && !w.home.join("engram/state/pg-watchdog.funcfail").exists(),
        format!("{inc:?}"),
    );
    t.check("F7 끝까지 재시작 명령 0번", w.restarts() == 0);

    // 조용한 길: 세 번 돌려도 파일·로그를 건드리지 않는다
    for (name, body) in [
        ("Q1 API 에 안 닿음(curl 실패)", None),
        ("Q2 functions 칸이 없는 옛 API", Some(health(None))),
        ("Q3 functions 가 true", Some(health(Some(true)))),
    ] {
        let w = World::new();
        w.api(body);
        let rcs = [w.tick(), w.tick(), w.tick()];
        t.check_d(
            format!("{name} → ALERT 없음, 아무 파일도 안 건드림"),
            rcs == [0; 3] && w.alerts() == 0 && w.untouched(),
            format!("{rcs:?}"),
        );
    }

    // 연속이 끊기면 다시 센다
    for (name, between) in [("R1 실패 1번 뒤 회복", Some(health(Some(true)))), ("R2 실패 1번 뒤 API 에 안 닿음", None)] {
        let w = World::new();
        w.api(Some(health(Some(false))));
        w.tick();
        w.api(between);
        w.tick();
        w.api(Some(health(Some(false))));
        w.tick();
        t.check_d(
            format!("{name}, 다시 실패 1번 → ALERT 없음"),
            w.alerts() == 0 && w.incidents().is_empty() && w.restarts() == 0,
            w.read("engram/logs/pg-watchdog.log"),
        );
    }

    // 주소: HEALTH_URL 이 없으면 설정 파일의 engram_url, 그것도 없으면 보지 않는다
    let mut w = World::new();
    w.url = None;
    w.api(Some(health(Some(false))));
    w.tick();
    t.check("U1 설정 파일이 없으면 API 를 부르지 않음", w.read("fake/curl.log").is_empty() && w.untouched());
    put(
        &w.home.join("engram/config/engram.toml"),
        "engram_url = \"http://127.0.0.1:2\"   # 값 뒤 \"주석\"\nstatus_url = \"http://127.0.0.1:3\"\n",
    );
    w.tick();
    w.tick();
    let curl = w.read("fake/curl.log");
    t.check_d(
        "U2 설정의 engram_url 에 /health 를 붙여 읽고, 연속 2번이면 ALERT",
        curl.lines().all(|l| l.ends_with("http://127.0.0.1:2/health")) && w.alerts() == 1,
        &curl,
    );

    // 가짜 명령이 제대로 걸렸는지: Postgres 가 죽으면 원래대로 재시작하고, 그때는 API 를 보지 않는다
    let w = World::new();
    w.api(Some(health(Some(false))));
    fs::write(w.home.join("fake/pg-down"), "").unwrap();
    w.tick();
    w.tick();
    t.check_d(
        "P1 pg_isready 연속 2번 실패 → launchctl kickstart 1번, API 는 안 부름",
        w.read("fake/launchctl.log").lines().filter(|l| l.starts_with("kickstart ")).count() == 1
            && w.read("fake/curl.log").is_empty()
            && w.alerts() == 0,
        w.read("fake/launchctl.log"),
    );
}

/// 설치된 `postgres` 와 도는 서버(`psql show server_version`)의 판이 다르면 그 실행에서 백업을 뜨고 다시 띄운 뒤 판과 DB 함수를 확인한다.
/// 시작 안내 파일을 켠 맥(`ENGRAM_BRIEF_FILE`)에서만, Postgres 가 답할 때마다 `engram-dump.sh --brief` 를 부른다.
#[test]
fn pg_watchdog_brief() {
    let mut t = Checks::new("test_pg_watchdog_brief");
    let w = World::new();
    let fake = w.home.join("fake");
    let d = fake.display();
    put(&fake.join("dump"), &format!("#!/bin/sh\necho \"$* $ENGRAM_BRIEF_FILE $ENGRAM_BRIEF_ACTOR\" >> '{d}/dump.log'\nexit 1\n"));
    w.api(Some(health(Some(true))));
    let rc = w.tick();
    t.check_d("B1 ENGRAM_BRIEF_FILE 이 없으면 부르지 않는다", rc == 0 && w.read("fake/dump.log").is_empty(), format!("rc={rc}"));
    let on = [("ENGRAM_BRIEF_FILE", "/x/brief.txt"), ("ENGRAM_BRIEF_ACTOR", "bot-x")];
    let rc = w.tick_with(&on);
    t.check_d(
        "B2 있으면 정상일 때 --brief 로 한 번 부르고 값을 넘긴다. 그것이 실패해도 감시는 rc 0, 장애 기록 없음",
        rc == 0 && w.read("fake/dump.log") == "--brief /x/brief.txt bot-x\n" && w.incidents().is_empty(),
        format!("rc={rc} log={:?}", w.read("fake/dump.log")),
    );
    fs::write(fake.join("pg-down"), "").unwrap();
    w.tick_with(&on);
    t.check("B3 Postgres 가 답하지 않으면 부르지 않는다", w.read("fake/dump.log").lines().count() == 1);
}

/// Postgres 가 답할 때마다 할 일 알림(`engram-remind.sh`)을 부른다. `ENGRAM_REMIND=0` 이면 부르지 않는다.
/// 알림이 실패하면 감시는 그대로 끝나고 장애 기록 `remind` 에 까닭 한 줄만 남긴다.
#[test]
fn pg_watchdog_remind() {
    let mut t = Checks::new("test_pg_watchdog_remind");
    let w = World::new();
    let fake = w.home.join("fake");
    let d = fake.display();
    put(&fake.join("remind"), &format!("#!/bin/sh\necho called >> '{d}/remind.log'\necho 앞줄 >&2\necho '못 읽음' >&2\nexit 1\n"));
    let cmd = fake.join("remind");
    let on = [("ENGRAM_REMIND_CMD", cmd.to_str().unwrap())];
    w.api(Some(health(Some(true))));
    let rc = w.tick_with(&on);
    w.tick_with(&on);
    t.check_d(
        "N1 정상일 때마다 부른다. 실패해도 감시는 rc 0 이고, 까닭(표준 오류 마지막 줄)을 장애 기록에 한 줄만 남긴다",
        rc == 0 && w.read("fake/remind.log") == "called\ncalled\n" && w.incidents() == ["remind\tfail\t할 일 알림 실패: 못 읽음"],
        format!("rc={rc} log={:?} {:?}", w.read("fake/remind.log"), w.incidents()),
    );
    w.tick_with(&[on[0], ("ENGRAM_REMIND", "0")]);
    t.check("N2 ENGRAM_REMIND=0 이면 부르지 않는다", w.read("fake/remind.log").lines().count() == 2);
    fs::write(fake.join("pg-down"), "").unwrap();
    w.tick_with(&on);
    t.check("N3 Postgres 가 답하지 않으면 부르지 않는다", w.read("fake/remind.log").lines().count() == 2);
    fs::remove_file(fake.join("pg-down")).unwrap();
    put(&fake.join("remind"), "#!/bin/sh\nexit 0\n");
    w.tick_with(&on);
    t.check_d(
        "N4 알림이 다시 되면 회복 한 줄로 닫는다",
        w.incidents().last().is_some_and(|l| l == "remind\tok\t할 일 알림 회복"),
        format!("{:?}", w.incidents()),
    );

    // 진짜 engram-remind.sh 를 launchd 가 띄운 것처럼(XPC_SERVICE_NAME 이 이 감시의 이름표) 부른다.
    // macOS /bin/bash 는 자식에게 XPC_SERVICE_NAME=0 을 넘긴다. 감시가 이름표를 따로 넘기지 않으면
    // 알림 스크립트가 「손으로 돌림」으로 보고 engram-cli 를 읽기도 전에 끝난다(#236 배포 뒤 알림이 한 번도 안 뜬 까닭).
    let w = World::new();
    let h = w.home.path().display();
    put(
        &w.home.join("engram/current/engram-cli"),
        &format!("#!/bin/sh\necho \"$*\" >> '{h}/cli.log'\necho '{{\"date\": \"2026-01-02\", \"open\": [], \"events\": []}}'\n"),
    );
    w.api(Some(health(Some(true))));
    w.tick();
    t.check_d("N5 손으로 돌린 감시에서는 알림 스크립트가 아무것도 읽지 않는다", w.read("cli.log").is_empty(), w.read("cli.log"));
    let rc = w.tick_with(&[("XPC_SERVICE_NAME", "com.example.pg-watchdog")]);
    t.check_d(
        "N6 launchd 가 띄운 감시에서는 알림 스크립트가 오늘 것을 읽는다. 알릴 것이 없으면 장애 기록도 없다",
        rc == 0 && w.read("cli.log") == "today --only open,events --json\n" && w.incidents().is_empty(),
        format!("rc={rc} cli={:?} {:?}", w.read("cli.log"), w.incidents()),
    );
}

/// 큰 판이 다르거나, 백업이 실패하거나, 확인이 안 되면 알림만 내고 같은 판 차이로는 다시 하지 않는다.
#[test]
fn pg_watchdog_binary_version() {
    let w = World::new();
    let fake = w.home.join("fake");
    let d = fake.display();
    put(&fake.join("postgres"), &format!("#!/bin/sh\necho \"postgres (PostgreSQL) $(cat '{d}/inst') (Homebrew)\"\n"));
    put(
        &fake.join("psql"),
        &format!(
            "#!/bin/sh\necho \"$*\" >> '{d}/psql.log'\ncase \"$*\" in\n*data_directory*) echo /fake/data ;;\n*'do $$'*) [ ! -e '{d}/plfail' ] ;;\n*) echo \"$(cat '{d}/run') (Homebrew)\" ;;\nesac\n"
        ),
    );
    // `down` 이 있으면 멈춘 서버가 다시 뜨지 않는다(pg_isready 가 계속 실패)
    put(
        &fake.join("pg_ctl"),
        &format!(
            "#!/bin/sh\necho \"$*\" >> '{d}/pg_ctl.log'\n[ -e '{d}/down' ] && touch '{d}/pg-down'\n[ -e '{d}/stuck' ] || cp '{d}/inst' '{d}/run'\n"
        ),
    );
    put(
        &fake.join("dump"),
        &format!(
            "#!/bin/sh\necho \"dump no_ext=$ENGRAM_DUMP_NO_EXT\" >> '{d}/dump.log'\nexit \"$(cat '{d}/dumprc' 2>/dev/null || echo 0)\"\n"
        ),
    );
    let set = |inst: &str, run: &str| {
        fs::write(fake.join("inst"), inst).unwrap();
        fs::write(fake.join("run"), run).unwrap();
    };
    let dumprc = |rc: &str| fs::write(fake.join("dumprc"), rc).unwrap();
    let count = |rel: &str| w.read(rel).lines().count();
    let ver = || w.incidents().into_iter().filter(|l| l.starts_with("pg-version\t")).collect::<Vec<_>>();
    let marker = || w.home.join("engram/state/pg-watchdog.binver").exists();
    w.api(Some(health(Some(true))));
    let mut t = Checks::new("test_pg_watchdog_binary_version");

    set("18.7", "18.7");
    w.tick();
    t.check_d("V1 판이 같으면 → 장애 기록·표식·백업 없음", ver().is_empty() && !marker() && count("fake/dump.log") == 0, ver().join("|"));
    t.check("V1b 서버 판은 postgres DB 에 묻는다", w.read("fake/psql.log").contains("-d postgres -c show server_version"));

    set("18.8", "18.7");
    w.tick();
    let v = ver();
    t.check_d(
        "V2 설치 18.8·실행 18.7 → 백업 한 번, fast 로 멈추고 launchd 로 띄움, 기록은 fail(띄우는 중) 뒤 ok, 표식 없음",
        count("fake/dump.log") == 1
            && w.read("fake/pg_ctl.log").trim() == "stop -D /fake/data -m fast -w -t 60"
            && w.read("fake/launchctl.log").contains("kickstart gui/")
            && v.len() == 2
            && v[0] == "pg-version\tfail\tPostgres 18.8 설치됨, 18.7 실행 중. 백업 뒤 다시 띄우는 중"
            && v[1] == "pg-version\tok\tPostgres 18.7→18.8 다시 띄움(백업 뒤 자동, DB 함수 확인)"
            && !marker()
            && count("engram/state/pg-restarts.log") == 1,
        format!("{}\n{}", v.join("|"), w.read("fake/pg_ctl.log")),
    );
    t.check("V2b 띄운 뒤 plpgsql 을 부른다", w.read("fake/psql.log").contains("do $$ begin perform 1; end $$"));
    t.check("V2d 감시가 부른 백업은 확장 맞추기를 건너뛴다", w.read("fake/dump.log").trim() == "dump no_ext=1");
    w.tick();
    t.check("V2c 다음 실행은 아무것도 안 함", count("fake/dump.log") == 1 && ver().len() == 2);

    set("18.9", "18.8");
    dumprc("1");
    w.tick();
    w.tick();
    let v = ver();
    t.check_d(
        "V3 백업 실패 → 띄우지 않고 알림, 두 번 돌아도 백업 한 번",
        count("fake/dump.log") == 2
            && count("fake/pg_ctl.log") == 1
            && v.last().is_some_and(|l| l.contains("백업 실패(rc=1)라 다시 띄우지 않음"))
            && w.read("engram/state/ALERT").contains("ALERT Postgres 판 바뀜"),
        v.join("|"),
    );

    set("18.10", "18.8");
    dumprc("75");
    let before = ver().len();
    w.tick();
    t.check("V4 백업이 이미 도는 중(75) → 기록 없이 다음 실행으로", ver().len() == before && count("fake/pg_ctl.log") == 1);
    dumprc("0");
    w.tick();
    t.check_d(
        "V4b 다음 실행에서 백업 뒤 다시 띄움",
        count("fake/pg_ctl.log") == 2 && ver().last().is_some_and(|l| l.contains("18.8→18.10 다시 띄움")),
        ver().join("|"),
    );

    set("18.11", "18.10");
    fs::write(fake.join("plfail"), "").unwrap();
    w.tick();
    w.tick();
    t.check_d(
        "V5 띄운 뒤 plpgsql 실패 → 알림, 다시 시도 안 함",
        count("fake/pg_ctl.log") == 3 && ver().last().is_some_and(|l| l.contains("DB 함수가 실패함. 다시 시도하지 않음")) && marker(),
        ver().join("|"),
    );
    fs::remove_file(fake.join("plfail")).unwrap();

    set("18.12", "18.11");
    w.api(Some(health(Some(false))));
    w.tick();
    t.check_d("V6 API 의 DB 함수가 계속 실패 → 알림", ver().last().is_some_and(|l| l.contains("DB 함수가 실패함")), ver().join("|"));
    w.tick();
    t.check_d(
        "V6b 판은 같아졌어도 API 의 DB 함수가 실패 중이면 → 닫지 않음",
        ver().last().is_some_and(|l| l.contains("DB 함수가 실패함")) && marker(),
        ver().join("|"),
    );
    w.api(Some(health(Some(true))));

    set("18.13", "18.12");
    fs::write(fake.join("stuck"), "").unwrap();
    w.tick();
    t.check_d(
        "V7 띄운 뒤에도 옛 판 → 확인 안 됨 알림",
        ver().last().is_some_and(|l| l.contains("확인 안 됨(실행 판 18.12")),
        ver().join("|"),
    );
    fs::remove_file(fake.join("stuck")).unwrap();

    set("19.1", "18.13");
    let dumps = count("fake/dump.log");
    w.tick();
    t.check_d(
        "V8 큰 판이 다르면 → 백업·재시작 없이 알림만",
        count("fake/dump.log") == dumps && ver().last().is_some_and(|l| l.contains("큰 판이 다름(설치 19.1, 실행 18.13)")),
        ver().join("|"),
    );

    set("19.1", "19.1");
    w.tick();
    t.check_d(
        "V9 같아지면 → ok 줄로 닫고 표식 지움",
        ver().last().is_some_and(|l| l.starts_with("pg-version\tok\t")) && !marker(),
        ver().join("|"),
    );

    set("19.2", "19.1");
    fs::write(fake.join("down"), "").unwrap();
    let before = w.read("fake/launchctl.log").lines().count();
    w.tick();
    let launch: Vec<String> = w.read("fake/launchctl.log").lines().skip(before).map(str::to_owned).collect();
    t.check_d(
        "V10 멈춘 뒤 다시 뜨지 않으면 → kickstart 두 번, bootstrap 뒤 kickstart 한 번 더 하고 알림",
        launch.iter().filter(|l| l.starts_with("kickstart ")).count() == 3
            && launch.iter().filter(|l| l.starts_with("bootstrap ")).count() == 1
            && ver().last().is_some_and(|l| l.contains("다시 뜨지 않음")),
        format!("{launch:?} {}", ver().join("|")),
    );
    fs::remove_file(fake.join("down")).unwrap();
    fs::remove_file(fake.join("pg-down")).unwrap();

    set("19.3", "19.2");
    fs::create_dir_all(w.home.join("engram/.deploy.lock")).unwrap();
    let dumps = count("fake/dump.log");
    w.tick();
    t.check_d(
        "V11 배포 중이면 → 백업·재시작 없이 다음 실행으로",
        count("fake/dump.log") == dumps && w.read("engram/logs/pg-watchdog.log").contains("배포 중이라 다음 실행에서 다시"),
        w.read("engram/logs/pg-watchdog.log"),
    );
    // 잠금이 오래 남으면(죽은 배포) 한 번 알린다. 다시 띄우지는 않는다
    let lock = w.home.join("engram/.deploy.lock");
    let n = ver().len();
    // 앞 단계가 남긴 다시 띄움 표식은 지운다(새 판 바뀜이 잠금 알림만 남긴 경우)
    let _ = fs::remove_file(w.home.join("engram/state/pg-watchdog.binver"));
    assert!(std::process::Command::new("touch").args(["-t", "202001010000"]).arg(&lock).status().unwrap().success());
    w.tick();
    w.tick();
    let v = ver();
    t.check_d(
        "V11c 배포 잠금이 60분 넘게 남으면 → 장애 기록 fail 과 ALERT 한 번(두 번째 실행엔 없음), 백업·재시작 없음",
        v.len() == n + 1
            && v[n].starts_with("pg-version\tfail\tPostgres 19.3 설치됨, 19.2 실행 중. 배포 잠금")
            && w.read("engram/state/ALERT").matches("배포 잠금").count() == 1
            && count("fake/dump.log") == dumps,
        format!("{}\n{}", v.join("|"), w.read("engram/state/ALERT")),
    );
    // 사람이 손으로 다시 띄워 판이 같아지면 잠금 알림도 닫힌다
    set("19.3", "19.3");
    w.tick();
    t.check_d(
        "V11d 잠금 알림 뒤 판이 같아지면 → 장애 기록 ok 로 닫힘",
        ver().last().is_some_and(|l| l == "pg-version\tok\tPostgres 19.3 실행 중(설치본과 같음)")
            && !w.home.join("engram/state/pg-watchdog.binver.lock").exists(),
        ver().join("|"),
    );
    fs::remove_dir(&lock).unwrap();
    set("19.3", "19.2");
    w.tick();
    t.check_d(
        "V11b 배포가 끝나면 → 백업 뒤 다시 띄움",
        count("fake/dump.log") == dumps + 1 && ver().last().is_some_and(|l| l.contains("19.2→19.3 다시 띄움")),
        ver().join("|"),
    );
}
