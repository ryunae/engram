//! `engram-restore-check`. 0 통과, 1 점검 실패, 2 시작 안 함.
//! 점검 코드는 화면 버튼과 같은 `restore.rs` 다.

#[allow(dead_code)]
mod cfg;
#[allow(dead_code)]
mod date;
#[allow(dead_code)]
mod restore;
#[allow(dead_code)]
mod v;

/// `restore.rs` 가 `crate::ops::Cfg` 를 본다. 화면의 나머지는 이 실행 파일에 넣지 않는다.
mod ops {
    pub use crate::cfg::Cfg;
}

use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;

use engram_cli::Stop;
use engram_core::json::Value;
use engram_core::py;
use engram_core::pyos::PyErr;

use crate::cfg::Cfg;
use crate::restore::RestoreCheck;
use crate::v::{at, str_of};

const USAGE: &str = "usage: engram-restore-check [-h] [--config CONFIG]";

fn say(line: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

fn complain(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// argparse 처럼 `--config 값`, `--config=값`, 줄인 이름을 받는다.
fn config_flag(mut args: impl Iterator<Item = String>, default: String) -> Result<Option<String>, String> {
    let mut config = default;
    while let Some(arg) = args.next() {
        if arg == "-h" || arg == "--help" {
            return Ok(None);
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name.to_owned(), Some(value.to_owned())),
            _ => (arg, None),
        };
        if name.len() <= 2 || !"--config".starts_with(&name) {
            return Err(format!("unrecognized arguments: {name}"));
        }
        config = inline.or_else(|| args.next()).ok_or("argument --config: expected one argument")?;
    }
    Ok(Some(config))
}

/// `load_config(path)`. 실패 글은 `KeyError: ...` 같은 예외 글이다.
fn load(path: &str) -> Result<Cfg, PyErr> {
    Ok(Cfg::of(engram_core::pyos::load_config(path)?))
}

/// `except (OSError, ValueError, KeyError)` 가 잡는 글인지. 잡으면 `{type}: {e}` 모양으로.
fn caught(text: &str) -> Option<String> {
    if let Some(key) = text.strip_prefix("KeyError: ") {
        return Some(format!("KeyError: {}", py::repr(&Value::str(key))));
    }
    text.starts_with("ValueError: ").then(|| text.to_owned())
}

fn run(path: &str) -> Result<u8, String> {
    let cfg = match load(path) {
        Ok(cfg) => cfg,
        Err(e) => {
            say(&format!("시작 안 함: 설정 이상 {e}"));
            return Ok(2);
        }
    };
    let rc = match RestoreCheck::new(Arc::new(cfg)) {
        Ok(rc) => rc,
        Err(Stop::Crash(text)) => match caught(&text) {
            Some(line) => {
                say(&format!("시작 안 함: 설정 이상 {line}"));
                return Ok(2);
            }
            None => return Err(text),
        },
        Err(_) => return Err("설정".to_owned()),
    };
    let text = |s: Stop| match s {
        Stop::Crash(t) | Stop::Input(t) | Stop::Say(t) => t,
        Stop::Api(..) => "ApiError".to_owned(),
    };
    let Some(lock) = rc.try_lock().map_err(text)? else {
        rc.lock_busy().map_err(text)?;
        say("시작 안 함: lock");
        return Ok(2);
    };
    let Some(res) = rc.run_locked(lock).map_err(text)? else {
        say("시작 안 함(RESTORE-ALERT 참고)");
        return Ok(2);
    };
    let ok = py::truthy(at(&res, "ok").map_err(text)?);
    let step = str_of(at(&res, "failed_step").map_err(text)?);
    let secs = str_of(at(&res, "seconds").map_err(text)?);
    say(&format!("{} failed_step={step} secs={secs}", if ok { "통과" } else { "실패" }));
    Ok(if ok { 0 } else { 1 })
}

fn main() -> ExitCode {
    let default = std::env::var("ENGRAM_CONFIG").unwrap_or_else(|_| "~/engram/config/engram.toml".to_owned());
    let path = match config_flag(std::env::args().skip(1), default) {
        Ok(Some(path)) => path,
        Ok(None) => {
            say(USAGE);
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            complain(&format!("{USAGE}\nengram-restore-check: error: {e}"));
            return ExitCode::from(2);
        }
    };
    match run(&path) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            complain(&format!("engram-restore-check: {e}"));
            ExitCode::from(1)
        }
    }
}
