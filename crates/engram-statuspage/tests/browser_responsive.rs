//! 화면들을 여러 폭의 Chrome 으로 열어 격자·넘침·대비·움직임(반응형), 왼쪽 선과 칸 맞춤(정렬)을 잰다.
//!
//! 페이지는 Rust 화면이 그린다. 가짜 API 는 보드 시험의 고정 값이고, 그 가운데 `board_2.rs` 에만 있는 것(`daily_routes`,
//! `weather`, 루틴 설정)은 시험 파일끼리 나눠 쓸 수 없어 여기 옮겨 적었다. 실패를 모아 PASS 줄 하나로 낸다.

mod common;

use common::board::*;
use common::board3::inbox_view;
use common::with;
use engram_testkit::browser::{Answer, Asserts, Browser, Page, Req, View};
use engram_testkit::{Checks, Value, json};

// ---- board_2.rs 의 고정 값(daily_routes, weather, 루틴) ----

const DAILY_PATH: &str = "/daily?day=2026-10-29";
const R_DAY: &str = "/routines?from=2026-10-29&to=2026-10-29";
const R_WEEK: &str = "/routines?from=2026-10-26&to=2026-11-01";

fn weather_fields() -> Value {
    json!([{"name": "오전", "label": "오전"}, {"name": "오후", "label": "오후"}, {"name": "밤", "label": "늦은 밤"}])
}

/// `weather(id=50, **props)`.
fn weather(props: Value) -> Value {
    json!({"id": 50, "type": "날씨", "title": format!("날씨 {AT}"), "day": AT, "version": 2, "fields": weather_fields(), "props": props})
}

/// `daily_routes(*daily)`.
fn daily_routes(daily: &[Value]) -> Routes {
    let mut notes: Vec<Value> =
        daily.iter().map(|n| pnote(n["id"].as_i64().unwrap(), n["title"].as_str().unwrap(), json!([n["type"]]), AT)).collect();
    notes.extend(p29()["notes"].as_array().unwrap().iter().cloned());
    let total = notes.len();
    board().set(DAY_PATH, with(&p29(), json!({"notes": notes, "notes_total": total}))).set(DAILY_PATH, json!(daily))
}

fn day_routines() -> Value {
    routines(
        AT,
        AT,
        vec![
            routine("r1", "피아노", json!(["free"]), "active"),
            routine("r2", "산책", json!(["due"]), "active"),
            routine("r3", "줄넘기", json!(["none"]), "paused"),
        ],
    )
}

fn week_routines() -> Value {
    routines(
        "2026-10-26",
        "2026-11-01",
        vec![
            routine("r1", "피아노", json!(["done", "free", "missed", "free", "due", "free", "free"]), "active"),
            routine("r2", "산책", json!(["done", "missed", "done", "due", "due", "due", "due"]), "active"),
            routine("r3", "줄넘기", json!(["none", "done", "none", "none", "none", "none", "none"]), "paused"),
        ],
    )
}

/// `setting(key, label, days, since, state="active")`.
fn setting(key: &str, label: &str, days: Value, since: &str, state: &str) -> Value {
    json!({"key": key, "label": label, "days": days, "state": state, "since": since, "cells": ["none"]})
}

fn settings() -> Value {
    json!({"today": AT, "from": AT, "to": AT, "version": 7,
           "routines": [setting("r1", "피아노", json!([1, 5]), "2026-10-15", "active"), setting("r2", "산책", json!([1, 2, 3, 4, 5, 6, 7]), "2026-09-14", "active"),
                        setting("r3", "줄넘기", json!([]), "2026-10-22", "paused"), setting("r4", "걷기", json!([]), "2026-10-20", "ended")]})
}

// ---- 이 시험만 쓰는 고정 값 ----

const OCT_GRID: &str = "/period?from=2026-09-28&to=2026-11-08";
const NOV_GRID: &str = "/period?from=2026-10-26&to=2026-12-06";

fn cal_events() -> Value {
    json!([{"id": 90, "title": "치과", "day": AT, "starts_at": "15:00:00", "ends_at": null},
           {"id": 91, "title": "종일 휴가", "day": AT, "starts_at": null, "ends_at": null}])
}

/// `{경로: HTML}` 을 차례대로.
type Docs = serde_json::Map<String, Value>;

