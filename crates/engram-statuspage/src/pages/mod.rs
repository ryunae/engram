//! 화면을 그리는 함수들. 모듈(engram-core `module.rs`)이 가진 화면은 모듈 이름의 폴더(`agent/`, `manuscript/`, `work/`)에 둔다.
//! 묶음 `d` 는 `Value` 사전이고, 그 안의 날짜(`lo`, `hi`)는 ISO 글자다.

#[cfg(feature = "agent")]
mod agent;
mod board;
mod bots;
mod calendar;
mod diff;
mod feed;
mod item;
#[cfg(feature = "ledger")]
mod ledger;
mod libretto;
mod lists;
#[cfg(feature = "manuscript")]
mod manuscript;
mod memory;
mod note_embed;
mod note_tree;
mod notes;
mod project;
mod review;
mod rondo;
mod schedule;
mod sets;
mod shell;
mod status;
mod type_embed;
mod type_table;
mod types;
#[cfg(feature = "work")]
mod work;

use std::cmp::Reverse;
use std::fmt::Display;

use engram_cli::render as cli;
use engram_core::py::slice;
use engram_core::{INBOX, ROUTINE, TRIAGE_TAG, json};
use indexmap::{IndexMap, IndexSet};

use crate::date::{self, Date};
use crate::mdhtml;
use crate::v::{R, Value, at, chars, crash, e, es, get, id_of, int_of, is, items, no_bidi, num, s_of, same, str_of, truthy};
use crate::zone;

#[cfg(feature = "agent")]
pub use agent::*;
pub use board::*;
pub use bots::*;
pub use calendar::*;
pub(crate) use diff::{diff_rows, weave};
pub use item::*;
#[cfg(feature = "ledger")]
pub use ledger::*;
pub use libretto::*;
pub use lists::*;
#[cfg(feature = "manuscript")]
pub use manuscript::*;
pub use memory::*;
pub use note_embed::*;
pub use notes::*;
pub use project::*;
pub use review::*;
pub use rondo::*;
pub use schedule::*;
pub use sets::*;
pub use shell::*;
pub use status::*;
pub use type_embed::*;
pub use type_table::*;
pub use types::*;
#[cfg(feature = "work")]
pub use work::*;

pub const ME: &str = "나";
pub const ASKED: &str = "내가 시킴";
pub const RETRO: &str = "회고";
pub const CANVAS: &str = "캔버스";
pub const OTHER_KINDS: [&str; 5] = ["client", "repo", "area", "person", "place"]; // /projects 에서 프로젝트 탭 말고 따로 받는 종류
pub const HOMES: [&str; 3] = ["project", "client", "repo"];
/// 노트가 사는 곳: 일이 사는 곳에 서랍을 더한다. 할 일의 고르기 칸에는 서랍 줄이 오지 않아(`screen` 의 `HOME_KINDS`) 묶음이 생기지 않는다.
const NOTE_HOMES: [&str; 4] = ["project", "client", "repo", "drawer"];
/// 사람과 장소(088). 일이 사는 곳이 아니라 @ 로 붙는 이름 있는 행이다
pub const WHO_KINDS: [&str; 2] = ["person", "place"];
const NO_HOME: &str = "프로젝트 없음";
const NOTE_TYPES: [&str; 4] = [RETRO, "메모", "지식", "작업일지"];
const NOTE_CHIPS: [&str; 2] = ["메모", "지식"]; // 회고는 노트 화면이 아니라 /retro 에 있다
const IMPORT_NOTE_TYPE: &str = "볼트 노트";
/// 기억 노트의 양식 이름. 쓰기와 수락은 기억 화면에서만 한다.
const MEMORY_TYPE: &str = "기억";
const LONG_BODY: &str = "본문이 길어 화면에서는 수정할 수 없어요. 봇이나 CLI로 수정해 주세요.";
const SAID: &str = r#"<p class="said" role="status"></p>"#;
const SUBKINDS: [(&str, &str); 6] =
    [("project", "프로젝트"), ("area", "영역"), ("client", "거래처"), ("repo", "저장소"), ("person", "사람"), ("place", "장소")];
/// /projects 의 이름. 프로젝트, 영역, 거래처, 저장소, 사람, 장소를 다 아우른다(메뉴, 칸, 제목).
pub const KINDS_PAGE: &str = "분류";
const TASK_STATUSES: [&str; 4] = ["todo", "blocked", "done", "cancelled"];
const CARRY_SHOW: i128 = 1;
const CARRY_WARN: i128 = 3;
/// AI 엔진·effort 의 보이는 이름. AI 담당 화면(agent)과 원고 「맡기기」(manuscript)가 같이 쓴다. 엔진 값은 API(`engram-api` 의 agent.rs)와 같다.
#[cfg(any(feature = "agent", feature = "manuscript"))]
pub const AI_ENGINES: [(&str, &str); 4] = [("off", "끔"), ("grok", "Grok"), ("claude", "Claude"), ("gemini", "Gemini")];
#[cfg(any(feature = "agent", feature = "manuscript"))]
const EFFORT_NAMES: [(&str, &str); 4] = [("low", "낮음"), ("medium", "보통"), ("high", "높음"), ("max", "최대")];

#[cfg(any(feature = "agent", feature = "manuscript"))]
pub fn engine_name(m: &str) -> &str {
    AI_ENGINES.iter().find(|s| s.0 == m).map_or(m, |s| s.1)
}

#[cfg(any(feature = "agent", feature = "manuscript"))]
pub fn effort_name(m: &str) -> &str {
    EFFORT_NAMES.iter().find(|s| s.0 == m).map_or(m, |s| s.1)
}

pub const NAV_ICONS: [(&str, &str); 19] = [
    ("/", "layout-dashboard"),
    ("/inbox", "inbox"),
    ("/tasks", "list-todo"),
    ("/events", "calendar"),
    ("/notes", "file-text"),
    ("/retro", "notebook-pen"),
    ("/tags", "tag"),
    ("/memory", "bookmark"),
    ("/write", "book-open"),
    ("/libretto", "send"),
    ("/projects", "folder"),
    ("/people", "users"),
    ("/canvas", "layout-grid"),
    ("/dev", "git-branch"),
    ("/routines", "repeat"),
    ("/bots", "bot"),
    ("/ai", "sparkles"),
    ("/ledger", "wallet"),
    ("/status", "activity"),
];
/// 기호, 이름, 칸 이름.
const GLYPHS: [(&str, &str, &str); 7] = [
    ("•", "할 일", "open"),
    ("×", "완료", "done"),
    ("•", "취소", "dropped"),
    (">", "밀림", "carried"),
    ("<", "미래로 옮김", "future"),
    ("○", "일정", "event"),
    ("–", "노트", "note"),
];

fn glyph(key: &str) -> R<(&'static str, &'static str, &'static str)> {
    GLYPHS.iter().find(|g| g.2 == key).copied().ok_or_else(|| crash(format!("KeyError: {key}")))
}

fn mark_of(cell: &str) -> R<&'static str> {
    Ok(match cell {
        "done" => "×",
        "missed" => "놓침",
        "due" => "•",
        "free" | "none" => "",
        k => return Err(crash(format!("KeyError: {k}"))),
    })
}

fn overall(s: &Value) -> R<&'static str> {
    match s_of(at(s, "overall")?)? {
        "정상" => Ok("ok"),
        "주의" => Ok("warn"),
        "멈춤" => Ok("stop"),
        k => Err(crash(format!("KeyError: {k}"))),
    }
}

/// `d + timedelta(days=n)`. 1~9999년을 벗어나면 OverflowError 다.
fn plus(d: Date, n: i64) -> R<Date> {
    let got = d.plus(n);
    if (1..=9999).contains(&got.y) { Ok(got) } else { Err(crash("OverflowError: date value out of range")) }
}

/// `d[k]` 를 날짜로.
fn day_at(d: &Value, k: &str) -> R<Date> {
    Date::of(s_of(at(d, k)?)?)
}

/// `datetime.fromisoformat(v).astimezone(KST).date()`.
fn stamp_day(v: &Value) -> R<Date> {
    Ok(date::here_of(s_of(v)?).ok_or_else(|| crash("ValueError: 시각"))?.date)
}

/// `(v or default)`.
fn text_or(v: &Value, default: &str) -> R<String> {
    Ok(if truthy(v) { s_of(v)?.to_owned() } else { default.to_owned() })
}

