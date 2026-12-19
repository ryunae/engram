//! 이 맥의 launchd 예약 작업(`/schedule`, 시스템 > 예약 작업).
//!
//! 보는 것은 허용 목록 [`JOBS`] 의 engram 작업뿐이다. 이름표는 `com.<맥 사용자>.<이름>` 이고(`bin/engram-deploy` 의 `LABEL`),
//! plist 는 사람이 깔아 둔 `~/Library/LaunchAgents/<이름표>.plist` 다.
//! 바꾸는 것도 표에 적힌 만큼만이다: 켜기·끄기(`launchctl enable/disable` + `bootstrap/bootout`)와 일정 칸 하나(`plutil -replace`).
//! 명령(`ProgramArguments`)이나 새 plist 는 화면에서 만들지 않는다. 화면이 새어도 이 맥에 아무 명령이나 예약할 수 없게 하려는 것이다.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

use engram_core::json::{self, Value};

use crate::date::{self, Stamp};

/// 화면에서 바꿀 수 있는 일정.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    /// 보기만.
    No,
    /// 하루 한 번(`StartCalendarInterval` 의 Hour·Minute).
    Daily,
    /// N분마다(`StartInterval`).
    Every,
}

pub struct Job {
    /// 이름표의 뒷부분(`com.<사용자>.` 뒤).
    pub name: &'static str,
    pub title: &'static str,
    /// 켜기·끄기를 받는지. 늘 떠 있어야 하는 서버, 백업, 데이터를 지우는 정리는 받지 않는다.
    pub toggle: bool,
    pub change: Change,
}

/// 허용 목록. 여기 없는 이름표는 읽지도 바꾸지도 않는다. `launchd/` 의 견본과 같은 이름이어야 한다(시험이 본다).
pub const JOBS: &[Job] = &[
    Job { name: "engram", title: "API 서버", toggle: false, change: Change::No },
    Job { name: "engram-statuspage", title: "화면 서버", toggle: false, change: Change::No },
    Job { name: "engram-models", title: "모델 서버", toggle: false, change: Change::No },
    // 공유 링크 공개 쪽. 끄면 모든 공유 링크가 바로 안 열린다(급히 막는 스위치)
    Job { name: "engram-share", title: "공유 링크 서버", toggle: true, change: Change::No },
    // 바깥 읽기 문(원격 MCP). 끄면 바깥에서 붙는 MCP 손님이 바로 끊긴다(급히 막는 스위치). 설정 [mcp] 가 없으면 올리지 않는다
    Job { name: "engram-mcp-http", title: "원격 MCP 문", toggle: true, change: Change::No },
    Job { name: "pg-watchdog", title: "DB 감시", toggle: false, change: Change::No },
    Job { name: "engram-dump", title: "백업", toggle: false, change: Change::No },
    Job { name: "engram-prune", title: "오래된 기록 정리", toggle: false, change: Change::No },
    Job { name: "engram-export", title: "암호화 백업 내보내기", toggle: false, change: Change::Daily },
    Job { name: "engram-restore-check", title: "복원 점검", toggle: false, change: Change::Daily },
    Job { name: "engram-agent-jobs", title: "AI 맡기기 실행", toggle: true, change: Change::Every },
    Job { name: "engram-agent-report", title: "하루 AI 리포트", toggle: true, change: Change::Daily },
    Job { name: "engram-agent-models", title: "AI 모델 목록 갱신", toggle: true, change: Change::Daily },
    // 맥 캘린더를 읽어 일정으로 넣는다(캘린더에는 쓰지 않는다). 매시 한 번이라 화면에서 바꿀 일정 칸이 없다
    Job { name: "engram-calendar", title: "캘린더 읽기", toggle: true, change: Change::No },
    // main 의존성 보안 권고 점검. 고칠 것이 있으면 draft PR 만 만든다(알림 없음)
    Job { name: "engram-audit-daily", title: "의존성 권고 점검", toggle: true, change: Change::Daily },
    // Postgres·확장 판이 바뀐 날만 main DB 시험. 실패는 상태 띠 한 줄
    Job { name: "engram-pg-tests", title: "판 바뀐 뒤 DB 시험", toggle: true, change: Change::Every },
];

