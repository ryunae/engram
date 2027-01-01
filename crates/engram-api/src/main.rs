//! 127.0.0.1 전용이다. `Authorization: Bearer egt_…` 토큰이 오면 actor 와 범위를 토큰으로 정한다(`token`).
//!
//! 쓰기 거부 순서: ① 설정 primary_host ≠ 내 호스트 → 403 (DB 에 가지도 않음)
//!                ①' 비밀값으로 보이는 본문 → 422. ①·①' 는 `http::serve` 가 모든 쓰기 경로에 한 번 본다
//!                ② DB 문지기 kb.assert_writable: meta 호스트·epoch 불일치 403, 읽기 전용 423
//!                ③ 폴더 정본이 db 가 아님 409, ④ 버전 충돌 409
//! 다른 사이트의 페이지가 브라우저로 보낸 요청은 경로를 보기 전에 403 이다.

/// stderr 한 줄. `eprintln!` 은 쓰기가 실패하면 패닉하고, 릴리스는 패닉이 프로세스를 끝낸다. 디스크가 찼다고 API 가 죽으면 안 된다.
macro_rules! say {
    ($($t:tt)*) => {{
        use std::io::Write;
        // 줄을 먼저 만들어 한 번에 쓴다. `writeln!` 은 조각마다 따로 써서, 로그를 읽는 쪽이 쓰다 만 줄을 보거나 줄끼리 섞였다
        let _ = std::io::stderr().write_all(format!("{}\n", format_args!($($t)*)).as_bytes());
    }};
}

#[cfg(feature = "agent")]
mod agent;
mod args;
#[cfg(feature = "rondo")]
mod board;
mod diff;
mod door;
mod fail;
mod guard;
mod http;
#[cfg(feature = "ledger")]
mod ledger;
#[cfg(feature = "libretto")]
mod libretto;
mod limits;
mod models;
#[cfg(feature = "manuscript")]
mod ms;
mod ocr;
#[cfg(any(feature = "rondo", feature = "pm"))]
mod outside;
#[cfg(feature = "pm")]
mod pm;
mod proposals;
mod purge;
mod query;
mod reads;
#[cfg(feature = "ledger")]
mod registro;
mod routes;
mod routine;
mod sets;
mod share;
mod stars;
mod token;
mod value;
#[cfg(feature = "work")]
mod work;
mod writes;

use std::collections::{HashMap, HashSet};
use std::process::{Command, ExitCode};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::Router;
use engram_core::config::load_config;
use engram_core::pg::Pg;
use engram_core::py;
use engram_core::url::urlsplit;
use tower::ServiceExt;

use crate::models::Models;

const LOOPBACK_NAMES: [&str; 2] = ["127.0.0.1", "localhost"];
const MODEL_WAIT: Duration = Duration::from_secs(5);
const ACCEPT_WAIT: Duration = Duration::from_secs(1);
const DB_WAIT: Duration = Duration::from_secs(60);
const DB_RETRY: Duration = Duration::from_secs(1);
const SWEEP_FIRST: Duration = Duration::from_secs(120);
const SWEEP_EVERY: Duration = Duration::from_secs(3600);

/// `(읽은 때, 옛 이름 → 새 이름)`.
pub type TagRenames = (Option<Instant>, Arc<HashMap<String, String>>);

pub struct App {
    pub raw: toml::Table,
    pub pg: Pg,
    pub me: String,
    pub primary_host: String,
    pub epoch: i64,
    pub allowed: HashSet<String>,
    /// 켜진 모듈. 꺼진 모듈의 경로는 404 `no_route` 다.
    pub modules: engram_core::module::Modules,
    /// 붙으면 임베딩과 리랭커가 함께 생긴다.
    pub models: OnceLock<Models>,
    pub missing: Mutex<(Option<Instant>, i64)>,
    pub forgot: Mutex<Option<Instant>>,
    /// 빈 벡터 채우기가 마지막으로 끝난 때. 쥐고 있는 동안은 채우는 중이다.
    pub refill: tokio::sync::Mutex<Option<Instant>>,
    /// 노트 벡터 채우기는 한 번에 하나만 돈다. `notes_stale` 은 도는 사이 쓰기가 또 있었다는 표시다.
    pub notes_fill: tokio::sync::Mutex<()>,
    pub notes_stale: std::sync::atomic::AtomicBool,
    pub tag_renames: Mutex<TagRenames>,
    // ponytail: 프로세스에 잠금 하나라 모든 틀과 날의 채우기가 한 줄로 선다. API 프로세스가 둘이면 이름표가 다른 두 봇이 같은 날 노트를 둘 만든다
    pub daily_lock: tokio::sync::Mutex<()>,
    pub routine_lock: tokio::sync::Mutex<()>,
}

fn models_requested(raw: &toml::Table, db_override: bool) -> bool {
    if std::env::var("ENGRAM_MODELS").is_ok_and(|v| v == "1") {
        return true;
    }
    !db_override && raw.get("models").and_then(toml::Value::as_bool) == Some(true)
}

