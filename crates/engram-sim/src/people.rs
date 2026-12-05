//! 시뮬레이션의 사람. 실제 Chrome 으로 화면을 쓴다.
//! 표준 입력 한 줄이 동작 하나이고 표준 출력 한 줄이 그 결과다. 봇과 때를 맞추려고 한 번에 대본을 받지 않고 한 줄씩 받는다.
//!
//! - 사람마다 따로 띄운 프로세스다(`actors::Person`). testkit 은 한 프로세스에 Chrome 을 하나만 띄워서, 사람 둘이 함께 움직이는
//!   하루 단계를 위해 node 때처럼 프로세스를 나눈다.
//! - testkit 브라우저는 모든 요청을 가로챈다. 여기서는 받은 요청을 머리 그대로 상태 화면에 넘기고 답을 돌려준다.
//!   그래서 5xx 와 닿지 않음은 이 중계에서 본다(Playwright 의 response, requestfailed 자리). `/seen` 은 막는다(접속 횟수 오염 방지).
//! - 기다림 한도는 Playwright 때처럼 8초다. 다만 testkit 의 누르기·채우기는 안에서 30초까지 기다리므로, 요소를 먼저 8초 기다린 뒤 부른다.

use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

use engram_testkit::browser::{Answer, Browser, Page, Reply, Req, View};
use engram_testkit::{Value, http, json};

pub const DEVICE: &str = "ENGRAM_SIM_PERSON";
pub const PORT: &str = "ENGRAM_SIM_PORT";
const WAIT: Duration = Duration::from_secs(8);
const EDITOR: &str = "form.editor";

/// 이 프로세스가 사람으로 띄워졌으면 사람 노릇을 하고 끝낸다. 사람을 쓰는 실행 파일의 `main` 맨 앞에서 부른다.
pub fn serve_if_asked() {
    let Ok(device) = std::env::var(DEVICE) else { return };
    let port: u16 = std::env::var(PORT).ok().and_then(|p| p.parse().ok()).expect("ENGRAM_SIM_PORT");
    std::panic::set_hook(Box::new(|_| {})); // 실패는 답 줄의 note 로 알린다
    serve(&device, port);
    std::process::exit(0);
}

#[derive(Default)]
struct Net {
    /// POST /edit 답의 상태. 온 차례대로.
    edits: Vec<u16>,
    /// 5xx 와 닿지 않은 요청.
    errors: Vec<String>,
    /// 중계한 요청 수. 누르기 전에 잦아들기를 기다린다.
    routed: usize,
}

/// 머리 가운데 넘기지 않을 것. 길이와 연결은 중계가 다시 정한다.
const HOP: [&str; 5] = ["content-length", "connection", "transfer-encoding", "keep-alive", "host"];

