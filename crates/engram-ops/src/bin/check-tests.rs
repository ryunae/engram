//! `bin/engram-check` 의 시험 단계. `cargo test --workspace --exclude engram-models --no-fail-fast` 와 같은 시험을
//! 한 번 빌드한 뒤 시험 실행 파일을 `ENGRAM_CHECK_JOBS`(기본 2)개씩 함께 돌린다. `cargo test` 는 실행 파일을 하나씩만 돌린다.
//!
//! 함께 돌려도 부딪히지 않게:
//! - 시험 DB(`rt_<tag>_<pid>_<순번>`)와 임시 폴더는 이미 프로세스마다 이름이 다르다.
//!   시작할 때 pid 가 죽은 시험 DB 만 치운다(`engram_testkit::db::sweep_dead`). 살아 있는 pid 의 것은 옆에서 도는 검사라 둔다.
//! - 포트: 동시에 도는 자리마다 `ENGRAM_TEST_PORT_SLOT=<자리>/<자리 수>` 를 주어 `free_port` 가 서로 다른 구간에서 고른다.
//! - Chrome: `ENGRAM_TEST_CHROME_LOCK` 파일 잠금으로 프로세스 사이에서도 한 번에 하나만 띄운다(지금 `cargo test` 와 같음).
//!   Chrome 을 띄운 실행 파일은 기록해 두고, 다음부터 그런 실행 파일 둘을 함께 잡지 않는다(잠금에서 자리를 놀리지 않게).
//! - 빌려 쓰는 실행 파일(`engram_testkit::proc::SHARED_BINS`)은 돌리기 전에 한 번에 빌드하고 `ENGRAM_TEST_BINS_PREBUILT` 를 준다.
//!   맥의 cargo 는 바뀐 게 없어도 빌드 때마다 실행 파일을 지우고 다시 복사해서, 시험이 저마다 빌드하면 옆 시험이 띄우다 실패한다.
//! - 오래 걸리는 실행 파일부터 잡는다. 걸린 시간은 `<target>/check-tests-times.tsv` 에 남겨 다음 검사가 쓴다.
//!
//! 실행 파일마다 출력을 모아 끝난 뒤 한꺼번에 찍는다(섞이지 않게). cargo 처럼 꾸러미 폴더에서, cargo 가 주는 환경을 주고 돌린다.
//! `ENGRAM_CHECK_FAILED=<파일>` 이면 실패한 시험을 줄마다 "<cargo test 인자>TAB<시험 이름>" 으로 적는다(이름을 못 읽으면 비움).
//! 종료 코드: 0 모두 통과, 101 시험 실패, 2 빌드 실패나 사용 오류.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use serde_json::Value;

/// `--workspace` 에서 빼는 꾸러미. 맥 전용 MLX 라 따로 돈다(README 「확인」).
const EXCLUDE: &str = "engram-models";
/// 걸린 시간을 모르는 실행 파일의 짐작(초).
const GUESS_SECS: f64 = 20.0;
const TIMES: &str = "check-tests-times.tsv";

/// 돌릴 것 하나. 시험 실행 파일 하나이거나, 문서 시험(`cargo test --doc`) 한 묶음.
#[derive(Clone, Debug)]
struct Job {
    /// `cargo test` 인자. 기록·다시 돌리기의 열쇠다. 예: `-p engram-statuspage --test edits`
    key: String,
    run: Run,
}

#[derive(Clone, Debug)]
enum Run {
    Exe { exe: PathBuf, dir: PathBuf, pkg: String, version: String, krate: String },
    Doc { pkgs: Vec<String> },
}

/// 지난 검사의 기록. 걸린 초와 Chrome 을 띄웠는지.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    secs: f64,
    chrome: bool,
}

struct Done {
    slot: usize,
    idx: usize,
    secs: f64,
    /// Chrome 잠금을 기다린 초. 다음 검사의 순서를 정할 때는 뺀다.
    waited: f64,
    ok: bool,
    chrome: bool,
    out: String,
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(101),
        Err(e) => {
            eprintln!("check-tests: {e}");
            ExitCode::from(2)
        }
    }
}

fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

fn run() -> Result<bool, String> {
    let jobs: usize = match std::env::var("ENGRAM_CHECK_JOBS") {
        Ok(v) => v.parse().ok().filter(|&n| n >= 1).ok_or(format!("ENGRAM_CHECK_JOBS 가 1 이상 숫자가 아니다: {v}"))?,
        Err(_) => 2,
    };
    // 강제로 죽은 지난 검사가 남긴 시험 DB 를 치운다. 못 치워도(설정·DB 없음) 시험은 돌린다
    match std::panic::catch_unwind(engram_testkit::db::sweep_dead) {
        Ok(n) => println!("check-tests: 죽은 프로세스가 남긴 시험 DB {n}개를 지웠다"),
        Err(_) => println!("check-tests: 남은 시험 DB 를 못 치웠다(위 글). 시험은 그대로 돌린다"),
    }
    let meta = metadata()?;
    let target = PathBuf::from(meta["target_directory"].as_str().ok_or("cargo metadata 에 target_directory 가 없다")?);
    let mut list = build(&meta)?;
    // 시험이 빌려 쓰는 실행 파일을 여기서 한 번에 빌드한다. 시험 도중의 cargo build 가 옆 시험이 띄우려는 파일을 지우지 않게
    let prebuilt = list.iter().find_map(|j| match &j.run {
        Run::Exe { exe, .. } => exe.parent().and_then(Path::parent).map(Path::to_path_buf),
        Run::Doc { .. } => None,
    });
    if let Some(profile) = &prebuilt {
        std::panic::catch_unwind(|| engram_testkit::proc::prebuild_bins(profile)).map_err(|_| "시험이 쓰는 실행 파일 빌드 실패(위 글)")?;
    }
    list.extend(doc_job(&meta));
    let times_path = target.join(TIMES);
    let mut seen = read_times(&fs::read_to_string(&times_path).unwrap_or_default());
    let order = plan(&list, &seen);
    let marks = target.join("check-tests-marks");
    let _ = fs::remove_dir_all(&marks);
    fs::create_dir_all(&marks).map_err(|e| format!("{}: {e}", marks.display()))?;
    let lock = target.join("check-tests-chrome.lock");
    println!("check-tests: 시험 실행 파일 {}개를 {jobs}개씩 함께 돌린다", list.len());

    let start = Instant::now();
    let (tx, rx) = mpsc::channel::<Done>();
    let mut waiting: Vec<usize> = order;
    let mut running: HashMap<usize, usize> = HashMap::new(); // 자리 → 일
    let mut failed: Vec<(String, Vec<String>)> = Vec::new();
    let mut took: Vec<(f64, String)> = Vec::new();
    while !waiting.is_empty() || !running.is_empty() {
        while running.len() < jobs {
            let busy: Vec<bool> = running.values().map(|&i| chrome_of(&list[i], &seen)).collect();
            let Some(pos) = pick(&waiting, |i| chrome_of(&list[i], &seen), &busy) else { break };
            let idx = waiting.remove(pos);
            let slot = (0..jobs).find(|s| !running.contains_key(s)).unwrap();
            running.insert(slot, idx);
            let (job, tx) = (list[idx].clone(), tx.clone());
            let mark = marks.join(format!("{idx}"));
            let env = vec![
                ("ENGRAM_TEST_PORT_SLOT".to_owned(), format!("{slot}/{jobs}")),
                ("ENGRAM_TEST_CHROME_LOCK".to_owned(), lock.display().to_string()),
                ("ENGRAM_TEST_CHROME_MARK".to_owned(), mark.display().to_string()),
            ]
            .into_iter()
            .chain(prebuilt.is_some().then(|| (engram_testkit::proc::PREBUILT_ENV.to_owned(), "1".to_owned())))
            .collect::<Vec<_>>();
            std::thread::spawn(move || {
                let t = Instant::now();
                let (ok, out) = exec(&job, &env);
                let (chrome, waited) = match fs::read_to_string(&mark) {
                    Ok(m) => (true, waited_secs(&m)),
                    Err(_) => (false, 0.0),
                };
                let _ = tx.send(Done { slot, idx, secs: t.elapsed().as_secs_f64(), waited, ok, chrome, out });
            });
        }
        let d = rx.recv().map_err(|e| format!("일꾼이 사라졌다: {e}"))?;
        running.remove(&d.slot);
        let job = &list[d.idx];
        println!(
            "     Running {} ({:.1}초{}{})",
            job.key,
            d.secs,
            match (d.chrome, d.waited >= 0.1) {
                (true, true) => format!(", Chrome, 잠금 대기 {:.1}초", d.waited),
                (true, false) => ", Chrome".into(),
                _ => String::new(),
            },
            if d.ok { "" } else { ", 실패" }
        );
        print!("{}", d.out);
        seen.insert(job.key.clone(), Seen { secs: (d.secs - d.waited).max(0.0), chrome: d.chrome });
        took.push((d.secs, job.key.clone()));
        if !d.ok {
            failed.push((job.key.clone(), failed_names(&d.out)));
        }
    }
    let _ = fs::remove_dir_all(&marks);
    if let Err(e) = fs::write(&times_path, write_times(&seen)) {
        eprintln!("check-tests: 걸린 시간을 못 남김 {}: {e}", times_path.display());
    }

    let wall = start.elapsed().as_secs_f64();
    let sum: f64 = took.iter().map(|t| t.0).sum();
    took.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("check-tests: 시험 {wall:.0}초 (하나씩 돌린 합 {sum:.0}초, {jobs}개씩). 오래 걸린 것:");
    for (s, k) in took.iter().take(8) {
        println!("  {s:6.1}초  {k}");
    }
    if let Ok(path) = std::env::var("ENGRAM_CHECK_FAILED") {
        fs::write(&path, failed_lines(&failed)).map_err(|e| format!("{path}: {e}"))?;
    }
    if failed.is_empty() {
        return Ok(true);
    }
    println!("check-tests: 실패 {}개", failed.len());
    for (k, names) in &failed {
        println!("  {k}{}", if names.is_empty() { String::new() } else { format!(": {}", names.join(", ")) });
    }
    Ok(false)
}

