//! 화면 쪽. 화면은 API 의 클라이언트다. 경로 순서와 평가 순서가 곧 어떤 오류가 먼저 나는지다.

use std::io::Read;
use std::thread;
use std::time::Duration;

use engram_cli::Status;
use engram_cli::render::{get_key, len};
use engram_core::json::{self, LoadError};
use engram_core::py::{self, isdecimal, isdigit, parse_int, slice, strip, urlencode};
use engram_core::url::{parse_qs, unquote, urlparse};
use engram_core::{INBOX, NO_PROJECT, ROUTINE};
use indexmap::IndexMap;

use crate::date::{self, Date, parse_stamp};
use crate::edits::{self, E, Op, Refused};
use crate::opens;
use crate::ops::{Cfg, Ops, status_of};
use crate::outside;
use crate::pages::{self, Doc};
use crate::v::{R, Stop, Value, at, chars, crash, get, is, items, num, s_of, same, str_of, truthy};

const CANVAS_KINDS: [&str; 3] = ["client", "repo", "area"];
const CANVAS_BODY: usize = 2000;
/// API 가 본문 한 쪽에 주는 글자 수(`limits::ITEM_PAGE_CHARS`).
const PART_CHARS: usize = 8000;
const HOME_KINDS: [&str; 5] = ["client", "repo", "area", "person", "place"];
/// 노트가 사는 곳을 고르는 화면(새 노트, 편집기, 노트 목록의 거르기)은 서랍도 묻는다. 할 일과 일정은 서랍에 못 살아 `HOME_KINDS` 로만 묻는다.
const NOTE_HOME_KINDS: [&str; 6] = ["client", "repo", "area", "person", "place", "drawer"];
const NOT_FOUND: &str = r#"<h1>없는 페이지예요</h1><p class="m"><a href="/">대시보드로 가기</a></p>"#;
const API_DOWN: &str = r#"<h1>Engram에 연결할 수 없어요</h1><p class="unread" role="status">서버가 응답하지 않아요. <a href="">다시 시도</a></p><p class="m">백업과 DB 상태는 <a href="/status">시스템</a>에서 봐요.</p>"#;
const MODULE_DEADLINE: Duration = Duration::from_secs(2);
const MODULE_READ: u64 = 1 << 20;

pub type Get<'a> = &'a (dyn Fn(&str) -> R<Value> + Sync);
type Job<'a> = (String, Box<dyn FnOnce() -> R<Value> + Send + 'a>);
type Qs = IndexMap<String, Vec<String>>;

/// `{이름: lambda: ...}`.
macro_rules! jobs {
    ($($k:expr => $f:expr),* $(,)?) => {
        vec![$(($k.to_string(), Box::new($f) as Box<dyn FnOnce() -> R<Value> + Send + '_>)),*]
    };
}

// 모듈 화면. 모듈마다 한 파일이고, 이 파일은 모듈 이름을 [`MODULES`] 표에서만 안다(`jobs!` 뒤에 둔다)
#[cfg(feature = "agent")]
mod agent;
#[cfg(feature = "ledger")]
mod ledger;
mod libretto;
#[cfg(feature = "manuscript")]
mod manuscript;
#[cfg(feature = "work")]
mod work;

pub use libretto::libretto_side;
#[cfg(feature = "work")]
pub use work::dev_json;

type Screens = fn(&Ctx<'_>, &str) -> Option<R<Out>>;

/// 모듈 이름과 그 화면. `engram_core::module::ALL` 과 같은 이름이어야 한다(시험이 본다).
/// 빌드에서 뺀 모듈(cargo feature)은 이 표에도 없다.
const MODULES: &[(&str, Screens)] = &[
    #[cfg(feature = "manuscript")]
    ("manuscript", manuscript::route),
    #[cfg(feature = "work")]
    ("work", work::route),
    #[cfg(feature = "agent")]
    ("agent", agent::route),
    #[cfg(feature = "ledger")]
    ("ledger", ledger::route),
    // 론도 연결은 따로 쪽이 없다. 대시보드 「AI 작업」 카드(DAY_CARDS), 할 일의 「AI가 끝낸 일」, 봇이 한 일(/bots)의 켜고 끄기로 나뉜다(pages/rondo.rs)
    ("rondo", no_screens),
    ("libretto", libretto::route),
    // PM 연결도 쪽이 없다. 봇이 한 일(/bots)의 켜고 끄기 카드와 대시보드의 「확정할 점검」 칩(DAY_CHIPS)뿐이고 점검 화면은 PM 쪽에 있다
    ("pm", no_screens),
];

fn no_screens(_: &Ctx<'_>, _: &str) -> Option<R<Out>> {
    None
}

/// 화면 경로를 가진 모듈의 표 줄. 켜졌는지는 `draw` 가 먼저 본다.
/// 이 실행 파일에 빌드된 모듈 이름.
pub fn built() -> Vec<&'static str> {
    MODULES.iter().map(|m| m.0).collect()
}

/// 모듈이 대시보드(오늘)에 내는 카드. 화면이 `api` 를 같이 읽고(못 읽으면 null) `draw` 로 그려 `d.module_cards` 에 `[이름, 글]` 로 넣는다.
/// 대시보드(코어)는 모듈 함수를 부르지 않고 이 표만 본다. 빌드에서 뺀 모듈이나 꺼진 모듈의 카드는 없다.
struct DayCard {
    module: &'static str,
    /// 카드 이름. 끌어 옮긴 차례(`day_cards`)의 열쇠다.
    key: &'static str,
    api: &'static str,
    draw: fn(&Value, Date) -> R<String>,
}

const DAY_CARDS: &[DayCard] = &[
    // 「AI 작업」: 론도 작업실의 일 한 줄씩. 열 때 먼저 물어 본다(API 가 1분에 한 번까지만 묻는다)
    DayCard { module: "rondo", key: "rondo", api: "/rondo/board?fresh=1", draw: pages::rondo_card },
    #[cfg(feature = "agent")]
    DayCard { module: "agent", key: "report", api: "/agent/reports?limit=1", draw: pages::report_card },
];

/// 모듈이 대시보드(오늘) 맨 위 확인할 것 줄에 내는 칩. 읽고 그리는 법은 [`DAY_CARDS`] 와 같고 `d.module_chips` 에 이어 붙인다.
const DAY_CHIPS: &[DayCard] = &[DayCard { module: "pm", key: "pm_waiting", api: "/pm/waiting", draw: |v, _| pages::pm_chip(v) }];

fn module_of(path: &str) -> Option<&'static (&'static str, Screens)> {
    let owner = engram_core::module::screen_owner(path)?;
    MODULES.iter().find(|m| m.0 == owner.name())
}

/// 모두 끝난 뒤 넣은 순서로 첫 실패를 올린다. 결과는 넣은 순서의 사전이다.
pub fn fetch_concurrently(jobs: Vec<Job<'_>>) -> R<Value> {
    let done: Vec<_> = thread::scope(|s| {
        let running: Vec<_> = jobs.into_iter().map(|(k, f)| (k, thread::Builder::new().spawn_scoped(s, f))).collect();
        running.into_iter().map(|(k, h)| (k, h.map(|h| h.join()))).collect()
    });
    let mut out = IndexMap::new();
    for (k, got) in done {
        let got = got.map_err(|ex| crash(format!("RuntimeError: {ex}")))?.map_err(|_| crash("RuntimeError: thread"))?;
        out.insert(k, got?);
    }
    Ok(Value::Dict(out))
}

/// 일정 구독 글(`/calendar.ics`). 글은 `engram-ics` 가 만든다. 「오늘」은 보는 기기의 오늘이다(폰 캘린더는 쿠키가 없어 KST).
pub fn calendar_ics(get: Get<'_>) -> R<String> {
    engram_ics::calendar(get, today(), date::now())
}

/// 목록 쪽수(`n`). 한 번에 `PAGE_ROWS` 개씩 보이고 `n` 이 그만큼 늘어난다. 모르는 값은 처음 쪽으로 본다.
fn rows_asked(qs: &Qs, cap: usize) -> usize {
    let n = first(qs, "n").filter(|n| n.len() <= 6).and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    n.clamp(pages::PAGE_ROWS, cap.max(pages::PAGE_ROWS))
}

/// `qs.get(k, [x])[0]` 의 값 있는 쪽.
fn first<'a>(qs: &'a Qs, k: &str) -> Option<&'a str> {
    qs.get(k).and_then(|v| v.first()).map(String::as_str)
}

/// `except cli.ApiError: return fallback`.
fn or_on_api(got: R<Value>, fallback: Value) -> R<Value> {
    match got {
        Err(Stop::Api(..)) => Ok(fallback),
        other => other,
    }
}

/// 글자로 찾은 줄 뒤에 뜻으로만 찾은 항목을 붙인다. 뜻으로 찾기(/find)는 1~2초 걸려 화면이 뜬 뒤 따로 부른다.
/// /find 나 항목 읽기가 안 되면 글자로 찾은 것만 돌려준다.
fn with_meaning(get: Get<'_>, q: &str, kind: Option<&str>, found: Value) -> R<Value> {
    let near = or_on_api(get(&format!("/find?{}", urlencode(&[("q", q), ("limit", "20")]))), Value::Null)?;
    let Value::Dict(near) = near else { return Ok(found) };
    let mut rows = items(&found)?.to_vec();
    let mut seen: Vec<String> = rows.iter().map(|r| Ok(str_of(at(r, "id")?))).collect::<R<_>>()?;
    let mut extra = Vec::new();
    for hit in items(near.get("rows").unwrap_or(&Value::Null))? {
        let id = str_of(at(hit, "item_id")?);
        if !seen.contains(&id) {
            seen.push(id.clone());
            extra.push((id, at(hit, "excerpt")?.clone()));
        }
    }
    let mut all = Vec::new();
    for (id, _) in &extra {
        all.extend(jobs![id => move || or_on_api(get(&format!("/item?id={id}")), Value::Null)]);
    }
    let got = fetch_concurrently(all)?;
    for (id, excerpt) in &extra {
        if let Value::Dict(mut it) = at(&got, id)?.clone() {
            // 검색 줄은 할 일·일정·노트 모양뿐이다. 프로젝트 같은 다른 종류는 잇지 않는다
            // 종류로 거른 검색이면 그 종류만 잇는다
            if !["task", "event", "note"].iter().any(|k| kind.is_none_or(|only| only == *k) && it.get("kind").is_some_and(|v| is(v, k))) {
                continue;
            }
            it.insert("excerpt".to_owned(), excerpt.clone());
            rows.push(Value::Dict(it));
        }
    }
    Ok(Value::List(rows))
}

fn empty_dict() -> Value {
    Value::Dict(IndexMap::new())
}

fn today() -> Date {
    date::now_here().date
}

fn inbox_api() -> String {
    format!("/project?{}", urlencode(&[("name", NO_PROJECT)]))
}

fn canvas_logs() -> String {
    format!("/items?{}", urlencode(&[("kind", "log"), ("limit", "200")]))
}

/// `[0-9]{1,18}` 이 경로의 나머지를 다 채우면 그 글자.
fn id_in<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    path.strip_prefix(prefix).filter(|s| (1..=18).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
}

/// `/(.+)` 의 나머지.
fn rest_of<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    path.strip_prefix(prefix).filter(|s| !s.is_empty() && !s.contains('\n'))
}

