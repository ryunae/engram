//! 시뮬레이션 실행기. 단계를 고르면 시험 세계를 띄워 시나리오를 돌리고 판정해 보고서를 쓴다.
//!
//! 사용: cargo run -p engram-sim --example sim -- --config config/engram.toml --stage solo --seed 1
//! 보고서는 `tmp/sim/<시각>/report.md` 다. 어긴 규칙이 있으면 종료 1, 인자가 틀리면 2 다.

use std::sync::Arc;
use std::sync::mpsc::channel;

use engram_sim::run::{Row, STAGES, report, run_one};
use engram_sim::scenarios::{Scenario, find, stage_of};
use engram_sim::world::World;
use engram_testkit::time::Dt;

const USAGE: &str = "usage: sim [-h] --config CONFIG --stage {solo,same,mixed,fault,day,limit,work} [--scale SCALE] [--seed SEED] [--scenario SCENARIO] [--people] [--own-cluster] [--minutes MINUTES]";

struct Args {
    config: String,
    stage: String,
    scale: usize,
    seed: u64,
    scenario: Option<String>,
    people: bool,
    own_cluster: bool,
    minutes: f64,
}

/// argparse 처럼 `--이름 값` 과 `--이름=값` 을 받는다.
fn parse() -> Result<Args, String> {
    let mut a = Args {
        config: String::new(),
        stage: String::new(),
        scale: 3,
        seed: 1,
        scenario: None,
        people: false,
        own_cluster: false,
        minutes: 20.0,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) => (n.to_owned(), Some(v.to_owned())),
            None => (arg, None),
        };
        let mut value = || inline.clone().or_else(|| it.next()).ok_or(format!("argument {name}: expected one argument"));
        let num = |v: String| v.parse::<f64>().map_err(|_| format!("argument {name}: invalid value: '{v}'"));
        match name.as_str() {
            "-h" | "--help" => return Err(String::new()),
            "--config" => a.config = value()?,
            "--stage" => a.stage = value()?,
            "--scale" => a.scale = num(value()?)? as usize,
            "--seed" => a.seed = num(value()?)? as u64,
            "--scenario" => a.scenario = Some(value()?),
            "--minutes" => a.minutes = num(value()?)?,
            "--people" => a.people = true,
            "--own-cluster" => a.own_cluster = true,
            other => return Err(format!("unrecognized arguments: {other}")),
        }
    }
    if a.config.is_empty() || a.stage.is_empty() {
        return Err("the following arguments are required: --config, --stage".into());
    }
    if !STAGES.contains(&a.stage.as_str()) {
        return Err(format!("argument --stage: invalid choice: '{}'", a.stage));
    }
    Ok(a)
}

/// 실행기만 파일 수 한도를 올린다. API 는 이미 운영과 같은 한도로 뜬다.
fn raise_nofile() {
    // SAFETY: 이 프로세스의 한도만 읽고 바꾼다
    unsafe {
        let mut r: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut r) == 0 {
            r.rlim_cur = r.rlim_max.min(8192);
            libc::setrlimit(libc::RLIMIT_NOFILE, &r);
        }
    }
}

enum Msg {
    Done(Result<Vec<Row>, String>),
    Signal(i32),
}

fn main() {
    engram_sim::people::serve_if_asked();
    let a = match parse() {
        Ok(a) => a,
        Err(e) if e.is_empty() => {
            println!("{USAGE}");
            return;
        }
        Err(e) => {
            eprintln!("{USAGE}\nsim: error: {e}");
            std::process::exit(2);
        }
    };
    let picked: Vec<&'static Scenario> = match &a.scenario {
        Some(id) => match find(id) {
            Some(s) => vec![s],
            None => {
                eprintln!("sim: error: 모르는 시나리오 {id}");
                std::process::exit(2);
            }
        },
        None => stage_of(&a.stage).into_iter().filter(|s| a.people || !s.people).collect(),
    };
    if (a.stage == "limit" || a.scale >= 8) && !a.own_cluster {
        println!("멈춤: 규모 8 이상과 한계 찾기는 --own-cluster 로만 돈다. 운영과 연결 한도를 나눠 쓰면 안 된다");
        std::process::exit(2);
    }
    // SAFETY: 아직 스레드가 하나다. testkit 의 바탕 설정이 이 값을 읽는다
    unsafe { std::env::set_var("ENGRAM_TEST_CONFIG", &a.config) };
    let signals = engram_sim::stop_signals();
    let actors: Vec<String> = (1..=30).map(|i| format!("bot-{i:02}")).collect();
    let mut world = World::open(&actors, a.own_cluster, matches!(a.stage.as_str(), "fault" | "day" | "limit"));
    raise_nofile();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/sim").join(Dt::now_kst().fmt("%Y%m%d-%H%M%S"));
    std::fs::create_dir_all(&folder).unwrap();
    world.seed(a.seed);
    (world.people, world.scale, world.minutes) = (a.people, a.scale, a.minutes);
    let world = Arc::new(world);
    let (tx, rx) = channel();
    let (w, seed, sig_tx) = (world.clone(), a.seed, tx.clone());
    std::thread::spawn(move || {
        for s in signals {
            let _ = sig_tx.send(Msg::Signal(s));
        }
    });
    let run = std::thread::spawn(move || {
        let rows =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| picked.iter().map(|s| run_one(s, &w, seed)).collect::<Vec<Row>>()));
        let _ = tx.send(Msg::Done(rows.map_err(|e| engram_sim::panic_text(&e))));
    });
    match rx.recv() {
        Ok(Msg::Done(got)) => {
            let _ = run.join();
            drop(world); // 판 스레드가 끝났으니 마지막 참조다. 프로세스, DB, 폴더를 치운다
            let rows = got.unwrap_or_else(|e| {
                eprintln!("sim: 판정 중에 멈췄다: {e}");
                std::process::exit(1);
            });
            println!("{}", report(&a.stage, a.seed, a.scale, &rows, &folder));
            println!("보고서: {}", folder.join("report.md").canonicalize().unwrap_or(folder.join("report.md")).display());
            std::process::exit(if rows.iter().all(|r| r.ok) { 0 } else { 1 });
        }
        Ok(Msg::Signal(s)) => {
            // 멈춰도 시험 프로세스와 DB 를 치운다
            world.abort();
            std::process::exit(128 + s);
        }
        Err(_) => unreachable!("신호 스레드가 보내는 쪽을 쥐고 있다"),
    }
}
