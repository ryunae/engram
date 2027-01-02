//! 시험 DB 위에 API 와 화면(실행 파일)을 띄워 `/edit` 를 끝까지 지난다.
//!
//! 빈 포트와 `rt_screen_edit_<pid>_<n>` DB 를 쓴다.
//! 화면은 설정을 시작할 때 읽으니 설정을 바꾸면 같은 포트에 다시 띄운다.
//! 가짜 tailscale 은 셸 스크립트, 시험 tailnet 쪽은 `ENGRAM_TEST_TAILNET_PORT` 다.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::fmt::Debug;
use std::fs::File;
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{Calls, answer_of, connect, fake_tailscale, own_address, read_all};
use engram_testkit::db::{TestDb, base};
use engram_testkit::proc::{Proc, cargo_bin, free_port, wait_port};
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, Value, http, json};
use sha2::{Digest, Sha256};

const OTHER_SITE: &str = "http://127.0.0.1:18820";
const FAR_DAY: &str = "2030-01-02";
const EDIT: [(&str, Option<&str>); 2] = [("X-Engram-Edit", Some("1")), ("Content-Type", Some("application/json"))];

/// 요청을 보낸다. 머리는 준 것만 보낸다. `Host` 가 머리에 있으면 그 값을,
/// `None` 이면 아예 보내지 않는다. 본문은 `json.dumps(ensure_ascii=False)` 이거나 바이트다.
fn send(
    port: u16,
    method: &str,
    path: &str,
    body: Option<Vec<u8>>,
    headers: &[(&str, Option<&str>)],
    source: Option<Ipv4Addr>,
) -> (u16, Value) {
    let mut req = format!("{method} {path} HTTP/1.1\r\n");
    if !headers.iter().any(|h| h.0 == "Host") {
        req.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    for (k, v) in headers {
        if let Some(v) = v {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
    }
    if let Some(b) = &body {
        req.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");
    let mut bytes = req.into_bytes();
    bytes.extend(body.unwrap_or_default());
    let mut s = connect(port, source);
    s.set_read_timeout(Some(Duration::from_secs(40))).unwrap();
    s.write_all(&bytes).unwrap();
    answer_of(&read_all(&mut s))
}

fn edit_h(port: u16, body: &Value, headers: &[(&str, Option<&str>)]) -> (u16, Value) {
    send(port, "POST", "/edit", Some(body.to_string().into_bytes()), headers, None)
}

fn edit(port: u16, body: Value) -> (u16, Value) {
    edit_h(port, &body, &EDIT)
}

fn form(port: u16, id: impl std::fmt::Display, headers: &[(&str, Option<&str>)]) -> (u16, Value) {
    send(port, "GET", &format!("/edit?id={id}"), None, headers, None)
}

fn form1(port: u16, id: impl std::fmt::Display) -> (u16, Value) {
    form(port, id, &[("X-Engram-Edit", Some("1"))])
}

/// 사전 확인 OPTIONS. `(상태, access-control 로 시작하는 머리 이름들)`.
fn preflight(port: u16) -> (u16, Vec<String>) {
    let req = format!(
        "OPTIONS /edit HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept-Encoding: identity\r\nOrigin: {OTHER_SITE}\r\n\
         Access-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: content-type,x-engram-edit\r\n\r\n"
    );
    let r = http::raw(port, req.as_bytes());
    (r.status, r.headers.iter().filter(|h| h.0.to_lowercase().starts_with("access-control")).map(|h| h.0.clone()).collect())
}

fn view_only() -> (u16, Value) {
    (403, json!({"error": "view_only"}))
}

fn err(code: u16, e: &str) -> (u16, Value) {
    (code, json!({"error": e}))
}

/// `urlencode` 의 값 하나. 영숫자와 `_.-~` 밖은 `%XX`.
fn q(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn rid(n: u32) -> String {
    format!("{n:032x}")
}

fn s(v: &str) -> toml::Value {
    toml::Value::String(v.to_owned())
}

/// 시험 세계: 시험 DB, API, 화면, 가짜 tailscale.
struct World {
    db: TestDb,
    work: Tmp,
    conf: PathBuf,
    raw: toml::Table,
    api: u16,
    local: u16,
    tailnet: u16,
    hlog: PathBuf,
    alog: PathBuf,
    whois_as: PathBuf,
    screen: Option<Proc>,
    _api: Proc,
}

impl World {
    fn new() -> World {
        let db = TestDb::migrated("screen_edit");
        let work = Tmp::new("statuspage-edit");
        let (api, local, tailnet) = (free_port(), free_port(), free_port());
        let (hlog, alog, whois_as) = (work.join("statuspage.log"), work.join("api.log"), work.join("whois-as"));
        std::fs::write(&whois_as, "phone").unwrap();
        let tailscale = fake_tailscale(work.path());
        let mut raw = base().raw.clone();
        raw.remove("mirror");
        let w = |p: &Path| s(&p.to_string_lossy());
        let actors = toml::Value::Array(["mybot", "user", "other"].map(s).to_vec());
        for (k, v) in [
            ("engram_url", s(&format!("http://127.0.0.1:{api}"))),
            ("status_url", s(&format!("http://127.0.0.1:{local}"))),
            ("engram_allowed_hosts", toml::Value::Array(Vec::new())),
            ("engram_actors", actors),
            ("owner_actor", s("user")),
            ("token_dir", w(&work.join("tokens"))),
            ("share_public_url", s("https://share.example:8443")),
        ] {
            raw.insert(k.into(), v);
        }
        raw["db"].as_table_mut().unwrap().insert("name".into(), s(&db.name));
        let paths = raw.entry("paths").or_insert_with(|| toml::Value::Table(Default::default())).as_table_mut().unwrap();
        for k in ["state_dir", "backup_dir", "tmp_dir", "log_dir"] {
            paths.insert(k.into(), w(work.path()));
        }
        let status: toml::Table = [
            ("tailnet".to_owned(), toml::Value::Boolean(false)),
            ("tailscale_bin".to_owned(), w(&tailscale)),
            ("edit_devices".to_owned(), toml::Value::Array(vec![s("nFAKEPHONE0CNTRL")])),
        ]
        .into_iter()
        .collect();
        raw.insert("status".into(), toml::Value::Table(status));
        let conf = work.join("engram.toml");
        std::fs::write(&conf, raw.to_string()).unwrap();
        let mut cmd = Command::new(cargo_bin("engram-api", "engram"));
        cmd.args(["--config", &conf.to_string_lossy(), "--db", &db.name, "--port", &api.to_string()])
            .env_remove("ENGRAM_MODELS")
            .env("ENGRAM_SELF_HOST", base().primary_host())
            .stdout(Stdio::null())
            .stderr(File::create(&alog).unwrap());
        let mut p = Proc::spawn(&mut cmd);
        wait_port(&mut p, api, Duration::from_secs(10));
        let mut world = World { db, work, conf, raw, api, local, tailnet, hlog, alog, whois_as, screen: None, _api: p };
        world.start();
        world
    }

    /// 화면을 지금 설정으로 띄운다. 같은 포트다.
    fn start(&mut self) {
        std::fs::write(&self.conf, self.raw.to_string()).unwrap();
        let out = std::fs::OpenOptions::new().create(true).append(true).open(&self.hlog).unwrap();
        let mut cmd = Command::new(common::bin());
        cmd.arg("--config")
            .arg(&self.conf)
            .env("ENGRAM_TEST_TAILNET_PORT", self.tailnet.to_string())
            .env("ENGRAM_FAKE_WHOIS", &self.whois_as)
            .env("HOME", self.work.path())
            .stdout(out.try_clone().unwrap())
            .stderr(out);
        let mut p = Proc::spawn(&mut cmd);
        for port in [self.local, self.tailnet] {
            wait_port(&mut p, port, Duration::from_secs(10));
        }
        self.screen = Some(p);
    }

    fn restart(&mut self) {
        drop(self.screen.take());
        self.start();
    }

    fn who(&self, name: &str) {
        std::fs::write(&self.whois_as, name).unwrap();
    }

    fn hlog(&self) -> String {
        std::fs::read_to_string(&self.hlog).unwrap_or_default()
    }

    fn get(&self, path: &str) -> Value {
        http::call(self.api, "GET", path, None).1
    }

    fn http(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
        http::call(self.api, method, path, Some(&body))
    }

    /// 시험 자료를 넣는다. 200, 201 이 아니면 멈춘다.
    fn post(&self, path: &str, body: Value) -> Value {
        let (code, out) = self.http("POST", path, body);
        assert!(code == 200 || code == 201, "시험 자료를 못 넣었어요 {path} {code} {out}");
        out
    }

    fn item(&self, id: &Value) -> Value {
        self.get(&format!("/item?id={id}"))
    }

    fn top_actor(&self, id: &Value) -> Value {
        self.get(&format!("/changes?id={id}&limit=1")).get(0).map_or(Value::Null, |r| r["actor"].clone())
    }

    fn writes(&self) -> i64 {
        self.get("/activity?days=1&per_actor=1").as_array().unwrap().iter().map(|g| g["total"].as_i64().unwrap()).sum()
    }

    fn count(&self, title: &str) -> i64 {
        self.db.admin(&format!("select count(*) from core.items where title = '{title}'")).parse().unwrap()
    }

    fn admin(&self, sql: &str) -> String {
        self.db.admin(sql)
    }
}

/// `check(name, cond, detail)`. 자세한 값은 실패할 때만 보인다.
fn ck(c: &mut Checks, name: &str, cond: bool, detail: impl Debug) {
    c.check_d(name, cond, if cond { String::new() } else { format!("{detail:?}") });
}

fn task(title: &str, project: Option<&str>, day: Option<&str>) -> Value {
    json!({"kind": "task", "title": title, "project": project, "day": day})
}

/// 시험 자료를 넣는다. `(프로젝트 이름 → id, 제목 → 항목)`.
fn seed(w: &World, today: &str, yesterday: &str) -> (HashMap<&'static str, Value>, HashMap<String, Value>) {
    let project = |key: &str, name: &str, subkind: &str, status: &str| {
        w.post(
            "/project",
            json!({"actor": "user", "source_key": format!("edit:{key}"), "name": name, "subkind": subkind, "status": status}),
        )["project"]["id"]
            .clone()
    };
    let ids = HashMap::from([
        ("engram", project("p1", "engram", "project", "진행중")),
        ("가계 부", project("p2", "가계 부", "project", "진행중")),
        ("거래처 가", project("c1", "거래처 가", "client", "진행중")),
        ("끝난 일감", project("p3", "끝난 일감", "project", "완료")),
    ]);
    let items = json!([
        task("API 붙이기", Some("engram"), Some(today)),
        task("영수증 모으기", Some("가계 부"), Some(today)),
        task("버릴 일", Some("engram"), Some(today)),
        task("밀린 정리", None, Some(yesterday)),
        task("충돌 볼 일", Some("engram"), Some(today)),
        task("막을 일", Some("engram"), Some(today)),
        task("끝난 일감 마무리", Some("끝난 일감"), None),
        {"kind": "note", "title": "회의 메모", "tags": ["메모"], "body": "메모 본문"}
    ]);
    let made = w
        .post("/capture", json!({"actor": "mybot", "source_key": "edit:tasks", "said_by": "user", "text": "할 일과 메모", "items": items}));
    let by_title = made["items"].as_array().unwrap().iter().map(|it| (it["title"].as_str().unwrap().to_owned(), it.clone())).collect();
    (ids, by_title)
}

#[test]
fn test_statuspage_edit() {
    let mut w = World::new();
    let mut c = Checks::new("test_statuspage_edit");
    let (local, tailnet) = (w.local, w.tailnet);
    let now = Dt::now_kst();
    let (today, yesterday) = (now.fmt("%Y-%m-%d"), now.days(-1).fmt("%Y-%m-%d"));
    let (projects, t) = seed(&w, &today, &yesterday);

    let (a, b, cc) = (t["API 붙이기"].clone(), t["영수증 모으기"].clone(), t["버릴 일"].clone());
    let got = [
        edit(
            local,
            json!({"op": "set", "id": a["id"], "version": a["version"], "title": "API 다시 붙이기", "day": FAR_DAY, "project_id": projects["가계 부"]}),
        ),
        edit(local, json!({"op": "done", "id": b["id"], "version": b["version"]})),
        edit(local, json!({"op": "drop", "id": cc["id"], "version": cc["version"]})),
        edit(local, json!({"op": "add", "request_id": rid(1), "title": "새로 더한 일", "day": today})),
    ];
    let new = got[3].1.get("item").cloned().unwrap_or(json!({}));
    let doc_id = new.get("document_id").and_then(Value::as_i64).unwrap_or(0);
    let doc = w.admin(&format!("select source_key || ' ' || said_by || ' ' || actor from core.documents where id = {doc_id}"));
    let log = w.hlog();
    let it = |i: usize| &got[i].1["item"];
    ck(
        &mut c,
        "E1 127.0.0.1 에서 set, done, drop, add 가 모두 200 이고 변경 기록 맨 위 actor 가 주인(user)이며, add 의 원문은 \
         dashboard:<request_id> 키와 said_by user 다. 로그는 고친 것마다 한 줄이고 제목과 날짜가 없다",
        got.iter().all(|g| g.0 == 200)
            && json!([it(0)["title"], it(0)["day"], it(0)["project_id"]]) == json!(["API 다시 붙이기", FAR_DAY, projects["가계 부"]])
            && it(1)["status"] == "done"
            && it(2)["status"] == "cancelled"
            && json!([new["kind"], new["title"], new["day"], new["project_id"]]) == json!(["task", "새로 더한 일", today, null])
            && [&a["id"], &b["id"], &cc["id"], &new["id"]].iter().all(|x| w.top_actor(x) == "user")
            && doc == format!("dashboard:{} user user", rid(1))
            && [("set", &a["id"]), ("done", &b["id"]), ("drop", &cc["id"]), ("add", &new["id"])]
                .iter()
                .all(|(op, i)| log.contains(&format!("edit {op} id={i} 200 local\n")))
            && !log.contains("API 다시 붙이기")
            && !log.contains("새로 더한 일")
            && !log.contains(FAR_DAY),
        (&got, &doc),
    );

    let d = t["밀린 정리"].clone();
    let (st, out) = edit(tailnet, json!({"op": "done", "id": d["id"], "version": d["version"]}));
    ck(
        &mut c,
        "E2 tailnet 에서 phone 은 200 이고 로그 줄에 그 기기 이름이 남는다",
        st == 200 && out["item"]["status"] == "done" && w.hlog().contains(&format!("edit done id={} 200 phone.example.ts.net.\n", d["id"])),
        (st, &out),
    );

    w.who("botbox");
    let e = w.item(&t["충돌 볼 일"]["id"]);
    let (g, p) =
        (form1(tailnet, &e["id"]), edit(tailnet, json!({"op": "set", "id": e["id"], "version": e["version"], "title": "봇이 바꾼 제목"})));
    ck(
        &mut c,
        "E3 botbox 는 GET /edit 와 POST /edit 모두 403 view_only 이고 DB 가 그대로다. \
         로그에 `edit set id=<id> 403 - view_only not_listed botbox.example.ts.net.`",
        g == p
            && p == view_only()
            && w.item(&e["id"])["version"] == e["version"]
            && w.hlog().contains(&format!("edit set id={} 403 - view_only not_listed botbox.example.ts.net.\n", e["id"])),
        (&g, &p),
    );

    w.who("down");
    let (g, p) = (form1(tailnet, &e["id"]), edit(tailnet, json!({"op": "done", "id": e["id"], "version": e["version"]})));
    ck(
        &mut c,
        "E4 down(tailscale 꺼짐)도 GET 과 POST 모두 403 view_only 이고 DB 가 그대로다",
        g == p && p == view_only() && w.item(&e["id"])["version"] == e["version"],
        (&g, &p),
    );
    w.who("phone");

    let (s0, f) = form1(local, &e["id"]);
    let v = if s0 == 200 { f["task"]["version"].clone() } else { e["version"].clone() };
    w.http("PUT", "/item", json!({"actor": "mybot", "id": e["id"], "expected_version": v, "changes": {"title": "mybot 이 고친 제목"}}));
    let (st, out) = edit(local, json!({"op": "set", "id": e["id"], "version": v, "title": "화면에서 고친 제목"}));
    ck(
        &mut c,
        "E5 버전 충돌은 409 version_conflict 와 새 항목이고, DB 의 제목은 mybot 의 것 그대로다",
        s0 == 200
            && st == 409
            && out["error"] == "version_conflict"
            && out["item"]["title"] == "mybot 이 고친 제목"
            && w.item(&e["id"])["title"] == "mybot 이 고친 제목",
        (st, &out),
    );

    let before = w.writes();
    let got6 = edit(local, json!({"op": "add", "request_id": rid(6), "title": "password=x1"}));
    ck(
        &mut c,
        "E6 password=x1 제목은 422 secret(rule 없음)이고 쓰지 않으며, 손잡이 로그와 API 로그에 그 글이 없다",
        got6 == err(422, "secret")
            && w.writes() == before
            && w.count("password=x1") == 0
            && !w.hlog().contains("password=x1")
            && !std::fs::read_to_string(&w.alog).unwrap_or_default().contains("password=x1"),
        &got6,
    );

    let twice = json!({"op": "add", "request_id": rid(7), "title": "두 번 보낸 일"});
    let ((s1, r1), (s2, r2)) = (edit(local, twice.clone()), edit(local, twice));
    ck(
        &mut c,
        "E7 같은 request_id 의 add 두 번은 할 일 하나이고, 둘째 답은 같은 항목에 replayed 다",
        (s1, s2) == (200, 200)
            && r1.get("replayed").is_none()
            && r2["replayed"] == true
            && r1["item"]["id"] == r2["item"]["id"]
            && w.count("두 번 보낸 일") == 1,
        (&r1, &r2),
    );

    let note = t["회의 메모"].clone();
    let got8 = [
        edit(local, json!({"op": "done", "id": note["id"], "version": note["version"]})),
        edit(local, json!({"op": "drop", "id": projects["engram"], "version": 1})),
        form1(local, &note["id"]),
    ];
    ck(
        &mut c,
        "E8 노트 id 의 done, 프로젝트 id 의 drop, 노트의 GET /edit 은 400 not_a_task 이고 DB 가 그대로다",
        got8.iter().all(|g| *g == err(400, "not_a_task"))
            && w.item(&note["id"])["version"] == note["version"]
            && w.item(&projects["engram"])["status"] == "진행중",
        &got8,
    );

    let y = t["막을 일"].clone();
    let done_y = json!({"op": "done", "id": y["id"], "version": y["version"]});
    let before = w.writes();
    let mut pad = b"{\"op\": \"done\", \"pad\": \"".to_vec();
    pad.extend(vec![b'x'; 300000]);
    pad.extend(b"\"}");
    let (x, ct) = (EDIT[0], EDIT[1]);
    let got9 = vec![
        edit_h(local, &done_y, &[("Content-Type", Some("application/json"))]),
        edit_h(local, &done_y, &[x, ("Content-Type", Some("text/plain"))]),
        edit_h(local, &done_y, &[x, ct, ("Origin", Some(OTHER_SITE))]),
        edit_h(local, &done_y, &[x, ct, ("Host", Some("evil.example"))]),
        edit_h(local, &done_y, &[x, ct, ("Host", None)]),
        edit_h(tailnet, &done_y, &[x, ct, ("Origin", Some("null"))]),
        send(local, "POST", "/edit", Some(pad), &EDIT, None),
        send(local, "POST", "/edit", Some(b"op=done".to_vec()), &EDIT, None),
        form1(local, "abc"),
        form(local, &y["id"], &[]),
    ];
    let bad_body = (400, json!({"error": "bad_request", "field": "body"}));
    let want = vec![
        err(403, "no_edit_header"),
        err(415, "bad_content_type"),
        err(403, "bad_origin"),
        err(403, "bad_host"),
        err(403, "bad_origin"),
        err(403, "bad_origin"),
        bad_body.clone(),
        bad_body,
        (400, json!({"error": "bad_request", "field": "id"})),
        err(403, "no_edit_header"),
    ];
    let flights = [preflight(local), preflight(tailnet)];
    let wrong: Vec<_> = got9.iter().zip(&want).filter(|(g, w)| g != w).collect();
    ck(
        &mut c,
        "E9 머리 없음 403, text/plain 415, Origin 다름 403, Host evil.example 403, Host 없음 403, Origin null 403, 300KB 와 \
         JSON 아닌 본문 400, 숫자 아닌 id 400 이고, 사전 확인 OPTIONS 는 501 에 CORS 머리가 없으며 DB 가 그대로다",
        got9 == want
            && flights.iter().all(|f| *f == (501, Vec::new()))
            && w.writes() == before
            && w.item(&y["id"])["version"] == y["version"],
        (&wrong, &flights),
    );

    let owner = w.raw.remove("owner_actor").unwrap();
    w.restart();
    let got10 = [edit(local, done_y.clone()), form1(local, &y["id"])];
    w.raw.insert("owner_actor".into(), owner);
    w.restart();
    ck(
        &mut c,
        "E10 owner_actor 가 없는 설정은 GET 과 POST 모두 503 edit_off 이고 DB 가 그대로다",
        got10.iter().all(|g| *g == err(503, "edit_off")) && w.item(&y["id"])["version"] == y["version"],
        &got10,
    );

    let qi = t["끝난 일감 마무리"].clone();
    let (st, f) = form1(local, &qi["id"]);
    let listed: Vec<(Value, Value)> =
        f["projects"].as_array().map_or_else(Vec::new, |r| r.iter().map(|r| (r["name"].clone(), r["subkind"].clone())).collect());
    let api_rows: Vec<Value> = w.get("/projects").as_array().unwrap().iter().map(|r| r["name"].clone()).collect();
    let want_listed = [("engram", "project"), ("가계 부", "project"), ("거래처 가", "client"), ("끝난 일감", "project")];
    ck(
        &mut c,
        "E11 GET /edit 가 할 일과 열린 프로젝트를 주고 (없음) 행이 없으며, 지금 프로젝트가 닫혔으면 그 하나를 붙인다",
        st == 200
            && f["task"]
                == json!({"id": qi["id"], "version": qi["version"], "title": "끝난 일감 마무리", "day": null, "status": "todo",
                          "project_id": projects["끝난 일감"], "project": "끝난 일감", "body": "", "tags": [], "areas": [], "with": []})
            && api_rows.contains(&json!("(없음)"))
            && listed.iter().map(|(n, k)| (n.as_str().unwrap_or(""), k.as_str().unwrap_or(""))).eq(want_listed)
            && f["projects"].as_array().unwrap().iter().map(|r| &r["id"]).eq(want_listed.iter().map(|(n, _)| &projects[n])),
        (st, &f),
    );

    let pages: Vec<u16> = ["/", "/tasks", "/projects"].iter().map(|p| send(tailnet, "GET", p, None, &[], None).0).collect();
    ck(&mut c, "E12 tailnet 손잡이의 GET 페이지는 그대로 200 이다", pages == [200; 3], &pages);

    let sneak = json!({"actor": "mybot", "source_key": "edit:e13", "said_by": "user", "text": "다른 포트 페이지",
                       "items": [{"kind": "task", "title": "다른 포트에서 넣은 일"}]});
    let sneak_bytes = || Some(sneak.to_string().into_bytes());
    let s13 = send(w.api, "POST", "/capture", sneak_bytes(), &[("Origin", Some(OTHER_SITE)), ("Content-Type", Some("text/plain"))], None);
    let n1 = w.count("다른 포트에서 넣은 일");
    let s13b = send(w.api, "POST", "/capture", sneak_bytes(), &[("Content-Type", Some("text/plain"))], None);
    ck(
        &mut c,
        "E13 시험 API 에 Origin(127.0.0.1:18820)과 text/plain 을 단 POST /capture 는 403 bad_origin 이고 DB 가 그대로며, \
         Origin 없는 같은 요청은 지금처럼 들어간다",
        s13 == err(403, "bad_origin") && n1 == 0 && s13b.0 == 201 && w.count("다른 포트에서 넣은 일") == 1,
        (&s13, s13b.0),
    );

    let (b2, c2, d2) = (w.item(&b["id"]), w.item(&cc["id"]), w.item(&d["id"]));
    w.http(
        "PUT",
        "/item",
        json!({"actor": "mybot", "id": cc["id"], "expected_version": c2["version"], "changes": {"title": "mybot 이 고친 버릴 일"}}),
    );
    let stale = edit(local, json!({"op": "reopen", "id": c2["id"], "version": c2["version"]}));
    let fresh = if stale.0 == 409 { stale.1["item"]["version"].clone() } else { c2["version"].clone() };
    let back = [
        edit(local, json!({"op": "reopen", "id": b2["id"], "version": b2["version"]})),
        edit(tailnet, json!({"op": "reopen", "id": c2["id"], "version": fresh})),
    ];
    w.who("botbox");
    let blocked = edit(tailnet, json!({"op": "reopen", "id": d2["id"], "version": d2["version"]}));
    w.who("phone");
    let wrong = edit(local, json!({"op": "reopen", "id": note["id"], "version": note["version"]}));
    let log = w.hlog();
    let plus1 = |v: &Value| json!(v.as_i64().unwrap() + 1);
    ck(
        &mut c,
        "E14 reopen 은 끝낸 할 일과 버린 할 일을 todo 로 되돌리고 변경 기록 맨 위 actor 가 주인이다. 그사이 mybot 이 고친 할 일을 \
         낡은 버전으로 되돌리면 409 version_conflict 와 아직 취소인 새 항목이고, botbox 는 403 view_only, 노트는 400 not_a_task 이며 DB 가 그대로다",
        stale.0 == 409
            && stale.1["error"] == "version_conflict"
            && json!([stale.1["item"]["status"], stale.1["item"]["title"]]) == json!(["cancelled", "mybot 이 고친 버릴 일"])
            && back.iter().all(|x| x.0 == 200 && x.1["item"]["status"] == "todo")
            && json!([back[0].1["item"]["version"], back[1].1["item"]["version"]]) == json!([plus1(&b2["version"]), plus1(&fresh)])
            && [&b["id"], &cc["id"]].iter().all(|x| w.item(x)["status"] == "todo" && w.top_actor(x) == "user")
            && blocked == view_only()
            && w.item(&d["id"])["version"] == d2["version"]
            && w.item(&d["id"])["status"] == "done"
            && wrong == err(400, "not_a_task")
            && w.item(&note["id"])["version"] == note["version"]
            && log.contains(&format!("edit reopen id={} 200 local\n", b["id"]))
            && log.contains(&format!("edit reopen id={} 200 phone.example.ts.net.\n", cc["id"]))
            && log.contains(&format!("edit reopen id={} 409 local version_conflict\n", cc["id"]))
            && log.contains(&format!("edit reopen id={} 403 - view_only not_listed botbox.example.ts.net.\n", d["id"])),
        (&stale, &back, &blocked, &wrong),
    );

    let two_ago = now.days(-2).fmt("%Y-%m-%d");
    for name in ["피아노", "산책"] {
        w.post("/routine", json!({"actor": "user", "op": "add", "name": name, "days": [1, 2, 3, 4, 5, 6, 7]}));
    }
    let tick = |n: u32, day: &str, key: &str, label: &str, done: bool| json!({"op": "check", "day": day, "key": key, "label": label, "done": done, "request_id": rid(n)});
    let note_of = |day: &str| w.get(&format!("/daily?day={}&type={}", q(day), q("루틴"))).get(0).cloned().unwrap_or(Value::Null);
    let doc_text = |key: &str| w.admin(&format!("select text from core.documents where source_key = '{key}'"));
    let empty = edit(local, tick(20, &today, "r2", "산책", false));
    let on = edit(local, tick(21, &today, "r2", "산책", true));
    let made = note_of(&today);
    let past = edit(local, tick(22, &yesterday, "r1", "피아노", true));
    let off = edit(local, tick(23, &today, "r2", "산책", false));
    let cleared = note_of(&today);
    let log = w.hlog();
    ck(
        &mut c,
        "E15 127.0.0.1 에서 check 참과 거짓이 200 이고 그날 \u{300c}루틴\u{300d} 노트의 그 key 칸이 차고 비워진다. 지난날도 된다. 노트가 없는 날의 \
         풀기는 200 에 item null 이다. 원문 글은 label 이고 변경 기록 맨 위 actor 는 주인이다",
        empty == (200, json!({"ok": true, "item": null}))
            && on.0 == 200
            && made["props"] == json!({"r2": "했음"})
            && on.1["item"]["id"] == made["id"]
            && doc_text(&format!("daily:{today}:루틴")) == "산책 했음"
            && past.0 == 200
            && note_of(&yesterday)["props"] == json!({"r1": "했음"})
            && off.0 == 200
            && cleared["props"] == json!({})
            && cleared["version"] == plus1(&made["version"])
            && doc_text(&format!("dashboard:{}", rid(23))) == "산책 체크 풀기"
            && w.top_actor(&made["id"]) == "user"
            && log.contains("edit check id=- 200 local\n")
            && log.contains(&format!("edit check id={} 200 local\n", made["id"]))
            && !log.contains("산책"),
        (&empty, &on, &past, &off, &cleared),
    );

    w.who("botbox");
    let blocked = edit(tailnet, tick(24, &two_ago, "r1", "피아노", true));
    let untouched = note_of(&two_ago);
    w.who("phone");
    let phone = edit(tailnet, tick(25, &two_ago, "r1", "피아노", true));
    ck(
        &mut c,
        "E16 tailnet 의 botbox 가 보낸 check 는 403 view_only 이고 그날 노트가 생기지 않는다. phone 은 200 이고 칸이 찬다",
        blocked == view_only()
            && untouched.is_null()
            && w.hlog().contains("edit check id=- 403 - view_only not_listed botbox.example.ts.net.\n")
            && phone.0 == 200
            && note_of(&two_ago)["props"] == json!({"r1": "했음"}),
        (&blocked, &untouched, &phone),
    );

    let before = note_of(&today);
    let unknown = [edit(local, tick(26, &today, "r9", "줄넘기", true)), edit(local, tick(27, &today, "r9", "줄넘기", false))];
    ck(
        &mut c,
        "E17 정의에 없는 key 의 check 는 400 unknown_routine 이고 노트가 그대로다",
        unknown.iter().all(|u| *u == err(400, "unknown_routine")) && note_of(&today)["version"] == before["version"],
        &unknown,
    );

    let twice = [edit(local, tick(28, &today, "r1", "피아노", true)), edit(local, tick(28, &today, "r1", "피아노", true))];
    let docs = w.admin(&format!("select count(*) from core.documents where source_key = 'dashboard:{}'", rid(28)));
    ck(
        &mut c,
        "E18 같은 request_id 의 check 두 번은 둘 다 200 이고 원문이 하나다",
        twice.iter().all(|x| x.0 == 200)
            && docs == "1"
            && note_of(&today)["props"] == json!({"r1": "했음"})
            && twice[0].1["item"]["version"] == twice[1].1["item"]["version"],
        (&twice, &docs),
    );

    let board = |query: &str| w.get(&format!("/routines{query}"));
    let rows = || -> Vec<(String, Value)> {
        board("")["routines"].as_array().unwrap().iter().map(|r| (r["key"].as_str().unwrap().to_owned(), r.clone())).collect()
    };
    let row = |key: &str| rows().into_iter().find(|r| r.0 == key).map_or(Value::Null, |r| r.1);
    let v0 = board("")["version"].as_i64().unwrap();
    let mut steps = Vec::new();
    for body in [
        json!({"act": "add", "name": "줄넘기", "days": [2]}),
        json!({"act": "set", "key": "r3", "days": [4, 2]}),
        json!({"act": "pause", "key": "r3"}),
        json!({"act": "resume", "key": "r3"}),
        json!({"act": "set", "key": "r2", "new_name": "걷기"}),
        json!({"act": "remove", "key": "r3"}),
    ] {
        let raw = common::with(&json!({"op": "routine", "version": v0 + steps.len() as i64}), body);
        steps.push(edit(local, raw));
    }
    let log = w.hlog();
    let (r2, r3) = (row("r2"), row("r3"));
    ck(
        &mut c,
        "E19 127.0.0.1 에서 routine 의 add, set(요일과 이름), pause, resume, remove 가 모두 200 이고 \u{300c}루틴\u{300d} 판이 하나씩 오른다. \
         이름을 바꾼 r2 는 key 가 그대로이고, 뺀 r3 은 ended 로 남는다. 로그는 고친 것마다 `edit routine id=- 200 local` 이다",
        steps.iter().all(|s| s.0 == 200)
            && steps.iter().map(|s| s.1["version"].as_i64()).eq((v0 + 1..=v0 + 6).map(Some))
            && steps.iter().map(|s| s.1["routine"]["key"].clone()).eq(["r3", "r3", "r3", "r3", "r2", "r3"].map(|k| json!(k)))
            && steps[..4].iter().map(|s| json!([s.1["routine"]["days"], s.1["routine"]["state"]])).eq([
                json!([[2], "active"]),
                json!([[2, 4], "active"]),
                json!([[], "paused"]),
                json!([[2, 4], "active"]),
            ])
            && steps.iter().all(|s| s.1["ok"] == true && s.1["noop"] == false)
            && json!([r2["label"], r3["label"], r3["state"]]) == json!(["걷기", "줄넘기", "ended"])
            && board("")["version"] == v0 + 6
            && log.matches("edit routine id=- 200 local\n").count() == 6
            && !log.contains("줄넘기"),
        &steps,
    );

    let (v1, before) = (board("")["version"].as_i64().unwrap(), rows());
    let stale = edit(local, json!({"op": "routine", "act": "set", "version": v1 - 1, "key": "r1", "days": [1]}));
    let unknown = edit(local, json!({"op": "routine", "act": "set", "version": v1, "key": "r9", "days": [1]}));
    let taken = edit(local, json!({"op": "routine", "act": "set", "version": v1, "key": "r2", "new_name": "피아노"}));
    let listed: Vec<Value> = before
        .iter()
        .map(|(_, r)| json!({"key": r["key"], "label": r["label"], "days": r["days"], "state": r["state"], "since": r["since"]}))
        .collect();
    ck(
        &mut c,
        "E20 낡은 version 의 routine 은 409 version_conflict 와 지금 판과 새 목록이고, 모르는 key 는 400 unknown_routine, \
         다른 루틴과 겹친 새 이름은 409 routine_exists 이며 \u{300c}루틴\u{300d} 판과 틀이 그대로다",
        stale == (409, json!({"error": "version_conflict", "version": v1, "routines": listed}))
            && unknown == err(400, "unknown_routine")
            && taken == err(409, "routine_exists")
            && board("")["version"] == v1
            && rows() == before,
        (&stale, &unknown, &taken),
    );

    w.who("botbox");
    let blocked = edit(tailnet, json!({"op": "routine", "act": "add", "version": v1, "name": "요가", "days": [1, 3]}));
    let after_block = board("")["version"].clone();
    w.who("phone");
    let phone = edit(tailnet, json!({"op": "routine", "act": "set", "version": v1, "key": "r2", "days": [6, 7]}));
    ck(
        &mut c,
        "E21 tailnet 의 botbox 가 보낸 routine 은 403 view_only 이고 판이 그대로다. phone 은 200 이다",
        blocked == view_only()
            && after_block == v1
            && !rows().iter().any(|r| r.1["label"] == "요가")
            && w.hlog().contains("edit routine id=- 403 - view_only not_listed botbox.example.ts.net.\n")
            && phone.0 == 200
            && phone.1["version"] == v1 + 1
            && row("r2")["days"] == json!([6, 7]),
        (&blocked, &phone),
    );

    let gone = edit(local, json!({"op": "routine", "act": "remove", "version": v1 + 1, "key": "r1"}));
    let ranged = board(&format!("?from={two_ago}&to={today}"));
    let kept = ranged["routines"].as_array().unwrap().iter().find(|r| r["key"] == "r1").cloned().unwrap_or(Value::Null);
    ck(
        &mut c,
        "E22 지난 체크가 있는 피아노(r1)를 빼면 200 이고, 정의에 ended 로 남으며 그제, 어제, 오늘의 칸이 그대로 done 이다",
        gone.0 == 200
            && gone.1["routine"]["state"] == "ended"
            && json!([kept["label"], kept["state"], kept["cells"]]) == json!(["피아노", "ended", ["done", "done", "done"]]),
        (&gone, &kept),
    );

    let made_p = |key: &str, name: &str| {
        w.post(
            "/project",
            json!({"actor": "user", "source_key": format!("edit:{key}"), "name": name, "subkind": "project", "status": "진행중"}),
        )["project"]["id"]
            .clone()
    };
    let (keep_id, hold_id, finish_id) = (made_p("r1", "검토 계속"), made_p("r2", "검토 보류"), made_p("r3", "검토 완료"));
    let got23 = [
        edit(local, json!({"op": "keep", "id": keep_id, "request_id": rid(40)})),
        edit(local, json!({"op": "hold", "id": hold_id})),
        edit(local, json!({"op": "finish", "id": finish_id})),
        edit(local, json!({"op": "hold", "id": t["API 붙이기"]["id"]})),
    ];
    let titles = |v: &Value| -> Vec<Value> { v.as_array().map_or_else(Vec::new, |a| a.iter().map(|n| n["title"].clone()).collect()) };
    let journal = titles(&w.get(&format!("/project?id={keep_id}"))["journal"]);
    let listed: HashMap<String, Value> =
        w.get("/projects").as_array().unwrap().iter().map(|r| (r["name"].as_str().unwrap().to_owned(), r.clone())).collect();
    let shelf = send(local, "GET", "/projects", None, &[], None).1;
    let shelf = shelf.as_str().unwrap_or("");
    let back = edit(local, json!({"op": "resume", "id": hold_id})).0;
    ck(
        &mut c,
        "E23 검토 단추: keep 은 그 프로젝트에 작업일지 \u{300c}검토: 계속 진행\u{300d}을 남겨 last_at 이 오늘이 되고, hold\u{b7}finish 는 상태를 보류\u{b7}완료로 \
         바꿔 기본 목록에서 빠지고 /projects 의 접힌 보류\u{b7}완료\u{b7}보관 묶음에 보이며, resume 은 다시 진행중으로 되돌리고, 할 일 id 의 hold 는 400 not_a_project 다",
        got23[..3].iter().all(|g| g.0 == 200)
            && got23[3] == err(400, "not_a_project")
            && journal == [json!("검토: 계속 진행")]
            && listed
                .get("검토 계속")
                .and_then(|r| r["last_at"].as_str())
                .and_then(Dt::kst_of)
                .is_some_and(|at| at.fmt("%Y-%m-%d") == today)
            && !listed.contains_key("검토 보류")
            && !listed.contains_key("검토 완료")
            && w.item(&finish_id)["status"] == "완료"
            && back == 200
            && w.item(&hold_id)["status"] == "진행중"
            && shelf.contains("<details id=\"paused\"><summary>보류 1</summary>")
            && shelf.contains("<details id=\"ended\"><summary>완료/보관 2</summary>"),
        (&got23, &journal, back),
    );

    let put_id = made_p("r4", "검토 보관");
    let put = [edit(local, json!({"op": "archive", "id": put_id})), edit(local, json!({"op": "archive", "id": t["API 붙이기"]["id"]}))];
    let put_status = w.item(&put_id)["status"].clone();
    let out = edit(local, json!({"op": "resume", "id": put_id})).0;
    ck(
        &mut c,
        "E23b 원고 고르기의 보관: archive 는 프로젝트 상태를 보관으로 바꾸고 resume 이 진행중으로 되돌리며, 할 일 id 의 archive 는 400 not_a_project 다",
        put[0].0 == 200
            && put[1] == err(400, "not_a_project")
            && put_status == "보관"
            && out == 200
            && w.item(&put_id)["status"] == "진행중",
        (&put, &put_status, out),
    );

    // 낡은 지식 노트(D-7960): 띠가 가리키는 시스템 화면에 목록이 서고, 「아직 맞음」(fresh)은 본문을 그대로 두고 판만 올려 목록에서 뺀다
    w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:repo-task", "said_by": "user", "text": "저장소 일",
            "items": [{"kind": "task", "title": "저장소 일", "project_id": keep_id, "props": {"repo": "o/r"}}]}),
    );
    let old_note = w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:old-know", "said_by": "user", "text": "옛 지식", "occurred_at": "2026-01-10T09:00:00+09:00",
            "items": [{"kind": "note", "title": "옛 지식", "body": "옛 글", "tags": ["지식"], "project_id": keep_id}]}),
    )["items"][0]
        .clone();
    let page = |p: &str| send(local, "GET", p, None, &[], None).1.as_str().unwrap_or("").to_owned();
    let before = page("/status");
    let pressed = [
        edit(local, json!({"op": "fresh", "id": old_note["id"], "request_id": rid(90)})),
        edit(local, json!({"op": "fresh", "id": t["영수증 모으기"]["id"], "request_id": rid(91)})),
    ];
    let after = page("/status");
    let now_note = w.item(&old_note["id"]);
    ck(
        &mut c,
        "E23c 시스템 화면에 오래된 지식 노트 줄과 「아직 맞음」 단추가 서고, fresh 는 본문·제목을 그대로 두고 판만 하나 올려          원문 「아직 맞음」을 남기며 목록에서 뺀다. 할 일 id 의 fresh 는 400 not_a_note 다",
        before.contains(&format!(r#"<li data-pid="{}">"#, old_note["id"]))
            && before.contains(r#"data-rv="fresh">확인</button>"#)
            && pressed[0].0 == 200
            && pressed[1] == err(400, "not_a_note")
            && now_note["version"] == old_note["version"].as_i64().unwrap_or(0) + 1
            && now_note["body"] == "옛 글"
            && now_note["title"] == "옛 지식"
            && w.admin(&format!("select text from core.documents where source_key = 'dashboard:{}'", rid(90))) == "아직 맞음"
            && !after.contains("data-rv=\"fresh\""),
        (&pressed, &now_note),
    );

    let receipt = t["영수증 모으기"]["id"].clone();
    let logged = [
        edit(local, json!({"op": "log", "id": receipt, "request_id": rid(41), "log": "영수증 정리 시작\n카드 셋, 현금 둘"})),
        edit(local, json!({"op": "log", "id": keep_id, "request_id": rid(42), "log": "검토 계속 회의"})),
        edit(local, json!({"op": "log", "id": note["id"], "request_id": rid(43), "log": "노트에는 못 남김"})),
    ];
    let task_log = titles(&w.get(&format!("/journal?id={receipt}")));
    let made_note = if logged[0].0 == 200 { w.item(&logged[0].1["item"]["id"]) } else { json!({}) };
    let mut proj_log: Vec<String> =
        titles(&w.get(&format!("/project?id={keep_id}"))["journal"]).iter().map(|v| v.as_str().unwrap_or("").to_owned()).collect();
    proj_log.sort();
    ck(
        &mut c,
        "E24 작업일지 남기기: 할 일에서 쓰면 첫 줄이 제목인 작업일지가 그 할 일의 프로젝트에 들고 할 일의 /journal 에 이어지며, \
         프로젝트에서 쓰면 그 프로젝트의 작업일지에 들고, 노트 id 는 400 not_loggable 이다",
        logged[..2].iter().all(|l| l.0 == 200)
            && logged[2] == err(400, "not_loggable")
            && task_log == [json!("영수증 정리 시작")]
            && made_note["project"] == "가계 부"
            && made_note["tags"].as_array().is_some_and(|t| t.contains(&json!("작업일지")))
            && proj_log == ["검토 계속 회의", "검토: 계속 진행"],
        (&logged, &task_log, &made_note["project"], &proj_log),
    );

    let noted = edit(local, json!({"op": "note", "request_id": rid(44), "log": "화면에서 쓴 노트\n둘째 줄", "tags": ["지식"]}));
    let timed = edit(
        local,
        json!({"op": "event", "request_id": rid(45), "title": "화면 일정", "day": today, "starts_at": "15:00", "ends_at": "16:30", "text": "15:00-16:30 화면 일정"}),
    );
    let whole = edit(local, json!({"op": "event", "request_id": rid(46), "title": "종일 일정", "day": today}));
    let got25: Vec<Value> =
        [&noted, &timed, &whole].iter().map(|x| if x.0 == 200 { w.item(&x.1["item"]["id"]) } else { json!({}) }).collect();
    let pick = |v: &Value, keys: &[&str]| Value::Array(keys.iter().map(|k| v.get(*k).cloned().unwrap_or(Value::Null)).collect());
    ck(
        &mut c,
        "E25 노트 남기기는 첫 줄 제목\u{b7}태그\u{b7}오늘 날짜의 노트를, 일정 추가는 그날 시각(없으면 종일)의 일정을 만든다",
        [&noted, &timed, &whole].iter().all(|x| x.0 == 200)
            && pick(&got25[0], &["kind", "title", "body", "tags", "day"])
                == json!(["note", "화면에서 쓴 노트", "둘째 줄", ["지식"], today])
            && pick(&got25[1], &["kind", "day", "starts_at", "ends_at"]) == json!(["event", today, "15:00:00", "16:30:00"])
            && pick(&got25[2], &["starts_at", "ends_at"]) == json!([null, null]),
        (&noted, &timed, &whole, &got25),
    );
    let again = edit(
        local,
        json!({"op": "event", "request_id": rid(45), "title": "화면 일정", "day": today, "starts_at": "15:00", "ends_at": "16:30", "text": "15:00-16:30 화면 일정"}),
    );
    ck(
        &mut c,
        "E25b 끊긴 동안 기다렸다 같은 request_id 로 다시 보낸 일정은 새로 만들지 않고 앞의 일정을 돌려준다",
        again.0 == 200 && again.1["replayed"] == true && again.1["item"]["id"] == timed.1["item"]["id"] && w.count("화면 일정") == 1,
        (&timed, &again),
    );

    let made26 = edit(local, json!({"op": "pnew", "request_id": rid(47), "pname": "화면 새 프로젝트"}));
    let pid = if made26.0 == 200 { made26.1["item"]["id"].clone() } else { json!(0) };
    let first = if pid != 0 { w.item(&pid) } else { json!({}) };
    let fv = first.get("version").cloned().unwrap_or(json!(1));
    let changed = edit(
        local,
        json!({"op": "pset", "id": pid, "version": fv, "pname": "화면 새 프로젝트 고침", "due": today, "summary": "요약 한 줄", "status": "진행중"}),
    );
    let stale = edit(local, json!({"op": "pset", "id": pid, "version": fv, "summary": "낡은 판"}));
    let taken = edit(local, json!({"op": "pnew", "request_id": rid(48), "pname": "engram"}));
    let after = if pid != 0 { w.item(&pid) } else { json!({}) };
    ck(
        &mut c,
        "E26 새 프로젝트는 계획중 프로젝트를 만들고, 고치기는 이름\u{b7}마감\u{b7}요약\u{b7}상태를 바꾸며, 낡은 판은 409 version_conflict, \
         있는 이름은 409 alias_taken 이다",
        made26.0 == 200
            && pick(&first, &["kind", "subkind", "status"]) == json!(["project", "project", "계획중"])
            && changed.0 == 200
            && pick(&after, &["title", "day", "body", "status"]) == json!(["화면 새 프로젝트 고침", today, "요약 한 줄", "진행중"])
            && stale.0 == 409
            && stale.1["error"] == "version_conflict"
            && taken == err(409, "alias_taken"),
        (&made26, &changed, &stale, &taken, &after),
    );

    let fresh = edit(local, json!({"op": "add", "request_id": rid(49), "title": "본문 붙일 일", "day": today})).1["item"].clone();
    let tagged = edit(
        local,
        json!({"op": "set", "id": fresh["id"], "version": fresh["version"], "body": "할 일 본문", "tag_list": ["급함", "회의"]}),
    );
    let memo = w.item(&note["id"]);
    let mv = memo["version"].as_i64().unwrap();
    let fixed = edit(local, json!({"op": "iset", "id": memo["id"], "version": mv, "title": "고친 회의 메모", "tag_list": ["지식"]}));
    let tossed = edit(local, json!({"op": "drop", "id": memo["id"], "version": mv + 1}));
    let back = edit(local, json!({"op": "restore", "id": memo["id"], "version": mv + 2}));
    let ev_id = if timed.0 == 200 { timed.1["item"]["id"].clone() } else { json!(0) };
    let ev_now = if ev_id != 0 { w.item(&ev_id) } else { json!({}) };
    let ev_v = ev_now.get("version").and_then(Value::as_i64).unwrap_or(1);
    let moved = edit(local, json!({"op": "iset", "id": ev_id, "version": ev_v, "starts": "09:00", "ends": "09:30"}));
    let wrong = edit(local, json!({"op": "iset", "id": ev_id, "version": ev_v + 1, "ends": "08:00"}));
    let (task_now, memo_now, ev_after) = (w.item(&fresh["id"]), w.item(&memo["id"]), if ev_id != 0 { w.item(&ev_id) } else { json!({}) });
    ck(
        &mut c,
        "E27 할 일 본문\u{b7}태그, 노트 제목\u{b7}태그 고치기와 삭제\u{b7}복원, 일정 시각 고치기가 되고, 시작보다 이른 끝은 400 이다",
        [&tagged, &fixed, &tossed, &back, &moved].iter().all(|x| x.0 == 200)
            && wrong == (400, json!({"error": "bad_request", "field": "ends"}))
            && pick(&task_now, &["body", "tags"]) == json!(["할 일 본문", ["급함", "회의"]])
            && pick(&memo_now, &["title", "tags", "status"]) == json!(["고친 회의 메모", ["지식"], "active"])
            && pick(&ev_after, &["starts_at", "ends_at"]) == json!(["09:00:00", "09:30:00"]),
        (&tagged, &fixed, &tossed, &back, &moved, &wrong, &task_now["tags"], &memo_now["status"]),
    );

    canvas_checks(&mut c, &w, &t, &projects);
    other_ops(&mut c, &w, &today);
    every_page(&mut c, &w, &t, &projects, &yesterday);
}

/// 화면마다 진짜 API 의 답으로 200 을 낸다. 다른 화면 시험은 손으로 쓴 가짜 답을 쓰므로, API 답의 모양이 바뀌어
/// 화면이 못 읽게 돼도 그쪽은 통과한다. 여기서는 모양이 어긋나면 화면이 500 이나 502 를 낸다.
fn every_page(c: &mut Checks, w: &World, t: &HashMap<String, Value>, projects: &HashMap<&str, Value>, yesterday: &str) {
    let (item, project) = (&t["API 붙이기"]["id"], &projects["engram"]);
    let paths = [
        "/".to_owned(),
        format!("/?view=day&at={yesterday}"),
        "/?view=week".to_owned(),
        "/?view=month".to_owned(),
        "/search?q=API".to_owned(),
        "/inbox".to_owned(),
        "/tasks".to_owned(),
        "/events".to_owned(),
        "/notes".to_owned(),
        "/retro".to_owned(),
        "/review".to_owned(),
        "/tabs".to_owned(),
        format!("/review?at={yesterday}"),
        "/tags".to_owned(),
        "/routines".to_owned(),
        format!("/item/{item}"),
        "/projects".to_owned(),
        format!("/project/{project}"),
        "/canvas".to_owned(),
        format!("/canvas/{project}"),
        format!("/canvas/{project}?view=board"),
        "/dev".to_owned(),
        "/bots".to_owned(),
        format!("/bots?day={yesterday}"),
        "/bots/mybot".to_owned(),
        "/ai".to_owned(),
        "/status".to_owned(),
    ];
    let bad: Vec<(String, u16)> = paths
        .iter()
        .filter_map(|path| {
            let (code, body) = send(w.local, "GET", path, None, &[], None);
            (code != 200 || !body.as_str().is_some_and(|html| html.contains("<main"))).then(|| (path.clone(), code))
        })
        .collect();
    ck(c, "E45 화면마다 진짜 API 의 답으로 200 을 낸다", bad.is_empty(), &bad);
}

fn canvas_checks(c: &mut Checks, w: &World, t: &HashMap<String, Value>, projects: &HashMap<&str, Value>) {
    let (local, tailnet) = (w.local, w.tailnet);
    let board = |root: &Value| w.get(&format!("/board?id={root}"));
    let linked = |i: &Value| -> Vec<Value> {
        w.get(&format!("/links?id={i}"))["out"].as_array().unwrap().iter().map(|r| r["item"]["id"].clone()).collect()
    };
    let root = projects["engram"].clone();
    // 카드 하나의 자리는 열쇠 단위로 쓴다. 이미 있는 다른 열쇠는 그대로다(판 전체를 덮어쓰는 spots 는 화이트보드에서 걷었다)
    let cond = edit(local, json!({"op": "spot", "id": root, "spots": {"own": [10, 0]}, "drop": []})).0 == 200
        && edit(local, json!({"op": "spot", "id": root, "spots": {"c7": [3, 4]}, "drop": []})).0 == 200
        && board(&root)["spots"] == json!({"own": [10, 0], "c7": [3, 4]})
        && edit(local, json!({"op": "spot", "id": root, "spots": {}, "drop": ["c7", "own"]})).0 == 200
        && board(&root)["spots"] == json!({});
    c.check("E35b 카드 자리를 열쇠 단위로 더하고 지운다", cond);

    let (one, two) = (t["API 붙이기"]["id"].clone(), t["영수증 모으기"]["id"].clone());
    let two_project = w.item(&two)["project_id"].clone();
    let made = edit(local, json!({"op": "link", "from": one, "to": two}));
    let seen = linked(&one);
    let again = edit(local, json!({"op": "link", "from": one, "to": two}));
    let cut = edit(local, json!({"op": "unlink", "link": made.1["link"]}));
    ck(
        c,
        "E28 화면에서 잇고 끊으면 바로 반영되고, 같은 연결을 또 이어도 하나다",
        made.0 == 200
            && seen.iter().filter(|x| **x == two).count() == 1
            && again.1["link"] == made.1["link"]
            && cut == (200, json!({"ok": true}))
            && !linked(&one).contains(&two),
        (&made, &seen, &again, &cut),
    );

    let said = w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:mention", "said_by": "user", "text": "언급",
               "items": [{"kind": "note", "title": "언급 노트", "tags": ["메모"], "body": format!("[[#{two}]]"), "project_id": two_project}]}),
    );
    let note_id = said["items"][0]["id"].clone();
    let mention = board(&two_project)["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["from"] == note_id && r["kind"] == "mention")
        .cloned()
        .unwrap_or(json!({}));
    let held = edit(local, json!({"op": "unlink", "link": mention.get("id").cloned().unwrap_or(json!(1))}));
    ck(
        c,
        "E29 본문 언급 연결은 화면에서 끊지 못한다",
        mention.as_object().is_some_and(|m| !m.is_empty()) && held.0 == 404 && held.1["error"] == "not_found",
        (&mention, &held),
    );

    let selfish = edit(local, json!({"op": "link", "from": one, "to": one}));
    let missing = edit(local, json!({"op": "link", "from": one, "to": 99_999_999}));
    ck(
        c,
        "E30 자기 자신이나 없는 항목은 잇지 못한다",
        selfish == err(400, "invalid_link") && missing == err(400, "invalid_link"),
        (&selfish, &missing),
    );

    let (client, home) = (projects["거래처 가"].clone(), projects["가계 부"].clone());
    let adopted = edit(local, json!({"op": "adopt", "id": home, "parent": client}));
    let child = board(&client)["children"].as_array().unwrap().iter().find(|k| k["id"] == home).cloned().unwrap_or(json!({}));
    let lp = edit(local, json!({"op": "adopt", "id": client, "parent": home}));
    let freed = edit(local, json!({"op": "unlink", "link": child.get("parent_link").cloned().unwrap_or(json!(1))}));
    let gone = board(&client)["children"].as_array().unwrap().iter().any(|k| k["id"] == home);
    ck(
        c,
        "E31 프로젝트를 묶으면 그 판에 구역으로 나오고, 고리는 409, 묶음을 풀면 빠진다",
        adopted.0 == 200
            && child.as_object().is_some_and(|m| !m.is_empty())
            && lp.0 == 409
            && lp.1["error"] == "link_cycle"
            && freed == (200, json!({"ok": true}))
            && !gone,
        (&adopted, &child, &lp, &freed),
    );

    let wrong = edit(local, json!({"op": "adopt", "id": one, "parent": client}));
    let nothing = edit(local, json!({"op": "adopt", "id": 99_999_999, "parent": client}));
    ck(c, "E32 프로젝트가 아니면 400, 없는 항목이면 404", wrong == err(400, "not_a_project") && nothing.0 == 404, (&wrong, &nothing));

    let memo = w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:move-note", "said_by": "user", "text": "옮길 노트", "items": [{"kind": "note", "title": "옮길 노트", "tags": ["메모"]}]}),
    )["items"][0]
        .clone();
    let moved = edit(local, json!({"op": "iset", "id": memo["id"], "version": memo["version"], "project_id": two_project}));
    let inside = edit(
        local,
        json!({"op": "note", "request_id": "a".repeat(32), "log": "구역에서 쓴 노트", "tags": ["메모"], "project_id": two_project}),
    );
    ck(
        c,
        "E34 노트를 프로젝트로 옮기고, 프로젝트 안에 새 노트를 만든다",
        moved.0 == 200
            && w.item(&memo["id"])["project_id"] == two_project
            && inside.0 == 200
            && w.item(&inside.1["item"]["id"])["project_id"] == two_project,
        (&moved, &inside),
    );

    let area =
        w.post("/project", json!({"actor": "user", "name": "화면 영역", "subkind": "area", "source_key": "edit:area"}))["project"]["id"]
            .clone();
    let added = edit(local, json!({"op": "add", "request_id": "b".repeat(32), "title": "영역 일", "areas": ["화면 영역"]}));
    let wrong = edit(local, json!({"op": "add", "request_id": "c".repeat(32), "title": "영역 일", "areas": ["없는 영역"]}));
    let area_ids: Vec<Value> = if added.0 == 200 {
        w.item(&added.1["item"]["id"])["areas"].as_array().unwrap().iter().map(|a| a["id"].clone()).collect()
    } else {
        Vec::new()
    };
    ck(
        c,
        "E35 더하기 칸이 영역을 실어 보내고, 모르는 영역은 409 와 이름\u{b7}후보를 받는다",
        added.0 == 200
            && area_ids == [area.clone()]
            && wrong.0 == 409
            && wrong.1["error"] == "unknown_area"
            && wrong.1["area"] == "없는 영역"
            && wrong.1["candidates"] == json!([]),
        (&added, &wrong),
    );
    let loose = w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:area-loose", "said_by": "user", "text": "영역 없는 일", "items": [{"kind": "task", "title": "영역 없는 일"}]}),
    )["items"][0]["id"]
        .clone();
    let on = edit(local, json!({"op": "area", "from": loose, "to": area}));
    let links: Vec<Value> = w.item(&loose)["areas"].as_array().unwrap().iter().map(|a| a["link_id"].clone()).collect();
    let off = edit(local, json!({"op": "unlink", "link": on.1["link"]}));
    let bad = edit(local, json!({"op": "area", "from": loose, "to": two_project}));
    ck(
        c,
        "E36 영역 단추는 한 번에 연결 하나를 잇고 떼며, 프로젝트로는 잇지 못한다",
        on.0 == 200
            && links == [on.1["link"].clone()]
            && off.0 == 200
            && w.item(&loose)["areas"] == json!([])
            && bad.0 == 400
            && bad.1["error"] == "invalid_link",
        (&on, &off, &bad),
    );

    // 기억 화면의 대체 연결. 제안에서 옛 지식 노트로 잇고, 다시 보내면 같은 연결이다(수락까지는 memory_accept_goes_as_owner)
    let lesson = |key: &str| {
        w.post("/remember", json!({"actor": "user", "source_key": key, "kind": "선호", "title": format!("대체 {key}")}))["items"][0]["id"]
            .clone()
    };
    let (newer, older) = (lesson("edit:sup-new"), lesson("edit:sup-old"));
    let sup = edit(local, json!({"op": "supersede", "from": newer, "to": older}));
    let again = edit(local, json!({"op": "supersede", "from": newer, "to": older}));
    ck(
        c,
        "E72 대체 연결은 제안에서 옛 기억으로 하나만 잇는다",
        sup.0 == 200
            && sup.1["link"].is_number()
            && again.1["link"] == sup.1["link"]
            && w.get("/memories")["items"].to_string().contains("\"supersedes\":[{"),
        (&sup, &again),
    );

    let person =
        w.post("/project", json!({"actor": "user", "name": "화면 사람", "subkind": "person", "source_key": "edit:person"}))["project"]["id"]
            .clone();
    let met = edit(local, json!({"op": "add", "request_id": "d".repeat(32), "title": "사람 일", "with": ["화면 사람"]}));
    let stranger = edit(local, json!({"op": "add", "request_id": "e".repeat(32), "title": "사람 일", "with": ["없는 사람"]}));
    let tied = edit(local, json!({"op": "with", "from": loose, "to": person}));
    let with_ids: Vec<Value> = w.item(&loose)["with"].as_array().unwrap().iter().map(|a| a["link_id"].clone()).collect();
    let untied = edit(local, json!({"op": "unlink", "link": tied.1["link"]}));
    let not_person = edit(local, json!({"op": "with", "from": loose, "to": area}));
    let met_with: Vec<Value> = if met.0 == 200 {
        w.item(&met.1["item"]["id"])["with"].as_array().unwrap().iter().map(|a| a["id"].clone()).collect()
    } else {
        Vec::new()
    };
    ck(
        c,
        "E67 더하기 칸이 사람을 실어 보내고 모르는 사람은 409 unknown_with 이며, 사람 단추는 사람에게만 잇고 뗀다",
        met.0 == 200
            && met_with == [person.clone()]
            && stranger.0 == 409
            && stranger.1["error"] == "unknown_with"
            && tied.0 == 200
            && with_ids == [tied.1["link"].clone()]
            && untied.0 == 200
            && w.item(&loose)["with"] == json!([])
            && not_person.0 == 400
            && not_person.1["error"] == "invalid_link",
        (&met, &stranger, &tied, &untied, &not_person),
    );

    let client = w.post("/project", json!({"actor": "user", "name": "화면 거래처", "subkind": "client", "source_key": "edit:client"}))["project"]
        ["id"]
        .clone();
    let v = w.item(&person)["version"].clone();
    let set_org = edit(local, json!({"op": "pset", "id": person, "version": v, "org": client.to_string()}));
    let props_on = w.item(&person)["props"].clone();
    let v = w.item(&person)["version"].clone();
    let cleared = edit(local, json!({"op": "pset", "id": person, "version": v, "org": ""}));
    let props_off = w.item(&person)["props"].clone();
    let v = w.item(&person)["version"].clone();
    let bad_org = edit(local, json!({"op": "pset", "id": person, "version": v, "org": "열"}));
    let memo = edit(local, json!({"op": "pset", "id": person, "version": v, "memo": "화요일 통화"}));
    let memo_on = w.item(&person)["props"].clone();
    ck(
        c,
        "E68 사람 페이지의 소속 고르기는 틀 칸 소속에 행 번호를 넣고, 빈 값은 칸을 빼며, 숫자 아닌 값은 400 이다. 메모는 틀 칸 메모다",
        set_org.0 == 200
            && props_on == json!({"소속": client})
            && cleared.0 == 200
            && props_off == json!({})
            && bad_org.0 == 400
            && memo.0 == 200
            && memo_on == json!({"메모": "화요일 통화"}),
        (&set_org, &props_on, &cleared, &props_off, &bad_org, &memo, &memo_on),
    );

    // 틀 항목 표(/types/items)의 칸 고치기. 사람 틀의 메모(글)와 소속(연결) 칸으로 본다
    let frame = w.item(&person)["type"].as_str().unwrap_or("").to_owned();
    let v = w.item(&person)["version"].clone();
    let cell_set = edit(local, json!({"op": "cell", "id": person, "version": v, "name": "메모", "value": "표에서 고침"}));
    let cell_stale = edit(local, json!({"op": "cell", "id": person, "version": v, "name": "메모", "value": "낡은 판"}));
    let v = w.item(&person)["version"].clone();
    let cell_wrong = edit(local, json!({"op": "cell", "id": person, "version": v, "name": "소속", "value": "숫자 아님"}));
    let cell_unknown = edit(local, json!({"op": "cell", "id": person, "version": v, "name": "없는 칸", "value": "x"}));
    let cell_kept = w.item(&person)["props"].clone();
    let table = send(local, "GET", &format!("/types/items?{}", engram_core::py::urlencode(&[("type", frame.as_str())])), None, &[], None);
    let table = table.1.as_str().unwrap_or("").to_owned();
    let cell_off = edit(local, json!({"op": "cell", "id": person, "version": v, "name": "메모", "value": ""}));
    ck(
        c,
        "E70 양식 표의 칸 고치기는 그 칸만 바꾸고, 낡은 판은 409 version_conflict, 틀에 안 맞는 값과 없는 칸은 invalid_props 로 거절되며, 빈 값은 칸을 뺀다. 표에는 그 항목 줄과 고친 값이 나온다",
        !frame.is_empty()
            && cell_set.0 == 200
            && cell_stale.0 == 409
            && cell_stale.1["error"] == "version_conflict"
            && cell_wrong.1["error"] == "invalid_props"
            && cell_unknown.1["error"] == "invalid_props"
            && cell_kept == json!({"메모": "표에서 고침"})
            && table.contains(&format!(r#"<tr data-id="{person}" data-version="{v}">"#))
            && table.contains(r#"data-was="표에서 고침""#)
            && cell_off.0 == 200
            && w.item(&person)["props"] == json!({}),
        (&cell_set, &cell_stale, &cell_wrong, &cell_unknown, &cell_kept, &frame),
    );

    w.who("botbox");
    let views: Vec<u16> = [
        json!({"op": "area", "from": one, "to": area}),
        json!({"op": "link", "from": one, "to": two}),
        json!({"op": "adopt", "id": home, "parent": client}),
    ]
    .into_iter()
    .map(|b| edit(tailnet, b).0)
    .collect();
    w.who("phone");
    let phone = edit(tailnet, json!({"op": "adopt", "id": home, "parent": client}));
    ck(c, "E33 봇이 도는 기기는 잇기\u{b7}묶기가 모두 403 이고, 사람 기기는 된다", views == [403; 3] && phone.0 == 200, (&views, &phone));
}

/// 다른 검사가 지나지 않는 동작들. 끝에서 31개 동작이 모두 200 으로 지나갔는지 로그로 센다.
fn other_ops(c: &mut Checks, w: &World, today: &str) {
    let local = w.local;
    share_ops(c, w);
    owner_cards(c, w);
    form_ops(c, w);
    w.http("PUT", "/type", json!({"actor": "user", "name": "운동", "kind": "note", "props": [{"name": "체중", "format": "text"}]}));
    let filled = edit(local, json!({"op": "fill", "request_id": rid(60), "type": "운동", "day": today, "name": "체중", "value": "60"}));
    let note = w.get(&format!("/daily?day={}&type={}", q(today), q("운동"))).get(0).cloned().unwrap_or(json!({}));
    ck(
        c,
        "E37 fill 은 그날 틀 노트의 칸을 채운다",
        filled.0 == 200 && filled.1["item"]["id"] == note["id"] && note["props"] == json!({"체중": "60"}),
        (&filled, &note),
    );
    types_ops(c, w);

    let made = w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:mlink", "said_by": "user", "text": "언급 잇기",
               "items": [{"kind": "note", "title": "잇기 대상 노트", "tags": ["메모"]},
                         {"kind": "note", "title": "잇기 부른 글", "tags": ["메모"], "body": "`잇기 대상 노트`\n오늘 잇기 대상 노트 를 봤다"}]}),
    )["items"]
        .clone();
    let (target, caller) = (made[0]["id"].clone(), made[1]["id"].clone());
    let listed = send(local, "GET", &format!("/unlinked?id={target}"), None, &[], None);
    let caller_s = caller.to_string();
    let linked = edit(local, json!({"op": "mlink", "id": caller, "version": 1, "mention": "잇기 대상 노트"}));
    let again = edit(local, json!({"op": "mlink", "id": caller, "version": 2, "mention": "잇기 대상 노트"}));
    let stale = edit(local, json!({"op": "mlink", "id": caller, "version": 1, "mention": "잇기 대상 노트"}));
    let short = edit(local, json!({"op": "mlink", "id": caller, "version": 2, "mention": "잇기"}));
    let after = w.item(&caller);
    let outs: Vec<Value> =
        w.get(&format!("/links?id={caller}"))["out"].as_array().unwrap().iter().map(|r| r["item"]["id"].clone()).collect();
    let left = send(local, "GET", &format!("/unlinked?id={target}"), None, &[], None);
    ck(
        c,
        "E69 링크 없는 언급 목록에 부른 글과 그 줄이 나오고, mlink 는 코드 밖 첫 언급만 [[이름]] 으로 바꿔 연결한다. \
         없는 언급은 409 no_mention, 낡은 판은 409 version_conflict, 2글자 이름은 400",
        listed.0 == 200
            && listed.1["items"]
                .as_array()
                .map(|a| a.iter().any(|r| r["id"] == caller_s.as_str() && r["ctx"] == "오늘 잇기 대상 노트 를 봤다"))
                == Some(true)
            && linked.0 == 200
            && after["body"] == "`잇기 대상 노트`\n오늘 [[잇기 대상 노트]] 를 봤다"
            && outs.contains(&target)
            && again == err(409, "no_mention")
            && stale == err(409, "version_conflict")
            && short == (400, json!({"error": "bad_request", "field": "mention"}))
            && left.1["items"] == json!([]),
        (&listed, &linked, &again, &stale, &short, &after["body"], &left),
    );

    w.post("/project", json!({"actor": "user", "name": "빠른 영역", "subkind": "area", "source_key": "edit:goarea"}));
    w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:go", "said_by": "user", "text": "빠른 열기",
               "items": [{"kind": "note", "title": "빠른열기 집 노트", "tags": ["빠른태그"], "project": "engram", "body": "# 빠른열기 집 노트\n\n본문 첫 줄\n둘째 줄"},
                         {"kind": "note", "title": "빠른열기 영역 노트", "tags": ["빠른태그", "다른태그"], "areas": ["빠른 영역"], "body": "영역 본문"}]}),
    );
    // 할 일은 노트보다 나중에 만든다. 그래도 노트 아래에 온다
    w.post("/capture", json!({"actor": "user", "source_key": "edit:go2", "said_by": "user", "text": "빠른 열기 둘", "items": [task("빠른열기 할 일", None, None)]}));
    let rows = |term: &str| {
        let got = send(local, "GET", &format!("/go?q={}", q(term)), None, &[], None).1["items"].clone();
        got.as_array()
            .map(|a| a.iter().map(|r| json!([r["title"], r["kind"], r["home"], r["line"]])).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let (named, narrowed, both, part) = (rows("빠른열기"), rows("#빠른태그 영역"), rows("#빠른태그 #다른태그"), rows("#빠른"));
    let area_note = json!(["빠른열기 영역 노트", "note", "빠른 영역", "영역 본문"]);
    ck(
        c,
        "E73 빠른 열기의 줄: 종류, 사는 곳(프로젝트, 없으면 영역), 본문 한 줄(제목 줄 다음). 노트가 할 일보다 위다. \
         #태그 는 그 태그의 노트만(말을 더하면 그 안에서), 말이 없으면 이름이 맞는 태그 줄이 먼저다",
        named.len() == 3
            && named[..2].contains(&json!(["빠른열기 집 노트", "note", "engram", "본문 첫 줄"]))
            && named[..2].contains(&area_note)
            && named[2] == json!(["빠른열기 할 일", "task", "", ""])
            && narrowed == [json!(["빠른열기 영역 노트", "note", "", "영역 본문"])]
            && both == [json!(["#다른태그", "tag", "노트 1", ""]), json!(["빠른열기 영역 노트", "note", "", "영역 본문"])]
            && part == [json!(["#빠른태그", "tag", "노트 2", ""])],
        (&named, &narrowed, &both, &part),
    );

    // 최근 연 항목: 화면이 열릴 때 보내는 /seen 이 번호를 서버 설정에 올리고, 빠른 열기(/go)가 어느 기기에서나 같은 줄을 읽는다
    let found = send(local, "GET", &format!("/go?q={}", q("빠른열기")), None, &[], None).1["items"].clone();
    let href = |title: &str| {
        found
            .as_array()
            .and_then(|a| a.iter().find(|r| r["title"] == title))
            .map_or(String::new(), |r| r["href"].as_str().unwrap_or("").to_owned())
    };
    let (home_note, area_note, todo) = (href("빠른열기 집 노트"), href("빠른열기 영역 노트"), href("빠른열기 할 일"));
    let seen = |port: u16, page: &str, how: Option<&str>| {
        send(port, "GET", &format!("/seen?p={}", q(page)), None, &[("X-Engram-Seen", how)], None).0
    };
    let recent = |port: u16| send(port, "GET", "/go", None, &[], None).1["recent"].clone();
    let before = recent(local);
    let mut codes = vec![seen(local, &home_note, Some("load")), seen(w.tailnet, &todo, Some("back"))];
    // 안 올라가는 것: 머리 없는 요청, 항목이 아닌 화면, 없는 번호, 보기만 되는 기기(botbox)
    codes.extend([seen(local, &area_note, None), seen(local, "/notes", Some("load")), seen(local, "/item/999999999", Some("load"))]);
    w.who("botbox");
    codes.push(seen(w.tailnet, &area_note, Some("load")));
    w.who("phone");
    let (at_mac, at_phone, kept) = (recent(local), recent(w.tailnet), w.get("/prefs")["recent"].clone());
    let num = |h: &str| h.rsplit('/').next().and_then(|n| n.parse::<i64>().ok());
    ck(
        c,
        "E74 최근 연 항목은 고칠 수 있는 기기가 연 것만 서버 설정에 번호로 쌓이고, 빠른 열기는 맥과 폰에서 같은 줄을 읽는다",
        before == json!([])
            && codes == [204; 6]
            && at_mac
                == json!([{"href": todo, "title": "빠른열기 할 일", "kind": "task"}, {"href": home_note, "title": "빠른열기 집 노트", "kind": "note"}])
            && at_phone == at_mac
            && kept == json!([num(&todo), num(&home_note)]),
        (&before, &codes, &at_mac, &at_phone, &kept),
    );

    let saved = edit(local, json!({"op": "order", "name": "nav", "keys": ["/tasks", "/projects"]}));
    let prefs = w.get("/prefs");
    ck(
        c,
        "E38 order 는 끌어서 정한 순서를 저장한다",
        saved == (200, json!({"ok": true})) && prefs["nav"] == json!(["/tasks", "/projects"]),
        (&saved, &prefs),
    );

    let tabs = edit(local, json!({"op": "order", "name": "tabs", "keys": ["/inbox", "/notes", "/tasks", "/"]}));
    let page = send(local, "GET", "/tabs", None, &[], None).1.as_str().unwrap_or("").to_owned();
    let bar = page.split_once(r#"<div class="tabs""#).map_or("", |x| x.1).split_once("<details").map_or("", |x| x.0).to_owned();
    let hrefs: Vec<&str> = bar.split(r#"<a href=""#).skip(1).filter_map(|x| x.split('"').next()).collect();
    let back = edit(local, json!({"op": "order", "name": "tabs", "keys": []}));
    ck(
        c,
        "E63 order 의 이름 tabs 는 폰 아래 탭 네 자리를 저장하고 화면의 탭 막대가 그 차례로 그려진다. 빈 목록은 기본 탭이다",
        tabs == (200, json!({"ok": true}))
            && hrefs == ["/inbox", "/notes", "/tasks", "/"]
            && back.0 == 200
            && w.get("/prefs")["tabs"] == json!([]),
        (&tabs, &hrefs, &back),
    );

    // AI 담당: 러너가 채울 공식 모델 목록을 넣고 화면에서 자리 하나를 고른다
    w.admin(
        "insert into agent.models (engine, slug, title, efforts) values ('claude', 'claude-opus-5-5', 'Opus 5.5', '{low,medium,high}')",
    );
    let set = edit(
        local,
        json!({"op": "ai", "module": "manuscript", "engine": "claude", "model": "claude-opus-5-5", "effort": "high", "fallback": true, "month_cap_usd": 0, "labels": []}),
    );
    let seat = w.get("/agent/assign").as_array().unwrap().iter().find(|r| r["module"] == "manuscript").cloned().unwrap_or(json!({}));
    let unknown = edit(local, json!({"op": "ai", "module": "manuscript", "engine": "claude", "model": "claude-nope"}));
    let no_cap = edit(local, json!({"op": "ai", "module": "manuscript", "engine": "claude", "fallback": true}));
    let ai_page = send(local, "GET", "/ai", None, &[], None).1.as_str().unwrap_or("").to_owned();
    let off = edit(local, json!({"op": "ai", "module": "manuscript", "engine": "off"}));
    let after = w.get("/agent/assign").as_array().unwrap().iter().find(|r| r["module"] == "manuscript").cloned().unwrap_or(json!({}));
    ck(
        c,
        "E64 ai 는 자리 하나의 담당, 모델, effort, 폴백, 한도를 저장하고, 목록에 없는 모델과 한도 없는 폴백은 거절한다. /ai 가 저장한 값을 고른 채 그린다",
        set.0 == 200
            && set.1["assign"]["model"] == "claude-opus-5-5"
            && seat["engine"] == "claude"
            && seat["effort"] == "high"
            && seat["fallback"] == true
            && seat["month_cap_usd"] == 0
            && seat["updated_by"] == "user"
            && unknown.0 == 400
            && unknown.1["error"] == "unknown_model"
            && no_cap.0 == 400
            && ai_page.contains(r#"<option value="claude-opus-5-5" selected>Opus 5.5</option>"#)
            && ai_page.contains(r#"<option value="high" selected>추론 강도 높음</option>"#)
            && off.0 == 200
            && after["engine"] == "off"
            && after["model"].is_null(),
        (&set, &seat, &unknown, &no_cap, &off, &after),
    );

    // AI 리포트: 실행기가 남긴 오늘 리포트가 대시보드 카드에 접혀 보이고, 「읽음」이 안 읽은 것을 모두 닫는다
    w.admin(
        "select agent.report_put('daily', (now() at time zone core.tz())::date - 1, '어제 리포트', 'claude', null, null), \
                agent.report_put('daily', (now() at time zone core.tz())::date, '오늘 [[#1|첫 항목]]', 'claude', null, null)",
    );
    let newest = w.get("/agent/reports?limit=1")["items"][0]["id"].as_i64().unwrap_or(0);
    let home = send(local, "GET", "/", None, &[], None).1.as_str().unwrap_or("").to_owned();
    let read = edit(local, json!({"op": "rread", "report": newest}));
    let reps = w.get("/agent/reports");
    let home_after = send(local, "GET", "/", None, &[], None).1.as_str().unwrap_or("").to_owned();
    ck(
        c,
        "E65 rread 는 대시보드 AI 리포트를 읽음으로 바꾸고 앞의 안 읽은 리포트도 닫는다. 카드는 오늘 리포트를 접어 그린다",
        home.contains(&format!(r#"<button type="button" class="rread" data-id="{newest}">읽음</button>"#))
            && home.contains("안 읽음 2")
            && home.contains(r#"<a href="/item/1">첫 항목</a>"#)
            && read.0 == 200
            && reps["unread"] == 0
            && reps["items"][0]["read_by"] == "user"
            && !home_after.contains("class=\"rread\"")
            && home_after.contains(r#"<span class="dim">읽음</span>"#),
        (&read, &reps),
    );

    // 「맡기기」: 원고 자리에 실행기가 맡을 담당이 있을 때만 일을 받는다. 같은 일을 두 번 눌러도 하나다
    let none = edit(local, json!({"op": "aijob", "scene": 1}));
    edit(local, json!({"op": "ai", "module": "manuscript", "engine": "claude"}));
    let asked = edit(local, json!({"op": "aijob", "scene": 1}));
    let again = edit(local, json!({"op": "aijob", "scene": 1}));
    let polish = edit(local, json!({"op": "aijob", "scene": 1, "job": "polish"}));
    let wrong = edit(local, json!({"op": "aijob", "scene": 1, "job": "write"}));
    let jobs = w.get("/agent/jobs?module=manuscript&target=1");
    edit(local, json!({"op": "ai", "module": "manuscript", "engine": "off"}));
    ck(
        c,
        "E66 aijob 은 원고 글 하나에 고른 일(없으면 일관성 검사)을 담당에게 맡긴다(소유자 이름표). 담당이 없으면 거절하고, 같은 일은 하나만 기다린다",
        none.0 == 409
            && none.1["error"] == "no_worker"
            && asked.0 == 200
            && again.0 == 200
            && polish.0 == 200
            && wrong.0 == 400
            && jobs.as_array().map(Vec::len) == Some(2)
            && jobs[0]["kind"] == "polish"
            && jobs[1]["state"] == "queued"
            && jobs[1]["kind"] == "check"
            && jobs[1]["asked_by"] == "user",
        (&none, &asked, &again, &polish, &wrong, &jobs),
    );

    let made = w.post(
        "/work/add",
        json!({"actor": "mybot", "session": "s1", "project": "engram", "source_key": "edit:work", "text": "일 둘", "items": [{"title": "앞 일"}, {"title": "뒤 일"}]}),
    )["items"]
        .clone();
    let (first, later) = (made[0]["id"].clone(), made[1]["id"].clone());
    let dep = edit(local, json!({"op": "dep", "from": later, "to": first}));
    let kinds: Vec<Value> =
        w.get(&format!("/links?id={later}"))["out"].as_array().unwrap().iter().map(|r| json!([r["item"]["id"], r["kind"]])).collect();
    let held = w.post("/work/claim", json!({"actor": "mybot", "session": "s1", "id": first}))["item"].clone();
    let freed = edit(local, json!({"op": "unlock", "id": first}));
    let after = w.get(&format!("/work?id={first}"));
    ck(
        c,
        "E39 dep 는 뒤 일에서 앞 일로 선후를 잇고, unlock 은 봇이 잡은 일을 주인이 내려놓는다",
        dep.0 == 200
            && kinds.contains(&json!([first, "depends_on"]))
            && held["assignee"] == "mybot"
            && freed == (200, json!({"ok": true}))
            && after["assignee"].is_null(),
        (&dep, &kinds, &held, &freed, &after),
    );

    // 봇이 한 일 화면 「오케스트레이터 연결」: 연결 API 는 owner 범위라 화면이 소유자 토큰 파일(token_dir/<owner_actor>)을 싣는다
    let raw = format!("egt_{}", "4d".repeat(32));
    let sha: String = Sha256::digest(raw.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    w.admin(&format!("select auth.token_new('user', array['owner']::text[], 30, '시험', '{sha}', 'user')"));
    std::fs::create_dir_all(w.work.join("tokens")).unwrap();
    std::fs::write(w.work.join("tokens").join("user"), format!("{raw}\n")).unwrap();
    let door_on = || w.admin("select core.module_switch('rondo') ->> 'on'");
    let bots = || send(local, "GET", "/bots", None, &[], None).1.as_str().unwrap_or("").to_owned();
    // 론도가 읽는 기억: 론도 태그를 단 확인된 기억은 접기에 보이고, 민감 태그가 붙은 것은 빠진다(론도 토큰의 /memories 와 같은 목록).
    // 토큰 없이 남긴 기억은 제안(확인필요)이라 그 태그를 떼어 확인된 기억으로 만든다
    let remember = |key: &str, title: &str| {
        w.post("/remember", json!({"actor": "user", "source_key": key, "kind": "사실", "title": title}))["items"][0]["id"].clone()
    };
    let (shown, secret) = (remember("edit:rondo-mem", "론도에 줄 기억"), remember("edit:rondo-secret", "론도 민감 기억"));
    w.admin(&format!(
        "select set_config('engram.owner', 'on', true); \
         update core.items set tags = array_remove(tags, '확인필요') || array['론도'] where id in ({shown}, {secret}); \
         update core.items set tags = tags || array['민감'] where id = {secret} returning 1"
    ));
    let opened = edit(local, json!({"op": "door", "on": true}));
    let was_on = door_on();
    let page_on = bots();
    let shut = edit(local, json!({"op": "door", "on": false}));
    let page_off = bots();
    let bad_on = edit(local, json!({"op": "door", "on": "yes"}));
    let card = |p: &str, on: bool| p.contains(r#"id="rondo-door""#) && p.contains(&format!(r#"role="switch" aria-checked="{on}""#));
    let mems = |p: &str| {
        p.contains(r#"<details id="rondo-mems"><summary>오케스트레이터가 읽는 기억 1</summary>"#)
            && p.contains(&format!(r#"href="/item/{shown}""#))
            && p.contains("론도에 줄 기억")
            && !p.contains("론도 민감 기억")
    };
    ck(
        c,
        "E39b door 는 오케스트레이터 연결을 켜고 끄고(봇이 한 일 화면 카드가 따라 바뀐다), on 이 참이나 거짓이 아니면 400. 오케스트레이터가 읽는 기억은 꺼져도 보이고 민감 태그는 빠진다",
        opened == (200, json!({"ok": true}))
            && was_on == "true"
            && card(&page_on, true)
            && shut == (200, json!({"ok": true}))
            && door_on() == "false"
            && card(&page_off, false)
            && mems(&page_on)
            && mems(&page_off)
            && bad_on.0 == 400,
        (&opened, &was_on, &shut, &bad_on, card(&page_on, true), card(&page_off, false), mems(&page_on), mems(&page_off)),
    );

    // 봇이 한 일 화면 「PM 연결」: 론도와 따로 켜고 꺼진다
    let pm_on = || w.admin("select core.module_switch('pm') ->> 'on'");
    let card = |p: &str, on: bool| p.contains(r#"id="pm-door""#) && p.contains(&format!(r#"aria-checked="{on}" aria-label="PM 연결""#));
    let first = bots();
    let opened = edit(local, json!({"op": "pm_door", "on": true}));
    let (was_on, page_on, other) = (pm_on(), bots(), door_on());
    let shut = edit(local, json!({"op": "pm_door", "on": false}));
    ck(
        c,
        "E39d pm_door 는 PM 연결을 켜고 끄고(봇이 한 일 화면 카드가 따라 바뀐다), 오케스트레이터 연결은 그대로다",
        card(&first, false)
            && opened == (200, json!({"ok": true}))
            && was_on == "true"
            && card(&page_on, true)
            && other == "false"
            && shut == (200, json!({"ok": true}))
            && pm_on() == "false",
        (&opened, &was_on, &other, &shut, card(&first, false), card(&page_on, true)),
    );

    // 봇 묶음: 봇이 한 일 화면은 봇마다 그날 묶음을 접어 두고, 묶음 화면의 「묶음 되돌리기」가 주인 이름표로 통째로 되돌린다
    let made = w.post(
        "/capture",
        json!({"actor": "other", "source_key": "edit:sets", "said_by": "user", "text": "묶음", "items": [{"kind": "task", "title": "묶음 할 일"}]}),
    )["items"][0]["id"]
        .clone();
    let set = w.get("/sets?actor=other&days=1")["rows"][0]["id"].clone();
    let folded = bots();
    let set_page = send(local, "GET", &format!("/sets/{set}"), None, &[], None);
    let undone = edit(local, json!({"op": "set_revert", "set_id": set}));
    let stopped = w.item(&made)["status"].clone();
    let after = send(local, "GET", &format!("/sets/{set}"), None, &[], None).1.as_str().unwrap_or("").to_owned();
    let twice = edit(local, json!({"op": "set_revert", "set_id": set}));
    let nowhere = send(local, "GET", "/sets/99999999", None, &[], None).0;
    let shown = set_page.1.as_str().unwrap_or("");
    ck(
        c,
        "E39c set_revert 는 봇 묶음을 주인 이름표로 되돌리고(만든 할 일은 cancelled), 두 번째는 409 set_reverted, 화면은 봇마다 묶음을 접고 없는 묶음은 404",
        set.is_i64()
            && folded.contains(r#"<details class="fold sets">"#)
            && folded.contains(&format!(r#"href="/sets/{set}""#))
            && set_page.0 == 200
            && shown.contains(&format!(r#"data-set="{set}""#))
            && shown.contains("묶음 할 일")
            && undone == (200, json!({"ok": true}))
            && stopped == "cancelled"
            && after.contains("되돌림")
            && !after.contains("data-set=")
            && twice.0 == 409
            && twice.1["error"] == "set_reverted"
            && nowhere == 404,
        (&set, &set_page.0, &undone, &stopped, &twice, nowhere),
    );

    let tagged = w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:tags", "said_by": "user", "text": "태그", "items": [{"kind": "note", "title": "태그 노트", "tags": ["옛 이름"]}]}),
    )["items"][0]["id"]
        .clone();
    let rename = json!({"op": "tags", "tag_op": "rename", "names": ["옛 이름"], "target": "새 이름"});
    let preview = edit(local, rename.clone());
    let kept = w.item(&tagged)["tags"].clone();
    let applied = edit(local, common::with(&rename, json!({"apply": true})));
    let renamed = w.item(&tagged)["tags"].clone();
    let undone = edit(local, json!({"op": "tags-undo", "op_id": applied.1.get("op_id").cloned().unwrap_or(json!(0))}));
    ck(
        c,
        "E40 tags 는 apply 없으면 미리 보기만 하고, apply 면 바꾸며, tags-undo 가 되돌린다",
        preview.0 == 200
            && preview.1["applied"] == false
            && kept == json!(["옛 이름"])
            && applied.0 == 200
            && applied.1["applied"] == true
            && renamed == json!(["새 이름"])
            && undone.0 == 200
            && w.item(&tagged)["tags"] == json!(["옛 이름"]),
        (&preview, &applied, &renamed, &undone),
    );

    let wiped = |title: &str, key: &str| {
        w.post("/capture", json!({"actor": "user", "source_key": key, "said_by": "user", "text": title, "items": [{"kind": "note", "title": title, "tags": ["메모"]}]}))["items"][0].clone()
    };
    let (gone, old) = (wiped("지울 노트", "edit:purge"), wiped("기록 지울 노트", "edit:clear"));
    w.http(
        "PUT",
        "/item",
        json!({"actor": "user", "id": old["id"], "expected_version": old["version"], "changes": {"title": "기록 지울 노트 둘"}}),
    );
    w.http("POST", "/purge-switch", json!({"actor": "user", "open": true}));
    let looked = edit(local, json!({"op": "purge", "id": gone["id"]}));
    let stays = http::call(w.api, "GET", &format!("/item?id={}", gone["id"]), None).0;
    let purged = edit(local, json!({"op": "purge", "id": gone["id"], "apply": true}));
    let left = http::call(w.api, "GET", &format!("/item?id={}", gone["id"]), None).0;
    ck(
        c,
        "E41 purge 는 apply 없으면 미리 보기만 하고, apply 면 항목을 지운다",
        looked.0 == 200 && looked.1["applied"] == false && stays == 200 && purged.0 == 200 && purged.1["applied"] == true && left == 404,
        (&looked, stays, &purged, left),
    );

    let history = || w.get(&format!("/changes?id={}&limit=20", old["id"]));
    let before = history();
    let looked = edit(local, json!({"op": "clear", "id": old["id"]}));
    let stays = history();
    let cleared = edit(local, json!({"op": "clear", "id": old["id"], "apply": true}));
    let left = history();
    let has_title = |rows: &Value| -> Vec<bool> { rows.as_array().unwrap().iter().map(|r| r["changes"].get("title").is_some()).collect() };
    ck(
        c,
        "E42 clear 는 apply 없으면 미리 보기만 하고, apply 면 변경 기록의 내용을 덜어 내며 지금 값은 그대로다",
        looked.0 == 200
            && looked.1["applied"] == false
            && stays == before
            && before != left
            && cleared.0 == 200
            && cleared.1["applied"] == true
            && cleared.1["counts"]["trimmed"] == 2
            && has_title(&before) == [true, true]
            && has_title(&left) == [false, false]
            && w.item(&old["id"])["title"] == "기록 지울 노트 둘",
        (&before, &looked, &cleared, &left),
    );

    let guarded = w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:peer", "said_by": "user", "text": "손님 주소", "items": [{"kind": "task", "title": "손님 주소 볼 일"}]}),
    )["items"][0]
        .clone();
    let weekly = edit(
        local,
        json!({"op": "event", "request_id": rid(60), "title": "화면 반복 일정", "day": FAR_DAY, "starts_at": "10:00", "ends_at": "11:00", "repeat": "매주 | 4번"}),
    );
    let rep = if weekly.0 == 200 { weekly.1["item"]["id"].clone() } else { json!(0) };
    let (second, third) = ("2030-01-09", "2030-01-16");
    let rule0 = w.item(&rep)["repeat"].clone();
    let skipped = edit(local, json!({"op": "skip", "id": rep, "day": second}));
    let rule1 = w.item(&rep)["repeat"].clone();
    let early = edit(local, json!({"op": "skip", "id": rep, "day": "2030-01-01"}));
    let back = edit(local, json!({"op": "unskip", "id": rep, "day": second}));
    let rule2 = w.item(&rep)["repeat"].clone();
    let apart = edit(local, json!({"op": "detach", "id": rep, "request_id": rid(61), "day": third}));
    let copy = if apart.0 == 200 { w.item(&apart.1["item"]["id"]) } else { json!({}) };
    ck(
        c,
        "E46 skip 은 반복 일정의 그 날을 빼고 unskip 이 되살리며, detach 는 그 회차와 같은 한 번짜리 일정을 만든다",
        weekly.0 == 200
            && rule0 == json!({"every": "week", "count": 4})
            && skipped.0 == 200
            && rule1 == json!({"every": "week", "count": 4, "skip": [second]})
            && early.0 == 400
            && back.0 == 200
            && rule2 == rule0
            && apart.0 == 200
            && copy["id"] != rep
            && [&copy["kind"], &copy["title"], &copy["day"], &copy["starts_at"], &copy["ends_at"], &copy["repeat"]]
                == [&json!("event"), &json!("화면 반복 일정"), &json!(third), &json!("10:00:00"), &json!("11:00:00"), &Value::Null],
        (&weekly, &rule0, &skipped, &rule1, &early, &back, &rule2, &apart, &copy),
    );

    let chore = edit(local, json!({"op": "add", "request_id": rid(62), "title": "화면 일정에 딸린 할 일", "day": second}));
    let chore_id = if chore.0 == 200 { chore.1["item"]["id"].clone() } else { json!(0) };
    let tied = edit(local, json!({"op": "attach", "from": chore_id, "to": rep}));
    let ties: Vec<Value> =
        w.get(&format!("/links?id={chore_id}"))["out"].as_array().unwrap().iter().map(|r| json!([r["item"]["id"], r["kind"]])).collect();
    let chore_now = w.item(&chore_id);
    ck(
        c,
        "E47 attach 는 달력에서 만든 할 일을 그 일정에 잇고, 할 일은 자기 날짜를 그대로 가진다",
        chore.0 == 200
            && tied.0 == 200
            && ties == [json!([rep, "related"])]
            && [&chore_now["kind"], &chore_now["day"]] == [&json!("task"), &json!(second)],
        (&chore, &tied, &ties, &chore_now),
    );

    // 원고 화면(/write)의 동작 넷. 틀을 올리고 /write 의 「원고 만들기」(pnew + type)로 원고를 만든 뒤 화면으로 장면을 더하고, 칸을 고치고, 옮기고, 제안한다
    w.post("/ms/init", json!({"actor": "user"}));
    let made_book = edit(local, json!({"op": "pnew", "request_id": rid(69), "pname": "화면 원고", "type": "원고"}));
    let book = made_book.1["item"]["id"].clone();
    let one = edit(
        local,
        json!({"op": "ms-add", "request_id": rid(70), "parent": book, "title": "화면 장면 하나", "role": "scene", "synopsis": "처음"}),
    );
    let again = edit(
        local,
        json!({"op": "ms-add", "request_id": rid(70), "parent": book, "title": "화면 장면 하나", "role": "scene", "synopsis": "처음"}),
    );
    let two = edit(local, json!({"op": "ms-add", "request_id": rid(71), "parent": book, "title": "화면 장면 둘"}));
    let (first, second) = (one.1["item"]["id"].clone(), two.1["item"]["id"].clone());
    let made = w.item(&first);
    let set = edit(
        local,
        json!({"op": "ms-set", "id": first, "version": made["version"], "label": "파랑", "target_words": "800", "synopsis": "", "body": "화면에서 쓴 본문"}),
    );
    let after = w.item(&first);
    let moved = edit(local, json!({"op": "ms-move", "id": second, "parent": book, "before": first}));
    let order: Vec<Value> = w.get(&format!("/ms/children?id={book}"))["items"]
        .as_array()
        .map_or(Vec::new(), |rows| rows.iter().map(|r| r["id"].clone()).collect());
    let proposed =
        edit(local, json!({"op": "ms-propose", "id": first, "version": after["version"], "text": "봇이 고친 본문", "note": "다듬기"}));
    let stale = edit(local, json!({"op": "ms-propose", "id": first, "version": made["version"], "text": "낡은 판의 제안"}));
    let long =
        edit(local, json!({"op": "ms-propose", "id": first, "version": after["version"], "field": "synopsis", "text": "가".repeat(2001)}));
    let still = w.item(&first);
    let plain = edit(local, json!({"op": "ms-set", "id": guarded["id"], "version": guarded["version"], "title": "원고 글이 아닌 것"}));
    let (page_code, page) = send(local, "GET", &format!("/write/{book}?at={first}"), None, &[], None);
    let page = page.as_str().unwrap_or("").to_owned();
    ck(
        c,
        "E48 ms-add 가 장면을 더하고(같은 요청은 한 번만), ms-set 이 본문과 틀 칸을 고치며 다른 칸은 두고, ms-move 가 차례를 바꾸고, \
         ms-propose 는 본문을 두고 제안만 남긴다. 낡은 판은 409, 긴 줄거리 제안과 원고 글이 아닌 것은 400 이고 /write 가 그 장면을 그린다",
        one.0 == 200
            && again.0 == 200
            && again.1["item"]["id"] == first
            && again.1["replayed"] == true
            && made["props"] == json!({"role": "scene", "synopsis": "처음"})
            && set.0 == 200
            && after["props"] == json!({"role": "scene", "label": "파랑", "target_words": 800})
            && after["body"] == "화면에서 쓴 본문"
            && moved.0 == 200
            && order == [second.clone(), first.clone()]
            && proposed.0 == 200
            && proposed.1["proposal"]["status"] == "open"
            && stale.0 == 409
            && stale.1["error"] == "version_conflict"
            && long == (400, json!({"error": "bad_request", "field": "text"}))
            && still["body"] == "화면에서 쓴 본문"
            && still["version"] == after["version"]
            && plain == err(400, "not_a_note")
            && page_code == 200
            && page.contains(r#"data-op="ms-set""#)
            && page.contains("화면에서 쓴 본문")
            && page.contains("다듬기"),
        (&one, &again, &made, &set, &after, &moved, &order, &proposed, &stale, &long, &plain, page_code),
    );

    // 비교 화면의 넣기와 거절. 봇(mybot)이 올린 제안을 화면(owner_actor)이 고른 조각만 넣는다
    let lines = edit(local, json!({"op": "ms-set", "id": first, "version": after["version"], "body": "첫 줄\n둘째 줄\n셋째 줄"}));
    let (v, old) = (lines.1["item"]["version"].clone(), proposed.1["proposal"]["id"].clone());
    let snaps = |id: &Value| w.get(&format!("/ms/snapshots?id={id}"));
    // 앞의 제안은 글이 바뀌기 전의 판을 읽었다. 화면이 지금 판을 보내도, 제안이 읽은 판을 보내도 넣지 않는다
    let late = edit(local, json!({"op": "ms-accept", "id": first, "version": v, "proposal": old, "pieces": [1]}));
    let early = edit(local, json!({"op": "ms-accept", "id": first, "version": after["version"], "proposal": old, "pieces": [1]}));
    let kept = (w.item(&first), snaps(&first));
    let (stale_code, stale_page) = send(local, "GET", &format!("/write/{book}?at={first}&compare={old}"), None, &[], None);
    let stale_page = stale_page.as_str().unwrap_or("").to_owned();
    let no = edit(local, json!({"op": "ms-reject", "id": first, "proposal": old}));
    let bot = w.post(
        "/ms/proposal",
        json!({"actor": "mybot", "id": first, "expected_version": v, "text": "첫 줄 고침\n둘째 줄\n셋째 줄\n넷째 줄", "note": "다듬기"}),
    )["id"]
        .clone();
    let (cmp_code, cmp) = send(local, "GET", &format!("/write/{book}?at={first}&compare={bot}"), None, &[], None);
    let cmp = cmp.as_str().unwrap_or("").to_owned();
    let elsewhere = send(local, "GET", &format!("/write/{book}?at={second}&compare={bot}"), None, &[], None).0;
    let none = edit(local, json!({"op": "ms-accept", "id": first, "version": v, "proposal": bot, "pieces": []}));
    let unpicked = edit(local, json!({"op": "ms-accept", "id": first, "version": v, "proposal": bot}));
    let put = edit(local, json!({"op": "ms-accept", "id": first, "version": v, "proposal": bot, "pieces": [2]}));
    let (now, trail) = (w.item(&first), snaps(&first));
    let twice = edit(local, json!({"op": "ms-accept", "id": first, "version": now["version"], "proposal": bot, "pieces": [1]}));
    ck(
        c,
        "E49 ms-accept 는 낡은 판이면 409 로 아무것도 넣지 않고(본문, 스냅샷 그대로, 비교 화면은 넣기 없이 까닭을 보인다), 고른 조각만 넣으며 \
         넣기 전 글을 스냅샷으로 먼저 남긴다. 스냅샷 이름표에 제안한 봇이, 변경 기록에 넣은 쪽이 남는다. 조각을 고르지 않은 넣기는 400, \
         닫힌 제안은 409 이고 ms-reject 는 본문을 두고 제안만 닫는다",
        lines.0 == 200
            && late.0 == 409
            && late.1["error"] == "version_conflict"
            && late.1["item"]["version"] == v
            && early.0 == 409
            && early.1["error"] == "version_conflict"
            && kept.0["body"] == "첫 줄\n둘째 줄\n셋째 줄"
            && kept.0["version"] == v
            && kept.1 == json!([])
            && stale_code == 200
            && stale_page.contains(r#"class="cwarn" role="alert""#)
            && !stale_page.contains(r#"class="cin pri""#)
            && no.0 == 200
            && no.1["proposal"]["status"] == "rejected"
            && no.1["proposal"]["decided_by"] == "user"
            && cmp_code == 200
            && cmp.contains(r#"<section class="wcmp comparing""#)
            && cmp.contains(r#"data-n="2""#)
            && cmp.contains("제안한 사람 mybot")
            && elsewhere == 404
            && none == (400, json!({"error": "bad_request", "field": "pieces"}))
            && unpicked == (400, json!({"error": "bad_request", "field": "pieces"}))
            && put.0 == 200
            && put.1["item"]["body"] == "첫 줄\n둘째 줄\n셋째 줄\n넷째 줄"
            && put.1["proposal"]["status"] == "accepted"
            && put.1["proposal"]["actor"] == "mybot"
            && put.1["proposal"]["decided_by"] == "user"
            && put.1["proposal"]["snapshot_id"] == put.1["snapshot"]["id"]
            && trail.as_array().is_some_and(|a| a.len() == 1)
            && trail[0]["id"] == put.1["snapshot"]["id"]
            && trail[0]["actor"] == "user"
            && trail[0]["item_version"] == v
            && trail[0]["label"] == json!(format!("제안 #{bot}(mybot) 적용 전"))
            && w.get(&format!("/ms/snapshot?id={}", trail[0]["id"]))["body"] == "첫 줄\n둘째 줄\n셋째 줄"
            && w.top_actor(&first) == "user"
            && twice == err(409, "proposal_closed"),
        (&late, &early, &no, &none, &put, &trail, &twice, cmp_code, stale_code, elsewhere),
    );

    // 스냅샷 칸. 지금 글을 저장하고, 고친 뒤 그 스냅샷으로 되돌린다. 되돌리기 전 글은 API 가 스냅샷으로 먼저 남긴다
    let kept = edit(local, json!({"op": "ms-snap", "id": first, "note": "퇴고 전"}));
    let bare = edit(local, json!({"op": "ms-snap", "id": first}));
    let sid = kept.1["snapshot"]["id"].clone();
    let rewrote = edit(local, json!({"op": "ms-set", "id": first, "version": now["version"], "body": "다시 쓴 본문"}));
    let nv = rewrote.1["item"]["version"].clone();
    let (snap_code, snap_page) = send(local, "GET", &format!("/write/{book}?at={first}&view=text&snap={sid}"), None, &[], None);
    let snap_page = snap_page.as_str().unwrap_or("").to_owned();
    let other_scene = send(local, "GET", &format!("/write/{book}?at={second}&snap={sid}"), None, &[], None).0;
    let old_version = edit(local, json!({"op": "ms-restore", "id": first, "version": now["version"], "snapshot": sid}));
    let before_back = (w.item(&first), snaps(&first));
    let back = edit(local, json!({"op": "ms-restore", "id": first, "version": nv, "snapshot": sid}));
    let (restored, after_back) = (w.item(&first), snaps(&first));
    let noop = edit(local, json!({"op": "ms-restore", "id": first, "version": restored["version"], "snapshot": sid}));
    let unknown = edit(local, json!({"op": "ms-restore", "id": first, "version": restored["version"], "snapshot": 999_999_999}));
    let not_ms = edit(local, json!({"op": "ms-snap", "id": guarded["id"]}));
    ck(
        c,
        "E53 ms-snap 은 본문을 두고 스냅샷만 남긴다(이름은 없어도 된다). /write 의 snap 이 그 스냅샷과 지금 글을 비교해 그리고 다른 글에서는 404 다. \
         ms-restore 는 낡은 버전이면 409 로 아무것도 바꾸지 않고, 맞으면 지금 글을 스냅샷으로 먼저 남긴 뒤 본문을 되돌린다. \
         이미 같은 글은 그대로 두고, 없는 스냅샷은 404, 원고 글이 아닌 것은 400 이다",
        kept.0 == 200
            && kept.1["snapshot"]["label"] == "퇴고 전"
            && kept.1["snapshot"]["actor"] == "user"
            && bare.0 == 200
            && bare.1["snapshot"]["label"] == ""
            && rewrote.0 == 200
            && snap_code == 200
            && snap_page.contains(r#"<section class="wcmp snap""#)
            && snap_page.contains(&format!(r#"data-snapshot="{sid}""#))
            && snap_page.contains(r#"class="crest""#)
            && snap_page.contains("다시 쓴 본문")
            && snap_page.contains("퇴고 전")
            && snap_page.contains(r#"<aside class="wsnap""#)
            && other_scene == 404
            && old_version.0 == 409
            && old_version.1["error"] == "version_conflict"
            && before_back.0["body"] == "다시 쓴 본문"
            && before_back.1.as_array().is_some_and(|a| a.len() == 3)
            && back.0 == 200
            && back.1["item"]["body"] == "첫 줄\n둘째 줄\n셋째 줄\n넷째 줄"
            && restored["body"] == "첫 줄\n둘째 줄\n셋째 줄\n넷째 줄"
            && after_back.as_array().is_some_and(|a| a.len() == 4)
            && after_back[0]["id"] == back.1["snapshot"]["id"]
            && after_back[0]["label"] == json!(format!("스냅샷 #{sid} 되돌리기 전"))
            && w.get(&format!("/ms/snapshot?id={}", after_back[0]["id"]))["body"] == "다시 쓴 본문"
            && noop.0 == 200
            && noop.1["snapshot"] == Value::Null
            && snaps(&first).as_array().is_some_and(|a| a.len() == 4)
            && unknown.0 == 404
            && not_ms == err(400, "not_a_note"),
        (&kept, &bare, &old_version, &back, &noop, &unknown, &not_ms, snap_code, other_scene, &after_back),
    );

    // 같은 열쇠(request_id)의 ms-snap 은 화면 서버가 한 번만 보낸다(API·DB 에 열쇠 칸이 없다). 다른 열쇠는 새 스냅샷이다
    let before_keyed = snaps(&second).as_array().map_or(0, Vec::len);
    let keyed = edit(local, json!({"op": "ms-snap", "id": second, "note": "한 번만", "request_id": rid(531)}));
    let again = edit(local, json!({"op": "ms-snap", "id": second, "note": "한 번만", "request_id": rid(531)}));
    let other_key = edit(local, json!({"op": "ms-snap", "id": second, "request_id": rid(532)}));
    let bad_key = edit(local, json!({"op": "ms-snap", "id": second, "request_id": "nope"}));
    let after_keyed = snaps(&second).as_array().map_or(0, Vec::len);
    ck(
        c,
        "E53b 같은 request_id 로 다시 온 ms-snap 은 스냅샷을 하나 더 만들지 않고 처음 답을 돌려준다. 다른 열쇠는 새 스냅샷, 모양이 틀린 열쇠는 400",
        keyed.0 == 200
            && again.0 == 200
            && keyed.1["snapshot"]["id"] == again.1["snapshot"]["id"]
            && other_key.0 == 200
            && other_key.1["snapshot"]["id"] != keyed.1["snapshot"]["id"]
            && bad_key == (400, json!({"error": "bad_request", "field": "request_id"}))
            && after_keyed == before_keyed + 2,
        (&keyed, &again, &other_key, &bad_key, before_keyed, after_keyed),
    );

    // 스냅샷 이름 바꾸기(070)와 스냅샷끼리 비교. 이름만 바뀌고 글은 그대로다
    let bare_id = bare.1["snapshot"]["id"].clone();
    let body_before = w.item(&first);
    let named = edit(local, json!({"op": "ms-snap-name", "id": first, "snapshot": bare_id, "note": "둘째 판"}));
    let cleared_name = edit(local, json!({"op": "ms-snap-name", "id": first, "snapshot": sid}));
    let labels = snaps(&first);
    let label_of = |id: &Value| labels.as_array().and_then(|a| a.iter().find(|x| &x["id"] == id)).map(|x| x["label"].clone());
    let back_name = edit(local, json!({"op": "ms-snap-name", "id": first, "snapshot": sid, "note": "퇴고 전"}));
    let no_snap = edit(local, json!({"op": "ms-snap-name", "id": first, "snapshot": 999_999_999, "note": "x"}));
    let (two_code, two_page) =
        send(local, "GET", &format!("/write/{book}?at={first}&view=text&snap={sid}&with={bare_id}"), None, &[], None);
    let two_page = two_page.as_str().unwrap_or("").to_owned();
    let page_code = |q: &str| send(local, "GET", &format!("/write/{book}?at={first}&view=text&{q}"), None, &[], None).0;
    ck(
        c,
        "E55 ms-snap-name 은 스냅샷 이름만 바꾼다(비우면 이름 없음, 글과 스냅샷 수는 그대로, 없는 스냅샷은 404). \
         /write 의 snap 과 with 는 두 스냅샷을 나란히 그리고 되돌리기 단추를 두지 않는다. with 만 오거나 snap 과 같거나 없는 스냅샷이면 404 다",
        named.0 == 200
            && named.1["snapshot"]["label"] == "둘째 판"
            && cleared_name.0 == 200
            && label_of(&bare_id) == Some(json!("둘째 판"))
            && label_of(&sid) == Some(json!(""))
            && back_name.1["snapshot"]["label"] == "퇴고 전"
            && w.item(&first)["version"] == body_before["version"]
            && labels.as_array().is_some_and(|a| a.len() == 4)
            && no_snap.0 == 404
            && two_code == 200
            && two_page.contains(r#"<section class="wcmp snap two""#)
            && two_page.contains(r#"class="cwith fields""#)
            && !two_page.contains(r#"class="crest""#)
            && two_page.contains(r#"class="wsren""#)
            && page_code(&format!("with={bare_id}")) == 404
            && page_code(&format!("snap={sid}&with={sid}")) == 404
            && page_code(&format!("snap={sid}&with=999999999")) == 404,
        (&named, &cleared_name, &back_name, &no_snap, two_code, &labels),
    );

    // 이어 보기: 진짜 API 의 나무와 본문으로 원고 아래의 글을 차례대로 잇는다. 읽기뿐이다
    let (read_code, read_page) = send(local, "GET", &format!("/write/{book}?view=read"), None, &[], None);
    let read_page = read_page.as_str().unwrap_or("").to_owned();
    let read_at = |q: &str| send(local, "GET", &format!("/write/{book}?{q}"), None, &[], None).0;
    ck(
        c,
        "E56 /write 의 view=read 는 원고 아래의 글을 본문과 함께 잇고(고치는 칸 없이 '수정' 링크만), from 은 그 글부터 잇는다. \
         없는 글부터나 view=read 가 아닌 from 은 404 다",
        read_code == 200
            && read_page.contains(r#"<section class="wread""#)
            && read_page.contains(&format!(r#"id="r{first}""#))
            && read_page.contains("넷째 줄")
            && read_page.contains(&format!(r#"href="/write/{book}?at={first}&amp;view=text">수정</a>"#))
            && !read_page.contains(r#"<aside class="wai""#)
            && read_page.contains(r#"class="write reading""#)
            && read_at(&format!("view=read&from={first}")) == 200
            && read_at(&format!("at={first}&view=read")) == 200
            && read_at("view=read&from=999999999") == 404
            && read_at(&format!("view=text&at={first}&from={first}")) == 404,
        (read_code, read_page.len()),
    );

    // 참조 칸: 진짜 API 의 나무와 본문으로 이 원고의 다른 글을 옆에 편다. 읽기뿐이다
    let (ref_code, ref_page) = send(local, "GET", &format!("/write/{book}?at={second}&view=text&ref={first}"), None, &[], None);
    let ref_page = ref_page.as_str().unwrap_or("").to_owned();
    let (plain_code, plain) = send(local, "GET", &format!("/write/{book}?at={second}&view=text"), None, &[], None);
    let plain = plain.as_str().unwrap_or("").to_owned();
    ck(
        c,
        "E57 /write 의 ref 는 오른쪽 참조 칸에 이 원고의 다른 글을 본문과 함께 펴고(고치는 칸 없이), ref 가 없으면 글 선택만 있다. \
         이 원고에 없는 글이면 404 다",
        ref_code == 200
            && ref_page.contains(r#"<aside class="wref" aria-label="참조" data-open>"#)
            && ref_page.contains(r#"<article class="wrefdoc">"#)
            && ref_page.contains("넷째 줄")
            && ref_page.contains(r#"class="wreft""#)
            && plain_code == 200
            && plain.contains(r#"<aside class="wref" aria-label="참조">"#)
            && !plain.contains("wrefdoc")
            && plain.contains(&format!(r#"&amp;ref={first}""#))
            && read_at(&format!("at={second}&ref=999999999")) == 404
            && read_at(&format!("at={second}&ref={}", guarded["id"])) == 404,
        (ref_code, plain_code),
    );

    // 찾아 바꾸기(071): 진짜 API 로 정확히 찾고, 글마다 스냅샷을 남기고 바꾸고, 되돌린다
    let enc = |pairs: &[(&str, &str)]| engram_core::py::urlencode(pairs);
    let (seek_code, seek_page) =
        send(local, "GET", &format!("/write/{book}?view=list&{}", enc(&[("find", "넷째 줄"), ("to", "넷째 행")])), None, &[], None);
    let seek_page = seek_page.as_str().unwrap_or("").to_owned();
    let v0 = w.item(&first)["version"].clone();
    let snaps0 = snaps(&first).as_array().map_or(0, Vec::len);
    let swap = |rows: Value| edit(local, json!({"op": "ms-replace", "id": book, "find": "넷째 줄", "with": "넷째 행", "rows": rows}));
    let stale = swap(json!([[first, 1]]));
    let swapped = swap(json!([[first, v0]]));
    let after_swap = w.item(&first);
    let undo_rows = json!([[swapped.1["done"][0]["snapshot"], swapped.1["done"][0]["version"]]]);
    let undone = edit(local, json!({"op": "ms-unreplace", "id": book, "rows": undo_rows}));
    let again = edit(local, json!({"op": "ms-unreplace", "id": book, "rows": undo_rows}));
    let not_book = edit(local, json!({"op": "ms-replace", "id": first, "find": "가", "with": "나", "rows": [[first, 1]]}));
    ck(
        c,
        "E58 /write 목록의 find 와 to 는 그 말이 나온 글을 바뀌기 전, 후와 함께 그린다. ms-replace 는 스냅샷을 남기고 본문의 그 말을 바꾸고, \
         버전이 다른 글은 건너뛴다. ms-unreplace 는 바꾸기 전으로 되돌리고, 그 사이 버전이 바뀐 글은 그대로 둔다. 원고가 아닌 id 는 거절한다",
        seek_code == 200
            && seek_page.contains(&format!(r#"<li class="wlrr" data-ms="{first}""#))
            && seek_page.contains("<del>넷째 줄</del><ins>넷째 행</ins>")
            && seek_page.contains(r#"class="wlrdo pri""#)
            && stale.0 == 200
            && stale.1["done"] == json!([])
            && stale.1["skipped"][0]["reason"] == "changed"
            && swapped.0 == 200
            && swapped.1["hits"] == 1
            && swapped.1["done"][0]["id"] == first
            && after_swap["body"] == "첫 줄\n둘째 줄\n셋째 줄\n넷째 행"
            && snaps(&first).as_array().map_or(0, Vec::len) == snaps0 + 2
            && snaps(&first)[1]["label"] == "바꾸기 전 | 넷째 줄 -> 넷째 행"
            && undone.0 == 200
            && undone.1["done"][0]["id"] == first
            && w.item(&first)["body"] == "첫 줄\n둘째 줄\n셋째 줄\n넷째 줄"
            && again.1["done"] == json!([])
            && again.1["skipped"][0]["reason"] == "changed"
            && not_book.0 != 200,
        (seek_code, &stale, &swapped, &undone, &again, &not_book),
    );

    // 하루 목표와 오늘 쓴 양(072): 진짜 API 로 목표를 저장하고 화면에 그린다
    let bv = w.item(&book)["version"].clone();
    let goal = edit(local, json!({"op": "ms-goal", "id": book, "version": bv, "daily_target": "3000"}));
    let goal_set = w.item(&book)["props"]["daily_target"].clone();
    let (day_code, day_page) = send(local, "GET", &format!("/write/{book}?at={first}&view=text"), None, &[], None);
    let day_page = day_page.as_str().unwrap_or("").to_owned();
    let day_picker = send(local, "GET", "/write", None, &[], None).1.as_str().unwrap_or("").to_owned();
    let stale_goal = edit(local, json!({"op": "ms-goal", "id": book, "version": bv, "daily_target": "10"}));
    let cleared = edit(local, json!({"op": "ms-goal", "id": book, "version": goal.1["item"]["version"], "daily_target": ""}));
    let goal_gone = w.item(&book)["props"].get("daily_target").is_none();
    let not_goal = edit(local, json!({"op": "ms-goal", "id": first, "version": 1, "daily_target": "10"}));
    ck(
        c,
        "E59 ms-goal 은 원고의 하루 목표(틀 칸 daily_target)를 숫자로 저장하고 빈 값이면 지운다. 버전이 다르면 409, 원고가 아니면 거절한다. \
         /write 의 글에는 '오늘 ...자 | 하루 목표'와 차례의 목표 칸이, 원고 고르기에는 오늘 줄과 막대가 그려진다",
        goal.0 == 200
            && goal_set == 3000
            && day_code == 200
            && day_page.contains(r#"<form class="iedit wgoal fields""#)
            && day_page.contains(r#"name="daily_target" maxlength="7" value="3000""#)
            && day_page.contains(r#"오늘 <span class="wday""#)
            && day_page.contains("/ 3,000자")
            && day_picker.contains(r#"<span class="wtoday"#)
            && day_picker.contains(r#"<svg class="wspark" viewBox="0 0 82 16""#)
            && stale_goal.0 == 409
            && cleared.0 == 200
            && goal_gone
            && not_goal.0 == 400,
        (&goal, &goal_set, day_code, &stale_goal, &cleared, &not_goal),
    );

    // 지적(073): 봇이 API 로 올린 지적이 AI 칸에 그려지고, 화면은 표시만 바꾼다. 본문은 그대로다
    let fv = w.item(&first)["version"].clone();
    let flagged = w.post(
        "/ms/findings",
        json!({"actor": "mybot", "id": first, "expected_version": fv,
               "items": [{"kind": "time", "quote": "셋째 줄", "note": "앞 장면은 밤이다"}, {"kind": "voice", "quote": "둘째 줄"}]}),
    );
    let (f1, f2) = (flagged["items"][0]["id"].clone(), flagged["items"][1]["id"].clone());
    let flag_page = send(local, "GET", &format!("/write/{book}?at={first}&view=text"), None, &[], None).1.as_str().unwrap_or("").to_owned();
    let fixed = edit(local, json!({"op": "ms-finding", "id": first, "finding": f1, "mark": "fixed"}));
    let skipped = edit(local, json!({"op": "ms-finding", "id": first, "finding": f2, "mark": "skipped"}));
    let reopened = edit(local, json!({"op": "ms-finding", "id": first, "finding": f2, "mark": "open"}));
    let done_page = send(local, "GET", &format!("/write/{book}?at={first}&view=text"), None, &[], None).1.as_str().unwrap_or("").to_owned();
    let no_finding = edit(local, json!({"op": "ms-finding", "id": first, "finding": 999_999, "mark": "fixed"}));
    let not_scene = edit(local, json!({"op": "ms-finding", "id": book, "finding": f1, "mark": "open"}));
    ck(
        c,
        "E60 봇이 올린 지적은 /write 의 AI 칸에 본문 차례로 그려진다(문장 단추, 고침, 넘김). ms-finding 은 표시만 바꾸고(고침, 넘김, 다시 열기) \
         본문과 버전은 그대로다. 닫은 지적은 접힌 칸으로 간다. 없는 지적과 글이 아닌 id 는 거절한다",
        flagged["same"] == 0
            && flag_page.contains(r#"<h3>지적 <span class="m">2</span></h3>"#)
            && flag_page.find(r#"data-quote="둘째 줄""#) < flag_page.find(r#"data-quote="셋째 줄""#)
            && flag_page.contains(r#"<span class="badge">시간 어긋남</span> 셋째 줄</button><p>앞 장면은 밤이다</p>"#)
            && flag_page.contains(r#"<button type="button" data-fmark="fixed">수정함</button>"#)
            && flag_page.contains("engram-cli ms flag ")
            && fixed.0 == 200
            && fixed.1["finding"]["status"] == "fixed"
            && fixed.1["finding"]["decided_by"] == "user"
            && skipped.1["finding"]["status"] == "skipped"
            && reopened.1["finding"]["status"] == "open"
            && reopened.1["finding"]["decided_by"] == Value::Null
            && done_page.contains(r#"<h3>지적 <span class="m">1</span></h3>"#)
            && done_page.contains(r#"<summary>닫은 지적 1</summary>"#)
            && done_page.contains(r#"data-fmark="open">다시 열기</button>"#)
            && w.item(&first)["version"] == fv
            && no_finding.0 == 404
            && not_scene.0 == 400,
        (&flagged, &fixed, &skipped, &reopened, &no_finding, &not_scene),
    );

    // 원고는 노트 화면에 나오지 않고 메뉴 「원고」(/write)에서 고른다. 화면도 API 도 진짜다
    let page_of = |path: &str| send(local, "GET", path, None, &[], None).1.as_str().unwrap_or("").to_owned();
    let (notes, picker) = (page_of("/notes"), page_of("/write"));
    ck(
        c,
        "E50 원고 글은 노트 화면에 나오지 않고(보통 노트는 나온다), /write 는 만들기 칸과 함께 원고를 원고 화면으로 잇는다(pnew + type 원고로 만든 것)",
        made_book.0 == 200
            && w.get(&format!("/project?id={book}"))["project"]["type"] == "원고"
            && picker.contains(r#"<form class="pnew fields" data-kind="project" data-type="원고">"#)
            && notes.contains(r#"href="/item/"#)
            && !notes.contains("화면 장면")
            && notes.contains(r#"<a href="/write" class="">"#)
            && picker.contains(&format!(r#"<a href="/write/{book}">화면 원고</a>"#)),
        (&made_book, notes.contains("화면 장면"), &picker),
    );

    // 자료 칸: 자료집(pnew + type 자료집)을 원고에 잇고(ms-link bookmark), 자료집에 시트를 더해 글에 잇고(cast) 끊는다. 화면도 API 도 진짜다
    let made_shelf = edit(local, json!({"op": "pnew", "request_id": rid(72), "pname": "화면 자료집", "type": "자료집"}));
    let shelf = made_shelf.1["item"]["id"].clone();
    let joined = edit(local, json!({"op": "ms-link", "from": book, "to": shelf, "kind": "bookmark"}));
    let sheet = edit(local, json!({"op": "ms-add", "request_id": rid(73), "parent": shelf, "title": "화면 인물", "role": "character"}));
    let sheet_id = sheet.1["item"]["id"].clone();
    let cast = edit(local, json!({"op": "ms-link", "from": first, "to": sheet_id, "kind": "cast"}));
    let other = edit(local, json!({"op": "ms-link", "from": first, "to": sheet_id, "kind": "related"}));
    let lib = w.get(&format!("/ms/library?id={first}"));
    let (lib_code, lib_page) = send(local, "GET", &format!("/write/{book}?at={first}&sheet={sheet_id}"), None, &[], None);
    let lib_page = lib_page.as_str().unwrap_or("").to_owned();
    let (shelf_code, shelf_page) = send(local, "GET", &format!("/write/{shelf}"), None, &[], None);
    let shelf_page = shelf_page.as_str().unwrap_or("").to_owned();
    let cut = edit(local, json!({"op": "unlink", "link": cast.1["link"]}));
    let lib_after = w.get(&format!("/ms/library?id={first}"));
    ck(
        c,
        "E51 pnew + type 자료집으로 만든 자료집을 ms-link(bookmark)로 원고에 잇고, 자료집의 시트를 ms-link(cast)로 글에 잇고 unlink 로 끊는다. \
         다른 종류의 연결은 400 이고 /write 가 자료 칸과 펼친 시트를, 자료집은 원고 화면으로 그린다",
        made_shelf.0 == 200
            && joined.0 == 200
            && sheet.0 == 200
            && cast.0 == 200
            && other == (400, json!({"error": "bad_request", "field": "kind"}))
            && lib["libraries"][0]["id"] == shelf
            && lib["libraries"][0]["sheets"][0]["id"] == sheet_id
            && lib["libraries"][0]["sheets"][0]["linked"]["kind"] == "cast"
            && lib["libraries"][0]["sheets"][0]["linked"]["link"] == cast.1["link"]
            && lib_code == 200
            && lib_page.contains(r#"<aside class="wlib""#)
            && lib_page.contains(&format!(r#"<details id="wsh-{sheet_id}" data-sheet="{sheet_id}" open>"#))
            && lib_page.contains(&format!(r#"class="wlk" data-cut="{}""#, cast.1["link"]))
            && lib_page.contains(&format!(r#"<a class="wgo" href="/write/{shelf}">자료집 열기</a>"#))
            && shelf_code == 200
            && shelf_page.contains("화면 인물")
            && !shelf_page.contains(r#"<aside class="wlib""#)
            && cut.0 == 200
            && lib_after["libraries"][0]["sheets"][0]["linked"].is_null(),
        (&made_shelf, &joined, &sheet, &cast, &other, &lib, lib_code, shelf_code, &cut),
    );

    // 보관한 원고 완전 삭제: 자료집으로 옮긴 시트는 남는다. 지우기 스위치는 E41 이 열어 두었다
    let made_gone = edit(local, json!({"op": "pnew", "request_id": rid(74), "pname": "지울 화면 원고", "type": "원고"}));
    let gone_book = made_gone.1["item"]["id"].clone();
    let page1 = edit(local, json!({"op": "ms-add", "request_id": rid(75), "parent": gone_book, "title": "지울 글", "role": "episode"}));
    let kept = edit(local, json!({"op": "ms-add", "request_id": rid(76), "parent": gone_book, "title": "남을 시트", "role": "character"}));
    let (page1_id, kept_id) = (page1.1["item"]["id"].clone(), kept.1["item"]["id"].clone());
    w.http("POST", "/ms/shelve", json!({"actor": "user", "book": gone_book, "library": shelf, "apply": true}));
    let early = edit(local, json!({"op": "ms-purge", "id": gone_book}));
    let open_html = send(local, "GET", &format!("/write/{gone_book}"), None, &[], None).1;
    let open_html = open_html.as_str().unwrap_or("").to_owned();
    let put_away = edit(local, json!({"op": "archive", "id": gone_book}));
    let shelf_html = send(local, "GET", "/write", None, &[], None).1;
    let shelf_html = shelf_html.as_str().unwrap_or("").to_owned();
    let looked = edit(local, json!({"op": "ms-purge", "id": gone_book}));
    let stays = http::call(w.api, "GET", &format!("/item?id={page1_id}"), None).0;
    let stale = edit(local, json!({"op": "ms-purge", "id": gone_book, "apply": true, "inside": 7}));
    let purged = edit(local, json!({"op": "ms-purge", "id": gone_book, "apply": true, "inside": 1}));
    let left = [&gone_book, &page1_id, &kept_id].map(|id| http::call(w.api, "GET", &format!("/item?id={id}"), None).0);
    ck(
        c,
        "E52 ms-purge 는 보관하지 않은 원고도 받고(067) 원고 화면 차례에 '원고 삭제'가 있으며, 보관한 원고는 /write 의 접힌 칸에 '완전 삭제'가 생기고, apply 없으면 지울 글 수와 남는 수만 보이고,          본 수가 다르면 409 purge_changed, 맞으면 원고와 그 안의 글을 지우되 자료집으로 옮긴 시트는 남긴다",
        made_gone.0 == 200
            && page1.0 == 200
            && kept.0 == 200
            && early.0 == 200
            && early.1["applied"] == false
            && early.1["inside"] == 1
            && open_html.contains(&format!(
                r#"<div class="wdel"><div class="wipe" data-id="{gone_book}" data-kind="project" data-title="지울 화면 원고" data-back="/write">"#
            ))
            && put_away.0 == 200
            && shelf_html.contains(&format!(r#"<div class="wipe" data-id="{gone_book}" data-kind="project" data-title="지울 화면 원고">"#))
            && shelf_html.contains(r#"data-wipe="ms-purge""#)
            && looked.0 == 200
            && looked.1["applied"] == false
            && looked.1["inside"] == 1
            && looked.1["kept"] == 1
            && looked.1["kept_sheets"] == 1
            && stays == 200
            && stale == (409, json!({"error": "purge_changed"}))
            && purged.0 == 200
            && purged.1["applied"] == true
            && left == [404, 404, 200],
        (&made_gone, &early, &put_away, &looked, stays, &stale, &purged, left),
    );

    // 휴지통 비우기(069): 휴지통에 넣은 장과 그 아래 글, 따로 버린 글
    let made_bin = edit(local, json!({"op": "pnew", "request_id": rid(77), "pname": "휴지통 화면 원고", "type": "원고"}));
    let bin_book = made_bin.1["item"]["id"].clone();
    let add = |n: u32, parent: &Value, title: &str, role: &str| {
        edit(local, json!({"op": "ms-add", "request_id": rid(n), "parent": parent, "title": title, "role": role})).1["item"].clone()
    };
    let bin_ch = add(78, &bin_book, "버릴 장", "chapter");
    let bin_under = add(79, &bin_ch["id"], "버릴 장의 글", "episode");
    let bin_lone = add(80, &bin_book, "버릴 글", "episode");
    let bin_stay = add(81, &bin_book, "남을 글", "episode");
    let alive = edit(local, json!({"op": "ms-empty", "id": bin_ch["id"]}));
    let tossed = [&bin_ch, &bin_lone].map(|it| edit(local, json!({"op": "drop", "id": it["id"], "version": it["version"]})).0);
    let bin_html = send(local, "GET", &format!("/write/{bin_book}"), None, &[], None).1;
    let bin_html = bin_html.as_str().unwrap_or("").to_owned();
    let ch_html = send(local, "GET", &format!("/write/{bin_book}?at={}&view=text", bin_ch["id"]), None, &[], None).1;
    let ch_html = ch_html.as_str().unwrap_or("").to_owned();
    let seen = edit(local, json!({"op": "ms-empty", "id": bin_book}));
    let one = edit(local, json!({"op": "ms-empty", "id": bin_ch["id"]}));
    let off = edit(local, json!({"op": "ms-empty", "id": bin_ch["id"], "apply": true, "inside": 9}));
    let cleared = edit(local, json!({"op": "ms-empty", "id": bin_ch["id"], "apply": true, "inside": 2}));
    let emptied = edit(local, json!({"op": "ms-empty", "id": bin_book, "apply": true, "inside": 1}));
    let left = [&bin_book, &bin_ch["id"], &bin_under["id"], &bin_lone["id"], &bin_stay["id"]]
        .map(|id| http::call(w.api, "GET", &format!("/item?id={id}"), None).0);
    ck(
        c,
        "E54 ms-empty 는 휴지통에 없는 글이면 400 이고, 원고를 주면 휴지통의 글과 그 아래 글을 세어 보이며(차례의 휴지통에 '휴지통 비우기'), \
         휴지통의 글을 주면 그 글과 아래 글만 센다(아래에 글이 있는 휴지통 글에 '완전 삭제'). 본 수가 다르면 409 purge_changed, \
         맞으면 지우고, 원고와 휴지통에 없는 글은 남는다",
        made_bin.0 == 200
            && alive == (400, json!({"error": "invalid_change"}))
            && tossed == [200, 200]
            && bin_html.contains(&format!(
                r#"<div class="wipe" data-id="{bin_book}" data-kind="project" data-back="/write/{bin_book}"><button type="button" class="bad" data-wipe="ms-empty">휴지통 비우기</button>"#
            ))
            && ch_html.contains(&format!(
                r#"<div class="wipe" data-id="{}" data-kind="note" data-title="버릴 장" data-back="/write/{bin_book}"><button type="button" class="bad" data-wipe="ms-empty">완전 삭제</button>"#,
                bin_ch["id"]
            ))
            && seen.0 == 200
            && seen.1["applied"] == false
            && seen.1["inside"] == 3
            && seen.1["titles"] == json!(["버릴 장", "버릴 장의 글", "버릴 글"])
            && one.1["inside"] == 2
            && off == (409, json!({"error": "purge_changed"}))
            && cleared.0 == 200
            && cleared.1["applied"] == true
            && emptied.0 == 200
            && emptied.1["inside"] == 1
            && left == [200, 404, 404, 404, 200],
        (&alive, &seen, &one, &off, &cleared, &emptied, left),
    );

    // 노트 옛 판: 본문을 두 번 고친 노트의 목록과 그때 글, 되돌리기
    let old = w.post(
        "/capture",
        json!({"actor": "user", "source_key": "edit:old-note", "said_by": "user", "text": "옛 판 노트",
               "items": [{"kind": "note", "title": "옛 판 노트", "tags": ["메모"], "body": "첫 글"}]}),
    )["items"][0]
        .clone();
    let oid = old["id"].clone();
    let v1 = w.item(&oid)["version"].clone();
    let second = w.http("PUT", "/item", json!({"actor": "mybot", "id": oid, "expected_version": v1, "changes": {"body": "둘째 **글**"}}));
    let v2 = w.item(&oid)["version"].clone();
    let html = |path: String| send(local, "GET", &path, None, &[], None);
    let text = |r: &(u16, Value)| r.1.as_str().unwrap_or("").to_owned();
    let (doc, list, first, now) = (
        html(format!("/item/{oid}")),
        html(format!("/item/{oid}?old=0")),
        html(format!("/item/{oid}?old={v1}")),
        html(format!("/item/{oid}?old={v2}")),
    );
    let (none, junk, task_old) = (
        html(format!("/item/{oid}?old=999")).1.as_str().is_some_and(|t| t.contains("<span class=\"m\">지금 글이에요</span>")) as u16,
        html(format!("/item/{oid}?old=x")).0,
        html(format!("/item/{}?old=0", guarded["id"])).0,
    );
    let stale_back = edit(local, json!({"op": "back", "id": oid, "version": v1, "to": v1}));
    w.who("botbox");
    let guest_back = edit(w.tailnet, json!({"op": "back", "id": oid, "version": v2, "to": v1}));
    w.who("phone");
    let not_note = edit(local, json!({"op": "back", "id": guarded["id"], "version": w.item(&guarded["id"])["version"], "to": 1}));
    let went = edit(local, json!({"op": "back", "id": oid, "version": v2, "to": v1}));
    let after = w.item(&oid);
    let after_list = text(&html(format!("/item/{oid}?old=0")));
    ck(
        c,
        "E61 노트 메뉴에 '옛 판'이 있고, ?old=0 은 본문이 바뀐 판의 목록, ?old=<판> 은 그때 글과 '이 판으로 되돌리기'다. 지금 글인 판과 \
         그보다 큰 판에는 단추가 없다. 숫자가 아닌 판, 노트가 아닌 항목은 404, 낡은 버전은 409, botbox 는 403, 할 일은 400 이고, back 은 본문만 옛 글로 바꿔 새 판을 만든다",
        second.0 == 200
            && doc.0 == 200
            && text(&doc).contains(&format!(r#"<a class="olds" href="/item/{oid}?old=0">버전 관리</a>"#))
            && list.0 == 200
            && text(&list).contains(&format!(r#"<li><a href="/item/{oid}?old={v2}">버전 {v2}</a> <span class="m">"#))
            && text(&list).contains("<title>옛 판 노트 버전 관리 - Engram</title>")
            && text(&list).contains(r#" | mybot | 8자</span> <span class="tag">지금</span></li>"#)
            && text(&list).contains(r#" | 나 | 3자</span></li>"#)
            && !text(&list).contains("data-iop")
            && first.0 == 200
            && text(&first).contains(&format!(r#"<div class="sheet doc olds" data-id="{oid}" data-version="{v2}" data-kind="note">"#))
            && text(&first).contains(&format!(r#"<button type="button" data-iop="back" data-to="{v1}">이 버전으로 되돌리기</button>"#))
            && text(&first).contains(&format!(r#"<div class="oldhead"><span class="m">버전 {v1} | "#))
            && text(&first).contains("<h2>버전 목록</h2>")
            && text(&first).contains(r#"<div class="md"><p>첫 글</p>"#)
            && now.0 == 200
            && text(&now).contains("<strong>글</strong>")
            && text(&now).contains(r#"<span class="m">지금 글이에요</span>"#)
            && !text(&now).contains("data-iop")
            && [none, junk, task_old] == [1, 404, 404]
            && stale_back.0 == 409
            && guest_back == view_only()
            && not_note.0 == 400
            && went.0 == 200
            && after["body"] == "첫 글"
            && after["title"] == "옛 판 노트"
            && after["version"].as_i64() == v2.as_i64().map(|v| v + 1)
            && after_list.contains(&format!(r#"<a href="/item/{oid}?old={}">"#, after["version"]))
            && after_list.contains(&format!(r#"<a href="/item/{oid}?old={v2}">"#)),
        (&stale_back, &guest_back, &not_note, &went, [none, junk, task_old], &text(&list), &text(&first)),
    );

    // 노트 고정(076): 먼저 쓴 노트를 고정하면 목록 맨 위로 오고, 풀면 제자리로 간다
    let mk = |key: &str, title: &str| {
        w.post(
            "/capture",
            json!({"actor": "user", "source_key": key, "said_by": "user", "text": title, "items": [{"kind": "note", "title": title, "tags": ["메모", "핀시험"]}]}),
        )["items"][0]
            .clone()
    };
    let (older, newer) = (mk("edit:pin-a", "고정할 옛 노트"), mk("edit:pin-b", "고정 안 한 새 노트"));
    let order = || -> Vec<Value> {
        w.get(&format!("/items?kind=note&tag={}", q("핀시험")))["items"].as_array().unwrap().iter().map(|r| r["id"].clone()).collect()
    };
    let before = order();
    let menu = |id: &Value| send(local, "GET", &format!("/item/{id}"), None, &[], None).1.as_str().unwrap_or("").to_owned();
    let had = menu(&older["id"])
        .contains(r#"<button type="button" data-iop="pin">고정</button><button type="button" data-iop="drop">삭제<small>목록에서 숨김 | 복원 가능</small></button>"#);
    let pv = w.item(&older["id"])["version"].clone();
    w.who("botbox");
    let guest_pin = edit(w.tailnet, json!({"op": "pin", "id": older["id"], "version": pv}));
    w.who("phone");
    let task_pin = edit(local, json!({"op": "pin", "id": guarded["id"], "version": w.item(&guarded["id"])["version"]}));
    let pinned = edit(local, json!({"op": "pin", "id": older["id"], "version": pv}));
    let (mid, mid_item) = (order(), w.item(&older["id"]));
    let has_off = menu(&older["id"]).contains(r#"<button type="button" data-iop="unpin">고정 해제</button>"#);
    let stale_unpin = edit(local, json!({"op": "unpin", "id": older["id"], "version": pv}));
    let unpinned = edit(local, json!({"op": "unpin", "id": older["id"], "version": mid_item["version"]}));
    let (after, after_item) = (order(), w.item(&older["id"]));
    ck(
        c,
        "E62 노트 메뉴의 '고정'은 태그 '고정'만 더해 그 노트를 목록 맨 위에 두고(다른 태그 그대로), '고정 해제'는 그 태그만 떼어 제자리로 돌린다. \
         botbox 는 403, 할 일은 400, 낡은 버전은 409 다",
        before == [newer["id"].clone(), older["id"].clone()]
            && had
            && guest_pin == view_only()
            && task_pin.0 == 400
            && pinned.0 == 200
            && mid == [older["id"].clone(), newer["id"].clone()]
            && mid_item["tags"] == json!(["메모", "핀시험", "고정"])
            && has_off
            && stale_unpin.0 == 409
            && unpinned.0 == 200
            && after == before
            && after_item["tags"] == json!(["메모", "핀시험"]),
        (
            &before,
            &mid,
            &after,
            had,
            has_off,
            &guest_pin,
            &task_pin,
            &pinned,
            &stale_unpin,
            &unpinned,
            &mid_item["tags"],
            &after_item["tags"],
        ),
    );

    // 메모를 다른 노트 끝에 붙이기(napp): 메모 판 확인 → 노트 전 쪽 읽기 → 끝에 붙여 저장 → 메모 휴지통. 되돌리기는 back + restore
    let note = |key: &str, title: &str, body: &str, tags: Value| {
        w.post(
            "/capture",
            json!({"actor": "user", "source_key": key, "said_by": "user", "text": title, "items": [{"kind": "note", "title": title, "body": body, "tags": tags}]}),
        )["items"][0]
            .clone()
    };
    let ver = |id: &Value| w.item(id)["version"].clone();
    let home = note("edit:napp-home", "붙일 곳 노트", "원래 글\n", json!(["지식"]));
    let memo = note("edit:napp-memo", "붙일 메모", "", json!(["메모"]));
    let (memo_page, home_page) = (menu(&memo["id"]), menu(&home["id"]));
    let napp =
        |port: u16, id: &Value, version: &Value, to: &Value| edit(port, json!({"op": "napp", "id": id, "version": version, "to": to}));
    let own = napp(local, &memo["id"], &ver(&memo["id"]), &memo["id"]);
    let stale_memo = napp(local, &memo["id"], &json!(ver(&memo["id"]).as_i64().unwrap() + 1), &home["id"]);
    w.who("botbox");
    let guest_napp = napp(w.tailnet, &memo["id"], &ver(&memo["id"]), &home["id"]);
    w.who("phone");
    let to_task = napp(local, &memo["id"], &ver(&memo["id"]), &guarded["id"]);
    let gone = note("edit:napp-gone", "지운 노트", "", json!(["지식"]));
    edit(local, json!({"op": "drop", "id": gone["id"], "version": ver(&gone["id"])}));
    let to_gone = napp(local, &memo["id"], &ver(&memo["id"]), &gone["id"]);
    let full = note("edit:napp-full", "꽉 찬 노트", &"가".repeat(39_995), json!(["지식"]));
    let full_v = ver(&full["id"]);
    let to_full = napp(local, &memo["id"], &ver(&memo["id"]), &full["id"]);
    let untouched = (ver(&home["id"]), ver(&full["id"]), w.item(&memo["id"])["status"].clone());
    let (home_v, home_was) = (ver(&home["id"]), w.item(&home["id"])["body"].clone());
    let went = napp(local, &memo["id"], &ver(&memo["id"]), &home["id"]);
    let (home_now, memo_now) = (w.item(&home["id"]), w.item(&memo["id"]));
    // 되돌리기: 노트 본문을 붙이기 전 판으로, 메모는 복원
    let back = edit(local, json!({"op": "back", "id": home["id"], "version": went.1["into"]["version"], "to": went.1["into"]["was"]}));
    let alive = edit(local, json!({"op": "restore", "id": memo["id"], "version": went.1["item"]["version"]}));
    let (home_back, memo_back) = (w.item(&home["id"]), w.item(&memo["id"]));
    // 쪽으로 나뉜 긴 노트(8천 자 넘음)에도 전 쪽을 이어 읽어 끝에 붙인다. 본문이 있는 메모는 제목, 빈 줄, 본문으로 붙는다
    let long = note("edit:napp-long", "긴 노트", &format!("{}끝", "나".repeat(9_000)), json!(["지식"]));
    let memo2 = note("edit:napp-memo2", "둘째 메모", "# 둘째 메모\n\n메모 본문", json!(["메모"]));
    let went_long = napp(local, &memo2["id"], &ver(&memo2["id"]), &long["id"]);
    let long_now: String =
        (1..=2).map(|n| w.get(&format!("/item?id={}&part={n}", long["id"]))["body"].as_str().unwrap_or("").to_owned()).collect();
    ck(
        c,
        "E71 메모(태그 메모) 노트 메뉴에만 '다른 노트에 붙이기'와 찾기 칸이 있다. napp 은 고른 노트 끝에 빈 줄을 두고 메모 글을 붙이고 메모를 휴지통으로 보낸다. \
         자기 자신은 400, 낡은 메모 판은 409 version_conflict, botbox 는 403, 할 일·지운 노트에는 400 not_a_note, 붙이면 4만 자를 넘으면 409 note_full 이고 \
         거절되면 아무것도 안 바뀐다. 답의 into 로 back 과 restore 를 보내면 본문과 메모가 원래대로다. 쪽으로 나뉜 노트에도 끝에 붙는다",
        memo_page.contains(r#"<button type="button" class="napp">다른 노트에 붙이기</button>"#)
            && memo_page.contains(r#"<section class="panel napp fields" hidden aria-label="다른 노트에 붙이기">"#)
            && memo_page.contains(r#"<input type="text" class="nappq" "#)
            && !home_page.contains("napp")
            && own == (400, json!({"error": "bad_request", "field": "to"}))
            && stale_memo == err(409, "version_conflict")
            && guest_napp == view_only()
            && to_task == err(400, "not_a_note")
            && to_gone == err(400, "not_a_note")
            && to_full == err(409, "note_full")
            && untouched == (home_v.clone(), full_v, json!("active"))
            && went.0 == 200
            && went.1["into"] == json!({"id": home["id"], "version": home_now["version"], "was": home_v, "title": "붙일 곳 노트"})
            && home_now["body"] == "원래 글\n\n붙일 메모"
            && memo_now["status"] == "cancelled"
            && went.1["item"]["version"] == memo_now["version"]
            && back.0 == 200
            && alive.0 == 200
            && home_back["body"] == home_was
            && memo_back["status"] == "active"
            && went_long.0 == 200
            && long_now == format!("{}끝\n\n둘째 메모\n\n메모 본문", "나".repeat(9_000))
            && w.item(&memo2["id"])["status"] == "cancelled",
        (
            (&own, &stale_memo, &guest_napp, &to_task, &to_gone, &to_full),
            &untouched,
            &went,
            &back,
            &alive,
            &home_now["body"],
            &went_long,
            long_now.chars().count(),
        ),
    );

    let done = json!({"op": "done", "id": guarded["id"], "version": guarded["version"]});
    let far = send(local, "POST", "/edit", Some(done.to_string().into_bytes()), &EDIT, Some(own_address()));
    let proxied = edit_h(local, &done, &[EDIT[0], EDIT[1], ("X-Forwarded-For", Some("1.2.3.4"))]);
    let log = w.hlog();
    ck(
        c,
        "E44 127.0.0.1 손잡이라도 손님 주소가 127.0.0.1 이 아니거나 프록시 머리가 있으면 403 view_only 이고 DB 가 그대로다",
        far == view_only()
            && proxied == view_only()
            && w.item(&guarded["id"])["version"] == guarded["version"]
            && log.contains(&format!("edit done id={} 403 - view_only not_local\n", guarded["id"]))
            && log.contains(&format!("edit done id={} 403 - view_only proxied\n", guarded["id"])),
        (&far, &proxied),
    );

    // re.findall(r"edit (\S+) id=\S+ 200 ", log)
    let passed: BTreeSet<String> = log
        .lines()
        .filter_map(|l| {
            let words: Vec<&str> = l.split(' ').collect();
            let at = words.iter().position(|x| x.ends_with("edit"))?;
            (words.get(at + 2)?.starts_with("id=") && *words.get(at + 3)? == "200" && words.len() > at + 4)
                .then(|| words[at + 1].to_owned())
        })
        .collect();
    let ops: Vec<String> =
        Calls::new().ok("edits.ops", json!([])).as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap().to_owned()).collect();
    let missing: Vec<&String> = ops.iter().filter(|o| !passed.contains(*o)).collect();
    ck(c, &format!("E43 {}개 동작이 모두 200 으로 한 번 이상 지나갔다", ops.len()), !ops.is_empty() && missing.is_empty(), &missing);
}

/// 노트 공유 칸(`POST /share/act`): 머리글이 없으면 403, 주인 기기에서 만들기·목록·다시 내보내기·끊기. 링크 글자는 화면 로그에 남지 않는다.
fn share_op(w: &World, body: Value) -> (u16, Value) {
    send(w.local, "POST", "/share/act", Some(body.to_string().into_bytes()), &EDIT, None)
}

/// 틀 화면(`/types`, `POST /types/act`): 새 틀, 칸 더하기, 선택지 더하기, 이름 바꾸기. 쓰는 항목과 어긋나는 바꾸기는 통째로 거절된다.
fn types_ops(c: &mut Checks, w: &World) {
    let act = |body: Value| send(w.local, "POST", "/types/act", Some(body.to_string().into_bytes()), &EDIT, None);
    let frame = |name: &str| w.get("/types").as_array().unwrap().iter().find(|t| t["name"] == name).cloned().unwrap_or(json!({}));
    let bare = send(
        w.local,
        "POST",
        "/types/act",
        Some(json!({"op": "new", "name": "독서"}).to_string().into_bytes()),
        &[("Content-Type", Some("application/json"))],
        None,
    );
    ck(c, "T1 머리글 없는 틀 요청은 막는다", bare.0 == 403 && bare.1["error"] == "no_edit_header", &bare);
    let made = act(json!({"op": "new", "name": "독서"}));
    ck(c, "T2 새 노트 틀을 만든다", made.0 == 200 && made.1["ok"] == true && frame("독서")["kind"] == "note", (&made, frame("독서")));
    let again = act(json!({"op": "new", "name": "독서"}));
    ck(c, "T3 있는 이름으로는 만들지 않는다", again.0 == 400 && again.1["field"] == "name", &again);
    let v = |name: &str| frame(name)["version"].clone();
    let p1 = act(json!({"op": "prop", "type": "독서", "version": v("독서"), "name": "상태", "format": "select", "options": ["읽는 중"]}));
    let p2 = act(json!({"op": "prop", "type": "독서", "version": v("독서"), "name": "다 읽음", "format": "check"}));
    let o1 = act(json!({"op": "option", "type": "독서", "version": v("독서"), "prop": "상태", "option": "다 읽음"}));
    let l1 = act(json!({"op": "label", "type": "독서", "version": v("독서"), "prop": "상태", "label": "읽기 상태"}));
    ck(
        c,
        "T4 칸 추가(체크 포함), 선택지 추가, 이름 바꾸기가 차례로 된다",
        [&p1, &p2, &o1, &l1].iter().all(|r| r.0 == 200)
            && frame("독서")["props"]
                == json!([{"name": "상태", "format": "select", "options": ["읽는 중", "다 읽음"], "label": "읽기 상태"}, {"name": "다 읽음", "format": "check"}]),
        (&p1, &p2, &o1, &l1, frame("독서")),
    );
    let stale = act(json!({"op": "prop", "type": "독서", "version": 1, "name": "쪽", "format": "number"}));
    ck(c, "T5 낡은 판 번호는 거절", stale.0 == 409 && stale.1["error"] == "version_conflict", &stale);
    // 체크 칸은 참·거짓만 받는다(값 검사는 DB 함수가 한다. `/daily` 의 set 은 글만 받아서 여기서는 함수를 바로 부른다)
    let check = |v: &str| w.db.scalar(&format!("select core.props_against('독서', '{{\"다 읽음\": {v}}}'::jsonb) ->> '다 읽음'"));
    let (yes, no, text) = (check("true"), check("false"), check("\"네\""));
    ck(
        c,
        "T6 체크 칸은 참·거짓만 받는다",
        yes.as_deref().ok() == Some("true")
            && no.as_deref().ok() == Some("false")
            && text.as_ref().is_err_and(|e| format!("{e:?}").contains("invalid_props")),
        (&yes, &no, &text),
    );
    // 「운동」 틀은 쓰는 노트가 있다. 꼭 채우는 칸을 더하면 그 노트와 어긋나 통째로 거절되고 틀은 그대로다
    let before = frame("운동");
    let need =
        act(json!({"op": "prop", "type": "운동", "version": before["version"], "name": "거리", "format": "number", "required": true}));
    ck(c, "T7 쓰는 항목과 어긋나는 바꾸기는 거절되고 틀은 그대로다", need.0 >= 400 && frame("운동") == before, (&need, frame("운동")));
    let page = http::request(w.local, "GET", "/types", None, &[]);
    let html = page.text();
    ck(
        c,
        "T8 틀 화면에 틀과 칸, 바꾸기 폼이 보인다",
        page.status == 200
            && html.contains("<h2>독서</h2>")
            && html.contains("<b>읽기 상태</b>")
            && html.contains(r#"data-op="prop" data-type="독서""#),
        page.status,
    );
    // 틀 항목 표의 「+ 새 항목」 줄(tnew): 접수 길로 그 틀의 항목을 만든다. 틀 값 검사는 그대로다
    let rid = |n: u8| format!("{n:02x}").repeat(16);
    let made = edit(
        w.local,
        json!({"op": "tnew", "request_id": rid(0xa1), "type": "독서", "kind": "note", "title": "표에서 만든 책", "props": {"상태": "읽는 중", "다 읽음": true}}),
    );
    let again = edit(
        w.local,
        json!({"op": "tnew", "request_id": rid(0xa1), "type": "독서", "kind": "note", "title": "표에서 만든 책", "props": {"상태": "읽는 중", "다 읽음": true}}),
    );
    let got = w.item(&made.1["item"]["id"]);
    let wrong = edit(
        w.local,
        json!({"op": "tnew", "request_id": rid(0xa2), "type": "독서", "kind": "note", "title": "없는 선택지", "props": {"상태": "모름"}}),
    );
    let unknown = edit(
        w.local,
        json!({"op": "tnew", "request_id": rid(0xa3), "type": "독서", "kind": "note", "title": "없는 칸", "props": {"없는 칸": "x"}}),
    );
    let other_kind = edit(w.local, json!({"op": "tnew", "request_id": rid(0xa4), "type": "독서", "kind": "task", "title": "종류가 다름"}));
    let project = edit(w.local, json!({"op": "tnew", "request_id": rid(0xa5), "type": "독서", "kind": "project", "title": "프로젝트"}));
    let untitled = edit(w.local, json!({"op": "tnew", "request_id": rid(0xa6), "type": "독서", "kind": "note", "title": " "}));
    // 루틴과 원고 글은 제 화면이 따로 만든다. 화면에 줄이 없는 것과 별개로 서버도 거절한다
    let own_screens: Vec<(u16, Value)> = ["루틴", "원고 글"]
        .iter()
        .enumerate()
        .map(|(i, t)| {
            edit(
                w.local,
                json!({"op": "tnew", "request_id": rid(0xb0 + i as u8), "type": t, "kind": "note", "title": "표에서 만들 수 없음"}),
            )
        })
        .collect();
    // 꼭 채울 칸이 있는 틀(운동에 더한 칸은 T7 에서 거절됐으니 새 틀로 본다)
    act(json!({"op": "new", "name": "영화"}));
    act(json!({"op": "prop", "type": "영화", "version": v("영화"), "name": "별점", "format": "number", "required": true}));
    let need = edit(w.local, json!({"op": "tnew", "request_id": rid(0xa7), "type": "영화", "kind": "note", "title": "별점 없음"}));
    let filled = edit(
        w.local,
        json!({"op": "tnew", "request_id": rid(0xa8), "type": "영화", "kind": "note", "title": "별점 있음", "props": {"별점": 4.5}}),
    );
    let table =
        http::request(w.local, "GET", &format!("/types/items?{}", engram_core::py::urlencode(&[("type", "독서")])), None, &[]).text();
    let count = w
        .db
        .scalar("select count(*) from core.items where type in ('독서', '영화') and title <> '표에서 만든 책' and title <> '별점 있음'");
    ck(
        c,
        "T9 표의 새 항목 줄은 그 틀의 항목을 만들고(같은 요청은 한 번만), 틀에 안 맞는 값·없는 칸·빈 꼭 채울 칸은 invalid_props, 틀과 다른 종류와 루틴·원고 글 틀은 거절되며 아무것도 남지 않는다. 표에 새 줄과 더하는 줄이 나온다",
        made.0 == 200
            && again.0 == 200
            && again.1["item"]["id"] == made.1["item"]["id"]
            && json!([got["type"], got["kind"], got["title"], got["props"]])
                == json!(["독서", "note", "표에서 만든 책", {"상태": "읽는 중", "다 읽음": true}])
            && wrong.1["error"] == "invalid_props"
            && unknown.1["error"] == "invalid_props"
            && other_kind.0 >= 400
            && other_kind.1["error"] == "invalid_change"
            && project.0 == 400
            && project.1["field"] == "kind"
            && untitled.0 == 400
            && own_screens.iter().all(|r| r.0 == 400 && r.1["field"] == "type")
            && w.db.scalar("select count(*) from core.items where title = '표에서 만들 수 없음'").as_deref().ok() == Some("0")
            && need.1["error"] == "invalid_props"
            && filled.0 == 200
            && w.item(&filled.1["item"]["id"])["props"] == json!({"별점": 4.5})
            && count.as_deref().ok() == Some("0")
            && table.contains(&format!(r#"<tr data-id="{}" data-version="1">"#, made.1["item"]["id"]))
            && table.contains(r#"<tr class="tnew" data-type="독서" data-kind="note">"#),
        (&made, &again, &got, &wrong, &unknown, &other_kind, &project, &untitled, &own_screens, &need, &filled, &count),
    );
}

fn share_ops(c: &mut Checks, w: &World) {
    let key = "edit:share";
    // 공유 API 는 owner 범위라 화면이 소유자 토큰 파일(token_dir/<owner_actor>)을 싣는다
    let raw = format!("egt_{}", "5a".repeat(32));
    let sha: String = Sha256::digest(raw.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    w.admin(&format!("select auth.token_new('user', array['owner']::text[], 30, '시험', '{sha}', 'user')"));
    let dir = w.work.join("tokens");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("user"), format!("{raw}\n")).unwrap();
    let note = w.post("/capture", json!({"actor": "user", "source_key": key, "said_by": "user", "text": "공유", "items": [{"kind": "note", "title": "공유할 노트", "body": "본문"}]}))["items"][0]["id"].clone();
    let bare = send(
        w.local,
        "POST",
        "/share/act",
        Some(json!({"op": "list", "item": note}).to_string().into_bytes()),
        &[("Content-Type", Some("application/json"))],
        None,
    );
    ck(c, "S1 머리글 없는 공유 요청은 막는다", bare.0 == 403 && bare.1["error"] == "no_edit_header", &bare);
    let made = share_op(w, json!({"op": "make", "item": note, "days": 7}));
    let path = made.1["path"].as_str().unwrap_or("").to_owned();
    ck(
        c,
        "S2 소유자 기기에서 링크를 만들고, 바깥 주소를 붙인 전체 링크를 준다",
        made.0 == 200 && path.len() == 46 && path.starts_with("/s/") && made.1["url"] == format!("https://share.example:8443{path}"),
        &made,
    );
    let list = share_op(w, json!({"op": "list", "item": note}));
    let rows = list.1["list"].as_array().cloned().unwrap_or_default();
    ck(
        c,
        "S3 목록에 그 링크가 있고, 다시 복사할 전체 링크와 열어 본 횟수가 있다",
        list.0 == 200
            && list.1["public"] == true
            && rows.len() == 1
            && rows[0]["id"] == made.1["id"]
            && rows[0]["url"] == made.1["url"]
            && rows[0].get("token").is_none()
            && rows[0]["views"] == 0,
        &list,
    );
    w.http("PUT", "/item", json!({"actor": "user", "id": note, "expected_version": 1, "changes": {"body": "고친 본문"}}));
    let stale = share_op(w, json!({"op": "list", "item": note}));
    let again = share_op(w, json!({"op": "refresh", "id": made.1["id"]}));
    let fresh = share_op(w, json!({"op": "list", "item": note}));
    ck(
        c,
        "S3b 노트를 고치면 바뀜 표시가 뜨고, 다시 내보내면 같은 링크로 사라진다",
        stale.1["list"][0]["stale"] == true
            && again.0 == 200
            && again.1["ok"] == true
            && fresh.1["list"][0]["stale"] == false
            && fresh.1["list"][0]["url"] == made.1["url"]
            && fresh.1["list"][0]["refreshed_at"].is_string(),
        json!([stale.1, again.1, fresh.1]),
    );
    let bad = share_op(w, json!({"op": "make", "item": note, "days": 2}));
    ck(c, "S4 고를 수 없는 기간은 거절", bad.0 == 400 && bad.1["field"] == "days", &bad);
    let cut = share_op(w, json!({"op": "revoke", "id": made.1["id"]}));
    let after = share_op(w, json!({"op": "list", "item": note}));
    ck(c, "S5 끊으면 목록에서 빠진다", cut == (200, json!({"ok": true, "revoked": true})) && after.1["list"] == json!([]), (&cut, &after));
    // 폰이 답을 못 받고 다시 누르면 화면은 같은 열쇠로 보낸다. 링크는 하나만 생기고 두 번째도 처음 답(같은 링크)을 받는다
    let rid = "5a".repeat(16);
    let one = share_op(w, json!({"op": "make", "item": note, "days": 1, "request_id": rid}));
    let two = share_op(w, json!({"op": "make", "item": note, "days": 1, "request_id": rid}));
    let kept = share_op(w, json!({"op": "list", "item": note}));
    let odd = share_op(w, json!({"op": "make", "item": note, "days": 1, "request_id": "5A".repeat(16)}));
    ck(
        c,
        "S5b 같은 열쇠로 다시 누른 링크 만들기는 링크를 하나만 만든다",
        one.0 == 200
            && two == one
            && kept.1["list"].as_array().map(Vec::len) == Some(1)
            && kept.1["list"][0]["id"] == one.1["id"]
            && odd.0 == 400
            && odd.1["field"] == "request_id",
        json!([one.1, two.1, kept.1, odd.1]),
    );
    share_op(w, json!({"op": "revoke", "id": one.1["id"]}));
    ck(
        c,
        "S6 화면 로그에 링크 글자가 없다",
        !path.is_empty() && !w.hlog().contains(&path[3..]) && w.hlog().contains("share make 200"),
        w.hlog(),
    );
}

/// 공개 쪽 공유 서버(`engram-share`)를 같은 시험 DB 에 띄운다. DB 역할은 만들지 않고 앱 계정으로 붙는다(역할은 클러스터 전체라서).
/// 대시보드 「AI 작업」 카드는 owner 범위(`/rondo/board`)를 읽는다. 화면은 주인 기기일 때만 소유자 토큰 파일(token_dir/<owner_actor>)을
/// 싣는다. 토큰이 없거나 주인 기기가 아니면 API 가 401 이라 카드만 빠지고 대시보드는 그대로 뜬다.
fn owner_cards(c: &mut Checks, w: &World) {
    let card = r#"<section class="card rondo""#;
    let home = |port: u16| {
        let (code, body) = send(port, "GET", "/", None, &[], None);
        (code, body.as_str().unwrap_or("").contains(card))
    };
    let file = w.work.join("tokens").join("user");
    let kept = std::fs::read_to_string(&file).ok();
    let _ = std::fs::remove_file(&file);
    let bare = home(w.local);
    let raw = format!("egt_{}", "4e".repeat(32));
    let sha: String = Sha256::digest(raw.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    w.admin(&format!("select auth.token_new('user', array['owner']::text[], 30, '시험', '{sha}', 'user')"));
    std::fs::create_dir_all(w.work.join("tokens")).unwrap();
    std::fs::write(&file, format!("{raw}\n")).unwrap();
    let was = std::fs::read_to_string(&w.whois_as).unwrap_or_default();
    let local = home(w.local);
    w.who("phone");
    let phone = home(w.tailnet);
    w.who("botbox");
    let bot = home(w.tailnet);
    w.who(&was);
    if let Some(k) = kept {
        std::fs::write(&file, k).unwrap();
    }
    ck(
        c,
        "E75 「AI 작업」 카드는 소유자 기기에서 소유자 토큰으로 읽고, 토큰이 없거나 소유자 기기가 아니면 카드만 빠진다",
        bare == (200, false) && local == (200, true) && phone == (200, true) && bot == (200, false),
        (&bare, &local, &phone, &bot),
    );
}

fn share_server(w: &World) -> (Proc, u16) {
    let port = free_port();
    let mut raw = w.raw.clone();
    raw.insert("share_url".into(), s(&format!("http://127.0.0.1:{port}")));
    let pw = base().db().get("password_file").and_then(toml::Value::as_str).unwrap().to_owned();
    let share: toml::Table = [("user".to_owned(), s(base().db_user())), ("password_file".to_owned(), s(&pw))].into_iter().collect();
    raw.insert("share".into(), toml::Value::Table(share));
    let conf = w.work.join("share.toml");
    std::fs::write(&conf, raw.to_string()).unwrap();
    let mut cmd = Command::new(cargo_bin("engram-share", "engram-share"));
    cmd.args(["--config", &conf.to_string_lossy(), "--db", &w.db.name]).stdout(Stdio::null()).stderr(Stdio::null());
    let mut p = Proc::spawn(&mut cmd);
    wait_port(&mut p, port, Duration::from_secs(10));
    (p, port)
}

/// 받는 링크를 끝까지: 화면(`/share/act`) → API → DB, 그리고 공개 쪽 공유 서버. 셋 다 실행 파일이다.
/// 만들기 → 공개 폼으로 세 줄 보내기 → 받은 줄 → 표에 넣기(힘 뺀 글, 태그, 비밀값은 남김) → 다시 복사·열림 수 → 버리기 → 마감.
/// `share_ops` 가 놓아 둔 소유자 토큰 파일을 쓴다.
fn form_ops(c: &mut Checks, w: &World) {
    let body = "모임 안내\n\n| 이름 | 참석 | 한마디 |\n| --- | --- | --- |\n| 김하나 | 참석 | 케이크 |";
    let note = w.post("/capture", json!({"actor": "user", "source_key": "edit:form", "said_by": "user", "text": "받기", "items": [{"kind": "note", "title": "참석 조사", "body": body}]}))["items"][0]["id"].clone();
    let fields = json!([{"name": "이름", "format": "text", "required": true},
                        {"name": "참석", "format": "select", "options": ["참석", "불참"]},
                        {"name": "한마디", "format": "longtext"}]);
    let made = share_op(w, json!({"op": "form", "item": note, "days": 7, "fields": fields}));
    let path = made.1["path"].as_str().unwrap_or("").to_owned();
    ck(
        c,
        "F1 받는 링크를 만들고 전체 링크를 준다",
        made.0 == 200 && path.len() == 46 && made.1["url"] == format!("https://share.example:8443{path}"),
        &made,
    );

    let (_share, port) = share_server(w);
    let page = http::request(port, "GET", &path, None, &[]);
    let html = page.text();
    ck(
        c,
        "F2 공개 화면은 제목과 칸만 보인다. 노트의 표와 스크립트는 없다",
        page.status == 200
            && html.contains("<h1>참석 조사</h1>")
            && html.contains("name=\"f0\"")
            && !html.contains("김하나")
            && !html.contains("<script"),
        &html,
    );
    let form = [("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")];
    let send_row = |vals: [&str; 3]| {
        let b = vals.iter().enumerate().map(|(i, v)| format!("f{i}={}", q(v))).collect::<Vec<_>>().join("&");
        http::request(port, "POST", &path, Some(b.as_bytes()), &form).status
    };
    let sent = [
        send_row(["홍길동", "참석", "조금 늦어요"]),
        send_row(["이두리", "불참", "[[비밀 노트]] @user | <b>굵게</b> https://x.example ![그림](/img/1)"]),
        send_row(["박셋", "참석", "password = hunter2"]),
    ];
    let rows = share_op(w, json!({"op": "rows", "item": note}));
    let inbox = rows.1["list"][0].clone();
    let before = w.item(&note);
    ck(
        c,
        "F3 공개 폼으로 보낸 세 줄이 받은 줄 함에 있고 노트는 그대로다",
        sent == [303; 3]
            && inbox["rows"].as_array().is_some_and(|r| r.len() == 3)
            && inbox["rows"][0]["vals"] == json!(["홍길동", "참석", "조금 늦어요"])
            && inbox["received"] == 3
            && before["body"] == body,
        (&sent, &rows),
    );
    let put = share_op(w, json!({"op": "accept", "link": made.1["id"], "version": before["version"]}));
    let after = w.item(&note);
    let text = after["body"].as_str().unwrap_or("");
    ck(
        c,
        "F4 표에 넣으면 노트의 표에 줄이 붙는다. 바깥 글의 문법은 힘이 빠지고, 비밀값이 든 줄은 남는다",
        put.0 == 200
            && put.1["accepted"] == 2
            && put.1["held"][0]["rule"] == "password"
            && text.contains("| 김하나 | 참석 | 케이크 |\n| 홍길동 | 참석 | 조금 늦어요 |\n| 이두리 | 불참 | ")
            && text.contains(r"\[\[비밀 노트\]\] \@user \| \<b>굵게\</b> https:\//x.example \!\[그림\](/img/1)")
            && !text.contains("hunter2")
            && after["tags"].as_array().is_some_and(|t| t.contains(&json!("바깥에서 받음")))
            && !w.get(&format!("/links?id={note}")).to_string().contains("비밀 노트"),
        (&put, &after),
    );
    let list = share_op(w, json!({"op": "list", "item": note}));
    let row = list.1["list"][0].clone();
    let re = share_op(w, json!({"op": "refresh", "id": made.1["id"]}));
    ck(
        c,
        "F5 목록에서 받는 링크를 다시 복사하고 열림 수를 본다. 다시 내보내기는 읽는 링크만 된다",
        row["kind"] == "form"
            && row["url"] == made.1["url"]
            && row["views"].as_i64().is_some_and(|n| n >= 1)
            && row["received"] == 3
            && row["pending"] == 1
            && row["stale"].is_null()
            && re.0 == 404
            && http::request(port, "GET", &path, None, &[]).text().contains("name=\"f0\""),
        (&list, &re),
    );
    let held = put.1["held"][0]["id"].clone();
    let drop = share_op(w, json!({"op": "discard", "link": made.1["id"], "rows": [held]}));
    let shut = share_op(w, json!({"op": "close", "id": made.1["id"]}));
    let late = send_row(["늦은이", "참석", ""]);
    let end = share_op(w, json!({"op": "rows", "item": note}));
    ck(
        c,
        "F6 남은 줄을 버리고 마감하면 더 받지 않는다",
        drop.1["discarded"] == 1
            && shut.1["closed"] == true
            && late == 409
            && end.1["list"][0]["rows"] == json!([])
            && end.1["list"][0]["closed_at"].is_string(),
        (&drop, &shut, late, &end),
    );
    ck(c, "F7 화면 로그에 링크 글자가 없다", !w.hlog().contains(&path[3..]) && w.hlog().contains("share accept 200"), w.hlog());
}

/// 기억 화면의 수락(한 줄과 「고른 것 수락」, 둘 다 노트 고치기 iset 으로 확인필요만 뗀다)이 기억 확인 판정
/// (`core.memory_confirm`, 주인 토큰만)을 지난다. 화면은 쓰기에 소유자 토큰(token_dir/<owner_actor>)을 싣는다.
/// 같은 떼기를 봇 토큰으로 API 에 바로 보내면 memory_owner_only(403)다.
#[test]
fn memory_accept_goes_as_owner() {
    let w = World::new();
    let token = |n: &str, actor: &str, scope: &str| {
        let raw = format!("egt_{}", n.repeat(32));
        let sha: String = Sha256::digest(raw.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        w.admin(&format!("select auth.token_new('{actor}', array['{scope}']::text[], 30, '시험', '{sha}', 'user')"));
        raw
    };
    let dir = w.work.join("tokens");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("user"), format!("{}\n", token("6b", "user", "owner"))).unwrap();
    let bot = token("7c", "mybot", "write");
    // 토큰 없이 남긴 기억은 제안이다
    let keep = |n: u32| {
        let out =
            w.post("/remember", json!({"actor": "mybot", "source_key": format!("mem{n}"), "kind": "선호", "title": format!("제안 {n}")}));
        out["items"][0]["id"].clone()
    };
    let (one, two, three) = (keep(1), keep(2), keep(3));
    let tags = |id: &Value| w.item(id)["tags"].clone();
    assert_eq!(tags(&one), json!(["지식", "확인필요"]));
    let accept = |id: &Value| edit(w.local, json!({"op": "iset", "id": id, "version": w.item(id)["version"], "tag_list": ["지식"]}));

    // 봇 토큰으로 API 에 바로 떼면 거절
    let auth = format!("Bearer {bot}");
    let body = json!({"actor": "mybot", "id": three, "expected_version": w.item(&three)["version"], "changes": {"tags": ["지식"]}});
    let (st, out) = send(
        w.api,
        "PUT",
        "/item",
        Some(body.to_string().into_bytes()),
        &[("Content-Type", Some("application/json")), ("Authorization", Some(&auth))],
        None,
    );
    assert_eq!((st, out["error"].as_str()), (403, Some("memory_owner_only")), "{out}");
    assert_eq!(tags(&three), json!(["지식", "확인필요"]));

    // 화면: 한 줄 수락, 그리고 「고른 것 수락」처럼 둘을 이어서
    for id in [&one, &two, &three] {
        let (st, out) = accept(id);
        assert_eq!(st, 200, "{out}");
        assert_eq!(tags(id), json!(["지식"]), "{id}");
    }
    assert_eq!(w.get("/memories")["items"].as_array().unwrap().iter().filter(|m| m["confirmed"] == json!(true)).count(), 3);

    // 「이 기억 대체하며 수락」: 대체 연결(제안 → 확인된 옛 기억)을 남기고 수락하면 옛 기억이 다른 봇에게 안 나간다.
    // 연결만 있고 수락 전이면 옛 기억은 그대로다
    let four = keep(4);
    let row = |id: &Value| w.get("/memories")["items"].as_array().unwrap().iter().find(|m| &m["id"] == id).unwrap().clone();
    let (st, out) = edit(w.local, json!({"op": "supersede", "from": four, "to": one}));
    assert_eq!(st, 200, "{out}");
    assert_eq!((&row(&four)["supersedes"][0]["id"], &row(&one)["hidden"]), (&one, &json!(false)));
    let (st, out) = accept(&four);
    assert_eq!(st, 200, "{out}");
    assert_eq!((tags(&four), &row(&one)["hidden"], &row(&four)["hidden"]), (json!(["지식"]), &json!(true), &json!(false)));
}

/// 프로젝트 페이지의 「저장소」 칸(pset repos)은 주인만 바꾼다(`core.project_repo_guard`). 화면은 쓰기에 소유자 토큰을 실으므로
/// 토큰이 있으면 들어가고, 없으면 API 가 not_owner 로 막는다. 다른 칸(요약)은 그대로 둔다.
#[test]
fn project_repos_field_goes_as_owner() {
    let w = World::new();
    let made = edit(w.local, json!({"op": "pnew", "request_id": "a".repeat(32), "pname": "저장소 칸 시험"}));
    assert_eq!(made.0, 200, "{}", made.1);
    let id = made.1["item"]["id"].clone();
    let set = |repos: &str| edit(w.local, json!({"op": "pset", "id": id, "version": w.item(&id)["version"], "repos": repos}));
    let (st, out) = set("o/a");
    assert_ne!(st, 200, "{out}");
    assert_eq!(w.item(&id)["props"].get("저장소"), None);

    let raw = format!("egt_{}", "6b".repeat(32));
    let sha: String = Sha256::digest(raw.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    w.admin(&format!("select auth.token_new('user', array['owner']::text[], 30, '시험', '{sha}', 'user')"));
    let dir = w.work.join("tokens");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("user"), format!("{raw}\n")).unwrap();
    let (st, out) = set("O/A, o/b");
    assert_eq!(st, 200, "{out}");
    assert_eq!(w.item(&id)["props"]["저장소"], json!(["o/a", "o/b"]));
    let (st, out) = edit(w.local, json!({"op": "pset", "id": id, "version": w.item(&id)["version"], "summary": "요약"}));
    assert_eq!(st, 200, "{out}");
    let (st, out) = set("");
    assert_eq!(st, 200, "{out}");
    assert_eq!(w.item(&id)["props"].get("저장소"), None);
}