/// `GONE_PATH`.
fn gone_id(path: &str) -> Option<&str> {
    id_in(path, "/item/").or_else(|| id_in(path, "/project/"))
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `[a-z0-9-]{1,32}`.
fn slug_ok(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn actor_ok(s: &str) -> bool {
    slug_actor(s) || alias_actor(s)
}

fn slug_actor(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn alias_actor(s: &str) -> bool {
    let Some(inner) = s.strip_prefix("grokbot(").and_then(|rest| rest.strip_suffix(')')) else { return false };
    let n = inner.chars().count();
    (1..=32).contains(&n) && inner.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// `/[^\x00-\x1f\x7f]{0,199}`.
pub fn seen_page(p: &str) -> bool {
    p.starts_with('/') && chars(p) <= 200 && !p.chars().any(|c| matches!(c, '\0'..='\x1f' | '\x7f'))
}

/// `date.fromisoformat(s) if DAY.fullmatch(s)`, 해가 1 < y < 9999 일 때만.
pub fn parse_day(s: &str) -> Option<Date> {
    if s.len() != 10 {
        return None;
    }
    Date::parse(s).filter(|d| 1 < d.y && d.y < 9999)
}

/// 틀 project 와 `kinds` 의 진행 중 목록, `{틀: 목록}`. API 에 한 번만 묻는다(틀마다 물으면 상태 계산을 틀 수만큼 되풀이한다).
fn projects(get: Get<'_>, kinds: &[&str]) -> R<Value> {
    let asked: Vec<&str> = std::iter::once("project").chain(kinds.iter().copied()).collect();
    get(&format!("/projects?subkinds={}", asked.join(",")))
}

/// 대시보드가 세는 프로젝트에서 원고(틀 「원고」)를 뺀다. 원고는 메뉴 「원고」(/write)로만 들어간다.
fn no_books(mut all: Value) -> R<Value> {
    if let Value::Dict(d) = &mut all
        && let Some(Value::List(rows)) = d.get_mut("project")
    {
        rows.retain(|p| !crate::v::get(p, "type").is_ok_and(|t| is(t, edits::MS_BOOK) || is(t, edits::MS_SHELF)));
    }
    Ok(all)
}

fn purged(get: Get<'_>, item_id: &str) -> R<Value> {
    match get(&format!("/item?id={item_id}")) {
        Err(Stop::Api(_, body)) => Ok(crate::v::get(&body, "purged")?.clone()),
        Err(other) => Err(other),
        Ok(_) => Ok(Value::Null),
    }
}

fn tile_ok(t: &Value, taken: &[String]) -> bool {
    let (Ok(Value::Str(url)), Ok(Value::Str(slug)), Ok(Value::Str(title))) = (at(t, "url"), at(t, "slug"), at(t, "title")) else {
        return false;
    };
    let Ok(u) = urlparse(url) else { return false };
    slug_ok(slug)
        && !taken.contains(slug)
        && !strip(title).is_empty()
        && u.scheme.as_deref() == Some("http")
        && u.hostname().as_deref() == Some("127.0.0.1")
}

/// 표나 글은 키와 글자를 돈다. 설정이 틀린 칸이라 빠지고 로그만 남는다.
pub fn module_tiles(raw: &Value) -> R<Value> {
    let rows: Vec<Value> = match status_of(raw, "tiles")? {
        None => Vec::new(),
        Some(Value::List(x)) => x.clone(),
        Some(Value::Dict(x)) => x.keys().map(Value::str).collect(),
        Some(Value::Str(x)) => x.chars().map(|c| Value::Str(c.to_string())).collect(),
        Some(_) => return Err(crash("TypeError: tiles")),
    };
    let (mut out, mut taken) = (Vec::new(), Vec::new());
    for t in &rows {
        if tile_ok(t, &taken) {
            taken.push(s_of(at(t, "slug")?)?.to_owned());
            out.push(Value::dict([("slug", at(t, "slug")?.clone()), ("title", at(t, "title")?.clone()), ("url", at(t, "url")?.clone())]));
        } else {
            say!("{} 모듈 칸 설정이 틀려서 뺐어요 {}", date::now_kst().iso(), slice(&json::dumps(t, false, false), 0, 200));
        }
    }
    Ok(Value::List(out))
}

pub fn edit_devices(cfg: &Cfg) -> R<Vec<String>> {
    let got = cfg.status("edit_devices")?;
    let listed = match got {
        None => Some(Vec::new()),
        Some(Value::List(x)) => x.iter().map(|d| if let Value::Str(s) = d { (!s.is_empty()).then(|| s.clone()) } else { None }).collect(),
        Some(_) => None,
    };
    Ok(listed.unwrap_or_else(|| {
        say!("{} edit_devices 설정이 틀려서 tailnet 에서는 수정하지 못해요(StableID 글자 목록이어야 해요)", date::now_kst().iso());
        Vec::new()
    }))
}

/// 잡는 예외(`ValueError` 들)의 자리. `module_data` 가 None 으로 바꾼다.
fn miss() -> Stop {
    Stop::Say("ValueError".to_owned())
}

fn key<'a>(d: &'a Value, k: &str) -> R<&'a Value> {
    at(d, k).map_err(|_| miss())
}

fn field(name: &str, v: &Value) -> R<Value> {
    match (name, v) {
        ("n", Value::Int(n)) if !n.starts_with('-') => Ok(v.clone()),
        ("label", Value::Str(s)) => Ok(Value::Str(slice(s, 0, 20))),
        ("actor", Value::Str(s)) if actor_ok(s) => Ok(v.clone()),
        ("at", Value::Str(s)) => {
            let (t, aware) = parse_stamp(s).ok_or_else(miss)?;
            if !aware {
                return Err(miss());
            }
            let wall = t.kst();
            // astimezone 은 UTC 를 거친다. 어느 쪽이든 1~9999년을 벗어나면 OverflowError 이고 이 자리는 그것을 잡지 않는다
            let utc = Date::from_ordinal(t.micros.div_euclid(86_400_000_000));
            if !(1..=9999).contains(&utc.y) || !(1..=9999).contains(&wall.date.y) {
                return Err(crash("OverflowError: date value out of range"));
            }
            let clock = format!("{}T{:02}:{:02}:{:02}", wall.date, wall.h, wall.mi, wall.s);
            let micro = t.micros.rem_euclid(1_000_000);
            Ok(Value::Str(if micro == 0 { format!("{clock}+09:00") } else { format!("{clock}.{micro:06}+09:00") }))
        }
        _ => Err(miss()),
    }
}

fn rows(v: &Value, names: &[&str], cap: usize) -> R<Value> {
    let Value::List(list) = v else { return Err(miss()) };
    let mut out = Vec::new();
    for x in list.iter().take(cap) {
        let mut row = IndexMap::new();
        for k in names {
            row.insert((*k).to_owned(), field(k, key(x, k)?)?);
        }
        out.push(Value::Dict(row));
    }
    Ok(Value::List(out))
}

/// 모듈은 이 맥 안의 다른 프로세스다. 2초 안에 답하지 않거나 모양이 틀리면 그 칸만 빠진다.
pub fn module_data(url: &str, days: i64) -> R<Value> {
    let read = || -> R<Value> {
        let u = urlparse(url).map_err(|_| miss())?;
        let port = u.port().map_err(|_| miss())?.unwrap_or(80);
        let host = u.hostname().unwrap_or_default();
        let path: &str = if u.path.is_empty() { "/" } else { &u.path };
        let agent = ureq::AgentBuilder::new().timeout(MODULE_DEADLINE).redirects(0).build();
        let resp =
            agent.get(&format!("http://{host}:{port}{path}?days={days}")).set("Accept-Encoding", "identity").call().map_err(|_| miss())?;
        if resp.status() != 200 {
            return Err(miss());
        }
        let mut raw = Vec::new();
        resp.into_reader().take(MODULE_READ).read_to_end(&mut raw).map_err(|_| miss())?;
        let got = json::loads_bytes(&raw).map_err(|ex| if ex == LoadError::TooDeep { crash("RecursionError") } else { miss() })?;
        let as_of = match key(&got, "as_of")? {
            Value::Null => Value::Null,
            Value::Str(s) => Value::Str(Date::parse(s).ok_or_else(miss)?.iso()),
            _ => return Err(miss()),
        };
        Ok(Value::dict([
            ("as_of", as_of),
            ("counts", rows(key(&got, "counts")?, &["label", "n"], 3)?),
            ("runs", rows(key(&got, "runs")?, &["at", "actor", "label", "n"], 200)?),
        ]))
    };
    match read() {
        Err(Stop::Say(_)) => Ok(Value::Null),
        other => other,
    }
}

fn fetch_modules(tiles: &Value, days: i64) -> R<Value> {
    let mut all = Vec::new();
    for t in items(tiles)? {
        let url = s_of(at(t, "url")?)?;
        all.extend(jobs![s_of(at(t, "slug")?)? => move || module_data(url, days)]);
    }
    fetch_concurrently(all)
}

fn later(a: &Value, b: &Value) -> R<Value> {
    Ok(if s_of(b)? > s_of(a)? { b.clone() } else { a.clone() })
}

/// `sorted(rows, key=lambda r: r[k], reverse=True)`. 같은 값은 원래 순서다.
fn newest_first(rows: Vec<Value>, k: &str) -> R<Vec<Value>> {
    let mut keyed = rows.into_iter().map(|r| Ok((at(&r, k)?.clone(), r))).collect::<R<Vec<_>>>()?;
    if keyed.len() > 1 && keyed.iter().any(|x| !matches!(x.0, Value::Str(_))) {
        return Err(crash("TypeError: '<' not supported"));
    }
    keyed.sort_by(|a, b| s_of(&b.0).unwrap_or("").cmp(s_of(&a.0).unwrap_or("")));
    Ok(keyed.into_iter().map(|x| x.1).collect())
}

/// 하루 화면이 이름표마다 받는 줄 수. `/activity?day=` 가 받는 가장 큰 값이다.
const BOT_DAY_ROWS: usize = 1000;
const MODULE_DAYS_MAX: i64 = 366;

/// 그날 봇마다 한 일. `/activity?day=` 의 묶음에 그날 돈 모듈 실행을 끼운다. 소유자가 한 일은 뺀다.
/// 묶음마다 `more` 는 가져오지 않은 줄 수다(이름표마다 따로 자른다).
fn bots_on(get: Get<'_>, tiles: &Value, day: Date, today: Date, owner: &Value) -> R<Value> {
    let api = format!("/activity?{}", urlencode(&[("day", day.iso()), ("per_actor", BOT_DAY_ROWS.to_string())]));
    // 모듈은 최근 며칠만 준다. 고른 날까지 닿게 묻되, 주소에 아주 옛 날짜를 넣어도 한 해까지만 묻는다
    let span = (today.since(day) + 1).clamp(7, MODULE_DAYS_MAX);
    let got = fetch_concurrently(jobs!["groups" => || get(&api), "modules" => || fetch_modules(tiles, span)])?;
    let mut groups: IndexMap<String, (Value, Vec<Value>, i128, i128)> = IndexMap::new();
    for g in items(at(&got, "groups")?)? {
        let who = at(g, "actor")?;
        if !same(who, owner) {
            let rows = items(at(g, "rows")?)?.to_vec();
            let more = num(at(g, "total")?)? - rows.len() as i128;
            let asked = num(get_key(g, "asked")?.unwrap_or(&Value::int(0)))?;
            groups.insert(py::repr(who), (who.clone(), rows, more, asked));
        }
    }
    for t in items(tiles)? {
        for r in pages::run_rows(s_of(at(t, "title")?)?, at(at(&got, "modules")?, s_of(at(t, "slug")?)?)?)? {
            let who = at(&r, "actor")?;
            if slice(s_of(at(&r, "received_at")?)?, 0, 10) == day.iso() && !same(who, owner) {
                groups.entry(py::repr(who)).or_insert_with(|| (who.clone(), Vec::new(), 0, 0)).1.push(r);
            }
        }
    }
    let mut out = Vec::new();
    for (actor, rows, more, asked) in groups.into_values() {
        let rows = newest_first(rows, "received_at")?;
        out.push(Value::dict([
            ("actor", actor),
            ("asked", Value::int(asked)),
            ("more", Value::int(more.max(0))),
            ("last_at", at(&rows[0], "received_at")?.clone()),
            ("rows", Value::List(rows)),
        ]));
    }
    newest_first(out, "last_at").map(Value::List)
}

fn bots(get: Get<'_>, tiles: &Value, want: &[(&str, String)], per_actor: usize, actor: Option<&str>, owner: &Value) -> R<Value> {
    let query = urlencode(want);
    let got = fetch_concurrently(jobs!["groups" => || get(&format!("/activity?{query}")), "modules" => || fetch_modules(tiles, 7)])?;
    let mut groups: IndexMap<String, Value> = IndexMap::new();
    for g in items(at(&got, "groups")?)? {
        groups.insert(py::repr(at(g, "actor")?), g.clone());
    }
    for t in items(tiles)? {
        for r in pages::run_rows(s_of(at(t, "title")?)?, at(at(&got, "modules")?, s_of(at(t, "slug")?)?)?)? {
            let who = at(&r, "actor")?;
            if actor.is_none_or(|a| is(who, a)) {
                let seen = at(&r, "received_at")?;
                let g = groups.entry(py::repr(who)).or_insert_with(|| {
                    Value::dict([
                        ("actor", who.clone()),
                        ("total", Value::int(0)),
                        ("last_at", seen.clone()),
                        ("rows", Value::List(Vec::new())),
                    ])
                });
                let (total, last_at) = (crate::v::num(at(g, "total")?)? + 1, later(at(g, "last_at")?, seen)?);
                let mut list = items(at(g, "rows")?)?.to_vec();
                list.push(r.clone());
                if let Value::Dict(g) = g {
                    g.insert("total".to_owned(), Value::int(total));
                    g.insert("last_at".to_owned(), last_at);
                    g.insert("rows".to_owned(), Value::List(list));
                }
            }
        }
    }
    let mut kept = Vec::new();
    for mut g in groups.into_values() {
        let mut list = newest_first(items(at(&g, "rows")?)?.to_vec(), "received_at")?;
        list.truncate(per_actor);
        if let Value::Dict(d) = &mut g {
            d.insert("rows".to_owned(), Value::List(list));
        }
        if !same(at(&g, "actor")?, owner) {
            kept.push(g);
        }
    }
    Ok(Value::List(newest_first(kept, "last_at")?))
}

fn work_read(get: Get<'_>, path: &str) -> R<Value> {
    or_on_api(get(path), Value::Null)
}

fn daily_notes(get: Get<'_>, day: Date) -> R<Value> {
    or_on_api(get(&format!("/daily?day={day}")), Value::List(Vec::new()))
}

fn note_schemas(get: Get<'_>) -> R<Value> {
    Ok(match or_on_api(get("/types"), Value::Null)? {
        rows @ Value::List(_) => rows,
        _ => Value::List(Vec::new()),
    })
}

fn day_api(day: Date) -> String {
    format!("/day?{}", urlencode(&[("date", day.iso())]))
}

fn day_record(get: Get<'_>, day: Date) -> R<Value> {
    or_on_api(get(&day_api(day)), Value::Null)
}

fn saved_order(get: Get<'_>) -> R<Value> {
    or_on_api(get("/prefs"), empty_dict())
}

fn routines(get: Get<'_>, lo: Date, hi: Date) -> R<Value> {
    match get(&format!("/routines?from={lo}&to={hi}")) {
        Ok(v) => Ok(at(&v, "routines")?.clone()),
        Err(Stop::Api(..)) => Ok(Value::Null),
        Err(other) => Err(other),
    }
}

fn card_row(r: &Value, kind: Option<&str>) -> R<Value> {
    Ok(Value::dict([
        ("id", at(r, "id")?.clone()),
        (
            "kind",
            match kind {
                Some(k) => Value::str(k),
                None => at(r, "kind")?.clone(),
            },
        ),
        ("title", at(r, "title")?.clone()),
        ("day", get(r, "day")?.clone()),
        ("version", get(r, "version")?.clone()),
    ]))
}

/// 캔버스 고르기 화면의 재료. 캔버스는 사람이 다루는 일만 두므로 저장소 프로젝트와,
/// 하위가 모두 저장소인 영역은 뺀다. 영역에 바로 붙은 일이 있어도 뺀다(저장소 일은 /dev 에서 본다, 11/16).
/// 하위는 페이지의 children 으로 본다: parent 와 area 로 이어진 프로젝트가 다 들고, 보관한 것도 든다.
/// 영역은 몇 개뿐이라 하나씩 읽는다.
fn canvas_places(get: Get<'_>) -> R<Value> {
    let mut groups = projects(get, &CANVAS_KINDS)?;
    let Value::Dict(m) = &mut groups else { return Ok(groups) };
    m.insert("repo".to_owned(), Value::List(Vec::new()));
    if let Some(Value::List(areas)) = m.get("area").cloned() {
        let mut kept = Vec::new();
        for a in areas {
            let all_repo = match or_on_api(get(&format!("/project?id={}", str_of(at(&a, "id")?))), Value::Null)? {
                Value::Null => false,
                p => {
                    // 서랍은 판의 줄이 아니라 세지 않는다(`core.board_view`). 저장소와 서랍만 둔 영역도 저장소만 둔 영역처럼 빠진다
                    let sub = |k: &Value, want: &str| matches!(get_key(k, "subkind"), Ok(Some(Value::Str(s))) if s == want);
                    let kids: Vec<&Value> = items(at(at(&p, "project")?, "children")?)?.iter().filter(|k| !sub(k, "drawer")).collect();
                    !kids.is_empty() && kids.iter().all(|k| sub(k, "repo"))
                }
            };
            if !all_repo {
                kept.push(a);
            }
        }
        m.insert("area".to_owned(), Value::List(kept));
    }
    Ok(groups)
}

/// 캔버스 하나를 그릴 자료: 판, 인박스, 프로젝트 없는 작업일지, 옮겨 갈 곳.
fn canvas_data(get: Get<'_>, root: i64) -> R<Value> {
    let (inbox, logs) = (inbox_api(), canvas_logs());
    let (board, inbox, logs) = (format!("/board?id={root}"), inbox.as_str(), logs.as_str());
    let mut all = jobs!["board" => || get(&board), "inbox" => move || get(inbox), "logs" => move || get(logs), "project" => || get("/projects?all=1")];
    for k in CANVAS_KINDS {
        all.extend(jobs![k => move || get(&format!("/projects?subkind={k}&all=1"))]);
    }
    let d = fetch_concurrently(all)?;
    let mut places = Vec::new();
    for k in ["project", "client", "repo", "area"] {
        for p in items(at(&d, k)?)? {
            if !matches!(at(p, "id")?, Value::Null) {
                places.push(Value::dict([
                    ("id", at(p, "id")?.clone()),
                    ("name", at(p, "name")?.clone()),
                    ("subkind", at(p, "subkind")?.clone()),
                    ("stage", at(p, "stage")?.clone()),
                ]));
            }
        }
    }
    let inbox = at(&d, "inbox")?;
    let mut cards = Vec::new();
    for r in items(at(inbox, "todo")?)?.iter().chain(items(at(inbox, "blocked")?)?) {
        cards.push(card_row(r, None)?);
    }
    let mut logs = Vec::new();
    for r in items(at(at(&d, "logs")?, "items")?)? {
        if matches!(at(r, "project")?, Value::Null) {
            logs.push(card_row(r, Some("note"))?);
        }
    }
    let mut out = IndexMap::new();
    out.insert("board".to_owned(), at(&d, "board")?.clone());
    out.insert("inbox".to_owned(), Value::List(cards));
    out.insert("logs".to_owned(), Value::List(logs));
    out.insert("places".to_owned(), Value::List(places));
    Ok(Value::Dict(out))
}

/// 노트를 쪽을 이어 붙여 한 화면에 보이는 쪽 수의 끝(`joined_note`). 이어 붙이면 `NOTE_MAX` 안이다.
pub const JOIN_PARTS: usize = edits::NOTE_MAX.div_ceil(PART_CHARS);

/// 쪽으로 나뉜 항목의 쪽 본문들(1쪽은 `first`). 나머지 쪽은 함께 읽는다. 읽는 사이 판이 바뀌면 None.
fn part_bodies(get: Get<'_>, id: &str, first: &Value) -> R<Option<Vec<String>>> {
    let parts = get_key(first, "body_parts")?.map_or(Ok(1), crate::v::num)?;
    part_bodies_upto(get, id, first, parts)
}

/// `part_bodies` 의 1~`parts` 쪽까지만.
fn part_bodies_upto(get: Get<'_>, id: &str, first: &Value, parts: i128) -> R<Option<Vec<String>>> {
    let mut pages = vec![match get_key(first, "body")? {
        Some(Value::Str(b)) => b.clone(),
        _ => String::new(),
    }];
    if parts < 2 {
        return Ok(Some(pages));
    }
    let mut jobs = Vec::new();
    for n in 2..=parts {
        jobs.extend(jobs![n.to_string() => move || get(&format!("/item?id={id}&part={n}"))]);
    }
    let got = fetch_concurrently(jobs)?;
    for n in 2..=parts {
        let p = at(&got, &n.to_string())?;
        if !same(at(p, "version")?, at(first, "version")?) {
            return Ok(None);
        }
        pages.push(s_of(at(p, "body")?)?.to_owned());
    }
    Ok(Some(pages))
}

/// 절 주소의 쪽 찾기(`/heads?id=`). `{"pages": {제목 id: 쪽}}`. 쪽으로 나뉜 노트 화면에서 주소의 `#절` 이 지금 쪽에 없으면
/// 화면 JS(edit.js)가 읽고 그 쪽(`?part=`)으로 간다. 쪽 없이 열면 이어 붙여 보이는 노트는 모두 0(쪽 없이 연다).
/// 쪽은 화면 쪽(`mdhtml::seam_pages`), 표는 `mdhtml::page_heads` 다(끊긴 링크 칸과 같은 규칙).
pub fn heads(get: Get<'_>, id: &str) -> R<Value> {
    let first = get(&format!("/item?id={id}"))?;
    let title = if is(at(&first, "kind")?, "note") { Some(s_of(at(&first, "title")?)?) } else { None };
    let (pages, joined) = match joined_note(get, id, &first)? {
        Some(it) => (vec![s_of(at(&it, "body")?)?.to_owned()], true),
        None => (part_bodies(get, id, &first)?.map(|p| crate::mdhtml::seam_pages(&p)).unwrap_or_default(), false),
    };
    let found = crate::mdhtml::page_heads(&pages, title);
    let pages = found.into_iter().map(|(h, p)| (h, Value::int(if joined { 0 } else { p as i128 }))).collect();
    Ok(Value::dict([("pages", Value::Dict(pages))]))
}

/// 이어 붙이지 않은 쪽 나뉜 항목의 이 쪽 본문을 화면 쪽(`mdhtml::seam_pages`, 줄·블록 경계)으로 바꾼 항목. `body_seam` 이 참이다.
/// n 쪽은 1~n+1 쪽을 함께 읽는다. 읽는 사이 판이 바뀌면 한 번 다시 읽는다(그 판의 항목으로 보인다).
/// 그래도 못 맞추면 API 의 쪽에 `body_seam` 거짓을 달아 화면이 새로고침하라고 알린다(이웃 쪽과 글이 빠지거나 겹칠 수 있다).
/// 한 쪽이면 None.
fn seamed(get: Get<'_>, id: &str, it: &Value) -> R<Option<Value>> {
    let parts = get_key(it, "body_parts")?.map_or(Ok(1), crate::v::num)?;
    let n = get_key(it, "body_part")?.map_or(Ok(1), crate::v::num)?;
    if parts < 2 || !(1..=parts).contains(&n) {
        return Ok(None);
    }
    let mut base = it.clone();
    for again in [false, true] {
        let first = if n == 1 && !again { Ok(base.clone()) } else { get(&format!("/item?id={id}")) };
        let Ok(first) = first else { break };
        if again {
            // 다시 읽은 판으로 보인다. 쪽 수가 바뀌었으면 못 맞춘 것
            if get_key(&first, "body_parts")?.map_or(Ok(1), crate::v::num)? != parts {
                break;
            }
            let Value::Dict(mut b) = first.clone() else { break };
            b.insert("body_part".to_owned(), Value::int(n));
            base = Value::Dict(b);
        } else if !same(at(&first, "version")?, at(it, "version")?) {
            continue;
        }
        // 이 쪽의 두 경계는 앞의 글과 다음 쪽만 본다(`seam_pages`)
        // 판이 다르면(None) 한 번 다시 읽고, 읽기 실패(시간 초과 포함)면 멈춘다(알림이 늦어지지 않게)
        let Ok(got) = part_bodies_upto(get, id, &first, (n + 1).min(parts)) else { break };
        let Some(pages) = got else { continue };
        let Some(page) = crate::mdhtml::seam_pages(&pages).into_iter().nth(n as usize - 1) else { break };
        let Value::Dict(mut b) = base else { return Ok(None) };
        b.insert("body".to_owned(), Value::Str(page));
        b.insert("body_seam".to_owned(), Value::Bool(true));
        return Ok(Some(Value::Dict(b)));
    }
    let Value::Dict(mut b) = it.clone() else { return Ok(None) };
    b.insert("body_seam".to_owned(), Value::Bool(false));
    Ok(Some(Value::Dict(b)))
}

/// 캔버스가 그리는 중에 읽는 길. 판 다시 받기, 찾기, 고치기 칸의 본문.
/// 쪽으로 나뉜 노트 본문을 이어 붙인 항목. 이으면 NOTE_MAX 안이라 화면에서 통째로 읽고 고친다.
/// 노트가 아니거나, 한 쪽이거나, 너무 길거나, 읽는 사이 판이 바뀌면 None 이고 쪽 나눔을 그대로 둔다.
pub(crate) fn joined_note(get: Get<'_>, id: &str, first: &Value) -> R<Option<Value>> {
    let parts = get_key(first, "body_parts")?.map_or(Ok(1), crate::v::num)?;
    if !is(at(first, "kind")?, "note") || parts < 2 || parts > JOIN_PARTS as i128 {
        return Ok(None);
    }
    let Some(pages) = part_bodies(get, id, first)? else { return Ok(None) };
    let body = pages.concat();
    if chars(&body) > edits::NOTE_MAX {
        return Ok(None);
    }
    let Value::Dict(mut it) = first.clone() else { return Ok(None) };
    it.insert("body".to_owned(), Value::Str(body));
    it.insert("body_part".to_owned(), Value::int(1));
    it.insert("body_parts".to_owned(), Value::int(1));
    Ok(Some(Value::Dict(it)))
}

pub fn canvas_json(get: Get<'_>, query: &str) -> R<(u16, Value)> {
    let qs = parse_qs(query);
    let answer = (|| {
        // @ 후보: 사람, 장소, 영역, 거래처, 프로젝트. 일정 칸과 본문 칸이 한 번 받아 둔다(`[[id, 이름, 종류], …]`)
        if qs.contains_key("who") {
            return Ok((200, Value::dict([("who", who_rows(&projects(get, &["client", "area", "person", "place"])?)?)])));
        }
        if let Some(name) = first(&qs, "heads") {
            return Ok((200, Value::dict([("heads", head_choices(get, name)?)])));
        }
        if let Some(q) = first(&qs, "q") {
            let found = get(&format!("/items?{}", urlencode(&[("kind", "all"), ("q", q), ("limit", "30")])))?;
            return Ok((200, Value::dict([("found", found)])));
        }
        let Some(item_id) = edits::query_id(first(&qs, "item").or_else(|| first(&qs, "id")).unwrap_or("")) else {
            return Ok((400, Value::dict([("error", Value::str("bad_request"))])));
        };
        if qs.contains_key("item") {
            let it = get(&format!("/item?id={item_id}"))?;
            let body = get_key(&it, "body")?.filter(|b| truthy(b)).map_or(Ok(""), s_of)?;
            let cut = chars(body) > CANVAS_BODY || get_key(&it, "body_parts")?.map_or(Ok(0), crate::v::num)? > 1;
            return Ok((
                200,
                Value::dict([
                    ("id", Value::int(item_id.into())),
                    ("kind", at(&it, "kind")?.clone()),
                    ("version", at(&it, "version")?.clone()),
                    ("body", Value::Str(slice(body, 0, CANVAS_BODY))),
                    ("cut", Value::Bool(cut)),
                ]),
            ));
        }
        Ok((200, canvas_data(get, item_id)?))
    })();
    match answer {
        Err(Stop::Api(Status::Code(code), _)) if code < 500 => Ok((code, Value::dict([("error", Value::str("api"))]))),
        Err(Stop::Api(..)) => Ok((502, Value::dict([("error", Value::str("api"))]))),
        other => other,
    }
}

/// 쓰는 칸의 `[[이름#` 뒤에 권할 제목 글(`/canvas.json?heads=이름`). 이름은 `[[이름]]` 을 누를 때와 같은 규칙(`/names` exact)으로
/// 하나일 때만 찾는다. `[[이름#제목]]` 으로 적었을 때 읽는 화면이 그 제목으로 가는 것만 낸다:
/// 링크에 못 쓰는 글자(`[`, `]`, `|`)가 든 제목과 같은 글의 둘째 제목(id 에 `-2` 가 붙는다)은 뺀다. `#` 은 id 에 없으니 떼고 낸다.
fn head_choices(get: Get<'_>, name: &str) -> R<Value> {
    let none = || Ok(Value::List(Vec::new()));
    if name.is_empty() || chars(name) > 200 {
        return none();
    }
    let found = get(&format!("/names?{}", urlencode(&[("q", name), ("exact", "1"), ("limit", "5")])))?;
    let [one] = items(&found)? else { return none() };
    if is(at(one, "kind")?, "project") {
        return none();
    }
    let id = str_of(at(one, "id")?);
    let first = get(&format!("/item?id={id}"))?;
    let Some(pages) = part_bodies(get, &id, &first)? else { return none() };
    let body = pages.concat();
    let shown = if is(at(&first, "kind")?, "note") {
        crate::mdhtml::without_title_line(&body, s_of(at(&first, "title")?)?)
    } else {
        std::borrow::Cow::Borrowed(body.as_str())
    };
    let heads = crate::mdhtml::render_doc(&shown, None, false, false).1;
    let texts = heads.into_iter().filter_map(|h| {
        let text = h.text.replace('#', "");
        (!text.contains(['[', ']', '|']) && crate::mdhtml::heading_frag(&format!("#{text}")).as_deref() == Some(h.id.as_str()))
            .then(|| Value::Str(text))
    });
    Ok(Value::List(texts.collect()))
}

/// 사람, 장소가 앞이고 그다음 영역, 거래처, 프로젝트. 틀 안에서는 최근에 이어진 것이 앞이다.
fn who_rows(got: &Value) -> R<Value> {
    let mut out = Vec::new();
    for k in ["person", "place", "area", "client", "project"] {
        let rows = get(got, k)?;
        if !truthy(rows) {
            continue;
        }
        let mut rows: Vec<&Value> = items(rows)?.iter().filter(|r| !matches!(get(r, "id"), Ok(Value::Null))).collect();
        rows.sort_by_key(|r| std::cmp::Reverse(get(r, "last_at").ok().and_then(|v| s_of(v).ok()).unwrap_or("").to_owned()));
        for r in rows {
            out.push(Value::List(vec![at(r, "id")?.clone(), at(r, "name")?.clone(), Value::str(k)]));
        }
    }
    Ok(Value::List(out))
}

fn project_choices(get: Get<'_>, t: &Value, got: &Value) -> R<Value> {
    let Value::Dict(groups) = got else { return Err(crash("AttributeError: values")) };
    let mut out = Vec::new();
    for (k, ps) in groups {
        if pages::WHO_KINDS.contains(&k.as_str()) {
            continue; // 사람과 장소는 일이 사는 곳이 아니다
        }
        for p in items(ps)? {
            if !is(at(p, "name")?, NO_PROJECT) {
                let mut row =
                    Value::dict([("id", at(p, "id")?.clone()), ("name", at(p, "name")?.clone()), ("subkind", at(p, "subkind")?.clone())]);
                // 영역 칩이 「큰 > 작은」을 알게 큰 영역을 싣는다(area_rows). 든 할 일 수는 영역 칸의 후보 순서다(area_hints)
                if let (Some(up), Value::Dict(d)) = (get_key(p, "parent_id")?, &mut row) {
                    d.insert("parent_id".to_owned(), up.clone());
                }
                if let (true, Value::Dict(d)) = (is(at(p, "subkind")?, "area"), &mut row) {
                    for n in ["todo", "blocked", "done", "cancelled"] {
                        if let Some(v) = get_key(p, n)? {
                            d.insert(n.to_owned(), v.clone());
                        }
                    }
                }
                out.push(row);
            }
        }
    }
    let project = at(t, "project_id")?;
    if !matches!(project, Value::Null) {
        let mut listed = false;
        for p in &out {
            listed |= same(project, at(p, "id")?);
        }
        if !listed {
            let name = at(t, "project")?.clone();
            let holder = get(&format!("/item?id={}", str_of(project)))?;
            out.push(Value::dict([("id", project.clone()), ("name", name), ("subkind", at(&holder, "subkind")?.clone())]));
        }
    }
    Ok(Value::List(out))
}

/// 고치는 칸에 넣을 본문. 나뉜 긴 본문은 화면에서 못 고친다(null).
fn edit_body(t: &Value) -> R<Value> {
    let body = get(t, "body")?;
    let parts_one = get_key(t, "body_parts")?.is_none_or(|p| same(p, &Value::int(1)));
    let text = if truthy(body) { s_of(body)? } else { "" };
    Ok(if parts_one && chars(text) <= edits::LOG_MAX { Value::str(text) } else { Value::Null })
}

pub fn edit_form(get: Get<'_>, task_id: i64, owner: &Value) -> E<Value> {
    let item = format!("/item?id={task_id}");
    let got = fetch_concurrently(jobs!["task" => || get(&item), "projects" => || projects(get, &HOME_KINDS)])?;
    let t = at(&got, "task")?;
    if !is(at(t, "kind")?, "task") {
        return Err(Refused::new("not_a_task").into());
    }
    let rows = project_choices(get, t, at(&got, "projects")?)?;
    let or_list = |k: &str| -> R<Value> {
        let v = get_key(t, k)?.filter(|v| truthy(v));
        Ok(v.cloned().unwrap_or(Value::List(Vec::new())))
    };
    let mut task = IndexMap::new();
    for k in ["id", "version", "title", "day", "status", "project_id", "project"] {
        task.insert(k.to_owned(), at(t, k)?.clone());
    }
    task.insert("body".to_owned(), edit_body(t)?);
    task.insert("tags".to_owned(), or_list("tags")?);
    task.insert("areas".to_owned(), or_list("areas")?);
    task.insert("with".to_owned(), or_list("with")?);
    // 영역 칸은 한 장 화면과 같은 HTML 이다(칩 줄, 후보, 고르는 칸). edit.js 가 고치기 칸의 빈 영역 줄과 바꿔 끼운다
    let area_box = pages::area_box(t, &rows)?;
    Ok(Value::dict([
        ("task", Value::Dict(task)),
        ("projects", rows),
        ("area_box", Value::Str(area_box)),
        ("made", Value::Str(pages::made_line(t, owner, today())?)),
    ]))
}

pub fn api_refusal(status: Status, body: &Value, op: Option<&Op>) -> R<(u16, Value)> {
    let code = match status {
        Status::Timeout => return Ok((504, Value::dict([("error", Value::str("api_timeout"))]))),
        Status::Unreachable => return Ok((502, Value::dict([("error", Value::str("api_down"))]))),
        Status::Code(code) => code,
    };
    let err = match body {
        Value::Dict(d) => d.get("error"),
        _ => None,
    };
    let err = match err {
        Some(Value::Str(err)) if code >= 300 => err.as_str(),
        _ => return Ok((500, Value::dict([("error", Value::str("internal"))]))),
    };
    let kept: &[&str] = match (op, err) {
        (Some(op), "version_conflict") => op.kept,
        (_, "unknown_project") => &["project", "candidates"],
        (_, "unknown_area") => &["area", "candidates"],
        (_, "unknown_with") => &["with", "candidates"],
        _ => &[],
    };
    let shown = op.and_then(|op| op.renames.iter().find(|r| r.0 == err)).map_or(err, |r| r.1);
    let mut out = IndexMap::new();
    out.insert("error".to_owned(), Value::str(shown));
    for k in kept {
        let v = get(body, k)?.clone();
        // 충돌 답의 본문은 첫 쪽이다. 칸에 넣으면 다시 저장이 긴 본문을 자른다
        let v = match v {
            Value::Dict(mut item) if *k == "item" => {
                let cut = edit_body(&Value::Dict(item.clone()))?;
                item.insert("body".to_owned(), cut);
                Value::Dict(item)
            }
            v => v,
        };
        out.insert((*k).to_owned(), v);
    }
    Ok((code, Value::Dict(out)))
}

struct Drawn {
    code: u16,
    title: String,
    body: String,
    refresh: bool,
    edit: bool,
    here: Option<&'static str>,
    /// 원고 화면(/write)의 CSS·스크립트를 싣는다.
    write: bool,
}

enum Out {
    Page(Drawn),
    Moved(String),
}

/// 전체 노트 목록의 「끊긴 링크」 칸(`GET /notes/broken`, 목록이 먼저 그려진 뒤 화면이 읽는다). 두 읽기를 함께 한다.
/// 둘 다 읽었을 때만 그 수를 그날 줄에 남긴다(`draw_days`). 못 읽은 쪽은 없는 셈 치고 그린다. 함수가 없거나 읽기가 실패해도 오류를 내지 않는다.
pub fn notes_broken(get: Get<'_>, state_dir: Option<&std::path::Path>) -> R<String> {
    let quiet = |path: &'static str| (path.to_owned(), Box::new(move || Ok(get(path).unwrap_or(Value::Null))) as _);
    let Ok(Value::Dict(mut both)) = fetch_concurrently(vec![quiet("/dangling?limit=100"), quiet("/section_refs")]) else {
        return Ok(String::new());
    };
    let dangling = both.shift_remove("/dangling?limit=100").filter(|d| matches!(d, Value::List(_)));
    let sections = both.shift_remove("/section_refs").unwrap_or(Value::Null);
    let read = dangling.is_some() && matches!(sections, Value::Dict(_));
    let data = Value::dict([("dangling", dangling.unwrap_or(Value::List(Vec::new()))), ("sections", sections)]);
    if read && let Some(sd) = state_dir {
        crate::draw_days::record_broken(&crate::draw_days::NOTES, sd, &crate::date::now_kst().date.iso(), pages::broken_count(&data)?);
    }
    pages::dangling_fold(&data)
}

fn page(title: impl Into<String>, body: String) -> R<Out> {
    Ok(Out::Page(Drawn { code: 200, title: title.into(), body, refresh: true, edit: false, here: None, write: false }))
}

fn missing() -> R<Out> {
    Ok(Out::Page(Drawn {
        code: 404,
        title: "Engram".to_owned(),
        body: NOT_FOUND.to_owned(),
        refresh: true,
        edit: false,
        here: None,
        write: false,
    }))
}

struct Ctx<'a> {
    ops: &'a Ops,
    qs: &'a Qs,
    msg: &'a str,
    local: bool,
    /// 이 요청을 보낸 기기가 고칠 수 있는 기기(주인)인지. 예약 작업과 장부 화면이 보고, `get` 이 주인 범위 읽기에 소유자 토큰을 실을지 정한다.
    mine: bool,
    get: Get<'a>,
    owner: &'a Value,
    tiles: &'a Value,
    order: &'a Value,
}

/// `pages.RETRO in tags`.
fn has_tag(tags: &Value, tag: &str) -> R<bool> {
    match tags {
        Value::List(x) => Ok(x.iter().any(|t| is(t, tag))),
        Value::Dict(x) => Ok(x.contains_key(tag)),
        Value::Str(x) => Ok(x.contains(tag)),
        _ => Err(crash("TypeError: argument is not iterable")),
    }
}

fn board_page(c: &Ctx<'_>, view: &str, day: Option<Date>) -> R<Out> {
    let (ops, get, owner) = (c.ops, c.get, c.owner);
    let (lo, hi) = pages::period_bounds(view, day, today())?;
    let (period, inbox, notes) = (format!("/period?from={lo}&to={hi}"), inbox_api(), "/items?kind=note&limit=5");
    let mut all = jobs!["period" => || get(&period)];
    if view == "day" {
        all.extend(jobs![
            "inbox" => || get(&inbox),
            "daily" => move || daily_notes(get, lo),
            "types" => move || note_schemas(get),
            "record" => move || day_record(get, lo),
        ]);
        if lo == today() {
            // 모듈 카드는 오늘 화면에만. 못 읽어도(옛 API) 대시보드는 그린다
            for card in DAY_CARDS.iter().chain(DAY_CHIPS).filter(|x| ops.modules.is_on(x.module)) {
                all.extend(jobs![card.key => move || or_on_api(get(card.api), Value::Null)]);
            }
            // 받은 줄 알림 칩(`pages::got_chips`). 못 읽으면 줄이 없을 뿐이다
            all.extend(jobs!["shares" => move || or_on_api(get("/shares"), Value::Null)]);
            // 다시 보기 카드(`pages::again_card`). 못 읽으면 카드가 없을 뿐이다
            all.extend(jobs!["highlights" => move || or_on_api(get(&format!("/highlights?day={lo}")), Value::Null)]);
        }
    }
    if view != "day" && lo <= today() && today() <= hi {
        // 칸이 있는 주간·월간에서, 오늘이 든 기간을 볼 때만 추이와 레벨을 읽는다. 둘 다 못 읽어도 그린다
        all.extend(jobs!["trend" => move || work_read(get, "/trend"), "progress" => move || work_read(get, "/progress")]);
    }
    all.extend(jobs![
        "routines" => move || routines(get, lo, hi),
        "projects" => move || no_books(projects(get, &HOME_KINDS)?),
        "notes" => move || get(notes),
        "triage" => move || Ok(Value::int(len(&get("/triage?limit=20")?)?)),
        "work" => move || work_read(get, "/work/now"),
        "activity" => move || {
            let mut kept = Vec::new();
            for g in items(&get("/activity?days=7&per_actor=3")?)? {
                if !same(at(g, "actor")?, owner) {
                    kept.push(g.clone());
                }
            }
            Ok(Value::List(kept))
        },
        "modules" => move || fetch_modules(&ops.tiles, 7),
        "status" => move || ops.status(),
    ]);
    let Value::Dict(mut d) = fetch_concurrently(all)? else { return Err(crash("TypeError: d")) };
    if let Some(period) = d.get_mut("period") {
        *period = outside::mix(std::mem::replace(period, Value::Null), outside_file(ops).as_ref(), lo, hi)?;
    }
    let mut drawn = Vec::new();
    for card in DAY_CARDS {
        if let Some(v) = d.shift_remove(card.key) {
            drawn.push(Value::List(vec![Value::str(card.key), Value::Str((card.draw)(&v, today())?)]));
        }
    }
    d.insert("module_cards".to_owned(), Value::List(drawn));
    let mut chips = String::new();
    for chip in DAY_CHIPS {
        if let Some(v) = d.shift_remove(chip.key) {
            chips += &(chip.draw)(&v, today())?;
        }
    }
    d.insert("module_chips".to_owned(), Value::Str(chips));
    let modules = d.get("modules").unwrap_or(&Value::Null);
    let mut runs = Vec::new();
    for t in items(&ops.tiles)? {
        runs.extend(pages::run_rows(s_of(at(t, "title")?)?, at(modules, s_of(at(t, "slug")?)?)?)?);
    }
    for (k, v) in [
        ("view", Value::str(view)),
        ("lo", Value::Str(lo.iso())),
        ("hi", Value::Str(hi.iso())),
        ("at", day.map_or(Value::Null, |x| Value::Str(x.iso()))),
        ("order", get_of(c.order, "day_cards")?),
        ("runs", Value::List(runs)),
        ("owner", owner.clone()),
        // false 가 아닌 값은 모두 가린다. 잘못 적은 값이 제목을 드러내지 않게
        ("hide_retro", Value::Bool(ops.cfg.status("hide_retro_titles")?.is_some_and(|v| !matches!(v, Value::Bool(false))))),
    ] {
        d.insert(k.to_owned(), v);
    }
    page("대시보드", pages::board(&Value::Dict(d), c.tiles)?)
}

/// 외부 달력 파일. 폴더를 모르면(설정에 없으면) 쓰지 않는 것으로 본다.
fn outside_file(ops: &Ops) -> Option<Value> {
    ops.cfg.state_dir().ok().and_then(|sd| outside::load(&sd))
}

fn get_of(d: &Value, k: &str) -> R<Value> {
    Ok(get(d, k)?.clone())
}

fn events_page(c: &Ctx<'_>) -> R<Out> {
    let (now, get) = (today(), c.get);
    let (m, w, t, d, ev) = (first(c.qs, "m"), first(c.qs, "w"), first(c.qs, "t"), first(c.qs, "d"), first(c.qs, "e"));
    let this_month = Date { d: 1, ..now };
    // 틀은 달(m)이나 주(w, 그 주의 아무 날), 사흘(t, 첫날) 가운데 하나다. 모두 없으면 이번 달이다
    let span = match (m, w, t) {
        (None, None, None) => Some(pages::Span::Month(this_month)),
        (Some(m), None, None) => pages::parse_month(m).map(pages::Span::Month),
        (None, Some(w), None) => parse_day(w).map(pages::Span::week_of).transpose()?,
        (None, None, Some(t)) => parse_day(t).map(pages::Span::Days),
        _ => None,
    };
    let sel = d.and_then(parse_day);
    let pick = match ev {
        Some(ev) if isdigit(ev) && chars(ev) < 16 => {
            // ²·① 은 isdigit 이지만 int 가 못 읽는다
            let n = parse_int(ev).ok_or_else(|| crash("ValueError: int"))?;
            Some(n.parse::<i64>().map_err(|_| crash("ValueError: int"))?)
        }
        _ => None,
    };
    let Some(span) = span else { return missing() };
    let (lo, hi) = span.bounds()?;
    if (d.is_some() && !sel.is_some_and(|s| lo <= s && s <= hi)) || (ev.is_some() && pick.is_none()) {
        return missing();
    }
    let here = match span {
        pages::Span::Month(month) => month == this_month,
        pages::Span::Week(_) | pages::Span::Days(_) => lo <= now && now <= hi,
    };
    let sel = sel.or(here.then_some(now));
    let start = sel.unwrap_or(span.start());
    let (grid, ahead) = (format!("/period?from={lo}&to={hi}"), format!("/period?from={start}&to={}", start.plus(41)));
    // 고른 일정은 판(바로 고치기)과 본문(메모), 연결(이어진 할 일)도 읽는다. 지워졌거나 못 읽으면 날짜·시각만 읽기 전용으로 펼친다
    let (item, links) = (format!("/item?id={}", pick.unwrap_or(0)), format!("/links?id={}", pick.unwrap_or(0)));
    let more = || -> R<Value> {
        if pick.is_none() {
            return Ok(Value::Null);
        }
        Ok(fetch_concurrently(jobs!["item" => || get(&item), "links" => || get(&links)]).unwrap_or(Value::Null))
    };
    let got = fetch_concurrently(jobs!["grid" => || get(&grid), "ahead" => || get(&ahead), "picked" => more])?;
    let file = outside_file(c.ops);
    let mix = |k: &str, lo: Date, hi: Date| outside::mix(get_of(&got, k)?, file.as_ref(), lo, hi);
    let (grid, ahead) = (mix("grid", lo, hi)?, mix("ahead", start, start.plus(41))?);
    let late = outside::late(file.as_ref(), date::now());
    let cal = pages::Cal { at: span, today: now, sel, pick, picked: at(&got, "picked")?, late: &late };
    page("일정", pages::calendar_page(&grid, &ahead, &cal)?)
}

/// `/notes` 주소의 조건을 읽은 것. 노트 한 장 화면도 주소의 `in=이름:값` 을 같은 모양으로 풀어(`in_qs`) 이것으로 읽는다(노트 1-3).
struct NoteCond<'a> {
    tags: Vec<String>,
    q: Option<&'a str>,
    /// 정렬(`sort`). 기본(맨 앞)과 모르는 값은 싣지 않는다
    sort: Option<&'a str>,
    /// 쓴 사람(`who`)과 거르기. 화면에 넘겨 링크마다 들고 가게 한다
    look: Vec<(&'a str, &'a str)>,
    /// 「이 가지만 보기」: 영역 id 나 `tags`·`types`
    root: Option<&'a str>,
    /// `/items` 에 보낼 조건(줄 수 `limit`·`offset` 은 `note_rows` 가 붙인다)
    want: Vec<(&'a str, &'a str)>,
    /// 나무 재료의 주소. 가지별 수는 쓴 사람만 따르고 다른 거르기는 따르지 않는다
    tree: String,
}

