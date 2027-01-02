//! 화면 크레이트의 몸통. 실행 파일 `engram-statuspage` 는 `src/bin` 에서 이 라이브러리의 `server::main` 을 부르기만 한다.
//! 공유 서버(`engram-share`)와 복원 점검(`engram-restore-check`)은 화면을 꺼도 돌아야 해서 자기 크레이트로 옮겼다(12/25).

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
#[cfg(feature = "manuscript")]
mod compile;
#[cfg(feature = "work")]
mod devscan;
mod drill;
mod edits;
mod http;
mod launchd;
mod note_export;
mod opens;
mod ops;
mod outside;
mod pages;
mod pics;
mod screen;
pub mod server;
mod tailnet;
mod v;

// 화면 밖으로 옮긴 조각. 화면 코드는 예전처럼 `crate::이름` 으로 부른다.
// 날짜·시간대·설정·장애 기록은 `engram-base`, 본문 마크다운 변환기는 `engram-mdhtml`, 복원 점검은 `engram-restore`,
// 일정 구독과 반복 규칙은 `engram-ics` 다.
use engram_band::{draw_days, save_fails, tokens};
use engram_base::{cfg, date, incidents, zone};
use engram_ics::repeat;
use engram_mdhtml as mdhtml;
use engram_restore as restore;
