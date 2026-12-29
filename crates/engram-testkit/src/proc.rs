//! 실행 파일 찾기와 띄우기.

use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions, TryLockError};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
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

/// [`free_port`] 가 잠가 쥐는 포트 수(가장 최근에 고른 것부터).
const HOLD: usize = 32;

/// 빈 포트. OS 는 놓은 포트를 다음 바깥 연결(DB, HTTP)에 바로 다시 주므로 그 구간(49152 이상)을 피해
/// 20000~44999(리눅스는 20000~31999)에서 고르고, 한 시험 실행 안에서는 같은 포트를 두 번 주지 않는다.
/// 비었는지는 묶어(bind) 보지 않고 연결해 본다. 묶은 소켓은 그 순간 옆 시험이 띄운 프로세스가 물려받을 수 있고
/// (macOS 는 소켓을 만든 뒤에 따로 「실행 때 닫기」를 붙인다), 그러면 그 프로세스가 사는 동안 포트가 잡혀서
/// 이 포트로 띄운 서버가 「Address already in use」로 죽는다. 연결만 해 보는 소켓은 물려 가도 포트를 잡지 않는다.
/// 시험 실행 파일 여럿을 함께 돌릴 때(`check-tests`)는 `ENGRAM_TEST_PORT_SLOT=<자리>/<자리 수>` 로 구간을 나눠
/// 함께 도는 실행 파일끼리 같은 포트를 고르지 않게 한다.
/// 자리를 나눠도 같은 기기에서 검사 둘이 함께 돌면(작업 폴더 둘, 맥 세션 둘) 둘 다 같은 자리를 쓴다. 포트를 고르고 서버가
/// 묶기까지는 시험 DB 를 만드는 동안 몇 초가 걸리고, 그 사이 옆 검사가 같은 포트를 골라 먼저 묶으면 이쪽 서버가
/// 「Address already in use」로 끝난다(12/29 sim 시험). 그래서 고른 포트마다 임시 폴더의 `engram-test-ports/<포트>` 파일을
/// 잠가 쥐고(`claim`, 파일은 남고 잠금만 풀린다), 다른 시험 프로세스가 쥔 포트는 아직 아무도 듣지 않아도 건너뛴다.
/// 쥐는 것은 가장 최근에 고른 `HOLD` 개까지다. 맥은 프로세스가 열 수 있는 파일 수의 기본 한도가 256 이라 고른 포트를
/// 모두 쥐면 시험이 파일을 못 연다. 오래전에 고른 포트는 이미 서버가 묶어서 연결해 보기로 걸러진다.
/// 시험 밖의 프로그램이 고른 뒤 쓰기까지 사이에 잡을 수는 여전히 있다.
pub fn free_port() -> u16 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    static HELD: Mutex<VecDeque<File>> = Mutex::new(VecDeque::new());
    // 리눅스는 임시 포트가 32768 부터라 그 아래에서만 고른다. 그 구간에서 고르면 나가는 연결이 먼저 잡아 서버가 못 뜬다
    const SPAN: u32 = if cfg!(target_os = "linux") { 12000 } else { 25000 };
    let (lo, span) = port_slot(std::env::var("ENGRAM_TEST_PORT_SLOT").ok().as_deref(), SPAN);
    let start = std::process::id().wrapping_mul(7919); // 시험 실행마다 다른 곳에서 시작한다
    let ports = (0..span).map(|_| 20000 + (lo + start.wrapping_add(NEXT.fetch_add(1, Ordering::Relaxed)) % span) as u16);
    let (port, held) = pick(ports_dir(), ports).expect("20000 부터의 구간에 빈 포트가 없다");
    let mut kept = HELD.lock().unwrap_or_else(|e| e.into_inner());
    kept.extend(held);
    while kept.len() > HOLD {
        kept.pop_front(); // 가장 오래된 잠금부터 놓는다
    }
    port
}

/// 후보 가운데 다른 시험 프로세스가 쥐지 않았고 아무도 듣지 않는 첫 포트와 그 잠금 파일.
fn pick(dir: Option<&Path>, mut ports: impl Iterator<Item = u16>) -> Option<(u16, Option<File>)> {
    ports.find_map(|p| {
        let held = match dir.map(|d| claim(d, p)) {
            Some(Claim::Taken) => return None,
            Some(Claim::Mine(f)) => Some(f),
            Some(Claim::NoLock) | None => None,
        };
        // 듣는 이가 있으면 잠금은 여기서 놓는다
        TcpStream::connect(("127.0.0.1", p)).is_err().then_some((p, held))
    })
}

