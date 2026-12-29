//! 찾기(`/find?q=`). 옛 화면 찾기(`/search`)를 옮겼다(2026-12-28). 입력 칸에 `?낱말` 을 적거나 찾기 칸에 적으면 여기로 온다.
//!
//! - 찾은 것: API `GET /items?kind=all&q=` (글자로 찾기, 점수 순, 한 번에 200개까지라 `offset` 으로 이어 받는다). 50개씩 더 보이고
//!   (`n`) 1000개가 끝이다. 끝내거나 그만둔 할 일은 맨 아래 묶음이다. 종류 칩(`k` = task, event, note)은 API 의 `only` 다.
//!   거르기(tag: area: kind: after: before: -낱말)는 API 가 읽는다. 잘못 쓴 거르기(400)와 없는 별(409)은 빈 결과와 그 까닭이다.
//! - 뜻이 비슷한 것: API `GET /find?q=&limit=20`(뜻으로 찾기, 1~2초)에서 위에 없는 할 일, 일정, 노트. HTML 은 쪽이 뜬 뒤
//!   `?part=near` 조각으로 받아 맨 아래에 붙이고(`Block::Later`), .md·.json 은 그 자리에 싣는다. 못 읽으면 없는 것으로 친다.
//!
//! 제목은 새 화면의 항목(`/items/{id}`)으로 잇는다(`item::link_rows`).

use std::collections::HashSet;

use engram_core::json::Value;
use engram_core::py::quote_plus;
use jiff::civil::Date;

use crate::Web;
use crate::api::{ApiFail, bearer};
use crate::doc::{Block, Chip, Doc, FindBar, Group, Kind, Later, Level, Notice, Row, Section, Style, Tab, Who, You};
use crate::guard::Caller;
use crate::{role, words};

pub const PATH: &str = "/find";
/// 뜻이 비슷한 것 조각(`?part=near`, HTML).
pub const PART: &str = "near";
/// 찾는 글 길이 한도(API 와 같다).
pub const QUERY_MAX: usize = 200;
/// 한 번에 더 보이는 줄 수.
const STEP: usize = 50;
/// 한 화면에 보이는 줄의 끝.
const MAX: usize = 1000;
/// API 가 한 번에 주는 줄 수.
const CHUNK: usize = 200;
/// 뜻으로 찾는 줄 수.
const NEAR: usize = 20;
/// 종류 칩(주소 `k`, API `only`).
pub const KINDS: [(&str, &str); 3] = [("task", words::KIND_TASK), ("event", words::KIND_EVENT), ("note", words::KIND_NOTE)];

/// 화면이 받는 물음.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ask<'a> {
    pub q: &'a str,
    pub k: Option<&'a str>,
    pub n: Option<&'a str>,
}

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

fn id(v: &Value, k: &str) -> Option<String> {
    match get(v, k) {
        Some(Value::Int(n)) => Some(n.clone()),
        _ => None,
    }
}

/// 보일 줄 수(`n`, 50 단위, 50~1000). 못 읽으면 50.
fn shown_n(n: Option<&str>) -> usize {
    let n = n.and_then(|n| n.parse::<usize>().ok()).unwrap_or(STEP).clamp(STEP, MAX);
    n.div_ceil(STEP) * STEP
}

/// 이 화면 주소. 기본값(종류 전체, 50개)은 적지 않는다.
/// 찾은 것 첫 쪽 주소(넓은 화면에서 찾은 것 옆에 연 항목 화면이 왼쪽에 다시 읽는다).
pub fn list_href(q: &str, k: Option<&str>) -> String {
    href(q, k, STEP)
}

pub fn href(q: &str, k: Option<&str>, n: usize) -> String {
    let mut out = format!("{PATH}?q={}", quote_plus(q));
    if let Some(k) = k {
        out.push_str(&format!("&k={k}"));
    }
    if n != STEP {
        out.push_str(&format!("&n={n}"));
    }
    out
}

fn today_of(web: &Web) -> Date {
    web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date()
}

/// 줄 아래 발췌. 제목과 같으면 싣지 않는다.
fn excerpt(r: &Value, title: &str) -> Option<String> {
    s(r, "excerpt").map(str::trim).filter(|e| !e.is_empty() && *e != title.trim()).map(|e| words::clip(e, 160))
}

