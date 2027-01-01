//! 드라이브 우편함. 클라우드 스레드가 드라이브에 둔 JSON 파일을 작업판에 넣는다(`engram_ops::inbox`).
//!
//!   engram-inbox [--config F] [--check]
//!
//! launchd 가 2분마다 부른다(`launchd/com.example.engram-inbox.plist`, 입구 `bin/engram-inbox`). 설정에 `[inbox]` 가 없으면
//! 아무것도 안 하고 0 으로 끝난다. `--check` 는 API 를 부르지 않고 파일도 옮기지 않고 할 일만 적는다.
//! 맥 드라이브 앱이 이름만 내려 둔 파일도 읽을 때 받게 이 프로세스의 입출력 정책을 바꾼다(`inbox::fetch_on_read`).
//! 못 넣은 파일, 10분 넘게 남은 파일, 토큰 거절은 장애 기록 `inbox` 에 한 줄 남기고 1 로 끝난다. 설정이 틀리면 2.

use std::process::ExitCode;

use engram_cli::args::{Arg, Parser};
use engram_ops::inbox::{self, Conf};
use engram_ops::{err, out};

fn run() -> Result<u8, String> {
    let p = Parser {
        prog: "engram-inbox".to_owned(),
        about: "드라이브 우편함의 파일을 작업판에 넣는다",
        args: vec![
            engram_ops::help_arg(),
            Arg::opt("--config"),
            Arg::flag("--check").help("API 를 부르지 않고 파일도 옮기지 않는다. 할 일만 적는다"),
        ],
        sub: None,
    };
    let a = match engram_ops::parse(&p, &engram_ops::args()) {
        Ok(a) => a,
        Err(code) => return Ok(code as u8),
    };
    let config = a
        .str("config")
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| std::env::var("ENGRAM_CONFIG").ok().filter(|s| !s.is_empty()));
    let raw =
        engram_core::pyos::load_config(config.as_deref().unwrap_or(engram_cli::commands::DEFAULT_CONFIG)).map_err(|e| e.to_string())?;
    let Some(conf) = Conf::from_raw(&raw)? else { return Ok(0) };
    let check = a.on("check");
    // 드라이브에 이름만 있는 파일도 읽을 때 받는다(launchd 아래 기본값은 받지 않음)
    if let Err(e) = inbox::fetch_on_read() {
        out(&format!("WARN {e}"));
    }
    let Some(_held) = inbox::lock(&conf.state_dir)? else {
        out("BUSY 다른 engram-inbox 가 돌고 있음");
        return Ok(0);
    };
    let r = inbox::round(&conf, check);
    let stamp = engram_base::date::now_kst().iso();
    for line in &r.lines {
        out(&format!("{stamp} {line}"));
    }
    for f in &r.fails {
        out(&format!("{stamp} FAIL {f}"));
    }
    if !check {
        let text = if r.fails.is_empty() { "우편함 정상".to_owned() } else { r.fails.join("; ") };
        engram_base::incidents::record(&conf.state_dir, inbox::SOURCE, !r.fails.is_empty(), &text);
    }
    Ok(u8::from(!r.fails.is_empty()))
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            err(&format!("engram-inbox: {e}"));
            ExitCode::from(2)
        }
    }
}