/// `test_three_viewports` 가 node 에 넘기던 pages.json.
fn three_viewports_docs() -> Docs {
    let routes = daily_routes(&[weather(json!({"오전": "맑음"}))])
        .set(R_DAY, day_routines())
        .set(R_WEEK, week_routines())
        .set(R_MONTH, month_routines())
        .set("/routines", settings())
        .set(OCT_GRID, period("2026-09-28", Some("2026-11-08"), None, json!({"events": cal_events()})))
        .set(NOV_GRID, period("2026-10-26", Some("2026-12-06"), None, json!({})))
        .set("/period?from=2026-11-01&to=2026-12-12", period("2026-11-01", Some("2026-12-12"), None, json!({})))
        .set("/period?from=2026-10-29&to=2026-12-09", period("2026-10-29", Some("2026-12-09"), None, json!({"events": cal_events()})));
    // 시계를 AT 로 맞추니 `/tasks` 가 읽는 오늘 하루도 AT 다
    let today = routes.body(&today_api());
    let w = Web::start(routes.set(format!("/day?date={AT}"), today));
    w.clock(Some(&format!("{AT}T12:00:00+09:00")));
    let paths = [
        "/",
        "/?view=week",
        "/?view=month",
        "/tasks",
        "/inbox",
        "/projects",
        "/routines",
        "/events",
        "/events?m=2026-11",
        "/events?m=2026-11&d=2026-10-26",
    ];
    paths
        .iter()
        .map(|p| {
            let (code, body) = w.get(p);
            assert_eq!(code, 200, "{p}");
            (p.to_string(), Value::String(body))
        })
        .collect()
}

/// `test_every_screen_lines_up` 가 node 에 넘기던 align.json.
fn lines_up_docs() -> Docs {
    let long_name = "아주 긴 프로젝트 이름이 붙은 할 일이라서 좁은 화면에서는 프로젝트 딱지가 다음 줄로 내려가요";
    let todo = json!([
        item(7, long_name, json!({"project": "리본 스튜디오 프로토타입 테스트"})),
        item(8, "다른 일", json!({"project": "가계 부"}))
    ]);
    let wrapped = json!([
        with(&ptask(60, "둘째 줄에 글자가 조금 남고 그 뒤에 딱지가 붙는 할 일", DAY27, json!({})), json!({"project": "가계 부"})),
        with(
            &ptask(61, "딱지가 길어서 글자 뒤에는 못 붙고 줄을 바꿔서 새로 시작하는 할 일", DAY27, json!({})),
            json!({"project": "리본 스튜디오 프로토타입 테스트 아주 긴 이름"})
        ),
        // 남은 일은 묶음 제목 아래에 서서 딱지가 없다. 딱지는 끝낸 일 줄에 남으니 같은 두 모양을 끝낸 일로도 둔다
        with(
            &ptask(
                62,
                "둘째 줄에 글자가 조금 남고 그 뒤에 딱지가 붙는 끝낸 일",
                DAY27,
                json!({"status": "done", "done_at": "2026-10-27T21:05:00+09:00"})
            ),
            json!({"project": "가계 부"})
        ),
        with(
            &ptask(
                63,
                "딱지가 길어서 글자 뒤에는 못 붙고 줄을 바꿔서 새로 시작하는 끝낸 일",
                DAY27,
                json!({"status": "done", "done_at": "2026-10-27T21:06:00+09:00"})
            ),
            json!({"project": "리본 스튜디오 프로토타입 테스트 아주 긴 이름"})
        )
    ]);
    let base = board();
    let item42 = with(&base.body("/item?id=42"), json!({"body": "- [ ] 체크 칸\n- [x] 끝낸 칸"}));
    let routes = base
        .set(INBOX_API, inbox_view(&now_day()))
        .set("/routines", settings())
        .set(R_DAY, day_routines())
        .set(R_WEEK, week_routines())
        .set(R_MONTH, month_routines())
        .set("/project?id=2", with(&project(), json!({"todo": todo})))
        .set(P27_PATH, with(&p27(), json!({"tasks": wrapped})))
        .set("/item?id=42", item42)
        .set("/projects?subkind=area", json!([sub(13, "아버지", "area"), sub(14, "개인 건강", "area")]));
    let w = Web::start(routes);
    let views = view_pages();
    let mut paths: Vec<String> =
        ["/", "/inbox", "/tasks", "/events", "/notes", "/projects", "/bots", "/routines"].map(String::from).to_vec();
    paths.push(format!("/search?q={WORD}"));
    paths.extend(["/project/2", "/item/42", "/status"].map(String::from));
    paths.extend(views[..2].iter().cloned());
    paths.push(format!("/?at={DAY27}"));
    paths
        .into_iter()
        .map(|p| {
            let body = w.body(&p);
            assert!(body.contains("<main"), "{p}");
            (p, Value::String(body))
        })
        .collect()
}

