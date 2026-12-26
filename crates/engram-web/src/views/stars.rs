//! 별자리(`/about`, 화면 2·3·5·6). 별은 노트 주제(영역)다. API `GET /stars`(지도)와 `GET /star`(별 하나, 별 밖)를 부른다.
//!
//! - `/about`: 지도(가운데 나, 둘레에 큰 별 8개까지)와 큰 별 목록. 큰 별은 고정(설정 star_pins) 먼저, 그다음 수가 많은 차례다.
//!   남은 맨 위 별은 작은 별이다.
//! - `/about/<별>`, `/about/<큰 별>/<아래 별>`: 별 판. 할 일, 일정, 노트(50개씩, 다음 쪽은 `?cursor=`), 작업일지, 봇이 붙인 묶음.
//!   큰 별은 아래 별 것까지 싣고 줄마다 어느 아래 별 것인지 적는다. `?own=1` 은 아래 별 밖의 노트만이다.
//! - `/about/_small`, `/about/_floating`, `/about/_memory`: 지도 밖의 별, 어느 별에도 없는 것, 기억.
//! - 넓은 화면(1200 이상)에서 별 판은 왼쪽에 지도를 둔다. 지도는 `/about?part=map` 조각을 그 칸이 보일 때만 읽는다(그 폭 밖에서는 읽지 않는다).
//! - 이번 판은 읽기만이다. 붙이기·떼기·나누기·고정 바꾸기는 동작 표에 있고 처리기는 다음 판이다. 묶음 되돌리기는 묶음 화면에서 한다
//!   (별 판에서 누르면 그 묶음이 다른 별에 붙인 것까지 한꺼번에 되돌아가서다).

use engram_core::json::Value;
use jiff::Timestamp;
use jiff::civil::Date;

use crate::Web;
use crate::api::{ApiFail, bearer};
use crate::doc::{Block, Chip, Doc, Group, Kind, MapStar, MapView, Row, Section, StarHead, StarsPage, Style, Tab, You};
use crate::guard::Caller;
use crate::views::proposal::who_of;
use crate::words;

pub const PATH: &str = "/about";
pub const PREFIX: &str = "/about/";
/// 지도 둘레 자리 수.
pub const RING: usize = 8;
/// 별 판의 곁 지도 조각.
pub const PART: &str = "map";

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Dict(m) => m.get(k),
        _ => None,
    }
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match get(v, k) {
        Some(Value::Str(x)) => Some(x),
        _ => None,
    }
}