fn note_cond<'a>(qs: &'a Qs, owner: &'a Value, day: &str) -> R<NoteCond<'a>> {
    let tags: Vec<&str> = qs.get("tag").map_or(Vec::new(), |t| t.iter().map(String::as_str).filter(|t| !t.is_empty()).collect());
    let q = Some(strip(first(qs, "q").unwrap_or(""))).filter(|q| !q.is_empty());
    let mut want = vec![("kind", "note")];
    want.extend(tags.iter().map(|t| ("tag", *t)));
    want.extend(q.map(|q| ("q", q)));
    let sort = first(qs, "sort").filter(|s| pages::NOTE_SORTS[1..].iter().any(|(k, _)| k == s));
    want.extend(sort.map(|s| ("sort", s)));
    // 쓴 사람(`who`, 2026-12-20 결정: 봇이 쓴 노트는 기본 목록에서 뺀다). 기본은 내 글(남긴 이름표가 소유자),
    // `bot` 은 그 밖 전부, `all` 은 거르지 않는다. 소유자 이름표를 모르면 가를 수 없어 거르지 않는다
    let me = Some(owner).filter(|o| truthy(o)).map(s_of).transpose()?;
    let who = first(qs, "who").filter(|w| me.is_some() && pages::NOTE_WHO[1..].iter().any(|(k, _)| k == w));
    match (me, who) {
        (Some(me), None) => want.push(("by", me)),
        (Some(me), Some("bot")) => want.push(("not_by", me)),
        _ => {}
    }
    // 거르기: 영역·프로젝트(id), 틀(이름), 기간. 모양이 틀린 값은 버리고, 뒤집힌 기간은 바꿔 읽는다
    let id = |k| first(qs, k).filter(|v| !v.is_empty() && v.len() <= 18 && v.bytes().all(|b| b.is_ascii_digit()));
    let on = |k| first(qs, k).filter(|v| parse_day(v).is_some());
    let typ = first(qs, "type").map(strip).filter(|t| !t.is_empty() && chars(t) <= 64);
    let (from, to) = match (on("from"), on("to")) {
        (Some(f), Some(t)) if f > t => (Some(t), Some(f)),
        both => both,
    };
    let narrow = [("area", id("area")), ("project", id("project")), ("type", typ), ("from", from), ("to", to)];
    let narrow: Vec<(&str, &str)> = narrow.into_iter().filter_map(|(k, v)| Some((k, v?))).collect();
    want.extend(narrow.iter().copied());
    let look = who.map(|w| ("who", w)).into_iter().chain(narrow).collect();
    let mut tree = format!("/note_tree?day={day}");
    if let Some(w) = if me.is_none() { Some("all") } else { who } {
        tree += &format!("&who={w}");
    }
    let root = first(qs, "root").filter(|r| matches!(*r, "tags" | "types")).or_else(|| id("root"));
    Ok(NoteCond { tags: tags.into_iter().map(str::to_owned).collect(), q, sort, look, root, want, tree })
}

