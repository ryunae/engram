//! 새 화면을 Chrome 으로 네 폭(360 폰, 768 패드 세로, 1180 아이패드 가로, 1440 모니터)에서 연다.
//! 역할 표시로 찾고 크기와 자리만 잰다: 가로로 넘치지 않는지, 누르는 것은 모두 44 이상인지, 지금 막대가 처음 화면에 보이는지,
//! 글꼴·htmx 가 CSP 안에서 실리는지, 오류가 없는지. `ENGRAM_WEB_SHOTS=<폴더>` 를 주면 그 폴더에 캡처(2배)를 남긴다.

mod common;

use base64::Engine;
use common::*;
use engram_testkit::Checks;
use engram_testkit::browser::{Answer, Asserts, Browser, Page, Req, View};
use engram_testkit::fake::Reply;
use engram_testkit::http::request;
use serde_json::{Value, json};

/// 브라우저 요청을 화면 서버로 넘긴다. 다른 곳으로 가는 요청은 끊는다. `served` 면 serve 문에 앞문(tailscale serve) 머리글을 붙여
/// 사람 기기에서 연 것처럼 보낸다(Origin 도 그 문의 것으로).
fn forward(open: u16, to: u16, served: bool, r: &Req) -> Answer {
    if !r.url.starts_with(&format!("http://127.0.0.1:{open}/")) {
        return Answer::Abort;
    }
    let mut pass: Vec<(&str, &str)> = r
        .headers
        .iter()
        .filter(|(k, _)| ["accept", "origin", "if-none-match", "hx-request", "content-type"].contains(&k.to_ascii_lowercase().as_str()))
        .filter(|(k, _)| !(served && k.eq_ignore_ascii_case("origin")))
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    if served {
        pass.extend(served_headers());
        // 브라우저가 붙인 Origin 을 serve 문 주소로 옮긴다. 이 탭의 주소가 아닌 값(`null` 등)은 그대로 넘겨 거절되게 둔다
        let here = format!("http://127.0.0.1:{open}");
        if let Some((_, v)) = r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("origin")) {
            pass.push(("Origin", if *v == here { "https://mac.example:8769" } else { v.as_str() }));
        }
    }
    let body = (!r.body.is_empty()).then_some(r.body.as_slice());
    let got = request(to, &r.method, r.path(), body, &pass);
    let headers = got
        .headers
        .into_iter()
        .filter(|(k, _)| !["content-length", "connection", "transfer-encoding"].contains(&k.to_ascii_lowercase().as_str()))
        .collect();
    Answer::Reply(Reply { status: got.status, headers, body: got.body })
}

const VIEWS: [(u32, u32, &str); 4] = [(360, 780, "phone"), (768, 1024, "pad"), (1180, 820, "pad"), (1440, 900, "desk")];

/// 44 보다 작은 누르는 것(보이는 것만).
const SMALL_TARGETS: &str = "[...document.querySelectorAll('a[href], button, input, select, textarea, [role=button]')]\
  .filter(e => !e.classList.contains('skip'))\
  .map(e => { const r = e.getBoundingClientRect(); return [e.outerHTML.slice(0, 90), Math.round(r.width), Math.round(r.height)]; })\
  .filter(([_, w, h]) => w > 0 && h > 0 && (w < 44 || h < 44))";

const FONTS: &str =
    "document.fonts.ready.then(() => [...document.fonts].filter(f => f.status === 'loaded').map(f => f.family.replaceAll('\"', '')))";

fn shoot(p: &mut Page, dir: &std::path::Path, name: &str, w: u32, h: u32, full: bool) {
    // 전체 캡처는 창을 문서 높이로 늘려 찍는다(붙어 다니는 막대가 제자리에 오게)
    let height = if full { p.eval("document.documentElement.scrollHeight").as_u64().unwrap() as u32 } else { h };
    p.call(
        "Emulation.setDeviceMetricsOverride",
        json!({"width": w, "height": height, "deviceScaleFactor": 2, "mobile": w < 768, "screenWidth": w, "screenHeight": height}),
    );
    if full {
        p.eval("window.scrollTo(0, 0)");
    }
    p.idle(200);
    let shot = p.call("Page.captureScreenshot", json!({"format": "png"}));
    let png = base64::engine::general_purpose::STANDARD.decode(shot["data"].as_str().unwrap()).unwrap();
    std::fs::write(dir.join(format!("{name}.png")), png).unwrap();
}

