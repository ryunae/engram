//! 드라이브 우편함(`engram-inbox`). 클라우드 스레드가 드라이브 커넥터로 `<dir>/받을 것` 에 둔 JSON 파일을 작업판에 넣는다.
//! 맥의 드라이브 앱이 그 폴더를 내려받고, launchd 가 2분마다 한 번 부른다. 파일 하나가 작업판 글 하나다.
//!
//! 파일 모양. `v` 는 1이고 모르는 칸이 있으면 넣지 않는다. `key` 는 스레드 하나에 하나(스레드 주소).
//!   `{"v":1,"kind":"start","key":"…","title":"…","repo":"owner/name","project":"…","text":"…"}`  repo·project 중 하나는 꼭
//!   `{"v":1,"kind":"start","key":"…","id":123,"text":"…"}`  이미 있는 일을 이어받기
//!   `{"v":1,"kind":"post","key":"…","n":2,"text":"…","pr":"https://…"}`
//!   `{"v":1,"kind":"done","key":"…","n":3,"evidence":"…","text":"…"}`
//!
//! 이름표와 토큰은 파일이 아니라 설정 `[inbox]` 가 정한다. 그 이름표는 API 가 바깥 이름표로 보므로(`outside_actor`) 가린 프로젝트와
//! 가린 일에 닿지 못한다. 한 열쇠의 일은 한 세션(`inbox-<열쇠 해시>`)이 잡고, 같은 열쇠·순번은 출처 키로 한 번만 들어간다.
//! 열쇠와 일 번호의 짝은 `state_dir/inbox.json` 에 둔다. 시작이 아직 안 들어온 글은 다음 차례까지 그대로 둔다.
//! 넣은 파일은 `넣음`, 틀린 파일은 까닭 한 줄(`<이름>.까닭.txt`)과 함께 `못 넣음` 으로 옮긴다.
//! 가져가기를 마치면 `읽을 것/작업판.txt` 에 저장소가 있는 열린 일 목록(remote 토큰, 가린 일 뺌)을 글이 바뀌었을 때만 쓴다.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use engram_cli::{Status, Stop};
use engram_core::json::{self, Value, loads_bytes};
use indexmap::IndexMap;
use sha2::{Digest, Sha256};

pub const INCOMING: &str = "받을 것";
pub const APPLIED: &str = "넣음";
pub const FAILED: &str = "못 넣음";
pub const READ: &str = "읽을 것";
pub const LIST_FILE: &str = "작업판.txt";
/// 장애 기록의 출처(`engram_base::incidents`).
pub const SOURCE: &str = "inbox";
pub const MAX_BYTES: u64 = 64 * 1024;
/// 이보다 오래 `받을 것` 에 남은 파일은 장애다.
pub const STALE: Duration = Duration::from_secs(600);
const TIMEOUT: Duration = Duration::from_secs(30);
/// 작업판이 받는 가장 긴 잡기(72시간). 글과 끝내기 앞에 다시 잡아 늘린다.
const CLAIM_TTL: i64 = 259_200;
const MAX_KEY: usize = 300;
const MAX_TITLE: usize = 300;
const MAX_TEXT: usize = 20_000;

pub struct Conf {
    pub dir: PathBuf,
    pub actor: String,
    pub token: String,
    /// 「읽을 것」 목록을 읽는 remote 토큰. 없으면 목록을 쓰지 않는다.
    pub read_token: Option<String>,
    pub url: String,
    pub state_dir: PathBuf,
}

fn first_line(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("토큰 파일을 못 읽음: {} ({e})", path.display()))?;
    text.lines().next().map(|l| l.trim().to_owned()).filter(|t| !t.is_empty()).ok_or_else(|| format!("토큰 파일이 빔: {}", path.display()))
}

