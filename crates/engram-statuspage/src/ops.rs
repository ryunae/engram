//! `Ops`. 설정, 상태 읽기, 복원 점검 시작.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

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
const STALE_MICROS: i64 = 90 * 60 * 1_000_000;
/// 백업 정리(`engram-prune`)는 매시 돈다. 이보다 오래 시작 표식이 없으면 launchd 가 안 띄운 것이다.
const PRUNE_IDLE_MICROS: i64 = 3 * 3600 * 1_000_000;
/// 시작 표식 뒤 이만큼 지나도 끝 표식이 없으면 도중에 죽었거나 멈춘 것이다. 보통 몇 초에 끝난다.
const PRUNE_HUNG_MICROS: i64 = 30 * 60 * 1_000_000;
/// 장애 띠는 화면을 그릴 때마다 불린다. 토큰 만료는 이 시간에 한 번만 DB 에 묻는다.
const TOKEN_CACHE: Duration = Duration::from_secs(3600);
/// 조용한 변경 띠(`drift`)도 이 시간에 한 번만 API 에 묻는다.
const DRIFT_CACHE: Duration = Duration::from_secs(600);
/// 찾기 시간 띠도 이 시간에 한 번만 API 에 묻는다.
const FIND_CACHE: Duration = Duration::from_secs(600);
/// 찾기 시간 띠: 그날 찾기가 이만큼 넘게 있고, p95 가 앞 날들 p95 의 가운데 값보다 이 배수 넘게 크면 띄운다.
const FIND_MIN_N: i64 = 10;
const FIND_RISE: i64 = 2;

/// `ops.find_days` 답(최근 날이 앞)으로 본 찾기 느려짐. 앞 날 중 찾기가 FIND_MIN_N 건 넘는 날이 없으면 견줄 것이 없어 안 띄운다.
/// 답에는 찾기가 있던 날만 있다. 맨 앞 줄이 오늘(`today`)이 아니면 지난 날의 수라 안 띄운다.
/// `today` 가 없는 답(함수를 아직 다시 쓰지 않은 DB)은 맨 앞 줄을 그대로 본다.
pub fn find_alarm(d: &Value) -> Option<String> {
    let rows = get(d, "rows").ok()?;
    let Value::List(rows) = rows else { return None };
    let num = |r: &Value, k: &str| match get(r, k) {
        Ok(Value::Int(n)) => n.parse::<i64>().ok(),
        _ => None,
    };
    let busy = |r: &&Value| num(r, "n").is_some_and(|n| n >= FIND_MIN_N);
    let (last, before) = rows.split_first()?;
    if let Ok(Value::Str(today)) = get(d, "today")
        && !matches!(get(last, "day"), Ok(Value::Str(day)) if day == today)
    {
        return None;
    }
    if !busy(&last) {
        return None;
    }
    let mut base: Vec<i64> = before.iter().filter(busy).filter_map(|r| num(r, "p95")).collect();
    base.sort_unstable();
    // 견줄 날이 짝수면 가운데 둘 중 빠른 쪽이다. 느렸던 날 하나가 다음 날의 「평소」가 되면 같은 느림이 이어져도 띠가 꺼진다(D-8393)
    let mid = *base.get(base.len().checked_sub(1)? / 2)?;
    let p95 = num(last, "p95")?;
    (mid > 0 && p95 > mid * FIND_RISE).then(|| format!("찾기가 느려짐(p95 {p95}ms, 평소 {mid}ms)"))
}
/// 봇 기억 띠(`/brief/reads`)도 이 시간에 한 번만 API 에 묻는다.
const BRIEF_CACHE: Duration = Duration::from_secs(600);
/// 시작 안내 파일(`engram-dump.sh` 가 하루 한 번 쓰는 `ENGRAM_BRIEF_FILE`)이 이보다 오래 안 바뀌면 띄운다.
/// 쓸 때마다 고치는 `state/last-brief.txt` 의 고친 시각으로 본다. 그 파일이 없으면(내보내기를 안 켠 맥) 적지 않는다.
const BRIEF_FILE_STALE: Duration = Duration::from_secs(2 * 86_400);

