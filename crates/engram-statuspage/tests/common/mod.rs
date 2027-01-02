//! 화면 시험이 함께 쓰는 것. `--calls` 자식, 화면 띄우기, 시계 파일, `md_check`, `fake_tailscale` 이다.
//!
//! 화면 크레이트는 실행 파일뿐이라 시험이 함수를 직접 부르지 못한다. `--calls` 자식에게 JSON 한 줄로 부른다.
//! 실행 파일은 `testing` 기능을 켜 장치의 따로 둔 target 에 빌드한다(`bin()`). 운영 빌드에는 그 기능이 없다.
#![allow(dead_code)]

pub mod board;
pub mod board3;
pub mod editor_dom;
pub mod libretto;
pub mod md_check;
pub mod pages;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream, UdpSocket};
use std::os::fd::FromRawFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use engram_testkit::browser::{Answer, Browser, Page, Req};
use engram_testkit::proc::{Proc, free_port, wait_port};
use engram_testkit::{Tmp, Value, http, json};

/// 보이는 글자와 그 뒤 바탕의 대비. WCAG AA(글자 4.5:1, 큰 글자 3:1)에 못 미치는 것을 돌려준다.
/// 흐리게 한 줄(opacity)과 색을 섞은 바탕(color-mix)까지 합쳐서 잰다.
pub const LOW_CONTRAST: &str = r##"(() => {
  const rgba = text => {
    const n = text.match(/[\d.]+/g).map(Number);
    return [...(text.startsWith('color(') ? n.slice(0, 3).map(v => v * 255) : n.slice(0, 3)), n[3] ?? 1];
  };
  const over = (top, under) => [...top.slice(0, 3).map((v, i) => v * top[3] + under[i] * (1 - top[3])), 1];
  const backdrop = el => {
    const layers = [];
    for (let n = el; n; n = n.parentElement) {
      const c = rgba(getComputedStyle(n).backgroundColor);
      if (c[3] > 0) layers.push(c);
      if (c[3] === 1) break;
    }
    return layers.reverse().reduce((under, top) => over(top, under), [255, 255, 255, 1]);
  };
  const faded = el => {
    let a = 1;
    for (let n = el; n; n = n.parentElement) a *= +getComputedStyle(n).opacity;
    return a;
  };
  const luminance = rgb => {
    const [r, g, b] = rgb.slice(0, 3).map(v => (v /= 255) <= .03928 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4);
    return .2126 * r + .7152 * g + .0722 * b;
  };
  const shown = el => {
    const box = el.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && getComputedStyle(el).visibility !== 'hidden'
      && !el.closest('script,style,noscript,option,optgroup,details:not([open]) > :not(summary)');
  };
  const low = new Map();
  const judge = (el, color, sample) => {
    const style = getComputedStyle(el), px = parseFloat(style.fontSize), back = backdrop(el);
    const fg = rgba(color), ink = over([...fg.slice(0, 3), fg[3] * faded(el)], back);
    const [hi, lo] = [luminance(ink), luminance(back)].sort((a, b) => b - a);
    const ratio = (hi + .05) / (lo + .05);
    if (ratio < (px >= 24 || (px >= 18.66 && +style.fontWeight >= 700) ? 3 : 4.5)) {
      const name = `${el.tagName.toLowerCase()}.${String(el.className).split(' ')[0]}`;
      low.set(`${name} ${color}`, `${name} ${ratio.toFixed(2)}:1 ${px}px "${sample.trim().slice(0, 12)}"`);
    }
  };
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const el = walker.currentNode.parentElement;
    if (walker.currentNode.textContent.trim() && el && shown(el)) judge(el, getComputedStyle(el).color, walker.currentNode.textContent);
  }
  for (const el of document.querySelectorAll('input[placeholder],textarea[placeholder]')) {
    if (shown(el) && !el.value) judge(el, getComputedStyle(el, '::placeholder').color, el.placeholder);
  }
  return [...low.values()];
})()"##;

