//! Rust 시험이 함께 쓰는 장치. `check`, 임시 폴더, 시험 DB, 실행 파일 띄우기, HTTP.
//!
//! 안전: 시험 DB 이름은 `rt_` 로 시작해야 하고 `knowledge`, `engram_restore_check` 는 거부한다.
//! 설정 파일은 읽기만 한다. 띄운 프로세스와 시험 DB 는 값이 사라질 때(패닉 포함) 멈추고 지운다.

pub mod browser;
pub mod db;
pub mod fake;
pub mod http;
pub mod proc;
pub mod time;

use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub use serde_json::{Value, json};

/// 확인 모음. 확인을 다 돌린 뒤 값이 사라질 때 실패를 한꺼번에 알린다.
pub struct Checks {
    file: &'static str,
    results: Vec<(String, bool)>,
}

impl Checks {
    pub fn new(file: &'static str) -> Checks {
        Checks { file, results: Vec::new() }
    }

    pub fn check(&mut self, name: impl Display, cond: bool) -> bool {
        self.check_d(name, cond, "")
    }

    pub fn check_d(&mut self, name: impl Display, cond: bool, detail: impl Display) -> bool {
        let (name, detail) = (name.to_string(), detail.to_string());
        let tail = if detail.is_empty() { String::new() } else { format!(" — {detail}") };
        println!("{} {name}{tail}", if cond { "PASS" } else { "FAIL" });
        self.results.push((name, cond));
        cond
    }

    pub fn count(&self) -> usize {
        self.results.len()
    }
}

impl Drop for Checks {
    fn drop(&mut self) {
        let failed: Vec<&str> = self.results.iter().filter(|r| !r.1).map(|r| r.0.as_str()).collect();
        println!("합계({}): {}/{} 통과", self.file, self.results.len() - failed.len(), self.results.len());
        if !failed.is_empty() && !std::thread::panicking() {
            panic!("{} 실패 {}개:\n  {}", self.file, failed.len(), failed.join("\n  "));
        }
    }
}

/// 임시 폴더. 성공하면 지우고, 패닉 중이면 남겨 자리를 알린다.
pub struct Tmp(PathBuf);

static SEQ: AtomicU32 = AtomicU32::new(0);

/// 프로세스 안에서 겹치지 않는 꼬리표. `<pid>_<순번>`.
pub fn unique() -> String {
    format!("{}_{}", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed))
}

impl Tmp {
    pub fn new(prefix: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("{prefix}-{}", unique()));
        std::fs::create_dir_all(&p).unwrap();
        // macOS 의 /var → /private/var 처럼 링크를 푼 자리를 쓴다. 실행 파일이 realpath 로 비교한다
        Tmp(p.canonicalize().unwrap())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, p: impl AsRef<Path>) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("시험 폴더를 남김: {}", self.0.display());
        } else {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// 출력의 마지막 빈 줄 아닌 줄.
pub fn last_line(out: &str) -> &str {
    out.trim().lines().last().unwrap_or("")
}