fn int(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

fn count(v: &Value, k: &str) -> usize {
    int(v, k).and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn truthy(v: &Value, k: &str) -> bool {
    matches!(get(v, k), Some(Value::Bool(true)))
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

/// 화면 하나. 별 이름은 주소에서 푼 것이다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Map,
    Small,
    Floating,
    Memory,
    /// (맨 앞 이름, 그 아래 이름).
    Star(String, Option<String>),
}

/// 주소 조각에 넣는 별 이름. 글자, 숫자, `-`, `_`, `.` 말고는 퍼센트로 싼다(이름의 `/` 도 싸여 길이 갈리지 않는다).
fn seg(name: &str) -> String {
    let mut out = String::new();
    for b in name.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 별 판 주소. 살아 있는 큰 별 아래면 그 이름을 앞에 둔다.
pub fn href(name: &str, parent: Option<&str>) -> String {
    match parent {
        Some(p) => format!("{PREFIX}{}/{}", seg(p), seg(name)),
        None => format!("{PREFIX}{}", seg(name)),
    }
}

/// 주소 조각의 별 이름. 비었거나 100자를 넘거나 `/`·제어 글자가 있거나 `_` 로 시작하면(별 밖 판 자리) 없다.
fn name_of(raw: &str) -> Option<String> {
    let n = engram_core::url::unquote(raw);
    let ok = !n.trim().is_empty() && n.chars().count() <= 100 && !n.starts_with('_') && !n.chars().any(|c| c == '/' || c.is_control());
    ok.then_some(n)
}

/// 주소(끝말 `.md`·`.json` 은 떼고 본다)의 화면.
pub fn target(path: &str) -> Option<Target> {
    let raw = path.strip_suffix(".md").or_else(|| path.strip_suffix(".json")).unwrap_or(path);
    if raw == PATH {
        return Some(Target::Map);
    }
    let rest = raw.strip_prefix(PREFIX)?;
    let parts: Vec<&str> = rest.split('/').collect();
    match parts.as_slice() {
        ["_small"] => Some(Target::Small),
        ["_floating"] => Some(Target::Floating),
        ["_memory"] => Some(Target::Memory),
        [a] => Some(Target::Star(name_of(a)?, None)),
        [a, b] => Some(Target::Star(name_of(a)?, Some(name_of(b)?))),
        _ => None,
    }
}

/// 지도의 별 하나(`/stars` 의 줄).
#[derive(Clone, Debug)]
struct Star {
    id: String,
    name: String,
    parent: Option<String>,
    notes: usize,
    tasks: usize,
    events: usize,
    logs: usize,
    today: usize,
    total: usize,
}

fn stars_of(map: &Value) -> Vec<Star> {
    list(map, "stars")
        .iter()
        .filter_map(|x| {
            Some(Star {
                id: int(x, "id")?,
                name: s(x, "name")?.to_owned(),
                parent: int(x, "parent_id"),
                notes: count(x, "notes"),
                tasks: count(x, "tasks"),
                events: count(x, "events"),
                logs: count(x, "logs"),
                today: count(x, "today"),
                total: count(x, "total"),
            })
        })
        .collect()
}

/// 맨 위 별을 지도 둘레(고정 먼저, 그다음 수가 많은 차례로 8개까지)와 작은 별로 가른다.
fn ring(stars: &[Star], pins: &[String]) -> (Vec<Star>, Vec<Star>) {
    let mut top: Vec<Star> = stars.iter().filter(|x| x.parent.is_none()).cloned().collect();
    top.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.name.cmp(&b.name)));
    let mut on: Vec<Star> = pins.iter().filter_map(|p| top.iter().find(|x| &x.id == p).cloned()).collect();
    for x in &top {
        if on.len() >= RING {
            break;
        }
        if !on.iter().any(|o| o.id == x.id) {
            on.push(x.clone());
        }
    }
    let small = top.into_iter().filter(|x| !on.iter().any(|o| o.id == x.id)).collect();
    (on, small)
}

fn kids<'a>(stars: &'a [Star], id: &str) -> Vec<&'a Star> {
    let mut k: Vec<&Star> = stars.iter().filter(|x| x.parent.as_deref() == Some(id)).collect();
    k.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.name.cmp(&b.name)));
    k
}

fn parent_name<'a>(stars: &'a [Star], x: &Star) -> Option<&'a str> {
    let p = x.parent.as_deref()?;
    stars.iter().find(|y| y.id == p).map(|y| y.name.as_str())
}

fn star_href(stars: &[Star], x: &Star) -> String {
    href(&x.name, parent_name(stars, x))
}

/// 별 줄의 둘째 줄: 있는 것만 센다.
fn counts_line(notes: usize, tasks: usize, events: usize, logs: usize) -> Vec<String> {
    let mut out = Vec::new();
    for (label, n) in [(words::KIND_NOTE, notes), (words::KIND_TASK, tasks), (words::KIND_EVENT, events), (words::KIND_LOG, logs)] {
        if n > 0 {
            out.push(words::star_count(label, n));
        }
    }
    out
}

fn star_row(stars: &[Star], x: &Star) -> Row {
    let mut r = Row::new(Kind::Star, x.name.clone());
    r.id = Some(x.id.clone());
    r.href = Some(star_href(stars, x));
    r.meta = counts_line(x.notes, x.tasks, x.events, x.logs);
    let k = kids(stars, &x.id).len();
    if k > 0 {
        r.meta.push(words::star_count(words::STARS_SUB, k));
    }
    if x.today > 0 {
        r.meta.push(words::star_today(x.today));
    }
    if r.meta.is_empty() {
        r.meta.push(words::star_total(0));
    }
    r
}

fn map_star(stars: &[Star], x: &Star, here: Option<&str>) -> MapStar {
    MapStar {
        id: x.id.clone(),
        name: x.name.clone(),
        href: star_href(stars, x),
        total: x.total,
        today: x.today,
        here: here == Some(x.id.as_str()),
    }
}