#[test]
fn now_fits_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    // 사람 기기(serve 문)에서 연 화면. 입력 칸과 끝내기 단추가 있다
    let url = format!("http://127.0.0.1:{}/now", s.local);
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let (open, to) = (s.local, s.served);
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            p.goto(&url);
            p.wait_for("document.readyState === 'complete'");
            let fonts = p.eval(FONTS);
            let what = format!("{w} {scheme}");
            let mut a = Asserts::default();
            a.eq(p.count("[data-role=section]"), 4, format!("{what} 구역 넷"));
            a.eq(p.count("[data-role=nowbar]"), 1, format!("{what} 지금 막대"));
            a.eq(p.count("[data-role=score] [data-role=lane]"), 3, format!("{what} 나와 봇 둘의 흐름 줄"));
            a.eq(p.count("[data-role=capture] input[name=text]"), 1, format!("{what} 입력 칸"));
            a.ok(p.count("[data-action=task_done]") >= 3, format!("{what} 끝내기 단추"));
            let cap = p.rect("[data-role=capture]");
            a.ok(cap.y + cap.h <= f64::from(h) + 0.5 && cap.y > f64::from(h) / 2.0, format!("{what} 입력 칸은 아래에 붙음 {cap:?}"));
            if w < 768 {
                a.ok(cap.y + cap.h <= tabs_top(&mut p) + 0.5, format!("{what} 폰 입력 칸은 탭 막대 위 {cap:?}"));
            }
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            let bar = p.rect("[data-role=nowbar]");
            a.ok(bar.y >= 0.0 && bar.y + bar.h <= f64::from(h), format!("{what} 처음 화면에 지금 막대가 보여야 함 {bar:?}"));
            let tabs = p.rect("[data-role=tabs]");
            if w < 768 {
                a.ok((tabs.y + tabs.h - f64::from(h)).abs() < 1.0, format!("{what} 폰 탭은 아래 {tabs:?}"));
            } else {
                a.ok(tabs.y < 60.0, format!("{what} 768 부터 탭은 위 막대 {tabs:?}"));
            }
            let families: Vec<&str> = fonts.as_array().unwrap().iter().filter_map(Value::as_str).collect();
            a.ok(families.contains(&"Pretendard") && families.contains(&"Hahmlet"), format!("{what} 글꼴 {families:?}"));
            let htmx = p.eval("typeof htmx");
            a.eq(htmx, json!("object"), format!("{what} htmx"));
            let bg = p.eval("getComputedStyle(document.body).backgroundColor");
            a.eq(bg, json!(if scheme == "dark" { "rgb(18, 18, 18)" } else { "rgb(255, 255, 255)" }), format!("{what} 바탕색"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots
                && (scheme == "light" || w == 360)
            {
                shoot(&mut p, d, &format!("now-{w}-{scheme}"), w, h, false);
                if scheme == "light" {
                    shoot(&mut p, d, &format!("now-{w}-full"), w, h, true);
                }
            }
            a.check(&mut c, &what);
        }
    }
}

fn tabs_top(p: &mut Page) -> f64 {
    p.rect("[data-role=tabs]").y
}