impl NoteCond<'_> {
    /// 화면이 볼 것을 목록 답에 적는다: 올해가 아닌 날짜에 연도를 붙이게 오늘, 표시할 정렬·거르기·「이 가지만」.
    fn note(&self, data: &mut Value, day: &str) {
        if let Value::Dict(base) = data {
            base.insert("today".to_owned(), Value::str(day));
            base.extend(self.root.map(|r| ("root".to_owned(), Value::str(r))));
            base.extend(self.sort.map(|s| ("sort".to_owned(), Value::str(s))));
            base.insert("look".to_owned(), Value::Dict(self.look.iter().map(|(k, v)| ((*k).to_owned(), Value::str(*v))).collect()));
        }
    }
}

/// 노트 목록을 `asked` 줄까지 읽는다. API 는 한 번에 NOTES_CHUNK 개까지만 주므로, 더 보려면 offset 으로 이어 받아 한 목록으로 합친다.
fn note_rows(get: Get<'_>, want: &[(&str, &str)], asked: usize) -> R<Value> {
    let mut data = Value::Null;
    let mut got = 0;
    while got < asked {
        let ask = pages::NOTES_CHUNK.min(asked - got);
        let (limit, offset) = (ask.to_string(), got.to_string());
        let mut pairs = want.to_vec();
        pairs.push(("limit", &limit));
        if got > 0 {
            pairs.push(("offset", &offset));
        }
        let mut part = get(&format!("/items?{}", urlencode(&pairs)))?;
        let rows = match at(&part, "items")? {
            Value::List(l) => l.len(),
            _ => return Err(crash("TypeError")),
        };
        if got == 0 {
            data = part;
        } else if let (Value::Dict(base), Value::Dict(next)) = (&mut data, &mut part)
            && let (Some(Value::List(all)), Some(Value::List(more))) = (base.get_mut("items"), next.shift_remove("items"))
        {
            all.extend(more);
        }
        got += rows;
        if rows < ask {
            break;
        }
    }
    Ok(data)
}

