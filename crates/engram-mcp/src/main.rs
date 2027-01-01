//! `engram-mcp`. Engram MCP 의 stdio 전송(읽기 도구와 쓰기 도구 remember·capture·set·work_add·work_post·work_claim·work_done·work_report). 한 줄이 JSON-RPC 메시지 하나다. 포트를 열지 않는다. 몸통은 `lib.rs` 다.

use std::io::{BufRead, Write};

use engram_core::json::dumps;
use engram_mcp::{Door, NO_CLI, cli_path, handle};

/// 한 줄 읽고 한 줄 쓴다. 차례로 처리한다. stdin 이 닫히면 끝난다.
fn main() {
    let Some(cli) = cli_path() else {
        eprintln!("{NO_CLI}");
        std::process::exit(1);
    };
    let door = Door { cli: &cli, remote: None };
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        match stdin.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if let Some(reply) = handle(&door, &line) {
            let text = dumps(&reply, false, false) + "\n";
            if stdout.write_all(text.as_bytes()).and_then(|_| stdout.flush()).is_err() {
                std::process::exit(1);
            }
        }
    }
}