const RUN_TIMEOUT: Duration = Duration::from_secs(5);
const TAIL_LINES: usize = 3;
const TAIL_CHARS: usize = 300;
const TAIL_READ: u64 = 16 * 1024;
/// `bootout` 은 바로 끝나지 않아 곧이은 `bootstrap` 이 실패할 수 있다. 그만큼 몇 번 다시 한다.
const BOOT_TRIES: u32 = 10;
const BOOT_WAIT: Duration = Duration::from_millis(300);
pub const EVERY_MAX_MIN: u32 = 60;

/// plist 의 일정.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Plan {
    Every(u64),
    Daily(u32, u32),
    Hourly(u32),
    Always,
    Other,
    Nothing,
}

/// 작업 하나를 읽은 것.
pub struct Seen {
    pub job: &'static Job,
    pub label: String,
    pub installed: bool,
    pub loaded: bool,
    pub disabled: bool,
    pub running: bool,
    pub runs: Option<u64>,
    /// `last exit code` 그대로. 아직 안 끝났으면 None.
    pub exit: Option<String>,
    pub plan: Plan,
    /// 로그 파일이 마지막으로 바뀐 때.
    pub logged: Option<Stamp>,
    /// 실패했을 때 오류 로그 끝 몇 줄.
    pub tail: Vec<String>,
}

impl Seen {
    pub fn failed(&self) -> bool {
        self.exit.as_deref().is_some_and(|c| c != "0")
    }
}

pub struct Launchd {
    domain: String,
    prefix: String,
    dir: PathBuf,
    backup: PathBuf,
    lock: Mutex<()>,
}

fn run(prog: &str, args: &[&str]) -> Option<(bool, String)> {
    let out = engram_core::proc::run(Command::new(prog).args(args), RUN_TIMEOUT).ok()?;
    Some((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)))
}

fn user_name() -> Option<String> {
    let name = std::env::var("USER").ok().filter(|u| !u.is_empty()).or_else(|| {
        let (ok, out) = run("id", &["-un"])?;
        ok.then(|| out.trim().to_owned())
    })?;
    name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)).then_some(name).filter(|n| !n.is_empty())
}

/// `launchctl print` 의 맨 위 칸(`키 = 값`). 같은 키가 안쪽 묶음에 또 나오면 처음 것이다.
fn print_field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix(" = ")).map(str::trim)
}

/// `launchctl print-disabled` 에서 이 이름표가 꺼졌는지. 새 맥은 `=> disabled`, 옛 맥은 `=> true` 다.
fn disabled_in(text: &str, label: &str) -> bool {
    let key = format!("\"{label}\" =>");
    text.lines().filter_map(|l| l.trim().strip_prefix(&key)).any(|v| matches!(v.trim(), "disabled" | "true"))
}

fn int_of(v: &Value) -> Option<u64> {
    match v {
        Value::Int(s) => s.parse().ok(),
        _ => None,
    }
}

/// plist(JSON 으로 바꾼 것)의 일정.
pub fn plan_of(p: &Value) -> Plan {
    let Value::Dict(d) = p else { return Plan::Nothing };
    if let Some(n) = d.get("StartInterval").and_then(int_of) {
        return Plan::Every(n);
    }
    match d.get("StartCalendarInterval") {
        Some(Value::Dict(c)) => {
            let (h, m) = (c.get("Hour").and_then(int_of), c.get("Minute").and_then(int_of));
            let others = c.keys().any(|k| k != "Hour" && k != "Minute");
            return match (h, m, others) {
                (Some(h), Some(m), false) if h < 24 && m < 60 => Plan::Daily(h as u32, m as u32),
                (None, Some(m), false) if m < 60 => Plan::Hourly(m as u32),
                _ => Plan::Other,
            };
        }
        Some(_) => return Plan::Other,
        None => {}
    }
    match d.get("KeepAlive") {
        Some(Value::Bool(true) | Value::Dict(_)) => Plan::Always,
        _ => Plan::Nothing,
    }
}