/// 작업 상태 칩 견본을 지금 화면 `main` 끝에 붙인다. 봇 화면, 개발 보드, 프로젝트 한 장, 할 일 줄이 같은 클래스를 쓴다.
/// 끝의 「완료」는 밝은 화면에서 대비가 모자랐던 초록 글자다(작업일지 종류 칩). 개발 보드 「머지」는 browser_dev_board.rs 가 잰다.
pub const STATE_CHIPS: &str = r#"document.querySelector('main').insertAdjacentHTML('beforeend',
  '<p id="chips">' + ['decision 결정 대기', 'blocked 막힘', 'hold 보류', 'review 검토', 'expired 만료', 'doing 진행']
    .map(c => `<span class="state ${c.split(' ')[0]}">${c.slice(c.indexOf(' ') + 1)}</span>`).join(' ')
  + '</p><ul class="feed"><li class="f-done"><span class="act">완료</span></li></ul>')"#;

/// `testing` 기능(시계 파일, 루프백 tailnet, `--calls`)을 켠 화면 실행 파일. 화면 크레이트는 라이브러리가 없어
/// 자기 자신을 dev 의존으로 넣는 방법을 cargo 가 경고와 함께 무시한다고 알리므로 기능을 켜 따로 빌드한다.
pub fn bin() -> PathBuf {
    engram_testkit::proc::cargo_bin_with("engram-statuspage", "engram-statuspage", &["testing"])
}
/// 화면이 시작할 때 쓰는 줄. 로그를 볼 때 뺀다.
const START_LINE: &str = "engram-statuspage 시작";

/// `--calls` 가 함수 대신 돌려준 실패. 거절(`edits.Refused`)이거나 `KeyError` 같은 예외다.
#[derive(Debug, PartialEq)]
pub enum Fail {
    /// `{"code", "field", "log_note"}`.
    Refused(Value),
    /// 예외 글. 앞 조각이 예외 이름이다(`KeyError: ...`).
    Crash(String),
}

impl Fail {
    /// `(code, field)`. 거절이 아니면 패닉이다.
    pub fn refused(&self) -> (String, Value) {
        match self {
            Fail::Refused(r) => (r["code"].as_str().unwrap_or("").to_owned(), r["field"].clone()),
            Fail::Crash(c) => panic!("거절이 아니라 예외: {c}"),
        }
    }
}

/// `--calls` 자식 하나. 시계 파일과 `HOME` 은 자식마다 따로 둔 임시 폴더에 있다.
pub struct Calls {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
    pub dir: Tmp,
}

impl Calls {
    pub fn new() -> Calls {
        Calls::with_env(&[])
    }

    /// 환경을 더해 띄운다(`PATH` 맨 앞의 가짜 git 등).
    pub fn with_env(env: &[(&str, &str)]) -> Calls {
        let dir = Tmp::new("calls");
        let mut child = Command::new(bin())
            .arg("--calls")
            .env("ENGRAM_TEST_CLOCK", dir.join("clock"))
            .env("HOME", dir.path())
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (input, output) = (child.stdin.take(), BufReader::new(child.stdout.take().unwrap()));
        Calls { child, input, output, dir }
    }

    /// 답 줄을 글 그대로. serde_json 이 읽지 못할 만큼 깊은 값(겹 상한 128)을 다음 부름에 넘길 때 쓴다.
    pub fn text(&mut self, name: &str, args: &str) -> String {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{{\"fn\": {}, \"args\": {args}}}", json!(name)).unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        assert!(!line.is_empty(), "실행 파일이 죽었어요: {name}");
        line
    }

    /// 인자 목록을 JSON 글 그대로 보낸다. 짝 없는 대리 글자(`"\ud800"`)나 큰 수처럼 serde_json 이 못 만드는 값에 쓴다.
    pub fn raw(&mut self, name: &str, args: &str) -> Result<Value, Fail> {
        let line = self.text(name, args);
        let got: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("--calls 답이 JSON 이 아님({e}): {line}"));
        if let Some(v) = got.get("ok") {
            return Ok(v.clone());
        }
        if let Some(r) = got.get("refused") {
            return Err(Fail::Refused(r.clone()));
        }
        Err(Fail::Crash(got["crash"].as_str().unwrap_or("").to_owned()))
    }

