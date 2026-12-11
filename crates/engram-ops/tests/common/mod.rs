//! SQL 시험(핵심·기반, 작업판·지우기·태그·영역)이 함께 쓰는 것. `Core`·`reject`·`kst`·`fails`·`create_project`,
//! `start_api`, 마이그레이션을 앞 번호까지만 적용하기, 화면 함수 부르기(statuspage `--calls`),
//! 작은 도우미, 지우기 시험의 행 수 세기와 임베딩 넣기, 내보내기 폴더 읽기다.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use engram_core::pg::{PgFail, lit_opt, lit_str};
use engram_testkit::db::{TestDb, admin, base};
use engram_testkit::proc::{Proc, cargo_bin, cargo_bin_with, free_port, wait_port};
use engram_testkit::{Tmp, Value, http, json};

pub type R = Result<Value, PgFail>;

pub const D0: &str = "2026-03-10";
pub const D1: &str = "2026-03-11";
pub const D2: &str = "2026-03-12";
pub const MODEL: &str = "nlpai-lab/KURE-v3";

pub fn kst(day: &str, hm: &str) -> String {
    format!("{day}T{hm}:00+09:00")
}

/// `{상대 경로: 바이트}`. 꼭대기 링크는 따라가고 안쪽은 진짜 파일만.
pub fn tree(out: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut m = BTreeMap::new();
    let mut stack = vec![out.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                m.insert(p.strip_prefix(out).unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap());
            }
        }
    }
    m
}

/// `datetime.now(KST).date().isoformat()`.
pub fn today() -> String {
    engram_testkit::time::Dt::now_kst().fmt("%Y-%m-%d")
}

/// 남기기·바꾸기의 이름 인자. 기본값은 아래 `O` 다.
#[derive(Clone, Copy)]
pub struct Opt<'a> {
    pub at: Option<&'a str>,
    pub key: Option<&'a str>,
    pub text: Option<&'a str>,
    pub said_by: &'a str,
    pub actor: &'a str,
    pub epoch: Option<i64>,
}

pub const O: Opt<'static> = Opt { at: None, key: None, text: None, said_by: "user", actor: "mybot", epoch: None };

pub fn at(t: &str) -> Opt<'_> {
    Opt { at: Some(t), ..O }
}

/// `test_core_db.Core`. 같은 SQL 을 시험 DB 에 앱 사용자로 보낸다.
pub struct Core<'a> {
    pub db: &'a TestDb,
    pub host: String,
    pub epoch: i64,
}

