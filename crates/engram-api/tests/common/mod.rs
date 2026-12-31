//! 이 묶음의 API 시험이 함께 쓰는 것. API 띄우기와 HTTP 부르기, 설정 사본, 핵심 SQL 손잡이, 빈 벡터 세기다.
#![allow(dead_code)]

pub mod routes;

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use engram_core::pg::{lit_opt, lit_str};
use engram_testkit::db::{TestDb, base};
use engram_testkit::proc::{Proc, free_port, wait_port};
use engram_testkit::{Tmp, Value, http};

pub const EVIL: &[(&str, &str)] = &[("Origin", "https://evil.example")];
pub const MODEL: &str = "nlpai-lab/KURE-v3";

/// 띄운 API. 값이 사라질 때 멈춘다.
pub struct Api {
    pub port: u16,
    _proc: Proc,
}

/// 빈 포트에 띄우고 연결을 받을 때까지 기다린다.
/// 환경 변수는 시험이 주는 것만 준다. 바깥 셸의 `ENGRAM_MODELS`·`ENGRAM_SELF_HOST` 는 지운다.
pub fn start_api(cfg: &Path, db: &str, env: &[(&str, &str)], log: Option<&File>) -> Api {
    let port = free_port();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_engram"));
    cmd.args(["--config", &cfg.to_string_lossy(), "--db", db, "--port", &port.to_string()])
        .env_remove("ENGRAM_MODELS")
        .env_remove("ENGRAM_SELF_HOST")
        .envs(env.iter().copied())
        .stdout(Stdio::null())
        .stderr(log.map_or(Stdio::null(), |f| f.try_clone().unwrap().into()));
    let mut p = Proc::spawn(&mut cmd);
    wait_port(&mut p, port, Duration::from_secs(10));
    Api { port, _proc: p }
}

impl Api {
    pub fn get(&self, path: &str) -> (u16, Value) {
        http::call(self.port, "GET", path, None)
    }

    pub fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        http::call(self.port, "POST", path, Some(body))
    }

    pub fn put(&self, path: &str, body: &Value) -> (u16, Value) {
        http::call(self.port, "PUT", path, Some(body))
    }

    /// JSON 본문으로 부른다. 돌려주는 것은 (상태 코드, JSON 답).
    pub fn call(&self, method: &str, path: &str, body: Option<&Value>, headers: &[(&str, &str)]) -> (u16, Value) {
        let b = body.map(|v| v.to_string().into_bytes());
        self.bytes(method, path, b.as_deref(), headers)
    }

    /// 본문 바이트 그대로(NaN 같은 표준 밖 JSON).
    pub fn bytes(&self, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> (u16, Value) {
        let r = http::request(self.port, method, path, body, headers);
        (r.status, r.json())
    }
}

/// 시험 설정. `engram_testkit::db::base()` 를 덮어쓴 사본을 임시 폴더에 쓴다.
pub fn conf(tmp: &Tmp, name: &str, over: &[(&str, toml::Value)]) -> PathBuf {
    base().write(&tmp.join(name), over)
}

pub fn strs(items: &[&str]) -> toml::Value {
    toml::Value::Array(items.iter().map(|s| toml::Value::String((*s).to_owned())).collect())
}

pub fn s(v: &str) -> toml::Value {
    toml::Value::String(v.to_owned())
}

/// 바탕 설정에서 위 칸 열쇠를 빼고 덮어쓴 사본.
pub fn conf_without(tmp: &Tmp, name: &str, drop: &[&str], over: &[(&str, toml::Value)]) -> PathBuf {
    let mut raw = base().raw.clone();
    for k in drop {
        raw.remove(*k);
    }
    for (k, v) in over {
        raw.insert((*k).to_owned(), v.clone());
    }
    let p = tmp.join(name);
    std::fs::write(&p, raw.to_string()).unwrap();
    p
}

/// `base` 에 `over` 를 덮어쓴 사본. 있던 열쇠는 제자리에서 바뀐다.
pub fn with(base: &Value, over: Value) -> Value {
    let mut out = base.clone();
    for (k, v) in over.as_object().unwrap() {
        out[k] = v.clone();
    }
    out
}

