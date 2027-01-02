//! 보드 화면 시험의 둘째 묶음(board-2). `Order`, `Daily`, `Modules`, `Opens`, `Seen`,
//! `Inbox`, `Routines`. 가짜 API 를 두고 화면(실행 파일)을 띄워 HTTP 로 보거나, 화면 함수를 `--calls` 로 부른다.
//!
//! 공용 고정 값과 화면 띄우기는 `common/board.rs`. 이 묶음만 쓰는 고정 값은 여기 둔다.
//! 시험 이름은 `<묶음>_<시험 이름>` 이다.
//!
//! 루틴 표시 표(`MARKS`)는 상수라 바꿔 끼워 보는 시험이 없다. 기본 표로 그린 표시는
//! `routines_test_unchanged_marks_draw_like_python` 이 본다.

mod common;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::board::*;
use common::{Calls, escape, inlined, split_own, with};
use engram_testkit::time::Dt;
use engram_testkit::{Tmp, Value, json};

// ======== 글 자르기(`re` 자리) ========

/// `re.search(r"<style>(.*)</style>", body, re.S)[1]`. 처음 `<style>` 부터 마지막 `</style>` 까지.
/// 페이지가 해시 주소로 싣는 CSS 를 그 자리에 넣은 뒤(`inlined`) 자른다.
fn css_of(body: &str) -> String {
    let body = inlined(body);
    let i = body.find("<style>").unwrap() + "<style>".len();
    body[i..body.rfind("</style>").unwrap()].to_owned()
}

/// `re.search(sel + r"\{([^}]*)\}", css)[1]`. `sel` 은 정규식이 아닌 글 그대로다.
#[track_caller]
fn rule<'a>(css: &'a str, sel: &str) -> &'a str {
    between(css, &format!("{sel}{{"), "}").unwrap_or_else(|| panic!("규칙이 없음: {sel}"))
}

/// `re.search(r"<script>(.*?)</script>", body, re.S)[1]`.
fn script_of(body: &str) -> String {
    between(&inlined(body), "<script>", "</script>").unwrap().to_owned()
}

fn nav_of(body: &str) -> &str {
    body.split(r#"<main id="main">"#).next().unwrap()
}

/// `re.findall(prefix + r"(\d+)" + suffix, s)`.
fn ids_with(s: &str, prefix: &str, suffix: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, _) in s.match_indices(prefix) {
        let rest = &s[i + prefix.len()..];
        let n = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if n > 0 && rest[n..].starts_with(suffix) {
            out.push(rest[..n].to_owned());
        }
    }
    out
}

/// `re.search(r"<[^>]*\s(?:on[a-z]+|style)\s*=|javascript:", body, re.I)`. `style` 이 거짓이면 `on…=` 만 본다.
fn inline_code(body: &str, style: bool) -> bool {
    let low = body.to_lowercase();
    if low.contains("javascript:") {
        return true;
    }
    low.match_indices('<').any(|(i, _)| {
        let tag = &low[i + 1..];
        let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
        tag.char_indices().any(|(k, c)| {
            if !c.is_whitespace() {
                return false;
            }
            let rest = &tag[k + c.len_utf8()..];
            let after = if let Some(r) = rest.strip_prefix("on") {
                let n = r.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(r.len());
                if n == 0 {
                    return false;
                }
                &r[n..]
            } else if style && rest.starts_with("style") {
                &rest["style".len()..]
            } else {
                return false;
            };
            after.trim_start().starts_with('=')
        })
    })
}

/// `[c for c in s if c in steer]`. U+202A~202E, U+2066~2069.
fn steer() -> String {
    (0x202A..=0x202E).chain(0x2066..=0x2069).map(|n| char::from_u32(n).unwrap()).collect()
}

fn steered(s: &str) -> Vec<char> {
    let st = steer();
    s.chars().filter(|c| st.contains(*c)).collect()
}

/// `json.dumps(list(v), ensure_ascii=False)`. 쉼표 뒤에 빈칸을 둔다.
fn py_list(v: &[&str]) -> String {
    format!("[{}]", v.iter().map(|s| json!(s).to_string()).collect::<Vec<_>>().join(", "))
}

// ======== 1590~1625줄: 모듈 칸, 그날 칸 ========

fn module_answer() -> Value {
    json!({"as_of": "2026-10-29", "counts": [{"label": "방", "n": 41}, {"label": "미결", "n": 28}],
           "runs": [{"at": "2026-10-29T08:15:00+09:00", "actor": "mybot", "label": "방", "n": 40, "room": "모듈 방"},
                    {"at": "2026-10-29T03:02:11+09:00", "actor": "module-bot", "label": "방", "n": 41, "room": "모듈 방"}],
           "text": "모듈 본문"})
}

fn module_routes() -> Routes {
    board().set("/activity?days=7&per_actor=200&actor=module-bot", json!([]))
}

fn unreachable_tile() -> String {
    tile("tile empty", "/m/digest", "모듈 칸", "-", "연결 안 됨")
}

const DAILY_PATH: &str = "/daily?day=2026-10-29";

fn weather_fields() -> Value {
    json!([{"name": "오전", "label": "오전"}, {"name": "오후", "label": "오후"}, {"name": "밤", "label": "늦은 밤"}])
}

/// `weather(id=50, **props)`.
fn weather(props: Value) -> Value {
    json!({"id": 50, "type": "날씨", "title": format!("날씨 {AT}"), "day": AT, "version": 2, "fields": weather_fields(), "props": props})
}

/// `daily_routes(*daily, notes=None)`.
fn daily_routes(daily: &[Value], notes: Option<Value>) -> Routes {
    let notes = notes.unwrap_or_else(|| {
        let mut v: Vec<Value> =
            daily.iter().map(|n| pnote(n["id"].as_i64().unwrap(), n["title"].as_str().unwrap(), json!([n["type"]]), AT)).collect();
        v.extend(p29()["notes"].as_array().unwrap().iter().cloned());
        Value::Array(v)
    });
    let total = notes.as_array().unwrap().len();
    board().set(DAY_PATH, with(&p29(), json!({"notes": notes, "notes_total": total}))).set(DAILY_PATH, json!(daily))
}

