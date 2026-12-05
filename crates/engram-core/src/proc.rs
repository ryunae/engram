//! `subprocess.run(capture_output=True, timeout=...)`.

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Debug)]
pub enum RunError {
    Timeout,
    Os(std::io::Error),
}

/// 출력 양쪽이 닫히고 프로세스가 끝나야 돌아온다. 시간이 다 되면 죽이고 Timeout 이다.
pub fn run(cmd: &mut Command, timeout: Duration) -> Result<Output, RunError> {
    let end = Instant::now() + timeout;
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(RunError::Os)?;
    let (tx, rx) = mpsc::channel();
    let readers: [(usize, Box<dyn Read + Send>); 2] =
        [(0, Box::new(child.stdout.take().expect("piped"))), (1, Box::new(child.stderr.take().expect("piped")))];
    for (which, mut pipe) in readers {
        let tx = tx.clone();
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            let _ = tx.send((which, buf));
        });
    }
    let mut bufs = [Vec::new(), Vec::new()];
    let waited = (|| {
        for _ in 0..2 {
            let left = end.checked_duration_since(Instant::now()).ok_or(RunError::Timeout)?;
            let (which, buf) = rx.recv_timeout(left).map_err(|_| RunError::Timeout)?;
            bufs[which] = buf;
        }
        loop {
            if let Some(status) = child.try_wait().map_err(RunError::Os)? {
                return Ok(status);
            }
            if Instant::now() >= end {
                return Err(RunError::Timeout);
            }
            thread::sleep(Duration::from_millis(2));
        }
    })();
    match waited {
        Ok(status) => {
            let [stdout, stderr] = bufs;
            Ok(Output { status, stdout, stderr })
        }
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(e)
        }
    }
}

/// `text=True` 의 디코딩. 줄바꿈이 `\n` 하나로 바뀐다. UTF-8 이 아니면 None 이다.
pub fn text(raw: &[u8]) -> Option<String> {
    Some(std::str::from_utf8(raw).ok()?.replace("\r\n", "\n").replace('\r', "\n"))
}