fn relay(port: u16, net: &RefCell<Net>, r: &Req) -> Answer {
    let path = r.pathname().to_owned();
    if r.url.contains("/seen") {
        return Answer::Reply(Reply::bytes(204, "text/plain", ""));
    }
    net.borrow_mut().routed += 1;
    if !r.url.starts_with(&format!("http://127.0.0.1:{port}/")) {
        return Answer::Abort;
    }
    let headers: Vec<(&str, &str)> =
        r.headers.iter().filter(|(k, _)| !HOP.contains(&k.to_ascii_lowercase().as_str())).map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let body = (!r.body.is_empty() || r.method == "POST").then_some(r.body.as_slice());
    match http::try_request(port, &r.method, r.path(), body, &headers, Duration::from_secs(30)) {
        Ok(resp) => {
            let mut n = net.borrow_mut();
            if resp.status >= 500 {
                n.errors.push(format!("{} {path}", resp.status));
            }
            if r.method == "POST" && path.ends_with("/edit") {
                n.edits.push(resp.status);
            }
            let headers = resp.headers.into_iter().filter(|(k, _)| !HOP.contains(&k.to_ascii_lowercase().as_str())).collect();
            Answer::Reply(Reply { status: resp.status, headers, body: resp.body })
        }
        Err(e) => {
            let why = match e.kind() {
                std::io::ErrorKind::ConnectionRefused => "net::ERR_CONNECTION_REFUSED".to_owned(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => "net::ERR_TIMED_OUT".to_owned(),
                _ => format!("net::ERR_FAILED {e}"),
            };
            net.borrow_mut().errors.push(format!("{why} {path}"));
            Answer::Abort
        }
    }
}

fn serve(device: &str, port: u16) {
    let mut browser = Browser::launch();
    let view = if device == "phone" { View::new(390, 844).phone() } else { View::new(1440, 900) };
    let net = Rc::new(RefCell::new(Net::default()));
    let n = net.clone();
    let mut page = browser.page(view, move |r: &Req| relay(port, &n, r));
    let base = format!("http://127.0.0.1:{port}");
    let mut seen = 0;
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let a: Value = serde_json::from_str(&line).unwrap_or_else(|_| json!({}));
        let action = a["action"].as_str().unwrap_or("").to_owned();
        let mut s = Me { p: &mut page, net: &net, base: &base };
        let got = catch_unwind(AssertUnwindSafe(|| s.act(&action, &a)));
        let mut out = match got {
            Ok(Ok(v)) => {
                let mut o = json!({"ok": true});
                o.as_object_mut().unwrap().extend(v.as_object().cloned().unwrap_or_default());
                o
            }
            Ok(Err(note)) => json!({"ok": false, "note": first_line(&note)}),
            Err(e) => json!({"ok": false, "note": first_line(&crate::panic_text(&e))}),
        };
        let all = page.errors(&["Failed to load resource"]);
        let mut errors: Vec<String> = all[seen.min(all.len())..].to_vec();
        seen = all.len();
        errors.append(&mut net.borrow_mut().errors);
        out["console"] = json!(errors.into_iter().take(3).collect::<Vec<_>>());
        let mut stdout = std::io::stdout().lock();
        if writeln!(stdout, "{out}").and_then(|_| stdout.flush()).is_err() {
            break;
        }
    }
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").chars().take(200).collect()
}

type R = Result<Value, String>;

struct Me<'p, 'b> {
    p: &'p mut Page<'b>,
    net: &'p RefCell<Net>,
    base: &'p str,
}

/// 고르개에 맞는 요소 목록 JS. testkit 과 같이 ` >> ` 는 쓰지 않는다.
fn all(sel: &str) -> String {
    format!("[...document.querySelectorAll({})]", json!(sel))
}

const SHOWN: &str = "(e => { if (!e) return false; const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; })";

impl Me<'_, '_> {
    /// 식이 참이 될 때까지 8초 기다린다. 그 사이 온 요청에는 답한다.
    fn wait_js(&mut self, what: &str, js: &str) -> Result<(), String> {
        let end = Instant::now() + WAIT;
        loop {
            if self.p.try_eval(&format!("!!({js})")) == Ok(Value::Bool(true)) {
                return Ok(());
            }
            if Instant::now() > end {
                return Err(format!("Timeout {}ms exceeded: {what}", WAIT.as_millis()));
            }
            self.p.idle(20);
        }
    }

    /// `waitForSelector`: 첫 요소가 보일 때까지.
    fn shown(&mut self, sel: &str) -> Result<(), String> {
        self.wait_js(&format!("waiting for {sel}"), &format!("{SHOWN}({}[0])", all(sel)))
    }

    /// 요소가 붙을 때까지.
    fn attached(&mut self, sel: &str) -> Result<(), String> {
        self.wait_js(&format!("waiting for {sel}"), &format!("{}.length", all(sel)))
    }

    /// 중계가 잦아들 때까지. testkit 의 누르기 전 기다림과 같다.
    fn settle(&mut self) {
        loop {
            let before = self.net.borrow().routed;
            self.p.idle(50);
            if self.net.borrow().routed == before {
                return;
            }
        }
    }

    fn click(&mut self, sel: &str) -> Result<(), String> {
        self.shown(sel)?;
        self.p.click(sel);
        Ok(())
    }

    /// `locator(sel, {hasText}).first().click()`.
    fn click_text(&mut self, sel: &str, text: &str) -> Result<(), String> {
        let pick = format!("{}.find(e => e.textContent.includes({}))", all(sel), json!(text));
        self.wait_js(&format!("waiting for {sel} has text {text}"), &format!("{SHOWN}({pick})"))?;
        self.settle();
        let v = self.p.eval(&format!(
            "(e => {{ e.scrollIntoViewIfNeeded(true); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; }})({pick})"
        ));
        self.p.click_at(v[0].as_f64().unwrap(), v[1].as_f64().unwrap());
        Ok(())
    }

