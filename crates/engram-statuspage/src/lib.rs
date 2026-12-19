//! 화면 크레이트의 몸통. 실행 파일 셋(`engram-statuspage`·`engram-restore-check`·`engram-share`)은 `src/bin` 에서
//! 이 라이브러리의 `server::main`·`restore_check::main`·`share_server::main` 을 부르기만 한다.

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
mod draw_days;
mod drift;
mod drill;
mod edits;
mod hilite;
mod http;
mod ics;
mod incidents;
mod launchd;
mod mathml;
mod mdhtml;
mod note_export;
mod opens;
mod ops;
mod pages;
mod repeat;
mod restore;
pub mod restore_check;
mod save_fails;
mod screen;
pub mod server;
pub mod share_server;
mod tailnet;
mod tokens;
mod v;
mod zone;
