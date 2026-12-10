//! 봇 행위자와 장부. 봇은 실제 통로(HTTP, engram-cli, engram-mcp)로만 움직이고 모든 호출을 장부에 적는다.

use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use engram_testkit::proc::assert_not_live;
use engram_testkit::{Value, http, json};

use crate::world::{World, lock};

pub const TIMEOUT: Duration = Duration::from_secs(30); // engram-cli 와 같은 기다림

/// 호출의 결과. 장부의 `status`(정수, "timeout", "down", "cut").
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum St {
    Code(u16),
    Timeout,
    Down,
    /// 보내자마자 끊어 답을 받지 않았다.
    Cut,
}

impl fmt::Display for St {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            St::Code(c) => write!(f, "{c}"),
            St::Timeout => f.write_str("timeout"),
            St::Down => f.write_str("down"),
            St::Cut => f.write_str("cut"),
        }
    }
}

impl St {
    pub fn ok(&self) -> bool {
        matches!(self, St::Code(c) if (200..300).contains(c))
    }

    pub fn refused(&self) -> bool {
        matches!(self, St::Code(c) if (400..500).contains(c))
    }

    /// 5xx 거나 답을 못 받았다.
    pub fn unanswered(&self) -> bool {
        !matches!(self, St::Code(c) if *c < 500)
    }

    pub fn json(&self) -> Value {
        match self {
            St::Code(c) => json!(c),
            other => json!(other.to_string()),
        }
    }
}

/// 장부 한 줄. `result` 는 n(보낸 항목 수), ids(답한 항목), version(고친 뒤 판), link(연결 id) 따위다.
#[derive(Clone, Debug)]
pub struct Act {
    pub actor: String,
    pub route: String,
    pub op: String,
    pub target: Option<i64>,
    pub key: Option<String>,
    pub ms: f64,
    pub status: St,
    pub error: Option<String>,
    pub retried: bool,
    pub result: Value,
}

impl Act {
    pub fn new(actor: &str, route: &str, op: &str, target: Option<i64>, key: Option<String>, ms: f64, status: St) -> Act {
        Act {
            actor: actor.into(),
            route: route.into(),
            op: op.into(),
            target,
            key,
            ms,
            status,
            error: None,
            retried: false,
            result: json!({}),
        }
    }

    /// `dataclasses.asdict(a)`.
    pub fn json(&self) -> Value {
        json!({"actor": self.actor, "route": self.route, "op": self.op, "target": self.target, "key": self.key, "ms": self.ms,
               "status": self.status.json(), "error": self.error, "retried": self.retried, "result": self.result})
    }
}

#[derive(Default)]
pub struct Ledger {
    acts: Mutex<Vec<Act>>,
}

impl Ledger {
    pub fn add(&self, a: Act) {
        lock(&self.acts).push(a);
    }

    pub fn acts(&self) -> Vec<Act> {
        lock(&self.acts).clone()
    }

    pub fn len(&self) -> usize {
        lock(&self.acts).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `acts[n:]`.
    pub fn since(&self, n: usize) -> Vec<Act> {
        lock(&self.acts)[n..].to_vec()
    }

    pub fn last(&self) -> Act {
        lock(&self.acts).last().cloned().expect("장부가 비었다")
    }
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// 본문 JSON. 비었으면 `{}`, JSON 이 아니면 `{"error": 앞 200자}`.
fn body_of(raw: &[u8]) -> Value {
    if raw.is_empty() {
        return json!({});
    }
    serde_json::from_slice(raw).unwrap_or_else(|_| json!({"error": cut(&String::from_utf8_lossy(raw), 200)}))
}

/// 요청 하나를 보낸다. 닿지 않으면 "down", 늦으면 "timeout" 이다.
pub fn request(port: u16, method: &str, path: &str, body: Option<&Value>, timeout: Duration) -> (St, Value) {
    let raw = body.map(|b| b.to_string().into_bytes());
    match http::try_request(port, method, path, raw.as_deref(), &[], timeout) {
        Ok(r) => (St::Code(r.status), body_of(&r.body)),
        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => (St::Timeout, json!({})),
        Err(e) => (St::Down, json!({"error": cut(&e.to_string(), 160)})),
    }
}

/// `urllib.parse.urlencode`.
pub fn query(pairs: &[(&str, &str)]) -> String {
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b' ' => "+".to_owned(),
                b if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) => (b as char).to_string(),
                b => format!("%{b:02X}"),
            })
            .collect()
    };
    pairs.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