fn metadata() -> Result<Value, String> {
    let o = Command::new(cargo())
        .args(["metadata", "--no-deps", "--format-version", "1", "--locked"])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !o.status.success() {
        return Err("cargo metadata 실패".into());
    }
    serde_json::from_slice(&o.stdout).map_err(|e| format!("cargo metadata 출력: {e}"))
}

/// `cargo test --no-run` 으로 빌드하고 시험 실행 파일을 모은다. 빌드 출력(경고·오류)은 cargo 가 stderr 로 그린다.
fn build(meta: &Value) -> Result<Vec<Job>, String> {
    let pkgs: HashMap<&str, &Value> =
        meta["packages"].as_array().into_iter().flatten().filter_map(|p| Some((p["id"].as_str()?, p))).collect();
    let mut child = Command::new(cargo())
        .args(["test", "-j", "4", "--workspace", "--exclude", EXCLUDE, "--no-run", "--locked"])
        .arg("--message-format=json-render-diagnostics")
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cargo test --no-run: {e}"))?;
    let mut jobs = Vec::new();
    let mut keys = HashSet::new();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.map_err(|e| format!("cargo 출력: {e}"))?;
        let Ok(m) = serde_json::from_str::<Value>(&line) else { continue };
        if m["reason"] != "compiler-artifact" || m["profile"]["test"] != true {
            continue;
        }
        let (Some(exe), Some(p)) = (m["executable"].as_str(), m["package_id"].as_str().and_then(|id| pkgs.get(id))) else {
            continue;
        };
        let (pkg, tname) = (p["name"].as_str().unwrap_or_default(), m["target"]["name"].as_str().unwrap_or_default());
        let kind = m["target"]["kind"][0].as_str().unwrap_or_default();
        let key = format!("-p {pkg} {}", select(kind, tname));
        if !keys.insert(key.clone()) {
            continue;
        }
        let manifest = Path::new(p["manifest_path"].as_str().unwrap_or_default());
        jobs.push(Job {
            key,
            run: Run::Exe {
                exe: exe.into(),
                dir: manifest.parent().unwrap_or(Path::new(".")).to_path_buf(),
                pkg: pkg.into(),
                version: p["version"].as_str().unwrap_or_default().into(),
                krate: tname.replace('-', "_"),
            },
        });
    }
    let st = child.wait().map_err(|e| format!("cargo test --no-run: {e}"))?;
    if !st.success() {
        return Err(format!("시험 빌드 실패 ({st})"));
    }
    Ok(jobs)
}

