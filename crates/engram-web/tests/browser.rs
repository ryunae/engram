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
use std::cell::RefCell;
use std::rc::Rc;

/// 브라우저 요청을 화면 서버로 넘긴다. 다른 곳으로 가는 요청은 끊는다. `served` 면 serve 문에 앞문(tailscale serve) 머리글을 붙여
/// 사람 기기에서 연 것처럼 보낸다(Origin 도 그 문의 것으로).
fn forward(open: u16, to: u16, served: bool, r: &Req) -> Answer {
    if !r.url.starts_with(&format!("http://127.0.0.1:{open}/")) {
        return Answer::Abort;
    }
    let mut pass: Vec<(&str, &str)> = r
        .headers
        .iter()
        .filter(|(k, _)| {
            ["accept", "origin", "if-none-match", "hx-request", "content-type", "cookie", "referer"]
                .contains(&k.to_ascii_lowercase().as_str())
        })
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

/// 쿠키를 쓰는 탭의 처리기. 가로챈 요청에는 브라우저 쿠키가 실리지 않고 채운 답의 `Set-Cookie` 도 저장되지 않아서,
/// 탭마다 쿠키 통을 들고 브라우저 대신 싣고 받는다.
fn forward_jar(open: u16, to: u16, served: bool, jar: Rc<RefCell<Vec<(String, String)>>>) -> impl FnMut(&Req) -> Answer {
    move |r: &Req| {
        let mut r = r.clone();
        let sent = jar.borrow().iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        if !sent.is_empty() {
            r.headers.push(("Cookie".to_owned(), sent));
        }
        let got = forward(open, to, served, &r);
        if let Answer::Reply(reply) = &got {
            for (_, v) in reply.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie")) {
                let pair = v.split(';').next().unwrap_or_default();
                let (k, val) = pair.split_once('=').unwrap_or((pair, ""));
                let mut j = jar.borrow_mut();
                j.retain(|(n, _)| n != k);
                if !v.contains("Max-Age=0") {
                    j.push((k.to_owned(), val.to_owned()));
                }
            }
        }
        got
    }
}

/// 별 지도에서 이름·둘째 줄이 원(고리)이나 다른 별의 글에 4px 안으로 다가온 것. 글은 줄 상자로 잰다.
const MAP_TIGHT: &str = "(() => { const R = e => e.getBoundingClientRect();\
  const all = [...document.querySelectorAll('main [data-role=star-map] svg a')];\
  const out = [];\
  all.forEach((s, i) => s.querySelectorAll('text.nm, text.ct').forEach(t => { const x = R(t);\
    all.forEach((o, j) => { o.querySelectorAll('circle.disc, circle.lit').forEach(c => { const r = R(c), cx = r.x + r.width / 2, cy = r.y + r.height / 2;\
        if (Math.hypot(Math.max(x.left - cx, 0, cx - x.right), Math.max(x.top - cy, 0, cy - x.bottom)) < r.width / 2 + (i === j ? 1 : 4)) out.push([t.textContent, o.getAttribute('aria-label')]); });\
      if (i < j) o.querySelectorAll('text.nm, text.ct').forEach(u => { const y = R(u);\
        if (x.left < y.right + 4 && y.left < x.right + 4 && x.top < y.bottom + 4 && y.top < x.bottom + 4) out.push([t.textContent, u.textContent]); }); }); }));\
  return out; })()";

const VIEWS: [(u32, u32, &str); 4] = [(360, 780, "phone"), (768, 1024, "pad"), (1180, 820, "pad"), (1440, 900, "desk")];

/// 44 보다 작은 누르는 것(보이는 것만). 노트 본문 글 사이의 링크는 뺀다(WCAG 2.5.8 의 글줄 안 예외: 줄 높이에 묶인다).
const SMALL_TARGETS: &str = "[...document.querySelectorAll('a[href], button, input, select, textarea, [role=button]')]\
  .filter(e => !e.classList.contains('skip') && !(e.tagName === 'A' && e.closest('[data-role=item-body]')))\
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
            a.eq(p.count("[data-role=section]"), 5, format!("{what} 구역 다섯(봇이 하는 중 포함)"));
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
            } else if w < 1200 {
                a.ok(tabs.y < 60.0, format!("{what} 768 부터 탭은 위 막대 {tabs:?}"));
            } else {
                // 1200 부터는 왼쪽 옆 메뉴(위에서 아래로 쌓인다)
                let top = p.rect("header.top");
                a.ok(
                    top.x == 0.0 && top.y == 0.0 && top.w < 100.0 && (top.h - f64::from(h)).abs() < 1.0,
                    format!("{what} 옆 메뉴 {top:?}"),
                );
                a.ok(tabs.x >= 0.0 && tabs.x + tabs.w <= top.w && tabs.h > tabs.w, format!("{what} 1200 부터 탭은 옆 메뉴 {tabs:?}"));
            }
            let families: Vec<&str> = fonts.as_array().unwrap().iter().filter_map(Value::as_str).collect();
            a.ok(families.contains(&"Pretendard"), format!("{what} 글꼴 {families:?}"));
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

/// 움직임 시험이 문서마다 먼저 심는 글: 페이지가 부른 Web Animations(누구에게)와 문서 사이 전환이 돌았는지(`ran`) 건너뛰었는지(`skipped`).
const MOTION_SPY: &str = "(() => { window.__moves = []; const f = Element.prototype.animate; \
  Element.prototype.animate = function (k, o) { window.__moves.push(this.getAttribute('data-id') || this.id || this.tagName); return f.call(this, k, o); }; \
  addEventListener('pagereveal', e => { const t = e.viewTransition; window.__vt = t ? 'wait' : 'off'; \
    if (t) t.ready.then(() => { window.__vt = 'ran'; }, () => { window.__vt = 'skipped'; }); }); })()";

const POLL: &str = "document.getElementById('main').dispatchEvent(new Event('every'))";

/// 문서 사이 전환이 돌았거나 건너뛰었거나 없었다. pagereveal 은 load 뒤 첫 그림 때 오기도 해서 아직 없을(undefined) 때는 기다린다.
const VT_SETTLED: &str = "['ran', 'skipped', 'off'].includes(window.__vt)";

/// 움직임을 켠 기기. 다시 읽기 때 자리가 바뀐 줄은 미끄러지고 새 줄은 내려앉는다. 줄 제목을 눌러 항목으로 가고 돌아오는 것은
/// 문서 사이 전환이고 제목에 같은 이름표가 붙는다. 할 일을 끝내면 체크한 채 머문 뒤 접고 보내고, 다시 열린 같은 쪽은 전환 없이 그 아래 줄을 같은 높이에 둔다.
/// 1200 이상은 가운데 칸만 바뀐다. 네 폭 모두 넘치지 않고, 폰의 아래 탭은 본문 위에 그려진다(이름표가 만드는 쌓임 맥락).
/// 움직임을 줄인 기기(다른 시험 모두)는 이 가운데 아무것도 돌지 않는다.
#[test]
fn motion_on_a_phone_and_wide() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let url = format!("http://127.0.0.1:{}/now", s.local);
    let (open, to) = (s.local, s.served);
    let row = "#main [data-role=row][data-id='201']";
    let center = format!("document.querySelector(\"{row}\").scrollIntoView({{block: 'center'}})");

    for (w, h, kind) in VIEWS {
        let mut view = View::new(w, h).motion();
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        p.goto(&url);
        p.wait_for("document.readyState === 'complete'");
        p.wait_animations();
        let mut a = Asserts::default();
        let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
        a.ok(over <= 0.0, format!("움직임 {w} 가로로 {over}px 넘침"));
        if kind == "phone" {
            let top = p.eval(
                "(() => { const t = document.querySelector('[data-role=tabs]').getBoundingClientRect(); \
                 return !!document.elementFromPoint(t.left + t.width / 2, t.top + t.height / 2).closest('[data-role=tabs]'); })()",
            );
            a.eq(top, json!(true), "폰 아래 탭이 본문 위에");
        }
        if let Some(d) = &shots {
            shoot(&mut p, d, &format!("motion-now-{w}"), w, h, false);
        }
        a.check(&mut c, format!("motion widths {w}"));
    }

    let mut p = b.page(View::new(360, 780).phone().motion(), move |r| forward(open, to, true, r));
    p.init_script(MOTION_SPY);
    p.goto(&url);
    p.wait_for("document.readyState === 'complete'");
    p.wait_animations();
    let mut a = Asserts::default();
    // 다: 묶음의 첫 줄을 끝으로 옮겨 두고 다시 읽으면 서버 차례로 돌아오며 미끄러진다. 한 줄을 빼 두면 다시 들어오며 내려앉는다
    let moved = p.eval(
        "(() => { const g = [...document.querySelectorAll('#main .rows')].find(g => g.querySelectorAll(':scope > [data-role=row][data-id]').length >= 2); \
         g.scrollIntoView({block: 'center'}); const r = g.firstElementChild; g.append(r); window.__moves = []; return r.getAttribute('data-id'); })()",
    );
    p.eval(POLL);
    p.wait_for("window.__moves.length > 0");
    let got = p.eval("window.__moves");
    a.ok(got.as_array().is_some_and(|m| m.contains(&moved)), format!("옮긴 줄 {moved} 이 미끄러짐 {got}"));
    p.wait_animations();
    let fresh = p.eval(&format!(
        "(() => {{ const r = document.querySelector(\"#main [data-role=row][data-id='{}']\"); r.parentElement.scrollIntoView({{block: 'center'}}); \
         r.remove(); window.__moves = []; return r.getAttribute('data-id'); }})()",
        moved.as_str().unwrap_or_default()
    ));
    p.eval(POLL);
    p.wait_for("window.__moves.length > 0");
    let got = p.eval("window.__moves");
    a.ok(got.as_array().is_some_and(|m| m.contains(&fresh)), format!("새로 들어온 줄 {fresh} 이 내려앉음 {got}"));
    p.wait_animations();

    // 가: 줄 제목을 누르면 문서 사이 전환으로 항목 화면에. 항목 제목에 줄 제목과 같은 이름표. 돌아올 때도 전환, 끝나면 이름표를 뗀다
    p.eval(&center);
    p.click(&format!("{row} a.t"));
    p.wait_for(&format!("location.pathname === '/items/201' && document.readyState === 'complete' && {VT_SETTLED}"));
    a.eq(p.eval("window.__vt"), json!("ran"), "항목으로 갈 때 전환");
    a.eq(p.eval("getComputedStyle(document.querySelector('.item .ihd h1')).viewTransitionName"), json!("vt-title"), "항목 제목 이름표");
    p.wait_animations();
    p.click("header.top a.mark");
    p.wait_for(&format!("location.pathname === '/now' && document.readyState === 'complete' && {VT_SETTLED}"));
    a.eq(p.eval("window.__vt"), json!("ran"), "지금으로 돌아올 때 전환");
    p.wait_animations();
    a.eq(p.count("#main .vt"), 0, "전환이 끝나면 줄 이름표를 뗀다");

    // 나: 끝내기. 체크한 채 머물고(.ticking) 접힌 뒤 보낸다. 같은 쪽으로 돌아오니 전환은 건너뛰고, 아래 줄이 보던 높이에
    p.eval(&center);
    let before = p.eval(&format!(
        "(() => {{ const r = document.querySelector(\"{row}\"), n = r.nextElementSibling; const o = n || r.previousElementSibling; \
         return [o.getAttribute('data-id'), o.getBoundingClientRect().top - (n ? r.getBoundingClientRect().height : 0)]; }})()"
    ));
    p.click(&format!("{row} [data-action=task_done]"));
    p.wait_for("!!document.querySelector('#main .row.ticking')");
    p.wait_for(&format!("!!document.querySelector('[data-role=toast][data-code=done]') && {VT_SETTLED}"));
    a.eq(p.eval("window.__vt"), json!("skipped"), "같은 쪽으로 돌아오는 전환은 건너뜀");
    let (id, want) = (before[0].as_str().unwrap_or_default().to_owned(), before[1].as_f64().unwrap_or_default());
    let now = p.eval(&format!(
        "(() => {{ const n = document.querySelector(\"#main [data-role=row][data-id='{id}']\"); \
         return [n.getBoundingClientRect().top, window.scrollY, document.documentElement.scrollHeight - window.innerHeight]; }})()"
    ));
    let (top, y, max) = (now[0].as_f64().unwrap(), now[1].as_f64().unwrap(), now[2].as_f64().unwrap());
    a.ok(
        (top - want).abs() <= 3.0 || y <= 0.0 || y >= max - 1.0,
        format!("끝낸 줄 아래 줄 {id} 높이 {top}, 보던 높이 {want} (scrollY {y} / {max})"),
    );
    if let Some(d) = &shots {
        shoot(&mut p, d, "motion-done-360", 360, 780, false);
    }
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    a.check(&mut c, "motion phone");
    drop(p);

    // 1200 이상: 가운데 칸만 바뀌고 제목 이름표는 없다
    let mut p = b.page(View::new(1440, 900).motion(), move |r| forward(open, to, true, r));
    p.init_script(MOTION_SPY);
    p.goto(&url);
    p.wait_for("document.readyState === 'complete'");
    p.wait_animations();
    let mut a = Asserts::default();
    p.click(&format!("{row} a.t"));
    p.wait_for(&format!("location.pathname === '/items/201' && document.readyState === 'complete' && {VT_SETTLED}"));
    a.eq(p.eval("window.__vt"), json!("ran"), "넓은 화면 전환");
    a.eq(
        p.eval("getComputedStyle(document.querySelector('.item .ihd h1')).viewTransitionName"),
        json!("none"),
        "넓은 화면 제목 이름표 없음",
    );
    a.eq(
        p.eval("getComputedStyle(document.querySelector('main[data-tri] > .detail')).viewTransitionName"),
        json!("vt-detail"),
        "가운데 칸 이름표",
    );
    p.wait_animations();
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    a.check(&mut c, "motion wide");
}

/// 식단 한 줄과 찾기, 식단 표. 폰에서 끼니 칩이 보이고 넣으면 알림이 뜬다. `?낱말` 은 찾기 화면으로 가고, 찾기 칸으로 다시 찾고
/// 종류 칩과 더보기가 된다. 뜻이 비슷한 것은 쪽이 뜬 뒤 맨 아래에 붙는다. 식단 표의 적기 칸으로 넣으면 표로 돌아와 오늘 줄이 맨 위다.
/// 찾기 화면과 식단 표는 네 폭과 밝음·어둠에서 넘치지 않고 누르는 것은 44 이상이다. 768 부터 표 머리 줄이 보인다.
#[test]
fn meal_and_find_on_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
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
    a.eq(p.count("[data-role=section][data-section=found] [data-role=row]"), 5, "찾은 줄 다섯(끝낸 일, 그만둔 일 포함)");
    a.eq(p.value("#q-find"), "여행".to_owned(), "찾기 칸에 지금 찾는 말");
    p.wait_for("!!document.querySelector('[data-section=near] [data-role=row]')");
    a.eq(p.count("[data-role=find-near-later]"), 0, "나중 칸은 받은 조각으로 바뀐다");
    a.eq(p.count("[data-section=near] [data-role=row]"), 1, "뜻이 비슷한 것 하나");
    // 종류 칩: 할 일만
    p.click("[data-role=find-kinds] a[data-code=task]");
    p.wait_for("location.search.includes('k=task') && document.readyState === 'complete'");
    a.eq(p.count("[data-section=found] [data-role=row]"), 3, "할 일만(끝낸 일, 그만둔 일 포함)");
    // 찾기 칸으로 다시 찾고 더보기
    p.fill("#q-find", "메모");
    p.press("Enter");
    p.wait_for("decodeURIComponent(location.search).includes('메모') && document.readyState === 'complete'");
    a.ok(p.eval("location.search").as_str().is_some_and(|q| q.contains("k=task")), "고른 종류는 남는다");
    p.click("[data-role=find-kinds] a[data-code=all]");
    p.wait_for("!location.search.includes('k=') && document.readyState === 'complete'");
    a.eq(p.count("[data-section=found] [data-role=row]"), 50, "처음 50개");
    p.click("[data-section=found] [data-role=more] a");
    p.wait_for("location.search.includes('n=100') && document.readyState === 'complete'");
    a.eq(p.count("[data-section=found] [data-role=row]"), 100, "더보기로 100개");
    // 식단 표: 적기 칸으로 넣으면 표로 돌아온다
    p.goto(&format!("http://127.0.0.1:{open}/about/_meals"));
    p.wait_for("document.readyState === 'complete'");
    a.eq(p.count("[data-role=table-row]"), 50, "식단 50일");
    p.fill("[data-role=meal-add] input[name=text]", "저녁 카레");
    p.press("Enter");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=ate]')");
    a.eq(p.eval("location.pathname").as_str().map(str::to_owned), Some("/about/_meals".to_owned()), "표로 돌아온다");
    let first = p.text("[data-role=table-row]");
    a.ok(first.contains("오늘") && first.contains("비빔밥") && first.contains("카레"), format!("오늘 줄이 맨 위 {first}"));
    a.check(&mut c, "meal and find on a phone");
    drop(p);

    let find = format!("http://127.0.0.1:{open}/find?q=%EC%97%AC%ED%96%89");
    let meals = format!("http://127.0.0.1:{open}/about/_meals");
    for (w, h, kind, scheme) in VIEWS.into_iter().flat_map(|(w, h, k)| [(w, h, k, "light"), (w, h, k, "dark")]) {
        let mut view = View::new(w, h);
        view.color_scheme = scheme;
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        for (url, name) in [(&find, "find"), (&meals, "meals")] {
            p.goto(url);
            p.wait_for("document.readyState === 'complete'");
            let what = format!("{name} {w} {scheme}");
            let mut a = Asserts::default();
            if name == "find" {
                p.wait_for("!!document.querySelector('[data-section=near] [data-role=row]')");
                a.eq(p.count("[data-role=row] a.t[href^='/items/']"), 6, format!("{what} 제목은 항목 화면으로 잇는 링크"));
            } else {
                a.eq(p.count("a[data-role=table-row][href^='/items/']"), 50, format!("{what} 줄 전체가 항목 링크"));
                let head = p.eval("getComputedStyle(document.querySelector('.ltab .thd')).display").as_str().map(str::to_owned);
                a.eq(head.as_deref() != Some("none"), w >= 768, format!("{what} 표 머리 줄은 768 부터"));
                // 같은 칸은 줄마다 같은 자리(768 부터)
                if w >= 768 {
                    let lefts = p.eval("[...document.querySelectorAll('.ltab .tr')].slice(0, 5).map(r => Math.round(r.querySelectorAll('.tc')[1].getBoundingClientRect().left))");
                    let lefts: Vec<i64> = lefts.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
                    a.ok(lefts.windows(2).all(|x| x[0] == x[1]), format!("{what} 점심 칸 자리 {lefts:?}"));
                }
            }
            a.eq(p.count("[data-role=capture] input[name=text]"), 1, format!("{what} 입력 칸"));
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots {
                shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, false);
            }
            a.check(&mut c, &what);
        }
    }
}

/// 항목 화면: 노트를 읽고 고친다. 네 폭에서 본문 보기와 고치기 양식이 넘치지 않고, 양식 칸은 입력 칸과 높이가 같다.
/// 폰에서 제목과 본문을 고쳐 저장하면 알림이 뜨고 고친 글이 보인다. 식단 노트는 틀 칸이 양식 칸으로 나온다.
#[test]
fn item_page_and_edit_on_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    // 어두운 바탕은 일정 자세히 칸(이 날 단추, 할 일 넣는 칸)만 본다
    for (w, h, kind, scheme) in VIEWS.into_iter().flat_map(|(w, h, k)| [(w, h, k, "light"), (w, h, k, "dark")]) {
        let mut view = View::new(w, h);
        view.color_scheme = scheme;
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        let pages: &[(&str, &str)] = &[
            ("/items/301", "read"),
            ("/items/301?edit=1", "edit"),
            ("/items/311?edit=1", "meal"),
            ("/items/201", "task"),
            ("/items/401", "event"),
            ("/items/401?edit=1", "event-edit"),
            ("/items/432?on=2026-12-30", "event-day"),
            ("/items/304", "pics"),
            ("/items/305?part=3", "paged"),
        ];
        for &(path, name) in pages.iter().filter(|(_, n)| scheme == "light" || n.starts_with("event")) {
            p.goto(&format!("http://127.0.0.1:{open}{path}"));
            p.wait_for("document.readyState === 'complete'");
            let what = if scheme == "light" { format!("item {name} {w}") } else { format!("item {name} {w} {scheme}") };
            let mut a = Asserts::default();
            a.eq(p.count("[data-role=item]"), 1, format!("{what} 항목 하나"));
            if name == "read" {
                a.eq(p.count("[data-role=item-body] strong"), 1, format!("{what} 본문을 그린다"));
                a.eq(p.count("[data-role=item] [data-action=edit]"), 1, format!("{what} 고치기 단추"));
            } else if name == "pics" {
                // 그림은 이 화면에서 실린다(셋 모두). 커버는 본문 폭, 두 장은 한 줄 두 칸
                p.wait_for("[...document.querySelectorAll('[data-role=item-body] img')].every(i => i.complete)");
                let loaded = p.eval("[...document.querySelectorAll('[data-role=item-body] img')].filter(i => i.naturalWidth > 0).length");
                a.eq(loaded.as_u64(), Some(3), format!("{what} 그림 셋이 실린다"));
                let body = p.rect("[data-role=item-body]");
                let cover = p.rect("[data-role=item-body] p.cover img");
                a.ok((cover.w - body.w).abs() < 1.0 && cover.h >= 119.0, format!("{what} 커버 {cover:?} 본문 {body:?}"));
                let two = p.eval(
                    "[...document.querySelectorAll('[data-role=item-body] p.pics img')].map(i => { const r = i.getBoundingClientRect(); return [r.x, r.y, r.width]; })",
                );
                let two = two.as_array().cloned().unwrap_or_default();
                a.ok(
                    two.len() == 2 && (two[0][1].as_f64() == two[1][1].as_f64()) && two[1][0].as_f64() > two[0][0].as_f64(),
                    format!("{what} 두 장은 한 줄 {two:?}"),
                );
                a.eq(p.count("[data-role=item-body] .wcard a[href='/items/301']"), 1, format!("{what} 링크 카드"));
                let card = p.rect("[data-role=item-body] .wcard a");
                a.ok(card.h >= 44.0, format!("{what} 링크 카드 높이 {card:?}"));
                a.eq(p.count("[data-role=item-body] a[href^='/file/']"), 3, format!("{what} 붙인 파일 칩"));
                a.eq(p.count("[data-role=item-body] a.wnew[href^='/open?name=']"), 1, format!("{what} 없는 링크"));
            } else if name == "paged" {
                a.eq(p.count("[data-role=turn] a[rel=prev][href='/items/305?part=2']"), 1, format!("{what} 앞 쪽"));
                a.eq(p.count("[data-role=turn] a[rel=next][href='/items/305?part=4']"), 1, format!("{what} 다음 쪽"));
                let prev = p.rect("[data-role=turn] a[rel=prev]");
                let next = p.rect("[data-role=turn] a[rel=next]");
                a.ok((prev.y - next.y).abs() < 1.0 && next.x > prev.x, format!("{what} 앞 쪽과 다음 쪽은 한 줄 {prev:?} {next:?}"));
            } else if name == "task" || name == "event" || name == "event-day" {
                // 자세히 칸: 이름 칸은 한 줄, 값은 이름 옆(폰도 같은 줄)
                // 할 일은 프로젝트, 사람과 장소(비어도 연결 단추), 앞일, 뒷일(열린 할 일은 상태 줄 없음)
                // 일정은 날짜, 시각, 반복, 제외한 날, 프로젝트, 사람과 장소, 할 일(넣는 칸)
                // 되풀이 일정의 한 회차는 날짜, 시각, 반복, 이 날, 사람과 장소, 할 일
                let keys = match name {
                    "task" => 4,
                    "event" => 7,
                    _ => 6,
                };
                a.eq(p.count("[data-role=plan] > div"), keys, format!("{what} 자세히 줄"));
                let dt = p.rect("[data-role=plan] > div dt");
                let dd = p.rect("[data-role=plan] > div dd");
                a.ok(dd.x > dt.x + dt.w - 0.5 && (dd.y - dt.y).abs() < 4.0, format!("{what} 값은 이름 옆 {dt:?} {dd:?}"));
                if name == "task" {
                    a.eq(p.count("[data-role=plan] [data-key=before] a[href='/items/202']"), 1, format!("{what} 앞일 링크"));
                    a.eq(p.count("[data-role=plan] [data-key=before] [data-action=link_remove]"), 1, format!("{what} 앞일 떼기 단추"));
                    a.eq(p.count("[data-role=plan] [data-role=link-open]"), 2, format!("{what} 연결 추가 두 곳"));
                    a.eq(p.count("[data-role=item-acts] [data-action=task_done]"), 1, format!("{what} 끝내기 단추"));
                }
                if name == "event-day" {
                    a.eq(p.count("[data-role=plan] [data-key=occ] [data-action]"), 2, format!("{what} 이 날만 수정, 이 날만 제외"));
                    // 할 일 넣는 칸은 공용 한 줄 넣기 칸이라 위 입력 칸, 일정 화면의 넣기 칸과 같은 높이다
                    let cap = p.rect("[data-role=capture] input[name=text]");
                    let put = p.rect("[data-role=plan-put] input[name=text]");
                    let plan = p.rect("[data-role=plan]");
                    a.ok((cap.h - put.h).abs() < 0.5, format!("{what} 할 일 칸 높이 {} = 입력 칸 {}", put.h, cap.h));
                    a.ok(put.x + put.w <= plan.x + plan.w + 0.5, format!("{what} 할 일 칸은 자세히 칸 안 {put:?} {plan:?}"));
                }
            } else {
                let cap = p.rect("[data-role=capture] input[name=text]");
                let title = p.rect("[data-role=item-edit] input[name=title]");
                a.ok((cap.h - title.h).abs() < 0.5, format!("{what} 양식 칸 높이 {} = 입력 칸 {}", title.h, cap.h));
                if name == "edit" {
                    let area = p.rect("[data-role=item-edit] textarea[name=body]");
                    a.ok(area.h >= 200.0 && area.w >= title.w - 0.5, format!("{what} 본문 칸 {area:?}"));
                } else if name == "event-edit" {
                    for k in ["end", "end_day", "repeat", "project"] {
                        let r = p.rect(&format!("[data-role=item-edit] input[name={k}]"));
                        a.ok(
                            (r.h - title.h).abs() < 0.5 && (r.w - title.w).abs() < 0.5,
                            format!("{what} {k} 칸은 제목 칸과 같은 크기 {r:?}"),
                        );
                    }
                } else {
                    a.eq(p.count("[data-role=item-edit] input[name^='f.']"), 2, format!("{what} 끼니 칸 둘"));
                }
            }
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots {
                let file = if scheme == "light" { format!("item-{name}-{w}") } else { format!("item-{name}-{w}-{scheme}") };
                shoot(&mut p, d, &file, w, h, !matches!(name, "meal" | "task" | "event" | "event-day"));
            }
            a.check(&mut c, &what);
        }
    }

    // 폰에서 고쳐 저장한다
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/items/301"));
    p.wait_for("document.readyState === 'complete'");
    p.click("[data-role=item] [data-action=edit]");
    p.wait_for("!!document.querySelector('[data-role=item-edit] textarea')");
    let mut a = Asserts::default();
    p.fill("[data-role=item-edit] input[name=title]", "저녁 생각");
    p.fill("[data-role=item-edit] textarea[name=body]", "# 저녁 생각\n\n고친 **글**");
    p.eval("document.querySelector('[data-role=item-edit] [data-action=edit]').scrollIntoView({block: 'center'})");
    p.click("[data-role=item-edit] [data-action=edit]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=saved]')");
    a.eq(p.text("[data-role=item] h1"), "저녁 생각".to_owned(), "고친 제목");
    a.eq(p.text("[data-role=item-body] strong"), "글".to_owned(), "고친 본문");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    if let Some(d) = &shots {
        shoot(&mut p, d, "item-saved-360", 360, 780, false);
    }
    a.check(&mut c, "item edit on a phone");

    // 폰에서 일정의 반복과 끝 시각을 고친다
    p.goto(&format!("http://127.0.0.1:{open}/items/401?edit=1"));
    p.wait_for("!!document.querySelector('[data-role=item-edit] input[name=repeat]')");
    let mut a = Asserts::default();
    p.fill("[data-role=item-edit] input[name=repeat]", "평일");
    p.fill("[data-role=item-edit] input[name=end]", "11:30");
    p.eval("document.querySelector('[data-role=item-edit] [data-action=edit]').scrollIntoView({block: 'center'})");
    p.click("[data-role=item-edit] [data-action=edit]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=saved]')");
    a.eq(p.text("[data-role=plan] [data-key=repeat] dd"), "매주 월화수목금".to_owned(), "고친 반복");
    a.eq(p.text("[data-role=plan] [data-key=time] dd"), "10:00 - 11:30".to_owned(), "고친 끝 시각");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    if let Some(d) = &shots {
        shoot(&mut p, d, "item-event-saved-360", 360, 780, false);
    }
    a.check(&mut c, "event edit on a phone");
}