/// `urllib.parse.quote`. 영숫자와 `_.-~/` 밖은 `%XX`.
pub fn quote(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"_.-~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// 실행 파일의 종료 코드를 HTTP 결과로. engram-cli 의 계약이다.
fn exit_status(code: Option<i32>) -> St {
    match code {
        Some(0) => St::Code(200),
        Some(2) => St::Code(400),
        Some(3) => St::Code(409),
        Some(4) => St::Code(422),
        Some(5) => St::Down,
        Some(6) => St::Timeout,
        _ => St::Code(500),
    }
}

/// 봇의 호출 하나. `argv` 가 있고 CLI 통로면 engram-cli 로, 아니면 HTTP 로 부른다.
pub struct Call {
    pub op: String,
    pub method: &'static str,
    pub path: String,
    pub body: Option<Value>,
    pub argv: Option<Vec<String>>,
    pub stdin: Option<Vec<u8>>,
    pub target: Option<i64>,
    pub key: Option<String>,
    pub note: Value,
    pub retried: bool,
}

impl Call {
    pub fn new(op: &str, method: &'static str, path: &str, body: Option<Value>) -> Call {
        Call {
            op: op.into(),
            method,
            path: path.into(),
            body,
            argv: None,
            stdin: None,
            target: None,
            key: None,
            note: json!({}),
            retried: false,
        }
    }
}

/// 글 목록. `argv(["set", "1"])`.
pub fn argv<S: ToString>(xs: &[S]) -> Vec<String> {
    xs.iter().map(ToString::to_string).collect()
}

/// MCP 자식 하나. 한 줄 보내고 한 줄 받는다.
pub struct Mcp {
    pub child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

pub struct Bot<'a> {
    pub name: String,
    pub route: String,
    w: &'a World,
    ledger: &'a Ledger,
    tag: String,
    seq: AtomicU64,
    rpc: AtomicU64,
    last: Mutex<Option<Act>>,
    mcp: Mutex<Option<Mcp>>,
    path: Mutex<Option<String>>,
}

const SET_FLAGS: [&str; 7] = ["title", "status", "day", "project", "tags", "assignee", "body"];

impl<'a> Bot<'a> {
    pub fn new(name: &str, route: &str, w: &'a World, ledger: &'a Ledger, tag: &str) -> Bot<'a> {
        Bot {
            name: name.into(),
            route: route.into(),
            w,
            ledger,
            tag: tag.into(),
            seq: AtomicU64::new(1),
            rpc: AtomicU64::new(1),
            last: Mutex::new(None),
            mcp: Mutex::new(None),
            path: Mutex::new(None),
        }
    }

    pub fn key(&self) -> String {
        format!("{}:{}:{}:{}", self.tag, self.name, self.route, self.seq.fetch_add(1, Ordering::SeqCst))
    }

    /// 이 봇이 마지막으로 적은 줄.
    pub fn last(&self) -> Act {
        lock(&self.last).clone().expect("아직 부른 것이 없다")
    }

    /// 이 봇이 띄우는 CLI 의 `PATH` 앞에 폴더를 둔다(가짜 gh).
    pub fn prepend_path(&self, dir: &Path) {
        let now = lock(&self.path).clone().unwrap_or_else(|| std::env::var("PATH").unwrap_or_default());
        *lock(&self.path) = Some(format!("{}:{now}", dir.display()));
    }

    /// `engram-cli <argv> --json`. 종료 코드를 HTTP 결과로 바꾼다.
    pub fn cli(&self, args: &[String], stdin: &[u8]) -> (St, Value) {
        let input = self.w.work().join(format!("stdin-{}", engram_testkit::unique()));
        std::fs::write(&input, stdin).unwrap();
        let mut cmd = Command::new(&self.w.bins.cli);
        // 바깥 봇 토큰이 시험 API 에 가면 bad_token 이다(Proc::spawn 과 같다)
        cmd.args(args)
            .arg("--json")
            .env("ENGRAM_CONFIG", &self.w.conf)
            .env_remove("ENGRAM_TOKEN")
            .env_remove("ENGRAM_TOKEN_FILE")
            .stdin(std::fs::File::open(&input).unwrap());
        if let Some(p) = lock(&self.path).as_ref() {
            cmd.env("PATH", p);
        }
        let got = engram_core::proc::run(&mut cmd, TIMEOUT + Duration::from_secs(5));
        let _ = std::fs::remove_file(&input);
        let Ok(p) = got else { return (St::Timeout, json!({})) };
        let text = String::from_utf8_lossy(&p.stdout);
        let out = if text.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&text).unwrap_or_else(|_| json!({"error": cut(&text, 200)}))
        };
        (exit_status(p.status.code()), if out.is_object() || out.is_array() { out } else { json!({}) })
    }

    /// 장부에 한 줄을 남기고 몸통을 돌려준다.
    pub fn send(&self, c: Call) -> Value {
        let t0 = Instant::now();
        let (status, out) = match (&c.argv, self.route.as_str()) {
            (Some(args), "cli") => self.cli(args, c.stdin.as_deref().unwrap_or_default()),
            _ => request(self.w.api, c.method, &c.path, c.body.as_ref(), TIMEOUT),
        };
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let error = match out.get("error") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(e) => Some(e.to_string()),
        };
        let mut result = c.note.clone();
        result.as_object_mut().unwrap().extend(answer(&c.op, &out));
        let a = Act {
            actor: self.name.clone(),
            route: self.route.clone(),
            op: c.op,
            target: c.target,
            key: c.key,
            ms,
            status,
            error,
            retried: c.retried,
            result,
        };
        *lock(&self.last) = Some(a.clone());
        self.ledger.add(a);
        out
    }

    pub fn call(&self, op: &str, method: &'static str, path: &str, body: Value) -> Value {
        self.send(Call::new(op, method, path, Some(body)))
    }

    fn capture_call(&self, items: &Value, key: &str, text: Option<&str>, retried: bool) -> Value {
        let text = text.map_or_else(|| items[0]["title"].as_str().unwrap_or("").to_owned(), str::to_owned);
        let body = json!({"actor": self.name, "source_key": key, "said_by": "user", "text": text, "items": items});
        let n = items.as_array().map_or(0, Vec::len);
        self.send(Call {
            argv: Some(argv(&["capture"])),
            stdin: Some(body.to_string().into_bytes()),
            key: Some(key.into()),
            note: json!({"n": n}),
            retried,
            ..Call::new("capture", "POST", "/capture", Some(body))
        })
    }

    pub fn capture(&self, items: &Value, key: Option<&str>, text: Option<&str>) -> Value {
        let key = key.map_or_else(|| self.key(), str::to_owned);
        self.capture_call(items, &key, text, false)
    }

    /// 보내자마자 끊는다. 저장은 됐는데 봇은 답을 못 받는 경우다.
    pub fn capture_cut(&self, items: &Value, key: &str) {
        let body = json!({"actor": self.name, "source_key": key, "said_by": "user", "text": items[0]["title"], "items": items}).to_string();
        assert_not_live(self.w.api);
        let mut s = TcpStream::connect(("127.0.0.1", self.w.api)).unwrap();
        s.write_all(&http::encode(self.w.api, "POST", "/capture", Some(body.as_bytes()), &[])).unwrap();
        drop(s);
        let mut a = Act::new(&self.name, &self.route, "capture", None, Some(key.into()), 0.0, St::Cut);
        a.result = json!({"n": items.as_array().map_or(0, Vec::len)});
        self.ledger.add(a);
    }

    /// 답을 못 받거나 서버가 쓰지 못하면 같은 출처키로 다시 보낸다. 스킬이 봇에게 시키는 대로다.
    pub fn capture_until(&self, items: &Value, key: Option<&str>) -> Value {
        let key = key.map_or_else(|| self.key(), str::to_owned);
        for i in 0..60 {
            let out = self.capture_call(items, &key, None, i > 0);
            if matches!(self.last().status, St::Code(c) if c < 500 && c != 423) {
                return out;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        panic!("60번 보내도 답이 없다: {key}");
    }

    pub fn set(&self, id: i64, version: i64, changes: &Value) -> Value {
        let ch = changes.as_object().unwrap();
        let mut args = argv(&["set", &id.to_string(), "--version", &version.to_string(), "--actor", &self.name]);
        for (k, v) in ch {
            args.push(format!("--{}", k.replace('_', "-")));
            args.push(match v {
                Value::Array(xs) => {
                    xs.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_owned)).collect::<Vec<_>>().join(",")
                }
                Value::Null => String::new(),
                Value::String(s) => s.clone(),
                other => other.to_string(),
            });
        }
        let cli = ch.keys().all(|k| SET_FLAGS.contains(&k.as_str()));
        let body = json!({"actor": self.name, "id": id, "expected_version": version, "changes": changes});
        self.send(Call { argv: cli.then_some(args), target: Some(id), ..Call::new("set", "PUT", "/item", Some(body)) })
    }

    /// 작업 명령 하나. CLI 통로면 `engram-cli work` 로 부른다. `args` 가 없으면 HTTP 다.
    pub fn work(&self, op: &str, session: &str, args: Option<Vec<String>>, target: Option<i64>, body: Value) -> Value {
        let cli = args.map(|a| {
            let mut v = argv(&["work", op]);
            v.extend(a);
            v.extend(argv(&["--actor", &self.name, "--session", session]));
            v
        });
        let mut b = json!({"actor": self.name, "session": session, "source_key": self.key()});
        b.as_object_mut().unwrap().extend(body.as_object().cloned().unwrap_or_default());
        self.send(Call { argv: cli, target, ..Call::new(&format!("work-{op}"), "POST", &format!("/work/{op}"), Some(b)) })
    }

    pub fn version(&self, id: i64) -> i64 {
        let v = self.read("item", &json!({"id": id}));
        v["version"].as_i64().unwrap_or_else(|| panic!("판을 못 읽었다 {id}: {}", cut(&v.to_string(), 200)))
    }

    pub fn link(&self, a: i64, b: i64, kind: &str) -> Value {
        let body = json!({"actor": self.name, "from": a, "to": b, "kind": kind});
        let args = argv(&["link", "add", &a.to_string(), &b.to_string(), "--kind", kind, "--actor", &self.name]);
        self.send(Call { argv: Some(args), target: Some(a), ..Call::new("link", "POST", "/link", Some(body)) })
    }

    pub fn unlink(&self, link: i64) -> Value {
        let body = json!({"actor": self.name, "id": link});
        let args = argv(&["link", "rm", &link.to_string(), "--actor", &self.name]);
        self.send(Call {
            argv: Some(args),
            target: Some(link),
            note: json!({"gone": link}),
            ..Call::new("unlink", "POST", "/link/remove", Some(body))
        })
    }

    pub fn project(&self, name: &str, subkind: &str, status: Option<&str>, key: Option<&str>) -> Value {
        let key = key.map_or_else(|| self.key(), str::to_owned);
        let mut body = json!({"actor": self.name, "name": name, "subkind": subkind, "source_key": key});
        if let Some(s) = status {
            body["status"] = json!(s);
        }
        self.send(Call { key: Some(key), ..Call::new("project", "POST", "/project", Some(body)) })
    }

    pub fn alias(&self, id: i64, alias: &str) -> Value {
        let body = json!({"actor": self.name, "id": id, "alias": alias});
        let args = argv(&["alias", "add", &id.to_string(), alias, "--actor", &self.name]);
        self.send(Call { argv: Some(args), target: Some(id), ..Call::new("alias", "POST", "/alias", Some(body)) })
    }

    pub fn adopt(&self, child: i64, parent: i64) -> Value {
        let body = json!({"actor": self.name, "id": child, "parent": parent});
        self.send(Call { target: Some(child), note: json!({"parent": parent}), ..Call::new("adopt", "POST", "/parent", Some(body)) })
    }

    pub fn daily(&self, kind: &str, day: &str, cells: &Value, key: Option<&str>) -> Value {
        let key = key.map_or_else(|| self.key(), str::to_owned);
        self.call(
            "daily",
            "POST",
            "/daily",
            json!({"actor": self.name, "type": kind, "day": day, "set": cells, "source_key": key, "text": kind}),
        )
    }

    /// `routine(op, version, **kw)`. 판이 없으면 `expected_version` 을 넣지 않는다.
    pub fn routine(&self, op: &str, version: Option<i64>, kw: Value) -> Value {
        let mut body = json!({"actor": self.name, "op": op});
        if let Some(v) = version.filter(|v| *v != 0) {
            body["expected_version"] = json!(v);
        }
        body.as_object_mut().unwrap().extend(kw.as_object().cloned().unwrap_or_default());
        self.call("routine", "POST", "/routine", body)
    }

    pub fn put_type(&self, spec: &Value) -> Value {
        let mut body = json!({"actor": self.name});
        body.as_object_mut().unwrap().extend(spec.as_object().cloned().unwrap_or_default());
        self.call("type", "PUT", "/type", body)
    }

    pub fn purge(&self, document_id: i64, apply: bool, key: Option<&str>) -> Value {
        let body = json!({"actor": self.name, "document_id": document_id, "reason": "시뮬레이션", "apply": apply});
        let note = key.map_or_else(|| json!({}), |k| json!({"key": k}));
        self.send(Call { target: Some(document_id), note, ..Call::new("purge", "POST", "/purge", Some(body)) })
    }

    /// 읽기 하나. MCP 통로는 찾기와 항목만 MCP 로 읽는다.
    pub fn read(&self, what: &str, a: &Value) -> Value {
        if self.route == "mcp" && (what == "search" || what == "item") {
            return self.ask_mcp(what, a);
        }
        let s = |k: &str| a[k].as_str().map_or_else(|| a[k].to_string(), str::to_owned);
        let sub = a["subkind"].as_str().unwrap_or("project").to_owned();
        let (path, cli): (String, Option<Vec<String>>) = match what {
            "today" => ("/today".into(), Some(argv(&["today"]))),
            "day" => (format!("/day?{}", query(&[("date", &s("date"))])), Some(argv(&["day", &s("date")]))),
            "period" => (format!("/period?{}", query(&[("from", &s("lo")), ("to", &s("hi"))])), None),
            "search" => (format!("/find?{}", query(&[("q", &s("q"))])), Some(argv(&["search", &s("q")]))),
            "project" => (format!("/project?id={}", s("id")), Some(argv(&["project", "show", &s("id")]))),
            "projects" => (format!("/projects?{}", query(&[("subkind", &sub)])), Some(argv(&["projects", "--kind", &sub]))),
            "item" => (format!("/item?id={}", s("id")), Some(argv(&["get", &s("id")]))),
            "resolve" => (format!("/resolve?{}", query(&[("name", &s("name"))])), Some(argv(&["resolve", &s("name")]))),
            "triage" => ("/triage?limit=5".into(), Some(argv(&["triage"]))),
            "changes" => (format!("/changes?id={}&limit=20", s("id")), None),
            "activity" => ("/activity?days=7&per_actor=30".into(), None),
            "board" => (format!("/board?id={}", s("id")), None),
            "work" => (format!("/work?id={}", s("id")), Some(argv(&["work", "list", "--project", &s("id")]))),
            other => panic!("모르는 읽기 {other}"),
        };
        self.send(Call { argv: cli, ..Call::new(what, "GET", &path, None) })
    }

    fn ask_mcp(&self, name: &str, a: &Value) -> Value {
        let mut mcp = lock(&self.mcp);
        if mcp.is_none() {
            let mut child = Command::new(&self.w.bins.mcp)
                .env("ENGRAM_CONFIG", &self.w.conf)
                .env_remove("ENGRAM_TOKEN")
                .env_remove("ENGRAM_TOKEN_FILE")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let (stdin, stdout) = (child.stdin.take(), BufReader::new(child.stdout.take().unwrap()));
            *mcp = Some(Mcp { child, stdin, stdout });
            let init = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "sim", "version": "0"}});
            self.rpc_call(mcp.as_mut().unwrap(), "initialize", init);
        }
        let t0 = Instant::now();
        let (tool, argument) = if name == "search" { ("search", json!({"q": a["q"]})) } else { ("get", json!({"id": a["id"]})) };
        let out = self.rpc_call(mcp.as_mut().unwrap(), "tools/call", json!({"name": tool, "arguments": argument}));
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let bad = out.as_ref().is_some_and(|o| o.get("error").is_some() || o["result"]["isError"] == true);
        let status = match (&out, bad) {
            (None, _) => St::Down,
            (_, true) => St::Code(500),
            _ => St::Code(200),
        };
        let mut act = Act::new(&self.name, "mcp", name, a["id"].as_i64(), None, ms, status.clone());
        if status != St::Code(200) {
            act.error = Some(cut(&out.as_ref().map_or_else(|| "None".to_owned(), Value::to_string), 200));
        }
        *lock(&self.last) = Some(act.clone());
        self.ledger.add(act);
        out.unwrap_or_else(|| json!({}))
    }

    /// 답이 없으면 None, 다른 요청의 답이면 오류로 돌려준다.
    fn rpc_call(&self, m: &mut Mcp, method: &str, params: Value) -> Option<Value> {
        let rid = self.rpc.fetch_add(1, Ordering::SeqCst);
        let line = json!({"jsonrpc": "2.0", "id": rid, "method": method, "params": params}).to_string() + "\n";
        let stdin = m.stdin.as_mut()?;
        stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush()).ok()?;
        let mut got = String::new();
        if m.stdout.read_line(&mut got).ok()? == 0 {
            return None;
        }
        let out: Value = serde_json::from_str(&got).ok()?;
        Some(if out["id"] == rid { out } else { json!({"error": format!("다른 요청의 답이다 {} != {rid}", out["id"])}) })
    }

    /// MCP 자식을 죽인다(시험용). 다음 읽기는 "down" 이다.
    pub fn kill_mcp(&self) {
        if let Some(m) = lock(&self.mcp).as_mut() {
            let _ = m.child.kill();
            let _ = m.child.wait();
        }
    }

    /// `bot.mcp = None`.
    pub fn forget_mcp(&self) {
        lock(&self.mcp).take();
    }

    pub fn close(&self) {
        if let Some(mut m) = lock(&self.mcp).take() {
            drop(m.stdin.take());
            let end = Instant::now() + Duration::from_secs(5);
            while Instant::now() < end && matches!(m.child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = m.child.kill();
            let _ = m.child.wait();
        }
    }
}