/// 주소의 `in=이름:값` 들을 `/notes` 주소 모양으로 푼다(`/item/7?in=tag:메모&in=who:bot` 은 `/notes?tag=메모&who=bot`).
fn in_qs(qs: &Qs) -> Qs {
    let mut out = Qs::new();
    for (k, v) in qs.get("in").into_iter().flatten().filter_map(|x| x.split_once(':')) {
        out.entry(k.to_owned()).or_default().push(v.to_owned());
    }
    out
}

/// 노트 한 장 화면의 왼쪽 틀(2026-12-20, 노트 1-3): `/notes` 와 같은 나무와, 이 노트를 연 목록(주소의 `in=` 조건)의 앞 `PAGE_ROWS` 줄
/// (`in=n:<줄 수>` 를 주면 그만큼, 목록 칸의 「더보기」).
/// 화면이 원래 읽을 것(`jobs`)과 같이 읽어, 그린 틀과 그 답들을 돌려준다. 틀의 두 읽기는 못 읽어도 화면을 멈추지 않는다(`pages::note_side`).
/// `page` 는 이 틀이 선 화면의 주소다(목록 칸의 정렬·쓴 사람·더보기가 그 화면에 머문다). `it` 은 지금 노트다(먼저 읽은 화면만 준다). 주소에 `in` 이 아예 없으면(찾기·본문 링크·연결로 연 노트) 그 노트가 사는 곳의 목록을 읽는다(노트 1-4).
/// 기본 목록에서 연 노트는 `in=all` 이 실려 와 기본 목록 그대로다.
fn with_side<'a>(c: &Ctx<'a>, id: &str, page: &str, it: Option<&Value>, jobs: Vec<Job<'a>>) -> R<(String, Value)> {
    let (get, day, mut inq) = (c.get, today().iso(), in_qs(c.qs));
    if let Some(it) = it.filter(|_| !c.qs.contains_key("in")) {
        for (k, v) in pages::note_home(it, c.owner)? {
            inq.insert(k.to_owned(), vec![v]);
        }
    }
    let nc = note_cond(&inq, c.owner, &day)?;
    let asked = rows_asked(&inq, pages::NOTES_MAX);
    let mut jobs: Vec<Job<'_>> = jobs;
    jobs.extend(jobs![
        "side list" => || or_on_api(note_rows(get, &nc.want, asked), empty_dict()),
        "side tree" => || or_on_api(get(&nc.tree), Value::Null),
    ]);
    let mut got = fetch_concurrently(jobs)?;
    let Value::Dict(d) = &mut got else { return Err(crash("TypeError")) };
    let mut data = d.shift_remove("side list").unwrap_or_else(empty_dict);
    nc.note(&mut data, &day);
    if let (Value::Dict(base), Some(tree)) = (&mut data, d.shift_remove("side tree")) {
        base.insert("tree".to_owned(), tree);
    }
    Ok((pages::note_side(&data, &nc.tags, nc.q, c.owner, id, it, page)?, got))
}

/// 노트의 옛 판 화면(`/item/<id>?old=0` 은 목록, `?old=<판>` 은 그때 글, `&cmp=1` 을 더하면 지금 글과 비교). 긴 글은 쪽을 이어 붙인다.
/// 노트가 아니거나 그 판까지 남은 본문이 없으면 404 다.
fn old_view(c: &Ctx<'_>, id: &str, old: &str) -> R<Out> {
    let get = c.get;
    let (item, versions) = (format!("/item?id={id}"), format!("/item/versions?id={id}&limit=200"));
    let (side, got) = with_side(c, id, &format!("/item/{id}"), None, jobs!["item" => || get(&item), "versions" => || get(&versions)])?;
    let it = at(&got, "item")?;
    if !is(at(it, "kind")?, "note") || old.is_empty() || old.len() > 9 || !old.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Stop::Api(Status::Code(404), empty_dict()));
    }
    let shown = if old == "0" {
        None
    } else {
        let first = get(&format!("/item/version?id={id}&v={old}"))?;
        let parts = crate::v::num(at(&first, "body_parts")?)?;
        let mut body = s_of(at(&first, "body")?)?.to_owned();
        for n in 2..=parts {
            let p = get(&format!("/item/version?id={id}&v={old}&part={n}"))?;
            body += s_of(at(&p, "body")?)?;
        }
        let Value::Dict(mut s) = first else { return Err(crash("TypeError: version")) };
        s.insert("body".to_owned(), Value::Str(body));
        Some(Value::Dict(s))
    };
    // 「지금 글과 비교」(`cmp=1`). 다른 줄은 API 가 세고, 같은 줄은 위에서 이어 붙인 그때 글로 그린다. 지금 판(목록 맨 위)은 비교하지 않는다
    let newest = items(at(&got, "versions")?)?.first().map(|r| at(r, "version").map(str_of)).transpose()?;
    let cmp = match (&shown, first(c.qs, "cmp")) {
        (Some(_), Some("1")) if newest.as_deref() != Some(old) => Some(get(&format!("/item/version/compare?id={id}&v={old}"))?),
        _ => None,
    };
    let title = s_of(at(it, "title")?)?.to_owned();
    let body = format!(
        r#"{side}<div class="dochead"><h1>{}</h1></div>{}"#,
        crate::v::e(&title),
        pages::old_page(id, at(&got, "versions")?, shown.as_ref(), cmp.as_ref(), c.owner)?
    );
    let retro = has_tag(at(it, "tags")?, pages::RETRO)?;
    let here = Some(if retro { "/retro" } else { "/notes" });
    Ok(Out::Page(Drawn { code: 200, title: format!("{title} 버전 관리"), body, refresh: false, edit: true, here, write: false }))
}

/// 링크 미리보기(`/peek?id=`)의 칸 HTML. 항목과 연결(본문의 `[[ ]]` 를 링크로 그리려고)을 같이 읽는다. 없는 항목은 짧은 안내다.
pub fn peek(get: Get<'_>, id: &str) -> R<String> {
    let (item, links) = (format!("/item?id={id}"), format!("/links?id={id}"));
    match fetch_concurrently(jobs!["item" => || get(&item), "links" => || get(&links)]) {
        Err(Stop::Api(Status::Code(404), _)) => Ok(pages::peek_note("없는 항목이에요")),
        got => {
            let got = got?;
            pages::peek_html(at(&got, "item")?, at(&got, "links")?)
        }
    }
}

