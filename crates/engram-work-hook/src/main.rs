//! 코딩 세션을 작업판에 잇는 훅. `engram-work-hook session-start|touch|stop|session-end`, 표준 입력으로 도구의 JSON 을 받는다.
//! Engram 은 코딩의 전제가 아니다. 무슨 일이 나도 종료 0 이고, 모든 길이 2초 안에 끝난다.
//! 말없이 넘어가지 않는 것은 하나다. 시작 안내(brief)를 못 받으면 봇이 기억 없이 일하는 줄 모르니 첫 줄에 알린다.
//! `session-start --format agy` 는 agy 가 받는 JSON 모양으로 낸다. 넣을 것이 없으면 `{}` 다.
//! 세션 값은 인자로만 넘긴다. 셸이 읽는 파일에 쓰지 않으므로 세션 값이 명령이 될 길이 없다.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engram_core::json::{Value, dumps, loads, loads_bytes};
use engram_core::proc::{self, RunError};
use engram_core::py::{self, str_of, truthy};
use engram_core::{fresh_actor, home, local_stamp, session_ok, tool_actor};

const WAIT: Duration = Duration::from_millis(1800);
const TOUCH_EVERY: f64 = 60.0;
const MARKER_DAYS: f64 = 7.0;
const LOG_TOP: u64 = 512 * 1024;
const ASK: &str = "PR을 만들었거나 main에 푸시한 뒤 작업판에 남긴 것이 없어요. 끝내기 전에 이 일을 \
    engram-cli work post <id> --pr <번호> --text '...' 로 남기세요. 잡은 일이 없으면 work list와 engram-cli find로 이미 있는 일\
    (사용자가 적은 할 일 포함)을 먼저 찾아 잡고, 없을 때만 work add로 만드세요. 배포, 결정, 남은 일도 같이 적으세요. \
    판에 올릴 것이 아니면(사소한 고침, 만들기 실패) 그대로 끝내도 됩니다. 이 알림은 한 번만 나옵니다.";

/// 여기서 그만둔다. 종료 0 으로 끝난다.
struct Quit;
type R<T> = Result<T, Quit>;

impl From<std::io::Error> for Quit {
    fn from(_: std::io::Error) -> Quit {
        Quit
    }
}

/// 코딩 세션의 이름표. CLI 와 같은 규칙이다. 도구를 모르면 이 훅을 처음 단 claude-code 다.
/// agy 는 세션 환경 변수를 주지 않으니 `--format agy` 로 안다.
fn hook_actor(agy: bool) -> String {
    match std::env::var("ENGRAM_ACTOR").ok().filter(|a| !a.is_empty()) {
        Some(name) => fresh_actor(&name),
        None if agy => "agy".to_owned(),
        None => tool_actor().unwrap_or("claude-code").to_owned(),
    }
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn mtime(meta: &fs::Metadata) -> R<f64> {
    Ok(meta.modified()?.duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()))
}

/// 값 없는 한 줄. 판이 비었을 때 훅이 안 돌았는지, API 가 꺼졌는지, 일이 없는지를 가른다.
fn note(home: &Path, event: &str, outcome: &str) {
    let log = home.join("engram/logs/work-hook.log");
    let write = || -> std::io::Result<()> {
        fs::create_dir_all(home.join("engram/logs"))?;
        if fs::metadata(&log).is_ok_and(|m| m.len() > LOG_TOP) {
            fs::write(&log, "")?;
        }
        let mut f = File::options().append(true).create(true).open(&log)?;
        f.write_all(format!("{} {event} {outcome}\n", local_stamp()).as_bytes())
    };
    let _ = write();
}

/// 이 명령이 물을 일을 만드나(true), 판에 써서 지우나(false). 상관없으면 None 이다.
/// ponytail: 따옴표를 안 푼다. 대상 없는 `git push` 와 스크립트 안의 PR 은 모른다.
fn asks(command: &str) -> Option<bool> {
    command.split(['\n', ';', '&', '|', '(', ')', '`']).rev().find_map(|part| asks_part(&py::split(part)))
}