/// `key` 를 뺀 사본.
pub fn without(base: &Value, key: &str) -> Value {
    let mut out = base.clone();
    out.as_object_mut().unwrap().shift_remove(key);
    out
}

/// 값의 참·거짓. null, 0, 빈 글·목록·사전은 거짓이다.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// 글자(코드포인트) 수. `len(s)`.
pub fn chars(v: &Value) -> usize {
    v.as_str().map_or(0, |s| s.chars().count())
}

/// 줄 목록에서 id 가 같은 것. 없으면 `{}`.
pub fn pick(rows: &Value, id: i64) -> Value {
    rows.as_array()
        .and_then(|a| a.iter().find(|r| r["id"].as_i64() == Some(id)))
        .cloned()
        .unwrap_or_else(|| Value::Object(Default::default()))
}

/// `urllib.request.quote`. 영숫자와 `_.-~/` 밖은 `%XX`.
pub fn q(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"_.-~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// `urllib.parse.urlencode`. 영숫자와 `_.-~` 밖은 `%XX`, 빈칸은 `+`.
pub fn form(pairs: &[(&str, &str)]) -> String {
    let plus = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b' ' => "+".to_owned(),
                b if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) => (b as char).to_string(),
                b => format!("%{b:02X}"),
            })
            .collect()
    };
    pairs.iter().map(|(k, v)| format!("{}={}", plus(k), plus(v))).collect::<Vec<_>>().join("&")
}

/// `set(d)`. 객체의 열쇠 모음. 객체가 아니면 빈 모음.
pub fn keyset(v: &Value) -> BTreeSet<String> {
    v.as_object().map_or_else(BTreeSet::new, |o| o.keys().cloned().collect())
}

/// `unicodedata.normalize("NFD", s)` 의 한글 음절 부분. 시험 글자는 한글뿐이다.
pub fn nfd_hangul(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let i = c as u32;
        if !(0xAC00..=0xD7A3).contains(&i) {
            out.push(c);
            continue;
        }
        let n = i - 0xAC00;
        out.extend([0x1100 + n / 588, 0x1161 + n % 588 / 28].map(|u| char::from_u32(u).unwrap()));
        if !n.is_multiple_of(28) {
            out.push(char::from_u32(0x11A7 + n % 28).unwrap());
        }
    }
    out
}