fn item_view(c: &Ctx<'_>, id: &str) -> R<Out> {
    let get = c.get;
    if let Some(old) = first(c.qs, "old") {
        return old_view(c, id, old);
    }
    let mut want = vec![("id", id.to_owned())];
    if let Some(part) = first(c.qs, "part") {
        want.push(("part", part.to_owned()));
    }
    let (item, links) = (format!("/item?{}", urlencode(&want)), format!("/links?id={id}"));
    let got = fetch_concurrently(jobs!["item" => || get(&item), "links" => || get(&links)])?;
    let joined = if want.len() == 1 { joined_note(get, id, at(&got, "item")?)? } else { None };
    // 이어 붙이지 못한 긴 글은 쪽 경계를 줄·블록 사이로 옮겨 보인다(표·굵게가 쪽 사이에서 깨지지 않게)
    let joined = match joined {
        Some(j) => Some(j),
        None => seamed(get, id, at(&got, "item")?)?,
    };
    let it = joined.as_ref().map_or_else(|| at(&got, "item"), Ok)?;
    let kind = at(it, "kind")?;
    if is(kind, "project") {
        return Ok(Out::Moved(format!("/project/{id}")));
    }
    let (mut journal, mut choices, mut side) = (Value::Null, Value::List(Vec::new()), String::new());
    if is(kind, "task") {
        // 할 일 페이지는 작업일지와, 「고치기」의 프로젝트 고르기 칸을 함께 읽는다
        let log = format!("/journal?id={id}");
        let more = fetch_concurrently(jobs!["journal" => || get(&log), "projects" => || projects(get, &HOME_KINDS)])?;
        journal = at(&more, "journal")?.clone();
        choices = project_choices(get, it, at(&more, "projects")?)?;
    } else if is(kind, "note") {
        // 노트 페이지는 영역 칸과 왼쪽 틀(나무와 목록)을 같이 읽는다
        let (drawn, more) = with_side(c, id, &format!("/item/{id}"), Some(it), jobs!["areas" => || get("/projects?subkind=area")])?;
        (side, choices) = (drawn, at(&more, "areas")?.clone());
    } else if is(kind, "event") {
        // 일정 페이지는 영역 칸만 읽는다
        choices = get("/projects?subkind=area")?;
    }
    let title = at(it, "title")?;
    let body = pages::item_page(it, at(&got, "links")?, &journal, c.owner, &choices)?;
    // 본문에 끼운 틀 표(`> [!type] 틀 이름`)는 여기서 틀 항목을 읽어 채운다. 없는 틀이면 그 자리에 알린다
    let limit = pages::TYPE_ROWS_MAX.to_string();
    let body = pages::fill_type_slots(&body, today(), |name| {
        or_on_api(get(&format!("/type/items?{}", urlencode(&[("type", name), ("limit", &limit)]))), Value::Null)
    })?;
    // 노트 본문의 `![[노트 이름]]` 문단은 여기서 그 노트를 읽어 상자로 바꾼다. 못 읽은 자리는 글자 그대로 둔다
    let body = if is(kind, "note") { side + &pages::fill_note_embeds(&body, id, |p| or_on_api(get(p), Value::Null))? } else { body };
    // 리베레토로 보낼 수 있는 노트(원고 글과 지운 노트는 아님)면 곁 칸 끝에 리베레토 칸 자리를 둔다. 칸은 libretto.js 가 주인 기기에서만 채운다
    let body = if is(kind, "note")
        && !is(crate::v::get(it, "type")?, pages::LIB_MANUSCRIPT_TYPE)
        && !is(at(it, "status")?, "cancelled")
        && !c.ops.modules.screen_off("/libretto")
    {
        pages::rail_add(&body, &pages::libretto_slot(id))
    } else {
        body
    };
    let edit = is(kind, "task") || is(kind, "note") || is(kind, "event");
    let retro = has_tag(at(it, "tags")?, pages::RETRO)?;
    let here = match kind {
        Value::Str(k) if k == "task" => Some("/tasks"),
        Value::Str(k) if k == "note" => Some(if retro { "/retro" } else { "/notes" }),
        Value::Str(k) if k == "event" => Some("/events"),
        _ => None,
    };
    Ok(Out::Page(Drawn { code: 200, title: s_of(title)?.to_owned(), body, refresh: false, edit, here, write: false }))
}

/// 있는 노트를 편집기로 고치는 쪽(/item/<id>/edit). 본문을 통째로 고칠 수 있는 살아 있는 노트만 연다.
/// 나머지(다른 종류, 쪽으로 나뉜 긴 글, 지운 노트)는 그 항목 화면으로 보낸다.
/// 노트 화면과 같은 왼쪽 틀(나무와 이 노트를 연 목록)을 같이 그려 편집기가 가운데 칸에 선다(2026-12-20, 노트 4-1).
/// 주소의 `in=` 은 돌아갈 노트 화면 주소에도 싣는다.
fn note_edit_view(c: &Ctx<'_>, id: &str) -> R<Out> {
    let get = c.get;
    let first = get(&format!("/item?id={id}"))?;
    let joined = joined_note(get, id, &first)?;
    let it = joined.as_ref().unwrap_or(&first);
    if !is(at(it, "kind")?, "note") || is(at(it, "status")?, "cancelled") || !pages::whole_body(it)? {
        return Ok(Out::Moved(format!("/item/{id}")));
    }
    let (links, shares) = (format!("/links?id={id}"), format!("/shares?item={id}"));
    let (side, got) = with_side(
        c,
        id,
        &format!("/item/{id}/edit"),
        Some(it),
        jobs![
            "links" => || get(&links),
            "projects" => || projects(get, &NOTE_HOME_KINDS),
            "tags" => || or_on_api(get("/tags"), Value::Null),
            // 「자동 반영」 을 켠 공유가 있으면 편집기가 저절로 저장하지 않는다(노트 4-2). 못 읽으면 켠 것으로 본다(`pages::note_edit`)
            "shares" => || or_on_api(get(&shares), Value::Null),
        ],
    )?;
    let choices = project_choices(get, it, at(&got, "projects")?)?;
    let ins: Vec<(&str, &str)> = c.qs.get("in").into_iter().flatten().map(|v| ("in", v.as_str())).collect();
    let back = if ins.is_empty() { format!("/item/{id}") } else { format!("/item/{id}?{}", urlencode(&ins)) };
    let body = side + &pages::note_edit(it, at(&got, "links")?, at(&got, "tags")?, &choices, &back, at(&got, "shares")?)?;
    let retro = has_tag(at(it, "tags")?, pages::RETRO)?;
    Ok(Out::Page(Drawn {
        code: 200,
        title: s_of(at(it, "title")?)?.to_owned(),
        body,
        refresh: false,
        edit: true,
        here: Some(if retro { "/retro" } else { "/notes" }),
        write: false,
    }))
}

/// 본문의 `[[이름]]` 을 누른 곳(`/open?name=`). DB 의 잇는 규칙(`core.name_find` exact)으로 찾아 하나면 그 항목,
/// 없으면 그 이름으로 새 노트 칸(폴더 경로면 마지막 조각), 둘 이상이면 검색으로 보낸다. 없는 이름으로 같은 제목을 또 만들지 않게 한다.
fn open_name(c: &Ctx<'_>, name: &str) -> R<Out> {
    if name.is_empty() || chars(name) > 200 {
        return missing();
    }
    let found = (c.get)(&format!("/names?{}", urlencode(&[("q", name), ("exact", "1"), ("limit", "5")])))?;
    let rows = items(&found)?;
    let key = crate::mdhtml::wiki_key(name);
    let to = match rows {
        [one] => format!("/{}/{}", if is(at(one, "kind")?, "project") { "project" } else { "item" }, str_of(at(one, "id")?)),
        [] => format!("/notes?{}", urlencode(&[("new", crate::mdhtml::wiki_leaf(&key).unwrap_or(key).as_str())])),
        _ => format!("/search?{}", urlencode(&[("q", key.as_str())])),
    };
    Ok(Out::Moved(to))
}

fn project_view(c: &Ctx<'_>, name: &str) -> R<Out> {
    let get = c.get;
    if name == NO_PROJECT || name == INBOX {
        return Ok(Out::Moved("/inbox".to_owned()));
    }
    if !all_digits(name) {
        let found = get(&format!("/resolve?{}", urlencode(&[("name", name)])))?;
        return Ok(Out::Moved(format!("/project/{}", str_of(at(&found, "id")?))));
    }
    let pm = c.ops.modules.is_on("pm");
    let (full, changes, work) =
        (format!("/project?id={name}"), format!("/changes?id={name}&limit={}", pages::CHANGES_ASKED), format!("/work?id={name}"));
    let got = fetch_concurrently(jobs![
        "page" => || get(&full),
        "changes" => || get(&changes),
        "types" => move || note_schemas(get),   // 틀을 못 읽으면 공통 단계로 고친다
        "work" => || work_read(get, &work),
        "names" => move || projects(get, &HOME_KINDS),
        // PM 화면 주소만 쓴다. 못 읽으면 「PM에서 열기」 줄만 없다
        "pm" => move || if pm { or_on_api(get("/pm/waiting"), Value::Null) } else { Ok(Value::Null) },
    ])?;
    let Value::Dict(mut pj) = at(&got, "page")?.clone() else { return Err(crash("TypeError: page")) };
    pj.insert("changes".to_owned(), at(&got, "changes")?.clone());
    pj.insert("names".to_owned(), at(&got, "names")?.clone());
    pj.insert("pm".to_owned(), at(&got, "pm")?.clone());
    let pj = Value::Dict(pj);
    let title = s_of(at(at(&pj, "project")?, "name")?)?.to_owned();
    page(title, pages::project_body(&pj, c.owner, at(&got, "types")?, Some(today()), at(&got, "work")?)?)
}