/// 다음 실행(이 맥의 시각, KST). 간격과 늘 켜 둠은 모른다.
pub fn next_run(plan: &Plan, now: date::Wall) -> Option<(date::Date, u32, u32)> {
    let after = |h: u32, m: u32| (h, m) > (now.h, now.mi);
    match *plan {
        Plan::Daily(h, m) => Some((if after(h, m) { now.date } else { now.date.plus(1) }, h, m)),
        Plan::Hourly(m) => {
            let (d, h) = if m > now.mi {
                (now.date, now.h)
            } else if now.h == 23 {
                (now.date.plus(1), 0)
            } else {
                (now.date, now.h + 1)
            };
            Some((d, h, m))
        }
        _ => None,
    }
}

fn mtime(path: &str) -> Option<Stamp> {
    let t = fs::metadata(path).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(Stamp { micros: t.as_micros() as i64 })
}

/// 파일 끝 `TAIL_LINES` 줄(빈 줄 빼고, 줄마다 `TAIL_CHARS` 자까지).
fn tail_of(path: &str) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else { return Vec::new() };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(size.saturating_sub(TAIL_READ)));
    let mut raw = Vec::new();
    let _ = f.take(TAIL_READ).read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw);
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].iter().map(|l| l.chars().take(TAIL_CHARS).collect()).collect()
}

/// 바꾸기 결과. 화면은 이 이름만 주소로 받아 정해진 글로 보인다(보낸 글을 되비추지 않는다).
pub const SAID: &[(&str, &str, bool)] = &[
    ("on", "켰어요.", true),
    ("off", "껐어요.", true),
    ("time", "시각을 바꿨어요.", true),
    ("every", "간격을 바꿨어요.", true),
    ("same", "이미 그 상태예요.", true),
    ("unknown", "허용 목록에 없는 작업이에요.", false),
    ("fixed", "이 작업은 화면에서 바꿀 수 없어요.", false),
    ("missing", "이 맥에 깔린 plist 가 없어요.", false),
    ("running", "지금 실행 중이에요. 끝난 뒤 다시 해 주세요.", false),
    ("bad_time", "시각은 0~23시, 0~59분으로 적어 주세요.", false),
    ("bad_every", "간격은 1~60분으로 적어 주세요.", false),
    ("shape", "일정 모양이 달라 화면에서 바꿀 수 없어요.", false),
    ("cmd", "launchctl, plutil 실행이 실패했어요. 화면 서버 로그를 봐 주세요.", false),
    ("no_launchd", "이 기기에서는 launchd 를 쓸 수 없어요.", false),
];

pub fn said(code: &str) -> Option<(&'static str, bool)> {
    SAID.iter().find(|s| s.0 == code).map(|s| (s.1, s.2))
}

fn job_of(name: &str) -> Option<&'static Job> {
    JOBS.iter().find(|j| j.name == name)
}

