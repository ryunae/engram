//! 듣는 곳은 127.0.0.1 과, `[status] tailnet = true` 이면 이 기기의 tailscale IPv4 다.
//! `[status] serve_port` 가 있으면 127.0.0.1 의 그 포트에 `tailscale serve`(HTTPS) 뒤의 문을 하나 더 연다. 그 문은 tailnet 쪽과 같이 읽기와 `edit_devices` 의 고치기만 된다.
//! 복원 점검 POST 는 127.0.0.1 쪽에서만 받고, 고치기는 127.0.0.1 과 `[status] edit_devices` 의 기기에서만 된다.

/// stderr 한 줄. `eprintln!` 은 쓰기가 실패하면 패닉하고, 릴리스는 패닉이 프로세스를 끝낸다.
macro_rules! say {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        // 줄을 먼저 만들어 한 번에 쓴다. `writeln!` 은 조각마다 따로 써서, 로그를 읽는 쪽이 쓰다 만 줄을 보거나 줄끼리 섞였다
        let _ = std::io::stderr().write_all(format!("{}\n", format_args!($($t)*)).as_bytes());
    }};
}

mod assets;
#[cfg(feature = "testing")]
mod calls;
mod cfg;
#[cfg(feature = "manuscript")]
mod compile;
mod date;
#[cfg(feature = "work")]
mod devscan;
mod drift;
mod drill;
mod edits;
mod http;
mod ics;
mod incidents;
mod launchd;
mod mathml;
mod mdhtml;
mod notes_days;
mod opens;
mod ops;
mod pages;
mod repeat;
mod restore;
mod screen;
mod tailnet;
mod tokens;
mod v;
mod zone;

use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;

use engram_core::json::Value;
use engram_core::url::urlparse;
use tokio::net::TcpListener;

use crate::http::Site;
use crate::ops::{Cfg, Ops};

const USAGE: &str = "usage: engram-statuspage [-h] --config CONFIG";

/// argparse 처럼 `--config 값`, `--config=값`, 줄인 이름을 받는다. 없으면 오류다.
fn config_flag(mut args: impl Iterator<Item = String>) -> Result<Option<String>, String> {
    let mut config = None;
    while let Some(arg) = args.next() {
        if arg == "-h" || arg == "--help" {
            return Ok(None);
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (arg, None),
        };
        if name.len() <= 2 || !"--config".starts_with(&name) {
            return Err(format!("unrecognized arguments: {name}"));
        }
        config = Some(inline.or_else(|| args.next()).ok_or("argument --config: expected one argument")?);
    }
    config.map(Some).ok_or_else(|| "the following arguments are required: --config".to_owned())
}