fn asks_part(words: &[&str]) -> Option<bool> {
    let quoted = ['"', '\''];
    let is_env = |w: &&&str| {
        w.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    };
    let words = &words[words.iter().take_while(is_env).count()..];
    if words.starts_with(&["gh", "pr", "create"]) {
        return Some(true);
    }
    if words.first() == Some(&"git")
        && let Some(push) = words.iter().position(|w| *w == "push")
        && words[push + 1..]
            .iter()
            .filter(|w| !w.starts_with('-'))
            .any(|w| matches!(w.trim_matches(quoted).rsplit(':').next(), Some("main" | "master")))
    {
        return Some(true);
    }
    let wrote = words.windows(3).any(|w| {
        let cli = w[0].trim_matches(quoted);
        (cli.ends_with("engram-cli") || cli.starts_with('$'))
            && w[1] == "work"
            && ["add", "plan", "post", "done", "release"].contains(&w[2])
    });
    wrote.then_some(false)
}

struct Hook {
    event: String,
    session: String,
    cwd: Option<String>,
    stop_active: bool,
    command: Option<String>,
    agy: bool,
    actor: String,
    cli: String,
    home: PathBuf,
    state: PathBuf,
}

impl Hook {
    fn who(&self) -> [String; 4] {
        ["--actor".to_owned(), self.actor.clone(), "--session".to_owned(), self.session.clone()]
    }