/// `test_daily.together`. 모두 문 앞에서 기다렸다가 함께 떠나고, 답을 차례대로 모은다.
pub fn together<'a, T: Send>(jobs: Vec<Box<dyn FnOnce() -> T + Send + 'a>>) -> Vec<T> {
    let gate = std::sync::Barrier::new(jobs.len());
    std::thread::scope(|s| {
        let gate = &gate;
        let hs: Vec<_> = jobs
            .into_iter()
            .map(|job| {
                s.spawn(move || {
                    gate.wait();
                    job()
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    })
}

/// `"2026-03-10"` 을 시험 날짜 셈으로.
pub fn ymd(s: &str) -> engram_testkit::time::Dt {
    let p: Vec<i64> = s.split('-').map(|x| x.parse().unwrap()).collect();
    engram_testkit::time::Dt::date(p[0], p[1], p[2])
}

/// `date.weekday()`. 월요일 0. 1970-01-01 은 목요일이다.
pub fn weekday(d: engram_testkit::time::Dt) -> i64 {
    (d.0.div_euclid(86400) + 3).rem_euclid(7)
}

/// `[i["id"] for i in items]`.
pub fn ids(items: &Value) -> Vec<i64> {
    items.as_array().map_or_else(Vec::new, |a| a.iter().map(|i| i["id"].as_i64().unwrap_or(-1)).collect())
}

/// `datetime.now(KST).date().isoformat()`.
pub fn today_kst() -> String {
    engram_testkit::time::Dt::now_kst().fmt("%Y-%m-%d")
}

/// 조건이 맞을 때까지 `every` 마다 많아야 `n` 번 본다. 마지막 값을 돌려준다.
pub fn poll<T>(n: usize, every: Duration, mut f: impl FnMut() -> T, done: impl Fn(&T) -> bool) -> T {
    let mut v = f();
    for _ in 1..n {
        if done(&v) {
            break;
        }
        std::thread::sleep(every);
        v = f();
    }
    v
}

/// `test_core_db.Core`. 같은 SQL 을 시험 DB 에 부른다.
pub struct Core<'a> {
    pub db: &'a TestDb,
    pub host: String,
    pub epoch: i64,
}

impl<'a> Core<'a> {
    pub fn new(db: &'a TestDb) -> Core<'a> {
        Core { db, host: base().primary_host().to_owned(), epoch: base().epoch() }
    }

    pub fn call(&self, sql: &str) -> Value {
        self.db.call(sql)
    }

    pub fn scalar(&self, sql: &str) -> String {
        self.db.scalar(sql).unwrap_or_else(|e| panic!("SQL 실패 {e:?}: {sql}"))
    }

    /// `Core.capture(items, key)`. 원문 "원문", said_by user, actor mybot.
    pub fn capture(&self, items: &Value, key: &str) -> Value {
        self.capture_as(items, key, "원문", "user", None, "mybot")
    }

    /// `Core.capture(items, key, text, said_by, occurred_at, actor)`.
    pub fn capture_as(&self, items: &Value, key: &str, text: &str, said_by: &str, at: Option<&str>, actor: &str) -> Value {
        self.call(&format!(
            "select core.capture({}, {}, {}, {}, {}, {}, {}::jsonb, {})",
            lit_str(&self.host),
            self.epoch,
            lit_str(actor),
            lit_str(key),
            lit_str(said_by),
            lit_str(text),
            lit_str(&items.to_string()),
            lit_opt(at)
        ))
    }

    /// `Core.update(item_id, version, changes)`.
    pub fn update(&self, id: i64, version: i64, changes: &Value) -> Value {
        self.update_as(id, version, changes, None, None, None)
    }

    /// `Core.update(item_id, version, changes, occurred_at, key, text)`.
    pub fn update_as(&self, id: i64, version: i64, changes: &Value, at: Option<&str>, key: Option<&str>, text: Option<&str>) -> Value {
        self.call(&format!(
            "select core.update_item({}, {}, 'mybot', {id}, {version}, {}::jsonb, {}, {}, {})",
            lit_str(&self.host),
            self.epoch,
            lit_str(&changes.to_string()),
            lit_opt(at),
            lit_opt(key),
            lit_opt(text)
        ))
    }

    pub fn seed_projects(&self, names: &[&str]) {
        for n in names {
            self.call(&format!(
                "select core.create_project({}, {}, 'admin', {}, 'project', null, null, null, null, null, null, null, null, null, null, {}, null)",
                lit_str(&self.host),
                self.epoch,
                lit_str(n),
                lit_str(&format!("seed-project-{n}"))
            ));
        }
    }

    /// `Core.counts()`. 원문·항목·기록 수.
    pub fn counts(&self) -> Value {
        self.db.rows(
            "select (select count(*) from core.documents) as docs, (select count(*) from core.items) as items, \
             (select count(*) from core.item_events) as events",
        )[0]
        .clone()
    }
}

/// `engram.embed.count_missing`. 조각이 모자란 원문 수.
pub fn count_missing(db: &TestDb) -> i64 {
    let sql = format!(
        "select count(*) from (select id, greatest(1, ceil(length(text) / 2000.0)) as need from core.documents offset 0) d \
         where (select count(*) from search.embeddings e where e.document_id = d.id and e.model = {} and e.chunk_no < d.need) < d.need",
        lit_str(MODEL)
    );
    db.scalar(&sql).unwrap().parse().unwrap()
}

fn migrations_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engram/migrations")
}

/// 그 번호까지만 올린다. 시험이 옛 판의 DB 에서 시작할 때 쓴다.
pub fn migrate_upto(db: &TestDb, upto: i64) -> std::process::Output {
    std::process::Command::new(engram_testkit::proc::cargo_bin("engram-ops", "engram-migrate"))
        .args(["--config", &base().path.to_string_lossy(), "--db", &db.name, "--upto", &upto.to_string()])
        .output()
        .unwrap()
}

/// 원장의 지금 버전.
pub fn version(db: &TestDb) -> String {
    db.scalar("select max(version) from public.schema_migrations").unwrap()
}