/// 대상 종류에 맞는 `cargo test` 고르기 인자.
fn select(kind: &str, name: &str) -> String {
    match kind {
        "bin" | "test" | "example" | "bench" => format!("--{kind} {name}"),
        _ => "--lib".into(),
    }
}

/// 문서 시험이 있는 lib 꾸러미를 한 묶음으로. `cargo test` 가 하던 것을 빼먹지 않게 둔다.
fn doc_job(meta: &Value) -> Option<Job> {
    let pkgs: Vec<String> =
        meta["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["name"] != EXCLUDE)
            .filter(|p| {
                p["targets"].as_array().into_iter().flatten().any(|t| {
                    t["doctest"] == true && t["kind"].as_array().is_some_and(|k| k.iter().any(|k| k == "lib" || k == "proc-macro"))
                })
            })
            .filter_map(|p| p["name"].as_str().map(str::to_owned))
            .collect();
    (!pkgs.is_empty()).then(|| {
        let key = std::iter::once("--doc".to_owned()).chain(pkgs.iter().map(|p| format!("-p {p}"))).collect::<Vec<_>>().join(" ");
        Job { key, run: Run::Doc { pkgs } }
    })
}

/// 하나를 돌려 (통과, stdout·stderr 를 섞은 출력).
fn exec(job: &Job, env: &[(String, String)]) -> (bool, String) {
    let mut cmd = match &job.run {
        Run::Exe { exe, dir, pkg, version, krate } => {
            let mut c = Command::new(exe);
            c.current_dir(dir)
                .env("CARGO", cargo())
                .env("CARGO_MANIFEST_DIR", dir)
                .env("CARGO_MANIFEST_PATH", dir.join("Cargo.toml"))
                .env("CARGO_PKG_NAME", pkg)
                .env("CARGO_PKG_VERSION", version)
                .env("CARGO_CRATE_NAME", krate)
                .env("CARGO_PRIMARY_PACKAGE", "1");
            // cargo 처럼 빌드 폴더(target/<프로필>, 그 deps)를 동적 라이브러리 경로 앞에 둔다
            if let Some(profile) = exe.parent().and_then(Path::parent) {
                let var = if cfg!(target_os = "macos") { "DYLD_FALLBACK_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" };
                let mut paths = vec![profile.join("deps"), profile.to_path_buf()];
                paths.extend(std::env::var_os(var).map(|v| std::env::split_paths(&v).collect::<Vec<_>>()).unwrap_or_default());
                if let Ok(v) = std::env::join_paths(paths) {
                    c.env(var, v);
                }
            }
            c
        }
        Run::Doc { pkgs } => {
            let mut c = Command::new(cargo());
            c.args(["test", "-j", "4", "--locked", "--doc"]);
            for p in pkgs {
                c.args(["-p", p]);
            }
            c
        }
    };
    cmd.envs(env.iter().map(|(k, v)| (k, v))).stdin(Stdio::null());
    let (mut r, w) = match std::io::pipe() {
        Ok(p) => p,
        Err(e) => return (false, format!("파이프를 못 만듦: {e}\n")),
    };
    let w2 = match w.try_clone() {
        Ok(w2) => w2,
        Err(e) => return (false, format!("파이프를 못 만듦: {e}\n")),
    };
    cmd.stdout(w).stderr(w2);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (false, format!("못 띄움 {}: {e}\n", job.key)),
    };
    drop(cmd); // 쓰는 쪽을 닫아야 읽기가 끝난다
    // 시험이 띄우고 남긴 프로세스가 출력을 물려받아 쥐고 있을 수 있다. 실행 파일이 끝나면 잠깐만 더 읽고 만다
    let buf = Arc::new(Mutex::new(Vec::new()));
    let (eof_tx, eof_rx) = mpsc::channel::<()>();
    let b = Arc::clone(&buf);
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        while let Ok(n) = r.read(&mut chunk) {
            if n == 0 {
                break;
            }
            b.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&chunk[..n]);
        }
        let _ = eof_tx.send(());
    });
    let ok = child.wait().is_ok_and(|s| s.success());
    let _ = eof_rx.recv_timeout(Duration::from_secs(2));
    let out = std::mem::take(&mut *buf.lock().unwrap_or_else(|e| e.into_inner()));
    (ok, String::from_utf8_lossy(&out).into_owned())
}