/// 지도 아래 칩: 떠 있는 것, 작은 별, 기억.
fn map_chips(map: &Value, small: usize, here: Option<&Target>) -> Vec<Chip> {
    let f = get(map, "floating").cloned().unwrap_or(Value::Null);
    let float = count(&f, "notes") + count(&f, "tasks") + count(&f, "events");
    vec![
        Chip {
            code: "floating",
            label: words::STARS_FLOATING.to_owned(),
            count: Some(float),
            href: format!("{PREFIX}_floating"),
            here: here == Some(&Target::Floating),
        },
        Chip {
            code: "small",
            label: words::STARS_SMALL.to_owned(),
            count: Some(small),
            href: format!("{PREFIX}_small"),
            here: here == Some(&Target::Small),
        },
        Chip {
            code: "memory",
            label: words::STARS_MEMORY.to_owned(),
            count: Some(count(map, "memories")),
            href: format!("{PREFIX}_memory"),
            here: here == Some(&Target::Memory),
        },
    ]
}

fn pins_of(map: &Value) -> Vec<String> {
    list(map, "pins").iter().filter_map(|p| if let Value::Int(n) = p { Some(n.clone()) } else { None }).collect()
}

/// 지도 하나. `at` 이 아래 별이 있는 별이면 그 별 안(가운데 그 별, 둘레 아래 별), 아래 별이면 그 큰 별 안이다.
fn map_view(map: &Value, at: Option<&str>, page: Option<&Target>) -> MapView {
    let stars = stars_of(map);
    let (on, small) = ring(&stars, &pins_of(map));
    let at_star = at.and_then(|a| stars.iter().find(|x| x.id == a));
    let inside = at_star.and_then(|x| if kids(&stars, &x.id).is_empty() { x.parent.as_deref() } else { Some(x.id.as_str()) });
    if let Some(big) = inside.and_then(|b| stars.iter().find(|x| x.id == b)) {
        return MapView {
            center: (big.name.clone(), star_href(&stars, big)),
            center_here: at == Some(big.id.as_str()),
            stars: kids(&stars, &big.id).into_iter().take(RING).map(|x| map_star(&stars, x, at)).collect(),
            chips: vec![Chip { code: "map", label: words::STARS_BACK.to_owned(), count: None, href: PATH.to_owned(), here: false }],
        };
    }
    MapView {
        center: (words::MAP_ME.to_owned(), crate::views::now::PATH.to_owned()),
        center_here: false,
        stars: on.iter().map(|x| map_star(&stars, x, at)).collect(),
        chips: map_chips(map, small.len(), page),
    }
}

fn today_of(web: &Web) -> Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

fn fail(e: &ApiFail) -> Doc {
    match e {
        ApiFail::Refused(404, _) => Doc::fail(404, "not_found", None),
        e => {
            let (code, why) = e.status();
            Doc::fail(code, why, None)
        }
    }
}

/// 화면이 받는 물음.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ask<'a> {
    pub cursor: Option<&'a str>,
    pub own: bool,
}

/// 쪽 표지(`마이크로초_id`)인지. API 가 다시 보지만 주소에 그대로 싣기 전에 거른다.
fn cursor_ok(c: &str) -> bool {
    c.split_once('_').is_some_and(|(a, b)| {
        let d = |x: &str| !x.is_empty() && x.len() <= 18 && x.bytes().all(|c| c.is_ascii_digit());
        d(a) && d(b)
    })
}

async fn read_map(web: &Web, b: Option<String>) -> Result<Value, ApiFail> {
    web.api.get(b, format!("/stars?day={}", today_of(web))).await
}

/// 넓은 화면 별 판의 곁 지도(HTML 조각). 읽지 못하면 그 까닭 한 줄이다.
pub async fn side_map(web: &Web, who: &Caller, at: Option<&str>) -> Result<MapView, &'static str> {
    let b = bearer(who, || web.cfg.owner_token());
    match read_map(web, b).await {
        Ok(v) => Ok(map_view(&v, at.filter(|a| a.bytes().all(|c| c.is_ascii_digit())), None)),
        Err(e) => Err(e.status().1),
    }
}

