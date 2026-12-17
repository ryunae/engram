//! 시험 설정과 시험 DB.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use engram_core::pg::{Pg, PgFail};

use crate::proc::cargo_bin;

/// 바탕 설정. `ENGRAM_TEST_CONFIG`, 없으면 저장소 `engram/engram.test.toml`(빌드에 박아 둠).
/// 운영 `~/engram/config/engram.toml` 로는 떨어지지 않는다. 빈 `primary_host`·`[paths]` 를 채운 사본을
/// 임시 폴더에 써 두고 `path` 는 그 사본을 가리킨다(`engram-migrate --config` 가 읽는다).
pub struct Cfg {
    pub path: PathBuf,
    pub raw: toml::Table,
}

pub const SAMPLE: &str = include_str!("../../../engram/engram.test.toml");

pub fn base() -> &'static Cfg {
    static CFG: OnceLock<Cfg> = OnceLock::new();
    CFG.get_or_init(|| {
        let mut raw = match std::env::var_os("ENGRAM_TEST_CONFIG") {
            Some(p) => engram_core::config::load_config(&p.to_string_lossy())
                .unwrap_or_else(|e| panic!("ENGRAM_TEST_CONFIG 를 못 읽음({}): {e}", p.to_string_lossy())),
            None => SAMPLE.parse::<toml::Table>().expect("engram/engram.test.toml"),
        };
        // 운영 맥의 토큰 강제와 토큰 폴더는 시험에 옮기지 않는다(시험 API 가 token_required, 시험 CLI 가 운영 토큰을 보낸다).
        // 강제를 보는 시험은 `write` 의 덮어쓰기로 켠다.
        raw.remove("engram_require_token");
        raw.remove("token_dir");
        raw.entry("primary_host").or_insert_with(|| local_host_name().into());
        let tmp = std::env::temp_dir().join("engram-test");
        let paths = raw.entry("paths").or_insert_with(|| toml::Value::Table(Default::default()));
        let paths = paths.as_table_mut().expect("설정 [paths]");
        for (k, sub) in [("state_dir", "state"), ("backup_dir", "backups"), ("tmp_dir", "tmp")] {
            paths.entry(k).or_insert_with(|| tmp.join(sub).to_string_lossy().into_owned().into());
        }
        // 내용이 같으면 같은 이름이라 시험 프로세스마다 파일이 늘지 않는다. 다른 이름에 쓰고 옮겨 반쯤 쓴 파일을 읽지 않게 한다
        let text = raw.to_string();
        let mut h = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&text, &mut h);
        let path = std::env::temp_dir().join(format!("engram-test-base-{:016x}.toml", std::hash::Hasher::finish(&h)));
        let part = path.with_extension(format!("{}.part", std::process::id()));
        std::fs::write(&part, &text).unwrap();
        std::fs::rename(&part, &path).unwrap();
        Cfg { path, raw }
    })
}