/// 제안 하나(본문 바꾸기, 칸 표, 고쳐서 양식)와 항목 화면의 여백이 네 폭에서 넘치지 않고, 여백은 데스크톱에서만 본문 옆이다.
/// 폰에서 지금 선의 기다림 카드를 눌러 제안을 열고 받아들이면 지금 선으로 돌아와 알린다.
#[test]
fn proposal_page_and_margin_on_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        for (path, name) in
            [("/proposals/503", "text"), ("/proposals/504", "change"), ("/proposals/502?edit=1", "fix"), ("/items/301", "margin")]
        {
            p.goto(&format!("http://127.0.0.1:{open}{path}"));
            p.wait_for("document.readyState === 'complete'");
            let what = format!("proposal {name} {w}");
            let mut a = Asserts::default();
            match name {
                "margin" => {
                    let art = p.rect("[data-role=item]");
                    let side = p.rect("[data-role=margin]");
                    a.eq(p.count("[data-role=margin] .ask"), 2, format!("{what} 열린 제안 둘"));
                    // 1200 아래는 본문 아래. 1200 이상(노트는 목록 | 내용 두 칸)은 내용 칸 안에서, 칸이 넓으면(1440) 본문 오른쪽에 붙는다
                    if w < 1440 {
                        a.ok(side.y >= art.y + art.h - 0.5, format!("{what} 여백은 본문 아래 {art:?} {side:?}"));
                    } else {
                        a.ok(
                            side.x >= art.x + art.w - 0.5 && (side.y - art.y).abs() < 20.0,
                            format!("{what} 여백은 본문 오른쪽 {art:?} {side:?}"),
                        );
                    }
                    if w >= 1200 {
                        a.eq(p.count("[data-col=detail] [data-role=margin]"), 1, format!("{what} 여백은 내용 칸 안"));
                    }
                }
                "fix" => {
                    let cap = p.rect("[data-role=capture] input[name=text]");
                    let add = p.rect("[data-role=proposal-fix] input[name='c.add']");
                    a.ok((cap.h - add.h).abs() < 0.5, format!("{what} 양식 칸 높이 {} = 입력 칸 {}", add.h, cap.h));
                }
                _ => {
                    a.eq(p.count("[data-role=proposal] [data-action=accept]"), 1, format!("{what} 받아들이기 하나"));
                    a.eq(p.count("[data-role=proposal-change]"), 1, format!("{what} 바뀔 값"));
                }
            }
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots {
                shoot(&mut p, d, &format!("proposal-{name}-{w}"), w, h, true);
            }
            a.check(&mut c, &what);
        }
    }

    // 폰: 기다림 카드 -> 제안 -> 받아들이기 -> 지금 선 알림
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/now"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    p.click("[data-section=waiting] a.q[href='/proposals/502']");
    p.wait_for("!!document.querySelector('[data-role=proposal][data-id=\"502\"]')");
    p.click("[data-role=proposal] [data-action=accept]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=accepted]')");
    a.eq(p.count("[data-section=waiting] a.q[href='/proposals/502']"), 0, "받아들인 제안은 기다림에서 빠진다");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    if let Some(d) = &shots {
        shoot(&mut p, d, "proposal-accepted-360", 360, 780, false);
    }
    a.check(&mut c, "accept a proposal on a phone");
}

/// 봇 화면과 묶음 화면: 네 폭에서 카드·상태 칩·묶음 줄이 넘치지 않고, 누르는 것은 44 이상. 폰에서 묶음 되돌리기를 누르면
/// 봇 화면으로 돌아와 알림이 뜨고 그 묶음 줄은 되돌림이 된다.
#[test]
fn bots_and_set_pages_fit_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        for (path, name) in [("/bots", "bots"), ("/bots/claude-code", "bot"), ("/sets/32", "set-live"), ("/sets/33", "set-reverted")] {
            p.goto(&format!("http://127.0.0.1:{open}{path}"));
            p.wait_for("document.readyState === 'complete'");
            let what = format!("{name} {w}");
            let mut a = Asserts::default();
            match name {
                "bots" => {
                    a.eq(p.count("[data-role=bot]"), 2, format!("{what} 봇 카드 둘"));
                    // 하는 중, 쉬는 중은 당연한 상태라 칩이 없다(나를 기다림만)
                    a.eq(p.count("[data-role=bot-state][data-state=live]"), 0, format!("{what} 하는 중 칩 없음"));
                    a.eq(p.count("[data-role=notice][data-code=modules_moved]"), 0, format!("{what} 옮겼다는 안내 줄 없음"));
                    a.eq(p.count("[data-role=switch]"), 0, format!("{what} 스위치는 연결 화면에"));
                    // 상태 칩이 있으면 이름 줄 오른쪽(카드 안)
                    if p.count("[data-role=bot] [data-role=bot-state]") > 0 {
                        let card = p.rect("[data-role=bot]:has([data-role=bot-state])");
                        let chip = p.rect("[data-role=bot] [data-role=bot-state]");
                        a.ok(chip.x + chip.w <= card.x + card.w + 0.5, format!("{what} 상태 칩이 카드 안 {card:?} {chip:?}"));
                    }
                }
                "bot" => a.eq(p.count("[data-role=bot]"), 1, format!("{what} 봇 카드 하나")),
                "set-live" => {
                    a.eq(p.count("[data-role=set] [data-action=revert_set]"), 1, format!("{what} 되돌리기 하나"));
                    a.eq(p.count("[data-role=set-part]"), 2, format!("{what} 바뀐 항목과 연결"));
                }
                _ => a.eq(p.count("[data-role=set] [data-action=revert_set]"), 0, format!("{what} 되돌린 묶음엔 단추 없음")),
            }
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots {
                shoot(&mut p, d, &format!("{name}-{w}"), w, h, true);
            }
            a.check(&mut c, &what);
        }
    }

    // 폰: 봇 탭 -> 개발 봇 묶음 되돌리기 -> 봇 화면 알림, 줄은 되돌림
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/now"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    p.click("[data-role=tab][href='/bots']");
    p.wait_for("!!document.querySelector('[data-role=bot]')");
    // 아래 칸(입력 칸과 탭)에 가리지 않게 가운데로 올린 뒤 누른다
    let sel = "[data-role=bot][data-actor=claude-code] [data-role=row][data-id='31'] [data-action=revert_set]";
    p.eval(&format!("document.querySelector(\"{sel}\").scrollIntoView({{block: 'center'}})"));
    p.click(sel);
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=set_reverted]')");
    a.eq(p.count("[data-role=bot][data-actor=claude-code] [data-role=row][data-id='31'].done"), 1, "되돌린 묶음 줄은 끝난 줄");
    a.eq(p.count("[data-role=row][data-id='31'] [data-action=revert_set]"), 0, "되돌린 묶음엔 단추 없음");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    if let Some(d) = &shots {
        shoot(&mut p, d, "bots-reverted-360", 360, 780, false);
    }
    a.check(&mut c, "revert a set on a phone");
}

/// 메뉴(탭)와 위 막대가 그 폭 안에 드는지: 탭마다 화면 안, 위 막대는 넘치지 않음.
const BARS_FIT: &str = "(() => { const out = []; const W = window.innerWidth;\
  document.querySelectorAll('[data-role=tab]').forEach(t => { const r = t.getBoundingClientRect();\
    if (r.width > 0 && (r.left < -0.5 || r.right > W + 0.5)) out.push(t.outerHTML.slice(0, 80)); });\
  const top = document.querySelector('header.top'); if (top.scrollWidth > top.clientWidth + 0.5) out.push('top ' + top.scrollWidth);\
  return out; })()";

/// 보이는 메뉴의 모듈 칸 이름(차례대로).
const MODS_SHOWN: &str = "[...document.querySelectorAll('[data-role=tab][data-module]')]\
  .filter(t => t.getBoundingClientRect().width > 0).map(t => t.dataset.module)";

/// 연결 화면과 모듈 화면. 네 폭에서 꺼진 때와 켠 때를 연다. 폰에서 스위치를 누르면 메뉴에 론도 칸이 생기고 그 칸이 론도 화면을 연다.
#[test]
fn links_and_module_pages_fit_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let pages = |on: bool| -> Vec<(&'static str, &'static str)> {
        if on {
            vec![("/modules", "links-on"), ("/modules/rondo", "rondo-on"), ("/now", "now-rondo-tab"), ("/tasks", "tasks-rondo")]
        } else {
            vec![("/modules", "links-off"), ("/modules/rondo", "rondo-off"), ("/modules/libretto", "libretto-off")]
        }
    };
    let visit = |b: &mut Browser, c: &mut Checks, on: bool| {
        for (w, h, kind) in VIEWS {
            let mut view = View::new(w, h);
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            for (path, name) in pages(on) {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                let what = format!("{name} {w}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][data-module=rondo]"), usize::from(on), format!("{what} 론도 메뉴 칸"));
                match name {
                    "links-off" | "links-on" => {
                        a.eq(p.count("[data-role=module]"), 2, format!("{what} 모듈 카드 둘"));
                        a.eq(p.count("[data-role=switch]"), 2, format!("{what} 스위치는 론도와 리베레토"));
                        a.eq(p.count("[data-role=modules] li"), 4, format!("{what} 안쪽 모듈 넷"));
                        a.eq(p.count("[data-role=links][aria-current=page]"), 1, format!("{what} 위 막대 연결이 열림"));
                    }
                    "rondo-on" => {
                        a.eq(p.count("[data-role=module][data-state=on] [data-role=link-settings]"), 1, format!("{what} 연결 설정"));
                        a.eq(p.count("[data-section=rondo-memories] [data-role=row]"), 2, format!("{what} 론도가 읽는 기억 둘"));
                        a.eq(p.count("[data-role=tab][data-module=rondo][aria-current=page]"), 1, format!("{what} 론도 칸이 열림"));
                        // 작업 목록: 나를 기다림 하나, 하는 중 둘, 끝남 둘. 링크 있는 줄은 줄 전체를 누른다
                        a.eq(p.count("[data-section=rondo-me] [data-role=row]"), 1, format!("{what} 나를 기다림"));
                        a.eq(p.count("[data-section=rondo-on] [data-role=row]"), 2, format!("{what} 하는 중"));
                        a.eq(p.count("[data-section=rondo-done] [data-role=row]"), 2, format!("{what} 끝남"));
                        a.eq(
                            p.count(":is([data-section=rondo-me], [data-section=rondo-on], [data-section=rondo-done]) [data-role=row].go"),
                            3,
                            format!("{what} 작업실로 가는 줄"),
                        );
                        a.eq(p.count("[data-section^=rondo-] a[target]"), 0, format!("{what} 작업실은 같은 창"));
                        a.eq(p.count("[data-role=notice]"), 0, format!("{what} 다 읽었으면 알림 없음"));
                    }
                    "tasks-rondo" => {
                        a.eq(p.count("[data-section=tasks-rondo] [data-role=row]"), 2, format!("{what} 론도가 끝낸 일 둘"));
                        a.eq(p.count("[data-section=tasks-rondo] a[target=_blank]"), 2, format!("{what} PR 은 새 창"));
                        let last = p.eval("[...document.querySelectorAll('[data-role=section]')].pop().dataset.section");
                        a.eq(last.as_str().unwrap_or(""), "tasks-rondo", format!("{what} 맨 아래"));
                    }
                    "rondo-off" => a.eq(p.count("[data-role=notice][data-code=link_off]"), 1, format!("{what} 꺼졌다는 알림")),
                    "libretto-off" => a.eq(p.count("[data-role=notice][data-code=link_off]"), 1, format!("{what} 꺼졌다는 알림")),
                    _ => {}
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("{name}-{w}"), w, h, name != "now-rondo-tab");
                }
                a.check(c, &what);
            }
        }
    };
    visit(&mut b, &mut c, false);

    // 폰: 연결 화면에서 론도 스위치를 누르면 알림이 뜨고 아래 막대에 론도 칸이 생긴다. 그 칸이 론도 화면을 연다.
    // 모듈 칸이 둘(회계, 론도)일 때다. 원고까지 셋이면 폰은 첫 칸 뒤를 「모듈」로 접으니 이 장면은 원고를 끈 설정으로 연다
    let s2 = site(&api.url(), "[modules]\nenabled = [\"work\", \"agent\", \"ledger\", \"rondo\", \"libretto\"]\n");
    let (open2, to2) = (s2.local, s2.served);
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open2, to2, true, r));
    p.goto(&format!("http://127.0.0.1:{open2}/modules"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    let sw = "[data-role=module][data-module=rondo] [data-role=switch]";
    a.eq(p.count(&format!("{sw}[aria-checked=false]")), 1, "처음엔 꺼짐");
    p.eval(&format!("document.querySelector(\"{sw}\").scrollIntoView({{block: 'center'}})"));
    p.click(sw);
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=door_open]')");
    a.eq(p.count(&format!("{sw}[aria-checked=true]")), 1, "누르면 켜짐");
    a.eq(p.count("[data-role=tab][data-module=rondo]"), 1, "아래 막대에 론도 칸");
    if let Some(d) = &shots {
        shoot(&mut p, d, "links-switched-on-360", 360, 780, false);
    }
    p.click("[data-role=tab][data-module=rondo]");
    p.wait_for("!!document.querySelector('[data-role=module][data-state=on] [data-role=link-settings]')");
    a.eq(p.count("[data-section=rondo-memories] [data-role=row]"), 2, "론도 화면의 기억 목록");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    a.check(&mut c, "turn rondo on from a phone");
    drop(p);

    // 작업실에서 읽어 온 목록(지어낸 것)과 「할 일」에 붙는 줄
    let owner = format!("Bearer {OWNER_TOKEN}");
    let set_board = |board: serde_json::Value| {
        let body = board.to_string();
        let r = request(
            api.port,
            "POST",
            "/rondo/_board",
            Some(body.as_bytes()),
            &[("Authorization", owner.as_str()), ("Content-Type", "application/json")],
        );
        assert_eq!(r.status, 200);
    };
    let read = json!({"answer": board_example(), "read_at": "2026-12-28T05:30:00Z", "lines": board_lines_example()});
    set_board(read.clone());
    visit(&mut b, &mut c, true);

    // 못 읽음(맥이 폴더를 막음): 알림과 마지막 목록, 메뉴 칸 경고 그림. 폰과 넓은 화면
    let mut failed = read;
    failed["error"] = json!("folder_blocked");
    failed["status"] = json!(503);
    set_board(failed);
    for (w, h, kind) in VIEWS.into_iter().filter(|v| v.0 == 360 || v.0 == 1440) {
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        p.goto(&format!("http://127.0.0.1:{open}/modules/rondo"));
        p.wait_for("document.readyState === 'complete'");
        let what = format!("rondo-failed {w}");
        let mut a = Asserts::default();
        a.eq(p.count("[data-role=notice][data-code=rondo_board_failed]"), 1, format!("{what} 못 읽은 까닭"));
        a.eq(p.count("[data-section=rondo-me] [data-role=row]"), 1, format!("{what} 마지막 목록은 그대로"));
        a.eq(p.count("[data-role=tab][data-module=rondo].wn"), 1, format!("{what} 메뉴 칸 경고 그림"));
        let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
        a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
        let errors = p.errors(&[]);
        a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
        if let Some(d) = &shots {
            shoot(&mut p, d, &format!("rondo-failed-{w}"), w, h, true);
        }
        a.check(&mut c, &what);
    }
}

/// 옛 화면에서 여는 것(`/old`)과 위 막대의 「옛 화면」. 네 폭에서 목록 줄이 모두 옛 화면 주소로 가고, 막대와 줄이 넘치지 않는다.
/// 머리에 홈 화면 앱 이름과 아이콘이 실리고(manifest 가 CSP 안에서 읽힘) 오류가 없다.
#[test]
fn old_list_fits_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        p.goto(&format!("http://127.0.0.1:{open}/old"));
        p.wait_for("document.readyState === 'complete'");
        let what = format!("old {w}");
        let mut a = Asserts::default();
        a.eq(p.count("[data-section=old] [data-role=row]"), engram_web::views::old::SCREENS.len(), format!("{what} 옛 화면 줄"));
        let bad = p.eval(
            "[...document.querySelectorAll('[data-section=old] [data-role=row] a[href]')]\
             .map(a => a.getAttribute('href')).filter(h => !h.startsWith('https://old.example:8769/'))",
        );
        a.ok(bad.as_array().is_some_and(Vec::is_empty), format!("{what} 옛 화면 밖으로 가는 줄 {bad}"));
        a.eq(p.count("[data-section=old] [data-role=row] a[href]"), engram_web::views::old::SCREENS.len(), format!("{what} 줄마다 링크"));
        a.eq(p.count("header a[data-role=old][aria-current=page]"), 1, format!("{what} 위 막대 옛 화면이 열림"));
        a.eq(p.count("link[rel=manifest][href='/manifest.webmanifest']"), 1, format!("{what} manifest"));
        a.eq(
            p.eval("document.querySelector('meta[name=apple-mobile-web-app-title]').content"),
            json!("새 엔그램"),
            format!("{what} 홈 화면 이름"),
        );
        let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
        a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
        let bars = p.eval(BARS_FIT);
        a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
        let small = p.eval(SMALL_TARGETS);
        a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
        let errors = p.errors(&[]);
        a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
        if let Some(d) = &shots {
            shoot(&mut p, d, &format!("old-{w}"), w, h, true);
        }
        a.check(&mut c, &what);
    }
}

/// 장애 띠. 감시가 멈추고 장애 둘(하나는 긴 이름)이 열린 state 폴더로, 네 폭에서 세 칸(지금), 카드(봇), 별자리, 옛 화면 목록을 연다.
/// 띠는 아래 붙은 칸의 입력 칸 바로 위(화면 안)에 있고 왼쪽 끝이 입력 칸과 맞고, 누르는 칸이 44 넘고, 넘치지 않는다.
#[test]
fn band_fits_every_width_and_every_layout() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let sd = s.state_dir();
    std::fs::write(sd.join("ALERT"), "").unwrap();
    std::fs::write(
        sd.join("incidents.tsv"),
        "2026-12-27T10:00:00+09:00\tbackup\tfail\t백업 실패\n2026-12-27T11:00:00+09:00\tnotion-sync-two-way-check\tfail\t아주 긴 출처\n",
    )
    .unwrap();
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        for path in ["/now", "/bots", "/about", "/old"] {
            p.goto(&format!("http://127.0.0.1:{open}{path}"));
            p.wait_for("document.readyState === 'complete'");
            let what = format!("band {path} {w}");
            let mut a = Asserts::default();
            a.eq(p.count(".dock > .bandw [data-role=band][href='https://old.example:8769/status']"), 1, format!("{what} 아래 칸의 띠"));
            // 입력 칸이 없는 쪽(옛 화면 목록)은 띠가 아래 칸의 맨 아래다
            let cap = path != "/old";
            a.eq(p.count(".dock > .bandw + .cap"), usize::from(cap), format!("{what} 띠 바로 아래가 입력 칸"));
            a.eq(p.count("body.banded"), 1, format!("{what} 띠만큼 아래 칸이 높다"));
            let place = p.eval(
                "(() => { const b = document.querySelector('[data-role=band]').getBoundingClientRect(); \
                 const c = document.querySelector('.dock .cap'); const below = c ? c.getBoundingClientRect().top + 1 : innerHeight; \
                 return b.top >= 0 && b.bottom <= below && b.height >= 44; })()",
            );
            a.eq(place, json!(true), format!("{what} 띠가 화면 안, 입력 칸 위"));
            a.eq(
                p.eval("document.querySelector('[data-role=band] .bt').textContent"),
                json!("시스템 확인 필요감시 멈춤 알림 외 2건"),
                format!("{what} 띠 글"),
            );
            if cap {
                let gap = p
                    .eval("Math.abs(document.querySelector('[data-role=band]').getBoundingClientRect().left - document.querySelector('.dock .cap .bar').getBoundingClientRect().left)")
                    .as_f64()
                    .unwrap();
                a.ok(gap <= 1.0, format!("{what} 띠 왼쪽 끝이 입력 칸과 {gap}px 어긋남"));
            }
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let bars = p.eval(BARS_FIT);
            a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots {
                shoot(&mut p, d, &format!("band{}-{w}", path.replace('/', "-")), w, h, false);
            }
            a.check(&mut c, &what);
        }
    }
}