/// `html.escape(v or "")`.
fn es_or(v: &Value) -> R<String> {
    Ok(e(&text_or(v, "")?))
}

/// `str(v or "")`.
fn str_or(v: &Value) -> String {
    if truthy(v) { str_of(v) } else { String::new() }
}

/// `(v or "")[:5]`.
fn head5(v: &Value) -> R<String> {
    Ok(slice(&text_or(v, "")?, 0, 5))
}

/// `cli.md(s[:10])`.
fn md10(iso: &Value) -> R<String> {
    cli::md(&Value::Str(slice(s_of(iso)?, 0, 10)))
}

fn md_day(d: Date) -> String {
    format!("{}/{}", d.m, d.d)
}

fn weekday_of(d: Date) -> &'static str {
    cli::DAYS[d.weekday() as usize]
}

/// `sep.join(v)`. 글이 아닌 칸이 있으면 TypeError 다.
fn joined(v: &Value, sep: &str) -> R<String> {
    Ok(items(v)?.iter().map(s_of).collect::<R<Vec<_>>>()?.join(sep))
}

/// `sep.join(filter(None, parts))`.
fn some_of(parts: &[&str], sep: &str) -> String {
    parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(sep)
}

/// `sorted(rows, key=key)`. 안정 정렬이다. `reverse=True` 는 `Reverse` 키로 쓴다. 같은 키끼리는 넣은 순서 그대로다.
fn sort_keyed<T, K: Ord>(rows: Vec<T>, key: impl Fn(&T) -> R<K>) -> R<Vec<T>> {
    let mut keyed = rows.into_iter().map(|r| Ok((key(&r)?, r))).collect::<R<Vec<_>>>()?;
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(keyed.into_iter().map(|x| x.1).collect())
}

/// `d.get(k, default)` 인 정수.
fn int_get(d: &Value, k: &str, default: i128) -> R<i128> {
    match cli::get_key(d, k)? {
        Some(v) => num(v),
        None => Ok(default),
    }
}

pub fn short_time(iso: &Value) -> R<String> {
    if !truthy(iso) {
        return Ok("없음".to_owned());
    }
    Ok(match date::here_of(s_of(iso)?) {
        Some(t) => format!("{:02}/{:02} {}", t.date.m, t.date.d, t.hm()),
        None => "읽기 실패".to_owned(),
    })
}