/// 답에서 장부에 남길 것.
fn answer(op: &str, out: &Value) -> serde_json::Map<String, Value> {
    let mut r = serde_json::Map::new();
    let Some(o) = out.as_object() else { return r };
    let ids = |items: &Value| json!(items.as_array().map_or_else(Vec::new, |a| a.iter().map(|it| it["id"].clone()).collect()));
    match op {
        "capture" if o.contains_key("items") => {
            r.insert("ids".into(), ids(&o["items"]));
        }
        "set" if o.contains_key("item") && !py_true(o.get("noop")) && !py_true(o.get("replayed")) => {
            r.insert("version".into(), o["item"]["version"].clone());
        }
        "link" if o.contains_key("id") => {
            r.insert("link".into(), o["id"].clone());
        }
        "adopt" if o.contains_key("link") => {
            r.insert("link".into(), o["link"].clone());
        }
        "project" if o.contains_key("project") => {
            r.insert("made".into(), o["project"]["id"].clone());
        }
        "daily" if o.contains_key("item") => {
            r.insert("made".into(), o["item"]["id"].clone());
        }
        _ if op.starts_with("work-") && o.contains_key("item") => {
            r.insert("version".into(), o["item"]["version"].clone());
        }
        "work-add" if o.contains_key("items") => {
            r.insert("ids".into(), ids(&o["items"]));
        }
        _ => {}
    }
    r
}