/// 리베레토로 보내기. 론도와 리베레토를 함께 켜고(폰 아래 막대에 모듈 칸 둘), 네 폭에서 노트 화면의 칸, 보내기 전 확인,
/// 손볼 글(멈춘 보내기와 그 줄 화면), 보낸 글을 연다. 실제 리베레토가 아니라 가짜 API 의 답이다.
#[test]
fn libretto_pages_fit_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let owner = format!("Bearer {OWNER_TOKEN}");
    let hook = |path: &str, body: &str| {
        let r = request(
            api.port,
            "POST",
            path,
            Some(body.as_bytes()),
            &[("Authorization", owner.as_str()), ("Content-Type", "application/json")],
        );
        assert_eq!(r.status, 200, "{}", r.text());
    };
    let press = |path: &str, body: &str| {
        let r = request(s.served, "POST", path, Some(body.as_bytes()), &served_form());
        assert_eq!(r.status, 303, "{path}: {}", r.text());
        r.header("Location").unwrap().to_owned()
    };
    press("/modules/rondo", "on=1");
    press("/modules/libretto", "on=1");
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let visit = |b: &mut Browser, c: &mut Checks, pages: &[(&str, &str, &str)]| {
        for (w, h, kind) in VIEWS {
            let mut view = View::new(w, h);
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            for (path, name, need) in pages {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                let what = format!("{name} {w}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][data-module=libretto]"), 1, format!("{what} 리베레토 메뉴 칸"));
                a.eq(p.count("[data-role=tab][data-module=rondo]"), 1, format!("{what} 론도 메뉴 칸"));
                // 모듈 칸 넷: 768~1199 는 셋까지(넷째 리베레토는 위 막대의 「연결」로), 1200 부터는 모두 보인다
                let shown = p.eval(MODS_SHOWN);
                let want = match kind {
                    "desk" => serde_json::json!(["ledger", "manuscript", "rondo", "libretto"]),
                    "pad" => serde_json::json!(["ledger", "manuscript", "rondo"]),
                    _ => shown.clone(),
                };
                a.eq(shown, want, format!("{what} 보이는 모듈 칸"));
                a.ok(p.count(need) >= 1, format!("{what} {need}"));
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("{name}-{w}"), w, h, true);
                }
                a.check(c, &what);
            }
        }
    };
    // 보내기 전: 노트 화면의 「리베레토로 보내기」, 확인 화면(나갈 글 그대로와 보내기 단추)
    visit(
        &mut b,
        &mut c,
        &[
            ("/items/301", "lib-note-new", "[data-role=libretto-go][data-state=new]"),
            ("/modules/libretto/send/301", "lib-check", "[data-role=send][data-code=check] form[action='/modules/libretto/send/301']"),
        ],
    );
    // 닿지 않아 멈춘 보내기: 그 줄 화면(다시 보내기, 취소), 리베레토 화면의 손볼 글, 노트 화면의 상태
    hook("/libretto/_next", r#"{"state": "stopped", "error": "bad_token"}"#);
    assert_eq!(press("/modules/libretto/send/301", &format!("v=1&print={LIB_PRINT}")), "/modules/libretto/sends/1?did=lib_stopped");
    visit(
        &mut b,
        &mut c,
        &[
            ("/modules/libretto/sends/1", "lib-stuck", "[data-role=send][data-state=stopped] [data-action=libretto_again]"),
            ("/modules/libretto", "lib-fix", "[data-section=libretto-fix] [data-role=row] [data-action=libretto_cancel]"),
            ("/items/301", "lib-note-open", "[data-role=libretto-side][data-state=open]"),
        ],
    );
    // 다시 보내 받음: 노트 화면의 보낸 때와 리베레토에서 열기, 리베레토 화면의 보낸 글
    hook("/libretto/_next", r#"{"state": "done"}"#);
    assert_eq!(press("/modules/libretto/sends/1/again", ""), "/modules/libretto/sends/1?did=lib_sent");
    visit(
        &mut b,
        &mut c,
        &[
            ("/items/301", "lib-note-sent", "[data-role=libretto-open][target=_blank]"),
            ("/modules/libretto", "lib-sent", "[data-section=libretto-sent] [data-role=row]"),
        ],
    );
    // 리베레토에서 읽어 온 글 목록: 손볼 글(고르기, 마무리), 나온 글과 읽음, 버린 글, 노트 칸의 글 상태. 못 읽었을 때의 경고
    let list = lib_posts_example();
    hook("/libretto/_posts", &json!({"read_at": "2026-12-28T03:05:00Z", "error": null, "answer": list}).to_string());
    visit(
        &mut b,
        &mut c,
        &[
            ("/modules/libretto", "lib-posts", "[data-section=libretto-posts] [data-role=row] a[target=_blank]"),
            ("/items/301", "lib-note-post", "[data-role=libretto-side][data-state=sent]"),
        ],
    );
    // 보낸 뒤 고친 노트: 고친 글 다시 보내기(달라진 곳, 글 전체), 손볼 글의 고친 노트, 노트 칸의 「달라진 곳 보기」
    let r = request(
        api.port,
        "PUT",
        "/item",
        Some(json!({"id": 301, "expected_version": 1, "changes": {"body": format!("{NOTE_BODY}\n고친 문단.\n")}}).to_string().as_bytes()),
        &[("Authorization", owner.as_str()), ("Content-Type", "application/json")],
    );
    assert_eq!(r.status, 200, "{}", r.text());
    visit(
        &mut b,
        &mut c,
        &[
            ("/modules/libretto/send/301", "lib-resend", "[data-role=send][data-code=resend] [data-role=send-diff] ins"),
            ("/modules/libretto/send/301?all=1", "lib-resend-all", "[data-role=send-view] [aria-current=page][data-code=all]"),
            ("/modules/libretto", "lib-fix-edited", "[data-section=libretto-fix] [data-role=row] a[href='/modules/libretto/send/301']"),
            ("/items/301", "lib-note-edited", "[data-role=libretto-go][data-state=sent]"),
        ],
    );
    hook("/libretto/_posts", &json!({"read_at": "2026-12-28T03:05:00Z", "error": "status_503", "answer": list}).to_string());
    visit(&mut b, &mut c, &[("/modules/libretto", "lib-posts-down", "[data-section=libretto-fix] [data-role=row]")]);
}

/// 기기 승인: 이 맥 안 문(보기만)에서 승인을 요청하면 숫자가 크게 보이고, 사람 기기의 지금 화면 아래 칸에 숫자 넣는 칸이 뜬다.
/// 숫자를 넣으면 요청한 화면이 승인 확인으로 사람이 된다. 네 폭에서 넘치지 않는다.
/// 브라우저는 하나만 띄울 수 있어 맥미니 탭은 요청 쿠키를 들고 닫았다가 같은 쿠키로 다시 연다.
#[test]
fn seat_flow_fits_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let local = format!("http://127.0.0.1:{}", s.local);

    let mini_jar = Rc::new(RefCell::new(Vec::new()));
    let code = {
        let mut mini = b.page(View::new(1440, 900), forward_jar(open, open, false, mini_jar.clone()));
        mini.goto(&format!("{local}/now"));
        mini.wait_for("document.readyState === 'complete'");
        mini.click("[data-role=capture] a[href='/pair']");
        mini.wait_for("location.pathname === '/pair' && !!document.querySelector('[data-role=seat][data-state=start]')");
        if let Some(d) = &shots {
            std::fs::create_dir_all(d).unwrap();
            shoot(&mut mini, d, "pair-1440-start", 1440, 900, false);
        }
        mini.click("[data-role=seat] button[type=submit]");
        mini.wait_for("!!document.querySelector('[data-role=seat][data-state=waiting]')");
        let code: String = mini.text("[data-role=seat] .code-big").chars().filter(char::is_ascii_digit).collect();
        let mut a = Asserts::default();
        a.eq(code.len(), 6, "숫자 여섯 자리");
        let over = mini.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
        a.ok(over <= 0.0, format!("pair 가로로 {over}px 넘침"));
        let small = mini.eval(SMALL_TARGETS);
        a.ok(small.as_array().is_some_and(Vec::is_empty), format!("pair 44 보다 작은 누르는 것 {small}"));
        if let Some(d) = &shots {
            shoot(&mut mini, d, "pair-1440-waiting", 1440, 900, false);
        }
        a.ok(mini.eval("document.cookie").as_str() == Some(""), "요청 쿠키는 스크립트가 못 읽는다");
        a.check(&mut c, "seat request");
        code
    };

    // 승인하면 기다리는 요청이 없어지니 넓은 폭부터 보고 폰(360)에서 승인한다
    for (w, h, kind) in VIEWS.into_iter().rev() {
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, forward_jar(open, to, true, Rc::new(RefCell::new(Vec::new()))));
        p.goto(&format!("{local}/now"));
        p.wait_for("document.readyState === 'complete'");
        let what = format!("approve {w}");
        let mut a = Asserts::default();
        a.eq(p.count(".dock [data-role=seat][data-state=approve] input[name=code]"), 1, format!("{what} 아래 칸에 숫자 넣는 칸"));
        let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
        a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
        let small = p.eval(SMALL_TARGETS);
        a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
        let seat = p.rect(".dock [data-role=seat] input[name=code]");
        let cap = p.rect("[data-role=capture] input[name=text]");
        a.ok((seat.h - cap.h).abs() < 0.5, format!("{what} 숫자 칸과 입력 칸은 같은 높이 {seat:?} {cap:?}"));
        if let Some(d) = &shots {
            shoot(&mut p, d, &format!("approve-{w}"), w, h, false);
        }
        if w == 360 {
            p.fill(".dock [data-role=seat] input[name=code]", &code);
            p.click(".dock [data-role=seat] button[type=submit]");
            p.wait_for("!!document.querySelector('[data-role=toast][data-code=paired]')");
        }
        let errors = p.errors(&[]);
        a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
        a.check(&mut c, &what);
    }

    let mut mini = b.page(View::new(1440, 900), forward_jar(open, open, false, mini_jar.clone()));
    mini.goto(&format!("{local}/pair"));
    mini.wait_for("!!document.querySelector('[data-role=seat][data-state=approved]')");
    let mut a = Asserts::default();
    mini.click("[data-role=seat] button[type=submit]");
    mini.wait_for("!!document.querySelector('[data-role=toast][data-code=seated]')");
    a.eq(mini.count("[data-role=capture] input[name=text]"), 1, "승인받은 맥미니 화면에 입력 칸");
    a.ok(mini.count("[data-action=task_done]") >= 3, "승인받은 맥미니 화면에 끝내기 단추");
    let names: Vec<String> = mini_jar.borrow().iter().map(|(k, _)| k.clone()).collect();
    a.eq(names, vec!["engram_seat".to_owned()], "요청 쿠키는 지우고 자리 쿠키만");
    a.check(&mut c, "seat finished");
}

/// 잠금·오류·오프라인(화면 31). 없는 화면과 API 에 닿지 않는 첫 화면이 네 폭에서 넘치지 않고, 갈 곳 단추는 44 이상이다.
/// 폰에서: 다시 읽기가 닿지 않으면(기기 문제) 내용은 그대로 두고 알림 줄을 켜고, 그동안 친 글은 보내지 않고 칸에 둔다.
/// API 만 거절하면 다른 말로 알리고, 다시 닿으면 줄이 꺼진다. 거절 페이지 뒤 입력 칸으로 돌아오면 친 글을 되돌린다.
#[test]
fn fail_pages_and_offline_on_every_width() {
    let (api, _, _, switch) = fake_api_live(200);
    let s = site(&api.url(), "");
    let dead = site(&format!("http://127.0.0.1:{}", engram_testkit::proc::free_port()), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    for (w, h, kind) in VIEWS {
        for (name, site_ports, path, fail_kind) in
            [("missing", (s.local, s.served), "/dev?view=week", "missing"), ("down", (dead.local, dead.served), "/now", "down")]
        {
            let mut view = View::new(w, h);
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let (open, to) = site_ports;
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            p.goto(&format!("http://127.0.0.1:{open}{path}"));
            p.wait_for("document.readyState === 'complete'");
            let what = format!("fail {name} {w}");
            let mut a = Asserts::default();
            a.eq(p.attr("[data-role=fail]", "data-kind"), Some(fail_kind.to_owned()), format!("{what} 갈래"));
            a.eq(p.count("[data-role=fail] .acts a.b.p"), 1, format!("{what} 주 단추 하나"));
            let first = p.rect("[data-role=fail] .acts a.b.p");
            a.ok(first.y + first.h <= f64::from(h), format!("{what} 주 단추가 처음 화면에 {first:?}"));
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            // 거절 페이지의 상태 코드(404, 503)는 브라우저가 요청 실패로 적는다
            let errors = p.errors(&["status of 404", "status of 503"]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots {
                shoot(&mut p, d, &format!("fail-{name}-{w}"), w, h, false);
            }
            a.check(&mut c, &what);
        }
    }

    // 폰에서 다시 읽기가 닿지 않을 때
    let net_down = Rc::new(std::cell::Cell::new(false));
    let cut = net_down.clone();
    let (open, to) = (s.local, s.served);
    let mut p = b.page(View::new(360, 780).phone(), move |r| if cut.get() { Answer::Abort } else { forward(open, to, true, r) });
    p.goto(&format!("http://127.0.0.1:{open}/now"));
    p.wait_for("document.readyState === 'complete'");
    let poll = "document.getElementById('main').dispatchEvent(new Event('every'))";
    let shown = "!document.querySelector('[data-role=offline]').hidden";
    let mut a = Asserts::default();
    a.ok(!p.visible("[data-role=offline]"), "처음엔 알림 줄이 없다");
    let rows = p.count("[data-role=row]");
    net_down.set(true);
    p.eval(poll);
    p.wait_for(shown);
    a.eq(p.attr("[data-role=offline]", "data-kind"), Some("net".to_owned()), "기기 문제는 net");
    a.eq(p.count("[data-role=row]"), rows, "내용은 그대로");
    a.ok(p.text("[data-role=offline-when]").len() == 5, "마지막으로 읽은 시각");
    // 그동안 보내면: 한 번 물어보고 닿지 않으니 보내지 않고 친 글을 둔다
    p.fill("[data-role=capture] input[name=text]", "오프라인 예시 할 일");
    p.click("[data-role=capture] [data-action=write]");
    p.wait_for("document.querySelector('[data-role=offline]').hasAttribute('data-held')");
    a.eq(p.value("[data-role=capture] input[name=text]"), "오프라인 예시 할 일".to_owned(), "친 글은 칸에");
    a.eq(p.eval("location.pathname"), json!("/now"), "페이지를 떠나지 않는다");
    let bar = p.rect("[data-role=offline]");
    let cap = p.rect("[data-role=capture]");
    a.ok(bar.y + bar.h <= cap.y + 0.5, format!("알림 줄은 입력 칸 위 {bar:?} {cap:?}"));
    if let Some(d) = &shots {
        shoot(&mut p, d, "offline-held-360", 360, 780, false);
    }
    // 다시 닿으면 줄이 꺼진다
    net_down.set(false);
    p.eval(poll);
    p.wait_for(&format!("!({shown})"));
    a.ok(!p.visible("[data-role=offline] .held"), "보내지 않았다는 말도 함께 꺼진다");
    // API 만 거절하면 다른 말
    switch.store(503, std::sync::atomic::Ordering::SeqCst);
    p.eval(poll);
    p.wait_for(shown);
    a.eq(p.attr("[data-role=offline]", "data-kind"), Some("api".to_owned()), "API 거절은 api");
    a.eq(p.count("[data-role=row]"), rows, "거절 페이지로 덮지 않는다");
    a.ok(p.visible("[data-role=offline] .api") && !p.visible("[data-role=offline] .net"), "api 말만 보인다");
    if let Some(d) = &shots {
        shoot(&mut p, d, "offline-api-360", 360, 780, false);
    }
    switch.store(200, std::sync::atomic::Ordering::SeqCst);
    p.eval(poll);
    p.wait_for(&format!("!({shown})"));
    // 닿으면 보낸다
    p.click("[data-role=capture] [data-action=write]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=added]')");
    a.eq(p.value("[data-role=capture] input[name=text]"), String::new(), "보내고 나면 칸이 빈다");

    // 줄이 꺼진 채 API 가 거절하면: 지금 선으로 돌아와 거절 페이지가 뜨고, 다시 닿아 입력 칸이 보이면 친 글을 되돌린다
    switch.store(503, std::sync::atomic::Ordering::SeqCst);
    p.fill("[data-role=capture] input[name=text]", "다시 보낼 예시");
    p.click("[data-role=capture] [data-action=write]");
    p.wait_for("!!document.querySelector('[data-role=fail]')");
    switch.store(200, std::sync::atomic::Ordering::SeqCst);
    p.goto(&format!("http://127.0.0.1:{open}/now"));
    p.wait_for("document.readyState === 'complete'");
    a.eq(p.value("[data-role=capture] input[name=text]"), "다시 보낼 예시".to_owned(), "친 글을 되돌린다");
    let errors = p.errors(&["net::ERR_FAILED", "Failed to fetch", "status of 502", "status of 503", "TypeError"]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    a.check(&mut c, "offline on a phone");
}

/// 넓은 화면(1200 이상) 세 칸: 왼쪽 지금 선, 가운데 고른 것, 오른쪽 기다림과 봇. 1200(좁은 맥 창), 1440, 1920(27인치 2배)에서
/// 칸이 옆 메뉴 오른쪽에 차례로 서고, 가운데와 오른쪽은 화면 위와 입력 칸 사이에 붙어 쪽을 내려도 그 자리다. 가운데에 열린 것은 곁에서 표시된다.
/// 항목 화면에서 왼쪽 줄을 눌러 옮겨도 왼쪽은 보던 자리, 곁은 1분마다 새로 받는다. 1199 아래(360, 768, 1180)는 예전 한 줄 그대로다.
#[test]
fn wide_three_columns() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let views =
        [(360, 780, "phone"), (768, 1024, "pad"), (1180, 820, "pad"), (1200, 800, "desk"), (1440, 900, "desk"), (1920, 1080, "desk")];
    for (w, h, kind) in views {
        let wide = w >= 1200;
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        // 곁 새로 받기(1분마다)를 시험이 바로 부를 수 있게 잡아 둔다
        p.init_script(
            "{ const si = window.setInterval; window.setInterval = (f, ms, ...r) => { if (ms === 60000) { window.__refresh = f; return 0; } return si(f, ms, ...r); }; }",
        );
        for (path, name) in [("/now", "now"), ("/items/201", "item"), ("/proposals/503", "proposal"), ("/bots", "bots")] {
            p.goto(&format!("http://127.0.0.1:{open}{path}"));
            p.wait_for("document.readyState === 'complete'");
            let what = format!("tri {name} {w}");
            let mut a = Asserts::default();
            match (name, wide) {
                ("bots", _) => {
                    let one = p.rect("[data-role=bot]");
                    let two = p.rect("[data-role=bot] ~ [data-role=bot]");
                    if wide {
                        a.ok((two.y - one.y).abs() < 1.0 && two.x > one.x + one.w - 0.5, format!("{what} 카드 여러 줄 {one:?} {two:?}"));
                    } else {
                        a.ok(two.y >= one.y + one.h - 0.5, format!("{what} 카드 한 줄 {one:?} {two:?}"));
                    }
                }
                (_, true) => {
                    let left = if name == "now" { p.rect("[data-section=today]") } else { p.rect("main > [data-col=line]") };
                    let mid = p.rect("main > [data-col=detail]");
                    let side = p.rect("main > [data-col=side]");
                    a.ok(
                        left.x + left.w <= mid.x + 0.5 && mid.x + mid.w <= side.x + 0.5,
                        format!("{what} 세 칸 차례 {left:?} {mid:?} {side:?}"),
                    );
                    a.ok(mid.w >= 380.0 && side.w >= 380.0, format!("{what} 칸 폭 {} {}", mid.w, side.w));
                    // 1200 부터 메뉴는 왼쪽 옆 메뉴라 칸은 그 오른쪽에서 화면 위에 붙는다
                    let rail = p.rect("header.top");
                    let cap = p.rect("[data-role=capture]");
                    a.ok(left.x >= rail.x + rail.w - 0.5, format!("{what} 왼쪽 칸은 옆 메뉴 오른쪽 {rail:?} {left:?}"));
                    for (col, r) in [("가운데", mid), ("오른쪽", side)] {
                        a.ok(r.y.abs() < 1.5, format!("{what} {col}은 화면 위에 붙음 {r:?}"));
                        a.ok(r.y + r.h <= cap.y + 1.0, format!("{what} {col}은 입력 칸 위까지 {r:?} {cap:?}"));
                    }
                    a.ok(p.visible("[data-col=detail] .dhd"), format!("{what} 가운데 머리"));
                    a.eq(p.count("[data-col=side] [data-section=waiting]"), 1, format!("{what} 오른쪽에 기다림"));
                    a.eq(p.count("[data-col=side] [data-section=live]"), 1, format!("{what} 오른쪽에 봇이 하는 중"));
                    // 가운데에 열린 것과 곁의 표시가 같다
                    let (open_sel, mark_sel) = match name {
                        "now" => ("[data-col=detail] [data-role=proposal]", "[data-col=side] [aria-current=true]"),
                        "item" => ("[data-col=detail] [data-role=item]", "[data-col=line] [aria-current=true]"),
                        _ => ("[data-col=detail] [data-role=proposal]", "[data-col=side] [aria-current=true]"),
                    };
                    a.eq(p.count(mark_sel), 1, format!("{what} 표시 하나"));
                    let shown = p.attr(open_sel, "data-id");
                    let marked = p.attr(mark_sel, "data-id");
                    a.ok(shown.is_some() && shown == marked, format!("{what} 가운데 {shown:?} = 표시 {marked:?}"));
                    if name == "now" {
                        a.eq(shown.as_deref(), Some("501"), format!("{what} 맨 위 기다림을 연다"));
                    } else {
                        a.eq(p.attr("[data-role=detail-close]", "href").as_deref(), Some("/now"), format!("{what} 닫기는 지금으로"));
                        let m = p.rect(mark_sel);
                        a.ok(m.y >= 0.0 && m.y + m.h <= f64::from(h), format!("{what} 왼쪽은 그 줄이 보이게 연다 {m:?}"));
                    }
                    // 쪽을 내려도 가운데와 오른쪽은 그 자리
                    if p.eval("document.documentElement.scrollHeight > innerHeight + 200") == json!(true) {
                        p.eval("window.scrollBy(0, 200)");
                        p.idle(100);
                        let (m2, s2) = (p.rect("main > [data-col=detail]"), p.rect("main > [data-col=side]"));
                        a.ok((m2.y - mid.y).abs() < 1.0 && (s2.y - side.y).abs() < 1.0, format!("{what} 붙어 있음 {m2:?} {s2:?}"));
                        p.eval("window.scrollBy(0, -200)");
                    }
                }
                ("now", false) => {
                    a.ok(!p.visible("main > [data-col=detail]"), format!("{what} 가운데 칸은 감춤"));
                    a.ok(p.visible("[data-section=waiting]"), format!("{what} 기다림은 그 자리"));
                    a.eq(p.eval("getComputedStyle(document.getElementById('main')).display"), json!("block"), format!("{what} 한 줄"));
                }
                (_, false) => {
                    a.ok(p.visible("[data-role=item], [data-role=proposal]"), format!("{what} 본문"));
                    for col in ["line", "side"] {
                        a.ok(!p.visible(&format!("main > [data-col={col}]")), format!("{what} {col} 감춤"));
                    }
                    a.ok(!p.visible(".dhd"), format!("{what} 가운데 머리 감춤"));
                }
            }
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots
                && (wide || name != "bots")
            {
                shoot(&mut p, d, &format!("tri-{name}-{w}"), w, h, false);
            }
            a.check(&mut c, &what);
        }
        if !wide {
            continue;
        }
        // 항목 화면에서 왼쪽 줄을 눌러 옮기면 왼쪽은 보던 자리, 고른 줄 표시는 새 항목으로
        let mut a = Asserts::default();
        let what = format!("tri move {w}");
        p.goto(&format!("http://127.0.0.1:{open}/items/201"));
        p.wait_for("document.readyState === 'complete'");
        let y = p.eval("scrollY").as_f64().unwrap();
        p.click("[data-col=line] a[href='/items/202']");
        p.wait_for("location.pathname === '/items/202' && document.readyState === 'complete'");
        let y2 = p.eval("scrollY").as_f64().unwrap();
        a.ok((y2 - y).abs() < 2.0, format!("{what} 왼쪽은 보던 자리 {y} -> {y2}"));
        a.eq(p.attr("[data-col=line] [aria-current=true]", "data-id").as_deref(), Some("202"), format!("{what} 표시가 옮겨감"));
        a.eq(p.attr("[data-col=detail] [data-role=item]", "data-id").as_deref(), Some("202"), format!("{what} 가운데가 새 항목"));
        // 곁 새로 받기: 왼쪽과 오른쪽 칸만 새 것으로 바뀌고 가운데는 그대로
        p.eval("document.querySelector('[data-col=line]').dataset.old = '1'; document.querySelector('[data-col=detail]').dataset.old = '1'; window.__refresh()");
        p.wait_for("!document.querySelector('[data-col=line]').dataset.old");
        a.eq(p.count("[data-col=detail][data-old]"), 1, format!("{what} 가운데는 그대로"));
        a.eq(p.count("[data-col=line] [aria-current=true][data-id='202']"), 1, format!("{what} 새로 받은 왼쪽도 표시"));
        // 닫기: 지금으로 가도 왼쪽은 보던 자리
        let y3 = p.eval("scrollY").as_f64().unwrap();
        p.click("[data-role=detail-close]");
        p.wait_for("location.pathname === '/now' && document.readyState === 'complete'");
        let y4 = p.eval("scrollY").as_f64().unwrap();
        a.ok((y4 - y3).abs() < 2.0, format!("{what} 닫아도 보던 자리 {y3} -> {y4}"));
        let errors = p.errors(&[]);
        a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
        if let Some(d) = &shots
            && w == 1920
        {
            p.goto(&format!("http://127.0.0.1:{open}/items/301"));
            p.wait_for("document.readyState === 'complete'");
            shoot(&mut p, d, "tri-note-1920", w, h, false);
        }
        a.check(&mut c, &what);
    }
}

/// 넓은 화면(1200 이상) 두 칸(목록 | 내용, 12/29 맥 배치): 노트 목록은 목록 400 에 오른쪽 맨 위 노트, 할 일 다 보기와 인박스는
/// 목록 880 까지에 오른쪽 맨 위 할 일(440 이상). 오른쪽 기다림 칸은 없고 내용 칸은 화면 위와 입력 칸 사이에 붙는다.
/// 할 일 다 보기에서 연 할 일은 그 목록 옆에 열리고 고치기로 옮겨도 머문다. 지금 화면에서 열면 지금처럼 세 칸이다. 1180 은 한 칸 그대로다.
#[test]
fn wide_two_columns() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in [(1180, 820, "pad"), (1200, 800, "desk"), (1440, 900, "desk"), (1920, 1080, "desk")] {
        let wide = w >= 1200;
        let mut view = View::new(w, h);
        view.touch = kind == "pad";
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        for (path, name) in [("/notes", "notes"), ("/tasks", "tasks"), ("/tasks/inbox", "inbox"), (FIND_TRIP, "find")] {
            p.goto(&format!("http://127.0.0.1:{open}{path}"));
            p.wait_for("document.readyState === 'complete'");
            let what = format!("pair {name} {w}");
            let mut a = Asserts::default();
            a.eq(p.attr("main", "data-tri").as_deref(), Some("list"), format!("{what} 목록 화면"));
            if wide {
                let rail = p.rect("header.top");
                let main = p.rect("main");
                let mid = p.rect("main > [data-col=detail]");
                let cap = p.rect("[data-role=capture]");
                let list_w = mid.x - main.x;
                let wide_list = !["notes", "find"].contains(&name);
                let want = if wide_list { (main.w - 440.0).min(880.0) } else { 400.0 };
                a.ok((list_w - want).abs() < 1.5, format!("{what} 목록 폭 {list_w} = {want}"));
                a.ok(main.x >= rail.x + rail.w - 0.5 && mid.w >= 440.0, format!("{what} 옆 메뉴 오른쪽, 내용 칸 폭 {main:?} {mid:?}"));
                a.ok(mid.y.abs() < 1.5 && mid.y + mid.h <= cap.y + 1.0, format!("{what} 내용 칸은 화면 위와 입력 칸 사이 {mid:?} {cap:?}"));
                a.eq(p.count("main > [data-col=side]"), 0, format!("{what} 기다림 칸 없음"));
                let shown = p.eval("document.querySelector('[data-col=detail] [data-role=item]')?.dataset.id ?? null");
                let marked = p.eval("document.querySelector('main > :not([data-col=detail]) [aria-current=true]')?.dataset.id ?? null");
                let first = p.eval(
                    "document.querySelector('main > [data-role=note-list] > .rows > [data-role=row], main > [data-section=found] [data-role=row], main > section .row[data-kind=task]')?.dataset.id ?? null",
                );
                a.ok(
                    shown.is_string() && shown == marked && shown == first,
                    format!("{what} 맨 위를 연다 {shown} = 표시 {marked} = 첫 줄 {first}"),
                );
                if wide_list {
                    // 목록 넓게의 줄은 한 줄(44 높이)
                    let tall = p.eval(
                        "Math.max(...[...document.querySelectorAll('main > section .row')].map(r => r.getBoundingClientRect().height))",
                    );
                    a.ok(tall.as_f64().is_some_and(|t| (44.0..=50.0).contains(&t)), format!("{what} 줄 높이 {tall}"));
                }
            } else {
                a.ok(!p.visible("main > [data-col=detail]"), format!("{what} 내용 칸 감춤"));
                a.eq(p.eval("getComputedStyle(document.getElementById('main')).display"), json!("block"), format!("{what} 한 줄"));
            }
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let small = p.eval(SMALL_TARGETS);
            a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            if let Some(d) = &shots {
                shoot(&mut p, d, &format!("pair-{name}-{w}"), w, h, false);
            }
            a.check(&mut c, &what);
        }
        if !wide {
            continue;
        }
        let mut a = Asserts::default();
        let what = format!("pair task {w}");
        // 할 일 다 보기에서 연 할 일: 왼쪽은 그 목록(고른 줄 표시), 오른쪽 기다림 칸 없음, 닫기는 목록으로
        p.goto(&format!("http://127.0.0.1:{open}/tasks"));
        p.wait_for("document.readyState === 'complete'");
        p.click("main > [data-section=tasks-today] a[href='/items/201']");
        p.wait_for("location.pathname === '/items/201' && document.readyState === 'complete'");
        a.eq(p.attr("main", "data-tri").as_deref(), Some("item"), format!("{what} 항목 화면"));
        a.eq(p.count("[data-col=line] [data-section=tasks-today]"), 1, format!("{what} 왼쪽은 할 일 다 보기"));
        a.eq(p.attr("[data-col=line] [aria-current=true]", "data-id").as_deref(), Some("201"), format!("{what} 고른 줄 표시"));
        a.eq(p.count("main > [data-col=side]"), 0, format!("{what} 기다림 칸 없음"));
        a.eq(p.attr("[data-role=detail-close]", "href").as_deref(), Some("/tasks"), format!("{what} 닫기는 목록으로"));
        // 끝내기 같은 상태 동작은 그 목록으로 돌아온다
        a.ok(p.count("[data-col=detail] input[name=back][value='/tasks']") >= 1, format!("{what} 동작은 목록으로 돌아옴"));
        // 그 할 일 화면 안에서 옮겨도(고치기, 저장 뒤) 그 목록에 머문다
        // (알림 칸처럼 web.js 가 주소의 edit 를 지우니 고치기 칸으로 기다린다)
        p.eval("location.assign('/items/201?edit=1')");
        p.wait_for("document.readyState === 'complete' && !!document.querySelector('[data-col=detail] form input[name=title]')");
        a.eq(p.count("[data-col=line] [data-section=tasks-today]"), 1, format!("{what} 고칠 때도 그 목록"));
        // 지금 화면에서 열면 세 칸(지금 선과 기다림)
        p.goto(&format!("http://127.0.0.1:{open}/now"));
        p.wait_for("document.readyState === 'complete'");
        p.click("main > [data-section=today] a[href='/items/201']");
        p.wait_for("location.pathname === '/items/201' && document.readyState === 'complete'");
        a.eq(p.count("main > [data-col=side]"), 1, format!("{what} 지금에서 열면 세 칸"));
        a.eq(p.attr("[data-role=detail-close]", "href").as_deref(), Some("/now"), format!("{what} 닫기는 지금으로"));
        let errors = p.errors(&[]);
        a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
        a.check(&mut c, &what);

        // 찾은 것에서 연 항목: 왼쪽은 같은 물음의 찾은 것(고른 줄 표시), 닫기는 찾은 것으로. 지금에서 열면 다시 세 칸
        let mut a = Asserts::default();
        let what = format!("pair found {w}");
        p.goto(&format!("http://127.0.0.1:{open}{FIND_TRIP}"));
        p.wait_for("document.readyState === 'complete'");
        let href = p.eval("[...document.querySelectorAll('main > [data-section=found] [data-role=row] a.t')][1].getAttribute('href')");
        let href = href.as_str().expect("둘째 줄 링크").to_owned();
        let path = href.split('?').next().unwrap().to_owned();
        let id = path.trim_start_matches("/items/").to_owned();
        p.click(&format!("main > [data-section=found] a.t[href='{href}']"));
        p.wait_for(&format!("location.pathname === '{path}' && document.readyState === 'complete'"));
        a.eq(p.attr("main", "data-tri").as_deref(), Some("item"), format!("{what} 항목 화면"));
        a.eq(p.count("[data-col=line] [data-section=found]"), 1, format!("{what} 왼쪽은 찾은 것"));
        a.eq(p.value("[data-col=line] #q-find"), "여행".to_owned(), format!("{what} 왼쪽 찾기 칸에 찾는 말"));
        a.eq(p.attr("[data-col=line] [aria-current=true]", "data-id"), Some(id.clone()), format!("{what} 고른 줄 표시"));
        a.eq(p.count("main > [data-col=side]"), 0, format!("{what} 기다림 칸 없음"));
        a.eq(p.attr("[data-role=detail-close]", "href").as_deref(), Some(FIND_TRIP), format!("{what} 닫기는 찾은 것으로"));
        let line = p.rect("main > [data-col=line]");
        a.ok((line.w - 400.0).abs() < 1.5, format!("{what} 왼쪽 폭 {line:?}"));
        p.goto(&format!("http://127.0.0.1:{open}/now"));
        p.wait_for("document.readyState === 'complete'");
        p.click("main > [data-section=today] a[href='/items/201']");
        p.wait_for("location.pathname === '/items/201' && document.readyState === 'complete'");
        a.eq(p.count("[data-col=line] [data-section=found]"), 0, format!("{what} 지금에서 열면 찾은 것을 싣지 않음"));
        let errors = p.errors(&[]);
        a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
        a.check(&mut c, &what);
    }
}

/// 찾기 시험의 물음(「여행」).
const FIND_TRIP: &str = "/find?q=%EC%97%AC%ED%96%89";

/// 원고 두 칸(1200 이상): 차례 화면은 왼쪽 400 이 차례이고 오른쪽에 맨 위 글(장이 아닌 첫 글)을 열고 그 줄에 표시를 단다.
/// 차례 줄을 누르면 글 화면이 왼쪽에 차례(고른 줄 표시)를 싣고 닫기는 차례로 간다. 1180 은 실은 칸 없이 한 칸이다.
#[test]
fn wide_two_columns_write() {
    use common::ms::{BOOK, OUT, SCENE};
    let (api, _, _) = common::ms::ms_api();
    let s = site(&api.url(), "");
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in [(1180, 820, "pad"), (1200, 800, "desk"), (1440, 900, "desk"), (1920, 1080, "desk")] {
        let wide = w >= 1200;
        let mut view = View::new(w, h);
        view.touch = kind == "pad";
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        let mut a = Asserts::default();
        let what = format!("pair write {w}");
        p.goto(&format!("http://127.0.0.1:{open}/write/{BOOK}"));
        p.wait_for("document.readyState === 'complete'");
        a.eq(p.attr("main", "data-tri").as_deref(), Some("list"), format!("{what} 차례 화면"));
        a.eq(p.attr("main [aria-current=true]", "data-id"), Some(SCENE.to_string()), format!("{what} 맨 위 글 줄 표시"));
        if wide {
            let main = p.rect("main");
            let mid = p.rect("main > [data-col=detail]");
            a.ok((mid.x - main.x - 400.0).abs() < 1.5 && mid.w >= 440.0, format!("{what} 차례 400 | 글 {main:?} {mid:?}"));
            a.ok(mid.y.abs() < 1.5, format!("{what} 글 칸은 화면 위부터 {mid:?}"));
            a.eq(p.attr("[data-col=detail] .mpc[data-id]", "data-id"), Some(SCENE.to_string()), format!("{what} 오른쪽은 맨 위 글"));
        } else {
            a.ok(!p.visible("main > [data-col=detail]"), format!("{what} 글 칸 감춤"));
        }
        // 차례 줄을 눌러 글 화면으로
        p.click(&format!("main > article [data-role=ms-line][data-id='{OUT}'] a"));
        p.wait_for(&format!("location.pathname === '/write/{BOOK}/{OUT}' && document.readyState === 'complete'"));
        a.eq(p.attr("main", "data-tri").as_deref(), Some("item"), format!("{what} 글 화면"));
        if wide {
            let line = p.rect("main > [data-col=line]");
            let mid = p.rect("main > [data-col=detail]");
            a.ok((line.w - 400.0).abs() < 1.5 && line.x < mid.x, format!("{what} 왼쪽 차례 {line:?} {mid:?}"));
            a.eq(p.attr("[data-col=line] [aria-current=true]", "data-id"), Some(OUT.to_string()), format!("{what} 고른 줄 표시"));
            a.eq(p.attr("[data-role=detail-close]", "href"), Some(format!("/write/{BOOK}")), format!("{what} 닫기는 차례로"));
        } else {
            a.ok(!p.visible("main > [data-col=line]"), format!("{what} 왼쪽 차례 감춤"));
        }
        let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
        a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
        let small = p.eval(SMALL_TARGETS);
        a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
        let errors = p.errors(&[]);
        a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
        a.check(&mut c, &what);
    }
}

/// 노트는 노트 자리에서 연다. 거른 노트 목록에서 줄을 누르면 1200 부터 왼쪽 칸이 같은 목록(고른 줄 표시)이고 탭은 「노트」,
/// 닫기는 그 목록이다. 고치고 저장해도 그 목록에 머문다. 1200 아래는 왼쪽 칸 없이 본문만이고 탭은 「노트」다.
#[test]
fn notes_open_beside_their_list() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let list = "/notes?tag=%EB%A9%94%EB%AA%A8";
    for (w, h, kind) in VIEWS {
        let wide = w >= 1200;
        let mut view = View::new(w, h);
        if kind == "phone" {
            view = view.phone();
        } else if kind == "pad" {
            view.touch = true;
        }
        let mut p = b.page(view, move |r| forward(open, to, true, r));
        p.goto(&format!("http://127.0.0.1:{open}{list}"));
        p.wait_for("document.readyState === 'complete'");
        p.eval("[...document.querySelectorAll(\"main [data-id='4101'] a.t\")].find(e => e.getClientRects().length).click()");
        p.wait_for("location.pathname === '/items/4101' && document.readyState === 'complete'");
        for step in ["open", "edit", "saved"] {
            let what = format!("{step} {w}");
            let mut a = Asserts::default();
            if step == "edit" {
                p.eval("document.querySelector('[data-role=action][data-action=edit]').click()");
                p.wait_for("!!document.querySelector('textarea[name=body]') && document.readyState === 'complete'");
            } else if step == "saved" {
                p.eval("const t = document.querySelector('textarea[name=body]'); t.value += '\\n덧붙임'; t.form.requestSubmit()");
                p.wait_for("!document.querySelector('textarea[name=body]') && document.readyState === 'complete'");
            }
            a.eq(p.attr("[data-role=tab][aria-current=page]", "href").as_deref(), Some("/notes"), format!("{what} 노트 탭"));
            let left = p.rect("main > [data-col=line]");
            if wide {
                a.eq(p.attr("[data-col=line] [aria-current=true]", "data-id").as_deref(), Some("4101"), format!("{what} 고른 줄"));
                a.eq(p.count("[data-col=line] [data-section=notes-side] [data-role=row]"), 2, format!("{what} 메모 태그 노트 둘"));
                a.eq(p.attr("[data-role=detail-close]", "href").as_deref(), Some(list), format!("{what} 닫기는 그 목록"));
                a.ok(left.w > 0.0, format!("{what} 왼쪽 칸"));
            } else {
                a.ok(left.w == 0.0, format!("{what} 1200 아래는 왼쪽 칸이 없다 {left:?}"));
            }
            let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
            a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
            let errors = p.errors(&[]);
            a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
            a.check(&mut c, &what);
        }
    }
}

