//! `Ops`. 설정, 상태 읽기, 복원 점검 시작.

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use engram_band::{Band, STALE_MICROS, Source, prune_alarm};
#[cfg(any(test, not(feature = "testing")))] // 시험 빌드는 DB 대신 파일을 읽는다
use engram_band::{PURGE_SQL, TOKENS_SQL};
use engram_core::json::{self, Value};
use engram_core::py;

use crate::date::{self, parse_stamp};
use crate::drill;
use crate::incidents;
use crate::restore::{self, RestoreCheck};
use crate::screen::module_tiles;
use crate::tokens::{self, Soon};
use crate::v::{R, Stop, at, crash, get, s_of, str_of, truthy};

pub use crate::cfg::{Cfg, status_of};

pub const API_TIMEOUT: Duration = Duration::from_secs(30);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);

pub struct Ops {
    pub cfg: Arc<Cfg>,
    bin: PathBuf,
    db: String,
    pub rc: RestoreCheck,
    pub opens_path: PathBuf,
    pub tiles: Value,
    /// 켜진 모듈. 꺼진 모듈의 화면은 없는 페이지이고 메뉴에서 빠진다.
    pub modules: engram_core::module::Modules,
    /// 이 맥의 launchd 예약 작업(`/schedule`). 사용자를 모르면 None.
    pub launchd: Option<crate::launchd::Launchd>,
    /// 장애 띠. 새 화면도 같은 크레이트로 같은 줄을 만든다.
    pub band: Band,
    running: AtomicBool,
}

fn text_stop(stop: Stop) -> String {
    match stop {
        Stop::Input(s) | Stop::Say(s) | Stop::Crash(s) => s,
        Stop::Api(status, _) => format!("ApiError {}", status.text()),
    }
}

/// `(engram, writable, embed_missing, images)`. 답이 없거나 읽지 못하면 `down` 이다.
/// 503 은 본문을 읽어 가린다: DB 에 닿지 못하면 `db_down`, 닿는데 DB 함수가 실패하면 `functions_down`.
fn health_of(url: &str) -> (Value, Value, Value, Value) {
    let down = || (Value::str("down"), Value::Null, Value::Null, Value::Null);
    let agent =
        ureq::AgentBuilder::new().timeout_connect(HEALTH_TIMEOUT).timeout_read(HEALTH_TIMEOUT).timeout_write(HEALTH_TIMEOUT).build();
    let resp = match agent.get(&format!("{url}/health")).call() {
        Ok(resp) | Err(ureq::Error::Status(503, resp)) => resp,
        Err(_) => return down(),
    };
    let mut raw = Vec::new();
    if resp.into_reader().read_to_end(&mut raw).is_err() {
        return down();
    }
    let Ok(Value::Dict(h)) = json::loads_bytes(&raw) else { return down() };
    let of = |k: &str| h.get(k).cloned().unwrap_or(Value::Null);
    let engram = if truthy(&of("ok")) {
        "up"
    } else if of("functions") == Value::Bool(false) {
        "functions_down"
    } else {
        "db_down"
    };
    (Value::str(engram), of("writable"), of("embed_missing"), of("images"))
}

impl Ops {
    pub fn new(cfg: Cfg) -> Result<Arc<Ops>, String> {
        let cfg = Arc::new(cfg);
        let (modules, warn) = engram_core::module::Modules::from_config(&cfg.raw);
        for w in warn {
            say!("{w}");
        }
        let (modules, gone) = modules.only(&crate::screen::built());
        if !gone.is_empty() {
            say!("이 실행 파일에 빌드되지 않은 모듈은 껐어요 {}", gone.join(","));
        }
        (|| {
            Ok(Arc::new(Ops {
                bin: PathBuf::from(s_of(at(at(&cfg.v, "db")?, "pg_bin")?)?),
                db: str_of(at(at(&cfg.v, "db")?, "name")?),
                rc: RestoreCheck::new(cfg.clone())?,
                opens_path: cfg.state_dir()?.join("opens.tsv"),
                tiles: module_tiles(&cfg.v)?,
                modules: modules.clone(),
                launchd: crate::launchd::Launchd::system(&cfg.state_dir()?),
                band: Band::new(&cfg.state_dir()?, &str_of(at(at(&cfg.v, "db")?, "name")?)),
                running: AtomicBool::new(false),
                cfg: cfg.clone(),
            }))
        })()
        .map_err(text_stop)
    }