fn chrome_of(job: &Job, seen: &HashMap<String, Seen>) -> bool {
    seen.get(&job.key).map_or_else(|| job.key.contains("--test browser_"), |s| s.chrome)
}

/// 오래 걸리는 것부터. 모르는 것은 짐작으로.
fn plan(list: &[Job], seen: &HashMap<String, Seen>) -> Vec<usize> {
    let secs = |i: usize| seen.get(&list[i].key).map_or(GUESS_SECS, |s| s.secs);
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|&a, &b| secs(b).total_cmp(&secs(a)).then(a.cmp(&b)));
    order
}

/// 기다리는 줄에서 다음에 잡을 자리. Chrome 을 띄우는 것이 이미 돌면 Chrome 을 띄우는 것은 건너뛴다.
/// 잡을 것이 없으면 `None`(지금 도는 것이 끝나기를 기다린다). 아무것도 안 돌면 무엇이든 잡는다.
fn pick(waiting: &[usize], chrome: impl Fn(usize) -> bool, busy: &[bool]) -> Option<usize> {
    if waiting.is_empty() {
        return None;
    }
    let chrome_busy = busy.iter().any(|&c| c);
    waiting.iter().position(|&i| !(chrome_busy && chrome(i)))
}

/// libtest 가 끝에 찍는 실패 이름. 마지막 "failures:" 아래 4칸 들여 쓴 이름만 모은다
/// (앞쪽 같은 머리 아래는 시험 출력이라 아무 글이나 있다).
fn failed_names(out: &str) -> Vec<String> {
    let (mut names, mut cur, mut inside) = (Vec::new(), Vec::new(), false);
    for line in out.lines() {
        if line == "failures:" {
            cur.clear();
            inside = true;
        } else if line.starts_with("test result: ") {
            if inside {
                names = std::mem::take(&mut cur);
            }
            inside = false;
        } else if inside
            && let Some(n) = line.strip_prefix("    ")
            && !n.is_empty()
            && !n.contains(' ')
        {
            cur.push(n.to_owned());
        }
    }
    names
}

/// 표시 파일의 줄마다 적힌 잠금 대기 밀리초의 합(초).
fn waited_secs(mark: &str) -> f64 {
    mark.lines().filter_map(|l| l.trim().parse::<f64>().ok()).sum::<f64>() / 1000.0
}