/// 별자리: 지도, 큰 별 판, 아래 별 판, 기억 판. 1200 부터 별 판 왼쪽에 지도 칸이 붙고(보일 때 읽음), 그 밑은 지도 조각을 읽지 않는다.
/// 폰에서 별을 누르고 아래 별로 내려가 노트를 연 뒤 그 노트의 별 칩으로 돌아온다.
#[test]
fn star_pages_fit_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let big = "/about/%EC%9A%94%EB%A6%AC%20%EC%97%B0%EC%8A%B5";
    let sub = format!("{big}/%EC%8B%9D%EB%8B%A8%20%EA%B8%B0%EB%A1%9D");
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let wide = w >= 1200;
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let seen = Rc::new(RefCell::new(Vec::<String>::new()));
            let log = seen.clone();
            let mut p = b.page(view, move |r| {
                log.borrow_mut().push(r.path().to_owned());
                forward(open, to, true, r)
            });
            let split = format!("{big}?split=1");
            for (path, name) in
                [("/about", "map"), (big, "star"), (sub.as_str(), "sub"), ("/about/_memory", "memory"), (split.as_str(), "split")]
            {
                seen.borrow_mut().clear();
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                let what = format!("stars {name} {w} {scheme}");
                let mut a = Asserts::default();
                if wide && name != "map" {
                    p.wait_for("!!document.querySelector('[data-col=map] svg')");
                } else {
                    p.idle(300);
                }
                match name {
                    "map" => {
                        a.eq(p.count("main [data-role=star-map] [data-role=map-star]"), 8, format!("{what} 둘레 별 여덟"));
                        let m = p.rect("main [data-role=star-map] svg");
                        a.ok(m.x >= 0.0 && m.x + m.w <= f64::from(w) + 0.5, format!("{what} 지도가 폭 안 {m:?}"));
                        a.ok(m.w >= 300.0, format!("{what} 지도 폭 {m:?}"));
                        let tight = p.eval(MAP_TIGHT);
                        a.ok(tight.as_array().is_some_and(Vec::is_empty), format!("{what} 지도 글이 원이나 글에 붙음 {tight}"));
                    }
                    _ => {
                        a.ok(p.visible("main > [data-role=star]"), format!("{what} 별 머리"));
                        if name == "star" {
                            // 권하기 카드: 머리 안, 폭 안, 단추 셋(나누기, 골라서, 넘기기)
                            let card = p.rect("main [data-role=split-card]");
                            a.ok(
                                card.w > 0.0 && card.x >= 0.0 && card.x + card.w <= f64::from(w) + 0.5,
                                format!("{what} 권하기 카드 {card:?}"),
                            );
                            a.eq(p.count("main [data-role=split-card] .acts .b"), 3, format!("{what} 카드 단추"));
                        }
                        if name == "split" {
                            // 나누기 양식: 이름 칸은 고치는 양식과 같은 .fld .in, 고르기 줄은 하나가 44 이상
                            let f = p.rect("main [data-role=star-split]");
                            a.ok(f.w > 0.0 && f.x >= 0.0 && f.x + f.w <= f64::from(w) + 0.5, format!("{what} 양식이 폭 안 {f:?}"));
                            a.eq(p.count("main [data-role=star-split] [data-role=pick]"), 3, format!("{what} 고르기 줄"));
                            let low = p.eval("[...document.querySelectorAll('[data-role=pick]')].map(e => e.getBoundingClientRect().height).filter(h => h < 44).length");
                            a.eq(low, json!(0), format!("{what} 고르기 줄 높이"));
                            let input = p.rect("main [data-role=star-split] .fld .in");
                            a.ok(input.h >= 44.0, format!("{what} 이름 칸 높이 {input:?}"));
                            a.eq(p.count("main [data-section]"), 0, format!("{what} 양식만"));
                        }
                        if wide {
                            let col = p.rect("main > [data-col=map]");
                            let head = p.rect("main > [data-role=star]");
                            a.ok(col.x + col.w <= head.x + 0.5, format!("{what} 지도 칸은 왼쪽 {col:?} {head:?}"));
                            a.ok(p.count("main > [data-col=map] [data-role=map-star]") >= 1, format!("{what} 곁 지도에 별"));
                            let here = p.count("main > [data-col=map] [aria-current=page]");
                            a.eq(here, usize::from(name != "memory"), format!("{what} 곁 지도의 지금 별"));
                        } else {
                            a.ok(!p.visible("main > [data-col=map]"), format!("{what} 지도 칸은 감춤"));
                            let side = seen.borrow().iter().filter(|x| x.contains("part=map")).count();
                            a.eq(side, 0, format!("{what} 지도 조각을 읽지 않음"));
                        }
                    }
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots
                    && (scheme == "light" || name == "map" || name == "star" || name == "split")
                {
                    shoot(&mut p, d, &format!("stars-{name}-{w}-{scheme}"), w, h, scheme == "light");
                }
                a.check(&mut c, &what);
            }
        }
    }

    // 폰: 별자리 탭 -> 큰 별 -> 아래 별 칩 -> 노트 -> 그 노트의 별 칩으로 돌아옴
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/now"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    p.click("[data-role=tab][href='/about']");
    p.wait_for("!!document.querySelector('[data-role=star-map]')");
    p.click("[data-role=map-star][data-id='701']");
    p.wait_for("!!document.querySelector('[data-role=star][data-id=\"701\"]')");
    p.click("[data-role=star] [data-role=chip][data-code=sub]");
    p.wait_for("!!document.querySelector('[data-role=star][data-id=\"711\"]')");
    p.click(&format!("[data-role=row][data-id='{NOTE_ID}'] a.t"));
    p.wait_for("!!document.querySelector('[data-role=item]')");
    a.eq(p.eval("location.pathname"), json!(format!("/items/{NOTE_ID}")), "노트를 연다");
    p.click("[data-role=item-stars] [data-role=chip]");
    p.wait_for("!!document.querySelector('[data-role=star][data-id=\"711\"]')");
    a.eq(p.eval("decodeURIComponent(location.pathname)"), json!("/about/요리 연습/식단 기록"), "노트의 별로 돌아옴");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("폰 별 길 오류 {errors:?}"));
    a.check(&mut c, "폰 별 길");
    drop(p);

    // 폰: 큰 별 -> 권하기 카드의 골라서 나누기 -> 노트 하나 더 골라 나누기 -> 알림의 되돌리기
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}{big}"));
    p.wait_for("!!document.querySelector('[data-role=split-card]')");
    let mut a = Asserts::default();
    p.click("[data-role=split-card] [data-role=split-open]");
    p.wait_for("!!document.querySelector('[data-role=star-split]')");
    a.eq(p.eval("document.querySelector('[data-role=star-split] input[name=name]').value"), json!("식단"), "권한 이름을 채워 연다");
    a.eq(p.eval("document.querySelector('input[value=\"type:식단\"]').checked"), json!(true), "권한 묶음을 골라 연다");
    // 줄이 아래 칸(입력 칸) 뒤에 있으면 그쪽이 눌린다. 다른 시험처럼 가운데로 굴린 뒤 누른다
    p.eval("document.querySelector('[data-role=pick] input[value=\"801\"]').scrollIntoView({block: 'center'})");
    p.click("[data-role=pick] input[value='801']");
    a.eq(p.eval("document.querySelector('input[value=\"801\"]').checked"), json!(true), "노트 줄을 눌러 고름");
    p.eval("document.querySelector('[data-role=star-split] button[data-action=star_split]').scrollIntoView({block: 'center'})");
    p.click("[data-role=star-split] button[data-action=star_split]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=split]')");
    a.ok(p.text("[data-role=toast]").contains("노트 41개"), format!("나눈 알림 {}", p.text("[data-role=toast]")));
    if let Some(d) = &shots {
        shoot(&mut p, d, "stars-split-done-360-light", 360, 780, false);
    }
    p.click("[data-role=toast] button[data-action=revert_set]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=set_reverted]')");
    a.ok(p.visible("[data-role=split-card]"), "되돌리면 다시 권한다");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("폰 나누기 길 오류 {errors:?}"));
    a.check(&mut c, "폰 나누기 길");
}

/// 별 고치기: 큰 별 판의 노트 떼기·옮기기 양식, 이름 바꾸기 양식, 항목 화면의 별 고치기(본문 자리). 네 폭과 두 색에서 양식이
/// 폭 안이고 고르기 칸(옮길 별)과 고르기 줄이 44 이상이다. 폰에서 노트를 골라 옮기고 알림에서 되돌린다.
#[test]
fn star_fix_pages_fit_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let big = "/about/%EC%9A%94%EB%A6%AC%20%EC%97%B0%EC%8A%B5";
    let fix = format!("{big}?fix=1");
    let rename = format!("{big}?rename=1");
    let item = format!("/items/{NOTE_ID}?stars=1");
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            for (path, name, form) in
                [(fix.as_str(), "fix", "star-fix"), (rename.as_str(), "rename", "star-rename"), (item.as_str(), "item", "star-fix")]
            {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                p.idle(300);
                let what = format!("star-fix {name} {w} {scheme}");
                let mut a = Asserts::default();
                let f = p.rect(&format!("main [data-role={form}]"));
                a.ok(f.w > 0.0 && f.x >= 0.0 && f.x + f.w <= f64::from(w) + 0.5, format!("{what} 양식이 폭 안 {f:?}"));
                if name != "item" {
                    a.eq(p.count("main [data-section]"), 0, format!("{what} 양식만"));
                }
                if name == "rename" {
                    let input = p.rect("main [data-role=star-rename] .fld .in");
                    a.ok(input.h >= 44.0, format!("{what} 이름 칸 높이 {input:?}"));
                } else {
                    let sel = p.rect("main [data-role=star-to] select");
                    let input = p.rect("main [data-role=star-to] .in");
                    a.ok(sel.h >= 44.0 && input.w > 0.0, format!("{what} 옮길 별 칸 {sel:?} {input:?}"));
                    a.ok(input.x + input.w <= f64::from(w) + 0.5, format!("{what} 옮길 별 칸이 폭 안 {input:?}"));
                    let n = if name == "item" { 1 } else { 2 };
                    a.eq(p.count("main [data-role=star-fix] [data-role=pick]"), n, format!("{what} 고르기 줄"));
                    let low = p.eval("[...document.querySelectorAll('[data-role=pick]')].map(e => e.getBoundingClientRect().height).filter(h => h < 44).length");
                    a.eq(low, json!(0), format!("{what} 고르기 줄 높이"));
                    a.eq(p.count("main [data-role=star-fix] button[name=do]"), 2, format!("{what} 옮기기와 떼기"));
                }
                if name == "item" {
                    a.ok(!p.visible("[data-role=item-body]"), format!("{what} 본문은 접음"));
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots
                    && (scheme == "light" || name != "rename")
                {
                    shoot(&mut p, d, &format!("star-fix-{name}-{w}-{scheme}"), w, h, scheme == "light");
                }
                a.check(&mut c, &what);
            }
        }
    }

    // 폰: 큰 별 판 -> 고치기 -> 노트 하나 고르고 옮길 별 고르기 -> 옮기기 -> 알림의 되돌리기
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}{big}"));
    p.wait_for("!!document.querySelector('[data-role=fix-open]')");
    let mut a = Asserts::default();
    p.click("[data-role=star] [data-role=fix-open]");
    p.wait_for("!!document.querySelector('[data-role=star-fix]')");
    p.eval("document.querySelector('[data-role=pick] input[value=\"802\"]').scrollIntoView({block: 'center'})");
    p.click("[data-role=pick] input[value='802']");
    a.eq(p.eval("document.querySelector('input[value=\"802\"]').checked"), json!(true), "노트 줄을 눌러 고름");
    p.eval("const s = document.querySelector('select[name=to]'); s.value = '702'; s.dispatchEvent(new Event('change', {bubbles: true}))");
    if let Some(d) = &shots {
        p.eval("document.querySelector('[data-role=star-to]').scrollIntoView({block: 'center'})");
        shoot(&mut p, d, "star-fix-picked-360-light", 360, 780, false);
    }
    p.eval("document.querySelector('[data-role=star-fix] button[value=move]').scrollIntoView({block: 'center'})");
    p.click("[data-role=star-fix] button[value=move]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=star_moved]')");
    a.ok(p.text("[data-role=toast]").contains("노트 1개를 옮겼습니다"), format!("옮긴 알림 {}", p.text("[data-role=toast]")));
    if let Some(d) = &shots {
        shoot(&mut p, d, "star-fix-moved-360-light", 360, 780, false);
    }
    p.click("[data-role=toast] button[data-action=revert_set]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=set_reverted]')");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("폰 고치기 길 오류 {errors:?}"));
    a.check(&mut c, "폰 고치기 길");
    drop(p);

    // 폰: 노트 화면 -> 별 고치기 -> 붙은 별 떼기 -> 알림의 되돌리기(노트 화면으로 돌아옴)
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/items/{NOTE_ID}"));
    p.wait_for("!!document.querySelector('[data-role=item] [data-role=fix-open]')");
    let mut a = Asserts::default();
    p.eval("document.querySelector('[data-role=item] [data-role=fix-open]').scrollIntoView({block: 'center'})");
    p.click("[data-role=item] [data-role=fix-open]");
    p.wait_for("!!document.querySelector('[data-role=star-fix]')");
    p.click("[data-role=pick] input[value='711']");
    p.eval("document.querySelector('[data-role=star-fix] button[value=remove]').scrollIntoView({block: 'center'})");
    p.click("[data-role=star-fix] button[value=remove]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=star_removed]')");
    a.eq(p.eval("location.pathname"), json!(format!("/items/{NOTE_ID}")), "노트 화면으로 돌아옴");
    p.click("[data-role=toast] button[data-action=revert_set]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=set_reverted]')");
    a.eq(p.eval("location.pathname"), json!(format!("/items/{NOTE_ID}")), "되돌린 뒤도 노트 화면");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("폰 노트 별 고치기 오류 {errors:?}"));
    a.check(&mut c, "폰 노트 별 고치기");
}