    pub fn call(&mut self, name: &str, args: Value) -> Result<Value, Fail> {
        self.raw(name, &args.to_string())
    }

    /// 실패하면 패닉한다.
    pub fn ok(&mut self, name: &str, args: Value) -> Value {
        self.call(name, args).unwrap_or_else(|e| panic!("{name}: {e:?}"))
    }

    /// 시험 시계를 맞춘다. 글이 있으면 그 시각, `None` 이면 진짜 시계다.
    pub fn clock(&self, iso: Option<&str>) {
        set_clock(&self.dir.join("clock"), iso);
    }
}

impl Drop for Calls {
    fn drop(&mut self) {
        drop(self.input.take());
        let _ = self.child.wait();
    }
}

fn set_clock(path: &Path, iso: Option<&str>) {
    match iso {
        Some(t) => std::fs::write(path, t).unwrap(),
        None => drop(std::fs::remove_file(path)),
    }
}

/// `(글, Content-Type, 해시가 지금 것인가)`.
pub type Asset = (String, String, bool);

/// 해시 주소 `/a/…` 의 `(글, Content-Type, 해시가 지금 것인가)`. 실행 파일(`pages.asset`)에 묻고 시험 프로세스 안에 둔다.
pub fn asset(path: &str) -> Option<Asset> {
    static GOT: Mutex<Option<HashMap<String, Option<Asset>>>> = Mutex::new(None);
    let mut got = GOT.lock().unwrap_or_else(|e| e.into_inner());
    let got = got.get_or_insert_with(HashMap::new);
    got.entry(path.to_owned())
        .or_insert_with(|| {
            let v = Calls::new().ok("pages.asset", json!([path]));
            v.as_array().map(|a| (a[0].as_str().unwrap().to_owned(), a[1].as_str().unwrap().to_owned(), a[2].as_bool().unwrap()))
        })
        .clone()
}

/// 노트 목록(`/notes`)의 한 줄 남기기 칸이 보일 때까지 기다린다. 좁은 화면(1200px 아래, 노트 1-7)에서는 칸이 접혀 있어 [+] 단추로 연다.
pub fn note_line(p: &mut Page<'_>) {
    p.wait_for("document.querySelector('form.note[data-line]')");
    if !p.visible("form.note[data-line]") {
        p.wait_shown(".nplus");
        p.click(".nplus");
    }
    p.wait_shown("form.note[data-line] textarea");
}

/// 노트 목록(`/notes`)의 「정렬/거르기」 를 편다(2026-12-21, 목록 머리 줄이기). 정렬, 촘촘하게, 쓴 사람, 거르기, 끊긴 링크, 기억, 틀 관리가 그 안에 접혀 있다.
/// 화면을 새로 열면 다시 접혀 있다. 칩을 눌러 펴고 접는 것은 `browser_notes_head` 가 본다.
#[allow(dead_code)]
pub fn note_opts(p: &mut Page<'_>) {
    p.wait_for("document.querySelector('.nbar details.nopt')");
    p.eval("document.querySelector('.nbar details.nopt').open = true");
    p.wait_shown(".nopts .nsort > summary");
}

/// 해시 주소의 CSS·스크립트를 화면처럼 답하는 Chrome. 탭의 처리기는 페이지와 API 만 답하면 된다.
pub fn browser() -> Browser {
    let mut b = Browser::launch();
    b.serve_first(|r: &Req| {
        let path = r.pathname();
        path.starts_with("/a/").then(|| match asset(path) {
            Some((text, ctype, now)) => {
                // 화면과 같은 머리: 지금 해시면 오래 두고, 아니면 저장하지 않는다
                let mut r = engram_testkit::fake::Reply::bytes(200, &ctype, text);
                r.headers.push(("Cache-Control".into(), if now { "private, max-age=31536000, immutable" } else { "no-store" }.into()));
                Answer::Reply(r)
            }
            None => Answer::text(404, "not found"),
        })
    });
    b
}

