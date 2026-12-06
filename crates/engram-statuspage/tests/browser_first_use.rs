//! 빈 DB 걷기(첫 이용자 길, 2026-12-06). 마이그레이션만 한 빈 DB 에 API 와 화면을 띄우고, Chrome 으로 화면만 눌러
//! 회계 첫 내역과 원고 첫 장면까지 간다. 시험 준비(소유자 토큰 발급) 말고는 CLI 나 API 를 직접 부르지 않는다.
//! 화면만으로 못 가면(계정이 없어 저장이 안 되거나, 틀이 없어 원고를 못 만들면) 실패한다.
//!
//! 브라우저의 요청은 시험이 받아 127.0.0.1 의 화면 서버로 그대로 넘긴다(주인 기기 요청이라 고치기가 열린다).
//! 폰 폭(360)에서도 시작 화면과 계정 화면이 가로로 넘치지 않는지 본다.

mod common;

use std::fs::File;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use engram_testkit::browser::{Answer, Asserts, Page, Req, View};
use engram_testkit::db::{TestDb, base};
use engram_testkit::fake::Reply;
use engram_testkit::proc::{Proc, cargo_bin, free_port, wait_port};
use engram_testkit::time::Dt;
use engram_testkit::{Checks, Tmp, http, json};
use sha2::{Digest, Sha256};

const SITE: &str = "http://engram.test";

fn s(v: &str) -> toml::Value {
    toml::Value::String(v.to_owned())
}

/// 빈 DB, API, 화면. 소유자(user) 토큰 하나만 DB 와 token_dir 에 둔다(장부는 소유자 토큰으로만 읽는다).
struct World {
    db: TestDb,
    api: u16,
    local: u16,
    hlog: std::path::PathBuf,
    _work: Tmp,
    _screen: Proc,
    _api: Proc,
}

impl World {
    fn new() -> World {
        let db = TestDb::migrated("first_use");
        let work = Tmp::new("first-use");
        let (api, local, tailnet) = (free_port(), free_port(), free_port());
        let tokens = work.join("tokens");
        std::fs::create_dir_all(&tokens).unwrap();
        let raw_token = format!("egt_{}", "ab".repeat(32));
        let sha: String = Sha256::digest(raw_token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        db.admin(&format!("select auth.token_new('user', array['owner']::text[], 30, '시험', '{sha}', 'user')"));
        std::fs::write(tokens.join("user"), format!("{raw_token}\n")).unwrap();
        let mut raw = base().raw.clone();
        raw.remove("mirror");
        let w = |p: &Path| s(&p.to_string_lossy());
        for (k, v) in [
            ("engram_url", s(&format!("http://127.0.0.1:{api}"))),
            ("status_url", s(&format!("http://127.0.0.1:{local}"))),
            ("engram_allowed_hosts", toml::Value::Array(Vec::new())),
            ("engram_actors", toml::Value::Array(vec![s("user")])),
            ("owner_actor", s("user")),
            ("token_dir", w(&tokens)),
        ] {
            raw.insert(k.into(), v);
        }
        raw["db"].as_table_mut().unwrap().insert("name".into(), s(&db.name));
        let paths = raw.entry("paths").or_insert_with(|| toml::Value::Table(Default::default())).as_table_mut().unwrap();
        for k in ["state_dir", "backup_dir", "tmp_dir", "log_dir"] {
            paths.insert(k.into(), w(work.path()));
        }
        let status: toml::Table =
            [("tailnet".to_owned(), toml::Value::Boolean(false)), ("tailscale_bin".to_owned(), w(&common::fake_tailscale(work.path())))]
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
            .stderr(File::create(work.join("api.log")).unwrap());
        let mut a = Proc::spawn(&mut cmd);
        wait_port(&mut a, api, Duration::from_secs(10));
        let hlog = work.join("statuspage.log");
        let out = File::create(&hlog).unwrap();
        let mut cmd = Command::new(common::bin());
        cmd.arg("--config")
            .arg(&conf)
            .env("ENGRAM_TEST_TAILNET_PORT", tailnet.to_string())
            .env("HOME", work.path())
            .stdout(out.try_clone().unwrap())
            .stderr(out);
        let mut p = Proc::spawn(&mut cmd);
        wait_port(&mut p, local, Duration::from_secs(10));
        World { db, api, local, hlog, _work: work, _screen: p, _api: a }
    }
}

/// 브라우저 요청 하나를 화면 서버로 넘기고 그 답을 돌려준다. 머리는 고치기에 쓰는 둘만 넘긴다.
fn forward(port: u16, r: &Req) -> Answer {
    let mut head = format!("{} {} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n", r.method, r.path());
    for (k, v) in &r.headers {
        if k.eq_ignore_ascii_case("x-engram-edit") || k.eq_ignore_ascii_case("content-type") {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", r.body.len()));
    let mut conn = TcpStream::connect(("127.0.0.1", port)).unwrap();
    conn.set_read_timeout(Some(Duration::from_secs(40))).unwrap();
    conn.write_all(head.as_bytes()).unwrap();
    conn.write_all(&r.body).unwrap();
    let mut got = Vec::new();
    let _ = conn.read_to_end(&mut got);
    let end = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(got.len());
    let top = String::from_utf8_lossy(&got[..end]).into_owned();
    let code = top.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(502);
    let header = |name: &str| {
        top.lines()
            .skip(1)
            .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_owned()))
    };
    let mut body = got.get(end + 4..).unwrap_or_default().to_vec();
    if header("transfer-encoding").is_some_and(|t| t.eq_ignore_ascii_case("chunked")) {
        let (mut out, mut rest) = (Vec::new(), body.as_slice());
        while let Some(i) = rest.windows(2).position(|w| w == b"\r\n") {
            let n = usize::from_str_radix(String::from_utf8_lossy(&rest[..i]).trim(), 16).unwrap_or(0);
            if n == 0 {
                break;
            }
            out.extend_from_slice(&rest[i + 2..i + 2 + n]);
            rest = &rest[i + 2 + n + 2..];
        }
        body = out;
    }
    let mut reply = Reply::bytes(code, &header("content-type").unwrap_or_else(|| "text/plain".to_owned()), body);
    if let Some(to) = header("location") {
        reply.headers.push(("Location".into(), to));
    }
    Answer::Reply(reply)
}

fn open<'b>(b: &'b mut engram_testkit::browser::Browser, view: View, port: u16) -> Page<'b> {
    b.page(view, move |r: &Req| if r.url.starts_with(SITE) { forward(port, r) } else { Answer::Abort })
}