fn route(c: &Ctx<'_>, path: &str) -> R<Out> {
    // 모듈 화면은 그 모듈 파일이 그린다. 모듈 경로인데 그 파일이 모르는 주소면 없는 페이지다
    if let Some(m) = module_of(path) {
        return (m.1)(c, path).unwrap_or_else(missing);
    }
    let (ops, qs, get, owner) = (c.ops, c.qs, c.get, c.owner);
    if path == "/" {
        let (view, at_day) = (first(qs, "view").unwrap_or("day"), first(qs, "at"));
        let day = at_day.and_then(parse_day);
        if !pages::view_ok(view) || (at_day.is_some() && day.is_none()) {
            return missing();
        }
        let t0 = std::time::Instant::now();
        let out = board_page(c, view, day)?;
        // 가장 많이 여는 오늘 대시보드만 잰다(다른 날·주간·월간은 넘어간다)
        if view == "day"
            && day.is_none()
            && let Ok(sd) = ops.cfg.state_dir()
        {
            crate::draw_days::record(&crate::draw_days::BOARD, &sd, &crate::date::now_kst().date.iso(), t0.elapsed().as_millis(), 0);
        }
        return Ok(out);
    }
    if path == "/open" {
        return open_name(c, strip(first(qs, "name").unwrap_or("")));
    }
    if path == "/search" {
        let q = strip(first(qs, "q").unwrap_or(""));
        // 종류 필터(`k`). 모르는 값은 없는 화면이다
        let kind = first(qs, "k");
        if kind.is_some_and(|k| !pages::SEARCH_KINDS.iter().any(|(known, _)| *known == k)) {
            return missing();
        }
        // 편 수(`n`)보다 하나 더 물어, 더 있는지 안다. API 는 한 번에 NOTES_CHUNK 개까지만 주므로 그 뒤는 offset 으로 이어 받는다.
        let asked = rows_asked(qs, pages::SEARCH_MAX);
        let want = asked + 1;
        let mut rows = Vec::new();
        while !q.is_empty() && rows.len() < want {
            let ask = pages::NOTES_CHUNK.min(want - rows.len());
            let (limit, offset) = (ask.to_string(), rows.len().to_string());
            let mut pairs = vec![("kind", "all"), ("q", q), ("limit", limit.as_str())];
            pairs.extend(kind.map(|k| ("only", k)));
            if !rows.is_empty() {
                pairs.push(("offset", &offset));
            }
            let part = match get(&format!("/items?{}", urlencode(&pairs))) {
                // 거르기 값을 잘못 썼거나(400) 없는 영역이면(409) 오류 화면 대신 빈 결과다. 쓰는 법은 검색 칸 아래 줄에 있다
                Err(Stop::Api(Status::Code(400 | 409), _)) => Value::List(Vec::new()),
                other => other?,
            };
            let Value::List(part) = part else { return Err(crash("TypeError")) };
            let n = part.len();
            rows.extend(part);
            if n < ask {
                break;
            }
        }
        let more = (rows.len() > asked).then_some(asked);
        rows.truncate(asked);
        let found = Value::List(rows);
        let found = if !q.is_empty() && first(qs, "more") == Some("1") { with_meaning(get, q, kind, found)? } else { found };
        return page("검색", pages::search_page(&found, q, kind, today(), more)?);
    }
    if path == "/tabs" {
        let body = pages::tabs_page(c.tiles, &get_of(c.order, "nav")?, &get_of(c.order, "tabs")?, &c.ops.modules)?;
        return Ok(Out::Page(Drawn {
            code: 200,
            title: "탭 바꾸기".to_owned(),
            body,
            refresh: false,
            edit: true,
            here: None,
            write: false,
        }));
    }
    if path == "/review" {
        // 주간 리뷰: `at` 이 든 주(월~일). 없으면 이번 주다. 앞날의 주는 없는 화면이다
        let now = today();
        let asked = first(qs, "at");
        let Some(day) = asked.map_or(Some(now), parse_day) else { return missing() };
        let (lo, hi) = pages::period_bounds("week", Some(day), now)?;
        if lo > now {
            return missing();
        }
        let (period, day_now, retro) = (
            format!("/period?from={lo}&to={hi}"),
            day_api(now),
            format!("/items?{}", urlencode(&[("kind", "note"), ("tag", pages::RETRO), ("limit", "200")])),
        );
        let this_week = now <= hi;
        let got = fetch_concurrently(jobs![
            "period" => || get(&period),
            "today" => || if this_week { get(&day_now) } else { Ok(Value::Null) },
            "projects" => move || if this_week { get("/projects").map(|p| Value::dict([("project", p)])) } else { Ok(Value::Null) },
            "retro" => || get(&retro),
            "progress" => move || if this_week { work_read(get, "/progress") } else { Ok(Value::Null) },
        ])?;
        return page("주간 리뷰", pages::review_page(&got, lo, hi, now, owner)?);
    }
    if path == "/inbox" {
        let inbox = inbox_api();
        let d = fetch_concurrently(jobs!["inbox" => || get(&inbox), "projects" => move || projects(get, &HOME_KINDS)])?;
        return page(INBOX, pages::inbox_page(at(&d, "inbox")?, today(), at(&d, "projects")?)?);
    }
    if path == "/canvas" {
        return page(pages::CANVAS, pages::canvas_picker(&canvas_places(get)?)?);
    }
    if let Some(id) = id_in(path, "/canvas/") {
        let root = id.parse().map_err(|_| crash("ValueError: int"))?;
        let data = canvas_data(get, root)?;
        let title = s_of(at(at(at(&data, "board")?, "root")?, "name")?)?.to_owned();
        let body = pages::canvas_page(&data)?;
        return Ok(Out::Page(Drawn { code: 200, title, body, refresh: false, edit: false, here: None, write: false }));
    }
    if path == "/routines" {
        return page(ROUTINE, pages::routines_page(&get("/routines")?)?);
    }
    if path == "/tasks" {
        // API `/today` 는 서울 날짜라 쓰지 않는다. 다른 화면처럼 보는 기기의 오늘을 읽는다(답의 모양은 같다)
        let now = today();
        let day = day_api(now);
        // 내일부터 이번 주 일요일까지의 할 일과 날짜 없는 할 일 목록. 일요일에는 오늘 하루만 읽어 날짜 없는 목록을 얻는다.
        // 못 읽어도 화면은 그대로 뜬다(날짜 없는 할 일은 수만 보인다)
        let rest = if now.weekday() < 6 {
            format!("/period?from={}&to={}", now.plus(1), now.plus(6 - now.weekday() as i64))
        } else {
            format!("/period?from={now}&to={now}")
        };
        let ahead = || or_on_api(get(&rest), Value::Null);
        // 론도가 끝낸 일(최근 7일). 열 때 먼저 물어 본다(API 가 1분에 한 번까지만 묻는다). 못 읽으면 카드만 없다
        let rondo = ops.modules.is_on("rondo");
        let ai = move || if rondo { or_on_api(get("/rondo/lines?limit=20&fresh=1"), Value::Null) } else { Ok(Value::Null) };
        let d = fetch_concurrently(
            jobs!["today" => || get(&day), "projects" => move || projects(get, &HOME_KINDS), "ahead" => ahead, "ai" => ai],
        )?;
        let ai = pages::rondo_lines_card(at(&d, "ai")?, now)?;
        return page("할 일", pages::tasks_page(at(&d, "today")?, owner, at(&d, "projects")?, at(&d, "ahead")?, &ai)?);
    }
    if path == "/events" {
        return events_page(c);
    }
    if path == "/projects" || path == "/people" {
        // 사람, 장소 탭의 접힌 줄(보관)은 그 종류의 전체 목록에서 고른다. 프로젝트 탭은 프로젝트 전체다
        let kind = if path == "/people" { "person" } else { first(qs, "kind").unwrap_or("project") };
        let every = if pages::WHO_KINDS.contains(&kind) { format!("/projects?subkind={kind}&all=1") } else { "/projects?all=1".to_owned() };
        // 저장소 탭만 영역 이름표를 같이 묻는다(대시보드 같은 다른 목록은 질의가 늘지 않는다)
        let rows = move || {
            if kind == "repo" {
                let asked: Vec<&str> = std::iter::once("project").chain(pages::OTHER_KINDS).collect();
                get(&format!("/projects?subkinds={}&labels=1", asked.join(",")))
            } else {
                projects(get, &pages::OTHER_KINDS)
            }
        };
        let got = fetch_concurrently(jobs!["rows" => rows, "every" => move || get(&every)])?;
        return page(pages::KINDS_PAGE, pages::projects_page(at(&got, "rows")?, today(), at(&got, "every")?, kind)?);
    }
    if path == "/bots" {
        let asked = first(qs, "day");
        let now = today();
        let Some(day) = asked.map_or(Some(now), parse_day).filter(|d| *d <= now) else { return missing() };
        // 론도 연결 켜고 끄기는 오늘 화면에만 둔다(론도를 켠 설정에서만)
        let rondo = day == now && ops.modules.is_on("rondo");
        let pm = day == now && ops.modules.is_on("pm");
        // 봇 묶음은 되돌릴 수 있는 7일 안의 날만 붙인다. 고른 날까지 닿게 묻고 그날 것만 봇마다 접어 둔다(pages::set_fold)
        let back = now.since(day);
        let sets = format!("/sets?days={}&limit=200", back + 1);
        let got = fetch_concurrently(jobs![
            "day" => || bots_on(get, &ops.tiles, day, now, owner),
            "work" => move || if day == now { work_read(get, "/work/now") } else { Ok(Value::Null) },
            "rejects" => move || if day == now { work_read(get, "/rejects") } else { Ok(Value::Null) },
            "door" => move || if rondo { or_on_api(get("/rondo"), Value::Null) } else { Ok(Value::Null) },
            // 론도가 읽는 기억(론도 토큰의 /memories 와 같은 목록). 못 읽으면 카드 줄에 수만 남는다
            "mems" => move || if rondo { or_on_api(get("/rondo/memories"), Value::Null) } else { Ok(Value::Null) },
            "pm" => move || if pm { or_on_api(get("/pm"), Value::Null) } else { Ok(Value::Null) },
            "pm_waiting" => move || if pm { or_on_api(get("/pm/waiting"), Value::Null) } else { Ok(Value::Null) },
            "sets" => move || if back < pages::SET_DAYS { or_on_api(get(&sets), Value::Null) } else { Ok(Value::Null) },
        ])?;
        // 쓰기 거절은 봇 요청의 기록이라 오늘 「봇이 한 일」에 두되, 제목과 한 일 아래 맨 끝에 놓는다
        let rejects = pages::rejects_line(&Value::dict([("rejects", at(&got, "rejects")?.clone())]))?;
        let door =
            pages::rondo_door(at(&got, "door")?, at(&got, "mems")?, now)? + &pages::pm_door(at(&got, "pm")?, at(&got, "pm_waiting")?, now)?;
        return page(
            "봇이 한 일",
            pages::bots_day_page(at(&got, "day")?, owner, day, now, at(&got, "work")?, &door, at(&got, "sets")?)? + &rejects,
        );
    }
    // 봇 묶음 하나. 없는 묶음은 없는 페이지다
    if let Some(id) = id_in(path, "/sets/") {
        return match get(&format!("/set?id={id}")) {
            Ok(s) => page("봇 묶음", pages::set_page(&s, today())?),
            Err(Stop::Api(Status::Code(404), _)) => missing(),
            Err(err) => Err(err),
        };
    }
    if let Some(rest) = rest_of(path, "/bots/") {
        let actor = unquote(rest);
        let want = [("days", "7".to_owned()), ("per_actor", "200".to_owned()), ("actor", actor.clone())];
        return page("봇이 한 일", pages::bots_page(&bots(get, &ops.tiles, &want, 200, Some(&actor), owner)?, owner, true, &Value::Null)?);
    }
    for t in items(&ops.tiles)? {
        if path.strip_prefix("/m/").is_some_and(|slug| is(at(t, "slug").unwrap_or(&Value::Null), slug)) {
            return page(s_of(at(t, "title")?)?, pages::module_page(t, &module_data(s_of(at(t, "url")?)?, 7)?)?);
        }
    }
    if path == "/types/items" {
        // 틀 항목 표. 정렬·거르기는 주소로 하고 여기서 그린다. 없는 틀이면 틀 고르기만 보인다
        let name = strip(first(qs, "type").unwrap_or(""));
        let limit = pages::TYPE_ROWS_MAX.to_string();
        let data = if name.is_empty() {
            Value::Null
        } else {
            or_on_api(get(&format!("/type/items?{}", urlencode(&[("type", name), ("limit", &limit)]))), Value::Null)?
        };
        let (q, sort) = (strip(first(qs, "q").unwrap_or("")), first(qs, "sort").unwrap_or(""));
        let desc = first(qs, "desc") == Some("1");
        let look = pages::Look {
            view: first(qs, "view").unwrap_or(""),
            by: first(qs, "by").unwrap_or(""),
            month: first(qs, "month").and_then(pages::parse_month),
            today: today(),
        };
        let body = pages::type_table(&data, &note_schemas(get)?, q, sort, desc, rows_asked(qs, pages::TYPE_ROWS_MAX), &look)?;
        let title = if matches!(data, Value::Null) { "양식 표".to_owned() } else { format!("{name} 표") };
        return Ok(Out::Page(Drawn { code: 200, title, body, refresh: false, edit: true, here: None, write: false }));
    }
    if path == "/types" {
        let body = pages::types_page(&get("/types")?)?;
        return Ok(Out::Page(Drawn {
            code: 200,
            title: "양식".to_owned(),
            body,
            refresh: false,
            edit: true,
            here: Some("/notes"),
            write: false,
        }));
    }
    if path == "/memory" {
        // 기억 화면: 목록(제안 먼저)과 다른 봇에게 줄 글. 줄 글을 못 읽어도 목록은 뜬다
        let got = fetch_concurrently(jobs![
            "list" => || get("/memories"),
            "brief" => || or_on_api(get("/brief?outside=1"), Value::Null),
            "seen" => || or_on_api(get("/brief/reads"), Value::Null),
        ])?;
        let brief = match at(&got, "brief")? {
            Value::Null => None,
            b => Some(brief_text(b)?),
        };
        let pick = |k: &str| strip(first(qs, k).unwrap_or(""));
        let look = pages::MemoryLook { state: pick("state"), kind: pick("kind"), area: pick("area"), by: pick("by") };
        let seen = Some(at(&got, "seen")?).filter(|v| !matches!(v, Value::Null));
        let body = pages::memory_page(at(&got, "list")?, brief.as_deref(), seen, &look)?;
        return Ok(Out::Page(Drawn {
            code: 200,
            title: "기억".to_owned(),
            body,
            refresh: false,
            edit: true,
            here: Some("/memory"),
            write: false,
        }));
    }
    if path == "/tags" {
        let top = first(qs, "max").unwrap_or("");
        let top = if isdecimal(top) { Value::Int(parse_int(top).ok_or_else(|| crash("ValueError: int"))?) } else { Value::Null };
        let query = if truthy(&top) { format!("?max={}", str_of(&top)) } else { String::new() };
        let body = pages::tags_page(&get(&format!("/tags{query}"))?, &top, rows_asked(qs, usize::MAX))?;
        return Ok(Out::Page(Drawn { code: 200, title: "태그".to_owned(), body, refresh: false, edit: true, here: None, write: false }));
    }
    if path == "/notes/new" {
        // 새 노트 편집기. 쓰는 화면이라 1분 새로 고침은 돌지 않는다. 태그 목록은 자동 완성에만 쓰니 못 읽어도 화면은 뜬다
        // 있는 노트의 편집기처럼 노트 틀(나무와 목록) 안에 선다(노트 4-1). 목록은 주소의 `in=` 조건, 없으면 기본 목록이다
        let tags: Vec<String> =
            qs.get("tag").map_or(Vec::new(), |t| t.iter().map(|t| strip(t).to_owned()).filter(|t| !t.is_empty()).collect());
        let (side, got) = with_side(
            c,
            "",
            "/notes/new",
            None,
            jobs![
                "projects" => || projects(get, &NOTE_HOME_KINDS),
                "tags" => || or_on_api(get("/tags"), Value::Null),
                // 틀 고르기 칸에만 쓴다. 못 읽으면 그 칸 없이 뜬다
                "types" => || or_on_api(get("/types"), Value::Null)
            ],
        )?;
        let home = Value::dict([("project_id", Value::Null)]);
        let choices = project_choices(get, &home, at(&got, "projects")?)?;
        let body = side + &pages::note_new(&tags, at(&got, "tags")?, &choices, at(&got, "types")?, today())?;
        return Ok(Out::Page(Drawn {
            code: 200,
            title: "새 노트".to_owned(),
            body,
            refresh: false,
            edit: true,
            here: Some("/notes"),
            write: false,
        }));
    }
    if path == "/notes" {
        let t0 = std::time::Instant::now();
        let day = today().iso();
        let nc = note_cond(qs, owner, &day)?;
        let (tags, q, look) = (&nc.tags, nc.q, &nc.look);
        let asked = rows_asked(qs, pages::NOTES_MAX);
        // 거르기 칸에 고를 것(사는 곳, 틀)은 목록과 같이 읽는다. 못 읽어도 목록은 그린다(그 칸만 빠진다)
        let homes = || match or_on_api(projects(get, &NOTE_HOME_KINDS), Value::Null)? {
            Value::Null => Ok(Value::Null),
            got => project_choices(get, &Value::dict([("project_id", Value::Null)]), &got),
        };
        // 왼쪽 나무(2026-12-20, 노트 1-1): 못 읽으면(옛 API) 나무 없이 그린다
        let mut got = fetch_concurrently(jobs![
            "list" => || note_rows(get, &nc.want, asked),
            "homes" => homes,
            "types" => || note_schemas(get),
            "tree" => || or_on_api(get(&nc.tree), Value::Null),
        ])?;
        let Value::Dict(got) = &mut got else { return Err(crash("TypeError")) };
        let mut data = got.shift_remove("list").unwrap_or(Value::Null);
        nc.note(&mut data, &day);
        if let Value::Dict(base) = &mut data {
            base.extend(got.drain(..));
        }
        // 끊긴 링크는 전체 목록(기본 화면)에서만 센다. 좁힌 목록은 그 칸이 없다.
        // 두 읽기(/dangling, /section_refs)는 느려서(운영 p95 1.2초) 목록을 기다리게 하지 않는다. 그 칸 자리만 두고 화면이 `/notes/broken` 으로 따로 읽는다
        if tags.is_empty() && q.is_none() && look.is_empty() {
            if let Value::Dict(base) = &mut data {
                base.insert("dangle_later".to_owned(), Value::Bool(true));
            }
            let html = pages::notes_page(&data, tags, q, owner)?;
            if let Ok(sd) = c.ops.cfg.state_dir() {
                crate::draw_days::record_draw(&crate::draw_days::NOTES, &sd, &crate::date::now_kst().date.iso(), t0.elapsed().as_millis());
            }
            return page("노트", html);
        }
        return page("노트", pages::notes_page(&data, tags, q, owner)?);
    }
    if path == "/retro" {
        return page(
            pages::RETRO,
            pages::retro_page(
                &get(&format!("/items?{}", urlencode(&[("kind", "note"), ("tag", pages::RETRO), ("limit", "200")])))?,
                owner,
            )?,
        );
    }
    if let Some(id) = path.strip_suffix("/edit").and_then(|p| id_in(p, "/item/")) {
        return note_edit_view(c, id);
    }
    if let Some(id) = id_in(path, "/item/") {
        return item_view(c, id);
    }
    // 새 화면(engram-web)의 주소로 들어온 것. 기본 주소를 새 화면에 두었다가 이 화면으로 되돌려도 남은 링크가 같은 곳을 연다
    if let Some(id) = id_in(path, "/items/") {
        return Ok(Out::Moved(format!("/item/{id}")));
    }
    if path == "/now" {
        return Ok(Out::Moved("/".to_owned()));
    }
    if let Some(day) = path
        .strip_prefix("/day/")
        .filter(|d| d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }))
    {
        return if parse_day(day).is_none() { missing() } else { Ok(Out::Moved(format!("/?view=day&at={day}"))) };
    }
    if let Some(rest) = rest_of(path, "/project/") {
        return project_view(c, &unquote(rest));
    }
    if path == "/schedule" {
        return schedule_view(c);
    }
    if path == "/status" {
        let opened = opens::table(&ops.opens_path, today(), opens::ROWS)?;
        // 띠의 낡은 지식 노트 줄이 여기로 온다(D-7960). API 가 답하지 않으면 목록 없이 그린다
        let drift = (c.get)("/drift?days=8").unwrap_or(Value::Null);
        return page("시스템", pages::status_body(&ops.status()?, c.msg, c.local, &opened, &drift)?);
    }
    missing()
}