/// 장애 띠. 대시보드에만 있던 장애 알약(열린 장애만)을 대신한다. 문제가 없으면 빈 글이다. 첫 문제를 적고 나머지는 수로 줄인다. 누르면 시스템 화면으로 간다.
/// 줄이 둘 이상이면 모든 줄을 마우스 올림(`title`)과 화면 읽기 글(`aria-label`)에 싣는다. 차례와 가는 자리는 새 화면과 같다(`engram-band`).
pub fn alarm_strip(alarms: &[String]) -> String {
    let lines = engram_band::order(alarms);
    let Some(first) = lines.first() else { return String::new() };
    let href = format!("/status{}", engram_band::anchor(first));
    let title = engram_band::TITLE;
    if lines.len() == 1 {
        return format!(r#"<a class="alarm" href="{href}" role="status"><b>{title}</b><span>{}</span></a>"#, e(first));
    }
    format!(
        r#"<a class="alarm" href="{href}" role="status" title="{}" aria-label="{title}: {}"><b>{title}</b><span>{} 외 {}건</span></a>"#,
        e(&lines.join("\n")),
        e(&lines.join(", ")),
        e(first),
        lines.len() - 1
    )
}

/// 불러오지 못한 자리. 「없음」(빈 상태)과 달리 눈에 띄게 그리고 「다시 시도」를 둔다(2026-11-27).
/// 「다시 시도」는 지금 주소를 다시 여는 링크라 스크립트가 없어도 된다.
pub fn unread(what: &str) -> String {
    format!(r#"<p class="unread" role="status">{what} <a href="">다시 시도</a></p>"#)
}

pub fn icon(name: &str) -> String {
    format!(r##"<svg class="i" aria-hidden="true"><use href="#i-{name}"/></svg>"##)
}

pub fn nav_icon(href: &str) -> String {
    icon(NAV_ICONS.iter().find(|x| x.0 == href).map_or("puzzle", |x| x.1))
}

fn mark_html(cell: &str) -> R<String> {
    // 놓침은 기호 없이 빈 칸에 색만 둔다(동그라미는 일정 전용). 좁은 표 칸이라 글자는 title 로
    Ok(if cell == "missed" { r#"<span class="miss" title="놓침" aria-label="놓침"></span>"#.to_owned() } else { e(mark_of(cell)?) })
}

fn weekday(iso: &str) -> R<&'static str> {
    Ok(weekday_of(Date::of(iso)?))
}

pub fn day_label(iso: &str) -> R<String> {
    let d = Date::of(iso)?;
    Ok(format!("{}월 {}일 {}요일", d.m, d.d, weekday_of(d)))
}

/// `pages.who`. 사람 이름이 글이 아니면 그 값 그대로 돌아온다. `join` 은 끊기고 f-string 은 `None` 을 쓴다.
pub fn who(actor: &Value, said_by: Option<&Value>, owner: &Value) -> Value {
    if actor != owner && !said_by.is_some_and(|s| is(s, "user")) {
        return actor.clone();
    }
    Value::Str(cli::who(actor, said_by, owner, ME))
}

fn who_of(it: &Value, k: &str, said: &str, owner: &Value) -> R<Value> {
    Ok(who(at(it, k)?, Some(get(it, said)?), owner))
}

pub fn made_line(it: &Value, owner: &Value, today: Date) -> R<String> {
    let (stamp, by) = (get(it, "occurred_at")?, get(it, "created_by")?);
    if !(truthy(stamp) && truthy(by)) {
        return Ok(String::new());
    }
    let made = stamp_day(stamp)?;
    let ago = today.since(made);
    let when = if ago > 0 { format!("{ago}일 전") } else { "오늘".to_owned() };
    let name = who(by, Some(get(it, "said_by")?), owner);
    Ok(format!("{}/{} 만든 날 | {when} | {}", made.m, made.d, s_of(&name)?))
}

fn asked(n: i128) -> String {
    if n != 0 { format!(" | {ASKED} {n}") } else { String::new() }
}

fn asked_today(groups: &Value) -> R<String> {
    let mut n = 0;
    for g in items(groups)? {
        n += int_get(g, "asked_today", 0)?;
    }
    Ok(asked(n))
}

fn item_a(it: &Value) -> R<String> {
    if out_of(it)?.is_some() {
        // 외부 달력의 일정은 글 페이지가 없다. 일정 화면의 그날로 간다
        let day = ev_on(it)?;
        return Ok(format!(r#"<a href="/events?m={}&amp;d={}">{}</a>"#, e(&slice(day, 0, 7)), e(day), es(it, "title")?));
    }
    Ok(format!(r#"<a href="/item/{}">{}</a>"#, str_of(at(it, "id")?), es(it, "title")?))
}

/// 전체 가운데 얼마인지 보이는 가로 막대. 화면 정책이 인라인 style 을 막아 길이는 SVG 속성으로 넣는다.
/// 숫자는 늘 옆 글자에 있어 막대는 읽어 주지 않는다. 0 이 아니면 한 칸은 보이게 한다.
fn bar(n: i128, of: i128) -> String {
    let pct = if n <= 0 || of <= 0 { 0 } else { (n * 100 / of).clamp(1, 100) };
    format!(
        r#"<svg class="gauge" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true"><rect class="t" width="100" height="4"/><rect width="{pct}" height="4"/></svg>"#
    )
}

/// 값들의 흐름을 보이는 꺾은선. 가장 큰 값이 맨 위다. 전부 0 이거나 값이 하나면 그리지 않는다.
fn spark(vals: &[i128]) -> String {
    let top = vals.iter().copied().max().unwrap_or(0);
    if vals.len() < 2 || top <= 0 {
        return String::new();
    }
    let said = format!("최근 {}일 {}", vals.len(), vals.iter().map(i128::to_string).collect::<Vec<_>>().join(", "));
    let step = 60 / (vals.len() as i128 - 1);
    let points: Vec<String> =
        vals.iter().enumerate().map(|(i, v)| format!("{},{}", i as i128 * step, 15 - (*v).max(0) * 14 / top)).collect();
    // 끝점은 길이 0 인 선이다. 둥근 끝과 non-scaling-stroke 덕에 가로로 늘어난 그림에서도 둥근 점으로 보인다
    let end = points.last().cloned().unwrap_or_default();
    format!(
        r#"<svg class="spark" viewBox="0 0 60 16" preserveAspectRatio="none" role="img" aria-label="{said}"><title>{said}</title><polyline points="{}"/><polyline class="end" points="{end} {end}"/></svg>"#,
        points.join(" ")
    )
}

/// 꺾은선과 그 뜻 한 줄(「최근 7일 완료 21 | 오늘 3」). 좁은 화면은 `.w` 를 숨겨 「7일 완료 21」만 남긴다. 선이 없으면 글도 없다.
fn spark_said(vals: &[i128], word: &str) -> String {
    let line = spark(vals);
    if line.is_empty() {
        return line;
    }
    format!(
        r#"{line}<span class="spk"><span class="w">최근 </span>{}일 {} {}<span class="w"> | 오늘 {}</span></span>"#,
        vals.len(),
        e(word),
        vals.iter().sum::<i128>(),
        vals.last().copied().unwrap_or(0)
    )
}

/// 날짜별 값 목록의 끝 일곱 날.
fn last7(v: &Value) -> R<Vec<i128>> {
    let all = items(v)?;
    all[all.len().saturating_sub(7)..].iter().map(num).collect()
}

fn mark_as(text: &str, cls: &str) -> String {
    format!(r#"<span class="{}">{}</span>"#, some_of(&["badge", cls], " "), e(text))
}

/// 작업 상태 칩. 이름 하나에 클래스 하나(`state` + 키)이고 개발 보드(devboard.js)의 딱지와 같은 이름이다. 색은 page.css 의 `.state`.
fn state_chip(word: &str) -> String {
    let key = match word {
        "결정 대기" => " decision",
        "막힘" => " blocked",
        "보류" => " hold",
        "검토" => " review",
        "만료" => " expired",
        "진행" => " doing",
        "나를 기다림" => " decision",
        "토큰 없음" => " blocked",
        _ => "",
    };
    format!(r#"<span class="state{key}">{}</span>"#, e(word))
}

fn mark(text: &str) -> String {
    mark_as(text, "")
}

/// 막힌 할 일의 낱말. API 가 붙인 작업 칸 kind(`block_kind`)가 hold 면 보류, decision 이면 결정 대기, 없으면 그냥 막힘이다.
/// 막히지 않은 일은 None. 하루 답(`/day`)은 `blocked`, 기간 답(`/period`)은 `status` 로 막힘을 적는다.
fn blocked_word(it: &Value) -> R<Option<&'static str>> {
    if !(truthy(get(it, "blocked")?) || is(get(it, "status")?, "blocked")) {
        return Ok(None);
    }
    Ok(Some(match get(it, "block_kind")? {
        k if is(k, "hold") => "보류",
        k if is(k, "decision") => "결정 대기",
        _ => "막힘",
    }))
}

/// 아직 끝나지 않은 앞일(API 의 `before`)을 흐린 글 한 토막으로: `앞일: 제목`, 둘 이상이면 `앞일: 제목 외 N`.
/// 폰 폭에서 줄 제목을 밀어내지 않게 앞일 제목은 16자에서 자른다.
fn before_text(it: &Value) -> R<Option<String>> {
    let Ok(list) = items(get(it, "before")?) else { return Ok(None) };
    let Some(first) = list.first() else { return Ok(None) };
    let title = text_or(get(first, "title")?, "제목 없음")?;
    let title: String = if title.chars().count() > 16 { title.chars().take(16).collect::<String>() + "..." } else { title.to_owned() };
    Ok(Some(if list.len() > 1 { format!("먼저 할 일: {title} 외 {}", list.len() - 1) } else { format!("먼저 할 일: {title}") }))
}

/// 할 일 줄 곁 글(`.badge`). 막힌 일이면 맨 앞에 종류 칩(막힘, 보류, 결정 대기. 칩은 이 예외에만), `text`(날짜, 미룸 같은 흐린 글),
/// 그 뒤에 「앞일: 제목」을 세로줄로 잇는다. 셋 다 없으면 빈 글이다. `cls` 는 `hot`(오래 미룸)처럼 곁 글 전체의 색이다.
fn task_badge(it: &Value, text: &str, cls: &str) -> R<String> {
    let chip = blocked_word(it)?.map(state_chip).unwrap_or_default();
    let mut bits: Vec<String> = Vec::new();
    if !text.is_empty() {
        bits.push(text.to_owned());
    }
    bits.extend(before_text(it)?);
    if chip.is_empty() && bits.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(r#"<span class="{}">{}</span>"#, some_of(&["badge", cls], " "), some_of(&[&chip, &e(&bits.join(" | "))], " ")))
}

fn tm(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!(r#"<span class="tm">{}</span>"#, e(text)) }
}

fn typ(kind: &str) -> String {
    let kind = no_bidi(kind);
    if kind.is_empty() { String::new() } else { format!(r#"<span class="typ">{}</span>"#, e(&kind)) }
}

fn note_kind(tags: &Value) -> R<String> {
    let list = items(tags)?;
    if let Some(Value::Str(t)) = list.iter().find(|t| NOTE_TYPES.iter().any(|n| is(t, n))) {
        return Ok(t.clone());
    }
    Ok(match list.first() {
        Some(t) => s_of(t)?.to_owned(),
        None => String::new(),
    })
}

/// 없는 항목 번호는 `Value::Null` 로 준다.
fn bujo_li(key: Option<&str>, title: &str, badge: &str, lead: &str, sub: &str, id: &Value, extra: &str) -> R<String> {
    let (mark_glyph, cls) = match key {
        Some(k) => {
            let g = glyph(k)?;
            (g.0, g.2)
        }
        None => ("", ""),
    };
    let cls = some_of(&[cls, extra], " ");
    let mut attr = if cls.is_empty() { String::new() } else { format!(r#" class="{cls}""#) };
    if !matches!(id, Value::Null) {
        attr += &format!(r#" data-id="{}" tabindex="0""#, int_of(id)?);
    }
    let badge = if badge.is_empty() { "<span></span>" } else { badge };
    Ok(format!(r#"<li{attr}><span class="g">{}</span><span>{lead}{title}{sub}</span>{badge}</li>"#, e(mark_glyph)))
}

/// 일간 할 일 제목 뒤. 프로젝트가 있으면 그 이름, 없으면 영역 이름. 둘 다 없으면 비운다. 봇 이름은 넣지 않는다.
/// 일이 놓인 곳의 이름. 프로젝트가 있으면 프로젝트, 없으면 영역이다.
fn place_of(it: &Value) -> R<&Value> {
    let project = get(it, "project")?;
    Ok(if truthy(project) { project } else { get(it, "area")? })
}

/// 제목과 흐린 곳 이름 사이의 빈칸(반각 폭). 줄이 바뀌면 앞 줄 끝에 남아, 다음 줄 글이 안으로 밀리지 않는다(margin 은 밀린다).
const GAP: &str = "&ensp;";

fn project_tag(it: &Value) -> R<String> {
    let place = place_of(it)?;
    Ok(if truthy(place) { format!("{GAP}<span class=\"pj\">{}</span>", e(s_of(place)?)) } else { String::new() })
}

fn counted(it: &Value) -> R<bool> {
    Ok(int_get(it, "moves", 0)? >= CARRY_SHOW)
}

fn task_row(key: &str, it: &Value, badge: &str, tick: bool, project: bool) -> R<String> {
    let tag = if project { project_tag(it)? } else { String::new() };
    task_row_tagged(key, it, badge, tick, &tag)
}

/// `tag` 는 제목 뒤에 붙일 칩이다(이스케이프를 마친 글). 일간은 그 칩이 프로젝트 화면으로 가는 링크다.
fn task_row_tagged(key: &str, it: &Value, badge: &str, tick: bool, tag: &str) -> R<String> {
    if !tick {
        return bujo_li(Some(key), &(es(it, "title")? + tag), badge, "", "", at(it, "id")?, "");
    }
    let (_, _, cls) = glyph(key)?;
    let (op, label, pressed) = match key {
        "done" => ("reopen", "다시 열기", "true"),
        "dropped" => ("reopen", "다시 열기", "false"),
        _ => ("done", "완료", "false"),
    };
    let btn = format!(r#"<button type="button" class="tick" data-op="{op}" aria-pressed="{pressed}" aria-label="{label}"></button>"#);
    let badge = if badge.is_empty() { "<span></span>" } else { badge };
    Ok(format!(r#"<li class="{cls}" data-id="{}" tabindex="0">{btn}<span>{}{tag}</span>{badge}</li>"#, id_of(it, "id")?, es(it, "title")?))
}

/// 더하기 칸이 띄어쓰기까지 이름으로 읽고 후보로 내도록 건네는 이름들. 최근에 쓴 곳이 앞이다. 인박스 줄(id 없음)은 뺀다.
pub fn project_names(projects: &Value, kinds: &[&str]) -> R<Vec<String>> {
    let mut rows = Vec::new();
    if truthy(projects) {
        for k in kinds {
            let got = get(projects, k)?;
            if truthy(got) {
                for r in items(got)? {
                    if !matches!(get(r, "id")?, Value::Null) {
                        rows.push(r);
                    }
                }
            }
        }
    }
    let rows = sort_keyed(rows, |r| Ok(Reverse(text_or(get(r, "last_at")?, "")?)))?;
    let names = rows.iter().map(|r| Ok(s_of(at(r, "name")?)?.to_owned())).collect::<R<IndexSet<_>>>()?;
    Ok(names.into_iter().collect())
}

/// @ 후보로 건네는 사람과 장소: `data-who="[[이름, 종류], …]"`(최근에 이어진 것이 앞). 없으면 빈 글자다.
pub fn who_attr(projects: &Value) -> R<String> {
    let mut list = Vec::new();
    for k in WHO_KINDS {
        for n in project_names(projects, &[k])? {
            list.push(Value::List(vec![Value::Str(n), Value::str(k)]));
        }
    }
    Ok(if list.is_empty() { String::new() } else { format!(r#" data-who="{}""#, e(&json::dumps(&Value::List(list), false, false))) })
}

/// 할 일 더하기 칸. project 가 있으면(프로젝트 페이지) +이름 없이 쓴 할 일이 그 프로젝트로 간다.
fn add_form(day: Option<&str>, today: Date, projects: &Value, project: Option<&Value>) -> R<String> {
    // 사람, 장소는 일이 사는 곳이 아니다. 그 페이지에서 더한 일은 사는 곳 없이 그 사람(장소)에 잇는다(edit.js 의 data-wname)
    let who = match project {
        Some(p) => WHO_KINDS.iter().any(|k| is(get(p, "subkind").unwrap_or(&Value::Null), k)),
        None => false,
    };
    let label = match project {
        Some(p) if who => format!("이 {} 관련된 할 일 추가 | 내일 전화", if is(get(p, "subkind")?, "place") { "장소와" } else { "사람과" }),
        Some(p) => format!("이 {}에 할 일 추가 | 내일 초안", if is(get(p, "subkind")?, "area") { "영역" } else { "프로젝트" }),
        None if day.is_some_and(|d| !d.is_empty()) => "할 일 추가 | 내일 +프로젝트".to_owned(),
        None => format!("{INBOX}에 추가 | 우유 사기"),
    };
    let mut known = String::new();
    for (k, names) in [("names", project_names(projects, &HOMES)?), ("areas", project_names(projects, &["area"])?)] {
        if !names.is_empty() {
            let list = Value::List(names.into_iter().map(Value::Str).collect());
            known += &format!(r#" data-{k}="{}""#, e(&json::dumps(&list, false, false)));
        }
    }
    known += &who_attr(projects)?;
    let pin = match project {
        Some(p) if who => format!(r#" data-wname="{}""#, es(p, "name")?),
        Some(p) => format!(r#" data-pid="{}" data-pname="{}""#, id_of(p, "id")?, es(p, "name")?),
        None => String::new(),
    };
    Ok(format!(
        r#"<form class="add fields" data-day="{}" data-today="{today}"{known}{pin}><input type="text" name="title" maxlength="200" placeholder="{label}" aria-label="{label}"><p class="hints"></p><p class="parse" role="status"></p>{SAID}</form>"#,
        day.unwrap_or("")
    ))
}

fn log(rows: &[String], empty: &str) -> String {
    if rows.is_empty() { format!(r#"<p class="m">{empty}</p>"#) } else { format!(r#"<ul class="log">{}</ul>"#, rows.concat()) }
}

/// 「전체 ›」처럼 다음 화면으로 가는 이름. 끝 기호를 아이콘으로 그린다.
fn go_label(text: &str) -> String {
    match text.strip_suffix(" >") {
        Some(name) => e(name) + &icon("chevron-right"),
        None => e(text),
    }
}

/// `card` 의 이름 인자들. 안 주면 기본값이다.
#[derive(Default)]
struct Opt<'a> {
    href: Option<&'a str>,
    link: Option<&'a str>,
    head_href: Option<&'a str>,
    tally: &'a str,
    anchor: &'a str,
    bare: bool,
}

const SETTINGS: Opt = Opt { href: Some("/routines"), link: Some("설정 >"), head_href: None, tally: "", anchor: "", bare: false };

fn card(kind: &str, title: &str, count: impl Display, rows: &str) -> String {
    card_opt(kind, title, count, rows, Opt::default())
}

/// `card("kind", ..., bare=True)`. 제목 줄 없이 페이지 머리가 수를 든다.
fn bare(kind: &str, rows: &str) -> String {
    card_opt(kind, "", "", rows, Opt { bare: true, ..Opt::default() })
}

fn to(href: &str) -> Opt<'_> {
    Opt { href: Some(href), ..Opt::default() }
}

/// 카드 하나. bare 면 제목 줄을 그리지 않는다(페이지 제목과 같은 말이 두 번 보이지 않게, page_head 가 수를 든다).
fn card_opt(kind: &str, title: &str, count: impl Display, rows: &str, o: Opt<'_>) -> String {
    let anchor = if o.anchor.is_empty() { String::new() } else { format!(r#" id="{}""#, e(o.anchor)) };
    if o.bare {
        return format!(r#"<section class="card {kind}"{anchor}>{rows}</section>"#);
    }
    let more =
        o.href.map_or(String::new(), |h| format!(r#"<a class="more" href="{}">{}</a>"#, e(h), go_label(o.link.unwrap_or("더보기 >"))));
    let mut heading = format!(r#"{} <span class="c">{}</span>"#, e(title), e(&count.to_string()));
    if let Some(h) = o.head_href {
        heading = format!(r#"<a href="{}">{heading}</a>"#, e(h));
    }
    let side = if o.tally.is_empty() { String::new() } else { format!(r#"<span class="tally">{}</span>"#, e(o.tally)) };
    format!(r#"<section class="card {kind}"{anchor}><h2>{heading}{side}{more}</h2>{rows}</section>"#)
}

// ---- 공용 부품(2026-12-07). 새 모양은 여기와 page.css 「공용 부품」 칸에 두고 화면마다 다시 적지 않는다 ----

/// 상태 알약: 점과 한 낱말. `lv` 는 ok, warn, stop, m(참고) 가운데 하나다. 페이지 머리 제목 옆에 둔다.
pub(crate) fn pill(lv: &str, word: &str) -> String {
    format!(r#"<span class="hpill {lv}">{}</span>"#, e(word))
}

/// 제목 옆에 알약(이미 그린 조각)을 단 페이지 머리.
pub(crate) fn page_head_with(title: &str, side: &str) -> String {
    format!(r#"<div class="head"><h1>{}</h1>{side}</div>"#, e(title))
}

/// 아이콘 줄 하나: 상태 아이콘 상자, 이름, 주의 딱지, 회색 한 줄. `meta` 는 이미 이스케이프한 조각이다.
/// `word` 는 상태 낱말이다. 상자에 읽는 말로 달고, `tag` 이면 이름 옆 딱지로도 보인다(주의, 멈춤처럼 눈에 띄어야 할 때).
pub(crate) struct IRow<'a> {
    pub lv: &'a str,
    /// 그린 아이콘(`icon("이름")`). 이름을 글자로 적어야 스프라이트 시험이 찾는다
    pub icon: String,
    pub word: &'a str,
    pub tag: bool,
    pub name: &'a str,
    pub meta: String,
}

/// 아이콘 줄 목록(`.irows`). 줄마다 상자 안 아이콘은 `lv` 색을 따른다.
pub(crate) fn irows(rows: &[IRow<'_>]) -> String {
    let li: String = rows
        .iter()
        .map(|r| {
            let tag = if r.tag { format!(r#" <span class="pill {}">{}</span>"#, r.lv, e(r.word)) } else { String::new() };
            let meta = if r.meta.is_empty() { String::new() } else { format!("<small>{}</small>", r.meta) };
            format!(
                r#"<li data-lv="{}"><span class="ib" role="img" aria-label="{}">{}</span><div><b>{}</b>{tag}{meta}</div></li>"#,
                r.lv,
                e(r.word),
                r.icon,
                e(r.name)
            )
        })
        .collect();
    format!(r#"<ul class="irows">{li}</ul>"#)
}

/// 링크 줄 하나(`.lrows`). 줄 전체가 링크이고 오른쪽 끝에 화살표만 있다(보기 단추 없음). 링크가 없으면 화살표도 없다.
/// `key` 는 1분 새로 고침 때 같은 줄을 맞추는 열쇠(`data-move`, refresh.js 의 slip), `chip` 은 예외 상태에만 다는 이미 그린 칩,
/// `dim` 은 끝난 줄(제목을 흐리게).
pub(crate) struct LRow {
    pub key: String,
    pub href: Option<String>,
    pub title: String,
    pub chip: String,
    pub meta: Vec<String>,
    pub dim: bool,
}

/// 링크 줄 하나를 그린다. `title` 과 `sub`(이름 아래 흐린 줄, 비면 없다)는 이스케이프를 마친 조각이고 `class` 는 줄의 클래스다.
pub(crate) fn lrow(key: &str, href: Option<&str>, title: &str, sub: &str, class: &str) -> String {
    let sub = if sub.is_empty() { String::new() } else { format!("<small>{sub}</small>") };
    let inner = format!(r#"<span class="lt">{title}</span>{sub}"#);
    let row = match href {
        Some(h) => format!(r#"<a class="lr" href="{}" rel="noreferrer">{inner}{}</a>"#, e(h), icon("chevron-right")),
        None => format!(r#"<div class="lr">{inner}</div>"#),
    };
    let class = if class.is_empty() { String::new() } else { format!(r#" class="{class}""#) };
    format!(r#"<li data-move="{}"{class}>{row}</li>"#, e(key))
}

/// 링크 줄 목록. 바깥 주소(https)는 같은 창에서 열고 주소를 넘기지 않는다.
pub(crate) fn lrows(rows: &[LRow]) -> String {
    let li: String = rows
        .iter()
        .map(|r| {
            let chip = if r.chip.is_empty() { String::new() } else { format!(" {}", r.chip) };
            let title = format!("{}{chip}", e(&r.title));
            lrow(&r.key, r.href.as_deref(), &title, &e(&r.meta.join(" | ")), if r.dim { "dim" } else { "" })
        })
        .collect();
    format!(r#"<ul class="lrows">{li}</ul>"#)
}

/// 표 줄 하나(`.trows`). 노션 표처럼 칸이 있는 목록이다. 줄 전체가 `href` 로 가는 링크이고(제목 링크가 줄을 덮는다)
/// 오른쪽 끝에 화살표만 있다. `chip` 은 예외 상태에만 다는 이미 그린 칩, `title` 은 글, `cells` 는 이스케이프를 마친 칸들이다.
/// 칸 안의 바깥 링크(결과 주소)는 줄 링크 위에 떠서 따로 눌린다. `tuck` 이면 접힌 줄이다(`trows` 의 「그 밖 N」).
pub(crate) struct TRow {
    pub key: String,
    pub href: String,
    pub chip: String,
    pub title: String,
    pub cells: Vec<String>,
    pub tuck: bool,
}

/// 표 줄 목록. `class` 가 칸 너비를 정한다(page.css `.trows.<class>`). `head` 는 제목 칸 다음 칸들의 이름이고
/// 768 이상에서 맨 위 한 줄로 보인다. 768 아래에서는 칸 이름 줄이 없고 칸들이 제목 아래 한 줄에 세로줄로 이어진다.
/// 접힌 줄이 있으면 `more` 가 「그 밖 N」 스위치의 id 다(빈 details, 새로 고쳐도 열린 채 남는다).
pub(crate) fn trows(class: &str, head: &[&str], rows: &[TRow], more: &str) -> String {
    let th: String = head.iter().map(|h| format!("<span>{}</span>", e(h))).collect();
    let li: String = rows
        .iter()
        .map(|r| {
            let chip = if r.chip.is_empty() { String::new() } else { format!("{} ", r.chip) };
            let cells: String = r.cells.iter().map(|c| format!("<span>{c}</span>")).collect();
            format!(
                r#"<li data-move="{}"{}><span class="trn">{chip}<a href="{}">{}</a></span><span class="trc">{cells}</span>{}</li>"#,
                e(&r.key),
                if r.tuck { r#" class="tuck""# } else { "" },
                e(&r.href),
                e(&r.title),
                icon("chevron-right")
            )
        })
        .collect();
    let folded = rows.iter().filter(|r| r.tuck).count();
    let more = if folded == 0 || more.is_empty() {
        String::new()
    } else {
        format!(r#"<details id="{}" class="moresw"><summary>{folded}개 더보기</summary></details>"#, e(more))
    };
    format!(
        r#"<ul class="trows {}"><li class="th" aria-hidden="true"><span>이름</span><span class="trc">{th}</span></li>{li}</ul>{more}"#,
        e(class)
    )
}

/// 켜고 끄기 단추(공용 부품). `role="switch"` 와 `aria-checked` 가 지금 상태다. 누르면 edit.js 가 동작 door 를 보낸다(`data-door` 는 연결 이름).
/// 누르는 자리는 --ctl 높이이고 그림(막대와 동그라미)은 page.css `button.sw` 가 그린다.
pub(crate) fn switch(door: &str, label: &str, on: bool) -> String {
    format!(
        r#"<button type="button" class="sw" role="switch" aria-checked="{on}" aria-label="{}" data-door="{}"></button>"#,
        e(label),
        e(door)
    )
}

/// 하루 한 칸 상태 띠(`.ustrip`). `days` 는 오래된 날부터 (칸 class, 칸 설명). 띠를 누르면 `body` 가 아래로 펼쳐진다.
/// 칸 하나는 44px 보다 작아 띠 전체가 누름 대상이다.
pub(crate) fn ustrip(name: &str, now: (&str, &str), days: &[(&str, String)], ends: (&str, &str), summary: &str, body: &str) -> String {
    let cells: String = days.iter().map(|(cls, title)| format!(r#"<li class="{cls}" title="{}"></li>"#, e(title))).collect();
    // 낱말이 비었으면(정상) 이름만 둔다
    let word = if now.1.is_empty() { String::new() } else { format!(r#"<span class="{}">{}</span>"#, now.0, e(now.1)) };
    format!(
        r#"<details class="ustrip"><summary><span class="uh"><b>{}</b>{word}</span><ol class="ubars" aria-label="{}">{cells}</ol><span class="ux"><span>{}</span><span>{}</span><span>{}</span></span></summary>{body}</details>"#,
        e(name),
        e(summary),
        e(ends.0),
        e(summary),
        e(ends.1)
    )
}

/// 숫자 칸 묶음(`.stats`): 칸마다 이름, 큰 숫자, 아래 한 줄. 칸 사이는 점선이다. 값과 아래 줄은 이미 그린 조각이다.
#[cfg(feature = "ledger")]
pub(crate) fn stats(cells: &[(&str, String, String)]) -> String {
    let inner: String = cells.iter().map(|(name, value, note)| format!(r#"<div><small>{}</small>{value}{note}</div>"#, e(name))).collect();
    format!(r#"<div class="stats">{inner}</div>"#)
}

/// 줄 아래 펼치는 칸(`.panel`): 굵은 이름과 닫기 단추가 있는 머리, 그 아래 `body`(이미 그린 조각). 처음에는 숨겨 둔다.
/// 여는 단추는 화면 쪽 스크립트가 `hidden` 을 뗀다. 닫기(`.px`)는 edit.js 가 모든 `.panel` 에 똑같이 건다.
pub(crate) fn panel(cls: &str, name: &str, attrs: &str, body: &str) -> String {
    format!(
        r#"<section class="panel {cls}"{attrs} hidden aria-label="{0}"><div class="phead"><b>{0}</b><button type="button" class="px" aria-label="닫기" title="닫기">{1}</button></div>{body}</section>"#,
        e(name),
        icon("x")
    )
}

/// 요약 한 줄(`.sumline`): 이름과 숫자 몇 쌍, 그 줄 끝에 주 단추 하나(`act`, 이미 그린 조각, 없으면 빈 글).
/// 숫자는 이미 그린 조각이다. 폰에서는 단추가 아래 줄 전체 폭으로 내려간다.
#[cfg(feature = "ledger")]
pub(crate) fn sumline(cells: &[(&str, String)], act: &str) -> String {
    let dl: String = cells.iter().map(|(name, value)| format!("<div><dt>{}</dt><dd>{value}</dd></div>", e(name))).collect();
    format!(r#"<div class="sumline"><dl>{dl}</dl>{act}</div>"#)
}

/// 묶음(`.grp`): 머리(굵은 이름, 회색 한 줄, 오른쪽 값)를 누르면 안의 줄(`body`)이 펼쳐진다.
/// 선은 바깥일수록 진하다: 구역 제목 선(`--line-head`) > 묶음 테두리(`--line-1`) > 안 줄 사이(`--line-3`).
/// `meta`·`side`·`body` 는 이미 그린 조각, `attrs` 는 앞에 빈칸을 둔 속성 조각이다.
#[cfg(feature = "ledger")]
pub(crate) fn grp(name: &str, meta: &str, side: &str, body: &str, open: bool, attrs: &str) -> String {
    format!(
        r#"<details class="grp"{attrs}{}><summary><span class="gw"><b>{}</b><small>{meta}</small></span><span class="gs">{side}</span></summary><div class="gb">{body}</div></details>"#,
        if open { " open" } else { "" },
        e(name)
    )
}

/// 목록 안 묶음 머리(`.ghead`): 굵은 이름, 회색 한 줄, 오른쪽 값. 접지 않는 묶음(날짜별 목록 등)의 머리다.
/// 머리 위 선은 --line-1, 그 아래 줄 사이는 --line-3 이라 묶음 경계가 줄 경계보다 진하다. `meta`·`side` 는 이미 그린 조각이다.
#[cfg(feature = "ledger")]
pub(crate) fn ghead(name: &str, meta: &str, side: &str) -> String {
    format!(r#"<div class="ghead"><span class="gw"><b>{}</b><small>{meta}</small></span><span class="gs">{side}</span></div>"#, e(name))
}

/// 줄 아래 고치기(`.rowfix`): 한 줄 요약(날짜, 굵은 이름과 회색 한 줄, 오른쪽 금액)을 누르면 그 줄 바로 아래에 `body` 가 펼쳐진다.
/// 묶음(`grp`) 안에 쌓아 쓴다. `meta`·`amount`·`body` 는 이미 그린 조각, `attrs` 는 앞에 빈칸을 둔 속성 조각이다.
#[cfg(feature = "ledger")]
pub(crate) fn rowfix(day: &str, name: &str, meta: &str, amount: &str, body: &str, attrs: &str) -> String {
    format!(
        r#"<details class="rowfix"{attrs}><summary><span class="rd">{}</span><span class="rw"><b>{}</b><small>{meta}</small></span><span class="ra">{amount}</span></summary><div class="rb">{body}</div></details>"#,
        e(day),
        e(name)
    )
}

/// 읽기만 하는 글 칸과 복사 단추 한 줄(`.copyrow`). 값은 스크립트가 넣는다. 복사(`button.ccopy`)는 edit.js 가 앞 칸의 값을 옮긴다.
pub(crate) fn copy_row(label: &str) -> String {
    format!(
        r#"<div class="copyrow"><input type="text" readonly aria-label="{}" value=""><button type="button" class="ccopy">{}복사</button></div>"#,
        e(label),
        icon("copy")
    )
}

/// 목록 페이지의 머리. 제목 옆에 그 페이지 카드의 수를 단다(카드는 제목 줄 없이 bare 로).
fn page_head(title: &str, count: impl Display) -> String {
    let count = count.to_string();
    let c = if count.is_empty() { String::new() } else { format!(r#" <span class="c">{}</span>"#, e(&count)) };
    format!(r#"<div class="head"><h1>{}</h1>{c}</div>"#, e(title))
}

/// 노트 목록·찾기의 미리보기 한 줄. 링크와 마크다운 표기는 글자만 두고, 제목을 되풀이하는 앞부분은 낱말이 끝나는 자리에서만 뗀다
/// (봇 노트 제목은 본문 첫 줄을 자른 것이다).
fn ex_span(it: &Value) -> R<String> {
    let ex = at(it, "excerpt")?;
    if !truthy(ex) {
        return Ok(String::new());
    }
    let ex = mdhtml::plain_line(&mdhtml::wiki_plain(s_of(ex)?));
    let title = get(it, "title")?;
    let title = if truthy(title) { s_of(title)? } else { "" };
    let cut = title.strip_suffix("...").or_else(|| title.strip_suffix('\u{2026}')).unwrap_or(title); // 말줄임표만. 앞 마침표는 본문이다
    let rest = match ex.strip_prefix(cut) {
        Some(r) if !cut.is_empty() && !r.starts_with(char::is_alphanumeric) => r.trim_start(),
        _ => &ex,
    };
    Ok(if rest.is_empty() { String::new() } else { format!(r#"<span class="ex">{}</span>"#, e(rest)) })
}

fn render_cut(it: &Value) -> R<String> {
    Ok(mdhtml::render(s_of(at(it, "body")?)?, None, false, truthy(get(it, "body_cut")?), "..."))
}

pub fn note_li(it: &Value, owner: &Value, when: Option<String>) -> R<String> {
    let first = match when.filter(|w| !w.is_empty()) {
        Some(w) => w,
        None => cli::hm(at(it, "occurred_at")?)?,
    };
    let name = who_of(it, "created_by", "said_by", owner)?;
    // 제목은 제 칸(.wt) 안에서 줄을 바꾸고 날짜·이름은 오른쪽에 남는다(/bots 작업 줄과 같은 모양)
    Ok(format!(r#"<li class="wrow"><span class="wt">{}</span>{}</li>"#, item_a(it)?, wmeta(&[&first, s_of(&name)?])))
}

/// 줄 오른쪽의 흐린 글(날짜, 담당, 태그). 세로줄로 이은 글(「나 | mybot이 넣음」)도 칸으로 나눈다. `.wrow` 줄 안에서 쓴다.
fn wmeta(parts: &[&str]) -> String {
    let spans: String = parts.iter().flat_map(|p| p.split(" | ")).map(|p| format!("<span>{}</span>", e(p))).collect();
    format!(r#"<span class="wmeta">{spans}</span>"#)
}

fn listed<T>(rows: &[T], li: impl Fn(&T) -> R<String>, empty: &str) -> R<String> {
    if rows.is_empty() {
        return Ok(format!(r#"<p class="m">{empty}</p>"#));
    }
    Ok(format!("<ul>{}</ul>", rows.iter().map(li).collect::<R<Vec<_>>>()?.concat()))
}

/// 일정 줄의 날. 여러 날 일정은 걸친 날마다 줄이 오고 그 줄의 날이 `on` 이다. 하루 일정은 `day` 다.
fn ev_on(ev: &Value) -> R<&str> {
    let on = get(ev, "on")?;
    s_of(if truthy(on) { on } else { at(ev, "day")? })
}

/// 외부 달력(`outside.rs`)의 일정이면 그 달력 이름.
fn out_of(ev: &Value) -> R<Option<&str>> {
    Ok(match get(ev, "out")? {
        Value::Str(name) => Some(name),
        _ => None,
    })
}

/// 달력 색의 class(앞에 빈칸 하나). Engram 일정이면 빈 글이다.
fn hue_cls(ev: &Value) -> R<String> {
    Ok(if out_of(ev)?.is_some() { format!(" ca{}", int_of(at(ev, "hue")?)?) } else { String::new() })
}

/// 마우스를 올렸을 때 제목 뒤에 적는 달력 이름.
fn out_word(ev: &Value) -> R<String> {
    Ok(out_of(ev)?.map_or(String::new(), |name| format!(" | {}", e(name))))
}

/// 전날부터 이어지는 여러 날 일정의 줄인가.
fn ev_cont(ev: &Value) -> R<bool> {
    Ok(matches!(cli::multi_day(ev)?, Some((n, _)) if n > 1))
}

/// 하루 안 차례: 이어지는 일정이 먼저, 그다음 시작 시각(없으면 종일이 먼저), 번호.
fn ev_key(ev: &Value) -> R<(String, i128)> {
    let start = if ev_cont(ev)? { String::new() } else { text_or(at(ev, "starts_at")?, "")? };
    Ok((start, num(at(ev, "id")?)?))
}

/// 일정 시각 칸 글. 하루 일정은 시작 시각만(없으면 빈 글), 여러 날 일정은 `cli::span` 이다(15:00~, 종일, ~11:00).
fn ev_lead(ev: &Value) -> R<String> {
    if cli::multi_day(ev)?.is_some() { cli::span(ev) } else { head5(at(ev, "starts_at")?) }
}

/// 제목 뒤 여러 날 표시(` (~12/13 11:00)`, ` (2/3일째)`, ` (끝)`)와 반복 규칙(`매주 월·수`), 외부 달력의 이름. 한 번짜리 하루 일정은 빈 글이다.
fn ev_tail(ev: &Value) -> R<String> {
    let t = cli::span_tail(ev)?;
    let mut out = if t.is_empty() { String::new() } else { format!(r#"<span class="evspan">{}</span>"#, e(&t)) };
    if let Some(rule) = cli::repeat_of(ev)? {
        out += &format!(r#"<span class="evspan">{}</span>"#, e(&cli::repeat_text(rule)?));
    }
    if let Some(name) = out_of(ev)? {
        out += &format!(r#"<span class="evspan evc"><i class="{}"></i>{}</span>"#, hue_cls(ev)?.trim_start(), e(name));
    }
    Ok(out + &ev_zone(ev)?)
}

/// 시각 일정의 시간대 표시. 집이 아닌 곳의 일정에는 그곳 이름을 늘 적고, 집 일정에는 기기가 다른 곳에 있을 때만 적는다.
/// 기기의 시각으로 바꾼 값(「여기 12:00」)은 zone.js 가 `data-at`(그 일정의 벽시계)·`data-tz` 를 읽어 곁들인다. 종일 일정은 빈 글이다.
fn ev_zone(ev: &Value) -> R<String> {
    let start = get(ev, "starts_at")?;
    if !truthy(start) {
        return Ok(String::new());
    }
    let tz = match get(ev, "tz")? {
        Value::Str(z) if z != zone::HOME && zone::shaped(z) => z.as_str(),
        _ if zone::away().is_some() => zone::HOME,
        _ => return Ok(String::new()),
    };
    Ok(format!(
        r#"<span class="evspan evz" data-at="{}T{}" data-tz="{tz}">{}</span>"#,
        es(ev, "day")?,
        e(&head5(start)?),
        e(&zone::word(tz))
    ))
}

fn event_li(it: &Value) -> R<String> {
    let span = cli::span(it)?;
    let lead = tm(if span.is_empty() { "종일" } else { &span }) + " ";
    bujo_li(Some("event"), &item_a(it)?, "", &lead, &ev_tail(it)?, &Value::Null, "")
}

pub fn change_line(c: &Value, owner: &Value) -> R<String> {
    let when = at(c, "received_at")?;
    let kind = at(c, "type")?;
    if is(kind, "purge") {
        let by = str_of(&who(at(c, "purged_by")?, None, owner));
        let n = str_of(at(c, "items")?);
        let reason = str_of(at(c, "reason")?);
        if cli::get_key(c, "what")?.is_some() {
            let done = if is(at(c, "what")?, "item") {
                format!("항목 {n}개 완전 삭제")
            } else {
                format!("항목 {n}개 변경 기록 지움")
            };
            return Ok(format!("{} {done} | 지운 사람 {by} | 이유 {reason}", cli::hm(when)?));
        }
        return Ok(format!(
            "{} 원문 #{} 지워짐 | 항목 {n}개 | 지운 사람 {by} | 이유 {reason}",
            cli::hm(when)?,
            str_of(at(c, "document_id")?)
        ));
    }
    if is(kind, "run") {
        return Ok(format!(
            "{} {} | {} {} {}",
            cli::hm(when)?,
            str_of(at(c, "actor")?),
            str_of(at(c, "title")?),
            str_of(at(c, "label")?),
            str_of(at(c, "n")?)
        ));
    }
    cli::change_line(c, owner, ME)
}

fn change_li(c: &Value, owner: &Value, badge: &str) -> R<String> {
    Ok(format!("<li>{}{badge}</li>", e(&format!("{} {}", md10(at(c, "received_at")?)?, change_line(c, owner)?))))
}

/// 기기가 집이 아닌 곳에 있을 때 일정 더하기 칸과 달력에 다는 속성(그곳 시간대와 이름). 집이면 빈 글이다.
fn away_attrs() -> String {
    zone::away().map(|z| format!(r#" data-tz="{}" data-tzn="{}""#, e(&z), e(&zone::word(&z)))).unwrap_or_default()
}

/// 일정 더하기 칸. 「내일 15:00 원장님 미팅」처럼 날짜·시각·이름을 한 줄로 읽는다. 날짜가 없으면 칸의 날이다.
/// 기기가 집이 아닌 곳에 있으면 시각을 그곳 시각으로 읽는다(`data-tz`, 시각 있는 일정에만 붙는다). 바꾸려면 일정의 「시간대」 칸에서 고친다.
pub fn ev_form(day: Date, today: Date) -> String {
    ev_form_as(day, today, "일정 추가")
}

/// 이름을 준 일정 더하기 칸. 달력에서는 어느 날에 넣는지 이름에 적는다.
pub fn ev_form_as(day: Date, today: Date, word: &str) -> String {
    let tz = away_attrs();
    format!(
        r#"<form class="evadd fields" data-day="{day}" data-today="{today}"{tz}><input type="text" name="title" maxlength="200" placeholder="{word} | 15:00 미팅" aria-label="{word}"><p class="hints"></p><p class="parse" role="status"></p>{SAID}</form>"#
    )
}

/// 노트의 태그 칩. 누르면 그 태그의 노트 목록(`/notes?tag=`)으로 간다.
fn tag_spans<'a>(tags: impl IntoIterator<Item = &'a Value>, bot: bool) -> R<String> {
    tag_links(tags, true, bot)
}

/// 주인이 아닌 이름표가 남긴 것인가. 주인 이름표를 모르면 가르지 않는다(거짓).
fn by_bot(it: &Value, owner: &Value) -> R<bool> {
    let by = get(it, "created_by")?;
    Ok(truthy(owner) && truthy(by) && !same(by, owner))
}

/// 태그 칩은 그 태그가 붙은 것의 목록으로 가는 링크다. 노트 목록은 노트만 보이므로,
/// 할 일·일정·작업일지의 태그는 종류를 가리지 않는 찾기(`/search?q=tag:"이름"`)로 보낸다.
/// 노트 목록의 기본은 내 글이라, 봇이 남긴 노트(`bot`)의 태그는 봇 글 목록(`who=bot`)으로 보낸다(그 노트가 목록에 보이게).
fn tag_links<'a>(tags: impl IntoIterator<Item = &'a Value>, note: bool, bot: bool) -> R<String> {
    let chip = |t: &Value| {
        let t = s_of(t)?;
        // ponytail: 이름에 큰따옴표가 든 태그는 찾기 문법이 못 읽어 빈 결과가 뜬다. 그런 태그가 생기면 찾기에 `tag=` 인자를 낸다
        let href = if note {
            notes_href(&[t], None) + if bot { "&who=bot" } else { "" }
        } else {
            format!("/search?{}", engram_core::py::urlencode(&[("q", format!(r#"tag:"{t}""#))]))
        };
        Ok(format!(r#" <a class="tag" href="{}">{}</a>"#, e(&href), e(t)))
    };
    tags.into_iter().map(chip).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alarm_strip_lists_every_line_and_puts_the_steady_one_last() {
        assert_eq!(alarm_strip(&[]), "");
        let one = alarm_strip(&["백업 장애".to_owned()]);
        assert_eq!(one, r#"<a class="alarm" href="/status" role="status"><b>시스템 확인 필요</b><span>백업 장애</span></a>"#);
        let lines = ["완전 삭제 스위치 열림 41일째", "30일 넘게 수정 안 한 지식 노트 4개", "\"따옴표\" 장애"].map(str::to_owned);
        assert_eq!(
            alarm_strip(&lines),
            concat!(
                r#"<a class="alarm" href="/status#stale" role="status" title="30일 넘게 수정 안 한 지식 노트 4개"#,
                "\n&quot;따옴표&quot; 장애\n완전 삭제 스위치 열림 41일째",
                r#"" aria-label="시스템 확인 필요: 30일 넘게 수정 안 한 지식 노트 4개, &quot;따옴표&quot; 장애, 완전 삭제 스위치 열림 41일째">"#,
                r#"<b>시스템 확인 필요</b><span>30일 넘게 수정 안 한 지식 노트 4개 외 2건</span></a>"#
            ),
            "늘 켜진 삭제 스위치 줄은 뒤로, 나머지는 받은 순서대로. 보이는 줄이 오래된 지식 노트면 그 목록으로 간다"
        );
        let other = alarm_strip(&["백업 장애".to_owned(), "30일 넘게 수정 안 한 지식 노트 4개".to_owned()]);
        assert!(other.starts_with(r#"<a class="alarm" href="/status" "#), "보이는 줄이 다른 것이면 시스템 화면 맨 위로 {other}");
    }

    #[test]
    fn spark_is_a_line_scaled_to_its_largest_value() {
        // 일곱 값이 가로 0~60 에 고르게, 가장 큰 값이 맨 위(1), 0 이 맨 아래(15)다
        let want = r#"<svg class="spark" viewBox="0 0 60 16" preserveAspectRatio="none" role="img" aria-label="최근 7일 0, 7, 14, 7, 0, 0, 14"><title>최근 7일 0, 7, 14, 7, 0, 0, 14</title><polyline points="0,15 10,8 20,1 30,8 40,15 50,15 60,1"/><polyline class="end" points="60,1 60,1"/></svg>"#;
        assert_eq!(spark(&[0, 7, 14, 7, 0, 0, 14]), want);
        assert_eq!(
            spark_said(&[0, 7, 14, 7, 0, 0, 14], "완료"),
            format!(r#"{want}<span class="spk"><span class="w">최근 </span>7일 완료 42<span class="w"> | 오늘 14</span></span>"#)
        );
        assert_eq!(spark_said(&[0, 0, 0], "완료"), "", "선이 없으면 글도 없다");
        assert_eq!(spark(&[0, 0, 0]), "", "전부 0 이면 그리지 않는다");
        assert_eq!(spark(&[5]), "", "값이 하나면 선이 아니다");
    }

    #[test]
    fn bar_is_an_svg_whose_length_is_an_attribute() {
        // 화면 정책이 인라인 style 을 막아 길이는 SVG 속성이다
        let want = r#"<svg class="gauge" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true"><rect class="t" width="100" height="4"/><rect width="25" height="4"/></svg>"#;
        assert_eq!(bar(1, 4), want);
        assert!(bar(9, 4).contains(r#"<rect width="100" height="4"/>"#), "넘치면 가득 찬 막대다");
        assert!(bar(1, 1000).contains(r#"<rect width="1" height="4"/>"#), "0 이 아니면 한 칸은 보인다");
        assert!(bar(0, 0).contains(r#"<rect width="0" height="4"/>"#));
    }

    #[test]
    fn python_rules_that_tests_do_not_reach() {
        assert_eq!(parse_month("٢٠٢٦-١١"), Date::new(2026, 11, 1));
        assert!(parse_month("2026-13").is_none() && parse_month("0001-01").is_none() && parse_month("2026-1").is_none());
        assert!(plus(Date::new(9999, 12, 31).unwrap(), 1).is_err());
        let saved = Value::List(vec![Value::str("c"), Value::str("b"), Value::str("c")]);
        assert_eq!(in_order(vec!["a", "b", "c"], &saved, |r| r).unwrap(), ["b", "a", "c"]); // 고정한 기대값
    }

    /// 화면 소스 파일 전부(`src/pages` 아래 `.rs`). 글 규칙 시험이 읽는다.
    fn page_sources() -> Vec<(String, String)> {
        let mut dirs = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src/pages"))];
        let mut out = Vec::new();
        while let Some(d) = dirs.pop() {
            for f in std::fs::read_dir(&d).unwrap() {
                let f = f.unwrap().path();
                if f.is_dir() {
                    dirs.push(f);
                } else if f.extension().is_some_and(|x| x == "rs") {
                    out.push((f.display().to_string(), std::fs::read_to_string(&f).unwrap()));
                }
            }
        }
        out
    }

    /// 빠른 추가 칸의 안내 글은 「무엇 | 예시」다. 검색, 날짜, 숫자 칸은 보지 않는다.
    #[test]
    fn quick_add_placeholders_say_what_then_example() {
        let shaped = |t: &str| {
            let mut parts = t.split(" | ");
            parts.next().is_some_and(|w| !w.trim().is_empty()) && parts.next().is_some_and(|x| !x.trim().is_empty())
        };
        let mut seen = 0;
        for (file, src) in page_sources() {
            for quick in [
                r#"<form class="add "#,
                r#"<form class="note "#,
                r#"<form class="evadd "#,
                r#"<form class="evtask"#,
                r#"<form class="routine new"#,
            ] {
                for (i, _) in src.match_indices(quick) {
                    let line = &src[i..src[i..].find('\n').map_or(src.len(), |n| i + n)];
                    let Some(at) = line.find(r#"placeholder=""#) else { continue };
                    let t = &line[at + 13..];
                    let t = &t[..t.find('"').unwrap()];
                    seen += 1;
                    assert!(t == "{label}" || shaped(t), "{file}: {t}");
                }
            }
        }
        assert!(seen >= 7, "빠른 추가 칸을 {seen}개만 찾았다");
        // 할 일 칸의 안내 글은 놓인 곳마다 다르다
        let today = Date::new(2026, 12, 18).unwrap();
        let none = Value::Null;
        let page = |sub: &str| json::loads(&format!(r#"{{"id": 1, "name": "가", "subkind": "{sub}"}}"#)).unwrap();
        for (day, p) in [(None, None), (Some("2026-12-18"), None), (None, Some(page("area"))), (None, Some(page("person")))] {
            let form = add_form(day, today, &none, p.as_ref()).unwrap();
            let t = &form[form.find(r#"placeholder=""#).unwrap() + 13..];
            let t = &t[..t.find('"').unwrap()];
            assert!(shaped(t), "{t}");
        }
    }

    /// 빈 화면 글(목록이 비었을 때 `.m` 한 줄)은 마침표 없이 「~어요」, 「~해요」처럼 「요」로 끝난다. 두 문장 이상인 안내는 보지 않는다.
    #[test]
    fn empty_texts_end_in_eoyo_without_a_period() {
        let mut found: Vec<(String, String)> = Vec::new();
        for (file, src) in page_sources() {
            let src = &src[..src.find("#[cfg(test)]").unwrap_or(src.len())];
            // <p class="m">빈 화면 글</p>
            for (i, _) in src.match_indices(r#"<p class="m">"#) {
                let t = &src[i + 13..];
                let t = &t[..t.find("</p>").unwrap_or(0)];
                if t.contains("없") && !t.contains(['<', '{', '"']) {
                    found.push((file.clone(), t.to_owned()));
                }
            }
            // log(&줄, "빈 화면 글"), listed(&줄, |..| .., "빈 화면 글"), let none|empty = .. "빈 화면 글"
            for line in src.lines() {
                let empty_arg = line.contains("log(&") || line.contains("listed(&");
                let bound = line.trim_start().starts_with("let none") || line.trim_start().starts_with("let empty");
                let next = line.trim_start().starts_with("if needle");
                if !(empty_arg || bound || next) {
                    continue;
                }
                for (n, t) in line.split('"').enumerate() {
                    if n % 2 == 1 && t.contains("없") && !t.contains(['<', '{']) {
                        found.push((file.clone(), t.to_owned()));
                    }
                }
            }
        }
        assert!(found.len() >= 30, "빈 화면 글을 {}개만 찾았다", found.len());
        let bad: Vec<_> = found.iter().filter(|(_, t)| !t.trim_end_matches('.').contains(". ") && !t.ends_with('요')).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn no_script_means_none() {
        let (page, policy) = doc("t", "", "", Doc { refresh: false, seen: false, ..Doc::default() });
        assert!(policy.contains("script-src 'none'") && !page.contains("<script>"));
    }
}