pub async fn load(web: &Web, who: &Caller, t: &Target, ask: &Ask<'_>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    let mut d = match t {
        Target::Map | Target::Small => match read_map(web, b).await {
            Ok(map) if *t == Target::Map => map_doc(&map, you),
            Ok(map) => small_doc(&map, you),
            Err(e) => return fail(&e),
        },
        Target::Floating | Target::Memory => {
            let what = if *t == Target::Floating { "floating" } else { "memory" };
            match web.api.get(b, format!("/star?what={what}&day={}{}", today_of(web), cursor_q(ask.cursor))).await {
                Ok(v) => rest_doc(web, &v, t, ask, you),
                Err(e) => return fail(&e),
            }
        }
        Target::Star(first, second) => {
            let name = second.as_deref().unwrap_or(first);
            let q = format!(
                "/star?name={}&day={}{}{}",
                engram_core::py::quote_plus(name),
                today_of(web),
                cursor_q(ask.cursor),
                if ask.own { "&own=1" } else { "" }
            );
            match web.api.get(b, q).await {
                Ok(v) => {
                    // 아래 별 주소는 그 큰 별 아래에서만(이름이 같은 다른 별로 가지 않게)
                    let parent = get(&v, "parent").and_then(|p| s(p, "name"));
                    if second.is_some() && parent != Some(first.as_str()) {
                        return Doc::fail(404, "not_found", None);
                    }
                    star_doc(web, &v, ask, you)
                }
                Err(e) => return fail(&e),
            }
        }
    };
    // 넓은 화면에서 보이는 지도(별 판은 곁에서 늦게 읽는다)
    if d.stars.is_none() {
        let at = d.blocks.iter().find_map(|b| if let Block::Star(h) = b { h.id.clone() } else { None });
        let side = match at {
            Some(id) => format!("{PATH}?part={PART}&at={id}"),
            None => format!("{PATH}?part={PART}"),
        };
        d.stars = Some(StarsPage { side: Some(side) });
    }
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d
}

fn cursor_q(c: Option<&str>) -> String {
    match c.filter(|c| cursor_ok(c)) {
        Some(c) => format!("&cursor={c}"),
        None => String::new(),
    }
}

fn map_doc(map: &Value, you: You) -> Doc {
    let stars = stars_of(map);
    let (on, _) = ring(&stars, &pins_of(map));
    let mut d = Doc::page(PATH, words::STARS_TITLE, Tab::Stars, you);
    d.stars = Some(StarsPage { side: None });
    d.blocks.push(Block::Map(Box::new(map_view(map, None, Some(&Target::Map)))));
    d.blocks.push(Block::Section(Section {
        role: "stars",
        title: words::STARS_BIG,
        note: Some(words::STARS_BIG_NOTE),
        style: Style::List,
        groups: vec![Group { label: None, rows: on.iter().map(|x| star_row(&stars, x)).collect() }],
        empty: words::STARS_EMPTY,
        more: 0,
        next: None,
    }));
    d
}

fn small_doc(map: &Value, you: You) -> Doc {
    let stars = stars_of(map);
    let (_, small) = ring(&stars, &pins_of(map));
    let mut d = Doc::page(format!("{PREFIX}_small"), format!("{} | {}", words::STARS_SMALL, words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(StarHead {
        id: None,
        name: words::STARS_SMALL.to_owned(),
        crumbs: vec![(words::STARS_TITLE.to_owned(), PATH.to_owned())],
        counts: vec![words::stars_n(small.len())],
        note: Some(words::STARS_SMALL_NOTE.to_owned()),
        split: None,
        chips: map_chips(map, small.len(), Some(&Target::Small)),
    })));
    d.blocks.push(Block::Section(Section {
        role: "stars",
        title: words::STARS_SMALL,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows: small.iter().map(|x| star_row(&stars, x)).collect() }],
        empty: words::STARS_SMALL_EMPTY,
        more: 0,
        next: None,
    }));
    d
}

/// 줄의 날 글(올해는 `12월 3일`, 그 밖은 해까지).
fn day_text(d: Date, today: Date) -> String {
    match d.since(today).ok().map(|s| s.get_days()) {
        Some(-1..=1) => words::day_label(d, today),
        _ => words::date_short(d, today.year()),
    }
}

fn date_of(v: &Value, k: &str) -> Option<Date> {
    s(v, k)?.parse().ok()
}

fn stamp_day(web: &Web, v: &Value, k: &str) -> Option<Date> {
    let t: Timestamp = s(v, k)?.parse().ok()?;
    Some(t.to_zoned_datetime(web.cfg.tz.clone()).date())
}