fn attach_models(app: &Arc<App>, client: Models) {
    if app.models.set(client).is_err() {
        return;
    }
    say!("모델 붙음");
    app.fill_later();
}

/// 부팅 때 API 는 몇 초 만에 뜨고 모델 서버는 가중치를 읽느라 늦다. 한 번 보고 말면 다시 띄울 때까지 키워드 검색만 한다.
async fn wait_for_models(app: Arc<App>, client: Models) {
    while !client.ready().await {
        tokio::time::sleep(MODEL_WAIT).await;
    }
    attach_models(&app, client);
}

/// 지금 본문에 없는 그림과 파일을 한 시간마다 치운다(마이그레이션 053, 080). 정본 기기가 아니면 DB 문지기가 거절하고, 그때는 조용히 넘어간다.
/// 지운 것이 있을 때만 한 줄 남긴다.
async fn sweep_images(app: Arc<App>) {
    tokio::time::sleep(SWEEP_FIRST).await;
    loop {
        if app.gate().is_ok()
            && let Ok(out) = app.sj(&app.sweep_sql(true)).await
            && let Ok(n) = value::at(&out, "deleted").and_then(value::i128_of)
            && n > 0
        {
            say!("그림 청소 {n}장");
        }
        if app.gate().is_ok()
            && let Ok(out) = app.sj(&app.file_sweep_sql(true)).await
            && let Ok(n) = value::at(&out, "deleted").and_then(value::i128_of)
            && n > 0
        {
            say!("파일 청소 {n}개");
        }
        // 쓰기가 없는 동안에도 밀린 첨부를 조금씩 뽑는다
        app.ocr_later();
        tokio::time::sleep(SWEEP_EVERY).await;
    }
}

/// 재부팅 때 launchd 가 Postgres 보다 API 를 먼저 띄우면 첫 요청이 모두 500 db_error 다(11/11 08:08, 1초에 17건).
/// 듣기 전에 DB 를 잠깐 기다린다. 오래 꺼져 있으면 그냥 듣는다. 그래야 `/health` 가 db down 을 알린다.
/// 시험에서만 `ENGRAM_DB_WAIT`(초)로 줄인다.
async fn wait_for_db(pg: &Pg) {
    let budget = std::env::var("ENGRAM_DB_WAIT").ok().and_then(|s| s.parse().ok()).map_or(DB_WAIT, Duration::from_secs);
    let t0 = Instant::now();
    while pg.scalar("select 1").await.is_err() {
        if t0.elapsed() >= budget {
            say!("DB 없이 시작 {}초 기다림", t0.elapsed().as_secs());
            return;
        }
        tokio::time::sleep(DB_RETRY).await;
    }
    if t0.elapsed() >= DB_RETRY {
        say!("DB 붙음 {}초 기다림", t0.elapsed().as_secs());
    }
}

#[derive(Default)]
struct Flags {
    config: Option<String>,
    db: Option<String>,
    port: Option<u16>,
}

/// argparse 처럼 `--이름 값`, `--이름=값`, 줄인 이름을 받는다.
fn parse_flags(args: impl Iterator<Item = String>) -> Result<Flags, String> {
    let mut flags = Flags::default();
    let mut args = args;
    while let Some(arg) = args.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (arg, None),
        };
        let which = ["--config", "--db", "--port"].into_iter().find(|o| name.len() > 2 && o.starts_with(&name));
        let which = which.ok_or_else(|| format!("모르는 인자: {name}"))?;
        let value = inline.or_else(|| args.next()).ok_or_else(|| format!("{which} 에 값이 없음"))?;
        match which {
            "--config" => flags.config = Some(value),
            "--db" => flags.db = Some(value),
            _ => flags.port = Some(value.parse().map_err(|_| "--port 는 숫자".to_owned())?),
        }
    }
    Ok(flags)
}

/// 정본 판정에 쓰는 내 이름. 시험에서만 `ENGRAM_SELF_HOST` 로 바꿔 끼운다.
fn self_host() -> Result<String, String> {
    if let Ok(forced) = std::env::var("ENGRAM_SELF_HOST")
        && !forced.is_empty()
    {
        return Ok(forced);
    }
    let out = Command::new("/usr/sbin/scutil").args(["--get", "LocalHostName"]).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("scutil 실패 {}", out.status));
    }
    Ok(py::strip(&String::from_utf8_lossy(&out.stdout)).to_owned())
}

fn epoch_of(raw: &toml::Table) -> Result<i64, String> {
    match raw.get("epoch") {
        Some(toml::Value::Integer(n)) => Ok(*n),
        Some(toml::Value::String(s)) => s.parse().map_err(|_| "설정 epoch 가 숫자가 아님".to_owned()),
        _ => Err("설정 epoch 가 없음".to_owned()),
    }
}