/// 문서 요청이고 고정 값에 있으면 그 HTML, 나머지는 막는다(`route.abort()`).
fn serve<'b>(b: &'b mut Browser, docs: &'b Docs, view: View, get_only: bool) -> Page<'b> {
    b.page(view, move |r: &Req| match docs.get(r.path()) {
        _ if get_only && (r.pathname() == "/seen" || r.method != "GET") => Answer::Abort,
        Some(html) if r.navigation => Answer::html(html.as_str().unwrap(), ""),
        _ => Answer::Abort,
    })
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

/// 보이는 글자와 그 뒤 바탕의 대비. WCAG AA(글자 4.5:1, 큰 글자 3:1)에 못 미치는 것을 돌려준다.
/// 흐리게 한 줄(opacity)과 색을 섞은 바탕(color-mix)까지 합쳐서 잰다.
const LOW_CONTRAST: &str = r##"(() => {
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

const METRICS: &str = r#"(() => {
  const daily = document.querySelector('.grid.daily');
  return {
    main: document.querySelector('main').getBoundingClientRect().width,
    sidebar: document.querySelector('nav').getBoundingClientRect().width,
    scrollWidth: document.documentElement.scrollWidth,
    dailyWidth: daily ? daily.getBoundingClientRect().width : null,
    columns: daily ? new Set([...daily.children].map(child => Math.round(child.getBoundingClientRect().left))).size : null,
    dailyCards: daily ? [...daily.querySelectorAll(':scope > .card, :scope > .side')].map(card => ({
      kind: card.className, left: card.getBoundingClientRect().left,
      width: card.getBoundingClientRect().width,
    })) : [],
  };
})()"#;

const HABITS: &str = "[...document.querySelectorAll('.habits')].filter(t => t.getBoundingClientRect().height > 0)
  .map(t => Math.round([...t.rows[0].cells].at(-1).getBoundingClientRect().width))";

const WEEK_TAG: &str = "(() => {
  const row = document.querySelector('.week .day li[data-id]');
  const chip = document.createElement('span');
  chip.className = 'pj';
  chip.textContent = '리본 스튜디오 프로토타입 테스트 아주 긴 프로젝트 이름';
  row.querySelector('span').append(chip);
  return chip.getBoundingClientRect().right - row.closest('.day').getBoundingClientRect().right;
})()";

/// 넓은 주간에서 가장 높은 칸과 가장 낮은 칸의 높이 차이. 0 이면 모든 칸이 가장 긴 날에 맞춰 늘어난 것이다.
const WEEK_SPREAD: &str = "(() => {
  const hs = [...document.querySelectorAll('.week .day')].map(d => d.getBoundingClientRect().height);
  return Math.max(...hs) - Math.min(...hs);
})()";

const TABLET: &str = r#"(() => {
  const shown = el => el.getBoundingClientRect().height > 0 && getComputedStyle(el).visibility !== 'hidden';
  const bot = document.querySelector('.card.bot h2');
  let titleLines = null;
  if (bot) {
    bot.querySelector('.c').textContent = '오늘 502 | 내가 시킴 264';
    const range = document.createRange();
    range.selectNode([...bot.childNodes].find(n => n.nodeType === 3 && n.textContent.trim()));
    titleLines = new Set([...range.getClientRects()].map(r => Math.round(r.top))).size;
  }
  return {
    scroll: document.documentElement.scrollWidth,
    main: document.querySelector('main').getBoundingClientRect().width,
    tabs: getComputedStyle(document.querySelector('.tabs')).display,
    small: [...document.querySelectorAll('nav a, .tabs > a, .tabs summary')].filter(shown).map(a => a.getBoundingClientRect().height).filter(h => h < 44).length,
    columns: new Set([...document.querySelectorAll('.grid.daily > *')].map(c => Math.round(c.getBoundingClientRect().left))).size,
    right: Math.min(...[...document.querySelectorAll('.grid.daily > .side')].map(c => c.getBoundingClientRect().width), Infinity),
    titleLines,
  };
})()"#;