fn failed_lines(failed: &[(String, Vec<String>)]) -> String {
    let mut s = String::new();
    for (k, names) in failed {
        if names.is_empty() {
            s.push_str(&format!("{k}\t\n"));
        }
        for n in names {
            s.push_str(&format!("{k}\t{n}\n"));
        }
    }
    s
}

/// 줄마다 "<초>TAB<Chrome 0|1>TAB<열쇠>".
fn read_times(s: &str) -> HashMap<String, Seen> {
    s.lines()
        .filter_map(|l| {
            let mut f = l.splitn(3, '\t');
            let secs = f.next()?.parse().ok()?;
            let chrome = f.next()? == "1";
            Some((f.next()?.to_owned(), Seen { secs, chrome }))
        })
        .collect()
}

fn write_times(seen: &HashMap<String, Seen>) -> String {
    let mut rows: Vec<_> = seen.iter().collect();
    rows.sort_by(|a, b| a.0.cmp(b.0));
    rows.iter().map(|(k, s)| format!("{:.1}\t{}\t{k}\n", s.secs, if s.chrome { 1 } else { 0 })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_last_failures_list() {
        let out = "running 3 tests\ntest a ... FAILED\n\nfailures:\n\n---- a stdout ----\n    noise\nfailures:\n    a\n    m::b\n\ntest result: FAILED. 1 passed; 2 failed\n";
        assert_eq!(failed_names(out), ["a", "m::b"]);
        assert!(failed_names("thread main panicked\n").is_empty(), "이름 목록이 없으면 빈 목록(실행 파일 전체)");
    }

    #[test]
    fn lock_wait_from_mark() {
        assert_eq!(waited_secs(""), 0.0);
        assert_eq!(waited_secs("1500\n250\n"), 1.75);
    }

    #[test]
    fn failed_file_lines() {
        let f = vec![("-p x --test t".to_owned(), vec!["a".to_owned()]), ("-p y --lib".to_owned(), vec![])];
        assert_eq!(failed_lines(&f), "-p x --test t\ta\n-p y --lib\t\n");
    }

    #[test]
    fn times_round_trip() {
        let mut m = HashMap::new();
        m.insert("-p a --test b".to_owned(), Seen { secs: 12.5, chrome: true });
        m.insert("--doc -p a".to_owned(), Seen { secs: 3.0, chrome: false });
        assert_eq!(read_times(&write_times(&m)), m);
        assert!(read_times("bad line\n1.0\tx\n").is_empty());
    }

    #[test]
    fn longest_first_and_chrome_one_at_a_time() {
        let job = |k: &str| Job { key: k.into(), run: Run::Doc { pkgs: vec![] } };
        let list = [job("-p s --test small"), job("-p s --test browser_big"), job("-p s --test new")];
        let mut seen = HashMap::new();
        seen.insert(list[0].key.clone(), Seen { secs: 2.0, chrome: false });
        seen.insert(list[1].key.clone(), Seen { secs: 80.0, chrome: true });
        assert_eq!(plan(&list, &seen), [1, 2, 0], "모르는 것은 짐작 {GUESS_SECS}초");
        let chrome = |i: usize| chrome_of(&list[i], &seen);
        assert_eq!(pick(&[1, 2, 0], chrome, &[]), Some(0));
        assert_eq!(pick(&[1, 2, 0], chrome, &[true]), Some(1), "Chrome 이 돌면 Chrome 시험은 건너뛴다");
        assert_eq!(pick(&[1], chrome, &[true]), None);
        assert_eq!(pick(&[1], chrome, &[false]), Some(0));
        assert!(chrome_of(&job("-p s --test browser_x"), &HashMap::new()), "기록이 없으면 이름으로 짐작");
    }

    #[test]
    fn select_args() {
        assert_eq!(select("lib", "engram_core"), "--lib");
        assert_eq!(select("proc-macro", "m"), "--lib");
        assert_eq!(select("test", "edits"), "--test edits");
        assert_eq!(select("bin", "check-tests"), "--bin check-tests");
    }
}