async fn start(flags: Flags) -> Result<u8, String> {
    let raw = load_config(flags.config.as_deref().ok_or("--config 가 필요함")?)?;
    let engram_url = raw.get("engram_url").and_then(toml::Value::as_str).ok_or("설정 engram_url 이 없음")?;
    let url = urlsplit(engram_url).map_err(|_| "engram_url 을 못 읽음".to_owned())?;
    let host = url.hostname();
    let port = match flags.port.filter(|&p| p != 0) {
        Some(p) => Some(p),
        None => url.port().map_err(|_| "engram_url 포트를 못 읽음".to_owned())?,
    };
    if host.as_deref() != Some("127.0.0.1") {
        println!("멈춤: engram_url 은 127.0.0.1 만 허용");
        return Ok(2);
    }
    let port = port.ok_or("포트가 없음")?;
    let db = raw.get("db").and_then(toml::Value::as_table).ok_or("설정 db 가 없음")?;
    let pg = Pg::new(db, flags.db.as_deref())?;
    wait_for_db(&pg).await;
    let me = self_host()?;
    let primary_host = raw.get("primary_host").and_then(toml::Value::as_str).ok_or("설정 primary_host 가 없음")?.to_owned();
    let epoch = epoch_of(&raw)?;
    guard::require_via(&raw).map_err(str::to_owned)?;
    let extra = raw.get("engram_allowed_hosts").and_then(toml::Value::as_array);
    let allowed = LOOPBACK_NAMES
        .map(str::to_owned)
        .into_iter()
        .chain(extra.into_iter().flatten().filter_map(|h| Some(h.as_str()?.to_lowercase())))
        .collect();
    let (modules, warn) = engram_core::module::Modules::from_config(&raw);
    for w in warn {
        say!("{w}");
    }
    let (modules, gone) = modules.only(&routes::built());
    if !gone.is_empty() {
        say!("이 실행 파일에 빌드되지 않은 모듈은 껐어요 {}", gone.join(","));
    }
    if modules.names().len() < engram_core::module::ALL.len() {
        say!("켠 모듈 {}", modules.names().join(","));
    }
    let requested = models_requested(&raw, flags.db.is_some());
    let models_url = raw.get("models_url").and_then(toml::Value::as_str).filter(|u| !u.is_empty()).map(str::to_owned);
    let app = Arc::new(App {
        raw,
        pg,
        me,
        primary_host,
        epoch,
        allowed,
        modules,
        models: OnceLock::new(),
        missing: Mutex::new((None, 0)),
        forgot: Mutex::new(None),
        refill: tokio::sync::Mutex::new(None),
        notes_fill: tokio::sync::Mutex::new(()),
        notes_stale: std::sync::atomic::AtomicBool::new(false),
        tag_renames: Mutex::default(),
        daily_lock: Default::default(),
        routine_lock: Default::default(),
    });
    // 모델은 프로세스 안에서 띄우지 않는다. models_url 이 없으면 키워드 검색만 한다
    if requested && let Some(url) = models_url {
        let client = Models::new(&url)?;
        if client.ready().await {
            attach_models(&app, client);
        } else {
            tokio::spawn(wait_for_models(app.clone(), client));
        }
    }
    if app.models().is_none() {
        say!("모델 없음 embed=False rerank=False");
    }
    #[cfg(feature = "ledger")]
    registro::say_hello(&app.raw);
    tokio::spawn(sweep_images(app.clone()));
    // 리베레토로 잠시 끊긴 보내기를 다시 보낸다(연결이 켜진 동안만)
    #[cfg(feature = "libretto")]
    tokio::spawn(libretto::send_later(app.clone()));
    // 론도 연결이 켜진 동안 한 시간마다 작업실의 작업 목록을 읽는다
    #[cfg(feature = "rondo")]
    tokio::spawn(board::read_later(app.clone()));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| e.to_string())?;
    say!("engram 시작 127.0.0.1:{port} self_host={} primary_host={} epoch={}", app.me, app.primary_host, app.epoch);
    let router = Router::new().fallback(http::entry).with_state(app);
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            // 파일 수가 바닥나면 잠깐 쉰다. 멈추면 launchd 도 살리지 못한다
            tokio::time::sleep(ACCEPT_WAIT).await;
            continue;
        };
        let router = router.clone();
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |req| router.clone().oneshot(req));
            // half_close 가 없으면 다 보내고 바로 닫은 손님의 쓰기를 본문을 읽기 전에 잃는다.
            // keep_alive 끄기는 요청 하나에 연결 하나, 대문자는 머리글 이름 바이트다
            let mut conn = hyper::server::conn::http1::Builder::new();
            conn.half_close(true).keep_alive(false).title_case_headers(true);
            let _ = conn.serve_connection(hyper_util::rt::TokioIo::new(stream), service).await;
        });
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let flags = match parse_flags(std::env::args().skip(1)) {
        Ok(flags) => flags,
        Err(e) => {
            say!("engram: {e}");
            return ExitCode::from(2);
        }
    };
    match start(flags).await {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            say!("engram: {e}");
            ExitCode::from(1)
        }
    }
}