impl<'a> Core<'a> {
    pub fn new(db: &'a TestDb) -> Core<'a> {
        Core { db, host: base().primary_host().to_owned(), epoch: base().epoch() }
    }

    /// `json.loads(pg.scalar(sql))`. 거부는 `Err`.
    pub fn try_call(&self, sql: &str) -> R {
        let s = self.db.scalar(sql)?;
        Ok(serde_json::from_str(&s).unwrap_or_else(|e| panic!("JSON 이 아님({e}): {s}")))
    }

    pub fn call(&self, sql: &str) -> Value {
        self.try_call(sql).unwrap_or_else(|e| panic!("SQL 실패 {e:?}: {sql}"))
    }

    pub fn scalar(&self, sql: &str) -> String {
        self.db.scalar(sql).unwrap_or_else(|e| panic!("SQL 실패 {e:?}: {sql}"))
    }

    pub fn run(&self, sql: &str) -> Result<String, PgFail> {
        self.db.run(sql)
    }

    /// `pg.json(select)`.
    pub fn rows(&self, sql: &str) -> Value {
        self.db.rows(sql)
    }

    pub fn capture(&self, items: &Value, key: &str, o: Opt) -> R {
        self.try_call(&format!(
            "select core.capture({}, {}, {}, {}, {}, {}, {}::jsonb, {})",
            lit_str(&self.host),
            o.epoch.unwrap_or(self.epoch),
            lit_str(o.actor),
            lit_str(key),
            lit_str(o.said_by),
            lit_str(o.text.unwrap_or("원문")),
            lit_str(&items.to_string()),
            lit_opt(o.at)
        ))
    }

    pub fn update(&self, id: i64, version: i64, changes: &Value, o: Opt) -> R {
        self.try_call(&format!(
            "select core.update_item({}, {}, {}, {id}, {version}, {}::jsonb, {}, {}, {}, {})",
            lit_str(&self.host),
            self.epoch,
            lit_str(o.actor),
            lit_str(&changes.to_string()),
            lit_opt(o.at),
            lit_opt(o.key),
            lit_opt(o.text),
            lit_str(o.said_by)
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

    pub fn day(&self, d: &str) -> Value {
        self.call(&format!("select core.day_view({}::date)", lit_str(d)))
    }

    /// 원문·항목·기록 수.
    pub fn counts(&self) -> Value {
        self.rows(
            "select (select count(*) from core.documents) as docs, (select count(*) from core.items) as items, \
             (select count(*) from core.item_events) as events",
        )[0]
        .clone()
    }
}

/// 거절 코드, 통과하면 `None`.
/// 거절이 아닌 실패는 이름으로 돌려 확인이 실패하게 한다.
pub fn reject<T>(r: Result<T, PgFail>) -> Option<String> {
    match r {
        Ok(_) => None,
        Err(PgFail::Reject(code)) => Some(code),
        Err(e) => Some(format!("{e:?}")),
    }
}

/// kb_reject 코드나 어긴 제약 이름. 통과하면 `None`.
/// 앱 사용자로 돌린다. `PgFail::Error` 에는 오류 글이 없어, 실패한 같은 문장을 관리자 psql 로 다시 돌려 그 글에서 제약 이름을 읽는다.
/// 실패한 문장은 아무것도 남기지 않으므로 다시 돌려도 같은 자리에서 떨어진다.
pub fn fails(c: &Core, sql: &str) -> Option<String> {
    match c.run(sql) {
        Ok(_) => None,
        Err(PgFail::Reject(code)) => Some(code),
        Err(PgFail::Error) => {
            let msg = match admin(&c.db.name, sql) {
                Ok(_) => return Some("앱 사용자로는 실패, 관리자로는 통과".to_owned()),
                Err(m) => m,
            };
            let re = regex::Regex::new(r#"constraint "([^"]+)""#).unwrap();
            Some(re.captures(&msg).map_or(msg.clone(), |m| m[1].to_owned()))
        }
        Err(e) => Some(format!("{e:?}")),
    }
}

/// `view[k]` 줄 가운데 id 가 같은 것이 있는 칸 이름(정렬).
pub fn sections(view: &Value, id: i64) -> Vec<&'static str> {
    let mut out: Vec<&str> = ["done", "open", "notes", "logs", "events"]
        .into_iter()
        .filter(|k| view[*k].as_array().is_some_and(|rows| rows.iter().any(|r| r["id"].as_i64() == Some(id))))
        .collect();
    out.sort();
    out
}

pub fn row(view: &Value, section: &str, id: i64) -> Value {
    view[section]
        .as_array()
        .and_then(|a| a.iter().find(|r| r["id"].as_i64() == Some(id)))
        .cloned()
        .unwrap_or_else(|| panic!("{section} 에 {id} 없음"))
}

pub fn id(v: &Value) -> i64 {
    v["id"].as_i64().unwrap_or_else(|| panic!("id 가 없음: {v}"))
}

pub fn ids(rows: &Value) -> Vec<i64> {
    rows.as_array().map_or_else(Vec::new, |a| a.iter().map(|r| r["id"].as_i64().unwrap_or(-1)).collect())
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

/// `base` 에 `over` 를 덮어쓴 사본.
pub fn with(base: &Value, over: Value) -> Value {
    let mut out = base.clone();
    for (k, v) in over.as_object().unwrap() {
        out[k] = v.clone();
    }
    out
}

static SEQ: AtomicU64 = AtomicU64::new(0);

/// `test_foundation_db.key()`.
pub fn key() -> String {
    format!("k{}", SEQ.fetch_add(1, Ordering::Relaxed))
}

/// 값을 SQL 글로: 글자는 base64, 수는 그대로, null 은 null.
pub fn lit_v(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "null".to_owned(),
        Some(Value::String(s)) => lit_str(s),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => panic!("lit 에 못 넣음: {other}"),
    }
}

/// `test_foundation_db` 의 `j(v)`: None 은 null, 아니면 JSON 글을 jsonb 로.
pub fn lit_j(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "null".to_owned(),
        Some(v) => format!("{}::jsonb", lit_str(&v.to_string())),
    }
}

/// `test_foundation_db.create_project(c, name, **kw)`. kw 는 이름 인자를 JSON 으로 적는다.
pub fn create_project(c: &Core, name: &str, kw: &Value) -> R {
    let l = |k: &str| lit_v(kw.get(k));
    let j = |k: &str| lit_j(kw.get(k));
    let subkind = kw.get("subkind").and_then(Value::as_str).unwrap_or("project");
    let source_key = kw.get("source_key").and_then(Value::as_str).filter(|s| !s.is_empty()).map_or_else(key, str::to_owned);
    c.try_call(&format!(
        "select core.create_project({}, {}, 'admin', {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})",
        lit_str(&c.host),
        c.epoch,
        lit_str(name),
        lit_str(subkind),
        l("type"),
        l("status"),
        l("due"),
        l("summary"),
        j("aliases"),
        l("parent"),
        j("props"),
        j("raw_frontmatter"),
        l("source_path"),
        j("archive"),
        lit_str(&source_key),
        l("occurred_at")
    ))
}

pub fn add_alias(c: &Core, item_id: i64, alias: &str) -> Result<String, PgFail> {
    c.run(&format!("select core.add_alias({}, {}, 'admin', {item_id}, {});", lit_str(&c.host), c.epoch, lit_str(alias)))
}

// ---- 마이그레이션 ----

fn migrations_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../engram/migrations")
}

/// 그 번호까지만 올린다. 시험이 옛 판의 DB 에서 시작할 때 쓴다.
pub fn migrate_upto(db: &TestDb, upto: Option<i64>) -> std::process::Output {
    let Some(upto) = upto else { return db.migrate(&base().path) };
    std::process::Command::new(engram_testkit::proc::cargo_bin("engram-ops", "engram-migrate"))
        .args(["--config", &base().path.to_string_lossy(), "--db", &db.name, "--upto", &upto.to_string()])
        .output()
        .unwrap()
}

pub fn version(db: &TestDb) -> i64 {
    db.scalar("select coalesce(max(version), 0) from public.schema_migrations").unwrap().parse().unwrap()
}

pub fn stdout(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

// ---- API 와 화면 함수 ----

/// 띄운 API(`engram`). 값이 사라질 때 멈춘다.
pub struct Api {
    pub port: u16,
    _proc: Proc,
}

impl Api {
    pub fn get(&self, path: &str) -> (u16, Value) {
        http::call(self.port, "GET", path, None)
    }

    pub fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        http::call(self.port, "POST", path, Some(body))
    }
}

/// 시험 설정. 모델 주소는 늘 덮어쓴다(바탕 설정의 운영 모델 포트에 닿지 않게). 모델이 없으면 닫힌 9번.
pub fn conf(tmp: &Tmp, name: &str, models_url: Option<&str>, over: &[(&str, toml::Value)]) -> PathBuf {
    let mut all: Vec<(&str, toml::Value)> = vec![
        ("engram_actors", toml::Value::Array(vec!["mybot".into(), "user".into()])),
        ("models", toml::Value::Boolean(models_url.is_some())),
        ("models_url", toml::Value::String(models_url.unwrap_or("http://127.0.0.1:9").to_owned())),
    ];
    all.extend(over.iter().cloned());
    base().write(&tmp.join(name), &all)
}

/// API 를 빈 포트에 띄운다. `db` 가 없으면 `--db` 를 주지 않는다(설정의 db.name 은 시험 DB 로 덮어 둔다).
/// 바깥 셸의 `ENGRAM_MODELS`·`ENGRAM_SELF_HOST` 는 지우고 `env` 만 준다.
pub fn start_api(cfg: &Path, db: Option<&str>, env: &[(&str, &str)], log: &Path) -> Api {
    let port = free_port();
    let log = File::options().create(true).append(true).open(log).unwrap();
    let mut cmd = Command::new(cargo_bin("engram-api", "engram"));
    cmd.args(["--config", &cfg.to_string_lossy(), "--port", &port.to_string()]);
    if let Some(db) = db {
        cmd.args(["--db", db]);
    }
    cmd.env_remove("ENGRAM_MODELS").env_remove("ENGRAM_SELF_HOST").envs(env.iter().copied()).stdout(Stdio::null()).stderr(log);
    let mut p = Proc::spawn(&mut cmd);
    wait_port(&mut p, port, Duration::from_secs(10));
    Api { port, _proc: p }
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

/// 화면 함수 `pages.<이름>(*args)` 들을 statuspage `--calls`(testing 기능)로 부른다. 답은 `ok` 글.
pub fn page_calls(calls: &[(&str, Value)]) -> Vec<String> {
    let bin = cargo_bin_with("engram-statuspage", "engram-statuspage", &["testing"]);
    let mut p = Command::new(bin).arg("--calls").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = p.stdin.take().unwrap();
    for (name, args) in calls {
        writeln!(input, "{}", json!({"fn": name, "args": args})).unwrap();
    }
    drop(input);
    let out = p.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| {
            let v: Value = serde_json::from_str(l).unwrap();
            v["ok"].as_str().unwrap_or_else(|| panic!("화면 함수 실패: {v}")).to_owned()
        })
        .collect()
}

/// 예전 /day 페이지의 할 일·변경 기록 부분. 지금은 /tasks·일간이 같은 함수로 그린다.
/// `task_groups` 뒤에 `day_record` 를 잇는다.
pub fn day_body(v: &Value) -> String {
    page_calls(&[("pages.task_groups", json!([v, null])), ("pages.day_record", json!([v, null]))]).concat()
}

/// 봇의 오늘·그날 보기. API 의 `/today`·`/day` 다.
pub fn views(c: &Core, day: &str) -> Vec<Value> {
    let tmp = Tmp::new("fnd-views");
    let host = c.host.clone();
    let api =
        start_api(&conf(&tmp, "views.toml", None, &[]), Some(&c.db.name), &[("ENGRAM_SELF_HOST", host.as_str())], &tmp.join("api.log"));
    let (s1, today) = api.get("/today");
    let (s2, that) = api.get(&format!("/day?date={day}"));
    assert_eq!((s1, s2), (200, 200), "{today} {that}");
    vec![today, that]
}

/// 봇의 그리기(`engram_cli::render`)에 넘길 값.
pub fn core_value(v: &Value) -> engram_core::json::Value {
    engram_core::json::loads(&v.to_string()).unwrap()
}

// ---- 날것 모델 서버 ----

/// 요청 한 개를 읽어 `(경로, 본문 JSON)`.
fn read_req(s: &mut TcpStream) -> Option<(String, Value)> {
    let mut r = BufReader::new(s.try_clone().ok()?);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let path = line.split_whitespace().nth(1)?.to_owned();
    let mut len = 0;
    loop {
        let mut h = String::new();
        r.read_line(&mut h).ok()?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    Some((path, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

/// 날것 바이트로 답하는 모델 서버. testkit `Fake` 는 Content-Length 를 맞춰 쓰므로 잘린 답을 못 낸다.
/// 연결 `limit` 개만 받고 듣기를 닫는다. 그 뒤 연결은 거절된다.
pub fn raw_models(limit: usize, answer: impl Fn(&str, &Value) -> Vec<u8> + Send + 'static) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for _ in 0..limit {
            let Ok((mut s, _)) = l.accept() else { return };
            if let Some((path, body)) = read_req(&mut s) {
                let _ = s.write_all(&answer(&path, &body));
            }
        }
    });
    port
}

/// `HTTP/1.0 200` JSON 답 바이트.
pub fn json_bytes(v: &Value) -> Vec<u8> {
    let body = v.to_string();
    format!("HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

pub fn ready() -> Value {
    json!({"ok": true, "embed": true, "rerank": true})
}

/// `n` 차원 0 벡터에서 `at` 칸만 1.
pub fn unit(at: usize) -> Value {
    Value::Array((0..1024).map(|i| json!(if i == at { 1.0 } else { 0.0 })).collect())
}

/// 로그에서 채우기 줄(`임베딩 보류 …`, `빈 벡터 채움 …`)만.
pub fn fill_lines(log: &str) -> Vec<String> {
    log.lines().filter(|l| l.starts_with("임베딩 보류") || l.starts_with("빈 벡터 채움")).map(str::to_owned).collect()
}

/// `test_foundation_upgrade.seed_legacy`. 008 까지의 옛 함수로 글자 프로젝트(A, B)를 단 데이터를 넣는다. 첫 할 일(옛 A 하나)을 돌려준다.
pub fn seed_legacy(c: &Core) -> Value {
    let one = |items: Value, key: &str, day: &str, hm: &str| c.capture(&items, key, at(&kst(day, hm))).unwrap()["items"].clone();
    let tasks = one(
        json!([{"kind": "task", "title": "옛 A 하나", "project": "A", "day": D0},
               {"kind": "task", "title": "옛 A 둘", "project": "A", "day": D1},
               {"kind": "task", "title": "옛 B", "project": "B", "day": D0},
               {"kind": "task", "title": "옛 소속 없음", "day": D0}]),
        "legacy-tasks",
        D0,
        "09:00",
    );
    one(json!([{"kind": "note", "title": "옛 메모", "project": "A", "body": "A 이야기"}]), "legacy-note-0", D0, "10:00");
    one(json!([{"kind": "note", "title": "옛 둘째 날 메모"}]), "legacy-note-1", D1, "10:00");
    one(json!([{"kind": "event", "title": "옛 일정", "day": D0, "starts_at": "15:00"}]), "legacy-event", D0, "09:30");
    let redo = id(&one(json!([{"kind": "task", "title": "옛 다시 연 일", "project": "B", "day": D0}]), "legacy-redo", D0, "08:00")[0]);
    for (v, (status, hm)) in [("done", "11:00"), ("todo", "12:00"), ("done", "13:00")].into_iter().enumerate() {
        c.update(redo, v as i64 + 1, &json!({"status": status}), at(&kst(D0, hm))).unwrap();
    }
    c.update(id(&tasks[1]), 1, &json!({"status": "done"}), at(&kst(D1, "09:00"))).unwrap();
    let bulk: Vec<Value> = (0..200).map(|i| json!({"kind": "task", "title": format!("옛 몰아 넣은 일 {i}")})).collect();
    one(Value::Array(bulk), "legacy-bulk", D0, "07:00");
    tasks[0].clone()
}

// ---- test_foundation_db 의 작은 도우미(작업판·지우기·영역 시험도 쓴다) ----

pub const COMMON: [&str; 5] = ["계획중", "진행중", "완료", "보류", "보관"];

pub fn statuses(pairs: &[(&str, &str)]) -> Value {
    Value::Array(pairs.iter().map(|(v, s)| json!({"value": v, "stage": s})).collect())
}

pub fn common_statuses() -> Vec<(&'static str, &'static str)> {
    COMMON.iter().map(|s| (*s, *s)).collect()
}

pub fn put_type(
    c: &Core,
    name: &str,
    kind: &str,
    subkinds: &[&str],
    statuses: &Value,
    props: &Value,
    expected: Option<i64>,
) -> Result<i64, PgFail> {
    let subs = engram_core::json::Value::List(subkinds.iter().map(|s| engram_core::json::Value::str(*s)).collect());
    let s = c.db.scalar(&format!(
        "select core.put_type({}, {}, 'admin', {}, {}, {}, {}::jsonb, {}::jsonb, {})",
        lit_str(&c.host),
        c.epoch,
        lit_str(name),
        lit_str(kind),
        engram_core::pg::lit(&subs).unwrap(),
        lit_str(&statuses.to_string()),
        lit_str(&props.to_string()),
        expected.map_or("null".to_owned(), |e| e.to_string())
    ))?;
    Ok(s.parse().unwrap())
}

/// `project(c, title, subkind="project", day=None, body=None, **kw)`. `day`→due, `body`→summary.
pub fn project(c: &Core, title: &str, kw: Value) -> R {
    let mut kw = kw;
    let m = kw.as_object_mut().unwrap();
    if let Some(d) = m.shift_remove("day") {
        m.insert("due".into(), d);
    }
    if let Some(b) = m.shift_remove("body") {
        m.insert("summary".into(), b);
    }
    let made = create_project(c, title, &kw)?;
    c.try_call(&format!("select core.item({})", made["project"]["id"]))
}

pub fn p(c: &Core, title: &str, kw: Value) -> Value {
    project(c, title, kw).unwrap()
}

/// `one(c, kind, title, **kw)`.
pub fn one(c: &Core, kind: &str, title: &str, kw: Value) -> R {
    let item = with(&json!({"kind": kind, "title": title}), kw);
    Ok(c.capture(&json!([item]), &key(), O)?["items"][0].clone())
}

pub fn o(c: &Core, kind: &str, title: &str, kw: Value) -> Value {
    one(c, kind, title, kw).unwrap()
}

pub fn link_sql(c: &Core, f: i64, t: i64, kind: &str) -> String {
    format!("select core.add_link({}, {}, 'admin', {f}, {t}, {}, '{{}}'::jsonb, null)", lit_str(&c.host), c.epoch, lit_str(kind))
}

pub fn add_link(c: &Core, f: i64, t: i64, kind: &str) -> Result<i64, PgFail> {
    Ok(c.db.scalar(&link_sql(c, f, t, kind))?.parse().unwrap())
}

pub fn remove_link(c: &Core, link_id: i64) -> Result<String, PgFail> {
    c.run(&format!("select core.remove_link({}, {}, 'admin', {link_id}, null);", lit_str(&c.host), c.epoch))
}

/// `test_core_db.task(title, day=D0, **kw)`.
pub fn task(title: &str, kw: Value) -> Value {
    with(&json!({"kind": "task", "title": title, "day": D0}), kw)
}

// ---- 지우기 시험 ----

/// `test_purge.rows(pg)`: 지우기가 닿는 표의 행 수.
pub fn purge_rows(c: &Core) -> Value {
    c.rows(
        "select (select count(*) from core.documents) as documents, (select count(*) from core.items) as items, \
         (select count(*) from core.item_events) as item_events, (select count(*) from core.links) as links, \
         (select count(*) from core.link_events) as link_events, (select count(*) from core.aliases) as aliases, \
         (select count(*) from core.alias_events) as alias_events, \
         (select count(*) from search.embeddings) as embeddings",
    )[0]
    .clone()
}

/// `before[k] - after[k]` 를 키마다.
pub fn diff(before: &Value, after: &Value) -> Value {
    Value::Object(
        before.as_object().unwrap().iter().map(|(k, v)| (k.clone(), json!(v.as_i64().unwrap() - after[k].as_i64().unwrap()))).collect(),
    )
}

/// 원문마다 늘 같은 벡터(0.5 가 1024개)를 넣는다. 모델 서버 없이
/// 임베딩 넣기가 보내는 SQL(쓰기 문지기 + 조각마다 한 줄)을 그대로 보낸다. 조각은 코드포인트 2,000자다.
pub fn embed_docs(c: &Core, docs: &[i64]) {
    let list = docs.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let texts = c.rows(&format!("select id, text from core.documents where id in ({list}) order by id"));
    let vec = format!("'[{}]'::vector", vec!["0.5"; 1024].join(","));
    let mut script = format!("begin;\nselect kb.assert_writable({}, {});\n", lit_str(&c.host), c.epoch);
    for d in texts.as_array().unwrap() {
        let chars: Vec<char> = d["text"].as_str().unwrap().chars().collect();
        for n in 0..chars.len().div_ceil(2000).max(1) {
            script.push_str(&format!(
                "insert into search.embeddings (document_id, chunk_no, model, embedding) values ({}, {n}, {}, {vec}) \
                 on conflict (document_id, chunk_no, model) do update set embedding = excluded.embedding;\n",
                d["id"],
                lit_str(MODEL)
            ));
        }
    }
    script.push_str("commit;\n");
    c.run(&script).unwrap();
}