/// 포트 잠금 파일을 두는 폴더. 만들지 못하면 잠그지 않고 연결해 보기만 한다.
fn ports_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir().join("engram-test-ports");
        std::fs::create_dir_all(&d).ok().map(|()| d)
    })
    .as_deref()
}

enum Claim {
    /// 이 프로세스가 잠갔다. 파일을 쥐고 있는 동안 다른 프로세스는 이 포트를 고르지 않는다.
    Mine(File),
    /// 살아 있는 다른 시험 프로세스(또는 이 프로세스의 다른 고르기)가 쥐고 있다.
    Taken,
    /// 파일을 열거나 잠그지 못했다(권한, 잠금을 모르는 파일 체계). 잠금 없이 연결만 본다.
    NoLock,
}

/// `dir/<포트>` 파일을 열어 기다리지 않고 잠근다. 잠금은 프로세스가 끝나면(죽어도) OS 가 푼다.
/// 열린 파일은 실행 때 닫혀 띄운 서버가 물려받지 않는다.
fn claim(dir: &Path, port: u16) -> Claim {
    let Ok(f) = OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(port.to_string())) else {
        return Claim::NoLock;
    };
    match f.try_lock() {
        Ok(()) => Claim::Mine(f),
        Err(TryLockError::WouldBlock) => Claim::Taken,
        Err(TryLockError::Error(_)) => Claim::NoLock,
    }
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
    use super::{Claim, HOLD, claim, free_port, pick, port_slot, ports_dir};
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

    /// 누가 쥔 포트 파일은 다시 잠기지 않고, 쥔 쪽이 놓으면(프로세스가 끝나면) 다시 잠긴다.
    /// 같은 프로세스 안이어도 따로 연 파일끼리는 다른 프로세스처럼 부딪힌다.
    #[test]
    fn claimed_port_is_skipped_until_released() {
        let dir = std::env::temp_dir().join(format!("engram-test-ports-claim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = claim(&dir, 30001);
        assert!(matches!(first, Claim::Mine(_)), "처음 잠그기");
        assert!(matches!(claim(&dir, 30001), Claim::Taken), "쥔 포트를 또 줬다");
        assert!(matches!(claim(&dir, 30002), Claim::Mine(_)), "다른 포트는 따로");
        drop(first);
        assert!(matches!(claim(&dir, 30001), Claim::Mine(_)), "놓은 뒤 다시 잠그기");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 쥐는 잠금은 최근 `HOLD` 개까지라 파일 수 한도에 닿지 않는다. 그보다 앞에 고른 포트의 잠금은 풀려 있다.
    #[test]
    fn only_recent_ports_stay_claimed() {
        let ports: Vec<u16> = (0..HOLD + 8).map(|_| free_port()).collect();
        let dir = ports_dir().expect("잠금 폴더");
        assert!(matches!(claim(dir, ports[0]), Claim::Mine(_)), "오래된 잠금을 놓지 않았다");
    }

    /// 다른 프로세스가 쥔 포트와 누가 듣는 포트는 건너뛰고, 고른 포트는 잠근 채 돌려준다.
    #[test]
    fn pick_skips_claimed_and_listening_ports() {
        let dir = std::env::temp_dir().join(format!("engram-test-ports-pick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let listening = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let busy = listening.local_addr().unwrap().port();
        let (a, b) = (busy.wrapping_add(1), busy.wrapping_add(2));
        let Claim::Mine(other) = claim(&dir, a) else { panic!("옆 프로세스 대신 잠그기") };
        let (got, held) = pick(Some(&dir), [a, busy, b].into_iter()).expect("빈 포트");
        assert_eq!(got, b, "쥔 포트({a})나 듣는 포트({busy})를 줬다");
        assert!(held.is_some(), "고른 포트를 잠그지 않았다");
        assert!(matches!(claim(&dir, b), Claim::Taken), "고른 포트가 옆 프로세스에 열려 있다");
        drop((other, held));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
