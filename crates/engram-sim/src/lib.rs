//! 시뮬레이션. 봇 여럿과 사람이 같은 Engram 을 동시에 쓰는 상황을 시험 DB 에서 재현한다.
//!
//! 실제 API, 상태 화면, CLI, MCP, Chrome 을 띄우고, 봇은 대본대로 움직여 모든 호출을 장부에 적는다. 판이 끝나면 판정기가 장부와 DB 를 맞춰 본다.
//! 실DB 와 운영 포트(8765, 8766, 8768)는 건드리지 않는다. 모델 서버는 가짜를 쓴다. 실행은 `examples/sim.rs` 다.

pub mod actors;
pub mod check;
pub mod people;
pub mod rng;
pub mod run;
pub mod scenarios;
pub mod world;

use std::any::Any;
use std::sync::mpsc::{Receiver, channel};

/// 패닉 값의 글.
pub fn panic_text(e: &Box<dyn Any + Send>) -> String {
    e.downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "알 수 없는 패닉".into())
}

/// SIGINT, SIGTERM 을 받으면 신호 번호를 보낸다. 다른 스레드를 띄우기 전에 부른다(그 스레드들이 막힌 신호를 물려받는다).
/// 띄우는 자식 프로세스는 Rust 가 신호 막기를 풀고 띄운다.
pub fn stop_signals() -> Receiver<i32> {
    let (tx, rx) = channel();
    // SAFETY: 신호 모음은 이 함수 안의 지역 값이고, 막기는 이 스레드에만 건다
    let set = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    };
    std::thread::spawn(move || {
        loop {
            let mut sig = 0;
            // SAFETY: 막아 둔 신호를 기다린다
            if unsafe { libc::sigwait(&set, &mut sig) } == 0 && tx.send(sig).is_err() {
                return;
            }
        }
    });
    rx
}
