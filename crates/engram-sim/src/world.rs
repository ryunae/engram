//! 시뮬레이션의 세계. 시험 DB 나 따로 띄운 Postgres 위에 실제 API 와 상태 화면을 띄우고 씨앗을 넣는다.
//!
//! - 실DB 는 건드리지 않는다. DB 는 testkit 이 `rt_sim_*` 이름으로 만들고 지운다. 포트는 빈 것을 고른다.
//! - 실행 파일은 testkit 이 따로 둔 target 에 빌드한다. 화면은 루프백 tailnet 포트가 있는 `testing` 빌드다.
//! - 모델 서버는 가짜(이 프로세스 안의 HTTP 서버)다. 멈춤은 접속은 받고 답하지 않는 것으로 흉내 낸다.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use engram_core::pg::{Pg, lit_str};
use engram_testkit::db::{TestDb, admin, base, block};
use engram_testkit::fake::{Fake, Reply};
use engram_testkit::proc::{Proc, assert_not_live, cargo_bin, cargo_bin_with, free_port, wait_port};
use engram_testkit::{Tmp, Value, http, json};
use indexmap::IndexMap;

use crate::rng::Rng;

pub const OWNER: &str = "user";
pub const PHONE: &str = "nFAKEPHONE0CNTRL";
pub const AREAS: [&str; 4] = ["건강", "가족", "집안일", "공부"];

/// 씨앗 데이터. 이름 → 항목 번호는 넣은 차례를 지킨다.
#[derive(Default)]
pub struct Seeded {
    pub areas: IndexMap<String, i64>,
    pub projects: IndexMap<String, i64>,
    pub clients: IndexMap<String, i64>,
    pub tasks: Vec<i64>,
    pub notes: Vec<i64>,
    pub events: Vec<i64>,
}

/// 실행 파일 자리. 처음 한 번 빌드한다.
pub struct Bins {
    pub api: PathBuf,
    pub screen: PathBuf,
    pub cli: PathBuf,
    pub mcp: PathBuf,
}

impl Bins {
    fn build() -> Bins {
        Bins {
            api: cargo_bin("engram-api", "engram"),
            screen: cargo_bin_with("engram-statuspage", "engram-statuspage", &["testing"]),
            // engram-mcp 는 옆에 있는 engram-cli 를 부른다. 둘 다 같은 폴더(plain)에 빌드된다
            cli: cargo_bin("engram-cli", "engram-cli"),
            mcp: cargo_bin("engram-mcp", "engram-mcp"),
        }
    }
}

/// 운영과 연결 한도를 나눠 쓰지 않는 Postgres. 임시 폴더에 만들고 닫을 때 멈춘다.
struct Cluster {
    data: PathBuf,
    sock: PathBuf,
    port: u16,
}

/// 가짜 모델 서버. `hung` 이면 접속은 받고 답하지 않는다.
struct Models {
    _fake: Fake,
    hung: Arc<AtomicBool>,
}

pub struct World {
    pub db: String,
    pub conf: PathBuf,
    pub host: String,
    pub epoch: i64,
    pub api: u16,
    pub local: u16,
    pub tailnet: u16,
    pub owner: &'static str,
    pub seeded: Seeded,
    pub people: bool,
    pub scale: usize,
    pub minutes: f64,
    pub bins: Bins,
    models_port: u16,
    with_models: bool,
    pg: Pg,
    pg_bin: PathBuf,
    procs: Mutex<[Option<Proc>; 2]>,
    models: Mutex<Option<Models>>,
    cluster: Option<Cluster>,
    test_db: Option<TestDb>,
    work: Option<Tmp>,
}

/// 독이 든 잠금도 연다. 시나리오가 패닉해도 판정과 정리는 돈다.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `Popen.terminate()` 뒤 5초 기다리고, 안 끝나면 죽인다.
pub fn terminate(mut p: Proc) {
    unsafe { libc::kill(p.0.id() as i32, libc::SIGTERM) };
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end && p.exited().is_none() {
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn s(v: &str) -> toml::Value {
    toml::Value::String(v.to_owned())
}

fn path_value(p: &Path) -> toml::Value {
    s(&p.to_string_lossy())
}

fn table(raw: &mut toml::Table, k: &str) -> toml::Table {
    raw.get(k).and_then(toml::Value::as_table).cloned().unwrap_or_default()
}

fn models_reply(req: &engram_testkit::fake::Req, hung: &AtomicBool) -> Option<Reply> {
    while hung.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(50));
    }
    if req.method == "GET" {
        return Some(Reply::json(200, &json!({"ok": true})));
    }
    std::thread::sleep(Duration::from_millis(20));
    let n = req.json()["texts"].as_array().map_or(0, Vec::len);
    Some(if req.path == "/embed" {
        Reply::json(200, &json!({"vectors": vec![vec![1.0 / 32.0; 1024]; n]}))
    } else {
        Reply::json(200, &json!({"scores": vec![0.5; n]}))
    })
}