    fn fill(&mut self, sel: &str, text: &str) -> Result<(), String> {
        self.shown(sel)?;
        self.p.fill(sel, text);
        Ok(())
    }

    fn press(&mut self, sel: &str, key: &str) -> Result<(), String> {
        self.attached(sel)?;
        self.p.focus(sel);
        self.p.press(key);
        Ok(())
    }

    fn value(&mut self, sel: &str) -> R {
        self.attached(sel)?;
        Ok(json!(self.p.value(sel)))
    }

    /// `textContent()` 는 숨은 글까지 준다(testkit `text` 는 innerText 다).
    fn text(&mut self, sel: &str) -> R {
        self.attached(sel)?;
        Ok(self.p.eval(&format!("{}[0].textContent", all(sel))))
    }

    fn texts(&mut self, sel: &str) -> Vec<String> {
        let v = self.p.eval(&format!("{}.map(e => e.textContent)", all(sel)));
        v.as_array().map_or_else(Vec::new, |a| a.iter().map(|x| x.as_str().unwrap_or("").to_owned()).collect())
    }

    fn count(&mut self, sel: &str) -> usize {
        self.p.count(sel)
    }

    /// `selectOption`: 값이나 글이 맞는 선택지를 고르고 input, change 사건을 낸다.
    fn select(&mut self, sel: &str, want: &str) -> Result<(), String> {
        self.shown(sel)?;
        let ok = self.p.eval(&format!(
            "(e => {{ const o = [...e.options].find(o => o.value === {w} || o.label === {w}); if (!o) return false; e.value = o.value; \
             e.dispatchEvent(new Event('input', {{bubbles: true}})); e.dispatchEvent(new Event('change', {{bubbles: true}})); return true; }})({}[0])",
            all(sel),
            w = json!(want)
        ));
        if ok == true { Ok(()) } else { Err(format!("선택지가 없다: {want}")) }
    }

    /// 다음 POST /edit 답(`waitForResponse`). `n` 은 동작 전의 답 수다.
    fn edited(&mut self, n: usize) -> Result<u16, String> {
        let end = Instant::now() + WAIT;
        while self.net.borrow().edits.len() <= n {
            if Instant::now() > end {
                return Err(format!("Timeout {}ms exceeded while waiting for event \"response\"", WAIT.as_millis()));
            }
            self.p.idle(20);
        }
        Ok(self.net.borrow().edits[n])
    }

    fn edits(&self) -> usize {
        self.net.borrow().edits.len()
    }

    fn center(&mut self, sel: &str) -> Result<(f64, f64), String> {
        self.attached(sel)?;
        Ok(self.p.rect(sel).center())
    }