#[test]
fn star_merge_pages_fit_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let big = "/about/%EC%9A%94%EB%A6%AC%20%EC%97%B0%EC%8A%B5";
    let choose = format!("{big}?merge=1");
    let plan = format!("{big}?merge=1&into=702");
    let refuse = format!("{big}?merge=1&into=711");
    let merged = "/about/%EC%98%9B%20%EC%9A%94%EB%A6%AC";
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            for (path, name) in [(choose.as_str(), "choose"), (plan.as_str(), "plan"), (refuse.as_str(), "refuse"), (merged, "merged")] {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                p.idle(300);
                let what = format!("star-merge {name} {w} {scheme}");
                let mut a = Asserts::default();
                if name == "merged" {
                    let go = p.rect("main [data-role=star] [data-role=star-merged]");
                    a.ok(go.h >= 44.0 && go.x + go.w <= f64::from(w) + 0.5, format!("{what} 합친 별로 가기 {go:?}"));
                    a.eq(p.count("main [data-role=merge-open]"), 0, format!("{what} 보관한 별은 합치지 않음"));
                } else {
                    let f = p.rect("main [data-role=star-merge]");
                    a.ok(f.w > 0.0 && f.x >= 0.0 && f.x + f.w <= f64::from(w) + 0.5, format!("{what} 양식이 폭 안 {f:?}"));
                    a.eq(p.count("main [data-section]"), 0, format!("{what} 양식만"));
                    let sel = p.rect("main [data-role=star-merge] [data-role=star-to] select");
                    a.ok(sel.h >= 44.0 && sel.x + sel.w <= f64::from(w) + 0.5, format!("{what} 합칠 별 칸 {sel:?}"));
                    let posts = p.count("main [data-role=star-merge] form[method=post] button[data-action=star_merge]");
                    a.eq(posts, usize::from(name == "plan"), format!("{what} 합치기 단추"));
                }
                if name == "plan" {
                    a.eq(p.count("main [data-role=merge-notes] .row"), 3, format!("{what} 옮겨 갈 노트 줄"));
                    a.eq(p.count("main [data-role=merge-subs] a"), 2, format!("{what} 따라가는 아래 별"));
                    let rows = p.eval("[...document.querySelectorAll('[data-role=merge-notes] .row')].map(e => e.getBoundingClientRect()).filter(r => r.height < 44 || r.right > window.innerWidth + 0.5).length");
                    a.eq(rows, json!(0), format!("{what} 노트 줄 높이와 폭"));
                }
                if name == "refuse" {
                    a.eq(p.count("main [data-role=star-merge] .plan[data-code=into_sub_star] .notice"), 1, format!("{what} 거절 까닭"));
                    a.eq(p.count("main [data-role=star-merge] .plan [data-role=merge-open]"), 1, format!("{what} 반대로 합치기"));
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots
                    && (scheme == "light" || name == "plan")
                {
                    shoot(&mut p, d, &format!("star-merge-{name}-{w}-{scheme}"), w, h, scheme == "light");
                }
                a.check(&mut c, &what);
            }
        }
    }

    // 폰: 아래 별 판 -> 합치기 -> 합칠 별(큰 별) 고르기 -> 미리 보기 -> 합치기 -> 합친 별 판의 알림 -> 되돌리기
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}{big}/%EC%8B%9D%EB%8B%A8%20%EA%B8%B0%EB%A1%9D"));
    p.wait_for("!!document.querySelector('[data-role=merge-open]')");
    let mut a = Asserts::default();
    p.eval("document.querySelector('[data-role=star] [data-role=merge-open]').scrollIntoView({block: 'center'})");
    p.click("[data-role=star] [data-role=merge-open]");
    p.wait_for("!!document.querySelector('[data-role=star-merge] select[name=into]')");
    p.eval("const s = document.querySelector('select[name=into]'); s.value = '701'; s.dispatchEvent(new Event('change', {bubbles: true}))");
    p.click("[data-role=star-merge] button[data-role=merge-look]");
    p.wait_for("!!document.querySelector('[data-role=star-merge] .plan')");
    a.ok(
        p.text("[data-role=star-merge] .plan .q").contains("노트 2개가 옮겨 가고"),
        format!("미리 보기 {}", p.text("[data-role=star-merge] .plan .q")),
    );
    if let Some(d) = &shots {
        p.eval("document.querySelector('[data-role=star-merge] button[data-action=star_merge]').scrollIntoView({block: 'center'})");
        shoot(&mut p, d, "star-merge-look-360-light", 360, 780, false);
    }
    p.eval("document.querySelector('[data-role=star-merge] button[data-action=star_merge]').scrollIntoView({block: 'center'})");
    p.click("[data-role=star-merge] button[data-action=star_merge]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=star_merged]')");
    a.eq(p.eval("decodeURIComponent(location.pathname)"), json!("/about/요리 연습"), "합친 별 판으로 감");
    a.ok(p.text("[data-role=toast]").contains("별을 합쳤습니다"), format!("합친 알림 {}", p.text("[data-role=toast]")));
    if let Some(d) = &shots {
        shoot(&mut p, d, "star-merge-done-360-light", 360, 780, false);
    }
    p.click("[data-role=toast] button[data-action=revert_set]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=set_reverted]')");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("폰 합치기 길 오류 {errors:?}"));
    a.check(&mut c, "폰 합치기 길");
}

/// 할 일 다 보기(`/tasks`), 잇기 양식(앞일, 사람과 장소), 항목 화면의 상태 단추가 네 폭에서 넘치지 않고 누르는 것은 44 이상이다.
/// 폰에서는 지금 선의 「n개 더」로 할 일 다 보기를 열어 날짜 없는 할 일을 열고, 앞일 하나와 사람 하나를 잇고 떼고,
/// 노트를 휴지통에 보냈다 되살리고, 끝낸 일을 다시 연다.
#[test]
fn tasks_and_link_pages_fit_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            let pages: &[(&str, &str)] = if scheme == "light" {
                &[
                    ("/tasks", "tasks"),
                    ("/items/201?link=before", "link-before"),
                    ("/items/201?link=with", "link-with"),
                    ("/items/301", "note-acts"),
                    ("/items/111", "done-task"),
                ]
            } else {
                &[("/tasks", "tasks"), ("/items/201?link=with", "link-with")]
            };
            for (path, name) in pages {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                let what = format!("{name} {w} {scheme}");
                let mut a = Asserts::default();
                match *name {
                    "tasks" => {
                        a.eq(p.count("[data-role=section]"), 5, format!("{what} 구역 다섯"));
                        a.eq(p.count("[data-section=tasks-undated] [data-role=row]"), 7, format!("{what} 날짜 없는 할 일 다"));
                        a.eq(p.count("[data-section=tasks-done] [data-action=task_reopen]"), 2, format!("{what} 끝낸 일마다 다시 열기"));
                        a.eq(p.count("[data-role=capture] input[name=text]"), 1, format!("{what} 입력 칸"));
                    }
                    "link-before" | "link-with" => {
                        a.eq(p.count("[data-role=link-form]"), 1, format!("{what} 잇기 양식"));
                        a.eq(p.count("[data-role=plan]"), 1, format!("{what} 자세히 칸은 위에 그대로"));
                        a.ok(
                            p.count("[data-role=link-form] [data-role=row] [data-action=link_add]") >= 4,
                            format!("{what} 고를 줄마다 연결 단추"),
                        );
                        // 찾는 칸은 입력 칸과 같은 부품(같은 높이)
                        let cap = p.rect("[data-role=capture] input[name=text]");
                        let q = p.rect("[data-role=link-form] input[name=q]");
                        a.ok((cap.h - q.h).abs() < 0.5, format!("{what} 찾는 칸 높이 {} = 입력 칸 {}", q.h, cap.h));
                        let find = p.rect("[data-role=link-form] button[type=submit]");
                        a.ok((find.y + find.h / 2.0 - (q.y + q.h / 2.0)).abs() < 4.0, format!("{what} 찾기 단추는 칸 옆 {q:?} {find:?}"));
                        a.ok(find.x + find.w <= w as f64 + 0.5, format!("{what} 찾기 단추가 화면 안 {find:?}"));
                    }
                    "note-acts" => {
                        a.eq(p.count("[data-role=item-acts] [data-action=item_trash]"), 1, format!("{what} 휴지통 단추"));
                        // 되돌리기 어려운 단추(휴지통)는 맨 뒤
                        let last = p.eval(
                            "(() => { const t = document.querySelector('[data-role=item-acts] [data-action=item_trash]'); \
                             const all = [...document.querySelectorAll('[data-role=item-acts] [data-action]')]; \
                             return all[all.length - 1] === t; })()",
                        );
                        a.ok(last.as_bool() == Some(true), format!("{what} 휴지통은 맨 뒤"));
                    }
                    _ => {
                        a.eq(p.count("[data-role=item-acts] [data-action=task_reopen]"), 1, format!("{what} 다시 열기 단추"));
                        a.eq(p.count("[data-role=item-acts] [data-action=task_done]"), 0, format!("{what} 끝낸 일에는 끝내기 없음"));
                    }
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    let full = *name == "tasks" || name.starts_with("link");
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, full);
                }
                a.check(&mut c, &what);
            }
        }
    }

    // 폰: 지금 선의 「2개 더」 -> 할 일 다 보기의 날짜 없는 할 일 -> 숨어 있던 할 일 하나 열기
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/now"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    p.eval("document.querySelector('[data-section=ahead] .more a').scrollIntoView({block: 'center'})");
    p.click("[data-section=ahead] .more a");
    p.wait_for("location.pathname === '/tasks' && document.readyState === 'complete'");
    a.eq(p.eval("location.hash"), json!("#tasks-undated"), "날짜 없는 할 일로 바로");
    let sec = p.rect("[data-section=tasks-undated] h2");
    a.ok(sec.y >= 0.0 && sec.y < 780.0, format!("날짜 없는 할 일 제목이 화면 안 {sec:?}"));
    p.eval("document.querySelector('[data-role=row][data-id=\"237\"] a').scrollIntoView({block: 'center'})");
    p.click("[data-role=row][data-id='237'] a");
    p.wait_for("location.pathname === '/items/237' && document.readyState === 'complete'");
    a.eq(p.text("[data-role=item] h1"), "화분 옮기기".to_owned(), "숨어 있던 할 일을 연다");
    a.check(&mut c, "폰 할 일 다 보기에서 열기");

    // 폰: 앞일 하나를 잇고 뗀다
    let mut a = Asserts::default();
    p.goto(&format!("http://127.0.0.1:{open}/items/201"));
    p.wait_for("document.readyState === 'complete'");
    p.eval("document.querySelector('[data-role=plan] [data-key=before] [data-role=link-open]').scrollIntoView({block: 'center'})");
    p.click("[data-role=plan] [data-key=before] [data-role=link-open]");
    p.wait_for("!!document.querySelector('[data-role=link-form][data-code=before]')");
    p.eval("document.querySelector('[data-role=link-form] button[type=submit]').scrollIntoView({block: 'center'})");
    p.fill("[data-role=link-form] input[name=q]", "자료");
    p.click("[data-role=link-form] button[type=submit]");
    // 찾은 뒤 다시 그린 양식(주소의 물음 칸은 web.js 가 지우니 칸의 처음 값으로 본다)
    p.wait_for("document.querySelector('[data-role=link-form] input[name=q]').defaultValue === '자료' && document.querySelectorAll('[data-role=link-form] [data-role=row]').length === 1");
    p.eval("document.querySelector('[data-role=link-form] [data-role=row][data-id=\"221\"] [data-action=link_add]').scrollIntoView({block: 'center'})");
    p.click("[data-role=link-form] [data-role=row][data-id='221'] [data-action=link_add]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=linked]')");
    a.eq(p.count("[data-role=plan] [data-key=before] a[href='/items/221']"), 1, "이은 앞일이 자세히 칸에");
    if let Some(d) = &shots {
        shoot(&mut p, d, "linked-360", 360, 780, false);
    }
    p.eval("document.querySelector('[data-role=plan] [data-key=before] [data-role=linked]:last-child [data-action=link_remove]').scrollIntoView({block: 'center'})");
    p.click("[data-role=plan] [data-key=before] [data-role=linked]:last-child [data-action=link_remove]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=unlinked]')");
    a.eq(p.count("[data-role=plan] [data-key=before] a[href='/items/221']"), 0, "뗀 앞일은 빠진다");
    // 사람 하나를 잇는다
    p.goto(&format!("http://127.0.0.1:{open}/items/201?link=with"));
    p.wait_for("!!document.querySelector('[data-role=link-form][data-code=with]')");
    p.eval("document.querySelector('[data-role=link-form] [data-role=row][data-id=\"603\"] [data-action=link_add]').scrollIntoView({block: 'center'})");
    p.click("[data-role=link-form] [data-role=row][data-id='603'] [data-action=link_add]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=linked]')");
    a.eq(p.text("[data-role=plan] [data-key=with] [data-role=linked] a"), "다른 사람".to_owned(), "이은 사람");
    let name = p.rect("[data-role=plan] [data-key=with] [data-role=linked] a");
    let off = p.rect("[data-role=plan] [data-key=with] [data-role=linked] [data-action=link_remove]");
    a.ok(
        (name.y + name.h / 2.0 - (off.y + off.h / 2.0)).abs() < 4.0 && off.x > name.x,
        format!("떼기 단추는 이름과 한 줄 {name:?} {off:?}"),
    );
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("잇기 오류 {errors:?}"));
    a.check(&mut c, "폰 앞일과 사람 잇기");

    // 폰: 노트를 휴지통에 보냈다가 알림의 되살리기로 되살린다
    let mut a = Asserts::default();
    p.goto(&format!("http://127.0.0.1:{open}/items/301"));
    p.wait_for("document.readyState === 'complete'");
    p.eval("document.querySelector('[data-role=item-acts] [data-action=item_trash]').scrollIntoView({block: 'center'})");
    p.click("[data-role=item-acts] [data-action=item_trash]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=trashed]')");
    a.eq(p.count("[data-role=toast] [data-action=item_restore]"), 1, "알림에 되살리기");
    a.eq(p.count("[data-role=item-acts] [data-action=item_restore]"), 1, "휴지통 노트는 단추도 되살리기");
    if let Some(d) = &shots {
        shoot(&mut p, d, "trashed-360", 360, 780, false);
    }
    p.click("[data-role=toast] [data-action=item_restore]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=restored]')");
    a.eq(p.count("[data-role=item-acts] [data-action=item_trash]"), 1, "되살린 노트");
    a.check(&mut c, "폰 휴지통과 되살리기");

    // 폰: 할 일 다 보기에서 오늘 끝낸 일을 다시 연다
    let mut a = Asserts::default();
    p.goto(&format!("http://127.0.0.1:{open}/tasks"));
    p.wait_for("document.readyState === 'complete'");
    p.eval("document.querySelector('[data-role=row][data-id=\"101\"] [data-action=task_reopen]').scrollIntoView({block: 'center'})");
    p.click("[data-role=row][data-id='101'] [data-action=task_reopen]");
    p.wait_for("location.pathname === '/tasks' && !!document.querySelector('[data-role=toast][data-code=reopened]')");
    if let Some(d) = &shots {
        shoot(&mut p, d, "reopened-360", 360, 780, false);
    }
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("다시 열기 오류 {errors:?}"));
    a.check(&mut c, "폰 다시 열기");
}

/// 회계(받은 내역, 마감). 네 폭과 밝음·어둠에서 받은 내역(줄 하나를 펼친 채), 막힌 달, 마감할 달, 마감한 달을 연다.
/// 메뉴의 회계 칸이 넘치지 않고, 펼친 줄의 고르기 칸과 키워드 칸이 같은 높이(공용 칸)이고, 폰에서 줄을 펼쳐 확정하면 알림이 뜬다.
/// 기억 화면: 제안 카드(고르기 칸, 배지, 긴 본문 펼치기, 대체하며 받아들이기), 확인한 기억 줄, 거르기, 봇에게 줄 글과 복사, 읽은 때.
#[test]
fn memory_page_fits_every_width() {
    let (api, _, calls) = common::memory::memory_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let like = format!("[data-role=mem-card][data-id='{}']", common::memory::LIKE);
    let row = format!("[data-role=fold-row][data-id='{}']", common::memory::OLD);
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            let pages: &[(&str, &str)] = if scheme == "light" {
                &[("/about/_memory", "memory"), ("/about/_memory?area=%EC%A7%91&pick=1", "memory-look")]
            } else {
                &[("/about/_memory", "memory")]
            };
            for (path, name) in pages {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                if w >= 1200 {
                    p.wait_for("!!document.querySelector('[data-col=map] svg')");
                } else {
                    p.idle(300);
                }
                let what = format!("{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][href='/about'][aria-current=page]"), 1, format!("{what} 별자리 칸이 열림"));
                // 카드와 줄이 폭 안. 고르기 칸은 44 이고 카드 머리의 아이콘 자리에 앉는다
                let cards = p.eval(&format!(
                    "[...document.querySelectorAll('[data-role=mem-card]')].map(e => {{ const r = e.getBoundingClientRect(); return [r.left, r.right]; }}).filter(([l, r]) => l < 0 || r > {w} + 0.5)"
                ));
                a.ok(cards.as_array().is_some_and(Vec::is_empty), format!("{what} 카드가 폭 밖 {cards}"));
                let pick = p.rect(&format!("{like} .pbx"));
                a.ok(pick.w >= 44.0 && pick.h >= 44.0, format!("{what} 고르기 칸 {pick:?}"));
                let title = p.rect(&format!("{like} a.q"));
                a.ok(title.x > pick.x + 22.0, format!("{what} 제목은 고르기 칸 오른쪽 {pick:?} {title:?}"));
                if *name == "memory" {
                    // 긴 본문은 접혀 있고 누르면 펼친다(아래로만 늘어난다)
                    let before = p.rect(&format!("{like} [data-role=action][data-action=memory_confirm]"));
                    p.eval(&format!("document.querySelector(\"{like} details.mbody\").open = true"));
                    p.idle(100);
                    let after = p.rect(&format!("{like} [data-role=action][data-action=memory_confirm]"));
                    a.ok(after.y > before.y, format!("{what} 본문을 펼치면 단추가 내려간다 {before:?} {after:?}"));
                    a.ok(p.visible(&format!("{like} .mbody .less")), format!("{what} 접기"));
                    // 확인한 기억 줄을 누르면 그 아래에 본문과 단추
                    p.eval(&format!("document.querySelector(\"{row} > summary\").scrollIntoView({{block: 'center'}})"));
                    p.click(&format!("{row} > summary"));
                    p.idle(150);
                    let head = p.rect(&format!("{row} > summary"));
                    let open_btn = p.rect(&format!("{row} .fb .acts a.b"));
                    a.ok(open_btn.y > head.y + head.h - 1.0, format!("{what} 펼친 칸은 줄 아래 {head:?} {open_btn:?}"));
                    // 봇에게 줄 글: 칸이 폭 안이고 복사 단추를 누를 수 있다
                    let area = p.rect("#mem-brief-text");
                    a.ok(area.w > 0.0 && area.x + area.w <= f64::from(w) + 0.5, format!("{what} 글 칸 {area:?}"));
                }
                if *name == "memory-look" {
                    a.eq(p.count("[data-role=mem-look][open]"), 1, format!("{what} 거르면 거르기 칸이 열림"));
                    a.eq(p.count("[data-role=mem-card] input[form=mem-pick]:checked"), 1, format!("{what} 모두 고르기는 짐작을 빼고 고름"));
                    let sel = p
                        .eval("[...document.querySelectorAll('[data-role=mem-look] .fld .in')].map(e => e.getBoundingClientRect().height)");
                    let hs: Vec<f64> = sel.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                    a.ok(
                        hs.len() == 3 && hs.iter().all(|x| (x - hs[0]).abs() < 0.5 && *x >= 44.0),
                        format!("{what} 거르기 칸 높이 {hs:?}"),
                    );
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    if *name == "memory" {
                        p.eval("document.querySelectorAll('details[open]').forEach(d => { if (!d.matches('[data-role=bunch]')) d.open = false; })");
                        p.eval("document.querySelectorAll('[data-role=bunch]').forEach(d => d.open = true)");
                        p.idle(100);
                    }
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }

    // 폰: 하나 고르고 받아들이면 같은 화면으로 돌아와 알림이 뜨고, 받아들인 것은 확인한 기억으로 간다
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/about/_memory"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    p.eval(&format!("document.querySelector(\"{like} .pbx\").scrollIntoView({{block: 'center'}})"));
    p.click(&format!("{like} .pbx"));
    p.eval("document.querySelector('[data-role=mem-bulk]').scrollIntoView({block: 'center'})");
    p.click("[data-role=mem-bulk] button[type=submit]");
    p.wait_for("!!document.querySelector('[data-role=toast]')");
    a.ok(p.eval("document.querySelector('[data-role=toast]').textContent").as_str().unwrap_or("").contains("받아들였습니다"), "알림");
    a.eq(p.count(&format!("[data-role=fold-row][data-id='{}']", common::memory::LIKE)), 1, "확인한 기억으로 옮김");
    let put = calls.lock().unwrap().iter().filter(|(m, path, _, _)| m == "PUT" && path == "/item").count();
    a.eq(put, 1, "받아들이기 하나");
    // 복사 단추를 누르면 클립보드에 넣거나 글을 골라 둔다(오류 없음)
    // 접힌 채로 누른다(복사 단추는 칸 밖)
    p.eval("document.querySelector('[data-role=copy]').scrollIntoView({block: 'center'})");
    p.click("[data-role=copy]");
    p.idle(200);
    let copied = p.eval(
        "document.querySelector('[data-role=copy] span').textContent === '복사했습니다' || document.activeElement.id === 'mem-brief-text'",
    );
    a.eq(copied, json!(true), "복사");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("받아들이기와 복사 오류 {errors:?}"));
    a.check(&mut c, "기억 폰 받아들이기");
}