async fn start(path: &str) -> Result<u8, String> {
    let cfg = Cfg::load(path)?;
    let Ok(Value::Str(url)) = v::at(&cfg.v, "status_url") else { return Err("KeyError: status_url".to_owned()) };
    let u = urlparse(url).map_err(|_| "ValueError: status_url".to_owned())?;
    if u.hostname().as_deref() != Some("127.0.0.1") {
        let _ = writeln!(std::io::stdout(), "멈춤: status_url 은 127.0.0.1 만 허용(tailnet 은 [status] tailnet=true 로 따로 켬)");
        return Ok(2);
    }
    let tailnet = matches!(cfg.status("tailnet"), Ok(Some(Value::Bool(true))));
    let ops = Ops::new(cfg)?;
    let port = u.port().map_err(|_| "ValueError: Port".to_owned())?.ok_or("TypeError: 포트가 없음")?;
    let site = Arc::new(Site::new(ops.clone(), true, "127.0.0.1").map_err(|_| "시작하지 못함")?);
    let listener = TcpListener::bind(("127.0.0.1", port)).await.map_err(|ex| ex.to_string())?;
    say!("{} engram-statuspage 시작 127.0.0.1:{port}", date::now_kst().iso());
    if tailnet {
        tokio::spawn(tailnet::tailnet_loop(ops.clone(), port));
    }
    match serve_port(cfg_status(&ops, "serve_port"), port) {
        Ok(Some(sp)) => {
            let site = Arc::new(Site::served(ops.clone()).map_err(|_| "serve 쪽을 못 띄움")?);
            match TcpListener::bind(("127.0.0.1", sp)).await {
                Ok(l) => {
                    say!("{} serve 듣기 127.0.0.1:{sp} (tailscale serve 뒤, 고치기는 edit_devices 의 기기만)", date::now_kst().iso());
                    tokio::spawn(http::listen(l, site));
                }
                Err(ex) => say!("{} serve 묶기 실패 127.0.0.1:{sp} {ex}", date::now_kst().iso()),
            }
        }
        Ok(None) => {}
        Err(why) => say!("{} serve_port 설정이 틀려서 열지 않아요({why})", date::now_kst().iso()),
    }
    #[cfg(feature = "testing")]
    if let Some(port) = std::env::var("ENGRAM_TEST_TAILNET_PORT").ok().and_then(|p| p.parse::<u16>().ok()) {
        let site = Arc::new(Site::new(ops.clone(), false, "127.0.0.1").map_err(|_| "시험 tailnet 을 못 띄움")?);
        let listener = TcpListener::bind(("127.0.0.1", port)).await.map_err(|ex| ex.to_string())?;
        tokio::spawn(http::listen(listener, site));
    }
    http::listen(listener, site).await;
    Ok(0)
}

fn cfg_status(ops: &Ops, k: &str) -> Option<Value> {
    ops.cfg.status(k).ok().flatten().cloned()
}

/// `[status] serve_port`. 없으면 끈다. 1~65535 의 정수이고 127.0.0.1 쪽 포트와 달라야 한다.
fn serve_port(v: Option<Value>, main: u16) -> Result<Option<u16>, &'static str> {
    let Some(v) = v else { return Ok(None) };
    let Value::Int(n) = v else { return Err("정수가 아님") };
    match n.parse::<u16>() {
        Ok(p) if p != 0 && p != main => Ok(Some(p)),
        Ok(_) => Err("0 이거나 화면 포트와 같음"),
        Err(_) => Err("1~65535 밖"),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    #[cfg(feature = "testing")]
    if std::env::args().nth(1).as_deref() == Some("--calls") {
        calls::serve();
        return ExitCode::SUCCESS;
    }
    let path = match config_flag(std::env::args().skip(1)) {
        Ok(Some(path)) => path,
        Ok(None) => {
            let _ = writeln!(std::io::stdout(), "{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(ex) => {
            say!("{USAGE}\nengram-statuspage: error: {ex}");
            return ExitCode::from(2);
        }
    };
    match start(&path).await {
        Ok(code) => ExitCode::from(code),
        Err(ex) => {
            say!("engram-statuspage: {ex}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serve_port_is_checked() {
        let i = |n: &str| Some(Value::Int(n.to_owned()));
        assert_eq!(serve_port(None, 8766), Ok(None));
        assert_eq!(serve_port(i("8769"), 8766), Ok(Some(8769)));
        assert!(serve_port(i("8766"), 8766).is_err());
        assert!(serve_port(i("0"), 8766).is_err());
        assert!(serve_port(i("70000"), 8766).is_err());
        assert!(serve_port(Some(Value::str("8769")), 8766).is_err());
    }

    fn flags(args: &[&str]) -> Result<Option<String>, String> {
        config_flag(args.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn config_flag_like_argparse() {
        assert_eq!(flags(&["--config", "a"]), Ok(Some("a".to_owned())));
        assert_eq!(flags(&["--config=a"]), Ok(Some("a".to_owned())));
        assert_eq!(flags(&["--conf", "a"]), Ok(Some("a".to_owned())));
        assert!(flags(&[]).is_err() && flags(&["--config"]).is_err() && flags(&["--x", "a"]).is_err() && flags(&["a"]).is_err());
        assert_eq!(flags(&["-h"]), Ok(None));
    }
}