/// 글자로 찾은 줄 하나(`/items?kind=all` 의 줄: id, kind, title, excerpt, status, day, starts_at).
fn text_row(r: &Value, today: Date) -> Option<Row> {
    let id = id(r, "id")?;
    let title = s(r, "title").unwrap_or("");
    let status = s(r, "status");
    let kind = match (s(r, "kind"), status) {
        (Some("task"), Some("done" | "cancelled")) => Kind::TaskDone,
        (Some("task"), _) => Kind::Task,
        (Some("event"), _) => Kind::Event,
        _ => Kind::Note,
    };
    let mut row = Row::new(kind, title);
    row.done = kind == Kind::TaskDone;
    row.body = excerpt(r, title);
    if let Some(d) = s(r, "day").and_then(|d| d.get(..10)?.parse::<Date>().ok()) {
        let mut when = words::date_short(d, today.year());
        if kind == Kind::Event
            && let Some(t) = s(r, "starts_at").and_then(|t| t.get(..5))
        {
            when.push_str(&format!(" {t}"));
        }
        row.meta.push(when);
    }
    if status == Some("blocked") {
        row.meta.push(words::BLOCKED.to_owned());
    }
    row.id = Some(id);
    Some(row)
}

/// 뜻으로 찾은 줄 하나(`/find` 의 줄과 그 항목).
fn near_row(web: &Web, hit: &Value, item: &Value) -> Option<Row> {
    let id = id(hit, "item_id")?;
    let title = s(item, "title").or_else(|| s(hit, "title")).unwrap_or("");
    let status = s(item, "status").or_else(|| s(hit, "status"));
    let kind = match (s(item, "kind"), status) {
        (Some("task"), Some("done" | "cancelled")) => Kind::TaskDone,
        (Some("task"), _) => Kind::Task,
        (Some("event"), _) => Kind::Event,
        (Some("note"), _) => Kind::Note,
        _ => return None,
    };
    let mut row = Row::new(kind, title);
    row.done = kind == Kind::TaskDone;
    row.body = excerpt(hit, title);
    if let Some(a) = s(hit, "actor").filter(|a| !a.is_empty() && s(hit, "said_by") == Some("bot")) {
        let b = web.cfg.bot(a);
        row.who = Some(Who::Bot { actor: a.to_owned(), name: b.name, badge: b.badge });
    }
    // 영역 이름표(「큰 › 작은」). 키보드에 없는 꺾쇠는 > 로 바꾼다
    if let Some(p) = s(hit, "area_path").filter(|p| !p.is_empty()) {
        row.meta.push(p.replace('\u{203a}', ">"));
    }
    row.id = Some(id);
    Some(row)
}