const MOVED: &str = "addEventListener('pagereveal', async e => {
  const moved = e.viewTransition;
  if (moved) await moved.ready;
  window.__moved = moved ? document.getAnimations().map(a => a.effect.pseudoElement) : [];
})";

/// 대시보드 세 칸(2026-12-15): 2560px 는 할 일 | 일정·루틴 | 봇이 한 일·변경 기록 세 칸이고 오른쪽 끝까지 쓴다. 1440px 는 두 칸 그대로다.
const THREE: &str = r#"(() => { const g = document.querySelector('.grid.daily'), box = e => e.getBoundingClientRect(), kids = [...g.children].filter(e => box(e).height > 0);
  const lefts = [...new Set(kids.map(e => Math.round(box(e).left)))].sort((a, b) => a - b), third = g.querySelector(':scope > .third');
  const hit = (a, b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
  return {over: document.documentElement.scrollWidth - innerWidth, columns: lefts.length, gap: innerWidth - Math.max(...kids.map(e => box(e).right)),
    overlap: kids.some((a, i) => kids.slice(i + 1).some(b => hit(box(a), box(b)))),
    third: third ? [...third.children].map(e => e.querySelector('.card, h2, summary')?.textContent.trim().slice(0, 5) ?? e.className) : null,
    sideBot: !!g.querySelector(':scope > .side > [data-order="bot"]'), drag: third ? third.querySelectorAll('[data-order]').length : null}; })()"#;

#[test]
fn dashboard_uses_three_columns_on_very_wide_screens() {
    let docs = three_viewports_docs();
    let mut b = common::browser();
    let mut c = Checks::new("browser_responsive.rs(three_columns)");
    for width in [2560u32, 1440, 390] {
        let view = if width == 390 { View::new(width, 844).phone() } else { View::new(width, 1000) };
        let mut page = serve(&mut b, &docs, view, true);
        page.goto("http://engram.test/");
        page.wait_shown(".grid.daily");
        let got = page.eval(THREE);
        let mut a = Asserts::default();
        a.eq((got["over"].clone(), got["overlap"].clone()), (json!(0), json!(false)), format!("가로 넘침과 칸 겹침 없음 {got}"));
        if width >= 1800 {
            a.eq(
                (got["columns"].clone(), got["sideBot"].clone(), got["drag"].clone()),
                (json!(3), json!(false), json!(0)),
                format!("세 칸, 봇 카드는 셋째 칸 {got}"),
            );
            a.eq(got["third"].as_array().map(Vec::len), Some(2), format!("셋째 칸에 봇이 한 일과 변경 기록 {got}"));
            a.ok(n(&got["gap"]) < f64::from(width) * 0.15, format!("오른쪽 빈 곳이 화면의 15% 아래 {got}"));
            // 쓰던 칸을 둔 채 창을 1800px 아래로 줄이면 화면을 새로 받지 않고 두 카드만 제자리로 돌아간다
            let keys = "[...document.querySelectorAll('.grid.daily > .side > [data-order]')].map(e => e.dataset.order)";
            page.eval("document.querySelector('main input[type=text], main textarea').value = '쓰던 글'");
            page.call(
                "Emulation.setDeviceMetricsOverride",
                json!({"width": 1440, "height": 1000, "deviceScaleFactor": 1, "mobile": false}),
            );
            page.wait_for("!document.querySelector('.grid.daily > .third')");
            let back = page.eval(THREE);
            a.eq(
                (back["columns"].clone(), back["sideBot"].clone(), back["overlap"].clone()),
                (json!(2), json!(true), json!(false)),
                format!("두 칸으로 {back}"),
            );
            a.eq(page.eval("document.querySelector('main input[type=text], main textarea').value"), json!("쓰던 글"), "쓰던 글은 그대로");
            a.eq(
                page.eval("document.querySelector('.grid.daily').lastElementChild.matches('.card.changes')"),
                json!(true),
                "변경 기록은 맨 뒤 제자리",
            );
            let now = page.eval(keys);
            page.goto("http://engram.test/");
            page.wait_shown(".grid.daily");
            a.eq(now, page.eval(keys), "봇 카드는 오른쪽 칸의 원래 순서로");
        } else {
            a.eq(
                (got["columns"].clone(), got["third"].clone()),
                (json!(if width == 390 { 1 } else { 2 }), Value::Null),
                format!("좁으면 그대로 {got}"),
            );
        }
        drop(page);
        a.check(&mut c, format!("대시보드 {width}px"));
    }
}