/// 화면 CSS 를 `mark`(`@media` 머리)가 처음 나오는 데서 (앞, 뒤)로 가른다. 공용 부품(engram-ui)에도 좁은 화면 구간이 있어 그 뒤에서 찾는다.
pub fn split_own<'a>(css: &'a str, mark: &str) -> (&'a str, &'a str) {
    let shared = engram_ui::minify(engram_ui::CSS);
    let own = css.find(&shared).expect("공용 부품이 화면 CSS 에 그대로 있다") + shared.len();
    let at = own + css[own..].find(mark).unwrap_or_else(|| panic!("{mark}"));
    (&css[..at], &css[at + mark.len()..])
}

/// 페이지의 `<link rel="stylesheet" href="/a/…">` 와 `<script src="/a/…"></script>` 를 그 글을 담은 `<style>`·`<script>` 로 바꾼다.
/// 페이지 글에서 스크립트·CSS 를 잘라 읽는 시험이 쓴다(해시 주소로 옮기기 전과 같은 글을 본다).
/// 머리에 싣는 움직임 글(motion.js)만 `<script data-motion>` 으로 적어, 첫 `<script>` 가 그 화면의 글인 것은 그대로다.
pub fn inlined(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    loop {
        let css = rest.find(r#"<link rel="stylesheet" href=""#);
        let js = rest.find(r#"<script src=""#);
        let (at, open, close, tail) = match (css, js) {
            (Some(c), j) if j.is_none_or(|j| c < j) => (c, r#"<link rel="stylesheet" href=""#, "<style>", r#"">"#),
            (_, Some(j)) => (j, r#"<script src=""#, "<script>", r#""></script>"#),
            _ => break,
        };
        out += &rest[..at];
        let from = at + open.len();
        let len = rest[from..].find(tail).unwrap();
        let path = &rest[from..from + len];
        let (text, _, _) = asset(path).unwrap_or_else(|| panic!("없는 파일: {path}"));
        out += if path.starts_with("/a/motion.") { "<script data-motion>" } else { close };
        out += &text;
        out += if close == "<style>" { "</style>" } else { "</script>" };
        rest = &rest[from + len + tail.len()..];
    }
    out + rest
}

/// 띄운 화면. 값이 사라질 때 멈춘다.
pub struct Screen {
    /// 127.0.0.1 쪽.
    pub local: u16,
    /// 시험 tailnet 쪽(`ENGRAM_TEST_TAILNET_PORT`). 손님 주소는 127.0.0.1 이어도 tailnet 처리기가 받는다.
    pub tailnet: u16,
    pub work: Tmp,
    _proc: Proc,
}

impl Screen {
    /// 설정 `raw` 에 시험 자리(포트, 가짜 DB, 임시 폴더)를 더해 띄우고 두 포트가 열릴 때까지 기다린다.
    /// `status` 는 `ENGRAM_TEST_STATUS` 로 줄 JSON 글이다. 로그(표준 출력, 오류)는 `log` 에 덧붙인다.
    pub fn start(raw: &toml::Table, status: Option<&str>, log: &Path, env: &[(&str, &Path)]) -> Screen {
        let work = Tmp::new("screen");
        let (local, tailnet) = (free_port(), free_port());
        let mut config = raw.clone();
        let text = |s: &str| toml::Value::String(s.to_owned());
        let table = |rows: &[(&str, toml::Value)]| toml::Value::Table(rows.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect());
        let at = |p: &str| text(&work.join(p).to_string_lossy());
        config.insert("status_url".into(), text(&format!("http://127.0.0.1:{local}")));
        config.insert("db".into(), table(&[("name", text("fakedb")), ("pg_bin", at("pg-없음"))]));
        config.insert(
            "paths".into(),
            table(&[("state_dir", at("state")), ("backup_dir", at("backup")), ("tmp_dir", at("tmp")), ("log_dir", at("logs"))]),
        );
        // 복원 점검 단추가 띄우는 점검은 없는 pg_bin 에서 멈춘다. 그래도 운영 점검 DB 이름이 시험에 나오지 않게 한다
        config.insert("restore_check".into(), table(&[("scratch_db", text("rt_screen_unused"))]));
        let conf = work.join("engram.toml");
        std::fs::write(&conf, config.to_string()).unwrap();
        let out = std::fs::OpenOptions::new().create(true).append(true).open(log).unwrap();
        let mut cmd = Command::new(bin());
        cmd.arg("--config")
            .arg(&conf)
            .env("ENGRAM_TEST_CLOCK", work.join("clock"))
            .env("ENGRAM_TEST_TAILNET_PORT", tailnet.to_string())
            .env("HOME", work.path())
            .envs(env.iter().copied())
            .stdout(out.try_clone().unwrap())
            .stderr(out);
        if let Some(s) = status {
            std::fs::write(work.join("status.json"), s).unwrap();
            cmd.env("ENGRAM_TEST_STATUS", work.join("status.json"));
        }
        let mut p = Proc::spawn(&mut cmd);
        for port in [local, tailnet] {
            wait_port(&mut p, port, Duration::from_secs(10));
        }
        Screen { local, tailnet, work, _proc: p }
    }

    pub fn port(&self, local: bool) -> u16 {
        if local { self.local } else { self.tailnet }
    }

    pub fn clock(&self, iso: Option<&str>) {
        set_clock(&self.work.join("clock"), iso);
    }
}

/// 화면 로그에서 시작 줄을 뺀다.
pub fn log(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.split_inclusive('\n').filter(|l| !l.contains(START_LINE)).collect()
}

/// 화면은 틀 여럿을 `/projects?subkinds=project,client,…[&all=1]` 한 번에 묻는다. 가짜 API 는 틀마다 적어 둔 길
/// (`/projects`, `/projects?subkind=client`, `…&all=1`)을 모아 `{틀: 목록}` 으로 답한다. 한 틀이라도 실패하면 앞에서부터 첫 실패를,
/// 적어 두지 않은 틀이 있으면 `None`(없는 길)이다. 다른 길도 `None` 이다.
pub fn combined_projects(path: &str, look: impl Fn(&str) -> Option<(u16, Value)>) -> Option<(u16, Value)> {
    let rest = path.strip_prefix("/projects?subkinds=")?;
    // 영역 이름표(`labels=1`, 저장소 탭)는 줄마다 적어 둔 area_path 를 그대로 돌려준다
    let rest = rest.strip_suffix("&labels=1").unwrap_or(rest);
    let (kinds, all) = match rest.split_once('&') {
        Some((kinds, "all=1")) => (kinds, true),
        Some(_) => return None,
        None => (rest, false),
    };
    let mut out = serde_json::Map::new();
    for k in kinds.split(',') {
        let one = match (k, all) {
            ("project", false) => "/projects".to_owned(),
            ("project", true) => "/projects?all=1".to_owned(),
            (k, false) => format!("/projects?subkind={k}"),
            (k, true) => format!("/projects?subkind={k}&all=1"),
        };
        // 사람, 장소(088)와 서랍은 적어 두지 않았으면 빈 목록이다. 옛 시험의 길을 다 고치지 않는다
        let (code, v) = match look(&one) {
            Some(got) => got,
            None if matches!(k, "person" | "place" | "drawer") => (200, Value::Array(Vec::new())),
            None => return None,
        };
        if code != 200 {
            return Some((code, v));
        }
        out.insert(k.to_owned(), v);
    }
    Some((200, Value::Object(out)))
}

/// `http.client` 의 `request` 가 보내는 바이트. `Host`(머리에 없으면), `Accept-Encoding: identity`, 준 머리,
/// `Content-Length`(본문이 있거나 POST, PUT, PATCH 면) 순이다.
pub fn request(port: u16, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> Vec<u8> {
    let mut req = format!("{method} {path} HTTP/1.1\r\n");
    if !headers.iter().any(|h| h.0.eq_ignore_ascii_case("Host")) {
        req.push_str(&format!("Host: 127.0.0.1:{port}\r\n"));
    }
    req.push_str("Accept-Encoding: identity\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if body.is_some() || ["POST", "PUT", "PATCH"].contains(&method) {
        req.push_str(&format!("Content-Length: {}\r\n", body.map_or(0, <[u8]>::len)));
    }
    req.push_str("\r\n");
    let mut bytes = req.into_bytes();
    bytes.extend_from_slice(body.unwrap_or_default());
    bytes
}

/// `(상태, 본문)`. 본문은 JSON 이면 그 값, 아니면 글이다.
pub fn answer(r: &http::Resp) -> (u16, Value) {
    (r.status, serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(r.text())))
}

/// 요청을 보내고 `(상태, 본문)` 을 받는다.
pub fn send(port: u16, method: &str, path: &str, body: Option<&[u8]>, headers: &[(&str, &str)]) -> (u16, Value) {
    answer(&http::raw(port, &request(port, method, path, body, headers)))
}

/// 날것 요청 머리.
pub fn head(port: u16, method: &str, path: &str, headers: &[(&str, &str)], length: Option<usize>) -> Vec<u8> {
    let mut lines = vec![format!("{method} {path} HTTP/1.1"), format!("Host: 127.0.0.1:{port}")];
    lines.extend(headers.iter().map(|(k, v)| format!("{k}: {v}")));
    lines.extend(length.map(|n| format!("Content-Length: {n}")));
    (lines.join("\r\n") + "\r\n\r\n").into_bytes()
}

/// 연결을 끝까지 읽는다.
pub fn read_all(s: &mut TcpStream) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    out
}

/// 날것 응답의 `(상태, JSON 또는 글)`.
pub fn answer_of(raw: &[u8]) -> (u16, Value) {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(raw.len());
    let top = String::from_utf8_lossy(&raw[..end]);
    let code = top.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let body = raw.get(end + 4..).unwrap_or_default();
    (code, serde_json::from_slice(body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(body).into_owned())))
}

/// 127.0.0.1 에 연결한다. `source` 가 있으면 그 주소에서 나간다.
pub fn connect(port: u16, source: Option<Ipv4Addr>) -> TcpStream {
    engram_testkit::proc::assert_not_live(port);
    let Some(src) = source else { return TcpStream::connect(("127.0.0.1", port)).unwrap() };
    let addr = |ip: Ipv4Addr, port: u16| libc::sockaddr_in {
        // 리눅스의 sockaddr_in 에는 이 칸이 없다
        #[cfg(target_os = "macos")]
        sin_len: size_of::<libc::sockaddr_in>() as u8,
        sin_family: libc::AF_INET as libc::sa_family_t,
        sin_port: port.to_be(),
        sin_addr: libc::in_addr { s_addr: u32::from(ip).to_be() },
        sin_zero: [0; 8],
    };
    let (from, to) = (addr(src, 0), addr(Ipv4Addr::LOCALHOST, port));
    let len = size_of::<libc::sockaddr_in>() as libc::socklen_t;
    // SAFETY: 새 소켓 번호를 만들고, 넘긴 주소 칸은 이 함수 안에 살아 있다. 실패하면 닫고 패닉한다
    unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        assert!(fd >= 0, "socket");
        let stream = TcpStream::from_raw_fd(fd);
        assert_eq!(libc::bind(fd, (&raw const from).cast(), len), 0, "bind {src}");
        assert_eq!(libc::connect(fd, (&raw const to).cast(), len), 0, "connect 127.0.0.1:{port}");
        stream
    }
}

/// 이 기기의 127.0.0.1 아닌 주소. 여기서 나간 연결은 127.0.0.1 로 들어와도 손님 주소가 이것이다.
pub fn own_address() -> Ipv4Addr {
    let s = UdpSocket::bind("0.0.0.0:0").unwrap();
    s.connect("10.255.255.255:1").unwrap();
    match s.local_addr().unwrap().ip() {
        std::net::IpAddr::V4(ip) => ip,
        other => panic!("IPv4 가 아님: {other}"),
    }
}

/// 가짜 tailscale. 시뮬레이션도 쓰므로 testkit 에 있다.
pub fn fake_tailscale(dir: &Path) -> PathBuf {
    engram_testkit::fake::tailscale(dir)
}

pub fn executable(path: &Path) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// `html.escape(s)`.
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

/// `unicodedata.normalize("NFD", s)`.
// ponytail: 한글 음절만 푼다. 시험 글에 다른 합성 글자가 없다
pub fn nfd(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let n = u32::from(c);
        if !(0xAC00..=0xD7A3).contains(&n) {
            out.push(c);
            continue;
        }
        let i = n - 0xAC00;
        out.extend([0x1100 + i / 588, 0x1161 + i % 588 / 28].into_iter().filter_map(char::from_u32));
        if i % 28 != 0 {
            out.extend(char::from_u32(0x11A7 + i % 28));
        }
    }
    out
}