/// 글자로 찾기의 끝. 거르기를 못 읽거나(400) 없는 별이면(409) 빈 결과와 그 까닭이다.
enum Text {
    Rows(Vec<Value>),
    Empty(&'static str),
}

/// 글자로 찾은 줄을 `want` 개까지(200개씩 이어 받는다).
async fn text_rows(web: &Web, b: Option<String>, q: &str, k: Option<&str>, want: usize) -> Result<Text, ApiFail> {
    let mut rows: Vec<Value> = Vec::new();
    while rows.len() < want {
        let ask = CHUNK.min(want - rows.len());
        let mut path = format!("/items?kind=all&q={}&limit={ask}", quote_plus(q));
        if !rows.is_empty() {
            path.push_str(&format!("&offset={}", rows.len()));
        }
        if let Some(k) = k {
            path.push_str(&format!("&only={k}"));
        }
        let part = match web.api.get(b.clone(), path).await {
            Ok(Value::List(l)) => l,
            Ok(_) => return Err(ApiFail::Broken),
            Err(ApiFail::Refused(400, _)) => return Ok(Text::Empty(words::EMPTY_FIND_BAD)),
            Err(ApiFail::Refused(409, _)) => return Ok(Text::Empty(words::EMPTY_FIND_AREA)),
            Err(e) => return Err(e),
        };
        let n = part.len();
        rows.extend(part);
        if n < ask {
            break;
        }
    }
    Ok(Text::Rows(rows))
}

/// 뜻이 비슷한 것: `/find` 의 줄 중 `skip` 에 없는 할 일, 일정, 노트(종류 칩을 골랐으면 그 종류만). 못 읽으면 빈 목록이다.
async fn near_rows(web: &Web, b: Option<String>, q: &str, k: Option<&str>, skip: &HashSet<String>) -> Vec<Row> {
    // 종류 칩은 뜻으로 찾기에도 거르기로 붙인다(찾는 말에 kind: 가 이미 있으면 그대로)
    let asked = match k {
        Some(k) if !q.split_whitespace().any(|w| w.starts_with("kind:")) => format!("{q} kind:{k}"),
        _ => q.to_owned(),
    };
    let Ok(got) = web.api.get(b.clone(), format!("/find?q={}&limit={NEAR}", quote_plus(&asked))).await else { return Vec::new() };
    let mut seen = skip.clone();
    let hits: Vec<(String, Value)> = match get(&got, "rows") {
        Some(Value::List(l)) => {
            l.iter().filter_map(|h| Some((id(h, "item_id")?, h.clone()))).filter(|(i, _)| seen.insert(i.clone())).collect()
        }
        _ => Vec::new(),
    };
    // 종류와 지금 제목은 항목에서 읽는다(옛 화면과 같다). 못 읽은 항목은 뺀다
    let mut set = tokio::task::JoinSet::new();
    for (n, (i, _)) in hits.iter().enumerate() {
        let (api, b, path) = (web.api.clone(), b.clone(), format!("/item?id={i}"));
        set.spawn(async move { (n, api.get(b, path).await) });
    }
    let mut items = set.join_all().await;
    items.sort_by_key(|(n, _)| *n);
    items
        .into_iter()
        .filter_map(|(n, it)| {
            let item = it.ok()?;
            let row = near_row(web, &hits[n].1, &item)?;
            let want = match row.kind {
                Kind::Task | Kind::TaskDone => "task",
                Kind::Event => "event",
                _ => "note",
            };
            k.is_none_or(|k| k == want).then_some(row)
        })
        .collect()
}

fn near_section(rows: Vec<Row>) -> Section {
    Section {
        role: role::SEC_NEAR,
        title: words::SEC_NEAR,
        note: None,
        style: Style::List,
        groups: vec![Group { label: None, rows }],
        empty: words::EMPTY_NEAR,
        more: 0,
        next: None,
        more_href: None,
    }
}

fn kind_chips(q: &str, k: Option<&str>) -> Vec<Chip> {
    std::iter::once(Chip { code: "all", label: words::FIND_ALL.to_owned(), count: None, href: href(q, None, STEP), here: k.is_none() })
        .chain(KINDS.iter().map(|(code, label)| Chip {
            code,
            label: (*label).to_owned(),
            count: None,
            href: href(q, Some(code), STEP),
            here: k == Some(*code),
        }))
        .collect()
}

/// 고른 종류(`k`). 모르는 값이면 Err.
pub(crate) fn kind_of(k: Option<&str>) -> Result<Option<&'static str>, ()> {
    match k.filter(|k| !k.is_empty()) {
        None => Ok(None),
        Some(k) => KINDS.iter().find(|(c, _)| *c == k).map(|(c, _)| Some(*c)).ok_or(()),
    }
}