#[test]
fn ledger_pages_fit_every_width() {
    let (api, _, calls) = common::ledger::ledger_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    // 분류 모름 묶음의 첫 줄(처음 보는 가게)
    const ROW: &str = "[data-role=bunch][data-code=category] [data-role=fold-row][data-id='12-5']";
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            let pages: &[(&str, &str)] = if scheme == "light" {
                &[
                    ("/ledger/inbox", "ledger-inbox"),
                    ("/ledger/close?month=2026-11", "ledger-close-blocked"),
                    ("/ledger/close", "ledger-close-ready"),
                    ("/ledger/close?month=2026-09", "ledger-close-locked"),
                    ("/ledger/review", "ledger-review"),
                    ("/ledger/txn/7001", "ledger-txn"),
                    ("/ledger/txn/7003", "ledger-txn-receipt"),
                    ("/ledger/balances", "ledger-balances"),
                    ("/ledger/txns", "ledger-txns"),
                    ("/ledger/report", "ledger-report"),
                    ("/ledger/find?q=%EC%9B%90%EB%91%90&min=50000", "ledger-find"),
                    ("/ledger/accounts", "ledger-accounts"),
                ]
            } else {
                &[
                    ("/ledger/inbox", "ledger-inbox"),
                    ("/ledger/close?month=2026-11", "ledger-close-blocked"),
                    ("/ledger/review", "ledger-review"),
                    ("/ledger/txn/7001", "ledger-txn"),
                    ("/ledger/balances", "ledger-balances"),
                    ("/ledger/txns", "ledger-txns"),
                    ("/ledger/report", "ledger-report"),
                    ("/ledger/find?q=%EC%9B%90%EB%91%90&min=50000", "ledger-find"),
                    ("/ledger/accounts", "ledger-accounts"),
                ]
            };
            for (path, name) in pages {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                let what = format!("{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][data-module=ledger][aria-current=page]"), 1, format!("{what} 회계 칸이 열림"));
                let here = if matches!(*name, "ledger-txn" | "ledger-txn-receipt") { 0 } else { 1 };
                a.eq(p.count("[data-role=ledger-nav] a[aria-current=page]"), here, format!("{what} 화면 칩"));
                a.eq(
                    p.count("[data-role=old-links] a[href^='https://old.example:8769/ledger']"),
                    0,
                    format!("{what} 옛 화면 링크 없음(계정까지 옮김)"),
                );
                if *name == "ledger-inbox" {
                    a.eq(p.count("[data-role=bunch][data-code=same][open]"), 1, format!("{what} 확인 필요는 펼쳐 둔다"));
                    a.eq(p.count("[data-section=ledger-sorted] [data-role=bunch][open]"), 0, format!("{what} 자동 분류는 접어 둔다"));
                    p.eval(&format!("document.querySelector(\"{ROW}\").open = true"));
                    p.idle(100);
                    let row = p.rect(&format!("{ROW} > summary"));
                    let sel = p.rect(&format!("{ROW} select[name=category]"));
                    let pat = p.rect(&format!("{ROW} input[name=pattern]"));
                    a.ok(sel.y > row.y + row.h - 1.0, format!("{what} 양식은 줄 아래에 펼친다 {row:?} {sel:?}"));
                    let heights = p.eval(&format!(
                        "[\"{ROW} select[name=category]\", \"{ROW} input[name=pattern]\"].map(s => document.querySelector(s).closest('.in').getBoundingClientRect().height)"
                    ));
                    let (sh, ph) = (heights[0].as_f64().unwrap(), heights[1].as_f64().unwrap());
                    a.ok((sh - ph).abs() < 0.5, format!("{what} 고르기 칸 {sh} 과 키워드 칸 {ph} 높이가 같다"));
                    a.ok(
                        pat.x + pat.w <= w as f64 + 0.5 && sel.x + sel.w <= w as f64 + 0.5,
                        format!("{what} 칸이 화면 안 {sel:?} {pat:?}"),
                    );
                    let acc = p.rect(&format!("{ROW} [data-action=ledger_accept]"));
                    a.ok(acc.h >= 44.0, format!("{what} 확정 단추 {acc:?}"));
                }
                // 회계 내역: 1200 부터 내역 추가는 내역 오른쪽 칸에 펼쳐 있다(목록 넓게). 그 아래는 내역 위에 접혀 있다
                if *name == "ledger-txns" {
                    let add = p.rect("[data-section=ledger-add]");
                    let days = p.rect("[data-section=ledger-days]");
                    let open = p.count("[data-section=ledger-add] details[open]");
                    if w >= 1200 {
                        a.ok(add.x >= days.x + days.w - 0.5 && add.y < days.y, format!("{what} 내역 추가는 오른쪽 칸 {days:?} {add:?}"));
                        a.ok(days.w <= 880.5 && add.w >= 440.0, format!("{what} 내역 {} | 추가 {}", days.w, add.w));
                        a.eq(open, 1, format!("{what} 내역 추가는 펼쳐 둔다"));
                    } else {
                        a.ok(add.y + add.h <= days.y + 0.5, format!("{what} 내역 추가는 내역 위 {add:?} {days:?}"));
                        a.eq(open, 0, format!("{what} 내역 추가는 접어 둔다"));
                    }
                }
                if *name == "ledger-close-blocked" {
                    a.eq(
                        p.count("[data-section=ledger-blocks] [data-role=ledger-check].bad"),
                        3,
                        format!("{what} 막는 것 셋(임시 저장, 영수증, 잔액)"),
                    );
                    a.eq(
                        p.count("[data-section=ledger-blocks] [data-role=ledger-check] .acts a[href^='/ledger/']"),
                        2,
                        format!("{what} 푸는 곳(새 화면 검토와 잔액)"),
                    );
                    a.eq(
                        p.count("[data-section=ledger-blocks] a[href^='https://old.example:8769/']"),
                        0,
                        format!("{what} 옛 화면으로 가지 않는다"),
                    );
                    a.eq(p.count("button[disabled][data-action=ledger_lock]"), 1, format!("{what} 마감 단추는 못 누름"));
                }
                if *name == "ledger-close-ready" {
                    a.eq(p.count("form [data-action=ledger_lock]:not([disabled])"), 1, format!("{what} 마감 단추"));
                }
                if *name == "ledger-close-locked" {
                    a.eq(p.count("[data-role=ledger-lock] input[name=reason][required]"), 1, format!("{what} 마감 취소 사유 칸"));
                }
                // 같은 줄의 고르기 칸과 입력 칸은 높이가 같고 화면 안에 든다
                let same_height = |p: &mut Page, a: &mut Asserts, scope: &str, what: &str| {
                    let v = p.eval(&format!(
                        "[...document.querySelectorAll(\"{scope} .fld .in\")].filter(e => e.offsetParent).map(e => {{ const r = e.getBoundingClientRect(); return [r.height, r.right]; }})"
                    ));
                    let hs: Vec<(f64, f64)> =
                        v.as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())).collect();
                    a.ok(!hs.is_empty(), format!("{what} 칸이 보인다"));
                    let first = hs.first().map_or(0.0, |x| x.0);
                    a.ok(hs.iter().all(|(h, _)| (h - first).abs() < 0.5), format!("{what} 칸 높이가 같다 {hs:?}"));
                    a.ok(hs.iter().all(|(_, r)| *r <= w as f64 + 0.5), format!("{what} 칸이 화면 안 {hs:?}"));
                };
                if *name == "ledger-review" {
                    a.eq(p.count("[data-section=ledger-groups] [data-role=bunch][open]"), 1, format!("{what} 첫 묶음만 펼침"));
                    same_height(&mut p, &mut a, "[data-role=bunch][data-code=g1] [data-role=ledger-group-form]", &what);
                    let fix = p.rect("[data-role=bunch][data-code=g1] [data-action=ledger_reclass]");
                    a.ok(fix.h >= 44.0, format!("{what} 일괄 수정 단추 {fix:?}"));
                }
                if *name == "ledger-txn" {
                    p.eval("document.querySelector('[data-role=bunch][data-code=edit]').open = true");
                    p.eval("document.querySelector('[data-role=bunch][data-code=void]').open = true");
                    p.idle(100);
                    a.eq(p.count("[data-role=ledger-edit-line]"), 4, format!("{what} 줄 넷(원래 둘, 빈 줄 둘)"));
                    same_height(&mut p, &mut a, "[data-section=ledger-edit]", &what);
                    let file = p.rect("[data-section=ledger-receipts] input[type=file]");
                    a.ok(file.h >= 44.0 && file.x + file.w <= w as f64 + 0.5, format!("{what} 파일 고르기 칸 {file:?}"));
                }
                if *name == "ledger-txns" {
                    a.eq(p.count("[data-role=ledger-row]"), 8, format!("{what} 거래 줄"));
                    // 줄은 화면 안에 들고 누르는 높이(44)를 넘는다. 이름이 길어도 금액이 밀려나지 않는다
                    let rows = p.eval(
                        "[...document.querySelectorAll('[data-role=ledger-row]')].map(e => { const r = e.getBoundingClientRect(); const a = e.querySelector('.amt').getBoundingClientRect(); return [r.height, r.right, a.right]; })",
                    );
                    for x in rows.as_array().unwrap() {
                        let (h, right, amt) = (x[0].as_f64().unwrap(), x[1].as_f64().unwrap(), x[2].as_f64().unwrap());
                        a.ok(h >= 44.0 && right <= w as f64 + 0.5 && amt <= right, format!("{what} 줄 {x}"));
                    }
                    for step in ["prev", "next"] {
                        let r = p.rect(&format!("[data-role=step] a[rel={step}]"));
                        a.ok(r.h >= 44.0 && r.w >= 44.0, format!("{what} 달 넘기기 {step} {r:?}"));
                    }
                    // 추가 칸을 펼치면 같은 줄 칸의 높이가 같다
                    p.eval("document.querySelector('[data-role=bunch][data-code=add]').open = true");
                    p.idle(100);
                    same_height(&mut p, &mut a, "[data-role=ledger-add]", &what);
                    let save = p.rect("[data-role=ledger-add] [data-action=ledger_add]");
                    a.ok(save.h >= 44.0, format!("{what} 저장 단추 {save:?}"));
                }
                if *name == "ledger-report" {
                    let fig = p.rect("[data-role=bars] svg");
                    a.ok(fig.w > 100.0 && fig.x + fig.w <= w as f64 + 0.5, format!("{what} 막대 그림 {fig:?}"));
                    // 표는 넓으면 제 칸 안에서 가로로 민다(화면 전체는 밀리지 않는다)
                    let tables = p.eval("[...document.querySelectorAll('.scroll')].map(e => e.getBoundingClientRect().right)");
                    a.ok(
                        tables.as_array().unwrap().iter().all(|r| r.as_f64().unwrap() <= w as f64 + 0.5),
                        format!("{what} 표 칸이 화면 안 {tables}"),
                    );
                }
                if *name == "ledger-find" {
                    a.eq(p.count("[data-role=bunch][data-code=more][open]"), 1, format!("{what} 거름이 있으면 더보기 펼침"));
                    same_height(&mut p, &mut a, "[data-role=ledger-find]", &what);
                    a.eq(p.count("[data-section=ledger-found] [data-role=ledger-row]"), 2, format!("{what} 찾은 줄"));
                }
                if *name == "ledger-accounts" {
                    // 계정 줄을 펼치면 고치기 칸(이름, 종류, 기관, 명의)이 줄 아래에 같은 높이로 들고 단추는 44 넘는다
                    const ACC: &str = "[data-role=ledger-account][data-code='EXP.FOOD'] [data-role=fold-row]";
                    p.eval(&format!("document.querySelector(\"{ACC}\").open = true"));
                    p.eval("document.querySelector('[data-role=bunch][data-code=account-add]').open = true");
                    p.eval("document.querySelector('[data-role=bunch][data-code=entity-add]').open = true");
                    p.idle(100);
                    let row = p.rect(&format!("{ACC} > summary"));
                    let name = p.rect(&format!("{ACC} input[name=name]"));
                    a.ok(name.y > row.y + row.h - 1.0, format!("{what} 고치기 칸은 줄 아래 {row:?} {name:?}"));
                    same_height(&mut p, &mut a, "[data-role=ledger-account][data-code='EXP.FOOD']", &what);
                    same_height(&mut p, &mut a, "[data-section=ledger-account-add]", &what);
                    same_height(&mut p, &mut a, "[data-role=bunch][data-code=entity-add]", &what);
                    for act in ["ledger_account_save", "ledger_account_keep"] {
                        let r = p.rect(&format!("[data-role=ledger-account][data-code='EXP.FOOD'] [data-action={act}]"));
                        a.ok(r.h >= 44.0, format!("{what} {act} 단추 {r:?}"));
                    }
                    a.eq(p.count("[data-section=ledger-kept] [data-role=bunch][open]"), 0, format!("{what} 보관한 계정은 접어 둔다"));
                }
                if *name == "ledger-balances" {
                    a.eq(
                        p.count("[data-role=ledger-balance] [data-role=bunch][open]"),
                        2,
                        format!("{what} 안 맞거나 마이너스인 계정은 펼침"),
                    );
                    same_height(&mut p, &mut a, "[data-role=ledger-balance][data-code='AST.BANK.MAIN']", &what);
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }

    // 폰: 줄을 눌러 펼치고 미리 고른 분류로 확정하면 받은 내역으로 돌아와 알림이 뜬다
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/ledger/inbox"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    p.eval(&format!("document.querySelector(\"{ROW} > summary\").scrollIntoView({{block: 'center'}})"));
    p.click(&format!("{ROW} > summary"));
    p.wait_for(&format!("document.querySelector(\"{ROW}\").open"));
    p.eval(&format!("document.querySelector(\"{ROW} [data-action=ledger_accept]\").scrollIntoView({{block: 'center'}})"));
    p.click(&format!("{ROW} [data-action=ledger_accept]"));
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=ledger_rule]')");
    let sent: Vec<Value> = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(m, p, _, _)| m == "POST" && p == "/ledger/inbox/accept")
        .map(|(_, _, _, b)| b.clone())
        .collect();
    a.eq(sent.len(), 1, "확정 한 번");
    a.eq(sent[0]["category"].clone(), json!("EXP.FOOD"), "미리 고른 분류");
    a.eq(sent[0]["pattern"].clone(), json!("처음 보는 가게"), "다음에도 같은 분류");
    if let Some(d) = &shots {
        shoot(&mut p, d, "ledger-accepted-360", 360, 780, false);
    }
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("확정 오류 {errors:?}"));
    a.check(&mut c, "폰 받은 내역 확정");

    // 폰: 검토의 첫 묶음을 모두 확인하면(분류 칸을 채우지 않아도) 검토로 돌아와 알림이 뜬다
    p.goto(&format!("http://127.0.0.1:{open}/ledger/review"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    const OK: &str = "[data-role=bunch][data-code=g1] [data-action=ledger_confirm]";
    p.eval(&format!("document.querySelector(\"{OK}\").scrollIntoView({{block: 'center'}})"));
    p.click(OK);
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=ledger_confirmed]')");
    let sent: Vec<Value> =
        calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == "/ledger/reclass").map(|(_, _, _, b)| b.clone()).collect();
    a.eq(sent.len(), 1, "모두 확인 한 번");
    a.eq(sent[0]["items"].as_array().map_or(0, Vec::len), 3, "묶음의 거래 셋");
    a.ok(sent[0].get("account").is_none(), "모두 확인은 분류를 바꾸지 않는다");
    if let Some(d) = &shots {
        shoot(&mut p, d, "ledger-review-confirmed-360", 360, 780, false);
    }
    // 거래 화면에서 줄 합이 틀리게 고치면 친 값 그대로 다시 그리고 알림
    p.goto(&format!("http://127.0.0.1:{open}/ledger/txn/7001"));
    p.wait_for("document.readyState === 'complete'");
    p.eval("document.querySelector('[data-role=bunch][data-code=edit]').open = true");
    p.eval("const i = document.querySelector('input[name=\"l1.amount\"]'); i.value = '80000';");
    const SAVE: &str = "[data-section=ledger-edit] [data-action=ledger_redo]";
    p.eval(&format!("document.querySelector(\"{SAVE}\").scrollIntoView({{block: 'center'}})"));
    p.click(SAVE);
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=ledger_unbalanced]')");
    a.eq(
        p.eval("document.querySelector('input[name=\"l1.amount\"]').value").as_str().map(str::to_owned),
        Some("80000".to_owned()),
        "친 값이 남는다",
    );
    a.eq(p.count("[data-role=bunch][data-code=edit][open]"), 1, "고치기 칸이 펼쳐져 있다");
    if let Some(d) = &shots {
        shoot(&mut p, d, "ledger-txn-unbalanced-360", 360, 780, false);
    }
    // 받지 않은 고치기는 400 으로 다시 그린다(그 응답 줄만 넘긴다)
    let errors = p.errors(&["status of 400"]);
    a.ok(errors.is_empty(), format!("검토 오류 {errors:?}"));
    a.check(&mut c, "폰 검토 모두 확인, 거래 고치기");
}

/// 일정 화면: 네 폭과 밝음·어둠에서 달, 주, 사흘을 연다. 가로로 넘치지 않고, 누르는 것은 44 이상, 탭과 위 막대가 들고,
/// 고른 날의 넣기 칸이 아래 입력 칸과 같은 높이(공용 칸)다. 폰에서 달 칸을 눌러 날을 고르고 일정을 넣으면 그날로 돌아와 알림이 뜬다.
#[test]
fn events_pages_fit_every_width() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            let pages: &[(&str, &str)] = if scheme == "light" {
                &[("/events", "month"), ("/events?w=2026-12-28", "week"), ("/events?t=2026-12-28", "days")]
            } else {
                &[("/events", "month"), ("/events?w=2026-12-28", "week")]
            };
            for (path, name) in pages {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                let what = format!("events-{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][aria-current=page][href='/events']"), 1, format!("{what} 일정 탭이 열림"));
                a.eq(p.count("[data-role=cal-day]"), 10, format!("{what} 날짜 목록"));
                a.eq(p.count("[data-role=cal-add] input[name=text]"), 1, format!("{what} 고른 날 넣기 칸"));
                match *name {
                    "month" => a.eq(p.count(".calm [data-role=cal-cell]"), 42, format!("{what} 달 칸 42")),
                    "week" => a.eq(p.count(".tcol"), 7, format!("{what} 하루 칸 일곱")),
                    _ => a.eq(p.count(".tcol"), 3, format!("{what} 하루 칸 셋")),
                }
                if *name != "month" {
                    // 겹치는 두 일정: 768 부터는 나란히(서로 겹치지 않음). 폰은 뒤 일정을 비켜 겹쳐 놓아 둘 다 한 글자 폭보다 넓다
                    let x = p.rect("[data-role=cal-slot][data-id='401']");
                    let y = p.rect("[data-role=cal-slot][data-id='433']");
                    if w < 768 {
                        let col = p.rect(".tcol");
                        a.ok(
                            y.x > x.x + 0.5 && y.x + y.w >= x.x + x.w - 0.5 && x.w > col.w * 0.9 && y.w > col.w * 0.55,
                            format!("{what} 겹치는 일정 비켜 겹침 {x:?} {y:?} {col:?}"),
                        );
                    } else {
                        a.ok(x.x + x.w <= y.x + 0.5 && x.h > 0.0, format!("{what} 겹치는 일정 나란히 {x:?} {y:?}"));
                    }
                }
                // 칩 「3일」은 폰에서만
                let days_chip =
                    p.eval("getComputedStyle(document.querySelector('[data-role=cal-views] [data-code=days]')).display !== 'none'");
                a.eq(days_chip.as_bool(), Some(w < 768), format!("{what} 3일 칩"));
                let cap = p.rect("[data-role=capture] input[name=text]");
                let add = p.rect("[data-role=cal-add] input[name=text]");
                a.ok((cap.h - add.h).abs() < 0.5, format!("{what} 넣기 칸 높이 {} = 입력 칸 {}", add.h, cap.h));
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("events-{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }

    // 폰: 달 칸에서 12월 30일을 고르고, 그날에 일정을 넣는다
    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    p.goto(&format!("http://127.0.0.1:{open}/events"));
    p.wait_for("document.readyState === 'complete'");
    let mut a = Asserts::default();
    const CELL: &str = "[data-role=cal-cell][data-day='2026-12-30']";
    p.eval(&format!("document.querySelector(\"{CELL}\").scrollIntoView({{block: 'center'}})"));
    p.click(CELL);
    p.wait_for("location.search === '?m=2026-12&d=2026-12-30' && document.readyState === 'complete'");
    a.eq(p.count("[data-role=cal-cell][data-day='2026-12-30'].sel"), 1, "고른 칸");
    a.eq(p.count("[data-role=cal-day][data-day='2026-12-30'].sel [data-role=cal-add]"), 1, "그날 넣기 칸");
    p.eval("document.querySelector('[data-role=cal-add] input[name=text]').scrollIntoView({block: 'center'})");
    p.fill("[data-role=cal-add] input[name=text]", "15:00~16:00 회의");
    p.click("[data-role=cal-add] button[type=submit]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=added_event]')");
    let sent: Vec<Value> =
        calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == "/capture").map(|(_, _, _, b)| b.clone()).collect();
    a.eq(sent.len(), 1, "넣기 한 번");
    a.eq(
        sent[0]["items"].clone(),
        json!([{"kind": "event", "title": "회의", "day": "2026-12-30", "starts_at": "15:00", "ends_at": "16:00"}]),
        "그날 15:00~16:00",
    );
    a.eq(p.count("[data-role=cal-cell][data-day='2026-12-30'].sel"), 1, "넣은 뒤에도 그날을 고른 채");
    if let Some(d) = &shots {
        shoot(&mut p, d, "events-added-360", 360, 780, false);
    }
    // 주 칩으로 바꾸면 고른 날이 든 주
    p.eval("document.querySelector('[data-role=cal-views] [data-code=week]').scrollIntoView({block: 'center'})");
    p.click("[data-role=cal-views] [data-code=week]");
    p.wait_for("location.search === '?w=2026-12-28&d=2026-12-30' && document.readyState === 'complete'");
    a.eq(p.count(".tcol.sel[data-day='2026-12-30']"), 1, "주에서도 고른 날");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    a.check(&mut c, "폰 날 고르고 일정 넣기");

    // 폰: 되풀이 일정 줄에서 그 회차를 열고, 할 일을 달고, 이 날만 제외했다가 복원하고, 이 날만 수정한다
    let mut a = Asserts::default();
    p.goto(&format!("http://127.0.0.1:{open}/events?m=2026-12&d=2026-12-30"));
    p.wait_for("document.readyState === 'complete'");
    const ROW: &str = "[data-role=cal-day][data-day='2026-12-30'] [data-role=row][data-id='432'] a.t";
    p.eval(&format!("document.querySelector(\"{ROW}\").scrollIntoView({{block: 'center'}})"));
    p.click(ROW);
    p.wait_for("location.pathname === '/items/432' && document.readyState === 'complete'");
    a.eq(p.eval("location.search"), json!("?on=2026-12-30"), "그 회차를 연다");
    a.eq(p.count("[data-role=plan] [data-key=occ] [data-action]"), 2, "이 날만 수정, 이 날만 제외");
    if let Some(d) = &shots {
        shoot(&mut p, d, "events-day-360", 360, 780, true);
    }
    p.eval("document.querySelector('[data-role=plan-put] input[name=text]').scrollIntoView({block: 'center'})");
    p.fill("[data-role=plan-put] input[name=text]", "자료 인쇄");
    p.click("[data-role=plan-put] button[type=submit]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=attached]') && document.readyState === 'complete'");
    p.wait_for("location.search === '?on=2026-12-30'");
    a.eq(p.count("[data-role=plan] [data-key=tasks] [data-role=linked] a"), 1, "단 할 일 줄");
    a.eq(p.count("[data-role=plan] [data-key=occ] [data-action]"), 2, "알림 뒤에도 그 회차");
    if let Some(d) = &shots {
        shoot(&mut p, d, "events-attached-360", 360, 780, true);
    }
    p.eval("document.querySelector('[data-role=plan] [data-action=event_skip]').scrollIntoView({block: 'center'})");
    p.click("[data-role=plan] [data-action=event_skip]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=skipped]') && document.readyState === 'complete'");
    a.eq(p.count("[data-role=plan] [data-key=occ]"), 0, "제외한 날은 회차 줄이 없다");
    a.eq(p.count("[data-role=plan] [data-key=skipped] [data-action=event_unskip]"), 1, "제외한 날의 복원");
    if let Some(d) = &shots {
        shoot(&mut p, d, "events-skipped-360", 360, 780, false);
    }
    p.click("[data-role=toast] [data-action=event_unskip]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=unskipped]') && document.readyState === 'complete'");
    p.wait_for("location.search === '?on=2026-12-30'");
    a.eq(p.count("[data-role=plan] [data-key=skipped]"), 0, "복원하면 제외한 날이 없다");
    p.eval("document.querySelector('[data-role=plan] [data-action=event_detach]').scrollIntoView({block: 'center'})");
    p.click("[data-role=plan] [data-action=event_detach]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=detached]') && document.readyState === 'complete'");
    a.ok(p.count("[data-role=item-edit] input[name=title]") == 1, "나눈 일정의 고치기 양식");
    a.eq(p.eval("document.querySelector('[data-role=item-edit] input[name=day]').value"), json!("2026-12-30"), "나눈 일정의 날");
    if let Some(d) = &shots {
        shoot(&mut p, d, "events-detached-360", 360, 780, false);
    }
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    a.check(&mut c, "폰 되풀이 일정 한 회차");
}