fn task_row(web: &Web, x: &Value, today: Date) -> Row {
    let mut r = Row::new(Kind::Task, s(x, "title").unwrap_or(""));
    r.id = int(x, "id");
    r.who = who_of(web, s(x, "created_by"));
    if let Some(d) = date_of(x, "day") {
        r.meta.push(day_text(d, today));
        r.flagged = d < today;
        if r.flagged
            && let Ok(span) = today.since(d)
        {
            r.meta.push(words::overdue(span.get_days()));
        }
    }
    if s(x, "status") == Some("blocked") {
        r.meta.push(words::BLOCKED.to_owned());
        r.flagged = true;
    }
    if let Some(sub) = s(x, "sub") {
        r.meta.push(sub.to_owned());
    }
    r
}

fn event_row(web: &Web, x: &Value, today: Date) -> Row {
    let mut r = Row::new(Kind::Event, s(x, "title").unwrap_or(""));
    r.id = int(x, "id");
    r.who = who_of(web, s(x, "created_by"));
    r.time = s(x, "starts_at").map(|t| t.get(..5).unwrap_or(t).to_owned());
    if let Some(d) = date_of(x, "day") {
        let mut when = day_text(d, today);
        if let Some(e) = date_of(x, "end_day").filter(|e| *e != d) {
            when = format!("{when} - {}", day_text(e, today));
        }
        r.meta.push(when);
    }
    if let Some(sub) = s(x, "sub") {
        r.meta.push(sub.to_owned());
    }
    r
}

/// 노트·작업일지 줄. 봇이 붙인 것이면 붙인 봇을 적는다(사람이 보고 고르려고).
fn note_row(web: &Web, x: &Value, today: Date, kind: Kind) -> Row {
    let mut r = Row::new(kind, s(x, "title").unwrap_or(""));
    r.id = int(x, "id");
    r.who = who_of(web, s(x, "created_by"));
    if let Some(d) = stamp_day(web, x, "occurred_at") {
        r.meta.push(day_text(d, today));
    }
    if let Some(t) = s(x, "type").filter(|t| !t.is_empty()) {
        r.meta.push(t.to_owned());
    }
    if let Some(sub) = s(x, "sub") {
        r.meta.push(sub.to_owned());
    }
    if let Some(Value::Dict(_)) = get(x, "linked")
        && let Some(a) = get(x, "linked").and_then(|l| s(l, "actor")).filter(|a| !web.cfg.is_owner(a))
    {
        r.meta.push(words::star_linked_by(&web.cfg.bot(a).name));
    }
    r
}

fn section(role: &'static str, title: &'static str, note: Option<&'static str>, rows: Vec<Row>, empty: &'static str) -> Section {
    Section { role, title, note, style: Style::List, groups: vec![Group { label: None, rows }], empty, more: 0, next: None }
}

/// 다음 쪽 주소(이 화면 주소에 표지를 붙인 것).
fn next_href(base: &str, v: &Value, own: bool) -> Option<String> {
    let c = s(v, "next").filter(|c| cursor_ok(c))?;
    Some(format!("{base}?cursor={c}{}", if own { "&own=1" } else { "" }))
}

