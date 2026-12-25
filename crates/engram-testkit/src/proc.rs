//! 실행 파일 찾기와 띄우기.

use std::collections::HashMap;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// 시험 실행 파일이 사는 `target/<profile>`. 시험 파일은 그 아래 `deps/` 에 있다.
pub fn profile_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    exe.parent().and_then(|d| d.parent()).unwrap().to_path_buf()
}

/// 시험이 빌려 쓰는 다른 크레이트의 실행 파일 전부: (꾸러미, 실행 파일, 기능).
/// `check-tests` 가 시험 실행 파일을 함께 돌리기 전에 이것들을 한 번에 빌드한다([`prebuild_bins`]).
/// `cargo_bin`·`cargo_bin_with` 로 새 실행 파일을 쓰면 여기에도 적는다. 빠지면 `check-tests` 에서 그 시험이 까닭을 찍고 멈춘다.
pub const SHARED_BINS: &[(&str, &str, &[&str])] = &[
    ("engram-api", "engram", &[]),
    ("engram-cli", "engram-cli", &[]),
    ("engram-mcp", "engram-mcp", &[]),
    ("engram-ops", "engram-migrate", &[]),
    ("engram-restore", "engram-restore-check", &[]),
    ("engram-share", "engram-share", &[]),
    ("engram-statuspage", "engram-statuspage", &[]),
    ("engram-statuspage", "engram-statuspage", &["testing"]),
];

/// 이 값이 있으면 [`SHARED_BINS`] 가 이미 빌드돼 있다. 시험은 `cargo build` 를 다시 부르지 않고 그 파일을 쓴다.
pub const PREBUILT_ENV: &str = "ENGRAM_TEST_BINS_PREBUILT";

/// 다른 크레이트의 실행 파일. `CARGO_BIN_EXE_*` 는 자기 크레이트 것만 주므로 `cargo build -p` 로 만든다.
/// 시험을 돌리는 동안 cargo 는 `target` 잠금을 놓고 있어 막히지 않는다. 이미 새것이면 빌드 없이 끝난다.
pub fn cargo_bin(package: &str, bin: &str) -> PathBuf {
    cargo_bin_with(package, bin, &[])
}

/// 기능을 켠 실행 파일. 바깥 `cargo test` 의 실행 파일(`target/<profile>/<이름>`)을 덮지 않게
/// 기능 묶음마다 따로 둔 `target/testkit-bins/<기능>` 에 빌드한다. 처음 한 번은 의존을 새로 빌드한다.
///
/// 맥에서 cargo 는 바뀐 게 없어도 `cargo build` 때마다 실행 파일을 지우고 다시 복사한다(하드링크 대신 복사라
/// 「같은 파일」 검사를 못 넘긴다). 그래서 시험 실행 파일 둘이 함께 돌 때 한쪽의 빌드가 다른 쪽이 띄우려는
/// 파일을 잠깐 없앤다(「No such file or directory」). `check-tests` 는 미리 빌드하고 [`PREBUILT_ENV`] 를 주어
/// 시험 도중에는 아무도 빌드하지 않게 한다.
pub fn cargo_bin_with(package: &str, bin: &str, features: &[&str]) -> PathBuf {
    static BUILT: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);
    let id = format!("{bin} {}", bins_tag(features));
    let mut built = BUILT.lock().unwrap_or_else(|e| e.into_inner());
    let map = built.get_or_insert_with(HashMap::new);
    if let Some(p) = map.get(&id) {
        return p.clone();
    }
    let dir = profile_dir();
    let p = if std::env::var_os(PREBUILT_ENV).is_some() {
        let p = bin_path(&dir, bin, features);
        assert!(
            p.is_file(),
            "미리 빌드한 실행 파일이 없음: {}. engram_testkit::proc::SHARED_BINS 에 (\"{package}\", \"{bin}\", {features:?}) 를 적는다",
            p.display()
        );
        p
    } else {
        build_bin(&dir, package, bin, features)
    };
    map.insert(id, p.clone());
    p
}

/// [`SHARED_BINS`] 를 모두 빌드한다. `profile_dir` 는 시험 실행 파일이 사는 `target/<profile>` 이다.
pub fn prebuild_bins(profile_dir: &Path) {
    for (package, bin, features) in SHARED_BINS {
        build_bin(profile_dir, package, bin, features);
    }
}

fn bins_tag(features: &[&str]) -> String {
    if features.is_empty() { "plain".to_owned() } else { features.join("+") }
}

fn bin_path(profile_dir: &Path, bin: &str, features: &[&str]) -> PathBuf {
    let target = profile_dir.parent().unwrap().join("testkit-bins").join(bins_tag(features));
    target.join(profile_dir.file_name().unwrap()).join(bin)
}

fn build_bin(profile_dir: &Path, package: &str, bin: &str, features: &[&str]) -> PathBuf {
    let target = profile_dir.parent().unwrap().join("testkit-bins").join(bins_tag(features));
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cmd.args(["build", "-q", "-p", package, "--bin", bin, "--target-dir"]).arg(&target);
    if !features.is_empty() {
        cmd.args(["--features", &features.join(",")]);
    }
    if profile_dir.file_name().is_some_and(|n| n == "release") {
        cmd.arg("--release");
    }
    cmd.current_dir(env!("CARGO_MANIFEST_DIR"));
    let status = cmd.status().unwrap();
    assert!(status.success(), "cargo build -p {package} --bin {bin} {features:?} 실패");
    let p = bin_path(profile_dir, bin, features);
    assert!(p.is_file(), "실행 파일이 없음: {}", p.display());
    p
}