    fn act(&mut self, action: &str, a: &Value) -> R {
        let s = |k: &str| a[k].as_str().unwrap_or("").to_owned();
        let none = Ok(json!({}));
        match action {
            "open" => {
                self.p.goto(&format!("{}{}", self.base, s("path")));
                none
            }
            "reload" => {
                let here = self.p.eval("location.href");
                self.p.goto(here.as_str().unwrap_or(self.base));
                none
            }
            "add" => {
                self.fill("form.add input", &s("text"))?;
                let n = self.edits();
                self.press("form.add input", "Enter")?;
                Ok(json!({"code": self.edited(n)?}))
            }
            "keys" => {
                self.fill("form.add input", "")?;
                self.p.type_text(&s("text"));
                Ok(json!({"hints": self.texts("form.add button.sug")}))
            }
            "tab" => {
                self.press("form.add input", "Tab")?;
                Ok(json!({"value": self.value("form.add input")?}))
            }
            "openRow" => {
                self.click(&format!("li[data-id=\"{}\"] > span", a["id"]))?;
                self.shown(&format!("{EDITOR} fieldset:not([disabled])"))?;
                none
            }
            "fill" => {
                self.fill(&format!("{EDITOR} [name={}]", s("field")), &s("text"))?;
                none
            }
            "value" => Ok(json!({"value": self.value(&format!("{EDITOR} [name={}]", s("field")))?})),
            "area" => {
                let scope = if a["scope"].is_string() { s("scope") } else { EDITOR.to_owned() };
                let n = self.edits();
                self.click_text(&format!("{scope} button.area"), &s("name"))?;
                Ok(json!({"code": self.edited(n)?}))
            }
            "save" => {
                let n = self.edits();
                self.click(&format!("{EDITOR} .save"))?;
                let code = self.edited(n)?;
                self.p.idle(200);
                let open = self.count(EDITOR);
                let said = if open > 0 { self.texts(&format!("{EDITOR} .said")).join(" ") } else { String::new() };
                Ok(json!({"code": code, "open": open, "said": said}))
            }
            "saveBlind" => {
                self.click(&format!("{EDITOR} .save"))?;
                self.p.idle(1000);
                let open = self.count(EDITOR);
                let said = if open > 0 { self.text(&format!("{EDITOR} .said"))? } else { json!("") };
                Ok(json!({"open": open, "said": said}))
            }
            "cancel" => {
                self.click(&format!("{EDITOR} [data-op=cancel]"))?;
                none
            }
            "rows" => Ok(json!({"ids": self.p.eval("[...document.querySelectorAll('li[data-id]')].map(e => +e.dataset.id)")})),
            "editorOpen" => Ok(json!({"open": self.count(EDITOR)})),
            "text" => Ok(json!({"text": self.text(&s("selector"))?})),
            "count" => Ok(json!({"count": self.count(&s("selector"))})),
            "wait" => {
                self.p.idle(a["ms"].as_u64().unwrap_or(0));
                none
            }
            "click" => {
                self.click(&s("selector"))?;
                none
            }
            // 완전 삭제와 기록 지우기. 미리 보기와 확인이 모두 /edit 를 부른다
            "wipe" => {
                let n = self.edits();
                self.click(&format!(".wipe [data-wipe={}]", s("key")))?;
                let code = self.edited(n)?;
                let leaves = a["leaves"].as_str().filter(|l| !l.is_empty());
                match leaves {
                    Some(l) => self.wait_js(
                        &format!("waiting for URL **{l}"),
                        &format!("location.pathname.endsWith({}) && !location.search", json!(l)),
                    )?,
                    None => self.shown(".wipe .ask:not([hidden]), .wipe .said:not(:empty)")?,
                }
                let path = self.p.eval("location.pathname");
                let asked = if leaves.is_some() { json!("") } else { self.text(".wipe")? };
                Ok(json!({"code": code, "path": path, "asked": asked}))
            }
            "typeAt" => {
                self.fill(&s("selector"), &s("text"))?;
                none
            }
            "live" => {
                self.click(&format!("{} label:has([name={}]) button.val", s("form"), s("name")))?;
                none
            }
            // 칸을 벗어나거나 Enter 로 저장한다. 판이 밀려 다시 보내면 답이 둘이다
            "leave" => {
                let n = self.edits();
                let field = format!("{} [name={}]", s("form"), s("name"));
                if a["pick"].is_string() {
                    self.select(&field, &s("pick"))?;
                } else if a["enter"] == true {
                    self.press(&field, "Control+Enter")?;
                } else {
                    self.click("h1")?;
                }
                self.p.idle(700);
                Ok(json!({"codes": self.net.borrow().edits[n..].to_vec()}))
            }
            "pickAt" => {
                self.select(&s("selector"), &s("value"))?;
                none
            }
            "valueAt" => Ok(json!({"value": self.value(&s("selector"))?})),
            "saveAt" => {
                let n = self.edits();
                self.click(&s("selector"))?;
                let code = self.edited(n)?;
                self.p.idle(500);
                Ok(json!({"code": code, "said": self.texts(".said").join(" ")}))
            }
            "drag" => {
                let ((fx, fy), (tx, ty)) = (self.center(&s("from"))?, self.center(&s("to"))?);
                self.p.mouse_move(fx, fy, 1);
                self.p.mouse_down();
                self.p.mouse_move(fx + 8.0, fy + 8.0, 1);
                self.p.mouse_move(tx, ty, 8);
                let n = self.edits();
                self.p.mouse_up();
                if a["quiet"] == true {
                    self.p.idle(300);
                    return none;
                }
                Ok(json!({"code": self.edited(n)?}))
            }
            other => Err(format!("actions[action] is not a function: {other}")),
        }
    }
}