/// 원고 화면(목록, 차례, 글 하나, 긴 글, 회차, 이어 보기, 자료집, 시트, 스냅샷 목록과 비교와 스냅샷 글). 네 폭, 밝음과 어둠.
/// 고치기 양식의 칸 높이와 폭, 옮기기 칸, 본문 글자 칸, 자료 연결과 자료집 연결 고르기, 시트 추가 칸, 스냅샷 이름 칸이 화면 안에
/// 드는지 본다. 원고 자료는 지어낸 것이다.
#[test]
fn ms_pages_fit_every_width() {
    use common::ms::{BOOK, LONG, MATE, SCENE, SERIAL, SHELF, SNAP_OLD, TRASHED};
    let (api, _, calls) = common::ms::ms_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let pages = [
        ("/write".to_owned(), "ms-books"),
        (format!("/write/{BOOK}"), "ms-toc"),
        (format!("/write/{BOOK}/{SCENE}"), "ms-piece"),
        (format!("/write/{BOOK}/{LONG}"), "ms-piece-long"),
        (format!("/write/{SERIAL}"), "ms-toc-serial"),
        (format!("/write/{BOOK}/read"), "ms-read"),
        (format!("/write/{SHELF}"), "ms-shelf"),
        (format!("/write/{SHELF}/{MATE}"), "ms-sheet"),
        (format!("/write/{BOOK}/{SCENE}/snapshots"), "ms-snaps"),
        (format!("/write/{BOOK}/{SCENE}/snapshots?snap={SNAP_OLD}"), "ms-snap-compare"),
        (format!("/write/{BOOK}/{SCENE}/snapshots?snap={SNAP_OLD}&read=1"), "ms-snap-read"),
        (format!("/write/{BOOK}/{TRASHED}"), "ms-gone"),
    ];
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            for (path, name) in &pages {
                // 쪽마다 새 탭(앞 쪽의 전체 캡처 높이가 남지 않게)
                let mut p = b.page(view.clone(), move |r| forward(open, to, true, r));
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                let what = format!("{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][data-module=manuscript][aria-current=page]"), 1, format!("{what} 원고 칸이 열림"));
                let lines = p.count("[data-role=ms-line]");
                match *name {
                    "ms-books" => {
                        a.eq(p.count("[data-role=ms-book]"), 3, format!("{what} 원고 셋(보관 하나)"));
                        a.eq(p.count("[data-role=ms-shelf]"), 2, format!("{what} 자료집 둘"));
                    }
                    "ms-read" => {
                        a.eq(p.count("[data-role=ms-piece]"), 5, format!("{what} 이어 볼 글 다섯"));
                        let body = p.rect("[data-role=ms-piece] .msbody");
                        a.ok(body.x + body.w <= w as f64 + 0.5, format!("{what} 본문 {body:?}"));
                    }
                    "ms-shelf" => {
                        a.eq(p.count("[data-role=ms-sheet]"), 3, format!("{what} 시트 셋"));
                        let v = p.eval(
                            "[...document.querySelectorAll('[data-role=ms-sheet-add] .fld .in')].map(e => { const r = e.getBoundingClientRect(); return [r.height, r.right]; })",
                        );
                        let hs: Vec<(f64, f64)> =
                            v.as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())).collect();
                        a.eq(hs.len(), 2, format!("{what} 시트 추가 칸 둘"));
                        let first = hs.first().map_or(0.0, |x| x.0);
                        a.ok(
                            hs.iter().all(|(h, r)| (h - first).abs() < 0.5 && *r <= w as f64 + 0.5),
                            format!("{what} 칸 높이와 폭 {hs:?}"),
                        );
                    }
                    "ms-sheet" => {
                        a.eq(p.count("[data-role=ms-edit] textarea[name=body]"), 1, format!("{what} 시트 본문 칸"));
                        a.eq(
                            p.count("[data-role=ms-edit] [name=synopsis], [data-role=ms-edit] [name=scene_status]"),
                            0,
                            format!("{what} 원고 글 칸 없음"),
                        );
                    }
                    "ms-toc" => {
                        p.eval("document.querySelector('[data-role=bunch][data-code=shelves]').open = true");
                        // 휴지통은 맨 아래 접혀 있다. 펴면 줄 하나(줄 전체를 누른다)
                        a.eq(p.count("[data-role=ms-trash] details[open]"), 0, format!("{what} 휴지통 접힘"));
                        p.eval("document.querySelector('[data-role=bunch][data-code=trash]').open = true");
                        p.idle(100);
                        let gone = p.rect("[data-role=ms-trash-line] a");
                        a.ok(gone.h >= 44.0 && gone.x + gone.w <= w as f64 + 0.5, format!("{what} 휴지통 줄 {gone:?}"));
                        a.eq(p.count("[data-role=ms-shelves] .pk"), 2, format!("{what} 자료집 고르기 둘"));
                        a.eq(p.count("[data-role=ms-lib] [data-role=ms-shelf]"), 1, format!("{what} 이은 자료집"));
                        a.eq(lines, 6, format!("{what} 차례 여섯 줄"));
                        a.eq(p.count("[data-role=ms-add] [data-action=ms_add]"), 1, format!("{what} 새 글 단추"));
                        // 줄은 줄 전체를 누른다(규칙 8): 들여 쓴 줄도 오른쪽 끝까지
                        let rows = p.eval(
                            "[...document.querySelectorAll('[data-role=ms-line] a')].map(e => { const r = e.getBoundingClientRect(); return [r.left, r.right, r.height]; })",
                        );
                        let rows: Vec<(f64, f64, f64)> = rows
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap(), x[2].as_f64().unwrap()))
                            .collect();
                        let right = rows.first().map_or(0.0, |x| x.1);
                        a.ok(rows.iter().all(|x| (x.1 - right).abs() < 0.5 && x.2 >= 44.0), format!("{what} 줄 오른쪽 끝과 높이 {rows:?}"));
                        let text =
                            p.eval("[...document.querySelectorAll('[data-role=ms-line] .mt')].map(e => e.getBoundingClientRect().left)");
                        let text: Vec<f64> = text.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                        a.ok(
                            text[1] > text[0] + 8.0 && (text[0] - text[3]).abs() < 0.5,
                            format!("{what} 장 아래 장면은 들여 쓴다 {text:?}"),
                        );
                    }
                    "ms-toc-serial" => a.eq(lines, 2, format!("{what} 회차 둘")),
                    "ms-gone" => {
                        let back = p.rect("[data-role=ms-gone] [data-action=item_restore]");
                        a.ok(back.h >= 44.0 && back.x + back.w <= w as f64 + 0.5, format!("{what} 되살리기 단추 {back:?}"));
                        a.eq(p.count("[data-action=item_trash], [data-role=ms-turn]"), 0, format!("{what} 휴지통으로와 넘기기 없음"));
                    }
                    "ms-snaps" | "ms-snap-compare" | "ms-snap-read" => {
                        a.eq(p.count("[data-role=ms-snap-row] a.lrow"), 2, format!("{what} 스냅샷 줄 둘"));
                        let rows = p.eval(
                            "[...document.querySelectorAll('[data-role=ms-snap-row] a.lrow')].map(e => { const r = e.getBoundingClientRect(); return [r.right, r.height]; })",
                        );
                        let rows: Vec<(f64, f64)> =
                            rows.as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())).collect();
                        a.ok(rows.iter().all(|x| x.0 <= w as f64 + 0.5 && x.1 >= 44.0), format!("{what} 줄 폭과 높이 {rows:?}"));
                        if *name == "ms-snap-compare" {
                            a.eq(p.count("[data-role=ms-snap] [data-role=version-piece]"), 1, format!("{what} 다른 줄"));
                            let back = p.rect("[data-role=ms-snap] [data-action=ms_restore]");
                            a.ok(back.h >= 44.0 && back.x + back.w <= w as f64 + 0.5, format!("{what} 되돌리기 단추 {back:?}"));
                        }
                        if *name != "ms-snaps" {
                            p.eval("document.querySelector('[data-role=bunch][data-code=snap-name]').open = true");
                            p.idle(100);
                        }
                        if *name == "ms-snap-read" {
                            let body = p.rect("[data-role=ms-snap] .msbody");
                            a.ok(body.x + body.w <= w as f64 + 0.5, format!("{what} 스냅샷 글 {body:?}"));
                        }
                        // 이름 칸은 저장과 이름 바꾸기가 같은 칸(공용 .fld .in)이다
                        let v = p.eval(
                            "[...document.querySelectorAll('[data-role=ms-snap-save] .fld .in, [data-role=ms-snap-name] .fld .in')].filter(e => e.offsetParent).map(e => { const r = e.getBoundingClientRect(); return [r.height, r.right]; })",
                        );
                        let hs: Vec<(f64, f64)> =
                            v.as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())).collect();
                        a.eq(hs.len(), if *name == "ms-snaps" { 1 } else { 2 }, format!("{what} 이름 칸"));
                        let first = hs.first().map_or(0.0, |x| x.0);
                        a.ok(
                            hs.iter().all(|(h, r)| (h - first).abs() < 0.5 && *h >= 44.0 && *r <= w as f64 + 0.5),
                            format!("{what} 이름 칸 높이와 폭 {hs:?}"),
                        );
                    }
                    _ => {}
                }
                if name.starts_with("ms-piece") {
                    p.eval("document.querySelector('[data-role=bunch][data-code=move]').open = true");
                    p.eval("document.querySelector('[data-role=bunch][data-code=sheets]').open = true");
                    p.idle(100);
                    a.eq(p.count("[data-role=ms-sheets] .pk"), 4, format!("{what} 자료 고르기 넷"));
                    let picks =
                        p.eval("[...document.querySelectorAll('[data-role=ms-sheets] .pk')].map(e => e.getBoundingClientRect().right)");
                    a.ok(
                        picks.as_array().unwrap().iter().all(|x| x.as_f64().unwrap() <= w as f64 + 0.5),
                        format!("{what} 자료 고르기 폭 {picks}"),
                    );
                    // 같은 줄의 칸(진행, 원고에 넣기)과 다른 칸은 높이가 같고 화면 안에 든다
                    let v = p.eval(
                        "[...document.querySelectorAll('[data-role=ms-edit] .fld .in, [data-role=ms-move] .fld .in')].filter(e => e.offsetParent).map(e => { const r = e.getBoundingClientRect(); return [r.height, r.right]; })",
                    );
                    let hs: Vec<(f64, f64)> =
                        v.as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())).collect();
                    a.eq(hs.len(), 4, format!("{what} 제목, 진행, 넣기, 옮길 곳 칸"));
                    let first = hs.first().map_or(0.0, |x| x.0);
                    a.ok(hs.iter().all(|(h, r)| (h - first).abs() < 0.5 && *r <= w as f64 + 0.5), format!("{what} 칸 높이와 폭 {hs:?}"));
                    let syn = p.rect("[data-role=ms-edit] textarea[name=synopsis]");
                    a.ok(syn.x + syn.w <= w as f64 + 0.5, format!("{what} 줄거리 칸 {syn:?}"));
                    if *name == "ms-piece" {
                        let body = p.rect("[data-role=ms-edit] textarea[name=body]");
                        a.ok(body.x + body.w <= w as f64 + 0.5 && body.h >= 300.0, format!("{what} 본문 칸 {body:?}"));
                        a.eq(p.count("[data-role=ms-turn] a[rel=next]"), 1, format!("{what} 다음 글"));
                    } else {
                        a.eq(p.count("[data-role=ms-edit] textarea[name=body]"), 0, format!("{what} 긴 본문은 읽기만"));
                    }
                    let save = p.rect("[data-role=ms-edit] [data-action=ms_save]");
                    a.ok(save.h >= 44.0, format!("{what} 저장 단추 {save:?}"));
                    let bin = p.rect("[data-role=ms-trash] [data-action=item_trash]");
                    a.ok(bin.h >= 44.0 && bin.x + bin.w <= w as f64 + 0.5, format!("{what} 휴지통으로 단추 {bin:?}"));
                    a.eq(p.count("[data-role=ms-snap-link]"), 1, format!("{what} 스냅샷 칩"));
                }
                if *name != "ms-books" {
                    a.eq(p.count("[data-role=old-links] a[href^='https://old.example:8769/write']"), 1, format!("{what} 옛 화면 링크"));
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }
    assert!(calls.lock().unwrap().is_empty(), "보기만 했다");
}

/// 노트 틀 화면(목록, 고치는 틀을 다 펼친 것, 보기만 하는 루틴)을 네 폭과 밝음·어둠에서 연다. 가로로 넘치지 않고, 누르는 것은 44 이상,
/// 칸 추가의 입력 칸과 고르기 칸은 같은 높이(공용 칸)이고 본문 틀 칸은 화면 안에 든다. 보기만 했으니 쓰기가 없다.
#[test]
fn type_pages_fit_every_width() {
    use common::types::{BOOK, ROUTINE};
    let (api, _, calls) = common::types::types_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let enc = |n: &str| engram_core::py::quote_plus(n).replace('.', "%2E");
    let pages = [
        ("/types".to_owned(), "types"),
        (format!("/types/{}", enc(BOOK)), "type-book"),
        (format!("/types/{}", enc(ROUTINE)), "type-locked"),
    ];
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            for (path, name) in &pages {
                let mut p = b.page(view.clone(), move |r| forward(open, to, true, r));
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                p.eval("document.querySelectorAll('[data-role=types] details').forEach(d => d.open = true)");
                p.idle(100);
                let what = format!("{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][href='/notes'][aria-current=page]"), 1, format!("{what} 노트 칸이 열림"));
                match *name {
                    "types" => {
                        a.eq(p.count("[data-role=type]"), 6, format!("{what} 틀 여섯"));
                        a.eq(p.count("[data-role=type-new] input[name=name]"), 1, format!("{what} 새 틀 칸"));
                    }
                    "type-book" => {
                        a.eq(p.count("[data-role=type-prop]"), 3, format!("{what} 칸 셋"));
                        a.eq(p.count("[data-role=type-label]"), 3, format!("{what} 이름 바꾸기 셋"));
                        let v = p.eval(
                            "[...document.querySelectorAll('[data-role=type-add] .fld .in')].map(e => { const r = e.getBoundingClientRect(); return [r.height, r.right]; })",
                        );
                        let hs: Vec<(f64, f64)> =
                            v.as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())).collect();
                        a.eq(hs.len(), 3, format!("{what} 이름, 종류, 선택지 칸"));
                        let first = hs.first().map_or(0.0, |x| x.0);
                        a.ok(
                            hs.iter().all(|(h, r)| (h - first).abs() < 0.5 && *r <= w as f64 + 0.5),
                            format!("{what} 칸 높이와 폭 {hs:?}"),
                        );
                        let body = p.rect("[data-role=type-body] textarea[name=body]");
                        a.ok(body.x + body.w <= w as f64 + 0.5 && body.h >= 200.0, format!("{what} 본문 틀 칸 {body:?}"));
                    }
                    _ => {
                        a.eq(p.count("[data-role=type-prop]"), 1, format!("{what} 칸 하나"));
                        a.eq(
                            p.count("[data-role=type-add], [data-role=type-body], [data-role=type-label]"),
                            0,
                            format!("{what} 양식 없음"),
                        );
                    }
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }
    assert!(calls.lock().unwrap().is_empty(), "보기만 했다");
}

/// 루틴(`/about/_routines`)을 네 폭과 밝음·어둠에서 연다(고치기 줄과 새 루틴을 다 펼친 것). 가로로 넘치지 않고, 누르는 것은 44 이상,
/// 요일 칸 일곱은 한 줄에 들고 칸마다 44 이상, 이름 칸은 같은 높이(공용 칸), 오늘 줄의 둥근 칸은 44 다. 보기만 했으니 쓰기가 없다.
#[test]
fn routines_page_fits_every_width() {
    let (api, _, calls) = common::routines::routines_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            for (open_all, name) in [(false, "routines"), (true, "routines-open")] {
                let mut p = b.page(view.clone(), move |r| forward(open, to, true, r));
                p.goto(&format!("http://127.0.0.1:{open}/about/_routines"));
                p.wait_for("document.readyState === 'complete'");
                if open_all {
                    p.eval("document.querySelectorAll('[data-role=routines] details').forEach(d => d.open = true)");
                }
                p.idle(100);
                let what = format!("{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][href='/about'][aria-current=page]"), 1, format!("{what} 별자리 칸이 열림"));
                a.eq(p.count("[data-role=routine-check]"), 2, format!("{what} 오늘 둘"));
                a.eq(p.count("[data-role=routine]"), 3, format!("{what} 루틴 셋"));
                let ck = p.eval(
                    "[...document.querySelectorAll('[data-role=routine-check] button.ck')].map(e => { const r = e.getBoundingClientRect(); return [r.width, r.height]; })",
                );
                a.ok(
                    ck.as_array().is_some_and(|v| {
                        v.len() == 2 && v.iter().all(|x| x[0].as_f64().unwrap() >= 44.0 && x[1].as_f64().unwrap() >= 44.0)
                    }),
                    format!("{what} 둥근 칸 {ck}"),
                );
                if open_all {
                    let days = p.eval(
                        "[...document.querySelectorAll('[data-role=day-picks]')].map(f => { const box = f.closest('form').getBoundingClientRect().right; return [...f.querySelectorAll('label')].map(e => { const r = e.getBoundingClientRect(); return [r.width, r.height, r.top, r.right, box]; }); })",
                    );
                    let groups = days.as_array().cloned().unwrap_or_default();
                    a.eq(groups.len(), 3, format!("{what} 요일 고르기 셋"));
                    for g in &groups {
                        let cells = g.as_array().unwrap();
                        let top = cells[0][2].as_f64().unwrap();
                        a.ok(
                            cells.len() == 7
                                && cells.iter().all(|x| {
                                    x[0].as_f64().unwrap() >= 44.0
                                        && x[1].as_f64().unwrap() >= 44.0
                                        && (x[2].as_f64().unwrap() - top).abs() < 0.5
                                        && x[3].as_f64().unwrap() <= x[4].as_f64().unwrap() + 0.5
                                }),
                            format!("{what} 요일 칸이 양식 안에 한 줄 {g}"),
                        );
                    }
                    let names = p.eval(
                        "[...document.querySelectorAll('[data-role=routines] input[name=name]')].map(e => { const r = e.getBoundingClientRect(); return [r.height, r.right]; })",
                    );
                    let hs: Vec<(f64, f64)> =
                        names.as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())).collect();
                    a.eq(hs.len(), 4, format!("{what} 이름 칸 넷"));
                    let first = hs.first().map_or(0.0, |x| x.0);
                    a.ok(
                        hs.iter().all(|(h, r)| (h - first).abs() < 0.5 && *h >= 44.0 && *r <= w as f64 + 0.5),
                        format!("{what} 이름 칸 {hs:?}"),
                    );
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }
    assert!(calls.lock().unwrap().is_empty(), "보기만 했다");
}

/// 주간 리뷰(`/about/_review`)를 이번 주와 지난주로 네 폭과 밝음·어둠에서 연다. 가로로 넘치지 않고, 누르는 것은 44 이상,
/// 앞뒤 단추는 44 칸, 요약 값은 한 줄, 줄은 항목 링크, 아래 링크 줄(회고 쓰기)은 줄 전체를 누른다.
#[test]
fn review_page_fits_every_width() {
    let (api, _) = common::review::review_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            for (q, name, steps, secs) in [("", "review", 1, 3), ("?at=2026-12-23", "review-last", 2, 2)] {
                let mut p = b.page(view.clone(), move |r| forward(open, to, true, r));
                p.goto(&format!("http://127.0.0.1:{open}/about/_review{q}"));
                p.wait_for("document.readyState === 'complete'");
                p.idle(100);
                let what = format!("{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][href='/about'][aria-current=page]"), 1, format!("{what} 별자리 칸이 열림"));
                a.eq(p.count("[data-role=review] [data-role=step] a.b.ico"), steps, format!("{what} 앞뒤 단추"));
                a.eq(p.count("[data-role=section]"), secs, format!("{what} 구역"));
                let tops = p.eval(
                    "[...document.querySelectorAll('[data-role=review] [data-role=sum] dd')].map(e => Math.round(e.getBoundingClientRect().top))",
                );
                let tops: Vec<i64> = tops.as_array().unwrap().iter().filter_map(serde_json::Value::as_i64).collect();
                a.ok(!tops.is_empty() && tops.iter().all(|t| *t == tops[0]), format!("{what} 요약 한 줄 {tops:?}"));
                a.ok(p.count("[data-role=section] a[href^='/items/']") >= 2, format!("{what} 줄은 항목 링크"));
                let link = p.eval(
                    "(() => { const e = document.querySelector('[data-role=review-links] a.lrow'); if (!e) return null; const r = e.getBoundingClientRect(); return [r.width, r.height]; })()",
                );
                a.ok(
                    link.as_array().is_some_and(|x| x[1].as_f64().unwrap() >= 44.0 && x[0].as_f64().unwrap() >= 200.0),
                    format!("{what} 회고 쓰기 줄 {link}"),
                );
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }
}

/// 인박스(`/tasks/inbox`)를 네 폭과 밝음·어둠에서 연다. 가로로 넘치지 않고, 누르는 것은 44 이상, 구역 셋(인박스, 끝낸 일, 그만둔 일),
/// 줄은 항목 링크다. 할 일 다 보기 아래의 인박스 줄은 줄 전체를 누른다. 보기만 했으니 쓰기가 없다.
#[test]
fn inbox_page_fits_every_width() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            for (path, name) in [("/tasks/inbox", "inbox"), ("/tasks", "tasks-inbox-link")] {
                let mut p = b.page(view.clone(), move |r| forward(open, to, true, r));
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                p.idle(100);
                let what = format!("{name} {w} {scheme}");
                let mut a = Asserts::default();
                if path == "/tasks/inbox" {
                    a.eq(p.count("[data-section^=inbox-]"), 3, format!("{what} 구역 셋"));
                    a.ok(p.count("[data-section=inbox-open] a[href^='/items/']") >= 4, format!("{what} 줄은 항목 링크"));
                } else {
                    p.eval("document.querySelector('[data-role=tasks-links]').scrollIntoView()");
                    p.idle(50);
                }
                let link = p.eval(
                    "(() => { const e = document.querySelector('[data-role=tasks-links] a.lrow'); if (!e) return null; const r = e.getBoundingClientRect(); return [r.width, r.height]; })()",
                );
                if path == "/tasks" {
                    a.ok(
                        link.as_array().is_some_and(|x| x[1].as_f64().unwrap() >= 44.0 && x[0].as_f64().unwrap() >= 200.0),
                        format!("{what} 인박스 줄 {link}"),
                    );
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, path == "/tasks/inbox");
                }
                a.check(&mut c, &what);
            }
        }
    }
    assert!(calls.lock().unwrap().iter().all(|c| c.0 == "GET" || c.1 == "/recent"), "보기만 했다");
}