#[test]
fn responsive_render_test_three_viewports() {
    let docs = three_viewports_docs();
    let mut b = common::browser();
    let mut c = Checks::new("browser_responsive.rs(three_viewports)");
    let mut failures: Vec<String> = Vec::new();
    let mut rows: Vec<(u32, String, Value)> = Vec::new();
    for (width, height) in [(390u32, 844u32), (1280, 800), (1680, 1000)] {
        let w = f64::from(width);
        let mut page = serve(&mut b, &docs, View::new(width, height), true);
        for route in docs.keys() {
            page.goto(&format!("http://engram.test{route}"));
            page.eval("document.fonts.ready.then(() => true)");
            let m = page.eval(METRICS);
            rows.push((width, route.clone(), m.clone()));
            if n(&m["scrollWidth"]) > w {
                failures.push(format!("{width} {route}: scrollWidth {}", m["scrollWidth"]));
            }
            if route == "/" && m["columns"] != if width == 390 { 1 } else { 2 } {
                failures.push(format!("{width} daily columns {}", m["columns"]));
            }
            let cards = m["dailyCards"].as_array().cloned().unwrap_or_default();
            if route == "/" && width == 390 {
                let widths: Vec<f64> = cards.iter().map(|c| n(&c["width"])).collect();
                let (hi, lo) =
                    (widths.iter().cloned().fold(f64::NEG_INFINITY, f64::max), widths.iter().cloned().fold(f64::INFINITY, f64::min));
                if widths.is_empty() || hi - lo > 1.0 {
                    failures.push("390 daily cards must have equal widths within 1px".into());
                }
                if !widths.iter().all(|cw| *cw >= n(&m["dailyWidth"]) * 0.98) {
                    failures.push("390 daily cards must fill at least 98% of the daily grid width".into());
                }
            }
            if route == "/" && width >= 1280 {
                let find = |k: &str| cards.iter().find(|c| c["kind"].as_str().unwrap_or("").contains(k));
                match (find("task"), find("side")) {
                    (Some(task), Some(side)) if n(&task["left"]) < n(&side["left"]) => {}
                    _ => failures.push("daily task card must stay left of the side column (events, routines, fields, bots)".into()),
                }
            }
            if width >= 1280 && n(&m["main"]) < (w - n(&m["sidebar"])) * 0.9 {
                failures.push(format!("{width} {route}: main {}", m["main"]));
            }
            if route == "/?view=month" {
                let habits: Vec<f64> = page.eval(HABITS).as_array().unwrap().iter().map(n).collect();
                if habits.len() != if width >= 1500 { 1 } else { 2 } {
                    failures.push(format!("{width} month: {} routine tables", habits.len()));
                }
                let least = habits.iter().cloned().fold(f64::INFINITY, f64::min);
                if least < 17.0 {
                    failures.push(format!("{width} month: day column {least}px"));
                }
                if width >= 1500 && habits.first().is_some_and(|h| *h < 20.0) {
                    failures.push(format!("{width} month: day column {}px on a wide screen", habits[0]));
                }
            }
            if route == "/?view=week" && width >= 1280 {
                let over = n(&page.eval(WEEK_TAG));
                if over > 1.0 {
                    failures.push(format!("{width} week: project tag {}px past its day card", over.round()));
                }
                // 2026-11-09 운영: 노트 77개인 날 하나 때문에 일곱 칸이 모두 13,000px 로 늘었다
                if n(&page.eval(WEEK_SPREAD)) < 1.0 {
                    failures.push(format!("{width} week: every day card stretches to the tallest"));
                }
            }
        }
    }
    // 아이패드 세로(768, 820), 12.9인치 세로, 에어 가로. 1199px 이하는 아래 탭 막대를 쓴다
    for width in [768u32, 820, 1024, 1180] {
        let w = f64::from(width);
        let view = View { reduced_motion: "reduce", ..View::new(width, 1180).phone() };
        let mut page = serve(&mut b, &docs, view, true);
        for route in docs.keys() {
            page.goto(&format!("http://engram.test{route}"));
            let t = page.eval(TABLET);
            if n(&t["scroll"]) > w {
                failures.push(format!("tablet {width} {route}: scrollWidth {}", t["scroll"]));
            }
            if t["small"] != 0 {
                failures.push(format!("tablet {width} {route}: {} menu links under 44px", t["small"]));
            }
            if (t["tabs"] == "none") != (width >= 1200) {
                failures.push(format!("tablet {width} {route}: tabs {}", t["tabs"]));
            }
            if width < 1200 && n(&t["main"]) < w * 0.9 {
                failures.push(format!("tablet {width} {route}: main {}", t["main"]));
            }
            if route == "/" {
                if t["titleLines"] != 1 {
                    failures.push(format!("tablet {width}: bot title on {} lines", t["titleLines"]));
                }
                if t["columns"] != 2 {
                    failures.push(format!("tablet {width}: daily columns {}", t["columns"]));
                }
                // Infinity 는 JSON 으로 null 이 된다. JS 에서 Infinity < 240 은 거짓이다
                if t["right"].as_f64().is_some_and(|r| r < 240.0) {
                    failures.push(format!("tablet {width}: right column {}px", n(&t["right"]).round()));
                }
            }
        }
    }
    for scheme in ["light", "dark"] {
        for (width, height) in [(390u32, 844u32), (1280, 800)] {
            let mut page = serve(&mut b, &docs, View { color_scheme: scheme, ..View::new(width, height) }, true);
            for route in docs.keys() {
                page.goto(&format!("http://engram.test{route}"));
                for bad in page.eval(LOW_CONTRAST).as_array().unwrap() {
                    failures.push(format!("{scheme} {width} {route}: {}", bad.as_str().unwrap()));
                }
            }
        }
    }
    for (motion, want) in [("no-preference", true), ("reduce", false)] {
        let mut page = serve(&mut b, &docs, View { reduced_motion: motion, ..View::new(1280, 800) }, true);
        page.init_script(MOVED);
        page.goto("http://engram.test/");
        page.click(r#"nav a[href="/tasks"]"#);
        page.wait_for("location.pathname === '/tasks' && window.__moved");
        let seen = page.eval("window.__moved");
        for part in ["::view-transition-new(page)", "::view-transition-group(nav-on)"] {
            if seen.as_array().unwrap().iter().any(|p| p == part) != want {
                failures.push(format!("motion {motion}: {part} {}", if want { "missing" } else { "still runs" }));
            }
        }
    }
    let wide: Vec<&Value> = rows.iter().filter(|r| r.0 == 1280).map(|r| &r.2).collect();
    if (n(&wide[0]["main"]) - n(&wide[1]["main"])).abs() > 2.0 {
        failures.push("daily/week main widths differ by more than 2px".into());
    }
    println!("{failures:#?}");
    c.check_d(format!("{} page/viewport layouts", rows.len()), failures.is_empty(), failures.join("\n"));
}

/// 화면 하나의 어긋남을 찾는다. 카드 안의 왼쪽 선, 이름표 칸, 입력 칸, 폼 폭을 잰다.
const MISALIGNED: &str = r##"(() => {
  const bad = [];
  const shown = el => {
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden';
  };
  const css = (el, p) => parseFloat(getComputedStyle(el)[p]) || 0;
  const near = (a, b) => Math.abs(a - b) <= 1;
  const token = name => parseFloat(getComputedStyle(document.documentElement).getPropertyValue(name));   // 넓은 화면은 32·36px, 좁은 화면과 터치는 44px
  const name = el => `${el.tagName.toLowerCase()}.${String(el.className).split(' ')[0]}`;

  const ed = document.querySelector('#editor');
  const list = document.querySelector('ul.log');
  if (ed && list) {   // 고치는 칸은 줄을 눌러야 열리므로 틀을 찍어서 잰다
    const li = document.createElement('li');
    li.className = 'ed';
    li.append(ed.content.cloneNode(true));
    list.append(li);
    li.querySelector('fieldset').disabled = false;
    const areas = li.querySelector('.areas');
    areas.hidden = false;
    if (li.querySelectorAll('.fld').length < 5) bad.push('editor rows have no name column');
    for (const n of ['아버지', '건강']) {
      const b = document.createElement('button');
      b.textContent = n;
      b.className = 'area';
      areas.append(' ', b);
    }
  }

  for (const card of document.querySelectorAll('main .card')) {
    if (!shown(card)) continue;
    const inner = card.getBoundingClientRect().left + css(card, 'borderLeftWidth') + css(card, 'paddingLeft');
    const left = (el, x) => { if (shown(el) && !near(x, inner)) bad.push(`${name(el)} ${Math.round(x - inner)}px off the left line`); };
    for (const el of card.querySelectorAll(':scope > h2, form.add input, form.evadd input, form.pnew input, form.routine input, form.note textarea, form.log textarea')) left(el, el.getBoundingClientRect().left);
    for (const el of card.querySelectorAll('details > summary')) left(el, el.getBoundingClientRect().left);
    for (const el of card.querySelectorAll('ul.log li:not(.ed)')) {
      const tick = el.querySelector(':scope > button.tick'), glyph = el.querySelector(':scope > .g');
      if (tick) {
        left(tick, tick.getBoundingClientRect().left + css(tick, 'paddingLeft'));
        // 표시는 ::before 라 자리를 잴 수 없다. 계산값 이름은 Chrome 판마다 달라(158 은 flex-start 를 flow-start 로 준다) 시작 쪽 정렬이면 받는다
        if (!/(^|-)start$/.test(getComputedStyle(tick).justifyContent)) bad.push('tick glyph is centred, not on the left line');
        if (tick.getBoundingClientRect().width < token('--ctl')) bad.push(`tick is under ${token('--ctl')}px wide`);
      }
      else if (glyph && glyph.textContent.trim()) {
        const range = document.createRange();
        range.selectNodeContents(glyph);
        left(glyph, range.getBoundingClientRect().left);
      } else {
        const title = [...el.children].find(c => c.textContent.trim());
        if (title) left(title, title.getBoundingClientRect().left);
      }
    }
    const title = card.querySelector('ul.log li:has(> button.tick) > span'), fold = card.querySelector('details > summary');
    if (title && fold && !fold.closest('.changes')) {
      const range = document.createRange();
      range.selectNodeContents(fold);
      const text = [...range.getClientRects()].at(-1).left;
      if (shown(title) && shown(fold) && !near(text, title.getBoundingClientRect().left)) bad.push(`folded heading ${Math.round(text - title.getBoundingClientRect().left)}px off the titles`);
    }
    for (const el of card.querySelectorAll('table:not(.habits) tr > :first-child')) left(el, el.getBoundingClientRect().left + css(el, 'paddingLeft'));
    const first = card.firstElementChild;
    if (first.matches('form.routine')) {
      const input = first.querySelector('input');
      const top = card.getBoundingClientRect().top + css(card, 'borderTopWidth') + css(card, 'paddingTop');
      if (!near(input.getBoundingClientRect().top, top)) bad.push(`routine card top ${Math.round(input.getBoundingClientRect().top - top)}px`);
    }
  }

  if (location.pathname.startsWith('/project/') && !document.querySelector('main .kv')) bad.push('project facts have no name column');

  const fields = [];
  const take = (el, from) => { if (shown(el)) fields.push([name(el), Math.round(el.getBoundingClientRect().left - from.getBoundingClientRect().left)]); };
  for (const row of document.querySelectorAll('main form.fill label')) take(row.querySelector('input'), row);
  for (const row of [...document.querySelectorAll('main :is(form.pedit,form.iedit) label')].filter(shown)) take([...row.querySelectorAll('input,select,textarea,.val')].find(shown), row);   // 숨겨 둔 제목 줄(label.ttl)은 줄맞춤 대상이 아니다
  for (const row of document.querySelectorAll('main .editor .fld')) take(row.lastElementChild, row);
  for (const row of document.querySelectorAll('main .areas')) { const b = row.querySelector('button'); if (b) take(b, row); }
  for (const row of document.querySelectorAll('main .kv p')) {
    const range = document.createRange();
    range.selectNodeContents(row);
    range.setStartAfter(row.querySelector('.m'));
    const box = range.getBoundingClientRect();
    if (shown(row)) fields.push(['kv', Math.round(box.left - 12 - row.getBoundingClientRect().left)]);   // 글자는 칸 안쪽 여백만큼 들어가 값 글자와 맞는다
  }
  const names = [...document.querySelectorAll('main :is(.editor .fld>.m,.areas>.m,.kv p>.m:first-child,form.fill label,form.pedit label,form.iedit label)')].filter(shown).map(e => getComputedStyle(e).fontSize);
  if (new Set(names).size > 1) bad.push(`field names in ${[...new Set(names)].join(' and ')}`);
  for (const [what, x] of fields) if (Math.abs(x - fields[0][1]) > 5) bad.push(`${what} field starts at ${x}, not ${fields[0][1]}`);

  for (const el of document.querySelectorAll('main :is(input:not([type=hidden],[type=checkbox]),select)')) {
    if (!shown(el)) continue;
    const h = el.getBoundingClientRect().height;
    if (Math.abs(h - token('--ctl-l')) > .5) bad.push(`${name(el)}[${el.name}] height ${h}`);
    if (!el.matches('select') && !near(css(el, 'paddingLeft'), 11.2)) bad.push(`${name(el)}[${el.name}] text starts ${css(el, 'paddingLeft')}px in`);
  }

  const edit = [...document.querySelectorAll('main form.iedit label')].find(shown), card = edit?.closest('.card');
  if (edit && card) {
    const inner = card.getBoundingClientRect().right - css(card, 'borderRightWidth') - css(card, 'paddingRight');
    if (!near(edit.getBoundingClientRect().right, inner)) bad.push(`form.iedit row ends ${Math.round(inner - edit.getBoundingClientRect().right)}px short of the card`);
  }

  const tags = {alone: 0, after: 0};
  for (const chip of document.querySelectorAll('main ul.log .pj')) {
    const row = chip.parentElement, text = [...row.childNodes].find(n => n.nodeType === 3 && n.textContent.trim());
    if (!shown(chip) || !text) continue;
    const range = document.createRange();
    range.selectNode(text);
    const last = [...range.getClientRects()].filter(r => r.width > 1).at(-1), box = chip.getBoundingClientRect();
    if (box.top < last.bottom - 2) tags.after++;   // 글자 뒤에 이어진 딱지는 줄 맨 앞이 아니다
    else {
      tags.alone++;
      if (!near(box.left, row.getBoundingClientRect().left)) bad.push(`wrapped project tag ${Math.round(box.left - row.getBoundingClientRect().left)}px right of its title`);
    }
  }

  const area = [...document.querySelectorAll('main .areas button')].filter(shown).map(b => getComputedStyle(b).fontSize);
  if (new Set(area).size > 1) bad.push(`area buttons in ${[...new Set(area)].join(' and ')}`);

  for (const el of document.querySelectorAll('main .md input[type=checkbox]')) if (el.getBoundingClientRect().width > 24) bad.push('note checkbox grew like an input');

  const acts = [...document.querySelectorAll('main .editor .acts button')].filter(e => shown(e) && !e.closest('.day')).map(e => Math.round(e.getBoundingClientRect().top));
  if (new Set(acts).size > 1) bad.push(`editor buttons on ${new Set(acts).size} rows`);

  const pnew = document.querySelector('form.pnew');
  if (pnew) {
    const edge = [...pnew.querySelectorAll('input,button')].map(e => Math.round(e.getBoundingClientRect().right));
    if (Math.abs(Math.max(...edge) - Math.min(...edge)) > 1 && innerWidth <= 700) bad.push(`form.pnew right edges ${edge}`);
  }
  return {bad, tags};
})()"##;