fn local_host_name() -> String {
    let out = Command::new("/usr/sbin/scutil").args(["--get", "LocalHostName"]).output().expect("scutil");
    assert!(out.status.success(), "scutil --get LocalHostName 실패");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

impl Cfg {
    pub fn db(&self) -> &toml::Table {
        self.raw.get("db").and_then(toml::Value::as_table).expect("설정 [db]")
    }

    fn db_str(&self, k: &str) -> &str {
        self.db().get(k).and_then(toml::Value::as_str).unwrap_or_else(|| panic!("설정 db.{k}"))
    }

    pub fn pg_bin(&self) -> PathBuf {
        PathBuf::from(self.db_str("pg_bin"))
    }

    pub fn db_user(&self) -> &str {
        self.db_str("user")
    }

    pub fn primary_host(&self) -> &str {
        self.raw.get("primary_host").and_then(toml::Value::as_str).expect("설정 primary_host")
    }

    pub fn epoch(&self) -> i64 {
        match self.raw.get("epoch") {
            Some(toml::Value::Integer(n)) => *n,
            Some(toml::Value::String(s)) => s.parse().expect("설정 epoch"),
            _ => panic!("설정 epoch"),
        }
    }

    /// 점으로 이은 열쇠(`db.name`)를 덮어쓴 사본을 쓴다.
    pub fn write(&self, path: &Path, over: &[(&str, toml::Value)]) -> PathBuf {
        let mut raw = self.raw.clone();
        for (k, v) in over {
            let mut cur = &mut raw;
            let mut parts: Vec<&str> = k.split('.').collect();
            let last = parts.pop().unwrap();
            for p in parts {
                cur = cur.entry(p).or_insert_with(|| toml::Value::Table(Default::default())).as_table_mut().unwrap();
            }
            cur.insert(last.to_owned(), v.clone());
        }
        std::fs::write(path, raw.to_string()).unwrap();
        path.to_path_buf()
    }
}

/// `psql -X -At -v ON_ERROR_STOP=1 -d <db> -c <sql>` 를 이 맥 사용자로 돌린다. DB 를 만들고 지우는 데만 쓴다.
pub fn admin(db: &str, sql: &str) -> Result<String, String> {
    let out = Command::new(base().pg_bin().join("psql"))
        .args(["-X", "-At", "-v", "ON_ERROR_STOP=1", "-d", db, "-c", sql])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("admin psql 실패: {}", err.trim().chars().take(200).collect::<String>()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// 시험 DB 이름 검사. `rt_` 로 시작하고, 운영 DB 가 아니고, 따옴표 없이 쓸 수 있어야 한다.
pub fn guard(name: &str) {
    // 실제 DB `knowledge` 와 운영 복원 점검 DB `engram_restore_check` 는 `rt_` 로 시작하지 않아 여기서 막힌다
    assert!(name.starts_with("rt_"), "시험 DB 이름이 아님: {name}");
    assert!(name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'), "DB 이름 글자: {name}");
}

/// 시험 DB. 값이 사라질 때(패닉 포함) 연결을 끊고 지운다.
pub struct TestDb {
    pub name: String,
}

impl TestDb {
    /// 빈 DB 에 vector, pgroonga 확장만. 이름은 `rt_<tag>_<pid>_<순번>`.
    pub fn empty(tag: &str) -> TestDb {
        let name = format!("rt_{tag}_{}", crate::unique());
        Self::create(&name);
        TestDb { name }
    }

    /// 주어진 이름 그대로 만든다. 있으면 지우고 만든다.
    pub fn named(name: &str) -> TestDb {
        Self::create(name);
        TestDb { name: name.to_owned() }
    }

    fn create(name: &str) {
        guard(name);
        drop_db(name);
        admin("postgres", &format!("create database {name} owner {}", base().db_user())).unwrap();
        admin(name, "create extension vector; create extension pgroonga").unwrap();
    }

    /// 마이그레이션까지 적용한 DB.
    pub fn migrated(tag: &str) -> TestDb {
        let db = Self::empty(tag);
        let out = db.migrate(&base().path);
        assert!(out.status.success(), "마이그레이션 실패: {}", String::from_utf8_lossy(&out.stdout));
        db
    }

    /// `engram-migrate --config <cfg> --db <이름>`.
    pub fn migrate(&self, cfg: &Path) -> std::process::Output {
        Command::new(cargo_bin("engram-ops", "engram-migrate"))
            .args(["--config", &cfg.to_string_lossy(), "--db", &self.name])
            .output()
            .unwrap()
    }

    pub fn pg(&self) -> Pg {
        Pg::new(base().db(), Some(&self.name)).unwrap()
    }

    /// 앱 사용자로 스크립트를 돌려 `psql -At` 글을 받는다.
    pub fn run(&self, sql: &str) -> Result<String, PgFail> {
        block(self.pg().run(sql))
    }

    /// 값 하나.
    pub fn scalar(&self, sql: &str) -> Result<String, PgFail> {
        block(self.pg().scalar(sql))
    }

    /// 값 하나를 JSON 으로 읽는다. 실패는 패닉이다.
    pub fn call(&self, sql: &str) -> serde_json::Value {
        let s = self.scalar(sql).unwrap_or_else(|e| panic!("SQL 실패 {e:?}: {sql}"));
        serde_json::from_str(&s).unwrap_or_else(|e| panic!("JSON 이 아님({e}): {s}"))
    }

    /// 행 목록.
    pub fn rows(&self, select: &str) -> serde_json::Value {
        let v = block(self.pg().json(select)).unwrap_or_else(|e| panic!("SQL 실패 {e:?}: {select}"));
        serde_json::from_str(&engram_core::json::dumps(&v, false, false)).unwrap()
    }

    /// 관리자로 이 DB 에 SQL 을 돌린다(시험 준비용).
    pub fn admin(&self, sql: &str) -> String {
        admin(&self.name, sql).unwrap()
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        drop_db(&self.name);
    }
}

/// 시험 DB 를 연결을 끊고 지운다. `rt_` 이름만 받는다.
pub fn drop_db(name: &str) {
    guard(name);
    let _ = admin("postgres", &format!("select pg_terminate_backend(pid) from pg_stat_activity where datname = '{name}'"));
    let _ = admin("postgres", &format!("drop database if exists {name}"));
}

/// 죽은 프로세스가 남긴 시험 DB 를 지우고 지운 수를 준다. 시험이 강제로 죽으면 `Drop` 이 안 돌아 DB 가 남는다.
/// 이름 `rt_<tag>_<pid>_<순번>` 의 pid 가 살아 있으면 둔다(옆에서 도는 다른 검사의 DB). 그 꼴이 아닌 이름도 둔다.
/// pid 가 다시 쓰였으면 이번에는 남고 다음에 지워진다.
pub fn sweep_dead() -> usize {
    let dead: Vec<String> = leftover().into_iter().filter(|n| owner_pid(n).is_some_and(|pid| !alive(pid))).collect();
    dead.iter().for_each(|n| drop_db(n));
    dead.len()
}

/// `rt_<tag>_<pid>_<순번>` 의 pid.
fn owner_pid(name: &str) -> Option<i32> {
    let mut parts = name.rsplitn(3, '_');
    parts.next()?.parse::<u32>().ok()?;
    let pid = parts.next()?.parse::<i32>().ok().filter(|&p| p > 0)?;
    parts.next()?.starts_with("rt_").then_some(pid)
}

/// 신호 0 은 보내지 않고 받을 프로세스가 있는지만 본다. 남의 프로세스(EPERM)도 살아 있는 것이다.
fn alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) }
}

/// 남은 시험 DB 이름. 시험 뒤 확인용.
pub fn leftover() -> Vec<String> {
    admin("postgres", r"select datname from pg_database where datname like 'rt\_%' order by 1")
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// async 를 그 자리에서 돌린다.
pub fn block<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_pid_reads_only_generated_names() {
        assert_eq!(owner_pid("rt_testkit_4321_0"), Some(4321));
        assert_eq!(owner_pid("rt_core_api_gone_77_12"), Some(77), "꼬리표에 밑줄이 있어도 뒤 두 칸을 읽는다");
        for other in ["rt_dumplock_none", "rt_screen_unused", "rt_ok_1", "rt_x_0_1", "rt_x_-5_1", "rt_x_99999999999_1"] {
            assert_eq!(owner_pid(other), None, "{other}");
        }
        assert!(alive(std::process::id() as i32));
    }

    /// 견본은 운영 DB·운영 포트를 가리키지 않고, 바탕 설정은 운영 설정 파일을 읽지 않는다.
    #[test]
    fn base_is_not_the_production_config() {
        let sample: toml::Table = SAMPLE.parse().unwrap();
        let name = sample["db"]["name"].as_str().unwrap();
        assert!(name.starts_with("rt_"), "견본 db.name: {name}");
        for port in ["8765", "8766", "8768"] {
            assert!(!SAMPLE.contains(&format!(":{port}")), "견본에 운영 포트 {port}");
        }
        assert!(!sample.contains_key("primary_host"), "견본에 이 맥 이름을 적지 않는다");

        let cfg = base();
        assert!(cfg.path.starts_with(std::env::temp_dir()), "바탕 설정 경로: {}", cfg.path.display());
        let copy: toml::Table = std::fs::read_to_string(&cfg.path).unwrap().parse().unwrap();
        assert_eq!(copy, cfg.raw);
        assert!(!cfg.primary_host().is_empty());
        if std::env::var_os("ENGRAM_TEST_CONFIG").is_none() {
            assert_eq!(cfg.db()["name"].as_str(), Some(name));
            let state = cfg.raw["paths"]["state_dir"].as_str().unwrap();
            assert!(Path::new(state).starts_with(std::env::temp_dir()), "state_dir: {state}");
        }
    }
}