/// `ops.brief_seen` 답으로 본 봇 기억 띠: 토큰 있는 봇이 7일 넘게 brief 안 읽음, 7일 넘은 확인 안 된 제안, 규칙 노트 없음.
pub fn brief_alarms(d: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(Value::List(stale)) = get(d, "stale")
        && !stale.is_empty()
    {
        let names: Vec<String> = stale.iter().map(str_of).collect();
        out.push(format!("시작 안내를 7일 넘게 안 읽은 봇 {}", names.join(", ")));
    }
    if let Ok(Value::Int(n)) = get(d, "old_proposals")
        && n.parse::<i64>().is_ok_and(|n| n > 0)
    {
        out.push(format!("7일 넘게 확인 안 된 기억 제안 {n}개"));
    }
    if matches!(get(d, "rules"), Ok(Value::Bool(false))) {
        out.push("규칙 노트 없음".to_owned());
    }
    out
}

/// 시작 안내 파일이 `BRIEF_FILE_STALE` 넘게 안 바뀌었으면 띠 글. 내보내기 실패 자체는 `brief-export` 장애가 따로 알린다(이것은 아예 안 돈 때).
pub fn brief_file_alarm(sd: &Path) -> Option<&'static str> {
    let modified = fs::metadata(sd.join("last-brief.txt")).and_then(|m| m.modified()).ok()?;
    (modified.elapsed().ok()? > BRIEF_FILE_STALE).then_some("시작 안내 파일이 이틀 넘게 안 바뀜")
}

/// 완전 삭제 스위치는 닫으면 띠에서 곧 빠져야 해서 짧게 기억한다.
const PURGE_CACHE: Duration = Duration::from_secs(60);
/// 완전 삭제 스위치가 열려 있으면 연 지 몇 초인지, 닫혔으면 빈 줄.
/// 한계: 연 시각은 `kb.meta.updated_at` 이다. 지금은 스위치(`kb.set_purge_open`)만 이 값을 바꾼다
/// (`set_read_only`·`bump_epoch` 는 운영에서 부르지 않음). 그런 곳이 생기면 `purge_opened_at` 칸을 따로 둔다
#[cfg(any(test, not(feature = "testing")))] // 시험 빌드는 DB 대신 파일을 읽는다
const PURGE_SQL: &str = "select case when purge_open then extract(epoch from now() - updated_at)::bigint end from kb.meta";

/// 표식 파일의 첫 낱말(시각). 없거나 못 읽으면 None.
fn mark_at(sd: &Path, name: &str) -> Option<i64> {
    let text = fs::read_to_string(sd.join(name)).ok()?;
    let (t, aware) = parse_stamp(py::split(&text).first()?)?;
    aware.then_some(t.micros)
}

/// 완전 삭제 스위치가 열린 동안의 띠 글. 닫혔으면(None) 없다. 스위치는 저절로 닫지 않는다(#7639 결정).
pub fn purge_alarm(open_secs: Option<i64>) -> Option<String> {
    let s = open_secs?.max(0);
    let ago = match s {
        ..3600 => format!("{}분째", (s / 60).max(1)),
        3600..172_800 => format!("{}시간째", s / 3600),
        _ => format!("{}일째", s / 86_400),
    };
    Some(format!("완전 삭제 스위치 열림 {ago}"))
}

/// 백업 정리 표식(`prune-last-start`·`prune-last-end`)으로 본 문제. 표식이 아예 없으면(옛 판·새 설치) 적지 않는다.
pub fn prune_alarm(sd: &Path, now: i64) -> Option<&'static str> {
    let start = mark_at(sd, "prune-last-start")?;
    if now - start > PRUNE_IDLE_MICROS {
        return Some("백업 정리가 3시간 넘게 안 돎");
    }
    let ended = mark_at(sd, "prune-last-end").is_some_and(|end| end >= start);
    (!ended && now - start > PRUNE_HUNG_MICROS).then_some("백업 정리가 끝나지 않음")
}