#[test]
fn responsive_render_test_every_screen_lines_up() {
    let docs = lines_up_docs();
    let mut b = common::browser();
    let mut c = Checks::new("browser_responsive.rs(lines_up)");
    let mut failures: Vec<String> = Vec::new();
    let (mut alone, mut after) = (0, 0);
    for (width, height) in [(375u32, 812u32), (1280, 800), (1920, 1080)] {
        let mut page = serve(&mut b, &docs, View::new(width, height), false);
        for path in docs.keys() {
            page.goto(&format!("http://engram.test{path}"));
            page.eval("(() => { for (const d of document.querySelectorAll('main details')) d.open = true; return document.fonts.ready.then(() => true); })()");
            let r = page.eval(MISALIGNED);
            for line in r["bad"].as_array().unwrap() {
                let f = format!("{width} {path}: {}", line.as_str().unwrap());
                if !failures.contains(&f) {
                    failures.push(f);
                }
            }
            if width == 375 {
                alone += r["tags"]["alone"].as_i64().unwrap();
                after += r["tags"]["after"].as_i64().unwrap();
            }
        }
    }
    let mut a = Asserts::default();
    a.eq(failures, vec![], "failures");
    a.ok(alone != 0 && after != 0, format!("항목에 줄 앞 딱지와 글자 뒤 딱지가 둘 다 있어야 한다 {{\"alone\":{alone},\"after\":{after}}}"));
    a.check(&mut c, format!("{} pages lined up at 3 widths", docs.len()));
}