fn py_true(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

/// 실제 브라우저로 화면을 쓰는 사람. 지금 실행 파일을 사람 모드로 다시 띄운다
/// (`people::serve_if_asked`). 한 줄 보내면 동작 하나이고 장부에는 screen 통로로 적는다.
pub struct Person<'a> {
    name: String,
    ledger: &'a Ledger,
    io: Mutex<Option<(Child, ChildStdin, BufReader<ChildStdout>)>>,
}

impl<'a> Person<'a> {
    pub fn new(w: &World, ledger: &'a Ledger, device: &str) -> Person<'a> {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .env(crate::people::DEVICE, device)
            .env(crate::people::PORT, w.local.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (stdin, stdout) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Person { name: w.owner.into(), ledger, io: Mutex::new(Some((child, stdin, stdout))) }
    }

    fn act(&self, action: &str, quiet: bool, args: Value) -> Value {
        let t0 = Instant::now();
        let mut line = args.clone();
        line["action"] = json!(action);
        let mut got = String::new();
        if let Some((_, stdin, stdout)) = lock(&self.io).as_mut()
            && stdin.write_all(format!("{line}\n").as_bytes()).and_then(|_| stdin.flush()).is_ok()
        {
            let _ = stdout.read_line(&mut got);
        }
        let out: Value = serde_json::from_str(&got).unwrap_or_else(|_| json!({"ok": false, "note": "브라우저가 멈췄다"}));
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let mut result = json!({});
        if !quiet {
            result["console"] = if out["console"].is_array() { out["console"].clone() } else { json!([]) };
            if out["ok"] != true {
                result["failed"] = out["note"].clone();
            }
        }
        let mut a = Act::new(&self.name, "screen", action, args["id"].as_i64(), None, ms, St::Code(200));
        a.result = result;
        self.ledger.add(a);
        out
    }

    /// 동작 하나. 실패와 화면 오류는 R11 이 잡는다.
    pub fn run(&self, action: &str, args: Value) -> Value {
        self.act(action, false, args)
    }

    /// 실패해도 어긴 것으로 치지 않는다. 일이 사라졌는지 알아보는 동작에 쓴다.
    pub fn peek(&self, action: &str, args: Value) -> Value {
        self.act(action, true, args)
    }

    pub fn lost_text(&self, what: &str) {
        let mut a = Act::new(&self.name, "screen", "lost_text", None, None, 0.0, St::Code(200));
        a.result = json!({"lost_text": what});
        self.ledger.add(a);
    }

    pub fn close(&self) {
        if let Some((mut child, stdin, _)) = lock(&self.io).take() {
            drop(stdin);
            let end = Instant::now() + Duration::from_secs(10);
            while Instant::now() < end && matches!(child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub type Job<'a, T> = Box<dyn FnOnce() -> T + Send + 'a>;

/// 상자에 담은 일 하나.
pub fn job<'a, T>(f: impl FnOnce() -> T + Send + 'a) -> Job<'a, T> {
    Box::new(f)
}

/// 모두 같은 순간에 출발시킨다. 답은 차례대로 모은다. 한 일이 패닉하면 모두 끝난 뒤 그 패닉을 다시 낸다.
pub fn together<'a, T: Send>(jobs: Vec<Job<'a, T>>) -> Vec<T> {
    let gate = std::sync::Barrier::new(jobs.len());
    std::thread::scope(|s| {
        let gate = &gate;
        let hs: Vec<_> = jobs
            .into_iter()
            .map(|j| {
                s.spawn(move || {
                    gate.wait();
                    j()
                })
            })
            .collect();
        let got: Vec<_> = hs.into_iter().map(|h| h.join()).collect();
        got.into_iter().map(|r| r.unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}