impl World {
    /// 세계를 연다. `actors` 는 설정의 `engram_actors` 에 더할 봇 이름이다.
    pub fn open(actors: &[String], own_cluster: bool, models: bool) -> World {
        let cfg = base();
        let ports: Vec<u16> = (0..if own_cluster { 5 } else { 4 }).map(|_| free_port()).collect();
        ports.iter().for_each(|&p| assert_not_live(p));
        let (api, local, tailnet, models_port) = (ports[0], ports[1], ports[2], ports[3]);
        let work = Tmp::new("sim");
        let mut raw = toml::Table::new();
        for k in ["db", "epoch", "primary_host", "paths"] {
            if let Some(v) = cfg.raw.get(k) {
                raw.insert(k.into(), v.clone()); // 모듈과 개인 설정은 시뮬레이션에 싣지 않는다
            }
        }
        let name = format!("rt_sim_{}", engram_testkit::unique());
        let mut db = table(&mut raw, "db");
        db.insert("name".into(), s(&name));
        if own_cluster {
            db.insert("port".into(), toml::Value::Integer(ports[4].into()));
        }
        let mut paths = table(&mut raw, "paths");
        for k in ["state_dir", "backup_dir", "tmp_dir", "log_dir"] {
            paths.insert(k.into(), path_value(work.path()));
        }
        let tailscale = engram_testkit::fake::tailscale(work.path());
        let status: toml::Table = [
            ("tailnet".to_owned(), toml::Value::Boolean(false)),
            ("tailscale_bin".to_owned(), path_value(&tailscale)),
            ("edit_devices".to_owned(), toml::Value::Array(vec![s(PHONE)])),
        ]
        .into_iter()
        .collect();
        let mut everyone = vec![s(OWNER), s("seed")];
        everyone.extend(actors.iter().map(|a| s(a)));
        let over = [
            ("engram_url", s(&format!("http://127.0.0.1:{api}"))),
            ("status_url", s(&format!("http://127.0.0.1:{local}"))),
            ("engram_allowed_hosts", toml::Value::Array(Vec::new())),
            ("engram_actors", toml::Value::Array(everyone)),
            ("owner_actor", s(OWNER)),
            ("db", toml::Value::Table(db.clone())),
            ("paths", toml::Value::Table(paths)),
            ("status", toml::Value::Table(status)),
            ("models", toml::Value::Boolean(false)), // 운영 모델 서버는 쓰지 않는다. models 면 가짜 서버를 붙인다
        ];
        for (k, v) in over {
            raw.insert(k.into(), v);
        }
        if models {
            raw.insert("models_url".into(), s(&format!("http://127.0.0.1:{models_port}")));
        }
        let conf = work.join("engram.toml");
        std::fs::write(&conf, raw.to_string()).unwrap();
        std::fs::write(work.join("whois-as"), "phone").unwrap();
        let (pg_bin, bins) = (cfg.pg_bin(), Bins::build());
        let cluster = own_cluster.then(|| start_cluster(&pg_bin, cfg.db_user(), work.path(), ports[4]));
        let test_db = if own_cluster { None } else { Some(TestDb::named(&name)) };
        let w = World {
            db: name.clone(),
            conf: conf.clone(),
            host: cfg.primary_host().to_owned(),
            epoch: cfg.epoch(),
            api,
            local,
            tailnet,
            owner: OWNER,
            seeded: Seeded::default(),
            people: false,
            scale: 3,
            minutes: 20.0,
            bins,
            models_port,
            with_models: models,
            pg: Pg::new(&db, Some(&name)).unwrap(),
            pg_bin,
            procs: Mutex::new([None, None]),
            models: Mutex::new(None),
            cluster,
            test_db,
            work: Some(work),
        };
        if w.cluster.is_some() {
            w.admin("postgres", &format!("create database {name} owner {}", cfg.db_user()));
            w.admin(&name, "create extension vector; create extension pgroonga");
        }
        let out = Command::new(cargo_bin("engram-ops", "engram-migrate"))
            .args(["--config", &conf.to_string_lossy(), "--db", &name])
            .output()
            .unwrap();
        assert!(out.status.success(), "마이그레이션 실패: {}", String::from_utf8_lossy(&out.stdout));
        if models {
            w.start_models();
        }
        w.restart_api();
        w.start_screen_again();
        w
    }