    /// `cli.call(ops.cfg.raw["engram_url"], method, path, body)`.
    pub fn call(&self, method: &str, path: &str, body: Option<&[u8]>) -> R<Value> {
        engram_cli::http::call(s_of(at(&self.cfg.v, "engram_url")?)?, method, path, body, API_TIMEOUT)
    }

    /// 소유자 토큰: 설정 `token_dir` 폴더의 `<owner_actor>` 파일 첫 줄. 없으면 None.
    /// owner 범위는 소유자 이름표의 토큰에만 있다(`engram-token`). 장부(ledger 범위)와 장부 영수증은 이 토큰으로만 읽힌다.
    pub fn owner_token(&self) -> Option<String> {
        let dir = self.cfg.raw.get("token_dir")?.as_str().filter(|d| !d.is_empty())?;
        let owner = self.cfg.raw.get("owner_actor")?.as_str()?;
        if owner.is_empty() || owner.starts_with('.') || owner.contains(['/', '\\', '\0']) {
            return None;
        }
        let text = fs::read_to_string(engram_core::expand(dir).join(owner)).ok()?;
        text.lines().next().map(|l| l.trim().to_owned()).filter(|t| !t.is_empty())
    }

    /// 소유자 토큰을 실어 부른다. 토큰 파일이 없으면 `call` 과 같다(환경 변수 토큰). 주인 기기의 요청에서만 쓴다.
    pub fn call_owner(&self, method: &str, path: &str, body: Option<&[u8]>) -> R<Value> {
        let bearer = self.owner_token().or_else(|| engram_cli::http::token(body));
        engram_cli::http::call_with(s_of(at(&self.cfg.v, "engram_url")?)?, method, path, body, API_TIMEOUT, bearer)
    }

    /// psql 로 한 값. 실패하면(DB 가 죽었거나 옛 DB) None 이다.
    #[cfg(not(feature = "testing"))]
    fn psql(&self, sql: &str) -> Option<String> {
        restore::run(&self.bin, "psql", &["-X", "-At", "-v", "ON_ERROR_STOP=1", "-d", &self.db, "-c", sql], 10)
            .ok()
            .filter(|r| r.0)
            .map(|r| r.1)
    }

    /// 곧 끊기거나 끊긴 토큰(`tokens.rs`). `max_age` 안에 읽은 값이 있으면 그것을 쓴다.
    pub fn tokens_soon(&self, max_age: Duration) -> Vec<Soon> {
        self.band.tokens_soon(self, max_age)
    }

    /// 「아직 맞음」을 누른 뒤 띠가 낡은 수를 다시 읽게 한다(D-7960).
    pub fn drift_forget(&self) {
        self.band.drift_forget();
    }

    fn health(&self) -> (Value, Value, Value, Value) {
        match at(&self.cfg.v, "engram_url").and_then(s_of) {
            Ok(url) => health_of(url),
            Err(_) => (Value::str("down"), Value::Null, Value::Null, Value::Null),
        }
    }