    fn work(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.cli);
        cmd.arg("work").args(args).args(self.who());
        if let Some(cwd) = &self.cwd {
            cmd.current_dir(cwd);
        }
        cmd
    }

    /// 표준 출력을 돌려준다. 실패하면 None 이다.
    fn call(&self, args: &[&str]) -> R<Option<String>> {
        Ok(self.output(&mut self.work(args), &self.event)?.ok())
    }

    /// 표준 출력, 아니면 사람이 읽을 실패 이유.
    fn output(&self, cmd: &mut Command, event: &str) -> R<Result<String, String>> {
        let p = match proc::run(cmd, WAIT) {
            Ok(p) => p,
            Err(RunError::Timeout) => {
                note(&self.home, event, "timeout");
                return Ok(Err("시간 초과".to_owned()));
            }
            Err(RunError::Os(_)) => {
                note(&self.home, event, "no_cli");
                return Ok(Err("engram-cli 를 못 띄움".to_owned()));
            }
        };
        let out = proc::text(&p.stdout).ok_or(Quit)?;
        proc::text(&p.stderr).ok_or(Quit)?;
        let code = p.status.code().unwrap_or_else(|| -p.status.signal().unwrap_or(0));
        note(&self.home, event, &if code == 0 { "ok".to_owned() } else { format!("rc={code}") });
        Ok(if code == 0 { Ok(out) } else { Err(format!("종료 코드 {code}")) })
    }

    /// 규칙 노트와 확인된 기억(`brief --start`). 이 저장소 프로젝트의 전용 기억도 같이 온다. 봇이 brief 를 스스로 읽는 데 기대지 않고 대화에 넣는다.
    /// 못 받으면 이유를 돌려준다. brief 는 「자료예요」 줄을 늘 내니 빈 답도 실패다.
    fn brief(&self) -> Result<String, String> {
        let mut cmd = Command::new(&self.cli);
        cmd.args(["brief", "--start", "--actor", &self.actor]);
        // 세션 폴더에서 띄워야 그 저장소의 프로젝트 전용 기억이 실린다(brief 가 git remote 를 본다)
        if let Some(cwd) = &self.cwd {
            cmd.current_dir(cwd);
        }
        match self.output(&mut cmd, "brief") {
            Ok(Ok(out)) if out.trim().is_empty() => Err("빈 답".to_owned()),
            Ok(got) => got,
            Err(Quit) => Err("읽을 수 없는 답".to_owned()),
        }
    }

    fn marker(&self, suffix: &str) -> R<PathBuf> {
        fs::create_dir_all(&self.state)?;
        Ok(self.state.join(format!("{}.{suffix}", self.session)))
    }

    fn unmark(&self, suffix: &str) -> R<()> {
        match fs::remove_file(self.marker(suffix)?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Quit),
            _ => Ok(()),
        }
    }

    fn session_start(&self) -> R<()> {
        // 둘을 같이 돌려야 2초 안에 끝난다
        let (start, brief) = std::thread::scope(|s| {
            let brief = s.spawn(|| self.brief());
            (self.call(&["start"]), brief.join().unwrap_or_else(|_| Err("훅 오류".to_owned())))
        });
        let start = start.ok().flatten();
        let mut said = String::new();
        if let Err(why) = &brief {
            said.push_str(&format!("[Engram 시작 안내를 못 불러왔어요: {why}]\n"));
        }
        if let Some(out) = &start {
            said.push_str(out);
            // 영역·최근 결정은 싣지 않는다. Engram 에 쓰거나 찾을 때만 쓴다
            let what = if brief.is_ok() { "영역·최근 결정" } else { "영역·규칙·최근 결정" };
            said.push_str(&format!(
                "Engram 에 남기거나 찾기 전에 `{} brief --actor {}` 로 시작 안내({what})를 먼저 읽어요.\n",
                self.cli, self.actor
            ));
        }
        if let Ok(out) = &brief {
            said.push_str(out);
            if !out.ends_with('\n') {
                said.push('\n');
            }
        }
        if self.agy {
            let text = Value::dict([("systemMessage", Value::Str(said))]);
            let step = Value::dict([("systemMessage", text)]);
            emit(&dumps(&Value::dict([("injectSteps", Value::List(vec![step]))]), false, false));
        } else {
            emit(&said);
        }
        if start.is_some() {
            self.settle()?;
        }
        fs::create_dir_all(&self.state)?;
        let cut = now() - MARKER_DAYS * 86400.0;
        for old in fs::read_dir(&self.state)?.flatten() {
            // 두 세션이 같이 치우면 한쪽은 이미 없다
            if let Ok(meta) = old.path().symlink_metadata()
                && mtime(&meta).is_ok_and(|t| t < cut)
            {
                let _ = fs::remove_file(old.path());
            }
        }
        Ok(())
    }

    /// 머지된 PR 을 모든 저장소에서 뒤에서 맞춘다. 세션을 안 여는 저장소의 일도 여기서 끝난다.
    /// 기다리지 않고, 훅의 표준 출력을 물려주지 않는다. 도구가 그 끝을 기다리면 2초가 깨진다.
    fn settle(&self) -> R<()> {
        let mut cmd = self.work(&["settle", "--all"]);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // setsid 는 fork 뒤에 안전하다. 새 세션에서 돌린다
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        cmd.spawn()?;
        Ok(())
    }

    fn touch(&self) -> R<()> {
        if self.session.is_empty() {
            return Ok(());
        }
        match self.command.as_deref().and_then(asks) {
            Some(true) => fs::write(self.marker("ask")?, "")?,
            Some(false) => self.unmark("ask")?,
            None => {}
        }
        let mark = self.marker("touch")?;
        if mark.exists() && now() - mtime(&fs::metadata(&mark)?)? < TOUCH_EVERY {
            return Ok(());
        }
        File::options().create(true).append(true).open(&mark)?.set_modified(SystemTime::now())?;
        self.call(&["touch"])?;
        Ok(())
    }

    /// 글을 남기라고 일마다 한 번 알린다. Stop 은 턴마다 불리므로 세션마다 한 번이면 첫 턴에 소진된다.
    /// PR 을 만들거나 main 에 푸시하고 판에 안 썼으면 그것도 한 번 묻는다. 판을 못 읽으면 막지 않는다.
    fn stop(&self) -> R<()> {
        if self.session.is_empty() || self.stop_active {
            return Ok(());
        }
        let Some(raw) = self.call(&["unsaid", "--json"])? else { return Ok(()) };
        let rows = loads(if raw.is_empty() { "[]" } else { &raw }).map_err(|_| Quit)?;
        let mark = self.marker("stop")?;
        let told: BTreeSet<String> =
            if mark.exists() { py::split(&fs::read_to_string(&mark)?).into_iter().map(str::to_owned).collect() } else { BTreeSet::new() };
        let rows = match rows {
            Value::List(x) => x,
            Value::Dict(m) if m.is_empty() => Vec::new(),
            Value::Str(s) if s.is_empty() => Vec::new(),
            _ => return Err(Quit),
        };
        let mut fresh = Vec::new();
        for r in &rows {
            let Value::Dict(m) = r else { return Err(Quit) };
            if let Some(id @ (Value::Int(_) | Value::Bool(_))) = m.get("id") {
                let id = str_of(id);
                if !told.contains(&id) {
                    fresh.push(id);
                }
            }
        }
        let mut says = Vec::new();
        if !fresh.is_empty() {
            let all: BTreeSet<&str> = told.iter().map(String::as_str).chain(fresh.iter().map(String::as_str)).collect();
            fs::write(&mark, all.into_iter().collect::<Vec<_>>().join(" "))?;
            let ids = fresh.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(", ");
            says.push(format!(
                "작업판 일 {ids}에 잡은 뒤 남긴 글이 없어요. 끝내기 전에 engram-cli work post <id> --text '...' 로 인계를 남기거나 \
                              engram-cli work release <id> --text '...' 로 내려놓으세요. 이 알림은 일마다 한 번만 나옵니다."
            ));
        }
        if self.marker("ask")?.exists() {
            self.unmark("ask")?;
            note(&self.home, &self.event, "asked");
            says.push(ASK.to_owned());
        }
        if says.is_empty() {
            return Ok(());
        }
        let reason = Value::Str(says.join("\n\n"));
        emit(&dumps(&Value::dict([("decision", Value::str("block")), ("reason", reason)]), false, false));
        Ok(())
    }

    fn session_end(&self) -> R<()> {
        if self.session.is_empty() {
            return Ok(());
        }
        self.call(&["touch", "--end"])?;
        for suffix in ["touch", "stop", "ask"] {
            self.unmark(suffix)?;
        }
        Ok(())
    }
}