/// `FIRST_USE_SHOTS=<폴더>` 면 그 주소를 확인 폭 넷(360, 768, 1180, 1440)으로 png 로 남긴다(PR 에 붙이는 캡처).
fn shots(b: &mut engram_testkit::browser::Browser, port: u16, url: &str, wait: &str, name: &str) {
    let Ok(dir) = std::env::var("FIRST_USE_SHOTS") else { return };
    use base64::Engine;
    for (wide, view) in [
        (360, View::new(360, 800).phone()),
        (768, View::new(768, 1024).phone()),
        (1180, View::new(1180, 820)),
        (1440, View::new(1440, 900)),
    ] {
        let mut p = open(b, view, port);
        p.goto(url);
        p.wait_shown(wait);
        let v = p.call("Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": true}));
        let png = base64::engine::general_purpose::STANDARD.decode(v["data"].as_str().unwrap()).unwrap();
        std::fs::write(format!("{dir}/{name}-{wide}.png"), png).unwrap();
    }
}

/// 가로 넘침이 없다.
fn fits(p: &mut Page<'_>) -> bool {
    p.eval("document.documentElement.scrollWidth <= innerWidth + 1").as_bool().unwrap_or(false)
}

#[test]
fn empty_db_reaches_first_entry_and_first_scene() {
    let w = World::new();
    let mut c = Checks::new("browser_first_use.rs");
    let mut b = common::browser();
    let month = Dt::now_kst().fmt("%Y-%m");

    // 회계: 계정이 없으면 입력 칸 대신 시작 세트 단추 하나. 폰 폭에서도 넘치지 않는다
    let mut p = open(&mut b, View::new(360, 800).phone(), w.local);
    p.goto(&format!("{SITE}/ledger"));
    p.wait_shown("main .lsheet");
    let mut a = Asserts::default();
    a.ok(p.visible("button[data-act=starter]"), "계정이 없으면 시작 세트 단추가 보인다");
    a.eq(p.count("form.ladd"), 0, "적을 수 없는 입력 칸은 내지 않는다");
    a.ok(fits(&mut p), "폰 폭에서 가로로 넘치지 않는다");
    a.check(&mut c, "빈 회계 첫 화면");
    drop(p);
    shots(&mut b, w.local, &format!("{SITE}/ledger"), "button[data-act=starter]", "ledger-start");

    let mut p = open(&mut b, View::new(1280, 900), w.local);
    p.goto(&format!("{SITE}/ledger"));
    p.wait_shown("button[data-act=starter]");
    p.click("button[data-act=starter]");
    p.wait_shown("form.ladd");
    let mut a = Asserts::default();
    let picks = p.eval(
        "({acc: [...document.querySelectorAll('form.ladd select[name=account] optgroup option')].map(o => o.textContent), \
          ent: [...document.querySelectorAll('form.ladd select[name=entity] option')].map(o => o.textContent)})",
    );
    a.eq(picks, json!({"acc": ["통장", "현금", "카드"], "ent": ["선택 안 함", "개인"]}), "시작 세트로 통장, 카드와 개인이 생긴다");
    a.check(&mut c, "시작 세트 만들기");

    // 첫 내역: 금액, 분류만 넣고 저장(통장은 첫 것이 골라져 있지 않으니 고른다)
    p.fill("form.ladd input[name=amount]", "12000");
    p.eval(
        "(() => { const f = document.querySelector('form.ladd'); f.elements.account.value = 'AST.BANK'; \
          f.elements.category.value = 'EXP.FOOD'; f.elements.category.dispatchEvent(new Event('change', {bubbles: true})); return true })()",
    );
    p.click("form.ladd button[type=submit].pri");
    p.wait_shown("main ul.ltxs li.ltx");
    let mut a = Asserts::default();
    a.ok(p.text("main ul.ltxs li.ltx").contains("식비"), "첫 내역이 이번 달 목록에 보인다");
    let txns = http::call(w.api, "GET", &format!("/ledger/txns?month={month}"), None);
    a.eq(txns.0, 401, "API 를 직접 읽으려면 토큰이 있어야 한다(화면은 소유자 토큰으로 읽었다)");
    a.check(&mut c, "첫 내역 저장");

    // 개인/사업 추가: 계정 화면의 칸으로 사업 하나를 더한다
    p.goto(&format!("{SITE}/ledger/accounts"));
    p.wait_shown("form.lentnew");
    p.fill("form.lentnew input[name=name]", "작은 가게");
    p.eval("(() => { document.querySelector('form.lentnew select[name=kind]').value = 'business'; return true })()");
    p.click("form.lentnew button.pri");
    p.wait_for("[...document.querySelectorAll('.lents li.lent b')].some(b => b.textContent === '작은 가게')");
    let mut a = Asserts::default();
    a.eq(
        w.db.admin("select string_agg(code || ' ' || name || ' ' || kind, ', ' order by code collate \"C\") from ledger.entities"),
        "biz 작은 가게 business, home 개인 household".to_owned(),
        "개인/사업이 DB 에 생긴다(코드는 화면이 짓는다)",
    );
    a.check(&mut c, "개인/사업 추가");
    drop(p);
    shots(&mut b, w.local, &format!("{SITE}/ledger/accounts"), "form.lentnew", "ledger-accounts");
    let mut p = open(&mut b, View::new(1280, 900), w.local);

    // 마감: 내역이 있는 이번 달은 마감 단추가 켜지고, 내역이 없는 다음 달은 꺼진다
    let next = {
        let (y, m): (i32, i32) = (month[..4].parse().unwrap(), month[5..].parse().unwrap());
        if m == 12 { format!("{}-01", y + 1) } else { format!("{y}-{:02}", m + 1) }
    };
    let mut a = Asserts::default();
    for (m, on) in [(month.as_str(), true), (next.as_str(), false)] {
        p.goto(&format!("{SITE}/ledger/close?month={m}"));
        p.wait_shown("main .lclose");
        let off = p.eval("document.querySelector('button[data-act=lock]').disabled").as_bool();
        a.eq(off, Some(!on), format!("{m} 마감 단추"));
    }
    a.check(&mut c, "0건인 달은 마감 단추를 끈다");

    // 원고: 틀이 없는 빈 DB 에서 「원고 만들기」가 틀을 먼저 준비하고 새 원고로 간다
    p.goto(&format!("{SITE}/write"));
    p.wait_shown("main form.pnew");
    p.fill("main form.pnew input[name=pname]", "첫 원고");
    p.click("main form.pnew button.pri");
    p.wait_shown(".wfirst button[data-wfirst]");
    let mut a = Asserts::default();
    a.eq(
        w.db.admin("select string_agg(name, ', ' order by name collate \"C\") from core.types where name in ('원고', '원고 글', '자료집')"),
        "원고, 원고 글, 자료집".to_owned(),
        "화면이 원고 틀을 준비했다",
    );
    a.check(&mut c, "틀 없는 DB 에서 원고 만들기");
    let book = p.eval("location.href").as_str().unwrap_or_default().to_owned();
    drop(p);
    shots(&mut b, w.local, &book, ".wfirst button[data-wfirst]", "write-empty");
    let mut p = open(&mut b, View::new(1280, 900), w.local);
    p.goto(&book);
    p.wait_shown(".wfirst button[data-wfirst]");

    // 빈 원고의 「첫 장면 쓰기」: 장과 장면을 만들고 그 장면의 본문으로 간다
    p.click(".wfirst button[data-wfirst]");
    p.wait_for("location.search.includes('view=text')");
    p.wait_shown("form.iedit.doc");
    let mut a = Asserts::default();
    a.ok(p.text("main").contains("첫 장면"), "장면 화면이 열린다");
    a.eq(
        w.db.admin(
            "select string_agg(i.title || ' ' || (i.props ->> 'role'), ', ' order by i.id) from core.items i \
             where i.kind = 'note' and i.props ? 'role'",
        ),
        "1장 chapter, 첫 장면 scene".to_owned(),
        "장 하나와 장면 하나",
    );
    a.check(&mut c, "첫 장면 쓰기");
    drop(p);

    // 실패하면 화면 로그가 원인을 말해 준다(Checks 가 끝에 실패를 알린다)
    eprintln!("화면 로그:\n{}", std::fs::read_to_string(&w.hlog).unwrap_or_default());
}