    pub fn status(&self) -> R<Value> {
        #[cfg(feature = "testing")]
        if let Some(v) = std::env::var_os("ENGRAM_TEST_STATUS").and_then(|p| fs::read_to_string(p).ok()).and_then(|s| json::loads(&s).ok())
        {
            // 글자 하나면 그 글로 실패한다. 상태 읽기가 터지는 경우를 보는 시험 입구다
            return if let Value::Str(why) = v { Err(crash(why)) } else { Ok(v) };
        }
        let sd = self.cfg.state_dir()?;
        let port = str_of(at(at(&self.cfg.v, "db")?, "port")?);
        // 실행 파일이 없거나 답이 없어도 화면은 뜬다. brew 가 PostgreSQL 경로를 바꾼 날 이 화면으로 진단한다
        let pg_up = restore::run(&self.bin, "pg_isready", &["-h", "127.0.0.1", "-p", &port, "-d", "postgres"], 10).is_ok_and(|r| r.0);
        let (engram, writable, missing, images) = self.health();
        let (alert, halted, notice) = (sd.join("ALERT").exists(), sd.join("halted").exists(), sd.join("NOTICE").exists());
        let manifest = fs::read_to_string(sd.join(format!("last-dump-{}.json", self.db))).ok().and_then(|s| json::loads(&s).ok());
        let manifest = manifest.unwrap_or_else(|| Value::Dict(Default::default()));
        let drive = fs::read_to_string(sd.join(format!("last-drive-copy-{}.txt", self.db))).unwrap_or_default();
        let drive_at = py::split(&drive).first().map_or(Value::Null, |w| Value::str(*w));
        // 실행 중 여부를 결과보다 먼저 읽는다. 뒤에 읽으면 그 사이 점검이 끝났을 때 "끝남 + 옛 결과"가 한 응답에 섞인다
        let running = self.running.load(Ordering::SeqCst);
        let last = self.last_result();
        let backup_at = get(&manifest, "created_at_kst")?;
        let mut stale = true;
        if truthy(backup_at)
            && let Some((t, aware)) = parse_stamp(s_of(backup_at)?)
        {
            if !aware {
                return Err(crash("TypeError: can't subtract offset-naive and offset-aware datetimes"));
            }
            stale = date::now().micros - t.micros > STALE_MICROS;
        }
        let (incidents_open, incidents_recent, incidents_days) = incidents::values(&sd, date::now_kst().date);
        let has_incident = truthy(&incidents_open);
        // 복원 연습 기록은 로그 폴더에 있다. 설정에 없으면 state 폴더의 형제 logs/
        let log_dir = self.cfg.path_of("log_dir").ok().or_else(|| sd.parent().map(|p| p.join("logs")));
        let drill_at = log_dir.and_then(|d| drill::last_pass(&d.join("restore-drill.log"), &self.db));
        let drill_stale = drill::stale(drill_at.as_deref());
        let prune = prune_alarm(&sd, date::now().micros);
        let soon = if pg_up { self.tokens_soon(Duration::ZERO) } else { Vec::new() };
        let overall = if !pg_up || alert || halted {
            "멈춤"
        } else if !crate::v::is(&engram, "up")
            || notice
            || stale
            || has_incident
            || drill_stale
            || prune.is_some()
            || !soon.is_empty()
            || (truthy(&last) && !truthy(get(&last, "ok")?))
        {
            "주의"
        } else {
            "정상"
        };
        Ok(Value::dict([
            ("overall", Value::str(overall)),
            ("postgres", Value::Bool(pg_up)),
            ("engram", engram),
            ("engram_writable", writable),
            ("alert", Value::Bool(alert)),
            ("halted", Value::Bool(halted)),
            ("notice", Value::Bool(notice)),
            ("backup_at", backup_at.clone()),
            ("backup_stale", Value::Bool(stale)),
            ("drive_at", drive_at),
            ("restore_check", last),
            ("restore_running", Value::Bool(running)),
            ("embed_missing", missing),
            ("images", images),
            ("drill_at", drill_at.map_or(Value::Null, |t| Value::str(&t))),
            ("drill_stale", Value::Bool(drill_stale)),
            ("prune_alarm", prune.map_or(Value::Null, Value::str)),
            ("tokens_soon", tokens::values(&soon)),
            ("incidents_open", incidents_open),
            ("incidents_days", incidents_days),
            ("incidents", incidents_recent),
        ]))
    }

    /// 장애 띠에 적을 문제들(`engram-band`). 새 화면도 같은 함수로 같은 줄을 만든다.
    pub fn alarms(&self) -> Vec<String> {
        self.band.alarms(self)
    }

    fn last_result(&self) -> Value {
        fs::read_to_string(&self.rc.result_path).ok().and_then(|s| json::loads(&s).ok()).unwrap_or(Value::Null)
    }

    pub fn start_check(self: &Arc<Ops>) -> R<&'static str> {
        let Some(lock) = self.rc.try_lock()? else { return Ok("busy") };
        self.running.store(true, Ordering::SeqCst);
        let me = self.clone();
        let started = thread::Builder::new().spawn(move || {
            if let Err(stop) = me.rc.run_locked(lock) {
                say!("복원 점검 실패 {}", text_stop(stop));
            }
            me.running.store(false, Ordering::SeqCst);
        });
        if let Err(ex) = started {
            self.running.store(false, Ordering::SeqCst);
            return Err(restore::oserr(ex));
        }
        Ok("started")
    }
}