const HOUR_MICROS: i64 = 3600 * 1_000_000;
const DAY_MICROS: i64 = 24 * HOUR_MICROS;

/// 제때 도는지 보는 배치: (launchd 이름, 장애 출처, 예정 간격). 출처가 빈 것(복원 점검)은 결과 파일의 끝난 시각을 본다.
/// pg-tests 는 화면에서 고를 수 있는 간격의 위 끝(`launchd::EVERY_MAX_MIN`)으로 잡는다. 백업은 「백업이 90분 넘게 없음」이 따로 본다.
const WATCHED: &[(&str, &str, i64)] = &[
    ("engram-agent-report", "agent-report", DAY_MICROS),
    ("engram-agent-models", "agent-models", DAY_MICROS),
    ("engram-audit-daily", "audit", DAY_MICROS),
    ("engram-restore-check", "", DAY_MICROS),
    ("engram-pg-tests", "pg-tests", crate::launchd::EVERY_MAX_MIN as i64 * 60 * 1_000_000),
];

/// 마지막 성공(`last-ok-<출처>`)이 예정 간격의 2배보다 오래된 배치마다 한 줄.
/// 표식이 아예 없거나(옛 판·새 설치), 같은 출처 장애가 이미 떠 있거나, 꺼 둔 배치면 적지 않는다. `off` 는 오래된 것이 있을 때만 부른다.
pub fn missed_alarms(sd: &Path, now: i64, restore_at: Option<i64>, open: &[&str], off: impl FnOnce() -> Vec<&'static str>) -> Vec<String> {
    let late: Vec<_> = WATCHED
        .iter()
        .filter(|(_, src, every)| {
            let at = if src.is_empty() { restore_at } else { mark_at(sd, &format!("last-ok-{src}")) };
            at.is_some_and(|t| now - t > 2 * every) && !open.contains(src)
        })
        .collect();
    if late.is_empty() {
        return Vec::new();
    }
    let off = off();
    late.into_iter()
        .filter(|(job, _, _)| !off.contains(job))
        .map(|&(job, _, every)| {
            let title = crate::launchd::JOBS.iter().find(|j| j.name == job).map_or(job, |j| j.title);
            let gap =
                if every >= DAY_MICROS { format!("{}일", 2 * every / DAY_MICROS) } else { format!("{}시간", 2 * every / HOUR_MICROS) };
            format!("{title} {gap} 넘게 안 돎")
        })
        .collect()
}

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
    /// 조용한 변경 띠를 마지막으로 본 때와 값.
    drift: Mutex<Option<(Instant, Vec<String>)>>,
    running: AtomicBool,
    /// 곧 끊기는 토큰을 마지막으로 읽은 때와 값.
    tokens: Mutex<Option<(Instant, Vec<Soon>)>>,
    /// 찾기 시간 띠를 마지막으로 본 때와 값.
    find: Mutex<Option<(Instant, Option<String>)>>,
    /// 봇 기억 띠를 마지막으로 본 때와 값.
    brief: Mutex<Option<(Instant, Vec<String>)>>,
    /// 완전 삭제 스위치를 마지막으로 읽은 때와 연 지 몇 초인지.
    purge: Mutex<Option<(Instant, Option<i64>)>>,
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
                drift: Mutex::new(None),
                running: AtomicBool::new(false),
                tokens: Mutex::new(None),
                find: Mutex::new(None),
                brief: Mutex::new(None),
                purge: Mutex::new(None),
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

    /// `auth.token_list()` 의 답. psql 이 실패하면(DB 가 죽었거나 토큰 표가 없는 옛 DB) Null 이다. 그 문제는 다른 줄이 알린다.
    /// 시험에서는 DB 에 묻지 않고 `ENGRAM_TEST_TOKENS` 가 가리키는 파일만 읽는다.
    fn token_list(&self) -> Value {
        #[cfg(feature = "testing")]
        let text = std::env::var_os("ENGRAM_TEST_TOKENS").and_then(|p| fs::read_to_string(p).ok());
        #[cfg(not(feature = "testing"))]
        let text = restore::run(
            &self.bin,
            "psql",
            &["-X", "-At", "-v", "ON_ERROR_STOP=1", "-d", &self.db, "-c", "select auth.token_list()::text"],
            10,
        )
        .ok()
        .filter(|r| r.0)
        .map(|r| r.1);
        text.and_then(|s| json::loads(py::strip(&s)).ok()).unwrap_or(Value::Null)
    }

    /// 곧 끊기거나 끊긴 토큰(`tokens.rs`). `max_age` 안에 읽은 값이 있으면 그것을 쓴다.
    pub fn tokens_soon(&self, max_age: Duration) -> Vec<Soon> {
        let mut slot = self.tokens.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, got)) = slot.as_ref()
            && at.elapsed() < max_age
        {
            return got.clone();
        }
        let got = tokens::soon(&self.token_list(), date::now().micros);
        *slot = Some((Instant::now(), got.clone()));
        got
    }

    /// 조용한 변경 띠(`drift.rs`). API 가 답하지 않으면 띄우지 않는다.
    fn drift(&self) -> Vec<String> {
        let mut slot = self.drift.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, got)) = slot.as_ref()
            && at.elapsed() < DRIFT_CACHE
        {
            return got.clone();
        }
        let got = self.call("GET", "/drift?days=8", None).map(|d| crate::drift::alarms(&d)).unwrap_or_default();
        *slot = Some((Instant::now(), got.clone()));
        got
    }

    /// 「아직 맞음」을 누른 뒤 띠가 낡은 수를 다시 읽게 한다(D-7960).
    pub fn drift_forget(&self) {
        *self.drift.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// 찾기 시간 띠. API 가 답하지 않으면 띄우지 않는다.
    fn find_slow(&self) -> Option<String> {
        let mut slot = self.find.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, got)) = slot.as_ref()
            && at.elapsed() < FIND_CACHE
        {
            return got.clone();
        }
        let got = self.call("GET", "/timings?days=8", None).ok().and_then(|d| find_alarm(&d));
        *slot = Some((Instant::now(), got.clone()));
        got
    }

    /// 봇 기억 띠. API 가 답하지 않으면(옛 실행 파일 포함) 띄우지 않는다.
    fn brief_seen(&self) -> Vec<String> {
        let mut slot = self.brief.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, got)) = slot.as_ref()
            && at.elapsed() < BRIEF_CACHE
        {
            return got.clone();
        }
        let got = self.call("GET", "/brief/reads", None).map(|d| brief_alarms(&d)).unwrap_or_default();
        *slot = Some((Instant::now(), got.clone()));
        got
    }

    /// 완전 삭제 스위치가 열려 있으면 연 지 몇 초인지(`PURGE_CACHE` 동안 기억). DB 에 못 닿으면 None, 그 문제는 다른 줄이 알린다.
    /// 시험에서는 DB 에 묻지 않고 `ENGRAM_TEST_PURGE` 가 가리키는 파일만 읽는다.
    fn purge_open_secs(&self) -> Option<i64> {
        let mut slot = self.purge.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, got)) = slot.as_ref()
            && at.elapsed() < PURGE_CACHE
        {
            return *got;
        }
        #[cfg(feature = "testing")]
        let text = std::env::var_os("ENGRAM_TEST_PURGE").and_then(|p| fs::read_to_string(p).ok());
        #[cfg(not(feature = "testing"))]
        let text = restore::run(&self.bin, "psql", &["-X", "-At", "-v", "ON_ERROR_STOP=1", "-d", &self.db, "-c", PURGE_SQL], 10)
            .ok()
            .filter(|r| r.0)
            .map(|r| r.1);
        let got = text.and_then(|s| s.trim().parse().ok());
        *slot = Some((Instant::now(), got));
        got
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

    /// 장애 띠에 적을 문제들. 모든 화면이 그릴 때마다 부르므로 state 폴더의 파일만 읽는다(토큰 만료만 한 시간에 한 번 DB 에 묻는다).
    /// 감시가 멈췄거나(ALERT·halted), 열린 장애가 있거나, 마지막 백업이 90분을 넘겼거나, 백업 정리가 멈췄거나, 마지막 복원 점검이 실패한 때다.
    /// 복원 점검의 장부 정합성 검사(`ledger`)가 어긋났으면 「회계 정합성 어긋남」으로 적는다. 같은 점검이 잰 노트 정합성(`notes`)이 어긋나거나 공유 역할 권한(`share`)이 열려 있어도 한 줄씩 적는다.
    /// 백업 기록이 아예 없으면(새 설치) 적지 않는다. 자세한 것은 시스템 화면(`status`)이 본다.
    pub fn alarms(&self) -> Vec<String> {
        let Ok(sd) = self.cfg.state_dir() else { return Vec::new() };
        let mut out = Vec::new();
        if sd.join("ALERT").exists() || sd.join("halted").exists() {
            out.push("감시 ALERT".to_owned());
        }
        let all = incidents::read(&sd);
        let open = incidents::open(&all);
        // 복원 점검은 아래에서 결과 파일로 「복원 점검 실패」를 따로 적는다(장애 기록은 날 띠와 지난 기록용)
        for x in open.iter().filter(|x| x.source != "restore-check") {
            out.push(format!("{} 장애", incidents::label(&x.source)));
        }
        let manifest = fs::read_to_string(sd.join(format!("last-dump-{}.json", self.db))).ok().and_then(|s| json::loads(&s).ok());
        let at = manifest.as_ref().and_then(|m| get(m, "created_at_kst").ok()).and_then(|v| s_of(v).ok()).and_then(parse_stamp);
        if at.is_some_and(|(t, aware)| aware && date::now().micros - t.micros > STALE_MICROS) {
            out.push("백업이 90분 넘게 없음".to_owned());
        }
        if let Some(why) = prune_alarm(&sd, date::now().micros) {
            out.push(why.to_owned());
        }
        out.extend(crate::draw_days::alarms(&sd, &date::now_kst().date.iso()));
        out.extend(crate::save_fails::alarm(&sd, &date::now_kst().date.iso()));
        if let Some(why) = tokens::alarm(&self.tokens_soon(TOKEN_CACHE)) {
            out.push(why);
        }
        if let Some(why) = self.find_slow() {
            out.push(why);
        }
        out.extend(self.brief_seen());
        if let Some(why) = brief_file_alarm(&sd) {
            out.push(why.to_owned());
        }
        if let Some(why) = purge_alarm(self.purge_open_secs()) {
            out.push(why);
        }
        let last = self.last_result();
        let restore_at = get(&last, "finished_at_kst").ok().and_then(|v| s_of(v).ok()).and_then(parse_stamp).filter(|(_, aware)| *aware);
        let sources: Vec<&str> = open.iter().map(|x| x.source.as_str()).collect();
        out.extend(missed_alarms(&sd, date::now().micros, restore_at.map(|(t, _)| t.micros), &sources, || {
            self.launchd.as_ref().map(|l| l.off()).unwrap_or_default()
        }));
        if truthy(&last) && !get(&last, "ok").is_ok_and(truthy) {
            // 장부만 어긋났으면 그것을 적는다(복원 자체는 통과)
            let ledger_bad = get(&last, "ledger").and_then(restore::ledger_ok).is_ok_and(|ok| !ok);
            out.push(if ledger_bad { "회계 정합성 어긋남" } else { "복원 점검 실패" }.to_owned());
        }
        out.extend(self.drift());
        if let Some(why) = get(&last, "notes").ok().and_then(restore::notes_alarm) {
            out.push(why.to_owned());
        }
        if let Some(why) = get(&last, "share").ok().and_then(restore::share_alarm) {
            out.push(why.to_owned());
        }
        out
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

#[cfg(test)]
mod tests {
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

    /// 봇 기억 띠 셋(`/brief/reads`)과 시작 안내 파일 띠. 다 괜찮으면 줄이 없다.
    #[test]
    fn brief_alarms_say_stale_bots_old_proposals_and_missing_rules() {
        let d = |v: engram_testkit::Value| json::loads(&v.to_string()).unwrap();
        assert_eq!(
            brief_alarms(&d(json!({"rows": [], "stale": ["abot", "bbot"], "old_proposals": 3, "rules": false}))),
            ["시작 안내를 7일 넘게 안 읽은 봇 abot, bbot", "7일 넘게 확인 안 된 기억 제안 3개", "규칙 노트 없음"]
        );
        assert!(brief_alarms(&d(json!({"rows": [], "stale": [], "old_proposals": 0, "rules": true}))).is_empty());
        assert!(brief_alarms(&Value::Null).is_empty(), "옛 API 답(없음)은 띄우지 않는다");

        let dir = std::env::temp_dir().join(format!("brief-file-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(brief_file_alarm(&dir), None, "내보내기를 안 켠 맥");
        let f = fs::File::create(dir.join("last-brief.txt")).unwrap();
        assert_eq!(brief_file_alarm(&dir), None);
        f.set_modified(std::time::SystemTime::now() - Duration::from_secs(49 * 3600)).unwrap();
        assert_eq!(brief_file_alarm(&dir), Some("시작 안내 파일이 이틀 넘게 안 바뀜"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn find_alarm_only_when_p95_doubles_on_a_busy_day() {
        let day = |n: i64, p95: i64| json!({"day": "d", "n": n, "p50": 1, "p95": p95, "rank_p50": 1});
        let d = |rows: Vec<engram_testkit::Value>| json::loads(&json!({"days": 8, "rows": rows}).to_string()).unwrap();
        assert_eq!(
            find_alarm(&d(vec![day(40, 2500), day(30, 1000), day(30, 1200), day(5, 9000)])).as_deref(),
            Some("찾기가 느려짐(p95 2500ms, 평소 1000ms)"),
            "견줄 날이 둘이면 빠른 쪽이 평소다"
        );
        assert_eq!(
            find_alarm(&d(vec![day(40, 12000), day(10, 11860), day(145, 2299)])).as_deref(),
            Some("찾기가 느려짐(p95 12000ms, 평소 2299ms)"),
            "어제가 느렸어도 평소가 되지 않아, 같은 느림이 이어지면 계속 띄운다"
        );
        assert_eq!(
            find_alarm(&d(vec![day(40, 2500), day(30, 1000), day(30, 1100), day(30, 1200)])).as_deref(),
            Some("찾기가 느려짐(p95 2500ms, 평소 1100ms)")
        );
        let on =
            |today: &str| json::loads(&json!({"days": 8, "today": today, "rows": [day(40, 9000), day(30, 1200)]}).to_string()).unwrap();
        assert!(find_alarm(&on("d")).is_some(), "맨 앞 줄이 오늘이면 띄운다");
        assert_eq!(find_alarm(&on("d+1")), None, "오늘 찾기가 없으면 지난 날의 수로 띄우지 않는다");
        assert_eq!(find_alarm(&d(vec![day(40, 2300), day(30, 1200)])), None, "두 배가 안 되면 안 띄운다");
        assert_eq!(find_alarm(&d(vec![day(3, 9000), day(30, 1200)])), None, "찾기가 적은 날은 안 띄운다");
        assert_eq!(find_alarm(&d(vec![day(40, 9000), day(2, 100)])), None, "견줄 날이 없으면 안 띄운다");
        assert_eq!(find_alarm(&d(vec![])), None);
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

    #[test]
    fn prune_alarm_reads_start_and_end_marks() {
        let tmp = engram_testkit::Tmp::new("prune-alarm");
        let sd = tmp.path();
        let at = |s: &str| parse_stamp(s).unwrap().0.micros;
        let now = at("2026-11-30T15:00:00+09:00");
        let put = |name: &str, text: &str| fs::write(sd.join(name), text).unwrap();
        assert_eq!(prune_alarm(sd, now), None, "표식이 없으면(옛 판) 적지 않는다");
        put("prune-last-start", "2026-11-30T14:17:05+09:00 pid=1\n");
        put("prune-last-end", "2026-11-30T14:17:06+09:00 rc=0\n");
        assert_eq!(prune_alarm(sd, now), None, "한 시간 안에 돌고 끝남");
        put("prune-last-start", "2026-11-30T11:59:00+09:00 pid=1\n");
        put("prune-last-end", "2026-11-30T11:59:01+09:00 rc=0\n");
        assert_eq!(prune_alarm(sd, now), Some("백업 정리가 3시간 넘게 안 돎"), "launchd 가 안 띄움");
        put("prune-last-start", "2026-11-30T14:17:05+09:00 pid=1\n");
        put("prune-last-end", "2026-11-30T13:17:06+09:00 rc=0\n");
        assert_eq!(prune_alarm(sd, now), Some("백업 정리가 끝나지 않음"), "시작 뒤 43분 끝 표식 없음");
        assert_eq!(prune_alarm(sd, at("2026-11-30T14:40:00+09:00")), None, "30분 안이면 아직 도는 중으로 본다");
        fs::remove_file(sd.join("prune-last-end")).unwrap();
        assert_eq!(prune_alarm(sd, now), Some("백업 정리가 끝나지 않음"), "끝 표식이 아예 없음");
        put("prune-last-start", "깨진 글\n");
        assert_eq!(prune_alarm(sd, now), None, "못 읽으면 적지 않는다");
    }

    #[test]
    fn missed_batches_get_one_line_each() {
        let tmp = engram_testkit::Tmp::new("missed-alarm");
        let sd = tmp.path();
        let at = |s: &str| parse_stamp(s).unwrap().0.micros;
        let now = at("2026-12-18T12:00:00+09:00");
        let put = |src: &str, stamp: &str| fs::write(sd.join(format!("last-ok-{src}")), format!("{stamp} rc=0\n")).unwrap();
        let none = || -> Vec<&'static str> { panic!("오래된 것이 없으면 launchctl 을 부르지 않는다") };
        let on = Vec::new;
        assert!(missed_alarms(sd, now, None, &[], none).is_empty(), "표식이 없으면(옛 판) 적지 않는다");
        put("agent-report", "2026-12-16T13:00:00+09:00");
        put("pg-tests", "2026-12-18T10:30:00+09:00");
        assert!(missed_alarms(sd, now, Some(at("2026-12-17T04:00:00+09:00")), &[], none).is_empty(), "47시간, 1시간 반");
        put("agent-report", "2026-12-16T11:00:00+09:00");
        put("agent-models", "2026-12-15T11:00:00+09:00");
        put("audit", "깨진 글");
        put("pg-tests", "2026-12-18T09:00:00+09:00");
        assert_eq!(
            missed_alarms(sd, now, Some(at("2026-12-16T04:00:00+09:00")), &[], on),
            [
                "하루 AI 리포트 2일 넘게 안 돎",
                "AI 모델 목록 갱신 2일 넘게 안 돎",
                "복원 점검 2일 넘게 안 돎",
                "판 바뀐 뒤 DB 시험 2시간 넘게 안 돎"
            ],
            "못 읽는 표식(audit)은 적지 않는다"
        );
        assert_eq!(
            missed_alarms(sd, now, None, &["agent-models"], || vec!["engram-pg-tests"]),
            ["하루 AI 리포트 2일 넘게 안 돎"],
            "장애가 이미 떠 있거나 꺼 둔 배치는 겹쳐 적지 않는다"
        );
    }
}