/// 빈 포트. OS 는 놓은 포트를 다음 바깥 연결(DB, HTTP)에 바로 다시 주므로 그 구간(49152 이상)을 피해
/// 20000~44999(리눅스는 20000~31999)에서 고르고, 한 시험 실행 안에서는 같은 포트를 두 번 주지 않는다.
/// 비었는지는 묶어(bind) 보지 않고 연결해 본다. 묶은 소켓은 그 순간 옆 시험이 띄운 프로세스가 물려받을 수 있고
/// (macOS 는 소켓을 만든 뒤에 따로 「실행 때 닫기」를 붙인다), 그러면 그 프로세스가 사는 동안 포트가 잡혀서
/// 이 포트로 띄운 서버가 「Address already in use」로 죽는다. 연결만 해 보는 소켓은 물려 가도 포트를 잡지 않는다.
/// 고른 뒤 쓰기까지 사이에 다른 프로그램이 잡을 수는 있다.
/// 시험 실행 파일 여럿을 함께 돌릴 때(`check-tests`)는 `ENGRAM_TEST_PORT_SLOT=<자리>/<자리 수>` 로 구간을 나눠
/// 함께 도는 실행 파일끼리 같은 포트를 고르지 않게 한다.
pub fn free_port() -> u16 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    // 리눅스는 임시 포트가 32768 부터라 그 아래에서만 고른다. 그 구간에서 고르면 나가는 연결이 먼저 잡아 서버가 못 뜬다
    const SPAN: u32 = if cfg!(target_os = "linux") { 12000 } else { 25000 };
    let (lo, span) = port_slot(std::env::var("ENGRAM_TEST_PORT_SLOT").ok().as_deref(), SPAN);
    let start = std::process::id().wrapping_mul(7919); // 시험 실행마다 다른 곳에서 시작한다
    (0..span)
        .map(|_| 20000 + (lo + start.wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed)) % span) as u16)
        .find(|&p| TcpStream::connect(("127.0.0.1", p)).is_err())
        .expect("20000 부터의 구간에 빈 포트가 없다")
}

/// `<자리>/<자리 수>` 로 `0..span` 을 나눈 (시작, 길이). 없거나 잘못 쓰면 구간 전체.
fn port_slot(v: Option<&str>, span: u32) -> (u32, u32) {
    let parsed = v.and_then(|v| {
        let (i, n) = v.split_once('/')?;
        let (i, n): (u32, u32) = (i.parse().ok()?, n.parse().ok()?);
        (n >= 1 && i < n && span / n >= 100).then(|| (i * (span / n), span / n))
    });
    parsed.unwrap_or((0, span))
}

/// 운영 포트는 시험이 쓰지 않는다.
pub fn assert_not_live(port: u16) {
    assert!(![8765, 8766, 8768].contains(&port), "운영 포트 {port} 는 시험에 쓰지 않는다");
}

/// 띄운 프로세스. 값이 사라질 때 죽이고 기다린다.
pub struct Proc(pub Child);

impl Proc {
    /// 바깥의 `ENGRAM_TOKEN`·`ENGRAM_TOKEN_FILE` 은 넘기지 않는다. 실제 토큰이 시험 API 에 가면 `bad_token` 으로 깨진다.
    pub fn spawn(cmd: &mut Command) -> Proc {
        cmd.env_remove("ENGRAM_TOKEN").env_remove("ENGRAM_TOKEN_FILE");
        Proc(cmd.spawn().unwrap_or_else(|e| panic!("못 띄움 {cmd:?}: {e}")))
    }

    /// 이미 끝났으면 종료 코드.
    pub fn exited(&mut self) -> Option<i32> {
        self.0.try_wait().ok().flatten().map(|s| s.code().unwrap_or(-1))
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// 포트가 연결을 받을 때까지 기다린다. 프로세스가 먼저 죽으면 실패한다.
pub fn wait_port(p: &mut Proc, port: u16, within: Duration) {
    let end = Instant::now() + within;
    while Instant::now() < end {
        if let Some(code) = p.exited() {
            panic!("포트 {port} 를 열기 전에 끝남: 종료 {code}");
        }
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("포트 {port} 가 {within:?} 안에 안 열림");
}

#[cfg(test)]
mod tests {
    use super::{free_port, port_slot};
    use std::collections::HashSet;

    /// 한 시험 실행 안에서 같은 포트를 두 번 주지 않고, OS 가 바깥 연결에 쓰는 49152 이상을 피한다.
    #[test]
    fn free_port_never_repeats_and_avoids_ephemeral() {
        let ports: Vec<u16> = (0..300).map(|_| free_port()).collect();
        assert_eq!(ports.iter().collect::<HashSet<_>>().len(), ports.len(), "같은 포트를 두 번 줬다");
        assert!(
            ports.iter().all(|&p| p < 49152),
            "OS 임시 포트 구간: {:?}",
            ports.iter().filter(|&&p| p >= 49152).take(5).collect::<Vec<_>>()
        );
    }

    /// 함께 도는 자리끼리 구간이 겹치지 않고, 잘못 쓴 값은 구간 전체로 돌아간다.
    #[test]
    fn port_slots_do_not_overlap() {
        assert_eq!(port_slot(None, 25000), (0, 25000));
        assert_eq!(port_slot(Some("0/2"), 25000), (0, 12500));
        assert_eq!(port_slot(Some("1/2"), 25000), (12500, 12500));
        assert_eq!(port_slot(Some("2/3"), 12000), (8000, 4000));
        for bad in ["", "1", "2/2", "a/2", "0/0", "0/1000"] {
            assert_eq!(port_slot(Some(bad), 12000), (0, 12000), "{bad:?}");
        }
    }
}