/// 옛 화면은 DB 값을 psql 로, API 는 기본 토큰으로 읽는다.
impl Source for Ops {
    fn api(&self, path: &str) -> Option<Value> {
        self.call("GET", path, None).ok()
    }

    /// `auth.token_list()` 의 답. 시험에서는 DB 에 묻지 않고 `ENGRAM_TEST_TOKENS` 가 가리키는 파일만 읽는다.
    fn token_list(&self) -> Value {
        #[cfg(feature = "testing")]
        let text = std::env::var_os("ENGRAM_TEST_TOKENS").and_then(|p| fs::read_to_string(p).ok());
        #[cfg(not(feature = "testing"))]
        let text = self.psql(TOKENS_SQL);
        text.and_then(|s| json::loads(py::strip(&s)).ok()).unwrap_or(Value::Null)
    }

    /// 완전 삭제 스위치. 시험에서는 DB 에 묻지 않고 `ENGRAM_TEST_PURGE` 가 가리키는 파일만 읽는다.
    fn purge_open_secs(&self) -> Option<i64> {
        #[cfg(feature = "testing")]
        let text = std::env::var_os("ENGRAM_TEST_PURGE").and_then(|p| fs::read_to_string(p).ok());
        #[cfg(not(feature = "testing"))]
        let text = self.psql(PURGE_SQL);
        text.and_then(|s| s.trim().parse().ok())
    }

    fn off(&self) -> Vec<&'static str> {
        self.launchd.as_ref().map(|l| l.off()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use engram_band::purge_alarm;
    use engram_testkit::fake::{Fake, Reply};
    use engram_testkit::json;

    use super::*;

    /// 마이그레이션한 `rt_` DB 에서 스위치가 열려 있으면 연 지 몇 초인지 나오고 띠 글이 된다. 닫으면 띠가 없다.
    #[test]
    fn open_purge_switch_shows_how_long_on_the_band() {
        let db = engram_testkit::db::TestDb::migrated("purgeband");
        let secs = || db.admin(PURGE_SQL).trim().parse::<i64>().ok();
        db.admin("update kb.meta set purge_open = true, updated_at = now() - interval '3 hours 5 minutes'");
        assert!(secs().is_some_and(|s| (11_100..11_200).contains(&s)));
        assert_eq!(purge_alarm(secs()).as_deref(), Some("완전 삭제 스위치 열림 3시간째"));
        db.admin("update kb.meta set purge_open = false");
        assert_eq!(secs(), None);
        assert_eq!(purge_alarm(secs()), None);
        assert_eq!(purge_alarm(Some(5)).as_deref(), Some("완전 삭제 스위치 열림 1분째"));
        assert_eq!(purge_alarm(Some(2_400)).as_deref(), Some("완전 삭제 스위치 열림 40분째"));
        assert_eq!(purge_alarm(Some(3 * 86_400)).as_deref(), Some("완전 삭제 스위치 열림 3일째"));
    }

    #[test]
    fn health_reads_503_bodies_and_tells_db_down_from_functions_down() {
        let state = |status: u16, body: serde_json::Value| {
            let api = Fake::start(move |_| Some(Reply::json(status, &body)));
            let (engram, writable, missing, _) = health_of(&api.url());
            (str_of(&engram), writable, missing)
        };
        assert_eq!(
            state(200, json!({"ok": true, "db": "up", "functions": true, "writable": true, "embed_missing": 2})),
            ("up".to_owned(), Value::Bool(true), Value::int(2))
        );
        assert_eq!(
            state(503, json!({"ok": false, "db": "up", "functions": false, "writable": false, "embed_missing": 0})),
            ("functions_down".to_owned(), Value::Bool(false), Value::int(0))
        );
        assert_eq!(state(503, json!({"ok": false, "db": "down"})), ("db_down".to_owned(), Value::Null, Value::Null));
        // 500 은 `/health` 의 모양이 아니다. 닫힌 포트도 `down` 이다
        assert_eq!(state(500, json!({"error": "db_error"})).0, "down");
        assert_eq!(str_of(&health_of("http://127.0.0.1:9").0), "down");
    }
}
