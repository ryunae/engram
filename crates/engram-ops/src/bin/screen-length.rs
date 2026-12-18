//! `screen-length`. 운영 화면을 폰 폭(390×844)과 넓은 화면(1440×900)으로 열어 문서 높이÷화면 높이, 곧 몇 화면 길이인지 잰다(12/18).
//! 넘는 기준은 두 폭 모두 8 화면이다.
//!
//!   screen-length [BASE]    BASE 기본 http://127.0.0.1:8766
//!
//! GET 만 보낸다. 다른 방법의 요청과 `/seen`·`/edit`, BASE 밖 주소는 브라우저 안에서 막는다(운영에 쓰지 않는다).
//! Chrome 은 시험 장치(engram-testkit `Browser`)로 띄운다. 운영 릴리스에 담지 않고 `bin/engram-audit-daily` 가 체크아웃에서
//! 주 1회 cargo run 으로 돌린다.
//! 표준 출력: JSON `{"limit":8,"views":[{"width":390,"height":844,"pages":[{"path":"/","screens":2.3}]},…],"over":["/notes 390 9.1"]}`.
//! `over` 는 맨 끝 키이고 줄마다 경로로 시작한다(`bin/engram-audit-daily` 가 그렇게 읽는다).
//! 200 이 아닌 화면은 `{"path","error"}` 로 적고 재지 않는다.
//! 종료 코드: 0 모두 8 화면 이하, 1 넘는 화면 있음, 3 넘는 화면은 없지만 못 연 화면 있음. Chrome 이 안 뜨면 패닉(101).

use std::cell::Cell;
use std::io::Read;
use std::process::ExitCode;
use std::time::Duration;

use engram_ops::{args, err, out};
use engram_testkit::browser::{Answer, Browser, Reply, Req, View};
use serde_json::json;

const PAGES: &[&str] = &[
    "/",
    "/?view=week",
    "/?view=month",
    "/inbox",
    "/tasks",
    "/events",
    "/notes",
    "/projects",
    "/bots",
    "/types",
    "/ai",
    "/dev",
    "/status",
    "/schedule",
    "/retro",
];
/// (폭, 높이, 폰인지)
const VIEWS: [(u32, u32, bool); 2] = [(390, 844, true), (1440, 900, false)];
const LIMIT: f64 = 8.0;

/// 브라우저 요청을 BASE 에 GET 으로만 넘긴다. 넘긴 문서의 상태 코드는 `nav` 에 적는다.
fn pass(agent: &ureq::Agent, base: &str, r: &Req, nav: &Cell<u16>) -> Answer {
    let path = r.pathname();
    if r.method != "GET" || !r.url.starts_with(base) || path == "/seen" || path == "/edit" || path.ends_with("/edit") {
        return Answer::Abort;
    }
    let res = match agent.get(&r.url).call() {
        Ok(res) | Err(ureq::Error::Status(_, res)) => res,
        Err(_) => return Answer::Abort,
    };
    if r.navigation {
        nav.set(res.status());
    }
    let mut reply = Reply { status: res.status(), headers: Vec::new(), body: Vec::new() };
    for n in res.headers_names() {
        if !["content-length", "transfer-encoding", "connection"].contains(&n.to_ascii_lowercase().as_str()) {
            reply.headers.extend(res.header(&n).map(|v| (n.clone(), v.to_owned())));
        }
    }
    if res.into_reader().read_to_end(&mut reply.body).is_err() {
        return Answer::Abort;
    }
    Answer::Reply(reply)
}

fn main() -> ExitCode {
    let argv = args();
    if argv.len() > 1 || argv.first().is_some_and(|a| a.starts_with('-')) {
        err("usage: screen-length [BASE]");
        return ExitCode::from(2);
    }
    let base = argv.first().map_or("http://127.0.0.1:8766", String::as_str).trim_end_matches('/').to_owned();
    let agent = ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(30)).build();
    let mut b = Browser::launch();
    let (mut views, mut over, mut failed) = (Vec::new(), Vec::new(), false);
    for (w, h, phone) in VIEWS {
        let view = if phone { View::new(w, h).phone() } else { View::new(w, h) };
        let mut pages = Vec::new();
        for path in PAGES {
            let nav = Cell::new(0);
            let mut p = b.page(view.clone(), |r| pass(&agent, &base, r, &nav));
            p.watch_busy();
            p.goto(&format!("{base}{path}"));
            if nav.get() != 200 {
                failed = true;
                pages.push(json!({"path": path, "error": format!("상태 {}", nav.get())}));
                continue;
            }
            p.quiet();
            let screens = p.eval("Math.round(document.documentElement.scrollHeight / innerHeight * 10) / 10").as_f64().unwrap_or(0.0);
            if screens > LIMIT {
                over.push(format!("{path} {w} {screens}"));
            }
            pages.push(json!({"path": path, "screens": screens}));
        }
        views.push(json!({"width": w, "height": h, "pages": pages}));
    }
    let code = if !over.is_empty() {
        1
    } else if failed {
        3
    } else {
        0
    };
    let report = json!({"limit": LIMIT, "views": views, "over": over});
    out(&serde_json::to_string_pretty(&report).unwrap_or_default());
    ExitCode::from(code)
}