    pub fn work(&self) -> &Path {
        self.work.as_ref().unwrap().path()
    }

    pub fn pg_bin(&self) -> &Path {
        &self.pg_bin
    }

    pub fn cluster_port(&self) -> Option<u16> {
        self.cluster.as_ref().map(|c| c.port)
    }

    /// psql 이 이 세계의 Postgres 에 닿는 인자. 공유 Postgres 면 빈 목록이다.
    pub fn psql_args(&self) -> Vec<String> {
        match &self.cluster {
            Some(c) => vec!["-h".into(), c.sock.to_string_lossy().into_owned(), "-p".into(), c.port.to_string()],
            None => Vec::new(),
        }
    }

    /// 이 맥 사용자로 psql.
    pub fn admin(&self, db: &str, sql: &str) -> String {
        if self.cluster.is_none() {
            return admin(db, sql).unwrap_or_else(|e| panic!("{e}"));
        }
        let out = Command::new(self.pg_bin.join("psql"))
            .args(self.psql_args())
            .args(["-X", "-At", "-v", "ON_ERROR_STOP=1", "-d", db, "-c", sql])
            .output()
            .unwrap();
        assert!(out.status.success(), "admin psql 실패: {}", String::from_utf8_lossy(&out.stderr).trim());
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    // ---- DB(앱 사용자) ----

    /// 값 하나. 없으면 빈 글.
    pub fn scalar(&self, sql: &str) -> String {
        block(self.pg.scalar(sql)).unwrap_or_else(|e| panic!("SQL 실패 {e:?}: {sql}"))
    }

    /// 행 목록.
    pub fn rows(&self, select: &str) -> Vec<Value> {
        let v = block(self.pg.json(select)).unwrap_or_else(|e| panic!("SQL 실패 {e:?}: {select}"));
        serde_json::from_str::<Value>(&engram_core::json::dumps(&v, false, false)).unwrap().as_array().cloned().unwrap_or_default()
    }

    pub fn run(&self, sql: &str) {
        block(self.pg.run(sql)).unwrap_or_else(|e| panic!("SQL 실패 {e:?}: {sql}"));
    }

    fn call(&self, sql: &str) -> Value {
        let s = self.scalar(sql);
        serde_json::from_str(&s).unwrap_or_else(|e| panic!("JSON 이 아님({e}): {s}"))
    }

    /// `test_core_db.Core.capture`.
    pub fn capture(&self, items: &Value, key: &str, text: &str, actor: &str) -> Value {
        self.call(&format!(
            "select core.capture({}, {}, {}, {}, 'user', {}, {}::jsonb, null)",
            lit_str(&self.host),
            self.epoch,
            lit_str(actor),
            lit_str(key),
            lit_str(text),
            lit_str(&items.to_string())
        ))
    }

    /// `test_core_db.Core.update`.
    pub fn update(&self, id: i64, version: i64, changes: &Value, actor: &str) -> Value {
        self.call(&format!(
            "select core.update_item({}, {}, {}, {id}, {version}, {}::jsonb, null, null, null)",
            lit_str(&self.host),
            self.epoch,
            lit_str(actor),
            lit_str(&changes.to_string())
        ))
    }

    /// `test_core_db.Core.seed_projects`.
    pub fn seed_projects(&self, name: &str) {
        self.call(&format!(
            "select core.create_project({}, {}, 'admin', {}, 'project', null, null, null, null, null, null, null, null, null, null, {}, null)",
            lit_str(&self.host),
            self.epoch,
            lit_str(name),
            lit_str(&format!("seed-project-{name}"))
        ));
    }

    /// `test_foundation_db.create_project`. 새 프로젝트 번호.
    fn create_project(&self, name: &str, subkind: &str, status: Option<&str>, parent: Option<i64>, key: &str) -> i64 {
        let made = self.call(&format!(
            "select core.create_project({}, {}, 'admin', {}, {}, null, {}, null, null, null, {}, null, null, null, null, {}, null)",
            lit_str(&self.host),
            self.epoch,
            lit_str(name),
            lit_str(subkind),
            status.map_or("null".to_owned(), lit_str),
            parent.map_or("null".to_owned(), |p| p.to_string()),
            lit_str(key)
        ));
        made["project"]["id"].as_i64().unwrap()
    }

    /// `test_foundation_db.add_link`.
    fn add_link(&self, from: i64, to: i64, kind: &str) -> i64 {
        let sql = format!(
            "select core.add_link({}, {}, 'admin', {from}, {to}, {}, '{{}}'::jsonb, null)",
            lit_str(&self.host),
            self.epoch,
            lit_str(kind)
        );
        self.scalar(&sql).parse().unwrap()
    }

    /// API 에 GET. 200 이 아니면 패닉한다.
    pub fn get(&self, path: &str) -> Value {
        let (code, body) = http::call(self.api, "GET", path, None);
        assert!(code == 200, "GET {path} → {code} {}", body.to_string().chars().take(200).collect::<String>());
        body
    }

    /// 영역 4, 거래처 4, 프로젝트 12, 할 일 300, 노트 150, 일정 50, 연결 60. 같은 시드는 같은 세계를 만든다.
    pub fn seed(&mut self, seed: u64) {
        let mut rng = Rng::new(seed);
        let mut s = Seeded::default();
        let mut key = 0..;
        let mut made = |w: &World, name: &str, sub: &str, status: Option<&str>, parent: Option<i64>| {
            w.create_project(name, sub, status, parent, &format!("seed:{}", key.next().unwrap()))
        };
        for name in AREAS {
            s.areas.insert(name.into(), made(self, name, "area", Some("진행중"), None));
        }
        for i in 1..=4 {
            let name = format!("거래처 {i:02}");
            s.clients.insert(name.clone(), made(self, &name, "client", None, None));
        }
        let owners: Vec<i64> = s.clients.values().copied().collect();
        for i in 0..12 {
            let name = format!("프로젝트 {:02}", i + 1);
            s.projects.insert(name.clone(), made(self, &name, "project", Some("진행중"), owners.get(i).copied()));
        }
        let names: Vec<String> = s.projects.keys().cloned().collect();
        let areas: Vec<String> = s.areas.keys().cloned().collect();
        for (i, name) in names[4..10].iter().enumerate() {
            self.add_link(s.projects[name], s.areas[&areas[i % 4]], "area");
        }
        let batch = |w: &World, rng: &mut Rng, kind: &str, n: usize, shape: &dyn Fn(&mut Rng, usize) -> Value| -> Vec<i64> {
            let mut out = Vec::new();
            for start in (0..n).step_by(20) {
                let items: Vec<Value> = (start..n.min(start + 20))
                    .map(|i| {
                        let mut it = json!({"kind": kind});
                        it.as_object_mut().unwrap().extend(shape(rng, i).as_object().unwrap().clone());
                        it
                    })
                    .collect();
                let got = w.capture(&json!(items), &format!("seed:{kind}:{start}"), "씨앗", "seed");
                out.extend(got["items"].as_array().unwrap().iter().map(|it| it["id"].as_i64().unwrap()));
            }
            out
        };
        let day = |rng: &mut Rng| format!("2026-11-{:02}", rng.randint(1, 28));
        let home = |rng: &mut Rng, mut v: Value| {
            let r = rng.random();
            if r < 0.4 {
                v["project"] = json!(rng.choice(&names));
            } else if r < 0.6 {
                v["areas"] = json!([rng.choice(&areas)]);
            }
            v
        };
        s.tasks = batch(self, &mut rng, "task", 300, &|rng, i| {
            let d = if rng.random() < 0.7 { json!(day(rng)) } else { Value::Null };
            home(rng, json!({"title": format!("할 일 {:03}", i + 1), "day": d}))
        });
        s.notes = batch(self, &mut rng, "note", 150, &|rng, i| home(rng, json!({"title": format!("노트 {:03}", i + 1), "tags": ["메모"]})));
        s.events = batch(self, &mut rng, "event", 50, &|rng, i| {
            let d = day(rng);
            home(rng, json!({"title": format!("일정 {:02}", i + 1), "day": d}))
        });
        for _ in 0..60 {
            let (a, b) = rng.pair(&s.tasks);
            self.add_link(a, b, "related");
        }
        self.seeded = s;
    }

    // ---- 프로세스 ----

    fn log(&self, name: &str) -> File {
        OpenOptions::new().create(true).append(true).open(self.work().join(name)).unwrap()
    }

    pub fn api_pid(&self) -> u32 {
        lock(&self.procs)[0].as_ref().map_or(0, |p| p.0.id())
    }

    pub fn stop_api(&self) {
        if let Some(p) = lock(&self.procs)[0].take() {
            terminate(p);
        }
    }

    pub fn restart_api(&self) {
        self.stop_api();
        let mut cmd = Command::new(&self.bins.api);
        cmd.args(["--config", &self.conf.to_string_lossy(), "--db", &self.db, "--port", &self.api.to_string()])
            .env("ENGRAM_SELF_HOST", &self.host)
            .env_remove("ENGRAM_MODELS")
            .stdout(Stdio::null())
            .stderr(self.log("api.log"));
        if self.with_models {
            cmd.env("ENGRAM_MODELS", "1");
        }
        let mut p = Proc::spawn(&mut cmd);
        wait_port(&mut p, self.api, Duration::from_secs(10));
        lock(&self.procs)[0] = Some(p);
    }

    pub fn stop_screen(&self) {
        if let Some(p) = lock(&self.procs)[1].take() {
            terminate(p);
        }
    }

    pub fn restart_screen(&self) {
        self.stop_screen();
        self.start_screen_again();
    }

    /// 상태 화면을 이 맥 쪽(사람 기기)과 루프백 tailnet 쪽(휴대폰·봇 기기) 두 포트로 띄운다.
    pub fn start_screen_again(&self) {
        let mut cmd = Command::new(&self.bins.screen);
        cmd.arg("--config")
            .arg(&self.conf)
            .env("ENGRAM_TEST_TAILNET_PORT", self.tailnet.to_string())
            .env("ENGRAM_FAKE_WHOIS", self.work().join("whois-as"))
            .env("HOME", self.work())
            .stdout(Stdio::null())
            .stderr(self.log("screen.log"));
        let mut p = Proc::spawn(&mut cmd);
        for port in [self.local, self.tailnet] {
            wait_port(&mut p, port, Duration::from_secs(10));
        }
        lock(&self.procs)[1] = Some(p);
    }

    pub fn start_models(&self) {
        let hung = Arc::new(AtomicBool::new(false));
        let h = hung.clone();
        let fake = Fake::on_port(self.models_port, move |r| models_reply(r, &h));
        *lock(&self.models) = Some(Models { _fake: fake, hung });
    }

    pub fn stop_models(&self) {
        if let Some(m) = lock(&self.models).take() {
            m.hung.store(false, Ordering::SeqCst);
        }
    }

    /// 모델 서버가 멈춘 모습: 접속은 받고 답은 오지 않는다.
    pub fn hang_models(&self) {
        if let Some(m) = lock(&self.models).as_ref() {
            m.hung.store(true, Ordering::SeqCst);
        }
    }

    pub fn wake_models(&self) {
        if let Some(m) = lock(&self.models).as_ref() {
            m.hung.store(false, Ordering::SeqCst);
        }
    }

    // ---- 장애 ----

    pub fn read_only(&self, on: bool) {
        self.admin(&self.db, &format!("select kb.set_read_only({on})"));
    }

    /// 시험 DB 의 연결만 끊는다. 끊은 연결의 DB 이름을 돌려준다.
    pub fn kill_connections(&self) -> Vec<String> {
        let out = self.admin(
            "postgres",
            &format!(
                "select datname from (select datname, pg_terminate_backend(pid) from pg_stat_activity \
                 where datname = '{}' and pid <> pg_backend_pid()) x",
                self.db
            ),
        );
        out.split_whitespace().map(str::to_owned).collect()
    }

    pub fn dump(&self) {
        let out = Command::new(self.pg_bin.join("pg_dump"))
            .args(self.psql_args())
            .args(["-Fc", "-f", &self.work().join("sim.dump").to_string_lossy(), &self.db])
            .output()
            .unwrap();
        assert!(out.status.success(), "pg_dump 실패: {}", String::from_utf8_lossy(&out.stderr).trim());
    }

    /// 연결 쓰기의 전역 잠금을 다른 연결이 쥐고 있는 상황을 만든다.
    pub fn hold_links_lock(&self, seconds: u32) -> Child {
        let sql = format!("begin; select pg_advisory_xact_lock(hashtext('core.links')); select pg_sleep({seconds}); commit;");
        Command::new(self.pg_bin.join("psql"))
            .args(self.psql_args())
            .args(["-X", "-q", "-d", &self.db, "-c", &sql])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// 멈춤 신호를 받았을 때. 값을 버리지 못하는 자리(다른 스레드가 쥔 세계)에서 프로세스, DB, 폴더를 치운다.
    pub fn abort(&self) {
        self.stop_models();
        self.stop_api();
        self.stop_screen();
        match &self.cluster {
            Some(c) => drop(c.stop(&self.pg_bin)),
            None => drop(admin("postgres", &format!("drop database if exists {} with (force)", self.db))),
        }
        let _ = std::fs::remove_dir_all(self.work());
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop_models();
        self.stop_api();
        self.stop_screen();
        if let Some(c) = self.cluster.take()
            && !c.stop(&self.pg_bin)
        {
            // 서버가 살아 있으면 데이터 폴더를 지우지 않는다
            eprintln!("별도 Postgres 를 멈추지 못했다. {} 를 직접 확인할 것", self.work().display());
            std::mem::forget(self.work.take());
        }
        self.test_db.take(); // 시험 DB 는 남은 연결을 끊고 지운다
    }
}

fn start_cluster(pg_bin: &Path, user: &str, work: &Path, port: u16) -> Cluster {
    let (data, sock) = (work.join("pg"), work.join("s"));
    std::fs::create_dir(&sock).unwrap();
    let run = |args: &[&str]| {
        // 맥에서 로캘이 없으면 postmaster 가 뜨지 못한다
        let out = Command::new(pg_bin.join(args[0])).args(&args[1..]).env("LC_ALL", "en_US.UTF-8").output().unwrap();
        assert!(out.status.success(), "{} 실패: {}", args[0], String::from_utf8_lossy(&out.stderr).trim());
    };
    let me = std::env::var("USER").unwrap();
    let d = data.to_string_lossy().into_owned();
    run(&["initdb", "-D", &d, "-A", "trust", "-U", &me, "-E", "UTF8", "--locale=C"]);
    let conf = format!(
        "port = {port}\nlisten_addresses = '127.0.0.1'\nunix_socket_directories = '{}'\nfsync = on\nlog_lock_waits = on\ndeadlock_timeout = 1s\n",
        sock.display()
    );
    OpenOptions::new()
        .append(true)
        .open(data.join("postgresql.conf"))
        .and_then(|mut f| std::io::Write::write_all(&mut f, conf.as_bytes()))
        .unwrap();
    run(&["pg_ctl", "-D", &d, "-l", &work.join("pg.log").to_string_lossy(), "-w", "start"]);
    let c = Cluster { data, sock, port };
    let role = Command::new(pg_bin.join("psql"))
        .args(["-h", &c.sock.to_string_lossy(), "-p", &port.to_string(), "-X", "-At", "-d", "postgres", "-c"])
        .arg(format!("create role {user} login")) // 이 서버는 trust 라 비밀번호가 없다
        .output()
        .unwrap();
    if !role.status.success() {
        let _ = Command::new(pg_bin.join("pg_ctl")).args(["-D", &d, "-m", "immediate", "-w", "stop"]).env("LC_ALL", "en_US.UTF-8").output();
        panic!("별도 Postgres 에 역할을 못 만듦: {}", String::from_utf8_lossy(&role.stderr).trim());
    }
    c
}

impl Cluster {
    fn stop(&self, pg_bin: &Path) -> bool {
        Command::new(pg_bin.join("pg_ctl"))
            .args(["-D", &self.data.to_string_lossy(), "-m", "fast", "-w", "stop"])
            .env("LC_ALL", "en_US.UTF-8")
            .output()
            .is_ok_and(|o| o.status.success())
    }
}