/// 노트 파일 가져오기(`/notes/import`): 네 폭과 밝음·어둠에서 양식을 열고, 파일 셋(하나는 그림)을 골라 보내 결과를 본다.
/// 가로로 넘치지 않고, 누르는 것은 44 이상, 파일 칸과 태그 칸은 같은 높이(공용 칸), 가져온 노트 줄은 그 노트로 가는 줄이다.
#[test]
fn import_page_fits_every_width() {
    let (api, calls, store) = common::import::import_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view.clone(), move |r| forward(open, to, true, r));
            p.goto(&format!("http://127.0.0.1:{open}/notes/import"));
            p.wait_for("document.readyState === 'complete'");
            for done in [false, true] {
                let what = format!("import{} {w} {scheme}", if done { "-done" } else { "" });
                let mut a = Asserts::default();
                if done {
                    // 그림 하나는 건너뛰고 둘은 노트로(폭마다 글이 달라 새로 만든다)
                    p.eval(&format!(
                        "(() => {{ const dt = new DataTransfer();\
                         dt.items.add(new File(['# 주간 회의\\n- 예시 안건 {w} {scheme}'], '회의.md', {{type: 'text/markdown'}}));\
                         dt.items.add(new File(['예시 메모 {w} {scheme}'], '아주 긴 이름의 메모 파일 예시 {w}.txt', {{type: 'text/plain'}}));\
                         dt.items.add(new File([new Uint8Array([137, 80, 78, 71])], '그림.png', {{type: 'image/png'}}));\
                         document.querySelector('[data-role=note-import-form] input[type=file]').files = dt.files; }})()"
                    ));
                    p.eval("document.querySelector('[data-role=note-import-form] button[type=submit]').scrollIntoView({block: 'center'})");
                    p.click("[data-role=note-import-form] button[type=submit]");
                    p.wait_for(
                        "!!document.querySelector('[data-role=toast][data-code=note_imported]') && document.readyState === 'complete'",
                    );
                    a.eq(
                        p.count("[data-role=import-got] [data-role=import-file][data-state=made] a.lrow"),
                        2,
                        format!("{what} 가져온 노트 둘"),
                    );
                    a.eq(p.count("[data-role=import-left] [data-role=import-file][data-state=skipped]"), 1, format!("{what} 건너뛴 그림"));
                    let row = p.rect("[data-role=import-got] a.lrow");
                    a.ok(row.h >= 44.0 && row.x + row.w <= w as f64 + 0.5, format!("{what} 노트 줄 {row:?}"));
                } else {
                    a.eq(p.count("[data-role=tab][href='/notes'][aria-current=page]"), 1, format!("{what} 노트 칸이 열림"));
                    a.eq(p.count("[data-role=note-import-form] input[type=file][multiple]"), 1, format!("{what} 여러 파일 칸"));
                }
                let v = p.eval(
                    "[...document.querySelectorAll('[data-role=note-import-form] .fld .in')].map(e => { const r = e.getBoundingClientRect(); return [r.height, r.right]; })",
                );
                let hs: Vec<(f64, f64)> = v.as_array().unwrap().iter().map(|x| (x[0].as_f64().unwrap(), x[1].as_f64().unwrap())).collect();
                // 파일 칸은 고르기 단추가 들어 글 칸보다 조금 높다(공용 .fld.file). 오른쪽 끝은 같다
                a.eq(hs.len(), 2, format!("{what} 파일, 태그 칸"));
                let right = hs.first().map_or(0.0, |x| x.1);
                a.ok(
                    hs.iter().all(|(h, r)| *h >= 44.0 && (r - right).abs() < 0.5 && *r <= w as f64 + 0.5),
                    format!("{what} 칸 높이와 폭 {hs:?}"),
                );
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    let name = if done { "import-done" } else { "import" };
                    p.eval("window.scrollTo(0, 0)");
                    shoot(&mut p, d, &format!("{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }
    assert_eq!(store.lock().unwrap().items.len(), 16, "폭 넷, 색 둘, 노트 둘");
    assert!(calls.lock().unwrap().iter().all(|(m, p, _, _)| m == "POST" && p == "/capture"));
}

/// 노트 손보기 화면: 새 노트, 버전 목록과 읽기와 비교, 태그와 미리 보기, 항목 화면의 파일 올리기 양식을 네 폭과 밝음·어둠에서 연다.
/// 가로로 넘치지 않고, 누르는 것은 44 이상, 입력 칸은 위 입력 칸과 같은 높이(공용 칸)다. 폰에서 본문 칸에 파일을 고르고 붙여 넣으면
/// 커서 자리에 마크다운이 들어가고, 새 노트를 만들고, 항목에 파일을 올리고, 태그를 합쳤다가 되돌리고, 옛 버전으로 되돌린다.
#[test]
fn note_tools_fit_every_width() {
    let (api, _, calls) = fake_api_calls(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let preview = "/tags?look=1&op=merge&to=%EC%9A%94%EB%A6%AC&t=%EC%9A%94%EB%A6%AC%EB%B2%95&t=%EC%83%9D%EA%B0%81";
    let pages: [(&str, &str); 8] = [
        ("/notes/new?title=%EC%9E%A5%EB%B3%B4%EA%B8%B0", "new"),
        ("/items/307/versions", "versions"),
        ("/items/307/versions?v=2", "version-read"),
        ("/items/307/versions?v=2&cmp=1", "version-compare"),
        ("/tags", "tags"),
        (preview, "tag-preview"),
        ("/items/301?up=1", "item-upload"),
        ("/items/301?edit=1", "item-edit"),
    ];
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            for (path, name) in pages {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                let what = format!("notes {name} {w} {scheme}");
                let mut a = Asserts::default();
                match name {
                    "new" | "item-edit" => {
                        a.eq(p.count("[data-role=body-up] button[data-action=file_add]"), 1, format!("{what} 파일 넣기 단추"));
                        let cap = p.rect("[data-role=capture] input[name=text]");
                        let title = p.rect("[data-role=item-edit] input[name=title]");
                        let area = p.rect("[data-role=item-edit] textarea[name=body]");
                        a.ok((cap.h - title.h).abs() < 0.5, format!("{what} 제목 칸 높이 {} = 입력 칸 {}", title.h, cap.h));
                        a.ok(area.h >= 200.0 && area.w >= title.w - 0.5, format!("{what} 본문 칸 {area:?} {title:?}"));
                    }
                    "versions" => {
                        a.eq(p.count("[data-role=version-row]"), 4, format!("{what} 버전 넷(접힌 것 하나)"));
                        a.eq(p.count("details.vfold:not([open])"), 1, format!("{what} 10분 안에 이어 쓴 버전은 접힘"));
                    }
                    "version-read" | "version-compare" => {
                        a.eq(p.count("[data-role=version] [data-action=version_restore]"), 1, format!("{what} 되돌리기 단추"));
                        a.eq(p.count("[data-role=version-row][aria-current=true]"), 1, format!("{what} 고른 버전 줄"));
                    }
                    "tags" => {
                        a.eq(p.count("[data-role=tag-form] [data-role=pick]"), 4, format!("{what} 고를 태그 넷"));
                        let pos = p.eval("getComputedStyle(document.querySelector('.tagbar')).position");
                        a.eq(pos, json!("sticky"), format!("{what} 작업 칸은 붙어 다닌다"));
                        a.eq(p.count("[data-role=tag-op] [data-action=tag_undo]"), 1, format!("{what} 되돌리기 하나"));
                    }
                    "tag-preview" => {
                        a.eq(p.count("[data-role=tag-preview] [data-action=tag_change]"), 1, format!("{what} 바꾸기 단추"));
                        a.eq(p.count("[data-role=tag-form] [data-role=pick] input:checked"), 2, format!("{what} 고른 태그 그대로"));
                    }
                    _ => {
                        a.eq(p.count("[data-role=item-upload] input[type=file][name=file]"), 1, format!("{what} 파일 칸"));
                        a.eq(p.count("[data-role=item-acts]"), 0, format!("{what} 올리는 동안 아래 단추 줄은 숨김"));
                    }
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("notes-{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }

    let mut p = b.page(View::new(360, 780).phone(), move |r| forward(open, to, true, r));
    let mut a = Asserts::default();
    // 새 노트: 파일 넣기 단추로 고른 그림, 붙여 넣은 파일이 커서 자리에 들어간다. 글이 함께 든 붙여넣기는 글로 둔다
    p.goto(&format!("http://127.0.0.1:{open}/notes/new?title=%EC%9E%A5%EB%B3%B4%EA%B8%B0"));
    p.wait_for("document.readyState === 'complete'");
    p.fill("[data-role=item-edit] textarea[name=body]", "앞 글 ");
    p.eval(
        "(() => { const dt = new DataTransfer(); dt.items.add(new File([new Uint8Array([137, 80, 78, 71])], 'a.png', {type: 'image/png'}));\
         const i = document.querySelector('[data-role=body-up] input[type=file]'); i.files = dt.files; i.dispatchEvent(new Event('change')); })()",
    );
    p.wait_for("document.querySelector('textarea[name=body]').value === '앞 글 ![그림](/img/21)'");
    p.eval(
        "(() => { const ta = document.querySelector('textarea[name=body]'); ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length);\
         const dt = new DataTransfer(); dt.items.add(new File(['a,b'], '표.csv', {type: 'text/csv'}));\
         ta.dispatchEvent(new ClipboardEvent('paste', {clipboardData: dt, bubbles: true, cancelable: true})); })()",
    );
    p.wait_for("document.querySelector('textarea[name=body]').value === '앞 글 ![그림](/img/21)[표.csv](/file/22)'");
    let ate = p.eval(
        "(() => { const ta = document.querySelector('textarea[name=body]'); const dt = new DataTransfer(); dt.setData('text/plain', 'x');\
         dt.items.add(new File(['x'], 'b.png', {type: 'image/png'}));\
         return !ta.dispatchEvent(new ClipboardEvent('paste', {clipboardData: dt, bubbles: true, cancelable: true})); })()",
    );
    a.eq(ate, json!(false), "글이 든 붙여넣기는 글로 둔다");
    a.eq(p.count("[data-role=body-up] .said.warn"), 0, "올리기 오류 없음");
    if let Some(d) = &shots {
        shoot(&mut p, d, "notes-new-filled-360", 360, 780, true);
    }
    p.eval("document.querySelector('[data-role=note-new] [data-action=note_new]').scrollIntoView({block: 'center'})");
    p.click("[data-role=note-new] [data-action=note_new]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=note_made]') && document.readyState === 'complete'");
    let made: Vec<Value> =
        calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == "/capture").map(|(_, _, _, b)| b.clone()).collect();
    a.eq(
        made.last().map(|b| b["items"][0]["body"].clone()),
        Some(json!("# 장보기\n\n앞 글 ![그림](/img/21)[표.csv](/file/22)")),
        "새 노트 본문",
    );
    a.check(&mut c, "폰 새 노트에 그림과 파일 넣기");

    // 항목 화면의 파일 올리기: 양식으로 보내면 본문 끝에 넣고 항목 화면으로 돌아온다
    let mut a = Asserts::default();
    p.goto(&format!("http://127.0.0.1:{open}/items/301"));
    p.wait_for("document.readyState === 'complete'");
    p.eval("document.querySelector('[data-role=upload-open]').scrollIntoView({block: 'center'})");
    p.click("[data-role=upload-open]");
    p.wait_for("!!document.querySelector('[data-role=item-upload] input[type=file]') && document.readyState === 'complete'");
    p.eval(
        "(() => { const dt = new DataTransfer(); dt.items.add(new File(['%PDF-1'], '보고서.pdf', {type: 'application/pdf'}));\
         document.querySelector('[data-role=item-upload] input[type=file]').files = dt.files; })()",
    );
    p.eval("document.querySelector('[data-role=item-upload] button[type=submit]').scrollIntoView({block: 'center'})");
    p.click("[data-role=item-upload] button[type=submit]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=uploaded]') && document.readyState === 'complete'");
    let put: Vec<Value> =
        calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "PUT" && p == "/item").map(|(_, _, _, b)| b.clone()).collect();
    a.ok(
        put.last().and_then(|b| b["changes"]["body"].as_str()).is_some_and(|t| t.ends_with("\n\n[보고서.pdf](/file/22)")),
        format!("올린 파일이 본문 끝에 {:?}", put.last()),
    );
    if let Some(d) = &shots {
        shoot(&mut p, d, "notes-uploaded-360", 360, 780, false);
    }
    a.check(&mut c, "폰 항목에 파일 올리기");

    // 태그: 둘을 골라 합치기 미리 보기, 바꾸기, 알림의 되돌리기
    let mut a = Asserts::default();
    p.goto(&format!("http://127.0.0.1:{open}/tags"));
    p.wait_for("document.readyState === 'complete'");
    for t in ["요리법", "생각"] {
        let sel = format!("[data-role=tag-form] input[name=t][value='{t}']");
        p.eval(&format!("document.querySelector(\"{sel}\").closest('label').scrollIntoView({{block: 'center'}})"));
        p.click(&format!("[data-role=tag-form] label:has(input[value='{t}'])"));
    }
    p.eval("document.querySelector('[data-role=tag-form] select[name=op]').value = 'merge'");
    p.eval("document.querySelector('.tagbar').scrollIntoView({block: 'start'})");
    p.fill("[data-role=tag-form] input[name=to]", "요리");
    // 아래로 내려도 작업 칸은 위에 붙어 있다
    p.eval("window.scrollTo(0, document.documentElement.scrollHeight)");
    p.idle(100);
    let bar = p.rect(".tagbar");
    a.ok(bar.y >= -0.5 && bar.y < 200.0, format!("내려도 작업 칸이 보인다 {bar:?}"));
    p.click("[data-role=tag-form] [data-action=tag_preview]");
    p.wait_for("!!document.querySelector('[data-role=tag-preview]') && document.readyState === 'complete'");
    a.eq(p.count("[data-role=tag-preview] [data-action=tag_change]"), 1, "미리 보기 뒤 바꾸기 단추");
    if let Some(d) = &shots {
        shoot(&mut p, d, "notes-tag-preview-360", 360, 780, false);
    }
    p.click("[data-role=tag-preview] [data-action=tag_change]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=tag_changed]') && document.readyState === 'complete'");
    a.eq(p.count("[data-role=toast] [data-action=tag_undo]"), 1, "알림에 되돌리기");
    p.click("[data-role=toast] [data-action=tag_undo]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=tag_undone]') && document.readyState === 'complete'");
    let undo: Vec<Value> =
        calls.lock().unwrap().iter().filter(|(m, p, _, _)| m == "POST" && p == "/tags/undo").map(|(_, _, _, b)| b.clone()).collect();
    a.eq(undo.last().map(|b| b["op_id"].clone()), Some(json!(72)), "방금 작업을 되돌린다");
    a.check(&mut c, "폰 태그 합치고 되돌리기");

    // 버전: 줄을 눌러 옛 버전을 읽고 되돌린다
    let mut a = Asserts::default();
    p.goto(&format!("http://127.0.0.1:{open}/items/307/versions"));
    p.wait_for("document.readyState === 'complete'");
    p.click("[data-role=version-row][data-v='2'] a");
    p.wait_for("location.search === '?v=2' && document.readyState === 'complete'");
    a.eq(p.count("[data-role=version][data-v='2']"), 1, "고른 버전");
    p.eval("document.querySelector('[data-role=version] [data-action=version_restore]').scrollIntoView({block: 'center'})");
    p.click("[data-role=version] [data-action=version_restore]");
    p.wait_for("!!document.querySelector('[data-role=toast][data-code=version_restored]') && document.readyState === 'complete'");
    a.eq(p.eval("location.pathname"), json!("/items/307"), "항목 화면으로");
    let errors = p.errors(&[]);
    a.ok(errors.is_empty(), format!("오류 {errors:?}"));
    a.check(&mut c, "폰 옛 버전으로 되돌리기");
}

/// 노트 목록(12/29 옛 화면에서 옮김). 네 폭, 밝음과 어둠에서 기본(내 글), 봇 글, 태그와 최근 고친 순, 못 읽은 날, 묶음을 다 편 모양을 연다.
/// 가로 넘침, 막대 넘침, 44 보다 작은 누르는 것, 오류가 없어야 한다. 아래 막대(폰)나 위 막대에 「노트」 칸이 있고 이 화면이 열린 칸이다.
#[test]
fn note_list_fits_every_width() {
    let (api, _) = fake_api(200);
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let pages: [(&str, &str); 5] = [
        ("/notes", "mine"),
        ("/notes?who=bot", "bot"),
        ("/notes?sort=edited&tag=%EB%A9%94%EB%AA%A8", "tag-edited"),
        ("/notes?from=12-01", "bad-day"),
        ("/notes", "open"),
    ];
    for (w, h, kind) in VIEWS {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let mut p = b.page(view, move |r| forward(open, to, true, r));
            for (path, name) in pages {
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                if name == "open" {
                    p.eval("document.querySelectorAll('[data-role=note-list] details').forEach(d => d.open = true)");
                    p.idle(100);
                }
                let what = format!("note-list {name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][href='/notes'][aria-current=page]"), 1, format!("{what} 노트 칸이 열림"));
                match name {
                    "mine" | "open" => {
                        a.eq(p.count("[data-role=note-list] > .rows > [data-role=row].go"), 50, format!("{what} 줄 50개, 줄 전체 링크"));
                        a.eq(p.count("[data-role=note-who] [aria-current=page]"), 1, format!("{what} 쓴 사람 칩 하나"));
                        a.eq(p.count("[data-role=note-broken-row]"), 3, format!("{what} 끊긴 링크 셋"));
                    }
                    "bot" => a.eq(p.count("[data-role=note-list] > .rows > [data-role=row]"), 2, format!("{what} 봇 글 둘")),
                    "tag-edited" => {
                        a.eq(p.count("[data-role=note-list] > .rows > [data-role=row]"), 2, format!("{what} 메모 둘"));
                        a.eq(p.count("[data-code=filter][open]"), 1, format!("{what} 건 거르기가 있으면 펴짐"));
                    }
                    _ => a.eq(p.count("[data-code=filter][open] .hint"), 1, format!("{what} 날짜 알림")),
                }
                // 찾기 칸과 아래 적기 칸은 같은 높이(같은 공용 칸)
                let find = p.rect("[data-role=note-list] input[type=search]");
                let cap = p.rect("[data-role=capture] input[name=text]");
                a.ok((find.h - cap.h).abs() < 0.5, format!("{what} 찾기 칸 높이 {} = 적기 칸 {}", find.h, cap.h));
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("notes-list-{name}-{w}-{scheme}"), w, h, name != "mine");
                }
                a.check(&mut c, &what);
            }
        }
    }
}

/// 프로젝트 목록(`/projects`, 거래처 칩)과 프로젝트 화면(보기, 고치기, 작업일지)을 네 폭과 1920, 밝음·어둠에서 연다.
/// 가로로 넘치지 않고, 누르는 것은 44 이상, 새로 만들기 칸과 고치기 칸은 아래 적기 칸과 같은 높이(같은 공용 칸),
/// 목록 줄은 줄 전체가 링크, 프로젝트 화면의 내용 두 줄기는 1440 이상에서만 나란히.
#[test]
fn project_pages_fit_every_width() {
    let (api, _, calls) = common::projects::projects_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let main = common::projects::MAIN;
    let views: Vec<(u32, u32, &str)> = VIEWS.into_iter().chain([(1920, 1080, "desk")]).collect();
    for (w, h, kind) in views {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let pages = [
                ("list", "/projects".to_owned()),
                ("clients", "/projects?kind=client".to_owned()),
                ("page", format!("/projects/{main}")),
                ("edit", format!("/projects/{main}?edit=1")),
                ("log", format!("/projects/{main}?log=1")),
            ];
            for (name, path) in pages {
                let mut p = b.page(view.clone(), move |r| forward(open, to, true, r));
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                p.idle(100);
                let what = format!("projects-{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][href='/about'][aria-current=page]"), 1, format!("{what} 별자리 칸이 열림"));
                let cap = p.rect("[data-role=capture] input[name=text]");
                match name {
                    "list" | "clients" => {
                        let least = if name == "list" { 2 } else { 1 };
                        a.ok(p.count("[data-role=projects] [data-role=row]") >= least, format!("{what} 줄이 있음"));
                        // 줄 전체가 링크(UI 규칙 8): 줄 안 a.t(묻는 카드는 a.q) 가 줄을 덮는다
                        let rows = p.eval(
                            "[...document.querySelectorAll('[data-role=projects] [data-role=row]')].map(r => { const a = r.querySelector('a.t, a.q'); const x = r.getBoundingClientRect(); const s = getComputedStyle(a, '::after'); return [x.height, s.position, s.inset]; })",
                        );
                        a.ok(
                            rows.as_array().is_some_and(|v| v.iter().all(|x| x[0].as_f64().unwrap() >= 44.0 && x[1] == "absolute")),
                            format!("{what} 줄 전체를 누름 {rows}"),
                        );
                        let add = p.rect("[data-role=project-new] input[name=text]");
                        a.ok((add.h - cap.h).abs() < 0.5, format!("{what} 만들기 칸 높이 {} = 적기 칸 {}", add.h, cap.h));
                        a.eq(p.count("[data-role=project-kinds] [aria-current=page]"), 1, format!("{what} 칩 하나가 지금"));
                    }
                    "page" => {
                        a.eq(p.count("[data-role=project-acts] a.b"), 3, format!("{what} 단추 셋(고치기, 작업일지, 옛 화면)"));
                        let cols = p.eval(
                            "[...document.querySelectorAll('[data-role=project-cols] > .col')].map(e => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width]; })",
                        );
                        let cs = cols.as_array().cloned().unwrap_or_default();
                        a.eq(cs.len(), 2, format!("{what} 두 줄기"));
                        if cs.len() == 2 {
                            let side = cs[1][0].as_f64().unwrap() > cs[0][0].as_f64().unwrap() + 1.0;
                            a.eq(side, w >= 1440, format!("{what} 나란히는 1440 이상만 {cols}"));
                        }
                        // 아래 적기 칸은 이 프로젝트에 넣는다
                        a.eq(
                            p.count(&format!("[data-role=capture] input[type=hidden][name=project][value='{main}']")),
                            1,
                            format!("{what} 적기 칸이 이 프로젝트"),
                        );
                    }
                    "edit" => {
                        let ins = p.eval(
                            "[...document.querySelectorAll('[data-role=project-edit] input[type=text], [data-role=project-edit] select')].map(e => { const r = e.getBoundingClientRect(); return [e.name, r.height, r.right]; })",
                        );
                        let list = ins.as_array().cloned().unwrap_or_default();
                        a.ok(list.len() >= 4, format!("{what} 칸이 넷 이상 {ins}"));
                        a.ok(
                            list.iter().all(|x| (x[1].as_f64().unwrap() - cap.h).abs() < 0.5 && x[2].as_f64().unwrap() <= w as f64 + 0.5),
                            format!("{what} 칸 높이가 적기 칸 {} 과 같음 {ins}", cap.h),
                        );
                        a.eq(p.count("[data-role=project-stars]"), 0, format!("{what} 고칠 때는 별 칩 대신 고르기"));
                    }
                    _ => {
                        let t = p.rect("[data-role=project-log] textarea");
                        a.ok(t.h >= 88.0 && t.x + t.w <= w as f64 + 0.5, format!("{what} 글 칸 {t:?}"));
                    }
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("projects-{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }
    assert!(calls.lock().unwrap().is_empty(), "보기만 했다");
}

/// 사람과 장소(2026-12-29): 목록, 장소 목록, 사람 화면, 장소 화면, 고치기. 폭마다 넘침, 44 보다 작은 것, 오류가 없고
/// 목록 줄 전체를 누르며, 만들기 칸과 고치기 칸은 아래 적기 칸과 같은 높이다. 사람 화면의 두 줄기는 1440 이상만 나란히다.
#[test]
fn people_pages_fit_every_width() {
    let (api, _, calls) = common::people::people_api();
    let s = site(&api.url(), "");
    let shots = std::env::var_os("ENGRAM_WEB_SHOTS").map(std::path::PathBuf::from);
    if let Some(d) = &shots {
        std::fs::create_dir_all(d).unwrap();
    }
    let mut c = Checks::new(file!());
    let mut b = Browser::launch();
    let (open, to) = (s.local, s.served);
    let (who, place) = (common::people::PERSON, common::people::PLACE);
    let views: Vec<(u32, u32, &str)> = VIEWS.into_iter().chain([(1920, 1080, "desk")]).collect();
    for (w, h, kind) in views {
        for scheme in ["light", "dark"] {
            let mut view = View::new(w, h);
            view.color_scheme = scheme;
            if kind == "phone" {
                view = view.phone();
            } else if kind == "pad" {
                view.touch = true;
            }
            let pages = [
                ("list", "/people".to_owned()),
                ("places", "/people?kind=place".to_owned()),
                ("page", format!("/people/{who}")),
                ("place", format!("/people/{place}")),
                ("edit", format!("/people/{who}?edit=1")),
            ];
            for (name, path) in pages {
                let mut p = b.page(view.clone(), move |r| forward(open, to, true, r));
                p.goto(&format!("http://127.0.0.1:{open}{path}"));
                p.wait_for("document.readyState === 'complete'");
                p.idle(100);
                let what = format!("people-{name} {w} {scheme}");
                let mut a = Asserts::default();
                a.eq(p.count("[data-role=tab][href='/about'][aria-current=page]"), 1, format!("{what} 별자리 칸이 열림"));
                let cap = p.rect("[data-role=capture] input[name=text]");
                match name {
                    "list" | "places" => {
                        let least = if name == "list" { 3 } else { 1 };
                        a.ok(p.count("[data-role=people] [data-role=row]") >= least, format!("{what} 줄이 있음"));
                        // 줄 전체가 링크(UI 규칙 8)
                        let rows = p.eval(
                            "[...document.querySelectorAll('[data-role=people-rows] [data-role=row]')].map(r => { const a = r.querySelector('a.t'); const x = r.getBoundingClientRect(); const s = getComputedStyle(a, '::after'); return [x.height, s.position]; })",
                        );
                        a.ok(
                            rows.as_array()
                                .is_some_and(|v| !v.is_empty() && v.iter().all(|x| x[0].as_f64().unwrap() >= 44.0 && x[1] == "absolute")),
                            format!("{what} 줄 전체를 누름 {rows}"),
                        );
                        let add = p.rect("[data-role=person-new] input[name=text]");
                        a.ok((add.h - cap.h).abs() < 0.5, format!("{what} 만들기 칸 높이 {} = 적기 칸 {}", add.h, cap.h));
                        a.eq(p.count("[data-role=people-kinds] [aria-current=page]"), 1, format!("{what} 칩 하나가 지금"));
                    }
                    "page" | "place" => {
                        a.eq(p.count("[data-role=person-acts] a.b"), 2, format!("{what} 단추 둘(고치기, 옛 화면)"));
                        let cols = p.eval(
                            "[...document.querySelectorAll('[data-role=person-cols] > .col')].map(e => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.width]; })",
                        );
                        let cs = cols.as_array().cloned().unwrap_or_default();
                        a.eq(cs.len(), 2, format!("{what} 두 줄기"));
                        if cs.len() == 2 {
                            let side = cs[1][0].as_f64().unwrap() > cs[0][0].as_f64().unwrap() + 1.0;
                            a.eq(side, w >= 1440, format!("{what} 나란히는 1440 이상만 {cols}"));
                        }
                        // 아래 적기 칸은 이 사람(장소)과 잇는다
                        let id = if name == "page" { who } else { place };
                        a.eq(
                            p.count(&format!("[data-role=capture] input[type=hidden][name=with][value='{id}']")),
                            1,
                            format!("{what} 적기 칸이 이 사람"),
                        );
                    }
                    _ => {
                        let ins = p.eval(
                            "[...document.querySelectorAll('[data-role=person-edit] input[type=text], [data-role=person-edit] select')].map(e => { const r = e.getBoundingClientRect(); return [e.name, r.height, r.right]; })",
                        );
                        let list = ins.as_array().cloned().unwrap_or_default();
                        a.ok(list.len() >= 3, format!("{what} 칸이 셋 이상 {ins}"));
                        a.ok(
                            list.iter().all(|x| (x[1].as_f64().unwrap() - cap.h).abs() < 0.5 && x[2].as_f64().unwrap() <= w as f64 + 0.5),
                            format!("{what} 칸 높이가 적기 칸 {} 과 같음 {ins}", cap.h),
                        );
                        let t = p.rect("[data-role=person-edit] textarea");
                        a.ok(t.h >= 88.0 && t.x + t.w <= w as f64 + 0.5, format!("{what} 메모 칸 {t:?}"));
                    }
                }
                let over = p.eval("document.documentElement.scrollWidth - window.innerWidth").as_f64().unwrap();
                a.ok(over <= 0.0, format!("{what} 가로로 {over}px 넘침"));
                let bars = p.eval(BARS_FIT);
                a.ok(bars.as_array().is_some_and(Vec::is_empty), format!("{what} 탭이나 위 막대가 넘침 {bars}"));
                let small = p.eval(SMALL_TARGETS);
                a.ok(small.as_array().is_some_and(Vec::is_empty), format!("{what} 44 보다 작은 누르는 것 {small}"));
                let errors = p.errors(&[]);
                a.ok(errors.is_empty(), format!("{what} 오류 {errors:?}"));
                if let Some(d) = &shots {
                    shoot(&mut p, d, &format!("people-{name}-{w}-{scheme}"), w, h, true);
                }
                a.check(&mut c, &what);
            }
        }
    }
    assert!(calls.lock().unwrap().is_empty(), "보기만 했다");
}