fn star_doc(web: &Web, v: &Value, ask: &Ask<'_>, you: You) -> Doc {
    let today = today_of(web);
    let star = get(v, "star").cloned().unwrap_or(Value::Null);
    let id = int(&star, "id").unwrap_or_default();
    let name = s(&star, "name").unwrap_or("").to_owned();
    let parent = get(v, "parent").filter(|p| truthy(p, "live"));
    let parent_name = parent.and_then(|p| s(p, "name"));
    let base = href(&name, parent_name);
    let counts = get(v, "counts").cloned().unwrap_or(Value::Null);
    let (notes, own) = (count(&counts, "notes"), count(&counts, "notes_own"));
    let mut crumbs = vec![(words::STARS_TITLE.to_owned(), PATH.to_owned())];
    if let Some(p) = parent_name {
        crumbs.push((p.to_owned(), href(p, None)));
    }
    let children: Vec<&Value> = list(v, "children").iter().filter(|c| truthy(c, "live")).collect();
    let mut chips = Vec::new();
    if !children.is_empty() {
        chips.push(Chip { code: "all", label: words::STARS_ALL.to_owned(), count: Some(notes), href: base.clone(), here: !ask.own });
        chips.push(Chip {
            code: "own",
            label: words::STARS_OWN.to_owned(),
            count: Some(own),
            href: format!("{base}?own=1"),
            here: ask.own,
        });
        for c in &children {
            let n = s(c, "name").unwrap_or("");
            chips.push(Chip { code: "sub", label: n.to_owned(), count: Some(count(c, "notes")), href: href(n, Some(&name)), here: false });
        }
    }
    let split_at = count(v, "split_at");
    let head = StarHead {
        id: Some(id),
        name: name.clone(),
        crumbs,
        counts: {
            let c = counts_line(notes, count(&counts, "tasks"), count(&counts, "events"), count(&counts, "logs"));
            if c.is_empty() { vec![words::star_count(words::KIND_NOTE, 0)] } else { c }
        },
        note: (!truthy(&star, "live")).then(|| words::STARS_SHELVED.to_owned()),
        split: (split_at > 0 && own > split_at).then(|| words::star_split(own, split_at, !children.is_empty())),
        chips,
    };
    let mut d = Doc::page(base.clone(), format!("{name} | {}", words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(head)));
    // 다음 쪽은 노트만 잇는다
    if ask.cursor.is_none() {
        let tasks: Vec<Row> = list(v, "tasks").iter().map(|x| task_row(web, x, today)).collect();
        d.blocks.push(Block::Section(section("tasks", words::SEC_STAR_TASKS, None, tasks, words::EMPTY_STAR_TASKS)));
        let events: Vec<Row> = list(v, "events").iter().map(|x| event_row(web, x, today)).collect();
        if !events.is_empty() {
            d.blocks.push(Block::Section(section(
                "events",
                words::SEC_STAR_EVENTS,
                Some(words::SEC_STAR_EVENTS_NOTE),
                events,
                words::EMPTY_STAR_TASKS,
            )));
        }
    }
    let rows: Vec<Row> = list(v, "notes").iter().map(|x| note_row(web, x, today, Kind::Note)).collect();
    let mut notes_sec = section("notes", words::SEC_STAR_NOTES, Some(words::SEC_STAR_NOTES_NOTE), rows, words::EMPTY_STAR_NOTES);
    notes_sec.next = next_href(&base, v, ask.own);
    d.blocks.push(Block::Section(notes_sec));
    if ask.cursor.is_none() {
        let logs: Vec<Row> = list(v, "logs").iter().map(|x| note_row(web, x, today, Kind::Log)).collect();
        if !logs.is_empty() {
            d.blocks.push(Block::Section(section(
                "logs",
                words::SEC_STAR_LOGS,
                Some(words::SEC_STAR_LOGS_NOTE),
                logs,
                words::EMPTY_STAR_NOTES,
            )));
        }
        let sets: Vec<Row> = list(v, "sets")
            .iter()
            .map(|x| {
                let mut r = crate::views::bots::set_row(web, x, today, &base);
                // 되돌리기는 묶음 화면에서(그 묶음이 다른 별에 붙인 것까지 함께 되돌아간다)
                r.acts.clear();
                r.meta.insert(0, words::star_added(count(x, "added")));
                r
            })
            .collect();
        if !sets.is_empty() {
            d.blocks.push(Block::Section(section("sets", words::SEC_STAR_SETS, Some(words::SEC_STAR_SETS_NOTE), sets, words::EMPTY_SETS)));
        }
    }
    crate::views::item::link_rows(&mut d);
    d
}

