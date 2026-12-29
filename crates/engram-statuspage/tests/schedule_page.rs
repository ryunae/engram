//! 시스템 > 예약 작업(`/schedule`). 가짜 API 와 가짜 `launchctl`·`plutil`(PATH 앞에 둔 셸 스크립트)로 화면을 띄운다.
//!
//! 가짜 launchctl 은 `state/loaded/<이름표>`(불러옴), `state/disabled/<이름표>`(꺼짐 표시), `state/code/<이름표>`(마지막 종료 코드) 파일로 상태를 들고,
//! 부른 줄을 `calls` 에 남긴다. 가짜 plutil 은 `<이름표>.base`(일정 밖 칸)와 `<이름표>.sched`(일정 칸 한 줄)를 이어 JSON 으로 낸다.
//! 진짜 launchd 동작(부트아웃 뒤 다시 띄우기, plist 형식 유지)은 맥에서만 본다(PR 의 맥 확인 항목).

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Screen, executable, request};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::{Tmp, http, json};

const USER: &str = "example";

const LAUNCHCTL: &str = r#"#!/bin/sh
S="$FAKE_LAUNCHD"
echo "$*" >> "$S/calls"
label() { echo "${1##*/}"; }
case "$1" in
  help) exit 0 ;;
  print)
    l=$(label "$2"); [ -f "$S/loaded/$l" ] || { echo "Could not find service" >&2; exit 113; }
    st="not running"; [ -f "$S/running/$l" ] && st="running"
    code=$(cat "$S/code/$l" 2>/dev/null || echo "(never exited)")
    printf '%s = {\n\tactive count = 0\n\tstate = %s\n\truns = 4\n\tlast exit code = %s\n}\n' "$2" "$st" "$code" ;;
  print-disabled)
    echo "disabled services = {"; for f in "$S"/disabled/*; do [ -f "$f" ] && printf '\t"%s" => disabled\n' "${f##*/}"; done; echo "}" ;;
  enable) rm -f "$S/disabled/$(label "$2")" ;;
  disable) touch "$S/disabled/$(label "$2")" ;;
  bootout) l=$(label "$2"); [ -f "$S/loaded/$l" ] || exit 3; rm -f "$S/loaded/$l" ;;
  bootstrap) l=$(basename "$3" .plist); [ -f "$S/loaded/$l" ] && exit 5; touch "$S/loaded/$l" ;;
  *) exit 64 ;;
esac
"#;

const PLUTIL: &str = r#"#!/bin/sh
echo "plutil $*" >> "$FAKE_LAUNCHD/calls"
if [ "$1" = "-convert" ]; then f="$5"; b="${f%.plist}"; printf '{%s,%s}' "$(cat "$b.base")" "$(cat "$b.sched")"; exit 0; fi
if [ "$1" = "-replace" ]; then f="$5"; b="${f%.plist}"; printf '"%s":%s' "$2" "$4" > "$b.sched"; exit 0; fi
exit 64
"#;

struct Mac {
    screen: Screen,
    home: Tmp,
    _fake: Fake,
    _dir: Tmp,
}