/// 뭔가 찍었나. agy 는 빈 출력 대신 `{}` 를 받아야 한다.
static SAID: AtomicBool = AtomicBool::new(false);

fn emit(text: &str) {
    SAID.store(true, Ordering::Relaxed);
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|_| out.flush());
}

fn run(event: String, agy: bool) -> R<()> {
    if !["session-start", "touch", "stop", "session-end"].contains(&event.as_str()) {
        return Ok(());
    }
    let mut raw = Vec::new();
    std::io::stdin().read_to_end(&mut raw)?;
    let data = if raw.is_empty() { Value::Dict(Default::default()) } else { loads_bytes(&raw).map_err(|_| Quit)? };
    let empty = Default::default();
    let data = if let Value::Dict(m) = &data { m } else { &empty };
    // agy 는 conversationId 로 준다
    let session = match data.get("session_id").or_else(|| data.get("conversationId")) {
        Some(Value::Str(s)) if session_ok(s) => s.clone(),
        _ => String::new(),
    };
    let cwd = match data.get("cwd") {
        Some(Value::Str(s)) if Path::new(s).is_dir() => Some(s.clone()),
        _ => None,
    };
    let command = match data.get("tool_input") {
        Some(Value::Dict(m)) => match m.get("command") {
            Some(Value::Str(s)) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    };
    let home = home().ok_or(Quit)?;
    let cli = std::env::var("ENGRAM_CLI")
        .ok()
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| home.join("engram/current/engram-cli").to_string_lossy().into_owned());
    let hook = Hook {
        stop_active: data.get("stop_hook_active").is_some_and(truthy),
        session,
        cwd,
        command,
        agy,
        actor: hook_actor(agy),
        cli,
        state: home.join("engram/state/work-hook"),
        home,
        event,
    };
    if !Path::new(&hook.cli).exists() {
        // 설정은 두 맥에 동기되는데 Engram 은 맥미니에만 있다
        return Ok(());
    }
    match hook.event.as_str() {
        "session-start" => hook.session_start(),
        "touch" => hook.touch(),
        "stop" => hook.stop(),
        _ => hook.session_end(),
    }
}

fn main() {
    // 릴리스는 패닉에 abort 한다. 훅은 무슨 일이 나도 종료 0 이다
    std::panic::set_hook(Box::new(|_| std::process::exit(0)));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let event = args.first().cloned().unwrap_or_default();
    let agy = event == "session-start" && args[1..].windows(2).any(|w| w == ["--format", "agy"]);
    let _ = run(event, agy);
    if agy && !SAID.load(Ordering::Relaxed) {
        emit("{}");
    }
    std::process::exit(0);
}