/// 폰 폭에서 적고, 끝내고, 되돌린다. 칸 아래 풀이 칩, 돌아온 알림, 되돌리기 단추가 보이는지 본다. 이 맥 안 문은 보기만 띠다.
#[test]
fn write_done_and_undo_on_a_phone() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let url = format!("http://127.0.0.1:{}/now", s.local);
    let (open, to) = (s.local, s.served);
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&url);
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    p.fill("#cap", "내일 우체국 가기 #집");
    p.wait_for("document.querySelectorAll('[data-role=say] [data-role=chip]').length === 3");
    let say = p.text("[data-role=say]");
    a.ok(say.contains("내일") && say.contains("#집"), format!("풀이 칩 {say}"));
    let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
    a.ok(over <= 0.0, format!("칩이 나와도 가로로 {over}px 넘침"));
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
        shoot(&mut p, d, "now-360-typing", 360, 780, false);
    }
    p.press("Enter");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=added]')");
    a.eq(p.eval("location.search"), json!(""), "알림을 띄운 뒤 주소의 물음 칸을 지움");
    p.click("[data-role=row][data-id='201'] [data-action=task_done]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=done]')");
    a.eq(p.count("[data-role=toast] [data-action=revert_change]"), 1, "끝낸 뒤 되돌리기 단추");
    let small = p.eval(SMALL_TARGETS);
    a.ok(small.as_array().is_some_and(Vec::is_empty), format!("알림이 뜬 화면 44 보다 작은 것 {small}"));
    if let Some(d) = &shots {
        shoot(&mut p, d, "now-360-done", 360, 780, false);
    }
    p.click("[data-role=toast] [data-action=revert_change]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=reverted]')");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    a.check(&mut c, "phone flow");
    drop(p);

    // 이 맥 안 문: 입력 칸 자리에 보기만 띠
    let port = s.local;
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(port, port, false, r));
    p.goto(&url);
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    a.eq(p.count("[data-role=capture][data-read-only=local_read_only]"), 1, "보기만 띠");
    a.eq(p.count("[data-action]"), 0, "보기만이면 쓰는 단추 없음");
    if let Some(d) = &shots {
        shoot(&mut p, d, "now-360-local", 360, 780, false);
    }
    a.check(&mut c, "local read only");
}

/// 식단 한 줄과 찾기. 폰에서 끼니 칩이 보이고 넣으면 알림이 뜬다. `?낱말` 은 찾기 화면으로 가고, 찾기 화면은 네 폭에서 넘치지 않는다.
#[test]
fn meal_and_find_on_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let url = format!("http://127.0.0.1:{}/now", s.local);
    let (open, to) = (s.local, s.served);
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&url);
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    p.fill("#cap", "식단 점심 비빔밥");
    p.wait_for("document.querySelectorAll('[data-role=say] [data-role=chip]').length === 3");
    let say = p.text("[data-role=say]");
    a.ok(say.contains("식단") && say.contains("점심") && say.contains("오늘"), format!("식단 칩 {say}"));
    p.press("Enter");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=ate]')");
    p.fill("#cap", "?여행");
    p.wait_for("document.querySelectorAll('[data-role=say] [data-role=chip]').length === 1");
    p.press("Enter");
    p.wait_for("location.pathname === '/find'");
    p.wait_for("document.readyState === 'complete'");
    a.eq(p.count("[data-role=section][data-section=found] [data-role=row]"), 2, "찾은 줄 둘");
    a.check(&mut c, "meal and find on a phone");
    drop(p);

    let find = format!("http://127.0.0.1:{}/find?q=%EC%97%AC%ED%96%89", s.local);
    for (w, h, kind) in VIEWS {
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        p.goto(&find);
        p.wait_for("document.readyState === 'complete'");
        let what = format!("find {w}");
        let mut a = Asserts::default();
        a.eq(p.count("[data-role=row] a.t"), 2, format!("{what} 제목은 옛 화면으로 잇는 링크"));
        a.eq(p.count("[data-role=capture] input[name=text]"), 1, format!("{what} 입력 칸"));
        let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
        a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
        let small = p.eval(SMALL_TARGETS);
        a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
        let errors = p.errors(&[]);
        a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
        if let Some(d) = &shots {
            std::fs::create_dir_all(d).unwrap();
            shoot(&mut p, d, &format!("find-{w}"), w, h, false);
        }
        a.check(&mut c, &what);
    }
}