/// 한두 자리 숫자만.
fn small(s: &str) -> Option<u32> {
    let s = s.trim();
    ((1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

fn hm_of(h: &str, m: &str) -> Option<(u32, u32)> {
    Some((small(h).filter(|h| *h <= 23)?, small(m).filter(|m| *m <= 59)?))
}

fn minutes_of(s: &str) -> Option<u32> {
    small(s).filter(|n| (1..=EVERY_MAX_MIN).contains(n))
}

impl Launchd {
    /// 이 맥의 사용자 영역(`gui/<uid>`). 사용자 이름을 모르면 None 이고, 화면은 launchd 를 못 쓴다고 보인다.
    pub fn system(state_dir: &Path) -> Option<Launchd> {
        let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
        // SAFETY: getuid 는 늘 성공하고 아무것도 바꾸지 않는다
        let uid = unsafe { libc::getuid() };
        Some(Launchd::at(
            format!("gui/{uid}"),
            format!("com.{}", user_name()?),
            PathBuf::from(home).join("Library/LaunchAgents"),
            state_dir,
        ))
    }

    pub fn at(domain: String, prefix: String, dir: PathBuf, state_dir: &Path) -> Launchd {
        Launchd { domain, prefix, dir, backup: state_dir.join("launchd"), lock: Mutex::new(()) }
    }

    fn label(&self, job: &Job) -> String {
        format!("{}.{}", self.prefix, job.name)
    }

    fn plist(&self, label: &str) -> PathBuf {
        self.dir.join(format!("{label}.plist"))
    }

    /// `launchctl` 을 부를 수 있는지.
    pub fn usable(&self) -> bool {
        run("launchctl", &["help"]).is_some()
    }

    fn read_plist(&self, path: &Path) -> Option<Value> {
        let (ok, out) = run("plutil", &["-convert", "json", "-o", "-", &path.to_string_lossy()])?;
        if !ok {
            return None;
        }
        json::loads(&out).ok()
    }

    fn look(&self, job: &'static Job, disabled_text: &str) -> Seen {
        let label = self.label(job);
        let path = self.plist(&label);
        let installed = path.is_file();
        let plist = if installed { self.read_plist(&path) } else { None };
        let printed = run("launchctl", &["print", &format!("{}/{label}", self.domain)]).filter(|r| r.0).map(|r| r.1);
        let text = printed.as_deref().unwrap_or("");
        let exit = print_field(text, "last exit code").filter(|c| c.parse::<i64>().is_ok()).map(str::to_owned);
        let logs: Vec<String> = ["StandardErrorPath", "StandardOutPath"]
            .iter()
            .filter_map(|k| match plist.as_ref() {
                Some(Value::Dict(d)) => match d.get(*k) {
                    Some(Value::Str(s)) if s != "/dev/null" => Some(s.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        let mut seen = Seen {
            job,
            installed,
            loaded: printed.is_some(),
            disabled: disabled_in(disabled_text, &label),
            running: print_field(text, "state") == Some("running"),
            runs: print_field(text, "runs").and_then(|n| n.parse().ok()),
            exit,
            plan: plist.as_ref().map_or(Plan::Nothing, plan_of),
            logged: logs.iter().filter_map(|p| mtime(p)).max(),
            tail: Vec::new(),
            label,
        };
        if seen.failed() {
            seen.tail = logs.first().map(|p| tail_of(p)).unwrap_or_default();
        }
        seen
    }

    /// 꺼 둔 작업 이름: plist 가 안 깔렸거나 `launchctl` 에 꺼짐. `launchctl` 을 못 부르면 깔린 것은 켜진 것으로 본다.
    pub fn off(&self) -> Vec<&'static str> {
        let disabled = run("launchctl", &["print-disabled", &self.domain]).map(|r| r.1).unwrap_or_default();
        JOBS.iter()
            .filter(|j| {
                let label = self.label(j);
                !self.plist(&label).is_file() || disabled_in(&disabled, &label)
            })
            .map(|j| j.name)
            .collect()
    }

    /// 허용 목록 전부. 깔리지 않은 것도 줄로 남는다(설치 안 됨).
    pub fn read(&self) -> Vec<Seen> {
        let disabled = run("launchctl", &["print-disabled", &self.domain]).map(|r| r.1).unwrap_or_default();
        JOBS.iter().map(|j| self.look(j, &disabled)).collect()
    }

    fn launchctl(&self, args: &[&str]) -> bool {
        let got = run("launchctl", args);
        if !got.as_ref().is_some_and(|g| g.0) {
            say!(
                "{} schedule launchctl {} 실패 {}",
                date::now_kst().iso(),
                args.join(" "),
                got.map_or("-".to_owned(), |g| g.1.trim().to_owned())
            );
            return false;
        }
        true
    }

    fn bootstrap(&self, path: &Path) -> bool {
        let p = path.to_string_lossy();
        for n in 0..BOOT_TRIES {
            if run("launchctl", &["bootstrap", &self.domain, &p]).is_some_and(|g| g.0) {
                return true;
            }
            if n + 1 < BOOT_TRIES {
                std::thread::sleep(BOOT_WAIT);
            }
        }
        self.launchctl(&["bootstrap", &self.domain, &p])
    }

    /// 바꾸기 한 번. `act` 는 on·off·time·every. 결과는 [`SAID`] 의 이름이다.
    pub fn apply(&self, name: &str, act: &str, h: &str, m: &str, every: &str) -> &'static str {
        let Some(job) = job_of(name) else { return "unknown" };
        let ok = match act {
            "on" | "off" => job.toggle,
            "time" => job.change == Change::Daily,
            "every" => job.change == Change::Every,
            _ => false,
        };
        if !ok {
            return "fixed";
        }
        let _held = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let disabled = run("launchctl", &["print-disabled", &self.domain]).map(|r| r.1).unwrap_or_default();
        let now = self.look(job, &disabled);
        if !now.installed {
            return "missing";
        }
        let path = self.plist(&now.label);
        let target = format!("{}/{}", self.domain, now.label);
        let stamp = date::now_kst().iso();
        match act {
            "on" => {
                if now.loaded && !now.disabled {
                    return "same";
                }
                if !self.launchctl(&["enable", &target]) || (!now.loaded && !self.bootstrap(&path)) {
                    return "cmd";
                }
                say!("{stamp} schedule {} 켬 (전: {})", now.label, if now.loaded { "불러옴, 꺼짐 표시" } else { "꺼짐" });
                "on"
            }
            "off" => {
                if !now.loaded && now.disabled {
                    return "same";
                }
                if now.running {
                    return "running";
                }
                if !self.launchctl(&["disable", &target]) || (now.loaded && !self.launchctl(&["bootout", &target])) {
                    return "cmd";
                }
                say!("{stamp} schedule {} 끔 (되돌리기: 이 화면에서 켜기)", now.label);
                "off"
            }
            _ => {
                let (key, value, flag, after) = if act == "time" {
                    let Some((h, m)) = hm_of(h, m) else { return "bad_time" };
                    if !matches!(now.plan, Plan::Daily(..)) {
                        return "shape";
                    }
                    if now.plan == Plan::Daily(h, m) {
                        return "same";
                    }
                    ("StartCalendarInterval", format!(r#"{{"Hour":{h},"Minute":{m}}}"#), "-json", Plan::Daily(h, m))
                } else {
                    let Some(n) = minutes_of(every) else { return "bad_every" };
                    if !matches!(now.plan, Plan::Every(..)) {
                        return "shape";
                    }
                    if now.plan == Plan::Every(u64::from(n) * 60) {
                        return "same";
                    }
                    ("StartInterval", (n * 60).to_string(), "-integer", Plan::Every(u64::from(n) * 60))
                };
                if now.running {
                    return "running";
                }
                let kept = self.backup.join(format!("{}.{}.plist", now.label, stamp.replace([':', '+'], "")));
                if fs::create_dir_all(&self.backup).and_then(|_| fs::copy(&path, &kept)).is_err() {
                    say!("{stamp} schedule {} 백업 실패 {}", now.label, kept.display());
                    return "cmd";
                }
                let p = path.to_string_lossy();
                if !run("plutil", &["-replace", key, flag, &value, &p]).is_some_and(|g| g.0) {
                    say!("{stamp} schedule {} plutil 실패", now.label);
                    return "cmd";
                }
                if now.loaded && !(self.launchctl(&["bootout", &target]) && self.bootstrap(&path)) {
                    // 새 일정으로 못 띄우면 옛 plist 로 되돌려 다시 띄운다
                    let _ = fs::copy(&kept, &path);
                    self.bootstrap(&path);
                    return "cmd";
                }
                say!("{stamp} schedule {} {key} {:?} -> {:?} (전 plist: {})", now.label, now.plan, after, kept.display());
                if act == "time" { "time" } else { "every" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_match_launchd_samples() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../launchd");
        let mut samples: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter_map(|n| n.strip_prefix("com.example.")?.strip_suffix(".plist").map(str::to_owned))
            .collect();
        let mut ours: Vec<String> = JOBS.iter().map(|j| j.name.to_owned()).collect();
        samples.sort();
        ours.sort();
        assert_eq!(ours, samples, "launchd/ 견본을 더하면 JOBS 에도 넣고 켜기, 끄기, 바꾸기를 정한다");
        for j in JOBS {
            if ["engram", "engram-statuspage", "engram-models", "engram-dump", "engram-prune", "pg-watchdog"].contains(&j.name) {
                assert!(!j.toggle && j.change == Change::No, "{} 는 보기만", j.name);
            }
        }
    }

    #[test]
    fn plans_from_plists() {
        let p = |s: &str| plan_of(&json::loads(s).unwrap());
        assert_eq!(p(r#"{"StartInterval":60}"#), Plan::Every(60));
        assert_eq!(p(r#"{"StartCalendarInterval":{"Hour":7,"Minute":30}}"#), Plan::Daily(7, 30));
        assert_eq!(p(r#"{"StartCalendarInterval":{"Minute":7}}"#), Plan::Hourly(7));
        assert_eq!(p(r#"{"StartCalendarInterval":{"Weekday":1,"Hour":7,"Minute":30}}"#), Plan::Other);
        assert_eq!(p(r#"{"StartCalendarInterval":[{"Hour":7,"Minute":30}]}"#), Plan::Other);
        assert_eq!(p(r#"{"KeepAlive":true}"#), Plan::Always);
        assert_eq!(p(r#"{"KeepAlive":false}"#), Plan::Nothing);
    }

    #[test]
    fn next_runs() {
        let now = date::Wall { date: date::Date::of("2026-11-29").unwrap(), h: 7, mi: 30, s: 0 };
        let d = |s: &str| date::Date::of(s).unwrap();
        assert_eq!(next_run(&Plan::Daily(7, 30), now), Some((d("2026-11-30"), 7, 30)));
        assert_eq!(next_run(&Plan::Daily(7, 31), now), Some((d("2026-11-29"), 7, 31)));
        assert_eq!(next_run(&Plan::Hourly(47), now), Some((d("2026-11-29"), 7, 47)));
        assert_eq!(next_run(&Plan::Hourly(7), now), Some((d("2026-11-29"), 8, 7)));
        let late = date::Wall { h: 23, mi: 50, ..now };
        assert_eq!(next_run(&Plan::Hourly(7), late), Some((d("2026-11-30"), 0, 7)));
        assert_eq!(next_run(&Plan::Every(60), now), None);
    }

    #[test]
    fn reads_launchctl_text() {
        let text = "gui/501/com.example.engram-agent-jobs = {\n\tactive count = 0\n\tstate = not running\n\truns = 12\n\tlast exit code = 1\n\tendpoints = {\n\t\tstate = active\n\t}\n}\n";
        assert_eq!(print_field(text, "state"), Some("not running"));
        assert_eq!(print_field(text, "runs"), Some("12"));
        assert_eq!(print_field(text, "last exit code"), Some("1"));
        let off = "disabled services = {\n\t\"com.example.engram-agent-jobs\" => disabled\n\t\"com.example.engram-agent-report\" => enabled\n\t\"com.example.old\" => true\n}\n";
        assert!(disabled_in(off, "com.example.engram-agent-jobs"));
        assert!(!disabled_in(off, "com.example.engram-agent-report"));
        assert!(disabled_in(off, "com.example.old"));
        assert!(!disabled_in(off, "com.example.engram-agent"));
    }

    #[test]
    fn inputs_are_bounded() {
        assert_eq!(hm_of("7", "30"), Some((7, 30)));
        assert_eq!(hm_of("23", "59"), Some((23, 59)));
        for (h, m) in [("24", "0"), ("7", "60"), ("-1", "0"), ("", "1"), ("007", "1"), ("7", "3 0")] {
            assert_eq!(hm_of(h, m), None, "{h}:{m}");
        }
        assert_eq!(minutes_of("1"), Some(1));
        assert_eq!(minutes_of("60"), Some(60));
        for s in ["0", "61", "", "1.5", "+5"] {
            assert_eq!(minutes_of(s), None, "{s}");
        }
    }

    #[test]
    fn unknown_or_fixed_jobs_are_refused_before_any_command() {
        // 명령을 부르기 전에 거절해야 한다: 없는 폴더·없는 영역이라도 답이 같다
        let l = Launchd::at("gui/0".into(), "com.none".into(), PathBuf::from("/nonexistent"), Path::new("/nonexistent"));
        assert_eq!(l.apply("../../evil", "on", "", "", ""), "unknown");
        assert_eq!(l.apply("engram", "off", "", "", ""), "fixed");
        assert_eq!(l.apply("engram-dump", "time", "3", "0", ""), "fixed");
        assert_eq!(l.apply("engram-agent-jobs", "time", "3", "0", ""), "fixed");
        assert_eq!(l.apply("engram-agent-report", "every", "", "", "5"), "fixed");
        assert_eq!(l.apply("engram-agent-report", "rm", "", "", ""), "fixed");
        for (code, _, _) in SAID {
            assert!(said(code).is_some());
        }
    }
}