/// 다른 봇에게 줄 글. CLI `brief` 와 같은 글이되, 토큰 없이 읽어 생기는 「이름표 없음」 줄은 뺀다(붙여 넣을 봇에게는 뜻이 없다).
fn brief_text(b: &Value) -> R<String> {
    let t = engram_cli::render::render_brief(b)?;
    Ok(t.lines().filter(|l| !l.starts_with("- 이름표 없음")).collect::<Vec<_>>().join("\n"))
}

/// 시스템 > 예약 작업. 주인 기기에서만 목록을 보인다(로그 경로·오류 줄이 들어 있다).
fn schedule_view(c: &Ctx<'_>) -> R<Out> {
    let said = first(c.qs, "r").and_then(crate::launchd::said);
    let body = match (&c.ops.launchd, c.mine) {
        (_, false) => pages::schedule_page(None, said, date::now_kst(), false)?,
        (Some(l), true) if l.usable() => pages::schedule_page(Some(&l.read()), said, date::now_kst(), true)?,
        _ => pages::schedule_page(None, said, date::now_kst(), true)?,
    };
    Ok(Out::Page(Drawn {
        code: 200,
        title: "예약 작업".to_owned(),
        body,
        refresh: false,
        edit: false,
        here: Some("/status"),
        write: false,
    }))
}

/// `(코드, 본문, 머리)`.
pub type Screen = (u16, Vec<u8>, Vec<(&'static str, String)>);

pub fn draw(ops: &Ops, path: &str, query: &str, msg: &str, local: bool, mine: bool, get: Get<'_>) -> R<Screen> {
    let qs = parse_qs(query);
    let owner = crate::v::get(&ops.cfg.v, "owner_actor")?;
    let tiles = pages::board_tiles(&ops.tiles)?;
    let order = saved_order(get)?;
    let c = Ctx { ops, qs: &qs, msg, local, mine, get, owner, tiles: &tiles, order: &order };
    // 꺼진 모듈의 화면은 없는 페이지다. API 도 그 경로를 404 로 답한다
    let routed = if ops.modules.screen_off(path) { Err(Stop::Api(Status::Code(404), Value::Null)) } else { route(&c, path) };
    let drawn = match routed {
        Ok(Out::Moved(to)) => return Ok((302, Vec::new(), vec![("Location", to)])),
        Ok(Out::Page(d)) => d,
        Err(Stop::Api(status, body)) => {
            let code = if matches!(status, Status::Code(400 | 404 | 409)) { 404 } else { 502 }; // 409 는 없는 프로젝트 이름(unknown_project)
            let mut gone = Value::Null;
            if status == Status::Code(404)
                && let Some(id) = gone_id(path)
            {
                gone = crate::v::get(&body, "purged")?.clone();
                if !truthy(&gone) {
                    gone = purged(get, id)?;
                }
            }
            if truthy(&gone) {
                Drawn {
                    code: 410,
                    title: "지워짐".to_owned(),
                    body: pages::purged_page(&gone, owner)?,
                    refresh: false,
                    edit: false,

                    here: None,
                    write: false,
                }
            } else {
                Drawn {
                    code,
                    title: "Engram".to_owned(),
                    body: (if code == 404 { NOT_FOUND } else { API_DOWN }).to_owned(),
                    refresh: true,
                    edit: false,

                    here: None,
                    write: false,
                }
            }
        }
        Err(other) => return Err(other),
    };
    let ok = drawn.code == 200;
    let title = match drawn.code {
        404 => "없는 페이지",
        502 => "연결할 수 없어요",
        _ => &drawn.title,
    };
    let here = drawn.here.filter(|_| ok).unwrap_or(path);
    let nav = pages::nav(&tiles, here, &get_of(&order, "nav")?, &get_of(&order, "tabs")?, &ops.modules)?;
    let o = Doc {
        refresh: drawn.refresh,
        edit: drawn.edit && ok,
        board: true,
        scroll: ok && matches!(path, "/" | "/search"),
        seen: ok,
        canvas: ok && id_in(path, "/canvas/").is_some(),
        dev: ok && path == "/dev" && drawn.code == 200,
        find: ok && path == "/search",
        write: ok && drawn.write,
        ledger: ok && (path == "/ledger" || path.starts_with("/ledger/")),
        // 리베레토 화면과, 곁 칸에 리베레토 칸 자리가 있는 노트 화면
        libretto: ok && (path == "/libretto" || path.starts_with("/libretto/") || drawn.body.contains(r#"id="libside""#)),
    };
    // 장애 띠: 운영 문제가 있으면 어느 화면에서나 맨 위에 보인다. 시스템 화면은 같은 내용을 자세히 적으므로 뺀다
    let alarms = if path == "/status" { Vec::new() } else { ops.alarms() };
    let body = pages::alarm_strip(&alarms) + &drawn.body;
    let body = crate::pics::sized(body, |id| {
        let got = ops.call("GET", &format!("/image?id={id}"), None).ok()?;
        engram_base::media::unhex(s_of(at(&got, "hex").ok()?).ok()?)
    });
    let (html, policy) = pages::doc(title, &nav, &body, o);
    Ok((drawn.code, html.into_bytes(), vec![("Content-Security-Policy", policy)]))
}

pub fn screen(ops: &Ops, path: &str, query: &str, msg: &str, local: bool, mine: bool) -> R<Screen> {
    // 주인 범위 읽기(모듈 전용 범위, `/shares`)는 토큰이 없으면 API 가 401 이다. 주인 기기면 소유자 토큰을 싣고(장부와 같은 길),
    // 아니면 토큰 없이 물어 그 카드만 빠진다. 나머지 읽기는 늘 토큰 없이 묻는다
    draw(ops, path, query, msg, local, mine, &|p| {
        if mine && owner_read(p) { ops.call_owner("GET", p, None) } else { ops.call("GET", p, None) }
    })
}

/// 읽기 경로(물음표 뒤는 뺌)가 토큰을 꼭 요구하는 범위인지(`engram_core::module::needs_token`).
fn owner_read(path: &str) -> bool {
    let bare = path.split_once('?').map_or(path, |(p, _)| p);
    engram_core::module::needs_token(engram_core::module::read_scope(bare))
}

/// 이 화면이 주인 기기인지 물어야 하는지. 예약 작업과 장부, 그리고 주인 범위를 읽는 화면이다: 오늘 대시보드(모듈 카드 「AI 작업」과
/// 받은 줄 칩), 할 일(「AI가 끝낸 일」), 봇이 한 일(「오케스트레이터 연결」), 리베레토 연결(`/libretto` 와 그 아래).
/// 기기를 묻는 데 whois 가 드니 다른 화면에서는 묻지 않는다.
pub fn asks_owner(path: &str) -> bool {
    let under = |head: &str| path == head || path.strip_prefix(head).is_some_and(|r| r.starts_with('/'));
    matches!(path, "/" | "/schedule" | "/tasks" | "/bots") || under("/ledger") || under("/libretto")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(feature = "manuscript", feature = "work", feature = "agent", feature = "ledger"))]
    #[test]
    fn module_screens_match_core() {
        let mut ours: Vec<&str> = MODULES.iter().map(|m| m.0).collect();
        let mut core: Vec<&str> = engram_core::module::ALL.iter().map(|m| m.name()).collect();
        ours.sort();
        core.sort();
        assert_eq!(ours, core, "screen::MODULES 와 module::ALL 이 같아야 한다");
        for p in ["/write", "/write/5", "/dev", "/ai"] {
            assert!(module_of(p).is_some(), "{p}");
        }
        assert!(module_of("/notes").is_none() && module_of("/dev.json").is_none());
    }

    /// 화면 그리기(`src/pages/`)와 화면 글(`assets/`)의 하위 폴더는 모듈 이름이어야 한다(모듈이 가진 것만 거기 둔다).
    #[test]
    fn module_folders_are_modules() {
        let names: Vec<&str> = engram_core::module::ALL.iter().map(|m| m.name()).collect();
        for root in ["src/pages", "assets"] {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(root);
            for entry in std::fs::read_dir(&dir).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_dir() {
                    let name = entry.file_name().into_string().unwrap();
                    assert!(names.contains(&name.as_str()), "{root}/{name} 는 모듈 이름이 아니다: {names:?}");
                }
            }
        }
    }

    #[test]
    fn days_and_ids() {
        assert_eq!(parse_day("2026-11-07").map(Date::iso).as_deref(), Some("2026-11-07"));
        for bad in ["20261107", "2026-02-30", "0001-01-01", "9999-01-01", "٢٠٢٦-١١-٠٧", ""] {
            assert_eq!(parse_day(bad), None, "{bad}");
        }
        assert_eq!(id_in("/item/12", "/item/"), Some("12"));
        assert_eq!(id_in("/item/1234567890123456789", "/item/"), None);
        assert_eq!(id_in("/item/1a", "/item/"), None);
        assert_eq!(gone_id("/project/5"), Some("5"));
    }

    #[test]
    fn seen_page_shape() {
        assert!(seen_page("/") && seen_page("/가?x=1") && seen_page(&format!("/{}", "a".repeat(199))));
        assert!(
            !seen_page("") && !seen_page("x") && !seen_page("/\n") && !seen_page("/\x7f") && !seen_page(&format!("/{}", "a".repeat(200)))
        );
    }

    #[test]
    fn module_fields_like_python() {
        let v = |s: &str| Value::str(s);
        assert_eq!(field("at", &v("2026-11-07T01:00:00Z")).unwrap(), v("2026-11-07T10:00:00+09:00"));
        assert_eq!(field("at", &v("2026-11-07T01:00:00.5+00:00")).unwrap(), v("2026-11-07T10:00:00.500000+09:00"));
        assert!(matches!(field("at", &v("2026-11-07T01:00:00")), Err(Stop::Say(_))));
        assert!(matches!(field("at", &v("0001-01-01T00:00:00+09:00")), Err(Stop::Crash(_))));
        assert!(matches!(field("n", &Value::Bool(true)), Err(Stop::Say(_))));
        assert!(matches!(field("n", &Value::int(-1)), Err(Stop::Say(_))));
        assert_eq!(field("label", &v(&"가".repeat(30))).unwrap(), v(&"가".repeat(20)));
        assert!(matches!(field("actor", &v("a b")), Err(Stop::Say(_))));
        for name in ["grokbot(개발봇)", "grokbot(인프라봇)", "grokbot(카드뉴스봇)"] {
            assert_eq!(field("actor", &v(name)).unwrap(), v(name), "{name}");
        }
        for bad in ["grokbot()", "grokbot(개발 봇)", "grokbot(a(b))", "other(개발봇)", "grokbot（개발봇）"] {
            assert!(matches!(field("actor", &v(bad)), Err(Stop::Say(_))), "{bad}");
        }
    }

    #[test]
    fn tiles_refuse_other_hosts() {
        let t = |url: &str, slug: &str, title: &str| {
            Value::dict([("url", Value::str(url)), ("slug", Value::str(slug)), ("title", Value::str(title))])
        };
        assert!(tile_ok(&t("http://127.0.0.1:9/x", "a-1", "칸"), &[]));
        assert!(!tile_ok(&t("http://localhost:9/x", "a", "칸"), &[]));
        assert!(!tile_ok(&t("https://127.0.0.1:9/x", "a", "칸"), &[]));
        assert!(!tile_ok(&t("http://127.0.0.1:9/x", "A", "칸"), &[]));
        assert!(!tile_ok(&t("http://127.0.0.1:9/x", "a", " \u{3000}"), &[]));
        assert!(!tile_ok(&t("http://127.0.0.1:9/x", "a", "칸"), &["a".to_owned()]));
        assert!(!tile_ok(&Value::str("x"), &[]));
    }

    #[test]
    fn api_refusals_like_python() {
        let op = edits::op_of("done");
        let (timeout, down) =
            (api_refusal(Status::Timeout, &empty_dict(), None).unwrap(), api_refusal(Status::Unreachable, &empty_dict(), None).unwrap());
        assert_eq!((timeout.0, down.0), (504, 502));
        assert_eq!(api_refusal(Status::Code(500), &Value::List(Vec::new()), None).unwrap().0, 500);
        let long = "가".repeat(edits::LOG_MAX + 1);
        let body = Value::dict([
            ("error", Value::str("version_conflict")),
            ("item", Value::dict([("id", Value::int(1)), ("body", Value::str(long))])),
        ]);
        let (code, out) = api_refusal(Status::Code(409), &body, op).unwrap();
        assert_eq!(code, 409);
        assert_eq!(json::dumps(&out, false, false), r#"{"error": "version_conflict", "item": {"id": 1, "body": null}}"#);
        let (_, plain) = api_refusal(Status::Code(409), &body, None).unwrap();
        assert_eq!(json::dumps(&plain, false, false), r#"{"error": "version_conflict"}"#);
    }

    #[test]
    fn newest_first_is_stable() {
        let row = |k: &str, n: i128| Value::dict([("k", Value::str(k)), ("n", Value::int(n))]);
        let got = newest_first(vec![row("a", 1), row("b", 2), row("a", 3)], "k").unwrap();
        assert_eq!(got, vec![row("b", 2), row("a", 1), row("a", 3)]);
    }

    #[test]
    fn concurrent_errors_come_in_order() {
        let got = fetch_concurrently(jobs!["a" => || Ok(Value::int(1)), "b" => || Err(crash("첫째")), "c" => || Err(crash("둘째"))]);
        assert!(matches!(got, Err(Stop::Crash(s)) if s == "첫째"));
    }
}