impl Mac {
    fn start() -> Mac {
        let home = Tmp::new("sched-home");
        let agents = home.join("Library/LaunchAgents");
        let state = home.join("launchd");
        for d in ["loaded", "disabled", "code", "running"] {
            fs::create_dir_all(state.join(d)).unwrap();
        }
        fs::create_dir_all(&agents).unwrap();
        let bin = home.join("bin");
        fs::create_dir_all(&bin).unwrap();
        for (name, text) in [("launchctl", LAUNCHCTL), ("plutil", PLUTIL)] {
            fs::write(bin.join(name), text).unwrap();
            executable(&bin.join(name));
        }
        let logs = home.join("logs");
        fs::create_dir_all(&logs).unwrap();
        let put = |name: &str, sched: &str| {
            let label = format!("com.{USER}.{name}");
            let err = logs.join(format!("{name}.err"));
            fs::write(agents.join(format!("{label}.plist")), "plist").unwrap();
            fs::write(agents.join(format!("{label}.base")), format!(r#""Label":"{label}","StandardErrorPath":"{}""#, err.display()))
                .unwrap();
            fs::write(agents.join(format!("{label}.sched")), sched).unwrap();
            fs::write(state.join("loaded").join(&label), "").unwrap();
            fs::write(state.join("code").join(&label), "0").unwrap();
        };
        put("engram", r#""KeepAlive":true"#);
        put("engram-dump", r#""StartCalendarInterval":{"Minute":7}"#);
        put("engram-agent-jobs", r#""StartInterval":60"#);
        put("engram-agent-report", r#""StartCalendarInterval":{"Hour":7,"Minute":30}"#);
        // 리포트는 마지막에 실패했다
        fs::write(state.join("code").join(format!("com.{USER}.engram-agent-report")), "1").unwrap();
        fs::write(logs.join("engram-agent-report.err"), "start\n\nclaude: not logged in\n").unwrap();

        let fake = Fake::start(|_| Some(Reply::json(400, &json!({"error": "bad_request"}))));
        let raw = format!("engram_url = \"{}\"\n", fake.url()).parse::<toml::Table>().unwrap();
        let dir = Tmp::new("sched");
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
        let path = PathBuf::from(path);
        let env: [(&str, &Path); 4] = [("PATH", &path), ("HOME", home.path()), ("USER", Path::new(USER)), ("FAKE_LAUNCHD", &state)];
        let status = common::board::status().to_string();
        let screen = Screen::start(&raw, Some(&status), &dir.join("stderr"), &env);
        Mac { screen, home, _fake: fake, _dir: dir }
    }

    fn get(&self, path: &str, local: bool) -> (u16, String) {
        let port = self.screen.port(local);
        let r = http::raw(port, &request(port, "GET", path, None, &[]));
        (r.status, String::from_utf8(r.body).unwrap())
    }

    fn post(&self, form: &str, extra: &[(&str, &str)]) -> (u16, String) {
        let port = self.screen.port(true);
        let origin = format!("http://127.0.0.1:{port}");
        let mut headers = vec![("Content-Type", "application/x-www-form-urlencoded"), ("Origin", origin.as_str())];
        headers.extend_from_slice(extra);
        let r = http::raw(port, &request(port, "POST", "/schedule", Some(form.as_bytes()), &headers));
        (r.status, r.header("Location").unwrap_or("").to_owned())
    }

    fn state(&self) -> PathBuf {
        self.home.join("launchd")
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.state().join("calls")).unwrap_or_default()
    }
}

#[test]
fn schedule_lists_allowed_jobs_with_state_and_controls() {
    let m = Mac::start();
    let (code, body) = m.get("/schedule", true);
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("<h1>예약 작업</h1>"), "{body}");
    assert!(body.contains(&format!("com.{USER}.engram-agent-jobs")));
    assert!(body.contains("1분마다"), "{body}");
    assert!(body.contains("매일 07:30"));
    assert!(body.contains("매시 07분"));
    assert!(body.contains("늘 켜 둠"));
    // 깔리지 않은 것도 줄로 남는다
    assert!(body.contains("설치 안 됨"));
    // 켜져 있는 것은 당연한 상태라 배지가 없고, 성공한 종료 코드도 적지 않는다
    assert!(!body.contains("켜짐") && !body.contains("종료 코드 0"), "{body}");
    // 실패한 작업은 종료 코드와 오류 로그 끝줄
    assert!(body.contains(r#"<li class="job bad">"#), "{body}");
    assert!(body.contains("종료 코드 1"));
    assert!(body.contains("claude: not logged in"));
    // 바꾸기 단추는 허용된 것만: 서버·백업에는 없다
    let block = |name: &str| {
        let label = format!("com.{USER}.{name}<");
        let at = body.find(&label).unwrap_or_else(|| panic!("{name}"));
        let end = body[at..].find("</li>").unwrap() + at;
        body[at..end].to_owned()
    };
    assert!(!block("engram").contains("<form"), "{}", block("engram"));
    assert!(!block("engram-dump").contains("<form"));
    assert!(block("engram-agent-jobs").contains(r#"name="every""#));
    assert!(block("engram-agent-jobs").contains(">끄기</button>"));
    assert!(block("engram-agent-report").contains(r#"name="h""#));
    // 명령을 적는 칸은 없다
    assert!(!body.contains("ProgramArguments") && !body.contains(r#"name="cmd""#));
}

#[test]
fn schedule_is_owner_only() {
    let m = Mac::start();
    // tailnet 쪽, 고칠 기기 목록이 비어 있으면 주인 기기가 아니다
    let (code, body) = m.get("/schedule", false);
    assert_eq!(code, 200);
    assert!(body.contains("주인 기기에서만"), "{body}");
    assert!(!body.contains("com.example"), "{body}");
    let port = m.screen.port(false);
    let r = http::raw(
        port,
        &request(
            port,
            "POST",
            "/schedule",
            Some(b"job=engram-agent-jobs&do=off"),
            &[("Content-Type", "application/x-www-form-urlencoded"), ("Origin", &format!("http://127.0.0.1:{port}"))],
        ),
    );
    assert_eq!(r.status, 403);
    assert!(!m.calls().contains("disable"), "{}", m.calls());
}

#[test]
fn schedule_post_needs_origin_and_form() {
    let m = Mac::start();
    let port = m.screen.port(true);
    let bare = http::raw(
        port,
        &request(
            port,
            "POST",
            "/schedule",
            Some(b"job=engram-agent-jobs&do=off"),
            &[("Content-Type", "application/x-www-form-urlencoded")],
        ),
    );
    assert_eq!(bare.status, 403);
    assert_eq!(m.post("job=engram-agent-jobs&do=off", &[("Sec-Fetch-Site", "cross-site")]).0, 403);
    let origin = format!("http://127.0.0.1:{port}");
    let json_body =
        http::raw(port, &request(port, "POST", "/schedule", Some(b"{}"), &[("Content-Type", "application/json"), ("Origin", &origin)]));
    assert_eq!(json_body.status, 415);
    assert!(!m.calls().contains("disable"));
}

#[test]
fn schedule_toggles_and_changes_times_within_the_list() {
    let m = Mac::start();
    let jobs = format!("gui/{}/com.{USER}.engram-agent-jobs", unsafe_uid());
    assert_eq!(m.post("job=engram-agent-jobs&do=off", &[]), (303, "/schedule?r=off".to_owned()));
    assert!(m.calls().contains(&format!("disable {jobs}")) && m.calls().contains(&format!("bootout {jobs}")), "{}", m.calls());
    let (_, body) = m.get("/schedule?r=off", true);
    assert!(body.contains("껐어요."), "{body}");
    assert_eq!(m.post("job=engram-agent-jobs&do=off", &[]).1, "/schedule?r=same");
    assert_eq!(m.post("job=engram-agent-jobs&do=on", &[]).1, "/schedule?r=on");
    assert!(m.state().join("loaded").join(format!("com.{USER}.engram-agent-jobs")).exists());

    assert_eq!(m.post("job=engram-agent-jobs&do=every&every=5", &[]).1, "/schedule?r=every");
    let sched = m.home.join(format!("Library/LaunchAgents/com.{USER}.engram-agent-jobs.sched"));
    assert_eq!(fs::read_to_string(&sched).unwrap(), r#""StartInterval":300"#);
    assert!(m.calls().contains("plutil -replace StartInterval -integer 300"), "{}", m.calls());
    assert!(m.get("/schedule", true).1.contains("5분마다"));

    assert_eq!(m.post("job=engram-agent-report&do=time&h=6&m=5", &[]).1, "/schedule?r=time");
    let sched = m.home.join(format!("Library/LaunchAgents/com.{USER}.engram-agent-report.sched"));
    assert_eq!(fs::read_to_string(&sched).unwrap(), r#""StartCalendarInterval":{"Hour":6,"Minute":5}"#);
    // 바꾸기 전 plist 를 state_dir/launchd 에 남긴다
    let kept = fs::read_dir(m.screen.work.join("state/launchd")).unwrap().count();
    assert_eq!(kept, 2);

    // 허용 목록 밖, 바꿀 수 없는 칸, 틀린 값은 명령 없이 거절
    let before = m.calls();
    for (form, why) in [
        ("job=engram&do=off", "fixed"),
        ("job=engram-dump&do=time&h=1&m=0", "fixed"),
        ("job=com.example.evil&do=on", "unknown"),
        ("job=engram-agent-report&do=time&h=24&m=0", "bad_time"),
        ("job=engram-agent-jobs&do=every&every=0", "bad_every"),
        ("job=engram-agent-models&do=on", "missing"),
    ] {
        assert_eq!(m.post(form, &[]).1, format!("/schedule?r={why}"), "{form}");
    }
    let after = m.calls();
    assert!(
        !after[before.len()..]
            .lines()
            .any(|l| ["enable", "disable", "bootout", "bootstrap", "plutil -replace"].iter().any(|c| l.starts_with(c))),
        "{after}"
    );

    // 실행 중이면 끄지 않는다
    fs::write(m.state().join("running").join(format!("com.{USER}.engram-agent-jobs")), "").unwrap();
    assert_eq!(m.post("job=engram-agent-jobs&do=off", &[]).1, "/schedule?r=running");
}

fn unsafe_uid() -> u32 {
    // 시험 쪽에서 uid 를 읽는다(화면도 같은 프로세스 사용자다)
    let out = std::process::Command::new("id").arg("-u").output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().parse().unwrap()
}
