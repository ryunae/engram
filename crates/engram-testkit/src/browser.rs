//! Chrome 을 `--remote-debugging-pipe` 로 띄워 CDP 를 직접 보낸다.
//!
//! - 파이프: 자식의 fd 3 은 Chrome 이 읽고(우리가 쓴다) fd 4 는 Chrome 이 쓴다(우리가 읽는다). 메시지는 JSON 하나 + NUL.
//! - `Page` 하나가 Playwright 의 `newContext` + `newPage` 다. 새 브라우저 문맥이고, 모든 요청을 가로채 시험의 처리기가 답한다
//!   (`context.route('**/*')`). 호스트 이름 풀기도 막아 바깥 인터넷에 나가지 않는다.
//! - Chrome 은 시험 실행 파일 하나에 한 번에 하나만 띄운다(16GB 맥). 사용자 폴더는 `Tmp` 새 폴더다(사용자 프로필을 쓰지 않는다).
//! - 기다림은 모두 `WAIT`(30초, Playwright 기본값) 한도다. 넘으면 무엇을 기다렸는지 적고 패닉한다.
//! - Chrome 경로는 `ENGRAM_CHROME`, 없으면 Playwright 캐시의 가장 새 `chrome-headless-shell`(Dock 에 안 뜬다), 그것도 없으면
//!   `MAC_CHROME`. 파일이 없으면 이유를 적고 실패한다(건너뛰지 않는다).
//! - Chrome 의 오류 출력은 사용자 폴더의 `stderr.log` 에 받는다. 시험이 실패하면 끝부분과 Chrome 의 끝난 까닭을 함께 보여 준다.
//! - 움직임은 기본으로 줄인다(`View::new` 의 `prefers-reduced-motion: reduce`). 전환 도중에 크기를 재면 결과가 갈리기 때문이다.
//!   움직임 자체를 보는 시험만 `View::motion` 으로 켠다.

use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Display};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};

pub use crate::fake::Reply;
use crate::{Checks, Tmp};

pub const MAC_CHROME: &str = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
pub const WAIT: Duration = Duration::from_secs(30);

/// Playwright 가 headless Chromium 에 주는 것 가운데 화면과 시간에 닿는 것, 그리고 바깥에 나가지 않게 하는 것.
const ARGS: &[&str] = &[
    "--headless=new",
    "--remote-debugging-pipe",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-gpu",
    "--hide-scrollbars",
    "--mute-audio",
    "--use-mock-keychain",
    "--disable-extensions",
    "--disable-sync",
    "--disable-default-apps",
    "--disable-component-update",
    "--disable-background-networking",
    "--disable-background-timer-throttling",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--host-resolver-rules=MAP * ~NOTFOUND",
    // 마우스가 있는 기기로 띄운다(hover:hover, pointer:fine). 마우스가 안 달린 리눅스에서는 Chrome 이 hover:none 으로 떠서
    // `@media (hover:hover)` 안의 규칙이 빠진다. 터치 보기(`View::phone`)는 터치 흉내가 이 값을 덮는다
    "--blink-settings=primaryHoverType=2,availableHoverTypes=2,primaryPointerType=4,availablePointerTypes=4",
];

/// `cache` 안에서 판 번호가 가장 큰 `chrome-headless-shell`.
fn headless_shell(cache: &Path) -> Option<PathBuf> {
    std::fs::read_dir(cache)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n: u32 = e.file_name().to_str()?.strip_prefix("chromium_headless_shell-")?.parse().ok()?;
            let exe = e.path().join("chrome-headless-shell-mac-arm64/chrome-headless-shell");
            exe.is_file().then_some((n, exe))
        })
        .max()
        .map(|(_, exe)| exe)
}

fn default_chrome() -> String {
    std::env::var_os("HOME")
        .and_then(|h| headless_shell(&Path::new(&h).join("Library/Caches/ms-playwright")))
        .map_or_else(|| MAC_CHROME.into(), |p| p.display().to_string())
}

static ONE: Mutex<()> = Mutex::new(());

/// `Browser::serve_first` 의 처리기.
type First = Box<dyn FnMut(&Req) -> Option<Answer>>;

/// 띄운 Chrome. 값이 사라질 때 `Browser.close` 를 보내고 기다리며, 안 끝나면 죽인다. 폴더는 `Tmp` 가 지운다.
pub struct Browser {
    child: Child,
    tx: File,
    rx: File,
    buf: Vec<u8>,
    next: u64,
    replies: HashMap<u64, Value>,
    quiet: HashSet<u64>,
    /// Chrome 의 오류 출력(`stderr`)을 받는 파일.
    log: PathBuf,
    /// 오류 출력 끝을 이미 보였나(두 번 찍지 않는다).
    told: bool,
    dir: Tmp,
    /// 탭의 처리기보다 먼저 묻는 처리기(`serve_first`). `None` 을 주면 탭의 처리기가 답한다.
    first: Option<First>,
    _one: MutexGuard<'static, ()>,
    /// 다른 시험 프로세스와도 Chrome 을 하나씩 띄우는 파일 잠금(`ENGRAM_TEST_CHROME_LOCK`). 닫으면 풀린다.
    _across: Option<File>,
}