/// `json.dumps(v)`. ASCII 밖 글자를 `\uXXXX` 로 쓴다(ensure_ascii). 본문 크기를 `json.dumps` 에 맞춘다.
pub fn ascii_json(v: &Value) -> String {
    let mut out = String::new();
    for c in v.to_string().chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0; 2];
            for u in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

/// `{**base, **over}`. 있던 열쇠는 제자리에서 바뀐다.
pub fn with(base: &Value, over: Value) -> Value {
    let mut out = base.clone();
    for (k, v) in over.as_object().unwrap() {
        out[k] = v.clone();
    }
    out
}

/// `{k: v for k, v in base.items() if k != key}`.
pub fn without(base: &Value, key: &str) -> Value {
    let mut out = base.clone();
    out.as_object_mut().unwrap().shift_remove(key);
    out
}

/// 화면의 칸·드롭다운·주 단추가 공용 모양인지(2026-12-01). main 의 보이는 select 는 기본 모양을 끄고 공용 화살표를 그리고,
/// 보이는 한 줄 입력 칸·드롭다운은 `--ctl-l` 높이, `button.pri` 는 주 단추 색이다. `{bad: [...], n: 잰 칸 수}`.
pub const FIELDS_LOOK: &str = r#"(() => {
  const css = getComputedStyle(document.documentElement);
  const ctl = parseFloat(css.getPropertyValue('--ctl-l'));
  const shown = el => el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden';
  const name = el => el.tagName.toLowerCase() + (el.name ? `[${el.name}]` : '') + (el.className ? `.${el.className}` : '');
  const bad = [];
  let n = 0;
  for (const s of document.querySelectorAll('main select')) {
    if (!shown(s)) continue;
    if (getComputedStyle(s).appearance !== 'none') bad.push(`${name(s)}: 기본 화살표`);
    if (getComputedStyle(s).backgroundImage === 'none') bad.push(`${name(s)}: 공용 화살표가 없다`);
  }
  for (const el of document.querySelectorAll('main :is(input:not([type=checkbox],[type=radio],[type=file],[type=hidden],[type=range],[type=color]),select)')) {
    if (!shown(el)) continue;
    n++;
    const h = el.getBoundingClientRect().height;
    if (Math.abs(h - ctl) > .5) bad.push(`${name(el)}: 높이 ${h}`);
  }
  const action = css.getPropertyValue('--action').trim();
  for (const b of document.querySelectorAll('main button.pri')) {
    if (!shown(b)) continue;
    const probe = document.createElement('i');
    probe.style.color = action;
    document.body.append(probe);
    const want = getComputedStyle(probe).color;
    probe.remove();
    if (getComputedStyle(b).backgroundColor !== want) bad.push(`${name(b)}: 주 단추 색이 아니다`);
  }
  return {bad, n};
})()"#;