impl Conf {
    /// 설정의 `[inbox]`. 칸이 없으면 `None`(우편함을 안 쓴다).
    pub fn from_raw(raw: &toml::Table) -> Result<Option<Conf>, String> {
        let Some(t) = raw.get("inbox") else { return Ok(None) };
        let t = t.as_table().ok_or("설정 [inbox] 가 표가 아님")?;
        let s = |k: &str| t.get(k).and_then(toml::Value::as_str).map(str::trim).filter(|v| !v.is_empty());
        let dir = engram_core::expand(s("dir").ok_or("설정 [inbox] dir 이 없음")?);
        let actor = s("actor").ok_or("설정 [inbox] actor 가 없음")?.to_owned();
        let token = first_line(&engram_core::expand(s("token_file").ok_or("설정 [inbox] token_file 이 없음")?))?;
        let read_token = s("read_token_file").map(|p| first_line(&engram_core::expand(p))).transpose()?;
        if read_token.as_ref() == Some(&token) {
            return Err("설정 [inbox] read_token_file 과 token_file 이 같은 토큰임(읽기는 remote, 쓰기는 work 토큰으로 따로)".to_owned());
        }
        let url = raw.get("engram_url").and_then(toml::Value::as_str).ok_or("설정 engram_url 이 없음")?.to_owned();
        let state = raw.get("paths").and_then(|p| p.get("state_dir")).and_then(toml::Value::as_str).unwrap_or("~/engram/state");
        Ok(Some(Conf { dir, actor, token, read_token, url, state_dir: engram_core::expand(state) }))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    /// 일 만들기(`title` 과 repo·project) 또는 이미 있는 일 이어받기(`id`).
    Start {
        title: Option<String>,
        repo: Option<String>,
        project: Option<String>,
        id: Option<i64>,
        text: Option<String>,
    },
    Post {
        n: i64,
        text: String,
        pr: Option<String>,
    },
    Done {
        n: i64,
        evidence: String,
        text: Option<String>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Letter {
    pub key: String,
    pub kind: Kind,
}

impl Letter {
    /// 같은 열쇠의 순서. 시작이 먼저다.
    pub fn n(&self) -> i64 {
        match &self.kind {
            Kind::Start { .. } => 0,
            Kind::Post { n, .. } | Kind::Done { n, .. } => *n,
        }
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// 파일 한 개를 읽는다. 틀리면 `못 넣음` 에 적을 까닭 한 줄.
pub fn parse(raw: &[u8]) -> Result<Letter, String> {
    let Ok(Value::Dict(d)) = loads_bytes(raw) else { return Err("JSON 객체가 아님".to_owned()) };
    let kind = match d.get("kind") {
        Some(Value::Str(k)) if ["start", "post", "done"].contains(&k.as_str()) => k.as_str(),
        _ => return Err("kind 는 start, post, done 중 하나".to_owned()),
    };
    let allowed: &[&str] = match kind {
        "start" => &["v", "kind", "key", "title", "repo", "project", "id", "text"],
        "post" => &["v", "kind", "key", "n", "text", "pr"],
        _ => &["v", "kind", "key", "n", "evidence", "text"],
    };
    if let Some(k) = d.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(format!("모르는 칸: {k}"));
    }
    if !matches!(d.get("v"), Some(Value::Int(v)) if v == "1") {
        return Err("v 는 1".to_owned());
    }
    let text = |k: &str, max: usize, line: bool| -> Result<Option<String>, String> {
        match d.get(k) {
            None => Ok(None),
            Some(Value::Str(s)) => {
                let s = s.trim();
                if s.is_empty() || chars(s) > max || (line && s.contains(['\n', '\r'])) || s.contains('\0') {
                    Err(format!("{k} 는 빈 글이 아닌 {max}자 이하{}", if line { " 한 줄" } else { "" }))
                } else {
                    Ok(Some(s.to_owned()))
                }
            }
            Some(_) => Err(format!("{k} 는 글")),
        }
    };
    let int = |k: &str, max: i64| -> Result<Option<i64>, String> {
        match d.get(k) {
            None => Ok(None),
            Some(Value::Int(s)) => {
                s.parse::<i64>().ok().filter(|n| (1..=max).contains(n)).map(Some).ok_or_else(|| format!("{k} 는 1~{max}"))
            }
            Some(_) => Err(format!("{k} 는 정수")),
        }
    };
    let key = text("key", MAX_KEY, true)?.ok_or("key 가 없음")?;
    let kind = match kind {
        "start" => {
            let (title, repo, project) = (text("title", MAX_TITLE, true)?, text("repo", 200, true)?, text("project", 200, true)?);
            let id = int("id", 999_999_999_999_999_999)?;
            if id.is_some() && (title.is_some() || repo.is_some() || project.is_some()) {
                return Err("id 와 title, repo, project 는 같이 쓰지 않음".to_owned());
            }
            if id.is_none() && title.is_none() {
                return Err("title 이 없음(이미 있는 일을 이어받으면 id)".to_owned());
            }
            if id.is_none() && repo.is_none() && project.is_none() {
                return Err("repo 나 project 중 하나는 꼭".to_owned());
            }
            Kind::Start { title, repo, project, id, text: text("text", MAX_TEXT, false)? }
        }
        "post" => {
            let pr = text("pr", 500, true)?;
            if pr.as_ref().is_some_and(|p| !p.starts_with("https://")) {
                return Err("pr 은 https:// 주소".to_owned());
            }
            Kind::Post { n: int("n", 100_000)?.ok_or("n 이 없음")?, text: text("text", MAX_TEXT, false)?.ok_or("text 가 없음")?, pr }
        }
        _ => Kind::Done {
            n: int("n", 100_000)?.ok_or("n 이 없음")?,
            evidence: text("evidence", 2000, false)?.ok_or("evidence 가 없음")?,
            text: text("text", MAX_TEXT, false)?,
        },
    };
    Ok(Letter { key, kind })
}

/// 열쇠의 짧은 이름. 세션과 출처 키에 쓴다.
pub fn hash(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// 열쇠 해시와 일 번호의 짝(`state_dir/inbox.json`).
pub struct State {
    path: PathBuf,
    pub keys: IndexMap<String, i64>,
}

impl State {
    pub fn load(state_dir: &Path) -> Result<State, String> {
        let path = state_dir.join("inbox.json");
        let keys = match fs::read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => IndexMap::new(),
            Err(e) => return Err(format!("{} 를 못 읽음 ({e})", path.display())),
            Ok(raw) => {
                let bad = || format!("{} 모양이 틀림. 고치기 전에는 넣지 않음", path.display());
                let Ok(Value::Dict(d)) = loads_bytes(&raw) else { return Err(bad()) };
                let Some(Value::Dict(keys)) = d.get("keys") else { return Err(bad()) };
                let mut out = IndexMap::new();
                for (h, v) in keys {
                    let Value::Int(n) = v else { return Err(bad()) };
                    out.insert(h.clone(), n.parse::<i64>().map_err(|_| bad())?);
                }
                out
            }
        };
        Ok(State { path, keys })
    }

    /// 한 번에 바꿔 쓴다(임시 파일, 600).
    pub fn save(&self) -> Result<(), String> {
        let keys = Value::Dict(self.keys.iter().map(|(h, id)| (h.clone(), Value::int(i128::from(*id)))).collect());
        let body = json::dumps(&Value::dict([("v", Value::int(1)), ("keys", keys)]), false, false);
        let tmp = self.path.with_extension("json.tmp");
        let wrote = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .and_then(|mut f| f.write_all(body.as_bytes()).and_then(|()| f.sync_all()))
            .and_then(|()| fs::rename(&tmp, &self.path));
        wrote.map_err(|e| format!("{} 를 못 씀 ({e})", self.path.display()))
    }
}

/// API 가 못 받은 까닭.
#[derive(Debug)]
pub enum Fault {
    /// 이 파일은 다시 보내도 안 된다(400·404·409·422). `못 넣음` 으로 옮긴다.
    Reject(String),
    /// 토큰·이름표 문제(401·403). 이번 차례를 멈추고 장애로 남긴다.
    Token(String),
    /// API 가 내려가 있거나 늦다. 파일을 두고 다음 차례에 다시 한다.
    Down(String),
}

fn call(conf: &Conf, method: &str, path: &str, body: Option<&Value>, token: &str) -> Result<Value, Fault> {
    let bytes = body.map(|b| json::dumps(b, false, false));
    match engram_cli::http::call_with(&conf.url, method, path, bytes.as_deref().map(str::as_bytes), TIMEOUT, Some(token.to_owned())) {
        Ok(v) => Ok(v),
        Err(Stop::Api(Status::Code(c), body)) => {
            let why = engram_cli::render::reason(&body).ok().filter(|w| !w.is_empty()).unwrap_or_else(|| c.to_string());
            Err(match c {
                401 | 403 => Fault::Token(format!("{c} {why}")),
                400 | 404 | 409 | 422 => Fault::Reject(why),
                _ => Fault::Down(format!("{c} {why}")),
            })
        }
        Err(Stop::Api(s, _)) => Err(Fault::Down(s.text())),
        Err(Stop::Crash(e) | Stop::Input(e) | Stop::Say(e)) => Err(Fault::Down(e)),
    }
}

fn dict(pairs: Vec<(&str, Value)>) -> Value {
    Value::Dict(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn opt(v: &Option<String>) -> Option<Value> {
    v.as_deref().map(Value::str)
}

struct Writer<'a> {
    conf: &'a Conf,
}

impl Writer<'_> {
    fn post(&self, path: &str, session: &str, mut fields: Vec<(&str, Value)>) -> Result<Value, Fault> {
        fields.insert(0, ("actor", Value::str(&self.conf.actor)));
        fields.insert(1, ("session", Value::str(session)));
        call(self.conf, "POST", path, Some(&dict(fields)), &self.conf.token)
    }

    fn claim(&self, session: &str, id: i64, key: Option<String>, text: &Option<String>) -> Result<Value, Fault> {
        let mut f = vec![("id", Value::int(i128::from(id))), ("ttl", Value::int(i128::from(CLAIM_TTL)))];
        if let Some(k) = key {
            f.push(("source_key", Value::Str(k)));
        }
        if let Some(t) = opt(text) {
            f.push(("text", t));
        }
        self.post("/work/claim", session, f)
    }

    /// 파일 하나를 넣는다. 시작이면 일 번호를 돌려준다.
    fn apply(&self, l: &Letter, known: Option<i64>) -> Result<Option<i64>, Fault> {
        let h = hash(&l.key);
        let session = format!("inbox-{h}");
        match &l.kind {
            Kind::Start { id: Some(id), text, .. } => {
                self.claim(&session, *id, Some(format!("inbox:{h}")), text)?;
                Ok(Some(*id))
            }
            Kind::Start { title, repo, project, text, .. } => {
                let item = dict(vec![("title", opt(title).unwrap_or(Value::Null)), ("ref", Value::str(&l.key))]);
                let mut f = vec![("source_key", Value::Str(format!("inbox:{h}"))), ("items", Value::List(vec![item]))];
                for (k, v) in [("repo", repo), ("project", project), ("text", text)] {
                    if let Some(v) = opt(v) {
                        f.push((k, v));
                    }
                }
                let out = self.post("/work/add", &session, f)?;
                let id = match &out {
                    Value::Dict(d) => match d.get("items") {
                        Some(Value::List(items)) => match items.first() {
                            Some(Value::Dict(it)) => match it.get("id") {
                                Some(Value::Int(n)) => n.parse::<i64>().ok(),
                                _ => None,
                            },
                            _ => None,
                        },
                        _ => None,
                    },
                    _ => None,
                };
                let id = id.ok_or_else(|| Fault::Down("work/add 답에 일 번호가 없음".to_owned()))?;
                // 잡지 못해도(다른 봇이 잡음 등) 일은 만들어졌다. 글과 끝내기가 그때 다시 잡는다
                match self.claim(&session, id, None, &None) {
                    Ok(_) | Err(Fault::Reject(_)) => Ok(Some(id)),
                    Err(e) => Err(e),
                }
            }
            Kind::Post { n, text, pr } => {
                let id = known.expect("시작 뒤에만 부른다");
                self.hold(&session, id)?;
                let mut f = vec![
                    ("id", Value::int(i128::from(id))),
                    ("source_key", Value::Str(format!("inbox:{h}:{n}"))),
                    ("text", Value::str(text)),
                ];
                if let Some(pr) = opt(pr) {
                    f.push(("fields", dict(vec![("pr", pr)])));
                }
                self.post("/work/post", &session, f)?;
                Ok(None)
            }
            Kind::Done { n, evidence, text } => {
                let id = known.expect("시작 뒤에만 부른다");
                self.hold(&session, id)?;
                let mut f = vec![
                    ("id", Value::int(i128::from(id))),
                    ("source_key", Value::Str(format!("inbox:{h}:{n}"))),
                    ("evidence", Value::str(evidence)),
                ];
                if let Some(t) = opt(text) {
                    f.push(("text", t));
                }
                self.post("/work/done", &session, f)?;
                Ok(None)
            }
        }
    }

    /// 글 앞에 다시 잡아 72시간으로 늘린다. 못 잡으면(끝남, 막힘, 검토 대기 등) 그대로 보내고 API 가 정한다.
    fn hold(&self, session: &str, id: i64) -> Result<(), Fault> {
        match self.claim(session, id, None, &None) {
            Ok(_) | Err(Fault::Reject(_)) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// `받을 것` 의 파일 하나.
pub struct Found {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub age: Duration,
}

/// 숨은 파일(`.`)과 폴더는 건너뛴다. 이름 차례.
pub fn incoming(dir: &Path) -> Result<Vec<Found>, String> {
    let now = SystemTime::now();
    let mut out = Vec::new();
    for e in fs::read_dir(dir).map_err(|e| format!("{} 를 못 읽음 ({e})", dir.display()))? {
        let Ok(e) = e else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(meta) = e.metadata() else { continue };
        if name.starts_with('.') || !meta.is_file() {
            continue;
        }
        let age = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).unwrap_or_default();
        out.push(Found { name, path: e.path(), size: meta.len(), age });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// `to` 에 같은 이름이 있으면 `이름-2.확장자` 처럼 비는 이름으로.
fn move_into(from: &Path, to: &Path, name: &str) -> Result<PathBuf, String> {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    let mut target = to.join(name);
    let mut n = 2;
    while target.exists() {
        target = to.join(format!("{stem}-{n}{ext}"));
        n += 1;
    }
    fs::rename(from, &target).map_err(|e| format!("{name} 를 {} 로 못 옮김 ({e})", to.display()))?;
    Ok(target)
}

/// 한 차례의 결과. `lines` 는 로그 줄, `fails` 는 장애 기록에 남길 것.
#[derive(Default)]
pub struct Report {
    pub lines: Vec<String>,
    pub fails: Vec<String>,
}

/// 한 차례. `check` 면 API 를 부르지 않고 파일도 옮기지 않는다(무엇을 할지만 적는다).
pub fn round(conf: &Conf, check: bool) -> Report {
    let mut r = Report::default();
    if !conf.dir.is_dir() {
        r.fails.push(format!("우편함 폴더가 없음({}). 드라이브 앱이 꺼졌거나 경로가 바뀜", conf.dir.display()));
        return r;
    }
    if !check {
        for sub in [INCOMING, APPLIED, FAILED, READ] {
            if let Err(e) = fs::create_dir_all(conf.dir.join(sub)) {
                r.fails.push(format!("{sub} 폴더를 못 만듦 ({e})"));
                return r;
            }
        }
    }
    let mut state = match State::load(&conf.state_dir) {
        Ok(s) => s,
        Err(e) => {
            r.fails.push(e);
            return r;
        }
    };
    let inbox = conf.dir.join(INCOMING);
    let found = if inbox.is_dir() {
        match incoming(&inbox) {
            Ok(f) => f,
            Err(e) => {
                r.fails.push(e);
                return r;
            }
        }
    } else {
        Vec::new()
    };
    let refuse = |r: &mut Report, f: &Found, why: &str| {
        r.lines.push(format!("REJECT {} {why}", f.name));
        r.fails.push(format!("못 넣음 {} ({why})", f.name));
        if check {
            return;
        }
        let failed = conf.dir.join(FAILED);
        match move_into(&f.path, &failed, &f.name) {
            Ok(to) => {
                let note = to.with_file_name(format!("{}.까닭.txt", to.file_name().unwrap_or_default().to_string_lossy()));
                let _ = fs::write(note, format!("{why}\n"));
            }
            Err(e) => r.fails.push(e),
        }
    };
    let mut letters = Vec::new();
    for f in found {
        if f.size > MAX_BYTES {
            refuse(&mut r, &f, "64KB 넘음");
            continue;
        }
        match fs::read(&f.path) {
            // 드라이브 앱이 아직 내려받는 중일 수 있다. 다음 차례에 다시 읽는다(10분 넘으면 장애)
            Err(e) => r.lines.push(format!("WAIT {} 못 읽음 ({e})", f.name)),
            Ok(raw) => match parse(&raw) {
                Ok(l) => letters.push((f, l)),
                Err(why) => refuse(&mut r, &f, &why),
            },
        }
    }
    // 시작 먼저(파일 이름 차례), 그 뒤 열쇠·순번 차례
    letters.sort_by(|(fa, a), (fb, b)| (a.n() != 0, &a.key, a.n(), &fa.name).cmp(&(b.n() != 0, &b.key, b.n(), &fb.name)));
    let w = Writer { conf };
    for (f, l) in &letters {
        let h = hash(&l.key);
        let known = state.keys.get(&h).copied();
        let start = matches!(l.kind, Kind::Start { .. });
        if !start && known.is_none() {
            r.lines.push(format!("WAIT {} 시작 전", f.name));
            continue;
        }
        if check {
            r.lines.push(format!("CHECK {} {}", f.name, if start && known.is_some() { "이미 시작함" } else { "넣을 것" }));
            continue;
        }
        let done = if start && known.is_some() { Ok(known) } else { w.apply(l, known) };
        match done {
            Ok(id) => {
                if let (true, Some(id), None) = (start, id, known) {
                    state.keys.insert(h, id);
                    if let Err(e) = state.save() {
                        r.fails.push(e);
                        return r;
                    }
                }
                let id = id.or(known).map_or_else(String::new, |n| format!(" #{n}"));
                match move_into(&f.path, &conf.dir.join(APPLIED), &f.name) {
                    Ok(_) => r.lines.push(format!("IN {}{id}", f.name)),
                    Err(e) => r.fails.push(e),
                }
            }
            Err(Fault::Reject(why)) => refuse(&mut r, f, &why),
            Err(Fault::Token(why)) => {
                r.fails.push(format!("API 가 우편함 토큰을 받지 않음({why})"));
                return r;
            }
            Err(Fault::Down(why)) => {
                r.lines.push(format!("DOWN {why}"));
                break;
            }
        }
    }
    if !check {
        export(conf, &mut r);
    }
    if let Ok(left) = incoming(&inbox) {
        let old: Vec<&str> = left.iter().filter(|f| f.age > STALE).map(|f| f.name.as_str()).collect();
        if !old.is_empty() {
            r.fails.push(format!("안 가져간 파일 {}개(10분 넘음): {}", old.len(), old.join(", ")));
        }
    }
    r
}

/// 「읽을 것」 목록의 글. 저장소마다 묶고 줄은 `engram-cli work list` 와 같다. 첫 줄(쓴 때)은 견주기에서 뺀다.
pub fn render_list(v: &Value) -> Result<String, String> {
    let crash = |e: Stop| format!("{e:?}");
    let Value::Dict(d) = v else { return Err("목록 답이 객체가 아님".to_owned()) };
    let Some(Value::List(items)) = d.get("items") else { return Err("목록 답에 items 가 없음".to_owned()) };
    let mut out = vec![
        "같은 일이 이미 있으면 새로 만들지 말고 우편함 start 에 \"id\" 를 적어 이어받아요.".to_owned(),
        "저장소가 있는 열린 일만 있어요. 가린 일은 빠졌어요.".to_owned(),
    ];
    let mut repo = String::new();
    for it in items {
        let here = match it {
            Value::Dict(m) => match m.get("repo") {
                Some(Value::Str(s)) => s.clone(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        if here != repo || out.len() == 2 {
            out.push(String::new());
            out.push(format!("## {here}"));
            repo = here;
        }
        out.push(engram_cli::work::work_line(it).map_err(crash)?);
    }
    if items.is_empty() {
        out.push(String::new());
        out.push("열린 일 없음".to_owned());
    }
    if let Some(Value::Int(n)) = d.get("more")
        && n != "0"
    {
        out.push(format!("외 {n}개"));
    }
    Ok(out.join("\n") + "\n")
}

fn export(conf: &Conf, r: &mut Report) {
    let Some(token) = &conf.read_token else { return };
    let got = match call(conf, "GET", "/work?open=1", None, token) {
        Ok(v) => v,
        Err(Fault::Down(why)) => {
            r.lines.push(format!("DOWN 목록 {why}"));
            return;
        }
        Err(Fault::Token(why) | Fault::Reject(why)) => {
            r.fails.push(format!("읽을 것 목록을 못 읽음({why}). read_token_file 은 remote 토큰"));
            return;
        }
    };
    let body = match render_list(&got) {
        Ok(b) => b,
        Err(e) => {
            r.fails.push(e);
            return;
        }
    };
    let path = conf.dir.join(READ).join(LIST_FILE);
    let before = fs::read_to_string(&path).unwrap_or_default();
    if before.split_once('\n').map(|x| x.1) == Some(body.as_str()) {
        return;
    }
    let now = engram_base::date::now_kst();
    let head = format!("엔그램 작업판의 열린 일. 맥이 {} {} KST 에 씀\n", now.date, now.hm());
    match fs::write(&path, head + &body) {
        Ok(()) => r.lines.push(format!("EXPORT {LIST_FILE}")),
        Err(e) => r.fails.push(format!("{LIST_FILE} 를 못 씀 ({e})")),
    }
}

/// 맥의 드라이브 앱은 바깥에서 들어온 파일을 이름만 내려 두고(dataless) 내용은 읽을 때 받는다. launchd 가 띄운 프로세스는
/// 시스템 기본값(받지 않음)을 따라서 그런 파일을 읽으면 EDEADLK(os error 11)가 난다. 이 프로세스만 읽을 때 받게 바꾼다
/// (Apple TN3150, `getiopolicy_np(3)`). 맥이 아니면 할 일이 없다.
pub fn fetch_on_read() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use dataless::*;
        // SAFETY: 정수 셋을 받는 libSystem 함수다. 이 프로세스의 입출력 정책만 바꾼다.
        if unsafe { setiopolicy_np(MATERIALIZE, SCOPE_PROCESS, ON) } != 0 {
            return Err(format!("드라이브 파일을 읽을 때 받게 못 바꿈 ({})", std::io::Error::last_os_error()));
        }
    }
    Ok(())
}

/// `<sys/resource.h>` 의 값. libc 크레이트에는 없다.
#[cfg(target_os = "macos")]
mod dataless {
    pub const MATERIALIZE: libc::c_int = 3; // IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES
    pub const SCOPE_PROCESS: libc::c_int = 0; // IOPOL_SCOPE_PROCESS
    pub const ON: libc::c_int = 2; // IOPOL_MATERIALIZE_DATALESS_FILES_ON

    unsafe extern "C" {
        pub fn setiopolicy_np(iotype: libc::c_int, scope: libc::c_int, policy: libc::c_int) -> libc::c_int;
        #[cfg(test)]
        pub fn getiopolicy_np(iotype: libc::c_int, scope: libc::c_int) -> libc::c_int;
    }
}

/// 같은 때 둘이 돌지 않게 `state_dir/inbox.lock` 을 잡는다. 이미 잡혀 있으면 `None`.
pub fn lock(state_dir: &Path) -> Result<Option<fs::File>, String> {
    let path = state_dir.join("inbox.lock");
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| format!("{} 를 못 엶 ({e})", path.display()))?;
    // SAFETY: 열린 파일의 fd 에 대한 flock 이다. 파일이 살아 있는 동안만 쓴다.
    let got = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    Ok(got.then_some(f))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Letter, String> {
        parse(s.as_bytes())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn fetch_on_read_turns_policy_on() {
        use dataless::*;
        fetch_on_read().unwrap();
        // SAFETY: 정책을 읽기만 한다
        assert_eq!(unsafe { getiopolicy_np(MATERIALIZE, SCOPE_PROCESS) }, ON);
    }

    #[test]
    fn letters() {
        let start = p(r#"{"v":1,"kind":"start","key":"https://claude.ai/x","title":"표 만들기","repo":"o/r","text":" 시작 "}"#).unwrap();
        assert_eq!(
            start,
            Letter {
                key: "https://claude.ai/x".into(),
                kind: Kind::Start {
                    title: Some("표 만들기".into()),
                    repo: Some("o/r".into()),
                    project: None,
                    id: None,
                    text: Some("시작".into())
                }
            }
        );
        assert_eq!(start.n(), 0);
        let take = p(r#"{"v":1,"kind":"start","key":"k","id":12}"#).unwrap();
        assert!(matches!(take.kind, Kind::Start { id: Some(12), .. }));
        let post = p(r#"{"v":1,"kind":"post","key":"k","n":2,"text":"중간","pr":"https://github.com/o/r/pull/1"}"#).unwrap();
        assert_eq!(post.n(), 2);
        let done = p(r#"{"v":1,"kind":"done","key":"k","n":3,"evidence":"PR 주소"}"#).unwrap();
        assert!(matches!(done.kind, Kind::Done { n: 3, text: None, .. }));
        for (raw, why) in [
            ("[]", "JSON 객체가 아님"),
            ("{", "JSON 객체가 아님"),
            (r#"{"v":1,"kind":"edit","key":"k"}"#, "kind 는"),
            (r#"{"v":2,"kind":"post","key":"k","n":1,"text":"x"}"#, "v 는 1"),
            (r#"{"v":1,"kind":"post","key":"k","n":1,"text":"x","actor":"user"}"#, "모르는 칸: actor"),
            (r#"{"v":1,"kind":"post","key":"k","n":0,"text":"x"}"#, "n 는 1~"),
            (r#"{"v":1,"kind":"post","key":"k","n":"2","text":"x"}"#, "n 는 정수"),
            (r#"{"v":1,"kind":"post","key":"k","n":2}"#, "text 가 없음"),
            (r#"{"v":1,"kind":"post","key":"k","n":2,"text":"x","pr":"http://a"}"#, "pr 은 https://"),
            (r#"{"v":1,"kind":"post","key":" ","n":2,"text":"x"}"#, "key 는"),
            (r#"{"v":1,"kind":"post","n":2,"text":"x"}"#, "key 가 없음"),
            (r#"{"v":1,"kind":"start","key":"k","title":"두\n줄","repo":"o/r"}"#, "title 는"),
            (r#"{"v":1,"kind":"start","key":"k","title":"x"}"#, "repo 나 project"),
            (r#"{"v":1,"kind":"start","key":"k","repo":"o/r"}"#, "title 이 없음"),
            (r#"{"v":1,"kind":"start","key":"k","id":3,"title":"x"}"#, "id 와 title"),
            (r#"{"v":1,"kind":"done","key":"k","n":3}"#, "evidence 가 없음"),
        ] {
            let got = p(raw).unwrap_err();
            assert!(got.starts_with(why), "{raw}: {got}");
        }
    }

    #[test]
    fn hash_is_short_and_stable() {
        assert_eq!(hash("k"), hash("k"));
        assert_eq!(hash("k").len(), 16);
        assert_ne!(hash("k"), hash("k2"));
        assert!(engram_core::session_ok(&format!("inbox-{}", hash("k"))));
    }

    #[test]
    fn list_groups_by_repo() {
        let row = |id: i64, repo: &str| {
            engram_core::json::loads(&format!(
                r#"{{"id":{id},"title":"일 {id}","status":"todo","stage":"ready","assignee":null,"until":null,"live":false,"props":{{}},"repo":"{repo}"}}"#
            ))
            .unwrap()
        };
        let v = Value::dict([
            ("items", Value::List(vec![row(1, "a/b"), row(2, "a/b"), row(3, "o/r")])),
            ("outside", Value::List(vec![])),
            ("more", Value::int(4)),
        ]);
        let text = render_list(&v).unwrap();
        assert!(
            text.ends_with("\n## a/b\n- #1 일 1 | 할 수 있음\n- #2 일 2 | 할 수 있음\n\n## o/r\n- #3 일 3 | 할 수 있음\n외 4개\n"),
            "{text}"
        );
        let empty = Value::dict([("items", Value::List(vec![])), ("outside", Value::List(vec![])), ("more", Value::int(0))]);
        assert!(render_list(&empty).unwrap().ends_with("\n\n열린 일 없음\n"));
    }
}