fn rest_doc(web: &Web, v: &Value, t: &Target, ask: &Ask<'_>, you: You) -> Doc {
    let today = today_of(web);
    let counts = get(v, "counts").cloned().unwrap_or(Value::Null);
    let float = *t == Target::Floating;
    let (name, note, path) = if float {
        (words::STARS_FLOATING, words::STARS_FLOATING_NOTE, format!("{PREFIX}_floating"))
    } else {
        (words::STARS_MEMORY, words::STARS_MEMORY_NOTE, format!("{PREFIX}_memory"))
    };
    let counts_line = if float {
        let c = counts_line(count(&counts, "notes"), count(&counts, "tasks"), count(&counts, "events"), 0);
        if c.is_empty() { vec![words::star_count(words::KIND_NOTE, 0)] } else { c }
    } else {
        vec![
            words::star_count(words::KIND_MEMORY, count(&counts, "notes")),
            words::star_count(words::STARS_CONFIRMED, count(&counts, "confirmed")),
        ]
    };
    let mut d = Doc::page(path.clone(), format!("{name} | {}", words::STARS_TITLE), Tab::Stars, you);
    d.blocks.push(Block::Star(Box::new(StarHead {
        id: None,
        name: name.to_owned(),
        crumbs: vec![(words::STARS_TITLE.to_owned(), PATH.to_owned())],
        counts: counts_line,
        note: Some(note.to_owned()),
        split: None,
        chips: Vec::new(),
    })));
    if float && ask.cursor.is_none() {
        let tasks: Vec<Row> = list(v, "tasks").iter().map(|x| task_row(web, x, today)).collect();
        d.blocks.push(Block::Section(section("tasks", words::SEC_STAR_TASKS, None, tasks, words::EMPTY_STAR_TASKS)));
        let events: Vec<Row> = list(v, "events").iter().map(|x| event_row(web, x, today)).collect();
        if !events.is_empty() {
            d.blocks.push(Block::Section(section(
                "events",
                words::SEC_STAR_EVENTS,
                Some(words::SEC_STAR_EVENTS_NOTE),
                events,
                words::EMPTY_STAR_TASKS,
            )));
        }
    }
    let rows: Vec<Row> = list(v, "notes")
        .iter()
        .map(|x| {
            let mut r = note_row(web, x, today, Kind::Note);
            if !float {
                if !truthy(x, "confirmed") {
                    r.meta.push(words::STARS_CONFIRM.to_owned());
                    r.flagged = true;
                }
                let on: Vec<&str> =
                    list(x, "stars").iter().filter_map(|n| if let Value::Str(n) = n { Some(n.as_str()) } else { None }).collect();
                if !on.is_empty() {
                    r.meta.push(on.join(", "));
                }
            }
            r
        })
        .collect();
    let mut notes = section("notes", words::SEC_STAR_NOTES, Some(words::SEC_STAR_NOTES_NOTE), rows, words::EMPTY_STAR_NOTES);
    notes.next = next_href(&path, v, false);
    d.blocks.push(Block::Section(notes));
    crate::views::item::link_rows(&mut d);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_names_go_through_the_address() {
        assert_eq!(href("예시 별", None), "/about/%EC%98%88%EC%8B%9C%20%EB%B3%84");
        assert_eq!(target(&href("예시 별", None)), Some(Target::Star("예시 별".into(), None)));
        assert_eq!(target(&format!("{}.md", href("작은 별", Some("큰 별")))), Some(Target::Star("큰 별".into(), Some("작은 별".into()))));
        assert_eq!(target(&href("a/b", None)), None, "이름의 / 는 길을 가르지 않는다");
        assert_eq!(target("/about.json"), Some(Target::Map));
        assert_eq!(target("/about/_floating"), Some(Target::Floating));
        assert_eq!(target("/about/_other"), None);
        assert_eq!(target("/about/"), None);
        assert_eq!(target("/about/a/b/c"), None);
        assert!(cursor_ok("1766700000000000_42") && !cursor_ok("x_1") && !cursor_ok("12"));
    }

    fn star(id: &str, total: usize, parent: Option<&str>) -> Star {
        Star {
            id: id.into(),
            name: format!("별{id}"),
            parent: parent.map(str::to_owned),
            notes: total,
            tasks: 0,
            events: 0,
            logs: 0,
            today: 0,
            total,
        }
    }

    #[test]
    fn pinned_stars_come_first_and_the_rest_fill_the_ring() {
        let mut all: Vec<Star> = (1..=10).map(|n| star(&n.to_string(), n * 10, None)).collect();
        all.push(star("11", 999, Some("1")));
        let (on, small) = ring(&all, &["2".into(), "11".into(), "3".into()]);
        let ids: Vec<&str> = on.iter().map(|x| x.id.as_str()).collect();
        // 고정은 차례대로(아래 별은 둘레에 오지 않는다), 남은 자리는 수가 많은 차례
        assert_eq!(ids, ["2", "3", "10", "9", "8", "7", "6", "5"]);
        let rest: Vec<&str> = small.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(rest, ["4", "1"]);
    }
}