fn pipe() -> [i32; 2] {
    let mut p = [0; 2];
    assert_eq!(unsafe { libc::pipe(p.as_mut_ptr()) }, 0, "pipe: {}", std::io::Error::last_os_error());
    for fd in p {
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    p
}

/// `check-tests` 가 시험 실행 파일 여럿을 함께 돌릴 때 준 값으로 프로세스 사이에서도 Chrome 을 하나씩 띄운다.
/// `ENGRAM_TEST_CHROME_LOCK` 파일을 잡을 때까지 기다리고, `ENGRAM_TEST_CHROME_MARK` 파일을 만들어 Chrome 을 띄웠다고 알린다.
/// 둘 다 없으면(그냥 `cargo test`) 아무것도 안 한다.
/// 잠금을 기다린 밀리초는 표시 파일에 한 줄씩 더한다(`check-tests` 가 걸린 시간에서 뺀다).
fn lock_across() -> Option<File> {
    let mut mark =
        std::env::var_os("ENGRAM_TEST_CHROME_MARK").and_then(|m| std::fs::OpenOptions::new().create(true).append(true).open(m).ok());
    let path = std::env::var_os("ENGRAM_TEST_CHROME_LOCK")?;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .unwrap_or_else(|e| panic!("Chrome 잠금 파일 {}: {e}", Path::new(&path).display()));
    let t = Instant::now();
    f.lock().unwrap_or_else(|e| panic!("Chrome 잠금 {}: {e}", Path::new(&path).display()));
    if let Some(m) = mark.as_mut() {
        let _ = writeln!(m, "{}", t.elapsed().as_millis());
    }
    Some(f)
}

impl Browser {
    pub fn launch() -> Browser {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let across = lock_across();
        let exe = std::env::var("ENGRAM_CHROME").unwrap_or_else(|_| default_chrome());
        assert!(Path::new(&exe).is_file(), "Chrome 이 없다: {exe}. 브라우저 시험은 Chrome 이 있어야 돈다(ENGRAM_CHROME 으로 경로를 준다)");
        let dir = Tmp::new("chrome");
        let (to, from) = (pipe(), pipe());
        let (cr, cw) = (to[0], from[1]);
        let mut cmd = Command::new(&exe);
        cmd.args(ARGS).arg(format!("--user-data-dir={}", dir.path().display())).arg("about:blank");
        let log = dir.join("stderr.log");
        let err = File::create(&log).unwrap_or_else(|e| panic!("{}: {e}", log.display()));
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(err);
        // 3, 4 와 겹치지 않게 10 위로 옮긴 뒤 3, 4 에 잇는다. dup2 는 새 fd 의 CLOEXEC 를 끈다
        unsafe {
            cmd.pre_exec(move || {
                let (r, w) = (libc::fcntl(cr, libc::F_DUPFD_CLOEXEC, 10), libc::fcntl(cw, libc::F_DUPFD_CLOEXEC, 10));
                if r < 0 || w < 0 || libc::dup2(r, 3) < 0 || libc::dup2(w, 4) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn().unwrap_or_else(|e| panic!("Chrome 을 못 띄움 {exe}: {e}"));
        unsafe {
            libc::close(cr);
            libc::close(cw);
        }
        let tx = File::from(unsafe { OwnedFd::from_raw_fd(to[1]) });
        let rx = File::from(unsafe { OwnedFd::from_raw_fd(from[0]) });
        let mut b = Browser {
            child,
            tx,
            rx,
            buf: Vec::new(),
            next: 0,
            replies: HashMap::new(),
            quiet: HashSet::new(),
            log,
            told: false,
            dir,
            first: None,
            _one: one,
            _across: across,
        };
        b.call("Browser.getVersion", json!({}));
        b
    }

    /// 앞으로 여는 모든 탭에서 탭의 처리기보다 먼저 묻는 처리기. 모든 페이지가 함께 싣는 파일(해시 주소의 CSS·스크립트)을 답할 때 쓴다.
    pub fn serve_first(&mut self, first: impl FnMut(&Req) -> Option<Answer> + 'static) {
        self.first = Some(Box::new(first));
    }

    /// 사용자 폴더. 끝난 뒤 남은 프로세스를 찾을 때 쓴다.
    pub fn dir(&self) -> &Path {
        self.dir.path()
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Chrome 오류 출력의 끝 `lines` 줄. 시험이 실패했을 때 Chrome 이 왜 끝났는지 보려고 둔다.
    pub fn stderr_tail(&self, lines: usize) -> String {
        tail(&std::fs::read(&self.log).unwrap_or_default(), lines)
    }

    /// Chrome 이 끝났는지와 오류 출력 끝 40줄. 시험이 실패할 때 한 번만 보인다.
    fn last_words(&mut self) -> String {
        self.told = true;
        let exit = match self.child.try_wait() {
            Ok(Some(s)) => format!("Chrome 이 끝났다: {s}"),
            _ => "Chrome 은 아직 돌고 있다".to_owned(),
        };
        let tail = self.stderr_tail(40);
        let tail = if tail.is_empty() { "(비었음)".to_owned() } else { tail };
        format!("--- {exit}. Chrome 오류 출력 끝 40줄 ({}) ---\n{tail}\n---", self.log.display())
    }

    /// Chrome 과 이어진 파이프가 끊겼다. 왜 끝났는지 함께 적고 패닉한다.
    fn died(&mut self, what: String) -> ! {
        // 끝난 까닭(신호 등)을 읽을 수 있게 잠깐 기다린다
        for _ in 0..20 {
            if let Ok(Some(_)) = self.child.try_wait() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let words = self.last_words();
        panic!("{what}\n{words}")
    }

    fn send(&mut self, session: Option<&str>, method: &str, params: Value) -> u64 {
        self.next += 1;
        let mut m = json!({"id": self.next, "method": method, "params": params});
        if let Some(s) = session {
            m["sessionId"] = s.into();
        }
        let mut bytes = serde_json::to_vec(&m).unwrap();
        bytes.push(0);
        if let Err(e) = self.tx.write_all(&bytes) {
            self.died(format!("Chrome 에 못 보냄({method}): {e}"));
        }
        self.next
    }

    /// 메시지 하나. `deadline` 까지 없으면 `None`.
    fn read(&mut self, deadline: Instant) -> Option<Value> {
        loop {
            if let Some(i) = self.buf.iter().position(|&b| b == 0) {
                let m: Vec<u8> = self.buf.drain(..=i).collect();
                return Some(serde_json::from_slice(&m[..i]).unwrap_or_else(|e| panic!("CDP 글이 JSON 이 아님: {e}")));
            }
            let left = deadline.saturating_duration_since(Instant::now()).as_millis().min(i32::MAX as u128) as i32;
            let mut p = libc::pollfd { fd: self.rx.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            match unsafe { libc::poll(&mut p, 1, left) } {
                0 => return None,
                n if n < 0 => {
                    let e = std::io::Error::last_os_error();
                    assert_eq!(e.kind(), std::io::ErrorKind::Interrupted, "poll: {e}");
                }
                _ => {
                    let mut chunk = [0u8; 65536];
                    let k = match self.rx.read(&mut chunk) {
                        Ok(0) => self.died("Chrome 이 파이프를 닫았다(끝났다)".into()),
                        Ok(k) => k,
                        Err(e) => self.died(format!("Chrome 에서 못 읽음: {e}")),
                    };
                    self.buf.extend_from_slice(&chunk[..k]);
                }
            }
        }
    }

    /// 받은 답을 `replies` 에 둔다. 답이 아니면 사건으로 돌려준다.
    fn take(&mut self, m: Value) -> Option<Value> {
        match m["id"].as_u64() {
            Some(id) => {
                if !self.quiet.remove(&id) {
                    self.replies.insert(id, m);
                }
                None
            }
            None => Some(m),
        }
    }

    fn answer(m: Value, method: &str) -> Result<Value, String> {
        match m.get("error") {
            Some(e) => Err(format!("{method}: {}", e["message"].as_str().unwrap_or(&e.to_string()))),
            None => Ok(m["result"].clone()),
        }
    }

    /// 탭 없는 부름. 사이에 온 사건은 버린다.
    fn try_call(&mut self, method: &str, params: Value, within: Duration) -> Result<Value, String> {
        let id = self.send(None, method, params);
        let end = Instant::now() + within;
        loop {
            if let Some(m) = self.replies.remove(&id) {
                return Browser::answer(m, method);
            }
            let m = self.read(end).ok_or_else(|| format!("{method} 답이 {within:?} 안에 안 옴"))?;
            self.take(m);
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        self.try_call(method, params, WAIT).unwrap_or_else(|e| panic!("{e}"))
    }

    /// 새 문맥의 새 탭. 모든 요청은 `route` 가 답한다.
    pub fn page<'b>(&'b mut self, view: View, route: impl FnMut(&Req) -> Answer + 'b) -> Page<'b> {
        let context = self.call("Target.createBrowserContext", json!({}))["browserContextId"].as_str().unwrap().to_owned();
        let target = self.call("Target.createTarget", json!({"url": "about:blank", "browserContextId": context}))["targetId"]
            .as_str()
            .unwrap()
            .to_owned();
        let session =
            self.call("Target.attachToTarget", json!({"targetId": target, "flatten": true}))["sessionId"].as_str().unwrap().to_owned();
        let mut p = Page {
            b: self,
            session,
            context,
            route: Box::new(route),
            held: Vec::new(),
            errors: Vec::new(),
            loaded: false,
            routed: 0,
            mouse: (0.0, 0.0),
            pressed: false,
        };
        for m in ["Page.enable", "Runtime.enable", "Log.enable"] {
            p.call(m, json!({}));
        }
        p.call("Fetch.enable", json!({"patterns": [{"urlPattern": "*"}]}));
        p.call("Emulation.setDeviceMetricsOverride",
            json!({"width": view.width, "height": view.height, "deviceScaleFactor": 1, "mobile": view.mobile, "screenWidth": view.width, "screenHeight": view.height}));
        if view.touch {
            p.call("Emulation.setTouchEmulationEnabled", json!({"enabled": true, "maxTouchPoints": 1}));
        }
        p.init_script(TURNING);
        p.call("Emulation.setEmulatedMedia", json!({"media": "", "features": [
            {"name": "prefers-color-scheme", "value": view.color_scheme}, {"name": "prefers-reduced-motion", "value": view.reduced_motion}]}));
        p
    }
}

/// 글의 끝 `lines` 줄. 줄이 아주 길어도 끝 8KB 만 본다.
fn tail(bytes: &[u8], lines: usize) -> String {
    let bytes = &bytes[bytes.len().saturating_sub(8192)..];
    let text = String::from_utf8_lossy(bytes);
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

impl Drop for Browser {
    fn drop(&mut self) {
        // 시험이 실패해 풀려나는 중이면 Chrome 이 남긴 말을 보여 준다(이미 끝났으면 끝난 까닭도). 시험 출력에 함께 남는다
        if std::thread::panicking() && !self.told {
            eprintln!("{}", self.last_words());
        }
        let _ = self.tx.write_all(b"{\"id\":0,\"method\":\"Browser.close\"}\0");
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Playwright `newContext` 의 선택지 가운데 시험이 쓰는 것. 기본값도 Playwright 와 같다.
#[derive(Clone, Debug)]
pub struct View {
    pub width: u32,
    pub height: u32,
    /// `isMobile`.
    pub mobile: bool,
    /// `hasTouch`.
    pub touch: bool,
    /// `colorScheme`: `light` | `dark`.
    pub color_scheme: &'static str,
    /// `reducedMotion`: `no-preference` | `reduce`. 기본은 `reduce` 다(Playwright 기본과 다르다).
    pub reduced_motion: &'static str,
}

impl View {
    /// 움직임은 줄인 채로 연다. 전환·`ViewTransition` 이 도는 동안 크기를 재면 결과가 갈리기 때문이다.
    pub fn new(width: u32, height: u32) -> View {
        View { width, height, mobile: false, touch: false, color_scheme: "light", reduced_motion: "reduce" }
    }

    /// 움직임을 켠다(`prefers-reduced-motion: no-preference`). 전환·애니메이션 자체를 보는 시험만 쓴다.
    pub fn motion(mut self) -> View {
        self.reduced_motion = "no-preference";
        self
    }

    /// `isMobile: true, hasTouch: true`.
    pub fn phone(mut self) -> View {
        (self.mobile, self.touch) = (true, true);
        self
    }
}

/// 가로챈 요청. Playwright `route.request()`.
#[derive(Clone, Debug)]
pub struct Req {
    pub method: String,
    pub url: String,
    /// `isNavigationRequest()`: 문서를 받는 요청.
    pub navigation: bool,
    /// 브라우저가 붙인 요청 머리(`request.headers()`).
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Req {
    /// 호스트 뒤 전부(`/a?b=1`).
    pub fn path(&self) -> &str {
        let rest = self.url.split_once("://").map_or(self.url.as_str(), |x| x.1);
        rest.find('/').map_or("/", |i| &rest[i..])
    }

    pub fn pathname(&self) -> &str {
        self.path().split('?').next().unwrap()
    }

    /// `url.search`: 물음표부터, 없으면 빈 글.
    pub fn search(&self) -> &str {
        self.path().find('?').map_or("", |i| &self.path()[i..])
    }

    /// 물음의 값(풀지 않은 글). 열쇠만 있으면 빈 글.
    pub fn param(&self, key: &str) -> Option<&str> {
        let q = self.search().strip_prefix('?')?;
        q.split('&').map(|kv| kv.split_once('=').unwrap_or((kv, ""))).find(|kv| kv.0 == key).map(|kv| kv.1)
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

/// 처리기의 답. `Abort` 는 `route.abort()`(net::ERR_FAILED), `Hold` 는 `release` 할 때까지 답을 미룬다.
pub enum Answer {
    Reply(Reply),
    Abort,
    Hold(Reply),
}

impl Answer {
    /// `text/html; charset=utf-8`. `policy` 가 비지 않았으면 `Content-Security-Policy` 머리로 보낸다.
    pub fn html(body: &str, policy: &str) -> Answer {
        let mut r = Reply::bytes(200, "text/html; charset=utf-8", body);
        if !policy.is_empty() {
            r.headers.push(("Content-Security-Policy".into(), policy.into()));
        }
        Answer::Reply(r)
    }

    /// `route.fulfill({status, json})`.
    pub fn json(status: u16, v: &Value) -> Answer {
        Answer::Reply(Reply::json(status, v))
    }

    pub fn text(status: u16, body: &str) -> Answer {
        Answer::Reply(Reply::bytes(status, "text/plain", body))
    }
}

/// `getBoundingClientRect()`. Playwright `boundingBox()` 와 같은 값이다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// 열린 탭 하나. 값이 사라질 때 문맥째 닫는다(Playwright `context.close()`).
pub struct Page<'b> {
    b: &'b mut Browser,
    session: String,
    context: String,
    route: Box<dyn FnMut(&Req) -> Answer + 'b>,
    held: Vec<(String, Reply)>,
    /// (콘솔에서 온 것인가, 글).
    errors: Vec<(bool, String)>,
    loaded: bool,
    /// 처리기가 받은 요청 수.
    routed: usize,
    mouse: (f64, f64),
    pressed: bool,
}

/// 고르개에 맞는 요소들. Playwright 처럼 ` >> ` 로 이어 앞 것 안에서 찾고, `nth=1` 은 그중 하나다(`a.lane >> nth=0 >> .lpast`).
fn all(sel: &str) -> String {
    format!(
        "((s) => {{ let l = [document]; for (const p of s.split(' >> ')) {{ const m = /^nth=(-?\\d+)$/.exec(p); \
         l = m ? [l.at(+m[1])].filter(Boolean) : [...new Set(l.flatMap(e => [...e.querySelectorAll(p)]))]; }} return l; }})({})",
        json!(sel)
    )
}

/// 첫 요소. 없으면 던진다.
fn el(sel: &str) -> String {
    format!("(l => {{ if (!l.length) throw new Error('없음: ' + {}); return l[0]; }})({})", json!(sel), all(sel))
}

/// `Page::wait_animations`. 두 화면을 넘긴 뒤 돌고 있는 유한한 애니메이션이 없으면 끝, 있으면 끝나기(또는 취소되기)를 기다리고 다시 본다.
const ANIMATIONS_DONE: &str = "(async () => { const frame = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))); \
  for (;;) { await frame(); const run = document.getAnimations().filter(a => a.playState === 'running' && a.effect && a.effect.getComputedTiming().endTime !== Infinity); \
  if (!run.length) return true; await Promise.all(run.map(a => a.finished.catch(() => null))); } })()";

/// 모든 탭의 문서마다 먼저 심는 글. 페이지가 벌인 화면 전환(`document.startViewTransition`) 가운데 아직 안 끝난 것을 센다(`__engramTurning()`).
/// 화면 전환이 도는 동안 Chrome 은 화면을 찍어 둔 그림으로 그리고, 그 아래 요소는 누름을 받지 못한다(누름이 `<html>` 로 간다).
const TURNING: &str = "(() => { const d = Document.prototype, f = d.startViewTransition; if (!f || window.__engramTurning) return; let n = 0; \
  window.__engramTurning = () => n; \
  d.startViewTransition = function (...a) { const t = f.apply(this, a); n++; const off = () => n--; t.finished.then(off, off); return t; }; })()";

/// `Page::point` 가 누르기 전에 기다리는 것: 도는 화면 전환이 없다(페이지가 벌인 것도, 문서 사이 이동이 벌인 것도).
const NOT_TURNING: &str = "!(window.__engramTurning && window.__engramTurning() > 0) && \
  !document.getAnimations().some(a => a.effect && String(a.effect.pseudoElement || '').startsWith('::view-transition'))";

/// `Page::watch_busy` 가 문서마다 먼저 심는 글. 페이지가 벌인 일 가운데 아직 안 끝난 것을 센다(`__engramBusy()`).
/// - `fetch`: 답이 오고, 본문(`json`·`text` 등)을 다 읽고, 그 뒤를 잇는 코드가 한 차례 돌 때까지.
/// - `setTimeout`: 1초 안에 도는 것만(늦게 누르기, 입력 뒤 잠깐 기다렸다 찾기 등). 알림을 몇 초 뒤 닫는 것이나 1분 새로 고침은 세지 않는다.
///
/// `__engramLater` 는 세지 않는 본디 `setTimeout` 이다(`SETTLED` 가 쓴다).
const BUSY: &str = "(() => { if (window.__engramBusy) return; let n = 0; const later = window.setTimeout.bind(window), drop = window.clearTimeout.bind(window), f = window.fetch; \
  const hold = p => { n++; const done = () => later(() => n--, 0); p.then(done, done); return p; }; \
  window.fetch = function (...a) { return hold(f.apply(this, a)).then(r => { for (const k of ['json', 'text', 'arrayBuffer', 'blob', 'formData']) { const g = r[k]; r[k] = function () { return hold(g.call(this)); }; } return r; }); }; \
  const short = new Set(); \
  window.setTimeout = function (fn, ms, ...a) { if (typeof fn !== 'function' || ms > 1000) return later(fn, ms, ...a); \
    n++; const id = later(() => { short.delete(id); try { fn(...a); } finally { later(() => n--, 0); } }, ms); short.add(id); return id; }; \
  window.clearTimeout = function (id) { if (short.delete(id)) n--; drop(id); }; \
  window.__engramBusy = () => n; window.__engramLater = later; })()";

/// `Page::quiet`. 두 화면을 넘긴 뒤 벌인 일(`BUSY`)도 돌고 있는 유한한 애니메이션도 없는 것을 두 번 잇달아 보면 끝난다.
const SETTLED: &str = "(async () => { if (!window.__engramBusy) throw new Error('watch_busy() 를 goto 앞에 부르지 않았다'); \
  const frame = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))); \
  const nap = () => new Promise(r => window.__engramLater(r, 5)); \
  for (let quiet = 0; quiet < 2;) { await frame(); await nap(); \
    const run = document.getAnimations().filter(a => a.playState === 'running' && a.effect && a.effect.getComputedTiming().endTime !== Infinity); \
    if (window.__engramBusy() > 0) { quiet = 0; continue; } \
    if (run.length) { quiet = 0; await Promise.all(run.map(a => a.finished.catch(() => null))); continue; } \
    quiet++; } return true; })()";

/// Playwright `isVisible()`: 빈 상자가 아니고 `visibility:hidden` 이 아니다.
const SHOWN: &str = "(e => { if (!e) return false; const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; })";

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

impl Page<'_> {
    // ---- 메시지 ----

    fn send(&mut self, method: &str, params: Value) -> u64 {
        let s = self.session.clone();
        self.b.send(Some(&s), method, params)
    }

    /// 답을 기다리지 않는다(가로챈 요청에 답하기 등).
    fn send_quiet(&mut self, method: &str, params: Value) {
        let id = self.send(method, params);
        self.b.quiet.insert(id);
    }

    /// 메시지 하나를 받아 처리한다. `deadline` 까지 없으면 거짓.
    fn pump(&mut self, deadline: Instant) -> bool {
        let Some(m) = self.b.read(deadline) else { return false };
        if let Some(e) = self.b.take(m) {
            self.event(e);
        }
        true
    }

    fn event(&mut self, m: Value) {
        if m["sessionId"].as_str() != Some(self.session.as_str()) {
            return;
        }
        let p = &m["params"];
        match m["method"].as_str().unwrap_or("") {
            "Fetch.requestPaused" => self.route_request(p),
            "Page.loadEventFired" => self.loaded = true,
            "Runtime.exceptionThrown" => {
                let d = &p["exceptionDetails"];
                let text = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("").to_owned();
                self.errors.push((false, text));
            }
            "Runtime.consoleAPICalled" if p["type"] == "error" => {
                let args = p["args"].as_array().map(Vec::as_slice).unwrap_or(&[]);
                let text =
                    args.iter().map(|a| a.get("value").map(text_of).or(a["description"].as_str().map(str::to_owned)).unwrap_or_default());
                self.errors.push((true, text.collect::<Vec<_>>().join(" ")));
            }
            // 요청 실패와 CSP 위반은 여기로 온다. Playwright 도 이것을 console 로 낸다
            "Log.entryAdded" if p["entry"]["level"] == "error" => self.errors.push((true, text_of(&p["entry"]["text"]))),
            _ => {}
        }
    }

    fn route_request(&mut self, p: &Value) {
        let id = p["requestId"].as_str().unwrap().to_owned();
        let r = &p["request"];
        let body = match r["postDataEntries"].as_array() {
            Some(es) => es.iter().flat_map(|e| B64.decode(e["bytes"].as_str().unwrap_or("")).unwrap_or_default()).collect(),
            None => r["postData"].as_str().unwrap_or("").as_bytes().to_vec(),
        };
        self.routed += 1;
        let headers = r["headers"].as_object().map_or_else(Vec::new, |h| h.iter().map(|(k, v)| (k.clone(), text_of(v))).collect());
        let req =
            Req { method: text_of(&r["method"]), url: text_of(&r["url"]), navigation: p["resourceType"] == "Document", headers, body };
        let first = self.b.first.as_mut().and_then(|f| f(&req));
        match first.unwrap_or_else(|| (self.route)(&req)) {
            Answer::Reply(a) => self.fulfill(&id, a),
            Answer::Abort => self.send_quiet("Fetch.failRequest", json!({"requestId": id, "errorReason": "Failed"})),
            Answer::Hold(a) => self.held.push((id, a)),
        }
    }

    fn fulfill(&mut self, id: &str, r: Reply) {
        let headers: Vec<Value> = r.headers.iter().map(|(k, v)| json!({"name": k, "value": v})).collect();
        self.send_quiet(
            "Fetch.fulfillRequest",
            json!({"requestId": id, "responseCode": r.status, "responseHeaders": headers, "body": B64.encode(&r.body)}),
        );
    }

    /// `Answer::Hold` 로 미룬 답을 모두 보낸다.
    pub fn release(&mut self) {
        for (id, r) in std::mem::take(&mut self.held) {
            self.fulfill(&id, r);
        }
    }

    /// 미룬 요청 수.
    pub fn held(&self) -> usize {
        self.held.len()
    }

    fn reply(&mut self, id: u64, method: &str) -> Result<Value, String> {
        self.reply_within(id, method, WAIT)
    }

    fn reply_within(&mut self, id: u64, method: &str, within: Duration) -> Result<Value, String> {
        let end = Instant::now() + within;
        loop {
            if let Some(m) = self.b.replies.remove(&id) {
                return Browser::answer(m, method);
            }
            if !self.pump(end) {
                return Err(format!("{method} 답이 {within:?} 안에 안 옴"));
            }
        }
    }

    fn try_call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.send(method, params);
        self.reply(id, method)
    }

    /// CDP 부름 하나(탭 세션). 틀리면 패닉.
    pub fn call(&mut self, method: &str, params: Value) -> Value {
        self.try_call(method, params).unwrap_or_else(|e| panic!("{e}"))
    }

    // ---- 기다리기 ----

    /// `page.waitForTimeout(ms)`. 그동안 온 요청에 답한다.
    pub fn idle(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while self.pump(end) {}
    }

    /// 돌고 있는 CSS 전환·애니메이션(`document.getAnimations()`)이 모두 끝날 때까지 기다린다. 끝없는 것(빙글 도는 표시 등)은 빼고 본다.
    /// 끝난 뒤 스크립트가 뒷정리할 틈으로 두 화면을 더 넘긴 뒤 다시 보고, 그때도 없을 때 돌아온다. 고정 시간 `idle` 대신 쓴다.
    pub fn wait_animations(&mut self) {
        self.eval(ANIMATIONS_DONE);
    }

    /// 앞으로 여는 문서에서 페이지가 벌인 일(`fetch`, 1초 안의 `setTimeout`)을 세게 한다. `quiet` 를 쓸 시험이 `goto` 앞에 부른다.
    pub fn watch_busy(&mut self) {
        self.init_script(BUSY);
    }

    /// 누르기·끌기·키 입력 뒤 페이지가 조용해질 때까지 기다린다: 보낸 요청의 답을 다 처리했고, 곧 돌 `setTimeout` 이 없고, 전환·애니메이션이 끝났다.
    /// 고정 시간 `idle` 대신 쓴다. 느린 기계에서도 모자라지 않고 빠른 기계에서는 남지 않는다. `watch_busy` 를 먼저 불러야 한다.
    pub fn quiet(&mut self) {
        self.eval(SETTLED);
    }

    /// Rust 쪽 조건이 참이 될 때까지 메시지를 처리한다.
    pub fn until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let end = Instant::now() + WAIT;
        while !done(self) {
            assert!(self.pump(end), "{WAIT:?} 기다려도 아니다: {what}");
        }
    }

    /// `page.waitForFunction(js)`: 식이 참 같은 값이 될 때까지 되풀이해 본다. 그 사이 던지는 것(이동 중 등)은 기다린다.
    pub fn wait_for(&mut self, js: &str) {
        let end = Instant::now() + WAIT;
        let expr = format!("!!({js})");
        loop {
            let last = match self.try_eval(&expr) {
                Ok(Value::Bool(true)) => return,
                Ok(v) => v.to_string(),
                Err(e) => e,
            };
            assert!(Instant::now() < end, "{WAIT:?} 기다려도 아니다: {js} (마지막: {last})");
            self.idle(20);
        }
    }

    /// `page.waitForSelector(sel)`: 첫 요소가 보일 때까지.
    pub fn wait_shown(&mut self, sel: &str) {
        self.wait_for(&format!("{SHOWN}({}[0])", all(sel)));
    }

    /// `page.goto(url)`: 이동하고 load 까지 기다린다.
    pub fn goto(&mut self, url: &str) {
        self.loaded = false;
        let r = self.call("Page.navigate", json!({"url": url}));
        if let Some(e) = r["errorText"].as_str().filter(|e| !e.is_empty()) {
            panic!("{url} 못 엶: {e}");
        }
        if r.get("loaderId").is_some() {
            self.until(&format!("{url} load"), |p| p.loaded);
        }
    }

    /// `page.addInitScript(js)`. 다음 이동부터 문서마다 먼저 돈다.
    pub fn init_script(&mut self, js: &str) {
        self.call("Page.addScriptToEvaluateOnNewDocument", json!({"source": js}));
    }

    // ---- JS ----

    fn evaluate_params(js: &str) -> Value {
        json!({"expression": js, "returnByValue": true, "awaitPromise": true, "userGesture": true})
    }

    fn result(r: Value) -> Result<Value, String> {
        match r.get("exceptionDetails") {
            Some(d) => Err(d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("예외").to_owned()),
            None => Ok(r["result"].get("value").cloned().unwrap_or(Value::Null)),
        }
    }

    pub fn try_eval(&mut self, js: &str) -> Result<Value, String> {
        Page::result(self.try_call("Runtime.evaluate", Page::evaluate_params(js))?)
    }

    /// `page.evaluate`. 약속이면 풀린 값. 던지면 패닉.
    pub fn eval(&mut self, js: &str) -> Value {
        self.try_eval(js).unwrap_or_else(|e| panic!("JS 실패: {e}\n{js}"))
    }

    /// 답을 기다리지 않고 돌린다. `eval_end` 로 받는다(약속이 풀리는 사이에 다른 일을 할 때).
    pub fn eval_start(&mut self, js: &str) -> u64 {
        self.send("Runtime.evaluate", Page::evaluate_params(js))
    }

    pub fn eval_end(&mut self, id: u64) -> Value {
        self.eval_end_within(id, WAIT)
    }

    /// `eval_end` 와 같고 한도만 `within`. Playwright `evaluate` 는 한도가 없어 오래 재는 JS 가 있다.
    pub fn eval_end_within(&mut self, id: u64, within: Duration) -> Value {
        self.reply_within(id, "Runtime.evaluate", within).and_then(Page::result).unwrap_or_else(|e| panic!("JS 실패: {e}"))
    }

    /// 페이지 오류(`pageerror`)와 콘솔 오류. 콘솔 오류 가운데 `skip` 조각이 든 것은 뺀다(Playwright 시험의 거르기).
    pub fn errors(&self, skip: &[&str]) -> Vec<String> {
        self.errors.iter().filter(|(console, t)| !(*console && skip.iter().any(|s| t.contains(s)))).map(|e| e.1.clone()).collect()
    }

    // ---- 요소(Playwright locator 의 첫 요소) ----

    /// 요소가 붙을 때까지 기다린다(Playwright 의 locator 동작).
    fn attached(&mut self, sel: &str) {
        self.wait_for(&format!("{}.length", all(sel)));
    }

    pub fn count(&mut self, sel: &str) -> usize {
        self.eval(&format!("{}.length", all(sel))).as_u64().unwrap() as usize
    }

    /// `isVisible()`. 없으면 거짓.
    pub fn visible(&mut self, sel: &str) -> bool {
        self.eval(&format!("{SHOWN}({}[0])", all(sel))) == Value::Bool(true)
    }

    pub fn text(&mut self, sel: &str) -> String {
        self.attached(sel);
        text_of(&self.eval(&format!("{}.innerText", el(sel))))
    }

    pub fn attr(&mut self, sel: &str, name: &str) -> Option<String> {
        self.attached(sel);
        self.eval(&format!("{}.getAttribute({})", el(sel), json!(name))).as_str().map(str::to_owned)
    }

    /// `inputValue()`.
    pub fn value(&mut self, sel: &str) -> String {
        self.attached(sel);
        text_of(&self.eval(&format!("{}.value", el(sel))))
    }

    /// `boundingBox()`.
    pub fn rect(&mut self, sel: &str) -> Rect {
        self.attached(sel);
        let v = self.eval(&format!("(r => [r.x, r.y, r.width, r.height])({}.getBoundingClientRect())", el(sel)));
        let n = |i: usize| v[i].as_f64().unwrap();
        Rect { x: n(0), y: n(1), w: n(2), h: n(3) }
    }

    /// 새 요청 없이 50ms 가 지날 때까지 답한다. 요청은 우리가 답할 때 페이지에 닿으므로, 누르기 직전에 앞 동작이 부른
    /// 답(본문 채우기 등)이 늦게 와 누를 자리를 옮기지 않게 한다. Playwright 는 같은 일을 누르기 직전 상자 멈춤(stable)과
    /// 누른 자리 확인(hit target)으로 막는다.
    fn settle(&mut self) {
        loop {
            let before = self.routed;
            self.idle(50);
            if self.routed == before {
                return;
            }
        }
    }

    /// 누를 점: 요청이 잦아들고 화면 전환이 끝난 뒤 보이게 굴리고 첫 상자의 가운데(Playwright 의 clickable point).
    /// 화면 전환(View Transition)이 도는 동안의 누름은 요소에 닿지 않고 `<html>` 로 가서 페이지가 못 본다.
    /// 시험 기계가 바쁘면 앞 동작이 벌인 전환이 누를 때까지 안 끝나, 누름이 사라지고 뒤의 기다림이 끝까지 간다.
    /// 보이는 자리라도 고정된 띠(폰 아래 탭 줄 따위)가 덮고 있으면 가운데로 굴린다. 글꼴 크기에 따라 단추가 띠 밑에 들어가 누름이 띠로 간다.
    fn point(&mut self, sel: &str) -> (f64, f64) {
        self.settle();
        self.wait_shown(sel);
        self.wait_for(NOT_TURNING);
        let v = self.eval(&format!(
            "(e => {{ e.scrollIntoViewIfNeeded(true); const at = () => {{ const r = [...e.getClientRects()].find(r => r.width * r.height > 0.99) || e.getBoundingClientRect(); \
             return [r.x + r.width / 2, r.y + r.height / 2]; }}; let p = at(); \
             const hit = document.elementFromPoint(p[0], p[1]); \
             if (hit && !e.contains(hit) && !hit.contains(e)) {{ for (let x = hit; x && x !== document.body; x = x.parentElement) {{ \
               if (/^(fixed|sticky)$/.test(getComputedStyle(x).position)) {{ e.scrollIntoView({{block: 'center'}}); p = at(); break; }} }} }} \
             return p; }})({})",
            el(sel)
        ));
        (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
    }

    pub fn click(&mut self, sel: &str) {
        let (x, y) = self.point(sel);
        self.click_at(x, y);
    }

    pub fn hover(&mut self, sel: &str) {
        let (x, y) = self.point(sel);
        self.mouse_move(x, y, 1);
    }

    /// 손가락으로 누른다(`tap()`). `View::phone` 탭이어야 한다.
    pub fn tap(&mut self, sel: &str) {
        let (x, y) = self.point(sel);
        self.call("Input.dispatchTouchEvent", json!({"type": "touchStart", "touchPoints": [{"x": x, "y": y}]}));
        self.call("Input.dispatchTouchEvent", json!({"type": "touchEnd", "touchPoints": []}));
    }

    pub fn focus(&mut self, sel: &str) {
        self.attached(sel);
        self.eval(&format!("{}.focus()", el(sel)));
    }

    pub fn blur(&mut self, sel: &str) {
        self.attached(sel);
        self.eval(&format!("{}.blur()", el(sel)));
    }

    /// `fill(sel, text)`: 글을 모두 골라 새 글을 넣는다(빈 글이면 Delete). 입력 사건이 사람처럼 난다.
    pub fn fill(&mut self, sel: &str, text: &str) {
        self.wait_shown(sel);
        self.eval(&format!(
            "(e => {{ if (e.select) {{ e.select(); e.focus(); }} else {{ e.focus(); const r = document.createRange(); r.selectNodeContents(e); \
             const s = getSelection(); s.removeAllRanges(); s.addRange(r); }} }})({})",
            el(sel)
        ));
        if text.is_empty() {
            self.press("Delete");
        } else {
            self.call("Input.insertText", json!({"text": text}));
        }
    }

    // ---- 마우스 ----

    fn mouse(&mut self, kind: &str, x: f64, y: f64, count: u32) {
        let (button, buttons) =
            if self.pressed || kind == "mouseReleased" { ("left", if kind == "mouseReleased" { 0 } else { 1 }) } else { ("none", 0) };
        self.call(
            "Input.dispatchMouseEvent",
            json!({"type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": count}),
        );
    }

    /// `mouse.move(x, y, {steps})`: 지금 자리에서 나눠 옮긴다.
    pub fn mouse_move(&mut self, x: f64, y: f64, steps: u32) {
        let (fx, fy) = self.mouse;
        for i in 1..=steps.max(1) {
            let t = f64::from(i) / f64::from(steps.max(1));
            self.mouse("mouseMoved", fx + (x - fx) * t, fy + (y - fy) * t, 0);
        }
        self.mouse = (x, y);
    }

    pub fn mouse_down(&mut self) {
        self.mouse_down_n(1);
    }

    fn mouse_down_n(&mut self, count: u32) {
        self.pressed = true;
        let (x, y) = self.mouse;
        self.mouse("mousePressed", x, y, count);
    }

    pub fn mouse_up(&mut self) {
        self.mouse_up_n(1);
    }

    fn mouse_up_n(&mut self, count: u32) {
        let (x, y) = self.mouse;
        self.mouse("mouseReleased", x, y, count);
        self.pressed = false;
    }

    /// `mouse.click(x, y)`.
    pub fn click_at(&mut self, x: f64, y: f64) {
        self.mouse_move(x, y, 1);
        self.mouse_down_n(1);
        self.mouse_up_n(1);
    }

    /// `mouse.dblclick(x, y)`.
    pub fn dblclick_at(&mut self, x: f64, y: f64) {
        self.mouse_move(x, y, 1);
        self.mouse_down_n(1);
        self.mouse_up_n(1);
        self.mouse_down_n(2);
        self.mouse_up_n(2);
    }

    // ---- 자판 ----

    /// `keyboard.press("Meta+z")` 같은 것. 이름표는 `key_def`.
    pub fn press(&mut self, combo: &str) {
        let parts: Vec<&str> = combo.split('+').collect();
        let (mods, key) = parts.split_at(parts.len() - 1);
        let mut mask = 0;
        for m in mods {
            mask |= modifier(m);
            self.key("rawKeyDown", m, mask, "");
        }
        let text = if mask & !8 != 0 { "" } else { key_def(key[0]).3 };
        self.key(if text.is_empty() { "rawKeyDown" } else { "keyDown" }, key[0], mask, text);
        self.key("keyUp", key[0], mask, "");
        for m in mods.iter().rev() {
            mask &= !modifier(m);
            self.key("keyUp", m, mask, "");
        }
    }

    fn key(&mut self, kind: &str, name: &str, mask: i64, text: &str) {
        let (key, code, num, _) = key_def(name);
        let mut p = json!({"type": kind, "modifiers": mask, "key": key, "code": code, "windowsVirtualKeyCode": num});
        if !text.is_empty() {
            (p["text"], p["unmodifiedText"]) = (text.into(), text.into());
        }
        // macOS 의 Chrome 은 편집 키를 명령으로 받는다(Playwright 의 macEditingCommands)
        let command = match (mask, name) {
            (0, "Backspace") => "deleteBackward",
            (0, "Delete") => "deleteForward",
            (4, "a") => "selectAll",
            (4, "z") => "undo",
            (12, "z") => "redo",
            _ => "",
        };
        if kind != "keyUp" && !command.is_empty() {
            p["commands"] = json!([command]);
        }
        self.call("Input.dispatchKeyEvent", p);
    }

    /// `keyboard.type(text)`: 자판에 있는 글자는 키로, 나머지(한글 등)는 글 넣기로.
    pub fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            if ch == ' ' || ch.is_ascii_alphanumeric() {
                self.press(&ch.to_string());
            } else {
                self.call("Input.insertText", json!({"text": ch.to_string()}));
            }
        }
    }
}

fn modifier(m: &str) -> i64 {
    match m {
        "Alt" => 1,
        "Control" => 2,
        "Meta" => 4,
        "Shift" => 8,
        _ => panic!("모르는 꾸밈 키: {m}"),
    }
}

/// (key, code, keyCode, text). Playwright `USKeyboardLayout` 에서 시험이 쓰는 것만.
fn key_def(k: &str) -> (String, String, i64, &'static str) {
    let s = |a: &str, b: &str, n: i64, t: &'static str| (a.to_owned(), b.to_owned(), n, t);
    match k {
        "Enter" => s("Enter", "Enter", 13, "\r"),
        "Escape" => s("Escape", "Escape", 27, ""),
        "Tab" => s("Tab", "Tab", 9, ""),
        "Backspace" => s("Backspace", "Backspace", 8, ""),
        "Delete" => s("Delete", "Delete", 46, ""),
        "ArrowLeft" => s("ArrowLeft", "ArrowLeft", 37, ""),
        "ArrowUp" => s("ArrowUp", "ArrowUp", 38, ""),
        "ArrowRight" => s("ArrowRight", "ArrowRight", 39, ""),
        "ArrowDown" => s("ArrowDown", "ArrowDown", 40, ""),
        "Alt" => s("Alt", "AltLeft", 18, ""),
        "Control" => s("Control", "ControlLeft", 17, ""),
        "Meta" => s("Meta", "MetaLeft", 91, ""),
        "Shift" => s("Shift", "ShiftLeft", 16, ""),
        " " => s(" ", "Space", 32, " "),
        "\\" => s("\\", "Backslash", 220, "\\"),
        _ => {
            let c = k.chars().next().filter(|c| k.len() == 1 && c.is_ascii_alphanumeric()).unwrap_or_else(|| panic!("모르는 키: {k}"));
            let up = c.to_ascii_uppercase();
            let code = if c.is_ascii_digit() { format!("Digit{c}") } else { format!("Key{up}") };
            let text: &'static str = Box::leak(c.to_string().into_boxed_str());
            (c.to_string(), code, i64::from(up as u8), text)
        }
    }
}

impl Drop for Page<'_> {
    fn drop(&mut self) {
        // 시험이 실패해 풀려나는 중이면 문맥을 닫지 않는다. Chrome 이 죽었을 때 여기서 또 패닉하면 오류 출력을 보이기 전에 프로세스가 멈춘다.
        // 남은 문맥은 `Browser` 가 Chrome 을 닫을 때 함께 사라진다
        if std::thread::panicking() {
            return;
        }
        let context = self.context.clone();
        let _ = self.b.try_call("Target.disposeBrowserContext", json!({"browserContextId": context}), Duration::from_secs(10));
    }
}

/// 한 덩어리(PASS 줄 하나) 안 assert 들. 실패만 모아 `Checks` 의 확인 하나로 낸다.
#[derive(Default)]
pub struct Asserts(pub Vec<String>);

impl Asserts {
    pub fn ok(&mut self, cond: bool, what: impl Display) {
        if !cond {
            self.0.push(what.to_string());
        }
    }

    pub fn eq<T: PartialEq + Debug>(&mut self, got: T, want: T, what: impl Display) {
        if got != want {
            self.0.push(format!("{what}: {got:?} != {want:?}"));
        }
    }

    /// `PASS 이름` 확인 하나로 낸다.
    pub fn check(self, c: &mut Checks, name: impl Display) -> bool {
        c.check_d(name, self.0.is_empty(), self.0.join(" | "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 가로챈 페이지를 열어 JS 값과 오류를 읽고, 끝난 뒤 Chrome 프로세스가 남지 않는지 본다.
    #[test]
    fn page_reads_routed_html_and_chrome_goes_away() {
        let mut c = Checks::new("browser.rs");
        let (dir, pid);
        {
            let mut b = Browser::launch();
            (dir, pid) = (b.dir().to_path_buf(), b.pid());
            let mut seen = Vec::new();
            {
                let html = "<script>window.x = 41 + 1; fetch('/data.json').then(r => r.json()).then(v => { window.y = v.y; }); console.error('일부러');</script><p id=p onmouseover=\"this.dataset.over = 1\">본문</p><img src=/none.png>";
                let mut p = b.page(View::new(390, 800), |r: &Req| {
                    seen.push(format!("{} {} {}", r.method, r.path(), r.navigation));
                    match r.pathname() {
                        "/" => Answer::html(html, "script-src 'unsafe-inline'"),
                        "/data.json" => Answer::json(200, &json!({"y": "가"})),
                        _ => Answer::Abort,
                    }
                });
                p.goto("http://engram.test/");
                p.wait_for("window.y");
                c.check("JS 값을 읽는다", p.eval("window.x") == json!(42) && p.eval("window.y") == json!("가"));
                c.check("화면 폭이 View 대로다", p.eval("innerWidth") == json!(390));
                c.check("요소 글과 상자를 읽는다", p.text("#p") == "본문" && p.rect("#p").w > 0.0);
                let (x, y) = p.rect("#p").center();
                p.mouse_move(x, y, 1);
                c.check("마우스를 옮기면 mouseover 가 난다", p.attr("#p", "data-over").as_deref() == Some("1"));
                c.check(
                    "고르개를 >> 로 잇는다",
                    p.count("body >> p") == 1 && p.text("body >> nth=0 >> #p") == "본문" && p.count("p >> nth=3") == 0,
                );
                p.until("그림 요청 실패", |p| p.errors(&[]).iter().any(|e| e.contains("net::ERR_FAILED")));
                c.check(
                    "콘솔 오류를 모으고, 막은 요청의 Failed to load resource 는 거를 수 있다",
                    p.errors(&["Failed to load resource"]) == ["일부러"],
                );
            }
            seen.sort();
            {
                let mut p = b.page(View::new(800, 600), |_: &Req| Answer::html("<script>window.ran = 1</script>", "script-src 'none'"));
                p.goto("http://engram.test/");
                p.until("CSP 오류", |p| !p.errors(&[]).is_empty());
                let e = p.errors(&[]);
                c.check_d(
                    "CSP 위반도 오류로 모은다",
                    p.eval("window.ran") == Value::Null && e[0].contains("Content Security Policy"),
                    format!("{e:?}"),
                );
            }
            c.check_d(
                "모든 요청이 처리기를 지난다",
                seen.starts_with(&["GET / true".into(), "GET /data.json false".into()]) && seen.contains(&"GET /none.png false".into()),
                format!("{seen:?}"),
            );
        }
        let left = Command::new("pgrep").arg("-f").arg(dir.to_str().unwrap()).output().unwrap();
        c.check_d("끝난 뒤 Chrome 프로세스가 남지 않는다", left.stdout.is_empty(), String::from_utf8_lossy(&left.stdout));
        c.check("Chrome 이 끝났다", unsafe { libc::kill(pid as i32, 0) } != 0);
        c.check("사용자 폴더를 지웠다", !dir.exists());
    }

    #[test]
    fn picks_newest_installed_headless_shell() {
        let d = Tmp::new("shell");
        assert_eq!(headless_shell(&d.join("none")), None);
        for v in ["999", "1243", "b"] {
            let dir = d.path().join(format!("chromium_headless_shell-{v}/chrome-headless-shell-mac-arm64"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("chrome-headless-shell"), "").unwrap();
        }
        // 받다 만 폴더(실행 파일 없음)는 고르지 않는다
        std::fs::create_dir_all(d.path().join("chromium_headless_shell-2000")).unwrap();
        let got = headless_shell(d.path()).unwrap();
        assert!(got.starts_with(d.path().join("chromium_headless_shell-1243")), "{got:?}");
    }
}