/// 찾기 화면. `later` 면(HTML) 뜻이 비슷한 것은 쪽이 뜬 뒤 읽는다.
pub async fn load(web: &Web, who: &Caller, ask: &Ask<'_>, later: bool) -> Doc {
    let q = ask.q.trim();
    if q.chars().count() > QUERY_MAX {
        return Doc::fail(422, "too_long", None);
    }
    let Ok(k) = kind_of(ask.k) else { return Doc::fail(404, "not_found", None) };
    let n = shown_n(ask.n);
    let mut d = Doc::page(
        PATH,
        if q.is_empty() { words::FIND_TITLE.to_owned() } else { format!("{} | {q}", words::FIND_TITLE) },
        Tab::Now,
        You::of(who),
    );
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.blocks.push(Block::FindBar(FindBar {
        action: PATH.to_owned(),
        label: words::FIND_LABEL,
        placeholder: words::FIND_PLACEHOLDER,
        q: q.to_owned(),
        keep: k.map(|k| ("k", k.to_owned())).into_iter().collect(),
        chips: if q.is_empty() { Vec::new() } else { kind_chips(q, k) },
    }));
    let mut found = Section {
        role: role::SEC_FOUND,
        title: words::SEC_FOUND,
        note: None,
        style: Style::List,
        groups: Vec::new(),
        empty: words::EMPTY_FIND_ASK,
        more: 0,
        next: None,
        more_href: None,
    };
    if q.is_empty() {
        d.blocks.push(Block::Section(found));
        return d;
    }
    let b = bearer(who, || web.cfg.owner_token());
    // 보일 것보다 하나 더 물어 더 있는지 안다
    let mut rows = match text_rows(web, b.clone(), q, k, n + 1).await {
        Ok(Text::Rows(r)) => r,
        Ok(Text::Empty(why)) => {
            found.empty = why;
            d.blocks.push(Block::Section(found));
            return d;
        }
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    let more = rows.len() > n;
    rows.truncate(n);
    let today = today_of(web);
    let (mut open, mut closed, mut done, mut dropped) = (Vec::new(), Vec::new(), 0, 0);
    for r in &rows {
        let Some(row) = text_row(r, today) else { continue };
        match (s(r, "kind"), s(r, "status")) {
            (Some("task"), Some("done")) => done += 1,
            (Some("task"), Some("cancelled")) => dropped += 1,
            _ => {
                open.push(row);
                continue;
            }
        }
        closed.push(row);
    }
    let shown: HashSet<String> = open.iter().chain(&closed).filter_map(|r| r.id.clone()).collect();
    found.empty = words::EMPTY_FOUND;
    found.groups.push(Group { label: None, rows: open });
    if !closed.is_empty() {
        found.groups.push(Group { label: Some(words::find_closed(done, dropped)), rows: closed });
    }
    if more && n < MAX {
        found.more_href = Some(href(q, k, n + STEP));
    }
    d.blocks.push(Block::Section(found));
    if more && n >= MAX {
        d.blocks.push(Block::Notice(Notice { level: Level::Info, code: "find_cap", text: words::FIND_CAP.to_owned(), link: None }));
    }
    if later {
        d.blocks.push(Block::Later(Later { role: role::FIND_NEAR_LATER, href: format!("{}&part={PART}", href(q, k, n)) }));
    } else {
        d.blocks.push(Block::Section(near_section(near_rows(web, b, q, k, &shown).await)));
    }
    d
}

/// 뜻이 비슷한 것 조각(HTML, `?part=near`). 위의 찾은 것을 다시 읽어 그 줄은 뺀다. 줄이 없으면 빈 몸이라 자리가 사라진다.
pub async fn near(web: &Web, who: &Caller, ask: &Ask<'_>) -> Option<Section> {
    let q = ask.q.trim();
    let k = kind_of(ask.k).ok()?;
    if q.is_empty() || q.chars().count() > QUERY_MAX {
        return None;
    }
    let b = bearer(who, || web.cfg.owner_token());
    let shown: HashSet<String> = match text_rows(web, b.clone(), q, k, shown_n(ask.n)).await {
        Ok(Text::Rows(r)) => r.iter().filter_map(|r| id(r, "id")).collect(),
        _ => HashSet::new(),
    };
    let rows = near_rows(web, b, q, k, &shown).await;
    (!rows.is_empty()).then(|| near_section(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_and_kinds() {
        assert_eq!(href("여행 짐", None, 50), "/find?q=%EC%97%AC%ED%96%89+%EC%A7%90");
        assert_eq!(href("a", Some("task"), 100), "/find?q=a&k=task&n=100");
        assert_eq!(shown_n(Some("120")), 150);
        assert_eq!(shown_n(Some("0")), 50);
        assert_eq!(kind_of(Some("event")), Ok(Some("event")));
        assert_eq!(kind_of(Some("")), Ok(None));
        assert!(kind_of(Some("log")).is_err());
        let chips = kind_chips("a", Some("note"));
        assert_eq!(
            chips.iter().map(|c| (c.code, c.here)).collect::<Vec<_>>(),
            [("all", false), ("task", false), ("event", false), ("note", true)]
        );
    }

    #[test]
    fn text_rows_show_day_time_and_state() {
        let today: Date = "2026-12-28".parse().unwrap();
        let r = engram_core::json::loads(
            r#"{"id": 5, "kind": "event", "title": "출발", "excerpt": "출발", "status": "active", "day": "2027-01-02", "starts_at": "09:30:00"}"#,
        )
        .unwrap();
        let row = text_row(&r, today).unwrap();
        assert_eq!((row.kind, row.meta.clone(), row.body.clone()), (Kind::Event, vec!["2027년 1월 2일 09:30".to_owned()], None));
        let r = engram_core::json::loads(r#"{"id": 6, "kind": "task", "title": "표", "status": "cancelled", "day": null}"#).unwrap();
        let row = text_row(&r, today).unwrap();
        assert!(row.done && row.kind == Kind::TaskDone && row.meta.is_empty());
        let r = engram_core::json::loads(r#"{"id": 7, "kind": "task", "title": "답", "status": "blocked", "day": "2026-12-30"}"#).unwrap();
        assert_eq!(text_row(&r, today).unwrap().meta, ["12월 30일", words::BLOCKED]);
    }
}