/// `fill_form(typ, *fields, day=AT)`. 칸은 `(name, label, value)`.
fn fill_form(typ: &str, fields: &[(&str, &str, &str)]) -> String {
    let inputs: String = fields
        .iter()
        .map(|(name, label, value)| {
            format!(r#"<label><span>{label}</span><input name="{name}" value="{value}" maxlength="200" enterkeyhint="done" aria-label="{label}"></label>"#)
        })
        .collect();
    format!(
        r#"<section class="card field"><h2>{typ}</h2><form class="fill fields" data-type="{typ}" data-day="{AT}">{inputs}<p class="said" role="status"></p></form></section>"#
    )
}

/// `weather_form(**values)`.
fn weather_form(values: &[(&str, &str)]) -> String {
    let of = |name: &str| values.iter().find(|v| v.0 == name).map_or("", |v| v.1);
    fill_form("날씨", &[("오전", "오전", of("오전")), ("오후", "오후", of("오후")), ("밤", "늦은 밤", of("밤"))])
}

// ======== Order ========

fn dashboard_link() -> String {
    format!(r#"<a href="/" class="">{}대시보드</a>"#, nav_icon("/"))
}

#[test]
fn order_test_menu_follows_the_saved_order() {
    // 끌어 정한 순서는 묶음 안에서만 산다. 묶음(맨 위, 기록, 정리, 운영)의 차례는 그대로다
    let w = Web::start(board().set("/prefs", json!({"nav": ["/notes", "/tasks", "/status", "/"]})));
    let body = w.body("/notes");
    in_order(
        nav_of(&body),
        &[
            &dashboard_link(),
            r#"href="/inbox""#,
            r#"<span class="h">기록</span>"#,
            r#"href="/notes""#,
            r#"href="/tasks""#,
            r#"href="/events""#,
            r#"<span class="h">정리</span>"#,
            r#"href="/projects""#,
            r#"<span class="h">운영</span>"#,
            r#"href="/status""#,
            r#"href="/dev""#,
        ],
    );
}

#[test]
fn order_test_menu_is_grouped_and_has_a_skip_link() {
    let w = Web::start(board());
    let body = w.body("/");
    // 건너뛰기 링크는 문서의 첫 링크이고 본문을 가리킨다
    has(&body, r##"<body class="board"><a class="skip" href="#main">본문으로 건너뛰기</a>"##);
    has(&body, r#"</nav><main id="main">"#);
    let nav = nav_of(&body);
    let up = nav.split(r#"<div class="tabs""#).next().unwrap();
    assert_eq!(up.matches(r#"<span class="h">"#).count(), 3);
    // 폰 「더보기」도 같은 묶음 이름을 단다. 「기록」의 할 일·일정·노트는 탭 막대에 있어도 회고·태그가 남는다
    let more = nav.split(r#"<div class="menu">"#).nth(1).unwrap();
    in_order(
        more,
        &[
            r#"href="/inbox""#,
            r#"<span class="h">기록</span>"#,
            r#"href="/retro""#,
            r#"<span class="h">정리</span>"#,
            r#"<span class="h">운영</span>"#,
        ],
    );
}

#[test]
fn order_test_menu_stays_when_the_order_cannot_be_read() {
    let w = Web::start(board().fail("/prefs", 500, json!({"error": "boom"})));
    let (code, body) = w.get("/notes");
    assert_eq!(code, 200);
    in_order(nav_of(&body), &[&dashboard_link(), r#"href="/tasks""#, r#"href="/status""#]);
}

#[test]
fn order_test_day_cards_follow_the_saved_order() {
    let routes =
        daily_routes(&[weather(json!({"오전": "맑음"}))], None).set("/prefs", json!({"day_cards": ["field:날씨", "routine", "event"]}));
    let w = Web::start(routes);
    let main = w.main(&format!("/?at={AT}"));
    in_order(&main, &[r#"<div data-order="field:날씨">"#, r#"<div data-order="routine">"#, r#"<div data-order="event">"#]);
}

/// 아래 탭 막대의 링크 주소(「더보기」 앞까지)와 「더보기」 안의 링크 주소.
fn tab_bar(body: &str) -> (Vec<String>, Vec<String>) {
    let bar = body.split_once(r#"<div class="tabs""#).unwrap().1.split_once("</details></div>").unwrap().0;
    let (main, more) = bar.split_once("<details").unwrap();
    let hrefs = |s: &str| {
        s.split("<a ").skip(1).map(|x| x.split_once(r#"href=""#).unwrap().1.split('"').next().unwrap().to_owned()).collect::<Vec<_>>()
    };
    (hrefs(main), hrefs(more))
}

#[test]
fn order_test_phone_tabs_follow_the_saved_choice() {
    // 고르지 않았으면 기본 넷
    let w = Web::start(board());
    let (main, more) = tab_bar(&w.body("/"));
    assert_eq!(main, ["/", "/tasks", "/events", "/notes"]);
    assert_eq!(more.last().map(String::as_str), Some("/tabs"), "'더보기' 맨 아래에 '탭 바꾸기'");
    assert!(more.contains(&"/inbox".to_owned()) && !more.contains(&"/tasks".to_owned()));
    // 고른 것 가운데 메뉴에 있는 화면만, 같은 것은 한 번만 쓰고 모자란 자리는 기본 탭으로 채운다
    let w = Web::start(board().set("/prefs", json!({"tabs": ["/inbox", "/no-such", "/notes", "/inbox"]})));
    let body = w.body("/inbox");
    let (main, more) = tab_bar(&body);
    assert_eq!(main, ["/inbox", "/notes", "/", "/tasks"]);
    assert!(more.contains(&"/events".to_owned()) && !more.contains(&"/inbox".to_owned()), "{more:?}");
    has(&body, r#"<a href="/inbox" class="on" aria-current="page">"#);
    // 고르는 화면: 자리마다 지금 탭이 골라져 있고 메뉴의 화면을 모두 고를 수 있다
    let page = w.main("/tabs");
    let picked: Vec<&str> = page.split(r#"" selected>"#).skip(1).map(|x| x.split('<').next().unwrap()).collect();
    assert_eq!(picked.len(), 4, "{page}");
    in_order(
        &page,
        &[
            r#"<form class="tabset fields"><label>탭 1 <select name="tab">"#,
            r#"<option value="/inbox" selected>"#,
            r#"<label>탭 2 "#,
            r#"<option value="/notes" selected>"#,
            r#"<label>탭 3 "#,
            r#"<option value="/" selected>"#,
            r#"<label>탭 4 "#,
            r#"<option value="/tasks" selected>"#,
            r#"<button type="submit" class="pri">저장</button>"#,
        ],
    );
    let (_, more) = tab_bar(&w.body("/tabs"));
    assert_eq!(page.matches(r#"<select name="tab">"#).count(), 4);
    assert_eq!(page.matches("<option ").count(), 4 * (4 + more.len() - 1), "탭 넷과 더보기의 화면 전부('탭 바꾸기' 빼고)");
    has(w.body("/tabs"), r#"<details class="more on">"#);
}

#[test]
fn order_test_new_card_keeps_its_place_after_saved_ones() {
    let mut c = Calls::new();
    assert_eq!(c.ok("pages.in_order", json!([[["a", 1], ["b", 2], ["c", 3]], ["c"], null])), json!([["c", 3], ["a", 1], ["b", 2]]));
    assert_eq!(c.ok("pages.in_order", json!([[["a", 1], ["b", 2]], null, null])), json!([["a", 1], ["b", 2]]));
}

// ======== Daily ========

/// `Daily.day(routes)`. 화면을 띄우고 `/?at=2026-10-29` 의 main.
fn day(routes: Routes) -> (Web, String) {
    let w = Web::start(routes);
    let (code, body) = w.get(&format!("/?at={AT}"));
    assert_eq!(code, 200);
    (w, main_of(&body))
}

fn day_main(routes: Routes) -> String {
    day(routes).1
}

#[test]
fn daily_test_reflection_comes_after_the_daily_fields() {
    let record = json!({"notes": [{"id": 81, "title": format!("회고 {AT}"), "body": "잘 걸었다", "tags": ["회고"], "day": AT}],
                        "changes": [], "changes_total": 0});
    let w = Web::start(daily_routes(&[weather(json!({"오전": "맑음"}))], None).set(format!("/day?date={AT}"), record));
    in_order(&w.main(&format!("/?at={AT}")), &[r#"<form class="fill fields""#, r#"<section class="card note""#]);
}

#[test]
fn daily_test_daily_line_order() {
    let main = day_main(daily_routes(&[weather(json!({"밤": "흐림", "오후": "비", "오전": "맑음"}))], None));
    has(&main, weather_form(&[("오전", "맑음"), ("오후", "비"), ("밤", "흐림")]));
}

#[test]
fn daily_test_daily_line_only_filled() {
    has(day_main(daily_routes(&[weather(json!({"오후": "비"}))], None)), weather_form(&[("오후", "비")]));
}

#[test]
fn daily_test_daily_line_replaces_note_row() {
    let main = day_main(daily_routes(&[weather(json!({"오전": "맑음", "오후": "비"}))], None));
    hasnt(&main, r#"class="card note""#);
    has(&main, weather_form(&[("오전", "맑음"), ("오후", "비")]));
    has(&main, r#"<a class="chip" href="/notes">노트 오늘 3</a>"#);
    for word in ["아침 회고".to_owned(), "회의 메모".to_owned(), format!("날씨 {AT}")] {
        hasnt(&main, word);
    }
    let mut many: Vec<Value> = (0..32).map(|n| pnote(100 + n, &format!("메모 {n}"), json!(["메모"]), AT)).collect();
    many.push(pnote(50, &format!("날씨 {AT}"), json!(["날씨"]), AT));
    let capped = day_main(daily_routes(&[weather(json!({"오전": "맑음"}))], Some(Value::Array(many))));
    has(&capped, r#"<a class="chip" href="/notes">노트 오늘 33</a>"#);
    has(&capped, weather_form(&[("오전", "맑음")]));
    hasnt(&capped, r#"href="/item/100""#);
    hasnt(&capped, "외 ");
}

#[test]
fn daily_test_daily_line_needs_a_listed_note_with_values() {
    let dropped = day_main(daily_routes(&[weather(json!({"오전": "맑음"}))], Some(p29()["notes"].clone())));
    hasnt(&dropped, r#"class="fill fields""#);
    hasnt(&dropped, "맑음");
    let cleared = day_main(daily_routes(&[weather(json!({}))], None));
    has(&cleared, weather_form(&[]));
    hasnt(&cleared, format!("날씨 {AT}"));
}

#[test]
fn daily_test_daily_line_isolates_each_cell() {
    let st = steer();
    let marks = "\u{200f}\u{05e9}\u{0627} 흐림\u{200e}";
    let evil = with(
        &weather(json!({"오전": "x\u{2069}\u{202e}가나다 abc", "오후": "\u{2069}\u{202b}비 123", "밤": format!("{st}{marks}")})),
        json!({"fields": [{"name": "오전", "label": "x\u{2069}\u{202e}오전"}, weather_fields()[1], {"name": "밤", "label": format!("{st}늦은 밤")}]}),
    );
    let main = day_main(daily_routes(&[evil], None));
    has(&main, fill_form("날씨", &[("오전", "x오전", "x가나다 abc"), ("오후", "오후", "비 123"), ("밤", "늦은 밤", marks)]));
    assert_eq!(steered(&main), Vec::<char>::new());
}

#[test]
fn daily_test_daily_line_empty_is_missing_or_blank() {
    has(day_main(daily_routes(&[weather(json!({"오전": 0, "오후": " \t", "밤": null}))], None)), weather_form(&[("오전", "0")]));
    has(day_main(daily_routes(&[weather(json!({"오전": "\u{2069}\u{202e}", "오후": "비"}))], None)), weather_form(&[("오후", "비")]));
    has(
        day_main(daily_routes(&[weather(json!({"오전": "\u{200e}", "오후": "\u{200f} \u{2069}", "밤": "비"}))], None)),
        weather_form(&[("밤", "비")]),
    );
}

#[test]
fn daily_test_type_chip_drops_steering() {
    let st = steer();
    let (rlo, rle, pdf, lro, rli, fsi, pdi) = ("\u{202e}", "\u{202b}", "\u{202c}", "\u{202d}", "\u{2067}", "\u{2068}", "\u{2069}");
    let names: Vec<(String, &str)> = vec![
        (format!("시험{rlo}틀"), "시험틀"),
        (format!("시험{pdi}{rlo}틀"), "시험틀"),
        (format!("시험{pdf}{rlo}틀"), "시험틀"),
        (format!("시험틀{rlo}"), "시험틀"),
        (format!("시험틀{rle}"), "시험틀"),
        (format!("시험틀{rli}"), "시험틀"),
        (format!("시험틀{lro}"), "시험틀"),
        (format!("시험틀{fsi}"), "시험틀"),
        (format!("시험틀{pdi}{rlo}"), "시험틀"),
        (format!("{rlo}시험틀"), "시험틀"),
        (format!("{pdi}{rlo}시험틀"), "시험틀"),
        (format!("시험틀{st}"), "시험틀"),
        ("שלום".to_owned(), "שלום"),
        ("مرحبا".to_owned(), "مرحبا"),
        ("<img src=x onerror=alert(1)>".to_owned(), "&lt;img src=x onerror=alert(1)&gt;"),
    ];
    let fields = [("오전", "오전", "맑음"), ("오후", "오후", "비 123"), ("밤", "늦은 밤", "흐림")];
    for (name, chip) in &names {
        let daily = with(&weather(json!({"오전": "맑음", "오후": "비 123", "밤": "흐림"})), json!({"type": name}));
        let main = day_main(daily_routes(&[daily], None));
        assert!(main.contains(&fill_form(chip, &fields)), "{name:?}\n{main}");
        assert_eq!(steered(&main), Vec::<char>::new(), "{name:?}");
    }
    let tagged = json!([pnote(40, "아침 회고", json!([format!("x{pdi}{rlo}태그")]), AT)]);
    let w = Web::start(board().set(WEEK_PATH, with(&p_week(), json!({"notes": tagged}))));
    let week = w.main(&format!("/?view=week&at={AT}"));
    has(&week, li("note", "–", r#"<a href="/item/40">아침 회고</a>"#, NO_BADGE, r#"<span class="typ">x태그</span>"#, None));
    assert_eq!(steered(&week), Vec::<char>::new());
}

#[test]
fn daily_test_daily_line_escapes() {
    let mut fields = vec![json!({"name": "오전", "label": "<u>오전</u>"})];
    fields.extend(weather_fields().as_array().unwrap()[1..].iter().cloned());
    let evil = with(&weather(json!({"오전": "<b>x</b>"})), json!({"type": "<i>날씨</i>", "fields": fields}));
    let main = day_main(daily_routes(&[evil], None));
    has(
        &main,
        fill_form(
            "&lt;i&gt;날씨&lt;/i&gt;",
            &[("오전", "&lt;u&gt;오전&lt;/u&gt;", "&lt;b&gt;x&lt;/b&gt;"), ("오후", "오후", ""), ("밤", "늦은 밤", "")],
        ),
    );
    for tag in ["<b>", "<i>", "<u>"] {
        hasnt(&main, tag);
    }
}

#[test]
fn daily_test_daily_line_title_full() {
    let long = format!("흐림 {}", "가".repeat(150));
    has(day_main(daily_routes(&[weather(json!({"오전": "맑음", "밤": long}))], None)), weather_form(&[("오전", "맑음"), ("밤", &long)]));
}

#[test]
fn daily_test_daily_read_only_day_view() {
    let w = Web::start(daily_routes(&[weather(json!({"오전": "맑음"}))], None));
    for path in [format!("/?view=week&at={AT}"), format!("/?view=month&at={AT}")] {
        w.clear();
        let main = w.main(&path);
        assert!(!main.contains(r#"class="fill fields""#), "{path}");
        let read: Vec<String> = w.seen().into_iter().filter(|p| p.starts_with("/daily") || p == "/types").collect();
        assert_eq!(read, Vec::<String>::new(), "{path}");
    }
    w.clear();
    has(w.main(&format!("/?at={AT}")), weather_form(&[("오전", "맑음")]));
    let seen = w.seen();
    assert_eq!(seen.iter().filter(|p| p.starts_with("/daily")).collect::<Vec<_>>(), [DAILY_PATH]);
    assert!(seen.iter().any(|p| p == "/types"), "{seen:?}");
}

#[test]
fn daily_test_no_daily_card_unchanged() {
    for routes in [board().set(DAILY_PATH, json!([])), board().fail(DAILY_PATH, 404, json!({"error": "not_found"}))] {
        let (w, main) = day(routes);
        hasnt(&main, r#"class="fill fields""#);
        assert!(w.seen().iter().any(|p| p == DAILY_PATH));
        has(&main, r#"<a class="chip" href="/notes">노트 오늘 2</a>"#);
        hasnt(&main, r#"class="card note""#);
    }
}

#[test]
fn daily_test_import_note_type_is_not_a_dashboard_card() {
    let types = json!([{"name": "볼트 노트", "kind": "note", "props": [{"name": "가져온 제목", "label": "가져온 제목"}]}]);
    hasnt(day_main(board().set("/types", types).set(DAILY_PATH, json!([]))), "볼트 노트");
}

/// 민감이 늘 붙는 틀(일기)은 대시보드에 칸을 펴지 않는다. 다른 태그가 붙는 틀은 그대로 나온다.
#[test]
fn daily_test_private_note_type_is_not_a_dashboard_card() {
    let types = json!([
        {"name": "끼니", "kind": "note", "props": [{"name": "아침", "label": "아침"}], "tags": ["식단"]},
        {"name": "일기", "kind": "note", "props": [{"name": "기분", "label": "기분"}], "tags": ["민감"]}
    ]);
    let (_, main) = day(board().set("/types", types).set(DAILY_PATH, json!([])));
    has(&main, r#"<form class="fill fields" data-type="끼니""#);
    hasnt(&main, r#"data-type="일기""#);
}

/// 원고는 대시보드에 내지 않는다(2026-11-25). 틀 「원고」의 프로젝트는 프로젝트 수에 들지 않고, 틀 「원고 글」은 그날 칸이 되지 않는다.
/// 같은 자리에 둔 보통 프로젝트와 보통 틀은 그대로 나온다.
#[test]
fn daily_test_manuscripts_stay_off_the_dashboard() {
    let rows = json!([listed_row(1, "engram", json!({"todo": 1})), listed_row(7, "겨울 소설", json!({"type": "원고", "todo": 1}))]);
    let types = json!([
        {"name": "끼니", "kind": "note", "props": [{"name": "아침", "label": "아침"}]},
        {"name": "원고 글", "kind": "note", "props": [{"name": "synopsis", "label": "줄거리"}]}
    ]);
    let (w, main) = day(board().set("/projects", rows).set("/types", types).set(DAILY_PATH, json!([])));
    has(&main, r#"<form class="fill fields" data-type="끼니""#);
    hasnt(&main, "원고 글");
    has(&main, r#"<a class="chip" href="/projects">할 일 남은 프로젝트 1</a>"#);
    let week = w.main(&format!("/?view=week&at={AT}"));
    has(tiles_of(&week), r#"href="/projects"><span class="sub">분류</span><b class="big">1</b>"#);
    hasnt(&main, "겨울 소설");
    hasnt(&week, "겨울 소설");
}

/// 메뉴 「원고」는 원고 고르기(/write)로만 간다(2026-11-25). 폰에서는 「더보기」에 든다.
/// 고르기 화면은 틀 「원고」의 프로젝트만 원고 화면(/write/<id>)으로 잇는다.
#[test]
fn order_test_manuscript_menu_opens_the_picker() {
    let rows = json!([listed_row(1, "engram", json!({})), listed_row(7, "겨울 소설", json!({"type": "원고"}))]);
    let w = Web::start(board().set("/projects?all=1", rows));
    let link = format!(r#"<a href="/write" class="">{}원고</a>"#, nav_icon("/write"));
    assert_eq!(nav_icon("/write"), icon("book-open"));
    for path in ["/", "/notes"] {
        let body = w.body(path);
        let nav = nav_of(&body);
        in_order(nav, &[r#"href="/tags""#, &link, r#"<span class="h">정리</span>"#]);
        let more = nav.split(r#"<div class="menu">"#).nth(1).unwrap();
        in_order(more, &[r#"<a href="/write">"#, r#"<span class="h">기록</span>"#, r#"<span class="h">정리</span>"#]);
        // 원고로 가는 길은 메뉴뿐이다. 본문에는 /write 링크가 없다
        hasnt(main_of(&body), r#"href="/write"#);
    }
    let (code, body) = w.get("/write");
    assert_eq!(code, 200);
    has(nav_of(&body), format!(r#"<a href="/write" class="on" aria-current="page">{}원고</a>"#, nav_icon("/write")));
    let main = main_of(&body);
    has(&main, r#"<h1>원고</h1> <span class="c">1</span>"#);
    has(&main, r#"<a href="/write/7">겨울 소설</a>"#);
    hasnt(&main, "engram");
    // 만들기 칸은 원고가 없어도 있다(ENG-35). 틀 「원고」로 만들고 원고 화면으로 간다(edit.js)
    let form = r#"<form class="pnew fields" data-kind="project" data-type="원고"><input type="text" name="pname" maxlength="200" placeholder="새 원고 이름" aria-label="새 원고 이름"><button class="pri">원고 만들기</button>"#;
    in_order(&main, &[form, r#"<a href="/write/7">"#]);
    let none = Web::start(board());
    let empty = none.main("/write");
    in_order(&empty, &[form, "원고가 아직 없어요"]);
}

#[test]
fn daily_test_types_show_empty_cells_without_a_note() {
    let meals: Vec<Value> = ["아침", "점심", "저녁"].iter().map(|n| json!({"name": n, "label": n})).collect();
    let types = json!([{"name": "날씨", "kind": "note", "props": weather_fields()},
                       {"name": "루틴", "kind": "note", "props": [{"name": "r1", "label": "피아노"}]},
                       {"name": "할 일", "kind": "task", "props": [{"name": "x", "label": "안 보임"}]},
                       {"name": "끼니", "kind": "note", "props": meals}]);
    let main = day_main(board().set("/types", types).set(DAILY_PATH, json!([])));
    assert_eq!(main.matches(r#"class="fill fields""#).count(), 2);
    in_order(
        &main,
        &[
            r#"<section class="card task">"#,
            r#"<div class="stack side">"#,
            &weather_form(&[]),
            &fill_form("끼니", &[("아침", "아침", ""), ("점심", "점심", ""), ("저녁", "저녁", "")]),
        ],
    );
    hasnt(&main, r#"data-type="루틴""#);
    hasnt(&main, "피아노");
    hasnt(&main, "안 보임");
}

// ======== Modules ========

/// `Modules.module(answer, sleep, drip)` 의 모듈 서버. 본 길을 남기고, `sleep` 초 뒤 답한다. `drip` 이면 본문을 그 초마다 한 바이트씩 보낸다.
struct Module {
    port: u16,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

impl Module {
    fn start(answer: Value) -> Module {
        Module::slow(answer, 0, 0)
    }

    fn slow(answer: Value, sleep: u64, drip: u64) -> Module {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (seen, stop) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let (got, flag) = (seen.clone(), stop.clone());
        let raw = answer.to_string().into_bytes();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(conn) = conn else { continue };
                let (got, flag, raw) = (got.clone(), flag.clone(), raw.clone());
                std::thread::spawn(move || serve_module(&conn, &got, &flag, &raw, sleep, drip));
            }
        });
        Module { port, seen, stop }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/tile", self.port)
    }

    fn tile(&self) -> Value {
        json!({"slug": "digest", "title": "모듈 칸", "url": self.url()})
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// `stop.wait(secs)`. 멈추라 하면 참.
fn wait(stop: &AtomicBool, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if stop.load(Ordering::SeqCst) {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn serve_module(mut conn: &TcpStream, seen: &Mutex<Vec<String>>, stop: &AtomicBool, raw: &[u8], sleep: u64, drip: u64) {
    let mut r = BufReader::new(conn);
    let mut line = String::new();
    if r.read_line(&mut line).is_err() {
        return;
    }
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
            break;
        }
    }
    seen.lock().unwrap().push(line.split_whitespace().nth(1).unwrap_or("").to_owned());
    if wait(stop, sleep) {
        return;
    }
    let _ = conn.write_all(format!("HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n", raw.len()).as_bytes());
    let step = if drip > 0 { 1 } else { raw.len().max(1) };
    for chunk in raw.chunks(step) {
        if wait(stop, drip) || conn.write_all(chunk).is_err() {
            return;
        }
    }
}

fn with_tiles(tiles: Vec<Value>) -> Opts {
    Opts { tiles, ..Opts::default() }
}

/// `Modules.board_main(answer)`. 그 답을 주는 모듈 칸을 단 화면의 주간 main.
fn module_week(answer: Value) -> (Web, Module, String) {
    let m = Module::start(answer);
    let w = Web::with(module_routes(), with_tiles(vec![m.tile()]));
    let main = w.main(&format!("/?view=week&at={AT}"));
    (w, m, main)
}

#[test]
fn modules_test_module_tile_counts_only() {
    let m = Module::start(module_answer());
    let w = Web::with(module_routes(), with_tiles(vec![m.tile()]));
    in_order(
        &tiles_of(&w.main(&format!("/?view=week&at={AT}"))),
        &[
            r#"<span class="sub">분류</span>"#, // 프로젝트 칸은 「분류」(2026-11-09)
            &tile("tile", "/m/digest", "모듈 칸", 41, "방 | 미결 28"),
            r#"<span class="sub">봇이 한 일</span>"#,
        ],
    );
    assert_eq!(m.seen(), ["/tile?days=7"]);
    let day = w.main("/");
    has(&day, r#"<a class="chip" href="/m/digest">모듈 칸</a>"#);
    hasnt(&day, "연결 안 됨");
    let (code, body) = w.get("/m/digest");
    assert_eq!(code, 200);
    in_order(
        &main_of(&body),
        &[
            "<h1>모듈 칸</h1>",
            "방 41 | 미결 28",
            "10/29 기준",
            "<li>10/29 08:15 mybot | 모듈 칸 방 40</li>",
            "<li>10/29 03:02 module-bot | 모듈 칸 방 41</li>",
        ],
    );
    let mut counts = module_answer()["counts"].as_array().unwrap().clone();
    counts.extend([json!({"label": "가".repeat(25), "n": 0}), json!({"label": "넷째", "n": 4})]);
    let (_w, _m, wide) = module_week(with(&module_answer(), json!({"counts": counts})));
    has(wide, tile("tile", "/m/digest", "모듈 칸", 41, &format!("방 | 미결 28 | {} 0", "가".repeat(20))));
    let mut c = Calls::new();
    let run = module_answer()["runs"][1].clone();
    let many = with(&module_answer(), json!({"runs": (0..250).map(|n| with(&run, json!({"n": n}))).collect::<Vec<_>>()}));
    let mm = Module::start(many);
    assert_eq!(c.ok("statuspage.module_data", json!([mm.url(), 7]))["runs"].as_array().unwrap().len(), 200);
    let first = module_answer()["runs"][0].clone();
    let bad = [
        with(&module_answer(), json!({"counts": [{"label": "방", "n": -1}]})),
        with(&module_answer(), json!({"counts": [{"label": "방", "n": true}]})),
        with(&module_answer(), json!({"counts": [{"label": 3, "n": 1}]})),
        with(&module_answer(), json!({"runs": "x"})),
        with(&module_answer(), json!({"as_of": "어제"})),
        with(&module_answer(), json!({"runs": [with(&first, json!({"at": "2026-10-29T08:15:00"}))]})),
        with(&module_answer(), json!({"runs": [with(&first, json!({"actor": "a b"}))]})),
        json!([module_answer()]),
    ];
    for b in bad {
        let mb = Module::start(b.clone());
        assert_eq!(c.ok("statuspage.module_data", json!([mb.url(), 7])), Value::Null, "{b}");
    }
    let (_w, _m, listed) = module_week(json!([module_answer()]));
    has(listed, unreachable_tile());
}

#[test]
fn modules_test_module_text_never_rendered() {
    let m = Module::start(module_answer());
    let w = Web::with(module_routes(), with_tiles(vec![m.tile()]));
    for local in [true, false] {
        for path in PAGES.iter().copied().chain(["/m/digest", "/bots/module-bot"]) {
            let (code, body) = w.get_on(path, local);
            assert_eq!(code, 200, "{path} {local}");
            for word in ["모듈 본문", "모듈 방"] {
                assert!(!body.contains(word), "{path} {local} {word}");
            }
        }
    }
    let w = Web::with(module_routes().set(bots_api(AT), day_feed(&bots())), with_tiles(vec![m.tile()]));
    for path in ["/", "/m/digest", &format!("/bots?day={AT}")] {
        let main = w.main(path);
        assert!(main.contains("모듈 칸"), "{path}");
        assert_eq!(main, main_of(&w.get_on(path, false).1), "{path}");
    }
}

#[test]
fn modules_test_bot_card_rows_merge_runs() {
    let m = Module::start(module_answer());
    let w = Web::with(module_routes(), with_tiles(vec![m.tile()]));
    let main = w.main(&format!("/?at={AT}"));
    let bots = card_of(&main, "bot");
    assert!(w.seen().iter().any(|p| p == "/activity?days=7&per_actor=3"));
    in_order(
        &bots,
        &[
            &format!(
                r#"<h2>봇이 한 일 <span class="c">오늘 기록 3</span><a class="more" href="/bots">더보기{}</a></h2>"#,
                icon("chevron-right")
            ),
            &bot_li("삭제", &bot_text("원문 #57 지워짐 | 항목 1개 | 지운 사람 user | 이유 잘못 넣음"), "mybot", "08:33"),
            // 번호와 판(id 7 | v2)은 적지 않고 제목이 그 항목으로 간다
            &bot_li("완료", r#"<a href="/item/7" title="가계부">가계부</a>"#, "mybot", "08:20"),
            &bot_li("실행", &bot_text("모듈 칸 방 40"), "mybot", "08:15"),
        ],
    );
    assert_eq!(bots.matches("<li").count(), 3);
    hasnt(&bots, "(id 7");
    hasnt(&main, r#"href="/bots">봇 기록"#);
    let m = Module::start(module_answer());
    let w = Web::with(module_routes().set(DAY_PATH, with(&p29(), json!({"today": "2026-10-30"}))), with_tiles(vec![m.tile()]));
    let past = w.main(&format!("/?at={AT}"));
    hasnt(&past, r#"class="card bot""#);
    has(&past, r#"<a class="chip" href="/bots">봇 기록 3</a>"#);
    has(w.main(&format!("/?view=week&at={AT}")), tile("tile", "/bots", "봇이 한 일", "기록 3", "08:33 mybot"));
}

#[test]
fn modules_test_bot_rows_stay_one_line() {
    let long = with(&done_change(), json!({"title": format!("가계부 {}", "아주 긴 제목 ".repeat(30))}));
    let w = Web::start(board().set("/activity?days=7&per_actor=3", json!([with(&mybot(), json!({"rows": [long]}))])));
    let body = w.body(&format!("/?at={AT}"));
    let title = long["title"].as_str().unwrap();
    let bots = card_of(&main_of(&body), "bot");
    has(&bots, bot_li("완료", &format!(r#"<a href="/item/7" title="{title}">{title}</a>"#), "mybot", "08:20"));
    // 프로젝트를 안 건드린 기록(완료)에도 그 항목의 프로젝트 칩이 붙는다
    let placed = with(&done_change(), json!({"project": {"id": 3, "title": "살림 <판>"}}));
    let w2 = Web::start(board().set("/activity?days=7&per_actor=3", json!([with(&mybot(), json!({"rows": [placed]}))])));
    has(
        card_of(&w2.main(&format!("/?at={AT}")), "bot"),
        bot_li("완료", r#"<a href="/item/7" title="가계부">가계부</a>&ensp;<span class="pj">살림 &lt;판&gt;</span>"#, "mybot", "08:20"),
    );
    let css = css_of(&body);
    let wide = split_own(&css, "@media (max-width").0;
    has(wide, ".wrow.one>.wt>:first-child{min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}");
}

/// 하루 화면은 고른 날까지 닿게 모듈에 묻는다. 아주 옛 날짜는 한 해까지만 묻는다.
#[test]
fn modules_test_day_page_asks_modules_back_to_that_day() {
    let back = Dt::now_kst().days(-9).fmt("%Y-%m-%d");
    for (day, want) in [(back.as_str(), "/tile?days=10"), ("2020-01-01", "/tile?days=366")] {
        let m = Module::start(module_answer());
        let w = Web::with(module_routes().set(bots_api(day), day_feed(&bots())), with_tiles(vec![m.tile()]));
        assert_eq!(w.get(&format!("/bots?day={day}")).0, 200, "{day}");
        assert_eq!(m.seen(), [want], "{day}");
    }
}

#[test]
fn modules_test_module_runs_join_bots() {
    let m = Module::start(module_answer());
    let w = Web::with(module_routes().set(bots_api(AT), day_feed(&bots())), with_tiles(vec![m.tile()]));
    let main = w.main(&format!("/bots?day={AT}"));
    in_order(
        &main,
        &[
            r#"<details id="a-mybot""#,
            "<summary>mybot | 4건 | 완료 1 | 삭제 1 | 실행 1 | 원문 1 | 마지막 08:33</summary>",
            r#"<li class="f-done"><span class="tm">08:20</span><span class="act">완료</span>"#,
            r#"<li class="f-run"><span class="tm">08:15</span><span class="act">실행</span><span class="what">모듈 칸 방 40</span><span class="meta"></span></li>"#,
            r#"<li class="f-raw"><span class="tm">08:10</span><span class="act">원문</span>"#,
            r#"<details id="a-module-bot""#,
            "<summary>module-bot | 1건 | 실행 1 | 마지막 03:02</summary>",
            r#"<li class="f-run"><span class="tm">03:02</span><span class="act">실행</span><span class="what">모듈 칸 방 41</span><span class="meta"></span></li>"#,
            r#"<details id="a-bot-21""#,
        ],
    );
    assert_eq!(main.matches(r#"<details id="a-"#).count(), 23);
    let main = w.main("/bots/module-bot");
    let tag = between(&main, r#"<details id="a-module-bot""#, ">").unwrap();
    assert!(tag.ends_with(" open"), "{tag}");
    has(
        &main,
        r#"<li class="f-run"><span class="tm">03:02</span><span class="act">실행</span><span class="what">모듈 칸 방 41</span><span class="meta"></span></li>"#,
    );
    hasnt(&main, "mybot");
    // 다른 날에 돈 모듈 실행은 오늘 화면에 끼지 않는다
    hasnt(w.main("/bots"), "모듈 칸");
}

#[test]
fn modules_test_module_slow_does_not_block() {
    let m = Module::slow(module_answer(), 5, 0);
    let w = Web::with(module_routes(), with_tiles(vec![m.tile()]));
    let began = Instant::now();
    let (code, body) = w.get(&format!("/?view=week&at={AT}"));
    assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
    assert_eq!(code, 200);
    has(main_of(&body), unreachable_tile());
    let closed = engram_testkit::proc::free_port();
    let w = Web::with(
        module_routes(),
        with_tiles(vec![json!({"slug": "digest", "title": "모듈 칸", "url": format!("http://127.0.0.1:{closed}/tile")})]),
    );
    let (code, body) = w.get("/m/digest");
    assert_eq!(code, 200);
    has(main_of(&body), "모듈에 연결할 수 없어요");
    has(w.main(&format!("/?view=week&at={AT}")), unreachable_tile());
}

#[test]
fn modules_test_module_dripping_answer_cut_at_two_seconds() {
    let m = Module::slow(module_answer(), 0, 1);
    let w = Web::with(module_routes(), with_tiles(vec![m.tile()]));
    let began = Instant::now();
    let (code, body) = w.get(&format!("/?view=week&at={AT}"));
    assert!(began.elapsed() < Duration::from_millis(2500), "{:?}", began.elapsed());
    assert_eq!(code, 200);
    has(main_of(&body), unreachable_tile());
}

/// `Modules.start_logged(tiles)`. 화면이 시작하며 남긴 로그 줄.
fn start_logged(tiles: Vec<Value>, log: std::path::PathBuf) -> (Web, Vec<String>) {
    let w = Web::with(module_routes(), Opts { tiles, log: Some(log.clone()), ..Opts::default() });
    let lines = common::log(&log).lines().map(str::to_owned).collect();
    (w, lines)
}

#[test]
fn modules_test_module_config_checked() {
    let m = Module::start(module_answer());
    let good = m.tile();
    let logs = Tmp::new("board2-log");
    let local = good["url"].as_str().unwrap().replace("127.0.0.1", "localhost");
    let cases = [
        with(&good, json!({"url": "http://example.com/tile"})),
        with(&good, json!({"url": local})),
        with(&good, json!({"slug": "Digest!"})),
        with(&good, json!({"title": ""})),
        json!("digest"),
    ];
    for (n, t) in cases.into_iter().enumerate() {
        let (w, lines) = start_logged(vec![t.clone()], logs.join(format!("stderr{n}")));
        assert_eq!(lines.len(), 1, "{t} {lines:?}");
        for path in ["/", "/status"] {
            let body = w.body(path);
            assert!(!body.contains("모듈 칸"), "{t} {path}");
            assert!(!body.contains("/m/"), "{t} {path}");
        }
        let (code, body) = w.get("/m/digest");
        assert_eq!(code, 404);
        has(&body, "없는 페이지예요");
    }
    assert_eq!(m.seen(), Vec::<String>::new());
    let (w, lines) = start_logged(vec![good.clone(), with(&good, json!({"title": "둘째 칸"}))], logs.join("stderr-two"));
    assert_eq!(lines.len(), 1, "{lines:?}");
    hasnt(w.body("/"), "둘째 칸");
}

/// `re.findall(r'<a href="[^"]*" class="[^"]*"(?: aria-current="page")?><svg.*?</svg>([^<]*)</a>', nav)`.
fn nav_names(nav: &str) -> Vec<String> {
    let parse = |s: &str| -> Option<String> {
        let s = &s[s.find('"')?..];
        let s = s.strip_prefix(r#"" class=""#)?;
        let s = &s[s.find('"')? + 1..];
        let s = s.strip_prefix(r#" aria-current="page""#).unwrap_or(s);
        let s = s.strip_prefix("><svg")?;
        let s = &s[s.find("</svg>")? + "</svg>".len()..];
        let text = &s[..s.find('<')?];
        s[text.len()..].starts_with("</a>").then(|| text.to_owned())
    };
    nav.match_indices(r#"<a href=""#).filter_map(|(i, a)| parse(&nav[i + a.len()..])).collect()
}

#[test]
fn modules_test_nav_order_final() {
    let m = Module::start(module_answer());
    let w = Web::with(module_routes(), with_tiles(vec![m.tile()]));
    // 프로젝트 메뉴는 「분류」(2026-11-09). 모듈 화면은 「기록」 묶음 끝에 선다(2026-11-19). AI 담당은 운영 묶음의 시스템 앞(2026-11-28). 회계는 캔버스 뒤(2026-11-30, 이름은 12-01 장부→회계).
    // 사람은 분류 바로 뒤(2026-12-07). 기억은 태그 바로 뒤(2026-12-19, 메뉴에 없어 못 찾았다)
    let want = [
        "대시보드",
        "인박스",
        "할 일",
        "일정",
        "노트",
        "회고",
        "태그",
        "기억",
        "원고",
        "리베레토",
        "모듈 칸",
        "분류",
        "사람",
        "캔버스",
        "회계",
        "개발",
        "봇이 한 일",
        "AI 담당",
        "시스템",
    ];
    for path in PAGES.iter().copied().chain(["/m/digest"]) {
        let names = nav_names(nav_of(&w.body(path)));
        assert_eq!(names[..names.len().min(want.len())], want, "{path}");
    }
    has(nav_of(&w.body("/m/digest")), r#"href="/m/digest" class="on""#);
}

#[test]
fn modules_test_module_empty_counts() {
    let (w, _m, main) = module_week(json!({"as_of": null, "counts": [], "runs": []}));
    has(main, tile("tile empty", "/m/digest", "모듈 칸", 0, "아직 없어요"));
    let main = w.main("/m/digest");
    has(&main, "아직 없어요");
    hasnt(&main, "기준");
}

// ======== Opens ========

/// `ipaddress.ip_network("100.64.0.0/10")[n]`. 주소를 글로 박지 않는다(경계 검사).
fn phone(n: u32) -> String {
    std::net::Ipv4Addr::from(u32::from(std::net::Ipv4Addr::new(100, 64, 0, 0)) + n).to_string()
}

/// `at(day, hm).isoformat()`.
fn at(day: &str, hm: &str) -> String {
    format!("{day}T{hm}:00+09:00")
}

/// `at(day, hm)` 의 유닉스 마이크로초. `--calls` 의 `opens.read` 가 시각을 이렇게 준다.
fn micros(day: &str, hm: &str) -> i64 {
    let (h, m) = hm.split_once(':').unwrap();
    (day_of(day).0 + h.parse::<i64>().unwrap() * 3600 + m.parse::<i64>().unwrap() * 60 - 9 * 3600) * 1_000_000
}

/// `opens_line(day, hm, where, client, how="load", page="/")`.
fn opens_line(day: &str, hm: &str, place: &str, client: &str, how: &str, page: &str) -> String {
    format!("{}\t{place}\t{client}\t{how}\t{page}\n", at(day, hm))
}

#[test]
fn opens_test_how_reads_script_signal_only() {
    let mut c = Calls::new();
    assert_eq!(c.ok("opens.how", json!([{"X-Engram-Seen": "load"}])), json!("load"));
    assert_eq!(c.ok("opens.how", json!([{"X-Engram-Seen": "back"}])), json!("back"));
    for headers in [
        json!({"X-Engram-Seen": "1"}),
        json!({}),
        json!({"Sec-Fetch-Dest": "document"}),
        json!({"Sec-Fetch-Dest": "document", "Sec-Fetch-Mode": "navigate"}),
    ] {
        assert_eq!(c.ok("opens.how", json!([headers])), Value::Null, "{headers}");
    }
}

#[test]
fn opens_test_visits_fold_same_device_within_30_minutes() {
    let day = "2026-10-29";
    let loads = json!([
        [at(day, "09:00"), "tailnet", phone(2)],
        [at(day, "09:05"), "local", "127.0.0.1"],
        [at(day, "09:10"), "tailnet", phone(3)],
        [at(day, "09:20"), "tailnet", phone(2)],
        [at(day, "09:55"), "tailnet", phone(2)]
    ]);
    assert_eq!(Calls::new().ok("opens.visits", json!([loads])), json!({day: {"all": 4, "local": 1, "tailnet": 3}}));
}

#[test]
fn opens_test_visit_counts_on_first_day() {
    let loads = json!([[at("2026-10-29", "23:50"), "tailnet", phone(2)], [at("2026-10-30", "00:10"), "tailnet", phone(2)]]);
    assert_eq!(Calls::new().ok("opens.visits", json!([loads])), json!({"2026-10-29": {"all": 1, "local": 0, "tailnet": 1}}));
}

#[test]
fn opens_test_table_fills_zero_days_and_marks() {
    let work = Tmp::new("board2-opens");
    let path = work.join("opens.tsv");
    let p = path.to_string_lossy().into_owned();
    let mut c = Calls::new();
    assert_eq!(
        c.ok("opens.table", json!([p, "2026-11-03"])),
        json!({"since": null, "days": [], "opened_days": 0, "visits": 0, "pages": []})
    );
    std::fs::write(
        &path,
        format!(
            "# 표시 2026-10-30 계획 4 반영\nxx\n{}{}{}",
            opens_line("2026-10-31", "09:00", "tailnet", &phone(2), "load", "/"),
            opens_line("2026-10-31", "09:05", "tailnet", &phone(2), "back", "/tasks"),
            opens_line("2026-11-02", "20:00", "local", "127.0.0.1", "load", "/status")
        ),
    )
    .unwrap();
    let t = c.ok("opens.table", json!([p, "2026-11-03"]));
    let days = t["days"].as_array().unwrap();
    let rows: Vec<Value> = days.iter().map(|d| json!([d["day"], d["all"], d["local"], d["tailnet"]])).collect();
    assert_eq!(
        rows,
        [
            json!(["2026-11-03", 0, 0, 0]),
            json!(["2026-11-02", 1, 1, 0]),
            json!(["2026-11-01", 0, 0, 0]),
            json!(["2026-10-31", 1, 0, 1]),
            json!(["2026-10-30", 0, 0, 0])
        ]
    );
    assert_eq!(
        days.iter().map(|d| d["marks"].clone()).collect::<Vec<_>>(),
        [json!([]), json!([]), json!([]), json!([]), json!(["계획 4 반영"])]
    );
    assert_eq!((&t["since"], &t["opened_days"], &t["visits"]), (&json!("2026-10-30"), &json!(2), &json!(2)));
    assert_eq!(t["pages"], json!([{"page": "/", "opens": 1}, {"page": "/status", "opens": 1}, {"page": "/tasks", "opens": 1}]));
    let short = c.ok("opens.table", json!([p, "2026-11-03", 2]));
    assert_eq!(
        short["days"].as_array().unwrap().iter().map(|d| d["day"].clone()).collect::<Vec<_>>(),
        [json!("2026-11-03"), json!("2026-11-02")]
    );
    assert_eq!((&short["since"], &short["opened_days"], &short["visits"]), (&json!("2026-10-30"), &json!(2), &json!(2)));
}

#[test]
fn opens_test_read_splits_records_only_at_newline() {
    let work = Tmp::new("board2-opens");
    let path = work.join("opens.tsv");
    std::fs::write(
        &path,
        format!(
            "{}{}# 표시 2026-10-30 계획\r\n",
            opens_line("2026-10-31", "09:00", "tailnet", &phone(2), "load", "/x # 표시 2026-10-31 가짜"),
            opens_line("2026-10-31", "09:05", "local", "127.0.0.1", "load", "/y\r# 표시 2026-10-31 가짜")
        ),
    )
    .unwrap();
    let got = Calls::new().ok("opens.read", json!([path.to_string_lossy()]));
    assert_eq!(
        got,
        json!([[[micros("2026-10-31", "09:00"), "tailnet", phone(2)], [micros("2026-10-31", "09:05"), "local", "127.0.0.1"]],
                           {"2026-10-30": ["계획"]}])
    );
}

// ======== Seen ========

const LOAD: (&str, &str) = ("X-Engram-Seen", "load");
const BACK: (&str, &str) = ("X-Engram-Seen", "back");

/// `Seen.lines()`.
fn lines(w: &Web) -> Vec<String> {
    std::fs::read_to_string(w.opens()).map(|t| t.lines().map(str::to_owned).collect()).unwrap_or_default()
}

/// `Seen` 의 `self.start(BOARD)`. 연 기록 파일의 부모(`state_dir`)를 만들어 둔다. 화면은 그 폴더를 만들지 않는다.
fn seen_web() -> Web {
    let w = Web::start(board());
    std::fs::create_dir_all(w.opens().parent().unwrap()).unwrap();
    w
}

/// `self.get(path, local=local, headers=headers)`.
fn get_with(w: &Web, path: &str, local: bool, headers: &[(&str, &str)]) -> (u16, String) {
    let r = w.send(path, local, "GET", headers);
    (r.status, r.text())
}

#[test]
fn seen_test_timer_refresh_not_counted() {
    let w = seen_web();
    let none: &[(&str, &str)] = &[];
    for headers in [none, &[LOAD], &[BACK]] {
        assert_eq!(get_with(&w, "/", true, headers).0, 200, "{headers:?}");
    }
    assert_eq!(lines(&w), Vec::<String>::new());
    assert_eq!(get_with(&w, "/seen?p=/", true, &[LOAD]), (204, String::new()));
    assert_eq!(lines(&w).len(), 1);
    let first = lines(&w)[0].clone();
    let (stamp, rest) = first.split_once('\t').unwrap();
    assert_eq!(rest, "local\t127.0.0.1\tload\t/");
    let b = stamp.as_bytes();
    assert!(
        stamp.ends_with("+09:00") && b.len() >= 25 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' && b[16] == b':',
        "{stamp}"
    );
    assert_eq!(get_with(&w, "/seen?p=/", true, &[]), (204, String::new()));
    assert_eq!(lines(&w).len(), 1);
    assert_eq!(get_with(&w, "/seen?p=/", true, &[BACK]), (204, String::new()));
    assert_eq!(lines(&w).len(), 2);
    assert!(lines(&w)[1].ends_with("\tlocal\t127.0.0.1\tback\t/"), "{:?}", lines(&w));
}

#[test]
fn seen_test_tailnet_open_drops_query() {
    let w = seen_web();
    assert_eq!(get_with(&w, "/seen?p=%2Fprojects%3Fx%3D1", false, &[LOAD]), (204, String::new()));
    assert_eq!(lines(&w).len(), 1);
    assert!(lines(&w)[0].ends_with("\ttailnet\t127.0.0.1\tload\t/projects"), "{:?}", lines(&w));
    for p in ["projects".to_owned(), format!("%2F{}", "a".repeat(200)), "%2Fa%09b".into(), "%2Fa%0Ab".into(), String::new()] {
        assert_eq!(get_with(&w, &format!("/seen?p={p}"), false, &[LOAD]), (204, String::new()), "{p}");
    }
    assert_eq!(lines(&w).len(), 1);
}

/// `cells(main)`. `접속한 날` 표의 줄마다 `<td>`/`<th>` 글.
fn open_cells(main: &str) -> Vec<Vec<String>> {
    let after = main.split("<h2>접속한 날</h2>").nth(1).unwrap();
    let row_cells = |row: &str| {
        let mut out = Vec::new();
        let mut rest = row;
        while let Some(i) = [rest.find("<td>"), rest.find("<th>")].into_iter().flatten().min() {
            let s = &rest[i + 4..];
            let Some(j) = [s.find("</td>"), s.find("</th>")].into_iter().flatten().min() else { break };
            out.push(s[..j].to_owned());
            rest = &s[j + 5..];
        }
        out
    };
    between_all(after, "<tr>", "</tr>").into_iter().filter(|r| !r.contains('\n')).map(row_cells).collect()
}

#[test]
fn seen_test_status_shows_open_days() {
    let w = seen_web();
    for local in [true, false] {
        has(main_of(&w.get_on("/status", local).1), r#"<h2>접속한 날</h2><p class="m">아직 집계된 기록이 없어요</p>"#);
    }
    let ago: Vec<Dt> = (0..4).map(|n| day_of(&now_day()).days(-n)).collect();
    let label = |d: Dt| {
        let (_, m, day) = d.ymd();
        format!("{m}/{day} ({})", "월화수목금토일".chars().nth(weekday(d) as usize).unwrap())
    };
    let w = seen_web();
    std::fs::write(
        w.opens(),
        format!(
            "# 표시 {} 계획 4 반영\n{}{}{}",
            iso(ago[3]),
            opens_line(&iso(ago[2]), "09:00", "tailnet", &phone(2), "load", "/"),
            opens_line(&iso(ago[2]), "09:05", "tailnet", &phone(2), "back", "/"),
            opens_line(&iso(ago[0]), "08:00", "local", "127.0.0.1", "load", "/")
        ),
    )
    .unwrap();
    let (_, m3, d3) = ago[3].ymd();
    for local in [true, false] {
        let main = main_of(&w.get_on("/status", local).1);
        has(&main, format!("{m3}/{d3}부터 4일 중 접속한 날 2일 | 접속 횟수 2번"));
        let row = |d: Dt, cells: [&str; 4]| [vec![label(d)], cells.iter().map(|c| (*c).to_owned()).collect()].concat();
        assert_eq!(
            open_cells(&main),
            [
                ["날짜", "접속 횟수", "서버 기기", "다른 기기", "표시"].map(str::to_owned).to_vec(),
                row(ago[0], ["1", "1", "0", ""]),
                row(ago[1], ["0", "0", "0", ""]),
                row(ago[2], ["1", "0", "1", ""]),
                row(ago[3], ["0", "0", "0", "계획 4 반영"]),
            ]
        );
    }
}

#[test]
fn seen_test_seen_script_on_every_page() {
    let w = Web::start(board());
    for local in [true, false] {
        for path in PAGES {
            let body = w.get_on(path, local).1;
            let script = script_of(&body);
            for word in ["visibilitychange", "X-Engram-Seen", r#""load""#, r#""back""#, "/seen?p="] {
                assert!(script.contains(word), "{path} {local} {word}");
            }
        }
        let missing = w.get_on("/nope", local).1;
        assert!(!script_of(&missing).contains("/seen"), "{local}");
    }
}

// ======== Inbox ========

/// `inbox_view(today)`.
fn inbox_view(today: &str) -> Value {
    let later = |n: i64| iso(day_of(today).days(n));
    let task = |id: i64, title: &str, day: Value, status: &str| item(id, title, json!({"project": null, "status": status, "day": day}));
    json!({"project": null,
           "todo": [task(6, "다음 주 인박스", json!(later(7)), "todo"), task(5, "오늘 인박스", json!(today), "todo"), task(3, "날짜 없는 인박스", Value::Null, "todo")],
           "blocked": [task(4, "막힌 인박스", json!(later(3)), "blocked")],
           "done": (102..152).map(|n| task(n, &format!("끝낸 인박스 {n}"), Value::Null, "done")).collect::<Vec<_>>(), "done_total": 1300,
           "cancelled": [task(9, "버린 인박스", json!(later(-1)), "cancelled")], "cancelled_total": 1})
}

/// `month_day(today, n)`.
fn month_day(today: &str, n: i64) -> String {
    let (_, m, d) = day_of(today).days(n).ymd();
    format!("{m}/{d}")
}

fn tick(cls: &str, id: i64, title: &str, badge: &str) -> String {
    tick_li(cls, id, title, badge)
}

fn badge(text: &str) -> String {
    format!(r#"<span class="badge">{text}</span>"#)
}

fn inbox_rows(today: &str) -> Vec<String> {
    vec![
        tick("open", 5, "오늘 인박스", &badge("오늘까지")),
        tick("open", 4, "막힌 인박스", &badge(&month_day(today, 3))),
        tick("open", 6, "다음 주 인박스", &badge(&month_day(today, 7))),
        tick("open", 3, "날짜 없는 인박스", &badge("날짜 없음")),
    ]
}

const NAMES: [&str; 5] = ["engram", "가계 부", "거래처 가", "저장소 가", "저장소 나"];

/// `add_form(day, label, today=None, names=None, areas=None)`.
fn add_form(day: &str, label: &str, today: Option<&str>, names: &[&str], areas: &[&str]) -> String {
    let known: String = [("names", names), ("areas", areas)]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!(r#" data-{k}="{}""#, escape(&py_list(v))))
        .collect();
    let now = now_day();
    let today = today.unwrap_or(if day.is_empty() { now.as_str() } else { day });
    format!(
        r#"<form class="add fields" data-day="{day}" data-today="{today}"{known}><input type="text" name="title" maxlength="200" placeholder="{label}" aria-label="{label}"><p class="hints"></p><p class="parse" role="status"></p><p class="said" role="status"></p></form>"#
    )
}

/// 인박스 줄도 할 일 화면처럼 제목 뒤 칩으로 곳을 적는다. 인박스는 프로젝트 없는 일이라 칩에 오는 것은 영역이다.
#[test]
fn inbox_test_rows_say_their_area() {
    let mut view = inbox_view(AT);
    view["todo"][0]["area"] = json!("건강");
    let main = Web::start(board().set(INBOX_API, view)).main("/inbox");
    has(&main, r#"<span>다음 주 인박스&ensp;<span class="pj">건강</span></span>"#);
    assert_eq!(main.matches(r#"class="pj""#).count(), 1);
}

#[test]
fn inbox_test_inbox_card_first_on_day_view() {
    let w = Web::start(board().set(INBOX_API, inbox_view(AT)));
    let main = w.main(&format!("/?at={AT}"));
    has(&main, r#"<a class="chip" href="/inbox">인박스 4</a>"#);
    hasnt(&main, r#"class="card inbox""#);
    hasnt(&main, "인박스가 비었어요");
    has(&main, "확인 필요");
    for title in ["오늘 인박스", "막힌 인박스", "다음 주 인박스", "날짜 없는 인박스", "끝낸 인박스", "버린 인박스"]
    {
        hasnt(&main, title);
    }
    let w = Web::start(board().set(INBOX_API, empty_inbox()));
    let empty = w.main(&format!("/?at={AT}"));
    hasnt(&empty, r#"href="/inbox">인박스"#);
    hasnt(&empty, r#"class="card inbox""#);
    hasnt(&empty, "인박스가 비었어요");
}

#[test]
fn inbox_test_inbox_card_only_on_day_view() {
    let w = Web::start(board().set(INBOX_API, inbox_view(AT)));
    for path in [format!("/?view=week&at={AT}"), format!("/?view=month&at={AT}")] {
        w.clear();
        assert!(!w.main(&path).contains("card inbox"), "{path}");
        assert!(!w.seen().iter().any(|p| p == INBOX_API), "{path}");
    }
    w.clear();
    w.get(&format!("/?at={AT}"));
    assert_eq!(w.seen().iter().filter(|p| *p == INBOX_API).count(), 1);
}

#[test]
fn inbox_test_inbox_page_open_and_closed() {
    let now = now_day();
    let w = Web::start(board().set(INBOX_API, inbox_view(&now)));
    let (code, body) = w.get("/inbox");
    assert_eq!(code, 200);
    has(&body, "<title>인박스 - Engram</title>");
    let main = main_of(&body);
    let rows = inbox_rows(&now);
    let mut parts: Vec<&str> = vec!["<h1>인박스</h1>"];
    parts.extend(rows.iter().map(String::as_str));
    parts.push(r#"<details id="inbox-closed"><summary>완료 1300 | 취소 1</summary>"#);
    in_order(&main, &parts);
    let closed = main.split(r#"<details id="inbox-closed">"#).nth(1).unwrap();
    let ids = ids_with(
        closed,
        r#"<li class="done" data-id=""#,
        r#"" tabindex="0"><button type="button" class="tick" data-op="reopen" aria-pressed="true""#,
    );
    assert_eq!(ids, (102..152).rev().map(|n: i64| n.to_string()).collect::<Vec<_>>());
    in_order(closed, &[r#"data-id="102""#, r#"<p class="m">외 1250개</p>"#, "<span>버린 인박스</span>", "</details>"]);
    assert_eq!(closed.matches("외 ").count(), 1);
    let w = Web::start(board().set(INBOX_API, empty_inbox()));
    in_order(
        &w.main("/inbox"),
        &[
            "<h1>인박스</h1>",
            &add_form("", "인박스에 추가 | 우유 사기", None, &NAMES, &[]),
            r#"<p class="m">인박스가 비었어요</p>"#,
            r#"<details id="inbox-closed"><summary>완료 0 | 취소 0</summary>"#,
        ],
    );
}

#[test]
fn inbox_test_dropped_row_struck() {
    let now = now_day();
    let dropped = tick("dropped", 9, "버린 인박스", &badge(&month_day(&now, -1)));
    let gone = item(15, "버린 일", json!({"project": "가계 부", "status": "cancelled", "day": null}));
    let w = Web::start(board().set(INBOX_API, inbox_view(&now)).set("/project?id=2", with(&project(), json!({"cancelled": [gone]}))));
    has(w.main("/inbox"), dropped);
    let project = w.main("/project/2");
    in_order(&project, &[r#"<details id="closed"><summary>완료 1 | 취소 1</summary>"#, &tick("dropped", 15, "버린 일", "<span></span>")]);
    hasnt(&project, "<h2>취소");
    has(w.main(&format!("/?view=week&at={AT}")), r#"<b class="dropped">•</b>취소"#);
    let day = w.page(&format!("/?at={AT}"));
    has(main_of(&day), r#"<b class="dropped">•</b>취소"#);
    has(&day, "li.dropped>:nth-child(2),.key b.dropped{text-decoration:line-through}");
}

#[test]
fn inbox_test_cancelled_word_by_kind() {
    let page = |it: Value| with(&it, json!({"project_id": null, "body_parts": 1, "body_part": 1}));
    let w = Web::start(
        board()
            .set("/item?id=30", page(item(30, "안 간 회의", json!({"kind": "event", "status": "cancelled"}))))
            .set("/links?id=30", no_links())
            .set("/item?id=31", page(item(31, "버린 일", json!({"status": "cancelled"}))))
            .set("/links?id=31", no_links())
            .set("/journal?id=31", json!([])),
    );
    has(w.main("/item/30"), r#"<span class="m">일정 | 삭제 | "#);
    has(w.main("/item/31"), r#"<span class="m">할 일 | 취소 | "#);
}

#[test]
fn inbox_test_no_project_urls_redirect_to_inbox() {
    let w = Web::start(board());
    for local in [true, false] {
        for path in
            [format!("/project/{NO_PROJECT}"), "/project/(%EC%97%86%EC%9D%8C)".into(), "/project/%EC%9D%B8%EB%B0%95%EC%8A%A4".into()]
        {
            assert_eq!(w.redirect(&path, local), (302, "/inbox".to_owned()), "{path} {local}");
        }
    }
}

#[test]
fn inbox_test_no_parenthesized_none_label() {
    let w = Web::start(board().set(INBOX_API, inbox_view(&now_day())));
    let mut paths: Vec<String> = PAGES.iter().map(|p| (*p).to_owned()).collect();
    paths.extend(view_pages());
    paths.push(format!("/?at={DAY27}"));
    for path in &paths {
        let (code, body) = w.get(path);
        assert_eq!(code, 200, "{path}");
        assert!(!body.contains("(없음)"), "{path}");
    }
}

#[test]
fn inbox_test_nav_has_inbox() {
    let w = Web::start(board());
    for path in PAGES {
        let body = w.body(path);
        let on = if path == "/inbox" { r#"on" aria-current="page"# } else { "" };
        assert!(
            nav_of(&body).contains(&format!(
                r#">대시보드</a><a href="/inbox" class="{on}">{}인박스</a><span class="h">기록</span><a href="/tasks""#,
                nav_icon("/inbox")
            )),
            "{path}"
        );
    }
}

// ======== Routines(4290~4366줄 고정 값) ========

const R_DAY: &str = "/routines?from=2026-10-29&to=2026-10-29";
const R_WEEK: &str = "/routines?from=2026-10-26&to=2026-11-01";
const R27: &str = "/routines?from=2026-10-27&to=2026-10-27";
const FUTURE: &str = "2026-10-30";

fn cells_of(marks: &[&str]) -> Value {
    json!(marks)
}

fn day_routines() -> Value {
    routines(
        AT,
        AT,
        vec![
            routine("r1", "피아노", cells_of(&["free"]), "active"),
            routine("r2", "산책", cells_of(&["due"]), "active"),
            routine("r3", "줄넘기", cells_of(&["none"]), "paused"),
        ],
    )
}

fn week_routines() -> Value {
    routines(
        "2026-10-26",
        "2026-11-01",
        vec![
            routine("r1", "피아노", cells_of(&["done", "free", "missed", "free", "due", "free", "free"]), "active"),
            routine("r2", "산책", cells_of(&["done", "missed", "done", "due", "due", "due", "due"]), "active"),
            routine("r3", "줄넘기", cells_of(&["none", "done", "none", "none", "none", "none", "none"]), "paused"),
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

/// `re.findall(r'<form class="routine( new)?"([^>]*)>(.*?)</form>', main)`.
fn routine_forms(main: &str) -> Vec<(String, String, String)> {
    let head = r#"<form class="routine"#;
    let mut out = Vec::new();
    for (i, _) in main.match_indices(head) {
        let s = &main[i + head.len()..];
        let (new, s) = match (s.strip_prefix(r#" new""#), s.strip_prefix('"')) {
            (Some(r), _) => (" new", r),
            (None, Some(r)) => ("", r),
            _ => continue,
        };
        let Some(j) = s.find('>') else { continue };
        let Some(k) = s[j + 1..].find("</form>") else { continue };
        let body = &s[j + 1..j + 1 + k];
        if !body.contains('\n') {
            out.push((new.to_owned(), s[..j].to_owned(), body.to_owned()));
        }
    }
    out
}

/// `form_line(body)`.
fn form_line(body: &str) -> String {
    format!("{} {}", between(body, r#"value=""#, "\"").unwrap(), between(body, r#"<p class="m">"#, "</p>").unwrap())
}

/// `chk(key, label, day, mark, pressed=False, free=False, off=False)`.
fn chk(key: &str, label: &str, day: &str, mark: &str, pressed: bool, free: bool, off: bool) -> String {
    let tail = if free { r#" <span class="badge">쉬는 날</span>"# } else { "" };
    format!(
        r#"<button type="button" class="chk{}" data-key="{key}" data-label="{label}" data-day="{day}" aria-pressed="{pressed}"{}><span class="g">{mark}</span> {label}{tail}</button>"#,
        if free { " free" } else { "" },
        if off { " disabled" } else { "" }
    )
}

fn settings_link() -> String {
    format!(r#"<a class="more" href="/routines">설정{}</a>"#, icon("chevron-right"))
}

/// `routine_card(count, *buttons)`.
fn routine_card(count: usize, buttons: &[String]) -> String {
    format!(
        r#"<section class="card routine"><h2>루틴 <span class="c">{count}</span>{}</h2><div class="chks">{}</div><p class="said" role="status"></p></section>"#,
        settings_link(),
        buttons.concat()
    )
}

/// `week_marks(main)`. 날 카드마다 맨 앞 `<p class="wm" title="…"><span>…</span>…</p>` 의 `(title, 칸 글을 | 로 이은 것)`.
/// 루틴마다 칸 하나다. 「해야 함」 표시 `·` 가 구분점과 붙어 「· 피아노 · · 산책」으로 보이던 것을 칸으로 나누고,
/// 「해야 함」은 표시 없이 이름만 둔다(2026-11-09).
fn week_marks(main: &str) -> HashMap<String, Option<(String, String)>> {
    let mark = |body: &str| -> Option<(String, String)> {
        let s = body.strip_prefix(r#"<p class="wm" title=""#)?;
        let (title, s) = s.split_at(s.find('"')?);
        let s = s.strip_prefix(r#""><span>"#)?;
        let (inner, _) = s.split_once("</span></p>")?;
        Some((title.to_owned(), inner.split("</span><span>").collect::<Vec<_>>().join("|")))
    };
    day_cards(main).into_iter().map(|(day, body)| (day, mark(&body))).collect()
}

/// `Routines.main(path, routes)`. 화면을 띄우고 그 길의 main.
fn r_main(path: &str, routes: Routes) -> (Web, String) {
    let w = Web::start(routes);
    let (code, body) = w.get(path);
    assert_eq!(code, 200, "{path}");
    (w, main_of(&body))
}

fn check() -> String {
    "×".to_owned()
}

/// 놓친 날의 표 칸. 기호 없이 색만 있다.
const MISS: &str = r#"<span class="miss" title="놓침" aria-label="놓침"></span>"#;

#[test]
fn routines_test_routine_card_rows() {
    let (w, main) = r_main(&format!("/?at={AT}"), board().set(INBOX_API, inbox_view(AT)).set(R_DAY, day_routines()));
    assert!(w.seen().iter().any(|p| p == R_DAY));
    has(&main, routine_card(2, &[chk("r1", "피아노", AT, "", false, true, false), chk("r2", "산책", AT, "", false, false, false)]));
    hasnt(&main, "줄넘기");
    hasnt(&main, r#"class="card inbox""#);
    has(&main, r#"<a class="chip" href="/inbox">인박스 4</a>"#);
    in_order(
        &main,
        &[
            r#"<section class="card task">"#,
            r#"<div class="stack side">"#,
            r#"<section class="card event">"#,
            r#"<section class="card routine">"#,
            r#"<section class="card bot">"#,
            r#"<p class="fold">"#,
        ],
    );
    let past = board().set(P27_PATH, with(&p27(), json!({"today": AT}))).set(
        R27,
        routines(
            DAY27,
            DAY27,
            vec![
                routine("r1", "피아노", cells_of(&["done"]), "active"),
                routine("r2", "산책", cells_of(&["missed"]), "active"),
                routine("r3", "줄넘기", cells_of(&["none"]), "paused"),
            ],
        ),
    );
    has(
        r_main(&format!("/?at={DAY27}"), past).1,
        routine_card(
            2,
            &[
                chk("r1", "피아노", DAY27, &check(), true, false, false),
                chk("r2", "산책", DAY27, "", false, false, false).replace("</button>", r#" <span class="badge">놓침</span></button>"#),
            ],
        ),
    );
    let later = board().set(format!("/period?from={FUTURE}&to={FUTURE}"), period(FUTURE, None, Some(AT), json!({}))).set(
        format!("/routines?from={FUTURE}&to={FUTURE}"),
        routines(FUTURE, FUTURE, vec![routine("r2", "산책", cells_of(&["due"]), "active")]),
    );
    let (w, main) = r_main(&format!("/?at={FUTURE}"), later);
    has(main, routine_card(1, &[chk("r2", "산책", FUTURE, "", false, false, true)]));
    has(rule(&css_of(&w.body("/")), ".chk"), "min-height:var(--ctl)");
}

#[test]
fn routines_test_routine_card_absent() {
    for got in [routines(AT, AT, vec![]), routines(AT, AT, vec![routine("r3", "줄넘기", cells_of(&["none"]), "paused")])] {
        let main = r_main(&format!("/?at={AT}"), board().set(R_DAY, got)).1;
        hasnt(&main, "card routine");
        hasnt(&main, "루틴");
    }
    for (path, route) in [(format!("/?at={AT}"), R_DAY), (format!("/?view=month&at={AT}"), R_MONTH)] {
        let (w, main) = r_main(&path, board().fail(route, 502, json!({"error": "api_down"})));
        assert!(w.seen().iter().any(|p| p == route), "{path}");
        assert!(
            main.contains(
                r#"<section class="card routine"><h2>루틴 <span class="c">-</span></h2><p class="unread" role="status">루틴을 불러오지 못했어요. <a href="">다시 시도</a></p></section>"#
            ),
            "{path}"
        );
        assert!(main.contains(r#"<section class="card task">"#), "{path}");
    }
    let (w, week) = r_main(&format!("/?view=week&at={AT}"), board().fail(R_WEEK, 502, json!({"error": "api_down"})));
    assert!(w.seen().iter().any(|p| p == R_WEEK));
    hasnt(&week, "wm");
    assert_eq!(day_cards(&week).len(), 7);
}

#[test]
fn routines_test_week_marks_only_scheduled_or_done() {
    let (w, main) = r_main(&format!("/?view=week&at={AT}"), board().set(R_WEEK, week_routines()));
    assert!(w.seen().iter().any(|p| p == R_WEEK));
    let want: HashMap<String, Option<(String, String)>> = [
        ("10/26", &["× 피아노", "× 산책"][..]),
        ("10/27", &["산책 놓침", "× 줄넘기"]),
        ("10/28", &["피아노 놓침", "× 산책"]),
        ("10/29", &["산책"]),
        ("10/30", &["피아노", "산책"]),
        ("10/31", &["산책"]),
        ("11/1", &["산책"]),
    ]
    .into_iter()
    .map(|(d, t)| (d.to_owned(), Some((t.join(", "), t.join("|")))))
    .collect();
    assert_eq!(week_marks(&main), want);
    hasnt(&main, "<button");
    in_order(&day_cards(&main)["10/26"], &[r#"<p class="wm""#, "월요일 회의"]);
    let quiet = routines(
        "2026-10-26",
        "2026-11-01",
        vec![routine("r1", "피아노", cells_of(&["free"; 7]), "active"), routine("r3", "줄넘기", cells_of(&["none"; 7]), "paused")],
    );
    let marks = week_marks(&r_main(&format!("/?view=week&at={AT}"), board().set(R_WEEK, quiet)).1);
    assert!(!marks.is_empty() && marks.values().all(Option::is_none), "{marks:?}");
    let css = w.body("/");
    let css = css_of(&css);
    let rule = rule(&css, ".wm");
    for part in ["white-space:nowrap", "overflow:hidden", "text-overflow:ellipsis"] {
        has(rule, part);
    }
}

#[test]
fn routines_test_habit_grid_halves() {
    let mut last = None;
    for (at, (y, m, n), today) in [(AT, (2026, 10, 31), Some(29)), ("2026-02-10", (2026, 2, 28), None)] {
        let days: Vec<Dt> = (1..=n).map(|d| Dt::date(y, m, d)).collect();
        let (lo, hi) = (iso(days[0]), iso(days[days.len() - 1]));
        let mut cells = vec!["done"];
        cells.extend(vec!["free"; days.len() - 1]);
        let piano = routines(&lo, &hi, vec![routine("r1", "피아노", cells_of(&cells), "active")]);
        let r_path = format!("/routines?from={lo}&to={hi}");
        let (w, main) = r_main(
            &format!("/?view=month&at={at}"),
            board().set(format!("/period?from={lo}&to={hi}"), period(&lo, Some(&hi), Some(AT), json!({}))).set(r_path.clone(), piano),
        );
        assert!(w.seen().contains(&r_path), "{at}");
        let tables = habit_tables(&main);
        assert_eq!(tables.len(), 2, "{at}");
        let cls = |d: Dt| {
            let we = if weekday(d) >= 5 { "we" } else { "" };
            let now = if Some(d.ymd().2) == today { "today" } else { "" };
            [we, now].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
        };
        let pair = |a: String, b: String| (a, b);
        for (table, half) in tables.iter().zip([&days[..15], &days[15..]]) {
            assert_eq!(table.len(), 3, "{at}");
            let (numbers, letters, row) = (&table[0], &table[1], &table[2]);
            let mut want = vec![pair(String::new(), String::new())];
            want.extend(half.iter().map(|d| pair(cls(*d), d.ymd().2.to_string())));
            assert_eq!(numbers, &want, "{at}");
            let mut want = vec![pair(String::new(), String::new())];
            want.extend(half.iter().map(|d| pair(cls(*d), "월화수목금토일".chars().nth(weekday(*d) as usize).unwrap().to_string())));
            assert_eq!(letters, &want, "{at}");
            assert_eq!(row[0], pair(String::new(), "피아노".into()), "{at}");
            let marks: Vec<String> = half.iter().map(|d| if d.ymd().2 == 1 { check() } else { String::new() }).collect();
            assert_eq!(row[1..].iter().map(|c| c.1.clone()).collect::<Vec<_>>(), marks, "{at}");
            assert_eq!(row[1..].iter().map(|c| c.0.clone()).collect::<Vec<_>>(), half.iter().map(|d| cls(*d)).collect::<Vec<_>>(), "{at}");
        }
        assert_eq!(tables.iter().map(|t| t[0].len() - 1).collect::<Vec<_>>(), [15, days.len() - 15], "{at}");
        last = Some(w);
    }
    let body = last.unwrap().body("/");
    let css = css_of(&body);
    has(rule(&css, ".habits :is(td,th)"), "width:18px");
    has(rule(&css, ".habits"), "table-layout:fixed");
}

#[test]
fn routines_test_review_spacing() {
    let w = Web::start(board());
    let body = w.body("/");
    let css = css_of(&body);
    let habit = rule(&css, ".habits :is(td,th)");
    has(habit, "width:18px");
    has(habit, "min-width:1.6em");
    has(habit, "line-height:1.8");
    has(rule(&css, ".habits"), "table-layout:fixed");
    hasnt(&css, "overflow-x:hidden");
    let chips = rule(&css, ".chips");
    has(chips, "flex-wrap:wrap");
    has(chips, "row-gap:.15em");
    has(chips, "column-gap:.3em");
    has(rule(&css, r#"form.fill[data-type="볼트 노트"]"#), "row-gap:.2em");
    // `@media \(max-width:767px\)\{(.*)\}\s*$`: 처음 그 머리부터 끝의 `}` 앞까지
    let head = "@media (max-width:767px){";
    let tail = css[css.find(head).unwrap() + head.len()..].trim_end();
    let phone = tail.strip_suffix('}').unwrap();
    has(phone, r#"form.fill[data-type="볼트 노트"] label>span{padding-right:.45em}"#);
    has(phone, PHONE_NAV);
    has(rule(&css, ".week .day ul.log>li"), "line-height:1.75");
}

/// `mark[c]`. 바뀌지 않은 `pages.MARKS` 로 칸을 그린 모양.
fn mark_of(cell: &Value) -> String {
    match cell.as_str().unwrap() {
        "done" => check(),
        "missed" => MISS.into(),
        "due" => "•".into(),
        _ => String::new(),
    }
}

#[test]
fn routines_test_habit_grid_rows() {
    let main = r_main(&format!("/?view=month&at={AT}"), board().set(R_MONTH, month_routines())).1;
    in_order(
        &main,
        &[
            r#"<section class="card event">"#,
            &format!(r#"<section class="card routine"><h2>루틴 <span class="c">3</span>{}</h2>"#, settings_link()),
            r#"<section class="card task">"#,
        ],
    );
    let tables = habit_tables(&main);
    let rows: Vec<Vec<(String, Vec<String>)>> = (0..3)
        .map(|n| tables.iter().map(|t| (t[2 + n][0].1.clone(), t[2 + n][1..].iter().map(|c| c.1.clone()).collect())).collect())
        .collect();
    for (got, (label, cells)) in rows.iter().zip([("피아노", piano_oct()), ("산책", old_walk()), ("산책", new_walk())]) {
        let marks: Vec<String> = cells.as_array().unwrap().iter().map(mark_of).collect();
        assert_eq!(got, &[(label.to_owned(), marks[..15].to_vec()), (label.to_owned(), marks[15..].to_vec())]);
    }
    assert_eq!(rows[0][0].1[4], check());
    assert_eq!(rows[0][0].1[8], MISS);
    hasnt(&main, "줄넘기");
    assert_eq!(tables.iter().map(Vec::len).collect::<Vec<_>>(), [5, 5]);
}

/// 실행 파일이 그린 세 화면(그날, 주간, 월간)이
/// 바뀌지 않은 표 `{"done": "×", "missed": 색만 있는 빈 칸, "due": "•", "free": "", "none": ""}` 대로 그려졌는지 본다
/// 단, 그날 루틴 단추와 주간 칸에서 「해야 함」은 표시 없이 이름만 둔다(2026-11-09). 월간 표 칸은 `•` 그대로다.
/// (`test_marks_table` 이 표를 바꿔 보던 자리를 기본 표로 본다).
#[test]
fn routines_test_unchanged_marks_draw_like_python() {
    let two =
        routines(AT, AT, vec![routine("r1", "피아노", cells_of(&["done"]), "active"), routine("r2", "산책", cells_of(&["due"]), "active")]);
    let day = r_main(&format!("/?at={AT}"), board().set(R_DAY, two)).1;
    let week = r_main(&format!("/?view=week&at={AT}"), board().set(R_WEEK, week_routines())).1;
    let month = r_main(&format!("/?view=month&at={AT}"), board().set(R_MONTH, month_routines())).1;
    has(&day, routine_card(2, &[chk("r1", "피아노", AT, &check(), true, false, false), chk("r2", "산책", AT, "", false, false, false)]));
    let marks = week_marks(&week);
    assert_eq!(marks["10/28"].as_ref().unwrap().1, "피아노 놓침|× 산책"); // 루틴마다 칸 하나(2026-11-09)
    assert_eq!(marks["10/30"].as_ref().unwrap().1, "피아노|산책"); // 주간 칸에서 「해야 함」은 표시 없이 이름만
    let tables = habit_tables(&month);
    assert_eq!(tables[0][2][5], (String::new(), check()));
    assert_eq!(tables[0][2][2], (String::new(), MISS.to_owned()));
    assert_eq!(tables[1][2][15], (String::new(), "•".to_owned()));
}

#[test]
fn routines_test_daily_line_skips_routine() {
    let walked = json!({"id": 51, "type": "루틴", "title": format!("루틴 {AT}"), "day": AT, "version": 3,
                        "fields": [{"name": "r1", "label": "피아노"}, {"name": "r2", "label": "산책"}], "props": {"r1": "했음"}});
    let main = r_main(&format!("/?at={AT}"), daily_routes(&[weather(json!({"오전": "맑음"})), walked], None).set(R_DAY, day_routines())).1;
    has(&main, weather_form(&[("오전", "맑음")]));
    hasnt(&main, r#"name="r1""#);
    hasnt(&main, r#"name="r2""#);
    hasnt(&main, r#"data-type="루틴""#);
    hasnt(&main, "item/51");
    has(&main, r#"<a class="chip" href="/notes">노트 오늘 4</a>"#);
    hasnt(&main, r#"class="card note""#);
    has(&main, r#"<section class="card routine">"#);
}

#[test]
fn routines_test_routine_names_escaped() {
    let evil = r#"<b>굵게</b>""#;
    let shown = "&lt;b&gt;굵게&lt;/b&gt;&quot;";
    let main =
        r_main(&format!("/?at={AT}"), board().set(R_DAY, routines(AT, AT, vec![routine("r1", evil, cells_of(&["due"]), "active")]))).1;
    has(&main, routine_card(1, &[chk("r1", shown, AT, "", false, false, false)]));
    let week = r_main(
        &format!("/?view=week&at={AT}"),
        board().set(R_WEEK, routines("2026-10-26", "2026-11-01", vec![routine("r1", evil, cells_of(&["due"; 7]), "active")])),
    )
    .1;
    has(&week, format!(r#"<p class="wm" title="{shown}"><span>{shown}</span></p>"#));
    let month = r_main(
        &format!("/?view=month&at={AT}"),
        board().set(R_MONTH, routines("2026-10-01", "2026-10-31", vec![routine("r1", evil, piano_oct(), "active")])),
    )
    .1;
    has(&month, format!(r#"<th title="{shown}">{shown}</th>"#));
    for page in [&main, &week, &month] {
        hasnt(page, "<b>굵게");
    }
}

#[test]
fn routines_test_no_inline_handlers() {
    let w = Web::start(board().set(R_DAY, day_routines()).set(R_WEEK, week_routines()).set(R_MONTH, month_routines()));
    for local in [true, false] {
        for path in [format!("/?at={AT}"), format!("/?view=week&at={AT}"), format!("/?view=month&at={AT}")] {
            let r = w.send(&path, local, "GET", &[]);
            let (body, policy) = (r.text(), r.header("Content-Security-Policy").unwrap_or("").to_owned());
            assert_eq!(body.matches("<script").count(), 2, "{path}"); // 머리의 움직임 글(motion.js)과 그 화면의 글
            assert!(policy.contains("script-src 'self';") && !script_of(&body).is_empty(), "{path} {policy}");
            assert!(!inline_code(&body, false), "{path}");
            assert!(!body.contains("onclick"), "{path}");
        }
    }
    has(w.body(&format!("/?at={AT}")), r#"class="chk"#);
}

#[test]
fn routines_test_routines_page_rows() {
    let (w, main) = r_main("/routines", board().set("/routines", settings()));
    assert!(w.seen().iter().any(|p| p == "/routines"));
    let forms = routine_forms(&main);
    let heads: Vec<(&str, &str)> = forms.iter().map(|f| (f.0.as_str(), f.1.as_str())).collect();
    assert_eq!(
        heads,
        [
            ("", r#" data-key="r1" data-version="7" data-days="1,5""#),
            ("", r#" data-key="r2" data-version="7" data-days="1,2,3,4,5,6,7""#),
            ("", r#" data-key="r3" data-version="7" data-days="""#),
            (" new", r#" data-version="7" data-days="""#)
        ]
    );
    hasnt(&main, "걷기");
    let lines: Vec<String> = forms[..3].iter().map(|f| form_line(&f.2)).collect();
    // 요일은 눌린 요일 단추(data-days)가 말해 줄에 다시 적지 않는다
    assert_eq!(lines, ["피아노 10/15부터", "산책 9/14부터", "줄넘기 쉼, 10/22부터"]);
    let acts = |body: &str| {
        let head = r#"<button type="button" data-act=""#;
        let mut out = Vec::new();
        for (i, _) in body.match_indices(head) {
            let s = &body[i + head.len()..];
            let n = s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len());
            let Some(r) = s[n..].strip_prefix(r#"">"#) else { continue };
            let Some(e) = r.find('<') else { continue };
            if n > 0 && e > 0 && r[e..].starts_with("</button>") {
                out.push((s[..n].to_owned(), r[..e].to_owned()));
            }
        }
        out
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let live = vec![pair("pause", "쉬기"), pair("remove", "삭제")];
    assert_eq!(
        forms.iter().map(|f| acts(&f.2)).collect::<Vec<_>>(),
        [live.clone(), live, vec![pair("resume", "다시 하기"), pair("remove", "삭제")], vec![]]
    );
    in_order(&main, &["<h1>루틴</h1>", r#"data-key="r1""#, r#"data-key="r2""#, r#"data-key="r3""#, r#"<form class="routine new""#]);
    has(&forms[3].2, r#"<button class="save">추가</button>"#);
    let only_ended = with(&settings(), json!({"routines": [settings()["routines"][3]]}));
    let none = r_main("/routines", board().set("/routines", only_ended)).1;
    assert_eq!(routine_forms(&none).into_iter().map(|f| f.0).collect::<Vec<_>>(), [" new"]);
}

/// `re.findall(r"<button[^>]*>([^<]+)</button>", body)`.
fn button_texts(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, _) in body.match_indices("<button") {
        let s = &body[i + "<button".len()..];
        let Some(j) = s.find('>') else { continue };
        let r = &s[j + 1..];
        let Some(e) = r.find('<') else { continue };
        if e > 0 && r[e..].starts_with("</button>") {
            out.push(r[..e].to_owned());
        }
    }
    out
}

/// `re.findall(r'<button type="button" data-d="(\d)" aria-pressed="(true|false)">(.)</button>', body)`.
fn day_buttons(body: &str) -> Vec<(String, String, String)> {
    let head = r#"<button type="button" data-d=""#;
    let mut out = Vec::new();
    for (i, _) in body.match_indices(head) {
        let s = &body[i + head.len()..];
        let mut cs = s.chars();
        let Some(d) = cs.next().filter(char::is_ascii_digit) else { continue };
        let Some(r) = cs.as_str().strip_prefix(r#"" aria-pressed=""#) else { continue };
        let (pressed, r) = match (r.strip_prefix(r#"true">"#), r.strip_prefix(r#"false">"#)) {
            (Some(r), _) => ("true", r),
            (None, Some(r)) => ("false", r),
            _ => continue,
        };
        let mut cs = r.chars();
        let Some(c) = cs.next().filter(|c| *c != '\n') else { continue };
        if cs.as_str().starts_with("</button>") {
            out.push((d.to_string(), pressed.to_owned(), c.to_string()));
        }
    }
    out
}

#[test]
fn routines_test_routines_page_controls() {
    let (w, main) = r_main("/routines", board().set("/routines", settings()));
    let forms = routine_forms(&main);
    let week: Vec<String> = "월화수목금토일".chars().map(String::from).collect();
    for (f, pressed) in forms.iter().zip([vec![1, 5], (1..=7).collect(), vec![], vec![]]) {
        let body = &f.2;
        let want: Vec<(String, String, String)> = (1..=7)
            .map(|n| (n.to_string(), if pressed.contains(&n) { "true" } else { "false" }.to_owned(), week[n as usize - 1].clone()))
            .collect();
        assert_eq!(day_buttons(body), want);
        let mut first = week.clone();
        first.push("매일".into());
        assert_eq!(button_texts(body)[..8], first[..]);
        has(body, r#"<button type="button" class="every">매일</button>"#);
        assert!(body.starts_with(r#"<input type="text" name="label" maxlength="40" "#), "{body}");
        assert!(body.ends_with(r#"<p class="said" role="status"></p>"#), "{body}");
    }
    assert_eq!(button_texts(&forms[0].2)[8..], ["저장", "쉬기", "삭제"]);
    has(&forms[0].2, r#"<input type="text" name="label" maxlength="40" value="피아노" "#);
    has(&forms[3].2, r#"placeholder="루틴 추가 | 물 마시기" aria-label="새 루틴 이름""#);
    let body = w.body("/routines");
    let css = css_of(&body);
    // `form\.routine :is\(input,button\)[^{]*\{([^}]*)\}`
    let after = &css[css.find("form.routine :is(input,button)").unwrap()..];
    let rule = between(after, "{", "}").unwrap();
    for part in ["font-size:var(--fs-input)", "min-height:var(--ctl-l)"] {
        has(rule, part);
    }
}

#[test]
fn routines_test_routines_link() {
    let day = r_main(&format!("/?at={AT}"), board().set(INBOX_API, inbox_view(AT)).set(R_DAY, day_routines())).1;
    has(&day, format!(r#"<section class="card routine"><h2>루틴 <span class="c">2</span>{}</h2>"#, settings_link()));
    let (w, month) = r_main(&format!("/?view=month&at={AT}"), board().set(R_MONTH, month_routines()).set("/routines", settings()));
    has(&month, format!(r#"<section class="card routine"><h2>루틴 <span class="c">3</span>{}</h2>"#, settings_link()));
    for path in ["/".to_owned(), format!("/?view=month&at={AT}"), "/routines".into()] {
        let (code, body) = w.get(&path);
        assert_eq!(code, 200, "{path}");
        assert!(!between(&body, "<nav>", "</nav>").unwrap().contains("/routines"), "{path}");
    }
}

#[test]
fn routines_test_routines_page_escapes() {
    let evil = r#"<b>굵게</b>""#;
    let w = Web::start(
        board().set("/routines", with(&settings(), json!({"routines": [setting("r1", evil, json!([1]), "2026-10-15", "active")]}))),
    );
    for local in [true, false] {
        let r = w.send("/routines", local, "GET", &[]);
        let (body, policy) = (r.text(), r.header("Content-Security-Policy").unwrap_or("").to_owned());
        assert_eq!(r.status, 200);
        has(&body, r#"value="&lt;b&gt;굵게&lt;/b&gt;&quot;""#);
        hasnt(&body, "<b>굵게");
        assert_eq!(body.matches("<script").count(), 2); // 머리의 움직임 글(motion.js)과 그 화면의 글
        assert!(policy.contains("script-src 'self';") && !script_of(&body).is_empty(), "{policy}");
        assert!(!inline_code(&body, true), "{local}");
    }
}

/// 주간 리뷰(2026-11-27): 그 주에 끝낸 일, 지금 밀린 일, 검토할 프로젝트, 그 주의 회고를 한 장에 모은다.
/// 밀린 일과 프로젝트 검토는 지금의 상태라 이번 주에만 있고, 앞날의 주는 없는 화면이다.
#[test]
fn views_test_weekly_review_gathers_the_week() {
    let task = |id: i64, title: &str, over: Value| {
        item(id, title, with(&json!({"no": id, "blocked": false, "overdue": false, "done_at": null, "done_by": null}), over))
    };
    let week = period(
        "2026-10-26",
        Some("2026-11-01"),
        Some("2026-10-29"),
        json!({"tasks": [ptask(1, "끝낸 일 하나", "2026-10-27", json!({"status": "done", "done_at": "2026-10-28T21:05:00+09:00"})), ptask(2, "아직인 일", "2026-10-28", json!({}))]}),
    );
    let day = with(
        &today(),
        json!({"date": "2026-10-29", "tasks": [task(3, "밀린 일 하나", json!({"overdue": true, "day": "2026-10-20"})), task(4, "오늘 일", json!({"day": "2026-10-29"}))]}),
    );
    let retro = |id: i64, title: &str, day: &str| with(&said(), json!({"id": id, "title": title, "day": day, "excerpt": ""}));
    let notes =
        json!({"total": 2, "tags": [], "items": [retro(50, "이번 주 회고", "2026-10-28"), retro(51, "지난 주 회고", "2026-10-21")]});
    let last = period("2026-10-19", Some("2026-10-25"), Some("2026-10-29"), json!({}));
    let w = Web::start(
        board()
            .set(WEEK_PATH, week)
            .set("/day?date=2026-10-29", day)
            .set("/period?from=2026-10-19&to=2026-10-25", last)
            .set("/items?kind=note&tag=%ED%9A%8C%EA%B3%A0&limit=200", notes),
    );
    w.clock(Some("2026-10-29T10:00:00+09:00"));
    let main = w.main("/review");
    in_order(
        &main,
        &[
            &format!(
                r#"<div class="head">{}<h1>주간 리뷰</h1> <span class="c">10/26 ~ 11/1</span></div>"#,
                arr("/review?at=2026-10-19", "< 이전 주")
            ),
            // 맨 위 요약: 수 한 줄, 요일별 끝낸 일 막대(수요일에 하나), 주간 보기 링크
            r#"<div class="rvsum"><p>끝낸 일 <b>1</b><span class="m"> | </span>밀린 일 <b>1</b><span class="m"> | </span>노트 <b>0</b></p><div class="rvdays">"#,
            r#"aria-label="요일별 끝낸 일 월 0, 화 0, 수 1, 목 0, 금 0, 토 0, 일 0""#,
            &format!(r#"<a class="go" href="/?view=week&amp;at=2026-10-26">주간 보기{}</a></div>"#, icon("chevron-right")),
            "<h2>끝낸 일",
            "끝낸 일 하나",
            "10/28",
            "<h2>밀린 일",
            "밀린 일 하나",
            r#"<a href="/tasks">할 일에서 정리하기</a>"#,
            "검토할 프로젝트",
            "회고",
            // 회고 줄은 줄 전체가 링크다(공용 `.lrows`)
            r#"<li data-move="retro-50"><a class="lr" href="/item/50" rel="noreferrer"><span class="lt">이번 주 회고</span><small>10/28 | "#,
            r#"<a href="/retro">회고 쓰기</a>"#,
        ],
    );
    for absent in ["아직인 일", "오늘 일", "지난 주 회고", "이번 주</a>", "다음 주"] {
        hasnt(&main, absent);
    }
    // 지난 주: 그 주의 회고만 있고, 지금의 상태(밀린 일, 프로젝트 검토)는 없다. 이번 주와 다음 주로 가는 링크가 생긴다
    let past = w.main("/review?at=2026-10-22");
    has(&past, "10/19 ~ 10/25");
    has(&past, "이 주에 끝낸 일이 없어요");
    has(&past, "지난 주 회고");
    has(&past, format!(r#"{}<a class="arr now" href="/review">이번 주</a></div>"#, arr("/review?at=2026-10-26", "다음 주 >")));
    // 지난 주에는 밀린 일 수가 없고, 끝낸 일이 없으면 막대도 없다
    has(&past, r#"<div class="rvsum"><p>끝낸 일 <b>0</b><span class="m"> | </span>노트 <b>0</b></p><a class="go""#);
    for absent in ["밀린 일", "검토할 프로젝트", "이번 주 회고"] {
        hasnt(&past, absent);
    }
    // 앞날의 주와 날짜가 아닌 값은 없는 화면이다. 주간 보기에는 리뷰로 가는 링크가 있다
    assert_eq!([w.get("/review?at=2026-11-05").0, w.get("/review?at=x").0], [404, 404]);
    has(w.main("/?view=week"), r#"<a class="chip" href="/review?at=2026-10-26">주간 리뷰</a>"#);
}

/// 레벨(2026-12-12): 주간·월간 칸 줄 끝에 칸 하나, 주간 리뷰 요약 아래 한 줄. 일간에는 넣지 않는다.
/// 지금의 값이라 오늘이 든 기간에만 있고, API 가 그 길을 모르면(옛 API) 칸도 줄도 없이 그린다.
#[test]
fn views_test_level_sits_on_week_month_and_review_only() {
    let gauge = r#"<svg class="gauge" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true"><rect class="t" width="100" height="4"/><rect width="40" height="4"/></svg>"#;
    let tile = format!(
        r#"<a class="tile" href="/review"><span class="sub">레벨</span><b class="big">22</b><span class="sub">다음까지 60</span>{gauge}</a></div>"#
    );
    let line = format!(
        r#"</div><p class="rvlv">이번 주에 쌓은 것 <b>33</b><span class="m"> | </span>레벨 <b>22</b>{gauge}<span class="m">다음까지 60</span></p>"#
    );
    let routes = || {
        board()
            .set("/period?from=2026-10-19&to=2026-10-25", period("2026-10-19", Some("2026-10-25"), Some("2026-10-29"), json!({})))
            .set("/day?date=2026-10-29", with(&today(), json!({"date": "2026-10-29"})))
            .set("/items?kind=note&tag=%ED%9A%8C%EA%B3%A0&limit=200", json!({"total": 0, "tags": [], "items": []}))
    };
    let w = Web::start(routes().set("/progress", json!({"total": 2240, "per_level": 100, "level": 22, "into": 40, "week": 33})));
    w.clock(Some("2026-10-29T10:00:00+09:00"));
    for path in ["/?view=week", "/?view=month"] {
        has(w.main(path), &tile); // 칸 줄의 맨 끝
    }
    has(w.main("/review"), &line); // 요약 바로 아래
    for path in ["/", "/?view=week&at=2026-10-22", "/review?at=2026-10-22"] {
        let (code, body) = w.get(path);
        assert_eq!(code, 200, "{path}");
        hasnt(main_of(&body), "레벨");
    }
    let old = Web::start(routes());
    old.clock(Some("2026-10-29T10:00:00+09:00"));
    for path in ["/?view=week", "/?view=month", "/review"] {
        let (code, body) = old.get(path);
        assert_eq!(code, 200, "{path}");
        hasnt(main_of(&body), "레벨");
    }
}
