//! 항목 하나(`/items/{id}`). 지금 선과 찾기의 제목을 누르면 온다. API `GET /item` 과 곁가지로 열린 제안(`GET /proposals`),
//! 연결(`GET /links`, 할 일의 앞일·뒷일과 본문 링크가 갈 곳)을 함께 부른다. 곁가지는 못 읽으면 그 칸만 빠진다.
//!
//! - 할 일·일정은 「자세히」(화면 14) 칸에 날짜, 시각, 반복, 프로젝트, 담당, 사람과 장소, 앞일·뒷일을 보인다. 고치기는
//!   끝 시각, 끝 날, 반복(글), 프로젝트(이름)까지 받는다. 담당은 보기만 한다(API 는 자기 자신에게만 맡기거나 뗀다).
//! - 노트는 본문을 `engram-mdhtml` 로 그린다(옛 화면과 같은 규칙). 위키 링크(`[[이름]]`, 별칭, 폴더 경로, `[[노트#절]]`)는
//!   이 항목의 연결에서 찾아 이 화면의 항목으로 잇고(`wiki_targets`), 못 찾은 이름은 누르면 찾는다(`/open`).
//!   그림(`/img/…`)과 붙인 파일(`/file/…`)은 이 화면이 낸다(`views::media`). 그 밖의 안쪽 주소는 옛 화면으로 보낸다(`fix_links`).
//! - 고치기는 `?edit=1` 로 글자 칸을 연다(스크립트 없이 된다). 저장은 동작 표의 `edit`(`POST /items/{id}`).
//! - 본문이 한 쪽(8000자)을 넘으면 API 는 쪽으로 나눠 준다. 다섯 쪽(옛 화면 노트 한도 40000자)까지는 이어 붙여 한 화면에 보이고
//!   이어 붙인 전부를 고친다(저장은 `whole_body`). 그보다 길면 옛 화면처럼 줄·블록 경계로 다시 나눈 쪽(`?part=`)으로 넘겨 읽고,
//!   고치지 않는다(옛 화면도 40000자까지만 고친다).
//! - 노트와 작업일지는 버전 관리(`/items/N/versions`, `views::notes`)로 가고, 파일 올리기(`?up=1`)로 그림과 파일을 본문 끝에 넣는다.
//! - 봇은 노트와 작업일지의 본문을 고치지 않는다(동작 표 `bot_limit`). 제목, 날짜, 틀 칸은 고친다.

use engram_core::json::Value;
use engram_core::py::quote_plus;
use indexmap::IndexMap;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::{ApiFail, bearer};
use crate::doc::{
    Act, Block, Doc, Edit, FixForm, ItemView, Kind, LinkForm, Pick, PlanLine, PlanLink, Put, Row, Tab, Toast, Turn, Who, You,
};
use crate::guard::Caller;
use crate::words;

pub const PREFIX: &str = "/items/";
/// API 가 한 번에 주는 본문 한 쪽의 길이(넘으면 앞쪽만 온다).
pub const BODY_EDIT_MAX: usize = 8000;
/// 제목 길이 한도. 옛 화면(`edits::check::TITLE_MAX`)과 같은 200자다.
pub const TITLE_MAX: usize = 200;
/// 틀 칸 값 길이 한도(하루 기록 `POST /daily` 와 같다).
pub const FIELD_MAX: usize = 200;
/// 이어 붙여 한 화면에 보이는 쪽 수. 옛 화면(`screen::JOIN_PARTS`, 노트 한도 40000자를 한 쪽 8000자로 나눈 것)과 같다.
pub const JOIN_PARTS: u32 = 5;
/// 이 화면에서 고칠 수 있는 본문 길이. 이어 붙여 한 화면에 보이는 다섯 쪽(옛 화면 노트 한도 `NOTE_MAX` 40000자)과 같다.
pub const NOTE_EDIT_MAX: usize = JOIN_PARTS as usize * BODY_EDIT_MAX;
/// `[[이름]]` 을 눌렀을 때 받는 이름 길이(API `/names` 의 한도).
pub const NAME_MAX: usize = 200;
/// 태그 칸 글 한도, 태그 수와 한 태그 글자 수(옛 화면은 10개였다. 새 화면은 조금 넉넉히 둔다).
pub const TAGS_TEXT_MAX: usize = 1000;
pub const TAGS_MAX: usize = 20;
pub const TAG_CHARS: usize = 40;
/// 잇기 양식에 보이는 고를 줄 수. 넘으면 찾는 낱말로 좁힌다.
pub const LINK_TOP: usize = 30;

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

pub fn digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 18 && s.bytes().all(|b| b.is_ascii_digit())
}

/// 주소의 항목 번호(`/items/7`, `/items/7.md`). 숫자가 아니면 없다.
pub fn id_of(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(PREFIX)?;
    let id = rest.strip_suffix(".md").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
    digits(id).then_some(id)
}

pub fn kind_of(item: &Value) -> Kind {
    match (s(item, "kind"), s(item, "status")) {
        (Some("task"), Some("done" | "cancelled")) => Kind::TaskDone,
        (Some("task"), _) => Kind::Task,
        (Some("event"), _) => Kind::Event,
        (Some("log"), _) => Kind::Log,
        _ => Kind::Note,
    }
}

/// 항목 화면의 탭: 노트와 작업일지는 「노트」, 일정은 「일정」, 할 일과 그 밖은 「지금」. 노트 목록이나 일정에서 연 항목이
/// 아래 막대에서 다른 탭으로 튀지 않게 한다. 1200 위 세 칸은 왼쪽이 지금 선이라 「지금」을 켜 보인다(`Doc::tab_wide`).
pub fn tab_of(item: &Value) -> Tab {
    match s(item, "kind") {
        Some("note" | "log") => Tab::Notes,
        Some("event") => Tab::Events,
        _ => Tab::Now,
    }
}

/// 노트와 작업일지. 봇이 본문을 고치지 못하는 종류다.
pub fn note_like(item: &Value) -> bool {
    matches!(s(item, "kind"), Some("note" | "log"))
}

/// 본문이 한 쪽 안인가.
pub fn body_whole(item: &Value) -> bool {
    let parts = int(item, "body_parts").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1);
    parts <= 1 && s(item, "body").unwrap_or("").chars().count() <= BODY_EDIT_MAX
}

/// 본문을 이 화면에서 고칠 수 있는가(이어 붙여 한 화면에 보이는 `JOIN_PARTS` 쪽 안).
pub fn body_editable(item: &Value) -> bool {
    parts_of(item) <= JOIN_PARTS
}

/// 고칠 본문 전부. 한 쪽이면 그대로, `JOIN_PARTS` 쪽까지는 이어 붙인다. 더 길면 `None` 이다.
/// 읽는 사이 판이 바뀌면 `Refused(409, version_conflict)` 다(그사이 바뀐 것을 덮지 않게).
pub async fn full_body(web: &Web, b: Option<String>, id: &str, item: &Value) -> Result<Option<String>, ApiFail> {
    let parts = parts_of(item);
    let first = s(item, "body").unwrap_or("").to_owned();
    if parts < 2 {
        return Ok(Some(first));
    }
    if parts > JOIN_PARTS {
        return Ok(None);
    }
    let version = int(item, "version").unwrap_or_default();
    match more_parts(web, b, id, &version, parts).await? {
        Some(rest) => Ok(Some(std::iter::once(first).chain(rest).collect())),
        None => Err(ApiFail::Refused(409, "version_conflict".to_owned())),
    }
}

/// 틀의 칸 가운데 글자(또는 숫자) 값만. 목록·묶음 값은 이 화면에서 다루지 않는다.
pub fn text_fields(item: &Value) -> Vec<(String, String)> {
    match get(item, "props") {
        Some(Value::Dict(m)) => m
            .iter()
            .filter_map(|(k, v)| match v {
                Value::Str(x) => Some((k.clone(), x.clone())),
                Value::Int(n) => Some((k.clone(), n.clone())),
                Value::Null => Some((k.clone(), String::new())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `HH:MM:SS` -> `HH:MM`.
pub fn hm(t: &str) -> &str {
    t.get(..5).unwrap_or(t)
}

/// 본문 첫 줄이 제목과 같은 `# 제목` 이면 그린 본문에서 뺀다(머리에 제목이 이미 있다). 고치기 칸에는 그대로 둔다.
pub fn without_title_line<'a>(body: &'a str, title: &str) -> &'a str {
    let (first, rest) = body.split_once('\n').unwrap_or((body, ""));
    match first.trim_end().strip_prefix("# ") {
        Some(t) if t.trim() == title.trim() => rest.trim_start_matches('\n'),
        _ => body,
    }
}

/// 안쪽 주소 하나(`href="/` 뒤, 이스케이프된 글)를 이 화면 주소로. 이 화면이 받는 것이면 `Some`, 옛 화면으로 보낼 것이면 `None`.
fn here_href(href: &str) -> Option<String> {
    // 옛 화면의 항목 주소(`[[#7]]`, `[[노트]]`, `[[노트#절]]` 이 만든다)는 이 화면의 항목 화면으로
    if let Some(rest) = href.strip_prefix("item/") {
        let id_end = rest.find('#').unwrap_or(rest.len());
        let (id, frag) = rest.split_at(id_end);
        return digits(id).then(|| format!("{PREFIX}{id}{frag}"));
    }
    let numbered = |p: &str| href.strip_prefix(p).is_some_and(engram_base::media::id_ok);
    let item = href.strip_prefix("items/").and_then(|r| r.split(['#', '?']).next()).is_some_and(digits);
    (numbered("img/") || numbered("file/") || href.starts_with("open?") || item).then(|| format!("/{href}"))
}

/// 그린 본문의 안쪽 주소를 이 화면에 맞춘다. 항목은 이 화면의 항목 화면(`/items/7`), 그림·파일·없는 링크(`/open?name=`)는
/// 이 화면이 그대로 받는다(`here_href`). 그 밖의 안쪽 주소(`/project/…` 등)는 옛 화면 주소를 앞에 붙이고, 옛 화면 주소가 없으면
/// 링크를 글자로 둔다. 바깥 주소(`https://…`)와 같은 글 안 주소(`#절`)는 그대로다. 그림은 이 화면의 출처에서만 싣는다(CSP).
pub fn fix_links(html: &str, old: Option<&str>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let end = tail.find('>').map_or(tail.len(), |e| e + 1);
        let tag = &tail[..end];
        // `<a href="/…">`, `<a class="wnew" href="/open?…">`. 주소 글에는 `"` 가 없다(이스케이프됨)
        let inner = tag.starts_with("<a ").then(|| tag.split_once(" href=\"/")).flatten().filter(|(_, h)| !h.starts_with('/'));
        if let Some((_, after)) = inner {
            let href = after.split('"').next().unwrap_or("");
            match (here_href(href), old) {
                (Some(h), _) => out.push_str(&tag.replacen(&format!(" href=\"/{href}\""), &format!(" href=\"{h}\""), 1)),
                (None, Some(o)) => out.push_str(&tag.replacen(&format!(" href=\"/{href}\""), &format!(" href=\"{o}/{href}\""), 1)),
                (None, None) => out.push_str("<a>"),
            }
        } else {
            out.push_str(tag);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// 본문 `[[이름]]` 이 갈 곳(제목과 별칭 -> 옛 화면 꼴 주소 `/item/7`, `/project/7`. `fix_links` 가 이 화면 주소로 바꾼다).
/// 옛 화면(`pages::item::wiki_targets`)과 같은 규칙이다: 이 항목의 연결(`GET /links` 의 나가는 쪽과 들어오는 쪽, 취소한 것 빼고)에서
/// 찾는다. 같은 이름이 여럿이면 노트 하나와 프로젝트는 노트로, 노트 없이 프로젝트 하나면 프로젝트로 가고(DB `core.ref_pick`),
/// 그 밖은 잇지 않는다. 잇지 못한 이름은 누르면 찾는다(`/open`).
pub fn wiki_targets(links: Option<&Value>) -> IndexMap<String, String> {
    let mut found: IndexMap<String, Vec<(String, bool)>> = IndexMap::new();
    for side in ["out", "in"] {
        for x in links.map_or(&[][..], |l| list(l, side)) {
            let Some(it) = get(x, "item").filter(|it| s(it, "status") != Some("cancelled")) else { continue };
            let (Some(id), Some(kind), Some(title)) = (int(it, "id"), s(it, "kind"), s(it, "title")) else { continue };
            let href = (format!("/{}/{id}", if kind == "project" { "project" } else { "item" }), kind == "note");
            // 별칭과 옛 제목(이름을 바꾸면 DB 가 별칭으로 남긴다)도 같은 곳으로 간다
            let aliases = list(it, "aliases").iter().filter_map(|a| if let Value::Str(n) = a { Some(n.as_str()) } else { None });
            for name in std::iter::once(title).chain(aliases) {
                let hrefs = found.entry(engram_core::nfc(name)).or_default();
                if !hrefs.contains(&href) {
                    hrefs.push(href.clone());
                }
            }
        }
    }
    found
        .into_iter()
        .filter_map(|(name, hrefs)| {
            let project = |h: &&(String, bool)| h.0.starts_with("/project/");
            let pick = match (hrefs.len(), hrefs.iter().filter(|h| h.1).count(), hrefs.iter().filter(project).count()) {
                (1, _, _) => hrefs.first(),
                (_, 1, 1..) => hrefs.iter().find(|h| h.1),
                (_, 0, 1) => hrefs.iter().find(project),
                _ => None,
            };
            pick.map(|(h, _)| (name, h.clone()))
        })
        .collect()
}

/// 화면에 보일 본문. 쪽으로 나뉜 본문은 이어 붙이거나(`JOIN_PARTS` 쪽까지) 고른 쪽 하나다.
#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub body: String,
    /// 지금 쪽과 쪽 수. 이어 붙였거나 한 쪽이면 없다.
    pub page: Option<(u32, u32)>,
    /// 읽는 사이 판이 바뀌었거나 뒤 쪽을 못 읽었다. 이어 붙이지 못했으면 첫 쪽만이고, 쪽이면 API 의 쪽 그대로라
    /// 이웃 쪽과 글이 빠지거나 겹칠 수 있다.
    pub seam_fail: bool,
}

pub(crate) fn parts_of(item: &Value) -> u32 {
    int(item, "body_parts").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).max(1)
}

/// 고른 쪽(`?part=`). 숫자가 아니면 첫 쪽이다.
pub fn part_of(asked: Option<&str>) -> u32 {
    asked.filter(|p| digits(p)).and_then(|p| p.parse().ok()).unwrap_or(1)
}

/// 쪽 2..=`upto` 의 본문. 한 쪽이라도 못 읽으면 `Err`, 판이 첫 쪽과 다르면 `Ok(None)` 이다.
pub(crate) async fn more_parts(web: &Web, b: Option<String>, id: &str, version: &str, upto: u32) -> Result<Option<Vec<String>>, ApiFail> {
    let mut set = tokio::task::JoinSet::new();
    for n in 2..=upto {
        let (api, b, path) = (web.api.clone(), b.clone(), format!("/item?id={id}&part={n}"));
        set.spawn(async move { (n, api.get(b, path).await) });
    }
    let mut got = set.join_all().await;
    got.sort_by_key(|(n, _)| *n);
    let mut out = Vec::new();
    for (_, page) in got {
        let page = page?;
        if int(&page, "version").as_deref() != Some(version) {
            return Ok(None);
        }
        out.push(s(&page, "body").unwrap_or("").to_owned());
    }
    Ok(Some(out))
}

/// 보일 본문을 읽는다. 다섯 쪽까지는 이어 붙이고, 더 길면 고른 쪽을 줄·블록 경계로 다시 나눈 쪽으로 준다(옛 화면 `seamed`:
/// n 쪽은 1~n+1 쪽만 보면 된다). 판이 바뀌거나 뒤 쪽을 못 읽으면 API 의 쪽 그대로 보인다. 나눈 본문에 없는 쪽이면 `Err(404)`.
pub async fn reading(web: &Web, b: Option<String>, id: &str, first: &Value, part: u32) -> Result<Reading, ApiFail> {
    let parts = parts_of(first);
    let body = s(first, "body").unwrap_or("").to_owned();
    // 한 쪽이거나 이어 붙인 본문은 한 화면뿐이다. 쪽 주소로 와도 같은 화면이다
    if parts < 2 {
        return Ok(Reading { body, ..Reading::default() });
    }
    let version = int(first, "version").unwrap_or_default();
    if parts <= JOIN_PARTS {
        return Ok(match more_parts(web, b, id, &version, parts).await {
            Ok(Some(rest)) => Reading { body: std::iter::once(body).chain(rest).collect(), ..Reading::default() },
            // 이어 붙이지 못하면 첫 쪽만 보이고 다시 열라고 알린다
            _ => Reading { body, page: None, seam_fail: true },
        });
    }
    if !(1..=parts).contains(&part) {
        return Err(ApiFail::Refused(404, String::new()));
    }
    let upto = (part + 1).min(parts);
    match more_parts(web, b.clone(), id, &version, upto).await {
        Ok(Some(rest)) => {
            let pages: Vec<String> = std::iter::once(body).chain(rest).collect();
            let page = engram_mdhtml::seam_pages(&pages).into_iter().nth(part as usize - 1).unwrap_or_default();
            Ok(Reading { body: page, page: Some((part, parts)), seam_fail: false })
        }
        _ => {
            // 고른 쪽만이라도 API 의 쪽 그대로 보인다
            let raw = if part == 1 {
                body
            } else {
                let p = web.api.get(b, format!("/item?id={id}&part={part}")).await?;
                s(&p, "body").unwrap_or("").to_owned()
            };
            Ok(Reading { body: raw, page: Some((part, parts)), seam_fail: true })
        }
    }
}

/// 본문을 그린다. 첫 쪽의 제목 줄은 빼고, 맨 바깥 제목에 id 를 단다(`[[노트#절]]`, `[[#절]]` 이 간다).
/// 쪽 하나는 홀로 그린다(줄·블록 경계로 나눈 쪽이다). API 의 쪽 그대로면 앞 쪽에서 열린 울타리를 짐작한다.
pub fn body_html(read: &Reading, title: &str, links: Option<&Value>, old: Option<&str>) -> String {
    let (n, parts) = read.page.unwrap_or((1, 1));
    let shown = if n == 1 { without_title_line(&read.body, title) } else { &read.body };
    if shown.trim().is_empty() {
        return String::new();
    }
    let wiki = wiki_targets(links);
    let (html, _) = engram_mdhtml::render_doc(shown, Some(&wiki), read.seam_fail && n > 1, n < parts);
    fix_links(&html, old)
}

/// 고치던 글(저장이 거절되어 다시 그릴 때). 친 글을 잃지 않게 그대로 다시 넣는다.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub title: Option<String>,
    pub body: Option<String>,
    pub day: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub end_day: Option<String>,
    pub repeat: Option<String>,
    pub project: Option<String>,
    pub tags: Option<String>,
    pub fields: Vec<(String, String)>,
}

fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match get(v, k) {
        Some(Value::List(l)) => l,
        _ => &[],
    }
}

fn date_of(v: &Value, k: &str) -> Option<Date> {
    s(v, k)?.get(..10)?.parse().ok()
}

/// 반복 규칙을 글로(`매주 월수 | 10번`). 못 읽는 규칙은 비운다.
pub fn repeat_text(item: &Value) -> String {
    match get(item, "repeat") {
        Some(r @ Value::Dict(_)) => engram_cli::render::repeat_text(r).unwrap_or_default(),
        _ => String::new(),
    }
}

/// 반복 일정의 규칙(없으면 None).
fn rule_of(item: &Value) -> Option<&Value> {
    match get(item, "repeat") {
        Some(r @ Value::Dict(_)) => Some(r),
        _ => None,
    }
}

/// 반복 일정에서 연 회차(`?on=`)로 쓸 수 있는 날. 규칙이 있고, 첫 날짜와 같거나 뒤이고, 제외한 날이 아니어야 한다.
/// 그 날이 정말 회차인지는 `load` 가 API(`/period`)로 한 번 더 본다.
pub fn occ_of(item: &Value, on: Option<&str>) -> Option<Date> {
    let d = crate::events::day(on?)?;
    let rule = rule_of(item).filter(|_| s(item, "kind") == Some("event"))?;
    let first = date_of(item, "day")?;
    (first <= d && !engram_ics::repeat::skipped(rule).contains(&d.to_string())).then_some(d)
}

/// 일정에 할 일을 달 때 할 일의 날짜: 연 회차, 반복이면 오늘, 아니면 일정의 날(없으면 오늘).
pub fn task_day(item: &Value, occ: Option<Date>, today: Date) -> Date {
    occ.or_else(|| rule_of(item).is_none().then(|| date_of(item, "day")).flatten()).unwrap_or(today)
}

/// 이어진 항목 가운데 그 종류(`task`, `event`)만. 그만둔 것은 뺀다. (연결 번호, 항목)이다.
fn linked_of<'a>(links: Option<&'a Value>, kind: &str) -> Vec<(Option<String>, &'a Value)> {
    let Some(l) = links else { return Vec::new() };
    ["out", "in"]
        .iter()
        .flat_map(|dir| list(l, dir))
        .filter(|x| s(x, "kind") != Some("depends_on"))
        .filter_map(|x| Some((int(x, "id"), get(x, "item")?)))
        .filter(|(_, it)| s(it, "kind") == Some(kind) && s(it, "status") != Some("cancelled"))
        .collect()
}

/// 할 일·일정 자세히(화면 14). 노트와 작업일지에는 없다. `links` 는 `GET /links` 의 답(앞일·뒷일, 일정에 단 할 일)이다.
/// `write` 면 이어진 항목마다 떼기 단추를, 사람과 장소와 앞일(할 일만)에 「더 잇기」를 단다. 이을 것이 없어도 그 줄을 보인다.
/// 사람과 장소는 그 사람(장소) 화면으로 간다. `occ` 는 반복 일정에서 연 회차다(`occ_of`).
/// 반복 일정은 그 회차 줄(이 날만 수정, 이 날만 제외)과 제외한 날(복원)을, 일정은 단 할 일과 할 일 넣는 칸을 둔다.
pub fn plan(item: &Value, links: Option<&Value>, today: Date, write: bool, occ: Option<Date>) -> Vec<PlanLine> {
    let kind = s(item, "kind").unwrap_or("");
    if !matches!(kind, "task" | "event") {
        return Vec::new();
    }
    let id = int(item, "id").unwrap_or_default();
    let here = format!("{PREFIX}{id}");
    // 동작 뒤 돌아올 곳: 회차에서 열었으면 그 회차 그대로
    let back = match occ {
        Some(d) => format!("{here}?on={d}"),
        None => here.clone(),
    };
    let line = PlanLine::new;
    let remove = |link: Option<String>| {
        link.filter(|_| write).and_then(|l| Act::new(find("link_remove"), &[&id, &l], false)).map(|a| a.with("back", Some(back.clone())))
    };
    let mut out = Vec::new();
    if kind == "task" {
        // 열린 할 일은 당연한 상태라 줄을 두지 않는다(막힘, 끝남, 그만둠만)
        let st = match s(item, "status") {
            Some("blocked") => Some(words::BLOCKED),
            Some("done") => Some(words::STATUS_DONE),
            Some("cancelled") => Some(words::ITEM_DROPPED),
            _ => None,
        };
        if let Some(st) = st {
            out.push(line("status", words::PLAN_STATUS, st.to_owned()));
        }
    }
    if let Some(d) = date_of(item, "day") {
        let mut v = words::day_label(d, today);
        if let Some(e) = date_of(item, "end_day").filter(|e| *e > d) {
            v = format!("{v} - {}", words::day_label(e, today));
        }
        // 되풀이 일정의 날짜는 첫 회차다(그 회차는 「이 날」 줄)
        let label = if kind == "event" && rule_of(item).is_some() { words::PLAN_FIRST } else { words::PLAN_DAY };
        out.push(line("day", label, v));
    }
    if kind == "event" {
        let v = match (s(item, "starts_at").map(hm), s(item, "ends_at").map(hm)) {
            (Some(a), Some(b)) => format!("{a} - {b}"),
            (Some(a), None) => a.to_owned(),
            _ => words::PLAN_ALL_DAY.to_owned(),
        };
        out.push(line("time", words::PLAN_TIME, v));
    }
    let rep = repeat_text(item);
    if !rep.is_empty() {
        out.push(line("repeat", words::PLAN_REPEAT, rep));
    }
    if kind == "event"
        && let Some(rule) = rule_of(item)
    {
        if let Some(d) = occ {
            let day = d.to_string();
            let mut l = line("occ", words::PLAN_OCC, words::day_label(d, today));
            if write {
                l.acts = ["event_detach", "event_skip"].iter().filter_map(|n| Act::new(find(n), &[&id, &day], false)).collect();
            }
            out.push(l);
        }
        let skipped: Vec<Date> = engram_ics::repeat::skipped(rule).iter().filter_map(|d| d.parse().ok()).collect();
        if !skipped.is_empty() {
            let mut l = line("skipped", words::PLAN_SKIPPED, String::new());
            l.links = skipped
                .iter()
                .map(|d| PlanLink {
                    title: words::date_short(*d, today.year()),
                    href: None,
                    done: false,
                    remove: write.then(|| Act::new(find("event_unskip"), &[&id, &d.to_string()], false)).flatten(),
                })
                .collect();
            out.push(l);
        }
    }
    // 프로젝트는 그 프로젝트 화면으로 간다(번호를 모르면 글자)
    if let Some(p) = s(item, "project").filter(|p| !p.is_empty()) {
        match int(item, "project_id") {
            Some(pid) => {
                let mut l = line("project", words::PLAN_PROJECT, String::new());
                l.links.push(PlanLink {
                    title: p.to_owned(),
                    href: Some(crate::views::projects::page_href(&pid)),
                    done: false,
                    remove: None,
                });
                out.push(l);
            }
            None => out.push(line("project", words::PLAN_PROJECT, p.to_owned())),
        }
    }
    if let Some(a) = s(item, "assignee").filter(|a| !a.is_empty()) {
        out.push(line("assignee", words::PLAN_ASSIGNEE, a.to_owned()));
    }
    // 사람과 장소(with 연결)는 그 사람(장소) 화면으로 간다
    let with: Vec<PlanLink> = list(item, "with")
        .iter()
        .filter_map(|w| {
            let name = s(w, "name")?;
            Some(PlanLink {
                title: name.to_owned(),
                href: int(w, "id").map(|i| crate::views::people::page_href(&i)),
                done: false,
                remove: remove(int(w, "link_id")),
            })
        })
        .collect();
    if !with.is_empty() || write {
        out.push(PlanLine {
            links: with,
            add: write.then(|| format!("{here}?link=with")),
            ..line("with", words::PLAN_WITH, String::new())
        });
    }
    // 앞일: 이 일이 기다리는 일(depends_on 나가는 연결), 뒷일: 이 일을 기다리는 일(들어오는 연결)
    for (dir, key, label) in [("out", "before", words::PLAN_BEFORE), ("in", "after", words::PLAN_AFTER)] {
        let rows: Vec<PlanLink> = links
            .map(|l| list(l, dir))
            .unwrap_or(&[])
            .iter()
            .filter(|x| s(x, "kind") == Some("depends_on"))
            .filter_map(|x| {
                let it = get(x, "item")?;
                let other = int(it, "id")?;
                Some(PlanLink {
                    title: s(it, "title").unwrap_or("").to_owned(),
                    href: Some(format!("{PREFIX}{other}")),
                    done: matches!(s(it, "status"), Some("done" | "cancelled")),
                    remove: remove(int(x, "id")),
                })
            })
            .collect();
        let add = (write && key == "before" && kind == "task").then(|| format!("{here}?link=before"));
        if !rows.is_empty() || add.is_some() {
            out.push(PlanLine { links: rows, add, ..line(key, label, String::new()) });
        }
    }
    // 일정에 단 할 일(옛 화면 달력의 「할 일 추가」)과, 할 일 쪽에서는 그 할 일이 달린 일정
    let (key, label, other) = if kind == "event" { ("tasks", words::PLAN_TASKS, "task") } else { ("events", words::PLAN_EVENTS, "event") };
    let rows: Vec<PlanLink> = linked_of(links, other)
        .into_iter()
        .filter_map(|(link, it)| {
            Some(PlanLink {
                title: s(it, "title").unwrap_or("").to_owned(),
                href: Some(format!("{PREFIX}{}", int(it, "id")?)),
                done: s(it, "status") == Some("done"),
                remove: remove(link),
            })
        })
        .collect();
    let put = (write && kind == "event" && s(item, "status") != Some("cancelled")).then(|| {
        let day = task_day(item, occ, today);
        Act::new(find("task_attach"), &[&id], true).map(|a| Put {
            act: a.named(words::TASK_ATTACH).with("day", Some(day.to_string())).with("back", Some(back.clone())),
            label: words::TASK_ATTACH_LABEL,
            placeholder: words::task_attach_hint(day, today),
            // 같은 칸을 두 번 눌러도 하나만 들어간다(화면을 열 때마다 새 열쇠)
            key: Some(engram_cli::ids::uuid4().replace('-', "")),
        })
    });
    let put = put.flatten();
    if !rows.is_empty() || put.is_some() {
        out.push(PlanLine { links: rows, put, ..line(key, label, String::new()) });
    }
    out
}

/// 항목 화면의 상태 동작. 열린 할 일은 끝내기와 그만두기, 닫힌 할 일은 다시 열기, 노트와 작업일지와 일정은 휴지통으로
/// (휴지통에 있으면 되살리기). 모두 읽은 판(`v`)을 보내고 이 화면으로 돌아온다.
pub fn status_acts(item: &Value) -> Vec<Act> {
    let Some(id) = int(item, "id") else { return Vec::new() };
    let version = int(item, "version");
    let status = s(item, "status").unwrap_or("");
    let names: &[&str] = match (s(item, "kind").unwrap_or(""), status) {
        ("task", "todo" | "blocked") => &["task_done", "task_drop"],
        ("task", "done" | "cancelled") => &["task_reopen"],
        ("note" | "log" | "event", "cancelled") => &["item_restore"],
        ("note" | "log" | "event", _) => &["item_trash"],
        _ => &[],
    };
    names
        .iter()
        .filter_map(|n| Act::new(find(n), &[&id], false))
        .map(|a| a.with("v", version.clone()).with("back", Some(format!("{PREFIX}{id}"))))
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct Ask<'a> {
    pub edit: bool,
    pub did: Option<&'a str>,
    pub say: Option<&'a str>,
    /// 별 고치기 양식을 연다(`?stars=1`). 고른 별(`s`)과 옮길 별(`to`)은 거절된 뒤 다시 열 때 받는다.
    pub stars: bool,
    pub picked: Vec<&'a str>,
    pub to: Option<&'a str>,
    /// 별을 고친 뒤 그 묶음(`set`)과 뗀 수(`moved`).
    pub set: Option<&'a str>,
    pub moved: Option<&'a str>,
    /// 긴 본문의 쪽(`?part=`).
    pub part: Option<&'a str>,
    /// 잇기 양식을 연다(`?link=before|with`)와 그 찾는 낱말(`q`).
    pub link: Option<&'a str>,
    pub q: Option<&'a str>,
    /// 끝내기, 그만두기 뒤의 되돌릴 변경(`<항목>-<판>`).
    pub change: Option<&'a str>,
    /// 사람이 HTML 로 열었는가. 리베레토로 보낸 노트면 글 목록을 먼저 물어 본다.
    pub fresh: bool,
    /// 반복 일정을 연 회차(`?on=YYYY-MM-DD`). 일정 화면의 줄이 단다.
    pub on: Option<&'a str>,
    /// 회차를 바꾼 뒤 알림의 날(`?day=`, 제외한 뒤 복원 단추가 쓴다).
    pub day: Option<&'a str>,
    /// 파일 올리기 양식을 연다(`?up=1`).
    pub up: bool,
}

fn old_base(web: &Web) -> Option<String> {
    web.cfg.old_url.as_ref().map(|u| u.trim_end_matches('/').to_owned())
}

/// 항목 화면. `draft` 가 있으면 고치는 양식을 그 글로 연다. `links` 는 이 항목의 연결(할 일·일정의 앞일·뒷일, 본문 링크가 갈 곳)이다.
/// `read` 는 보일 본문(`reading`)이고, 없으면 `item` 의 첫 쪽 그대로다.
#[allow(clippy::too_many_arguments)] // 항목 하나를 그리는 데 드는 읽은 것들이라 묶어도 이름만 늘어난다
pub fn view(
    web: &Web,
    you: &You,
    item: &Value,
    ask: &Ask,
    draft: Option<&Draft>,
    links: Option<&Value>,
    read: Option<Reading>,
    occ: Option<Date>,
) -> ItemView {
    let id = int(item, "id").unwrap_or_default();
    let version = int(item, "version").unwrap_or_default();
    let kind = kind_of(item);
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    let write = you.can_write() && you.can(find("link_add"));
    let old = old_base(web);
    let plan = plan(item, links, today, write, occ);
    let mut meta = Vec::new();
    // 할 일·일정은 상태, 날짜, 시각, 프로젝트를 자세히 칸(plan)에 보인다. 노트는 둘째 줄에
    if plan.is_empty() {
        if let Some(d) = s(item, "day") {
            meta.push(d.to_owned());
        }
        if let Some(p) = s(item, "project").filter(|p| !p.is_empty()) {
            meta.push(p.to_owned());
        }
    }
    if let Some(Value::List(tags)) = get(item, "tags") {
        let t: Vec<String> = tags.iter().filter_map(|t| if let Value::Str(x) = t { Some(format!("#{x}")) } else { None }).collect();
        if !t.is_empty() {
            meta.push(t.join(" "));
        }
    }
    // 지금 선과 같다: 주인 이름표면 나, 아니면 그 봇
    let who = s(item, "created_by").filter(|a| !a.is_empty()).map(|a| {
        if web.cfg.is_owner(a) {
            Who::Me
        } else {
            let b = web.cfg.bot(a);
            Who::Bot { actor: a.to_owned(), name: b.name, badge: b.badge }
        }
    });
    let editable = body_editable(item);
    let read = read.unwrap_or_else(|| Reading { body: s(item, "body").unwrap_or("").to_owned(), ..Reading::default() });
    let body_html = body_html(&read, s(item, "title").unwrap_or(""), links, old.as_deref());
    let turn = read.page.map(|(page, pages)| Turn { page, pages, base: format!("{PREFIX}{id}") });
    let fields = text_fields(item);
    let bot = you.code == "bot";
    let edit = you.can_write().then(|| {
        let event = kind == Kind::Event;
        let dated = matches!(kind, Kind::Task | Kind::TaskDone | Kind::Event);
        let body_off = if !editable {
            Some("body_long")
        } else if read.seam_fail {
            Some("body_seam")
        } else if bot && note_like(item) {
            Some("bot_note_body")
        } else {
            None
        };
        let d = draft.cloned().unwrap_or_default();
        let field_vals = fields
            .iter()
            .map(|(k, v)| {
                let typed = d.fields.iter().find(|(n, _)| n == k).map(|(_, x)| x.clone());
                (k.clone(), typed.unwrap_or_else(|| v.clone()))
            })
            .collect();
        let now = |k: &str| s(item, k).unwrap_or("").to_owned();
        Edit {
            act: Act::new(find("edit"), &[&id], true).expect("항목 번호는 숫자").with("v", Some(version.clone())),
            open: ask.edit || draft.is_some(),
            title: d.title.unwrap_or_else(|| now("title")),
            body: body_off.is_none().then(|| d.body.unwrap_or_else(|| read.body.clone())),
            day: dated.then(|| d.day.unwrap_or_else(|| now("day"))),
            start: event.then(|| d.start.unwrap_or_else(|| s(item, "starts_at").map(hm).unwrap_or("").to_owned())),
            end: event.then(|| d.end.unwrap_or_else(|| s(item, "ends_at").map(hm).unwrap_or("").to_owned())),
            end_day: event.then(|| d.end_day.unwrap_or_else(|| now("end_day"))),
            repeat: dated.then(|| d.repeat.unwrap_or_else(|| repeat_text(item))),
            project: dated.then(|| d.project.unwrap_or_else(|| now("project"))),
            tags: Some(d.tags.unwrap_or_else(|| tags_of(item).join(" "))),
            fields: field_vals,
            up: body_off.is_none().then(|| Act::new(find("file_add"), &[], false)).flatten().filter(|a| you.can(a.action)),
            body_off,
        }
    });
    // 파일 올리기는 본문을 고칠 수 있는 노트와 작업일지에만(올린 파일은 본문 끝에 넣는다). 봇은 노트 본문을 고치지 않는다
    let upload =
        (note_like(item) && editable && !bot && you.can_write() && you.can(find("item_file")) && edit.as_ref().is_some_and(|e| !e.open))
            .then(|| crate::doc::Upload {
                href: format!("{PREFIX}{id}?up=1"),
                form: ask.up.then(|| Act::new(find("item_file"), &[&id], true)).flatten().map(|a| a.with("v", Some(version.clone()))),
                back: format!("{PREFIX}{id}"),
            });
    ItemView {
        id: id.clone(),
        kind,
        type_name: s(item, "type").filter(|t| !t.is_empty()).map(str::to_owned),
        title: s(item, "title").unwrap_or("").to_owned(),
        status: s(item, "status").unwrap_or("").to_owned(),
        version,
        who,
        meta,
        body: read.body,
        body_html,
        fields,
        plan,
        long: !editable,
        turn,
        seam_fail: read.seam_fail,
        old_href: old.map(|o| format!("{o}/item/{id}")),
        stars_fix: (you.can_write()
            && you.can(find("star_move"))
            && !ask.stars
            && !ask.up
            && !edit.as_ref().is_some_and(|e| e.open)
            && !direct_stars(item).is_empty())
        .then(|| format!("{PREFIX}{id}?stars=1")),
        stars_form: None,
        edit,
        margin: Vec::new(),
        stars: stars_of(item),
        send: None,
        acts: status_acts(item),
        link_form: None,
        occ: occ.map(|d| d.to_string()),
        versions: note_like(item).then(|| crate::notes::versions_path(&id)),
        upload,
    }
}

/// 붙은 태그(`/item` 의 tags).
pub fn tags_of(item: &Value) -> Vec<String> {
    list(item, "tags").iter().filter_map(|t| if let Value::Str(x) = t { Some(x.clone()) } else { None }).collect()
}

/// 찾는 낱말이 제목에 있는가(영문은 대소문자를 가리지 않는다). 낱말이 비면 다 맞다.
fn matches_q(title: &str, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty() || title.to_lowercase().contains(&q)
}

/// 잇기 양식(`?link=before|with`). 앞일은 열린 할 일(`GET /todos`)에서 이 일과 이미 이은 것을 빼고, 사람과 장소는
/// `GET /projects?subkinds=person,place` 에서 이미 이은 것을 뺀다. 고를 줄은 `LINK_TOP` 개까지, 나머지는 수만 보인다.
async fn link_form(web: &Web, b: Option<String>, item: &Value, links: Option<&Value>, code: &str, q: &str) -> Option<LinkForm> {
    let id = int(item, "id")?;
    let kind = s(item, "kind").unwrap_or("");
    let here = format!("{PREFIX}{id}");
    let add = |to: &str, link: &str| {
        Act::new(find("link_add"), &[&id], false)
            .map(|a| a.with("kind", Some(link.to_owned())).with("to", Some(to.to_owned())).with("back", Some(here.clone())))
    };
    let (code, title, note, empty, rows): (&'static str, _, _, _, Vec<Row>) = match (code, kind) {
        ("before", "task") => {
            let linked: Vec<String> = links
                .map(|l| list(l, "out"))
                .unwrap_or(&[])
                .iter()
                .filter(|x| s(x, "kind") == Some("depends_on"))
                .filter_map(|x| get(x, "item").and_then(|i| int(i, "id")))
                .collect();
            let todos = web.api.get(b, "/todos".to_owned()).await.ok()?;
            let today = s(&todos, "today").and_then(|t| t.parse::<Date>().ok());
            let rows = list(&todos, "tasks")
                .iter()
                .filter_map(|t| {
                    let tid = int(t, "id")?;
                    let title = s(t, "title").unwrap_or("");
                    (tid != id && !linked.contains(&tid) && matches_q(title, q)).then(|| {
                        let mut r = Row::new(Kind::Task, title);
                        r.id = Some(tid.clone());
                        r.href = Some(format!("{PREFIX}{tid}"));
                        if let Some(d) = s(t, "day") {
                            // 날짜는 다른 줄처럼 오늘, 내일, 12월 30일 수요일 꼴로
                            let day = d.parse::<Date>().ok().zip(today).map(|(d, t)| words::day_label(d, t));
                            r.meta.push(day.unwrap_or_else(|| d.to_owned()));
                        }
                        if let Some(p) = s(t, "project").filter(|p| !p.is_empty()) {
                            r.meta.push(p.to_owned());
                        }
                        r.acts = add(&tid, "depends_on").into_iter().collect();
                        r
                    })
                })
                .collect();
            ("before", words::LINK_BEFORE_TITLE, Some(words::LINK_BEFORE_NOTE), words::EMPTY_LINK_BEFORE, rows)
        }
        ("with", "task" | "event") => {
            let linked: Vec<String> = list(item, "with").iter().filter_map(|w| int(w, "id")).collect();
            let got = web.api.get(b, "/projects?subkinds=person,place".to_owned()).await.ok()?;
            let mut rows = Vec::new();
            for (sub, word) in [("person", words::LINK_PERSON), ("place", words::LINK_PLACE)] {
                for p in list(&got, sub) {
                    let Some(pid) = int(p, "id") else { continue };
                    let name = s(p, "name").unwrap_or("");
                    if linked.contains(&pid) || !matches_q(name, q) {
                        continue;
                    }
                    let mut r = Row::new(if sub == "place" { Kind::Place } else { Kind::Person }, name);
                    r.id = Some(pid.clone());
                    r.meta.push(word.to_owned());
                    r.acts = add(&pid, "with").into_iter().collect();
                    rows.push(r);
                }
            }
            ("with", words::LINK_WITH_TITLE, None, words::EMPTY_LINK_WITH, rows)
        }
        _ => return None,
    };
    let more = rows.len().saturating_sub(LINK_TOP);
    Some(LinkForm {
        code,
        title,
        note,
        find: here.clone(),
        q: q.to_owned(),
        rows: rows.into_iter().take(LINK_TOP).collect(),
        more,
        empty,
        cancel: here,
    })
}

/// 영역 연결로 바로 붙은 별(번호, 이름, 큰 별 이름). 떼고 옮길 수 있는 것이다.
fn direct_stars(item: &Value) -> Vec<(String, String, Option<String>)> {
    let Some(Value::List(areas)) = get(item, "areas") else { return Vec::new() };
    areas
        .iter()
        .filter(|a| int(a, "link_id").is_some())
        .filter_map(|a| {
            let parent = get(a, "parent").and_then(|p| s(p, "name")).map(str::to_owned);
            Some((int(a, "id")?, s(a, "name")?.to_owned(), parent))
        })
        .collect()
}

/// 항목 화면의 별 고치기 양식. 고르기는 영역 연결로 붙은 별이고, 프로젝트로 붙은 별은 풀이에만 적는다.
fn stars_form(item: &Value, ask: &Ask, map: Option<&Value>) -> Option<FixForm> {
    let id = int(item, "id")?;
    let back = format!("{PREFIX}{id}");
    let act = Act::new(find("star_move"), &[&id], true)?.with("back", Some(back.clone()));
    let picks = direct_stars(item)
        .into_iter()
        .map(|(sid, name, parent)| Pick {
            name: "s",
            on: ask.picked.contains(&sid.as_str()),
            label: name,
            meta: parent.into_iter().collect(),
            value: sid,
        })
        .collect();
    let via: Vec<String> = match get(item, "areas") {
        Some(Value::List(l)) => l.iter().filter(|a| int(a, "link_id").is_none()).filter_map(|a| s(a, "name").map(str::to_owned)).collect(),
        _ => Vec::new(),
    };
    Some(FixForm {
        code: "item",
        act,
        picks_title: words::FIX_STARS,
        picks_note: None,
        picks_empty: words::FIX_STARS_EMPTY,
        picks,
        next: None,
        to: map.map(|m| crate::views::stars::targets(m, None)).unwrap_or_default(),
        to_on: ask.to.filter(|t| digits(t)).map(str::to_owned),
        hint: (!via.is_empty()).then(|| words::fix_via(&via)),
        cancel: back,
    })
}

/// 붙은 별(`/item` 의 areas). 큰 별 아래 별이면 그 큰 별 아래 주소다.
fn stars_of(item: &Value) -> Vec<(String, String)> {
    let Some(Value::List(areas)) = get(item, "areas") else { return Vec::new() };
    areas
        .iter()
        .filter_map(|a| {
            let name = s(a, "name").filter(|n| !n.is_empty())?;
            let parent = get(a, "parent").and_then(|p| s(p, "name"));
            Some((name.to_owned(), crate::views::stars::href(name, parent)))
        })
        .collect()
}

/// 저장 뒤와 거절 뒤의 알림. 별을 고쳤으면 뗀 수와 그 묶음을 되돌리는 단추(돌아올 곳은 이 화면)를 둔다.
/// 할 일을 끝내거나 그만둔 뒤에는 되돌리기를(`change`, 돌아올 곳은 이 화면), 휴지통으로 보낸 뒤에는 되살리기를 둔다.
fn toast(ask: &Ask, id: &str, title: &str, version: &str) -> Option<Toast> {
    if let Some(code) = ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    }
    let code = [
        "saved",
        "unchanged",
        "accepted",
        "rejected",
        "star_moved",
        "star_removed",
        "set_reverted",
        "set_partly",
        "lib_sent",
        "lib_resent",
        "lib_held",
        "lib_skipped",
        "done",
        "done_next",
        "dropped",
        "reverted",
        "reopened",
        "reopened_repeat",
        "trashed",
        "restored",
        "linked",
        "unlinked",
        "attached",
        "skipped",
        "unskipped",
        "detached",
        "uploaded",
        "version_restored",
        "note_made",
    ]
    .into_iter()
    .find(|c| Some(*c) == ask.did)?;
    let here = format!("{PREFIX}{id}");
    // 반복 일정의 한 회차: 그 날을 알림에 적고, 제외한 뒤에는 복원 단추를 둔다(돌아올 곳은 이 화면)
    if let ("skipped" | "unskipped" | "detached", Some(d)) = (code, ask.day.and_then(crate::events::day)) {
        let undo = (code == "skipped").then(|| Act::new(find("event_unskip"), &[id, &d.to_string()], false)).flatten();
        return Some(Toast { code, text: words::occ_did(code, d), warn: false, undo });
    }
    match code {
        // 일정 화면에 단 할 일: 이 화면의 제목은 일정이라 넣은 할 일의 제목을 쓰지 않는다
        "attached" => return Some(Toast { code, text: words::did(code, ""), warn: false, undo: None }),
        "done" | "done_next" | "dropped" => {
            let undo = ask
                .change
                .and_then(crate::views::now::change_id)
                .filter(|(i, _)| *i == id && code != "done_next")
                .and_then(|(i, v)| Act::new(find("revert_change"), &[&format!("{i}-{v}")], false))
                .map(|a| a.with("back", Some(here.clone())));
            // 지금 화면의 글(「지난 것으로 갔습니다」)은 이 화면에 맞지 않는다
            let text = match code {
                "done" => words::did("closed", title),
                "done_next" => words::did("closed_next", title),
                _ => words::did(code, title),
            };
            return Some(Toast { code, text, warn: false, undo });
        }
        "trashed" => {
            let undo = Act::new(find("item_restore"), &[id], false).map(|a| a.with("v", Some(version.to_owned())).with("back", Some(here)));
            return Some(Toast { code, text: words::did(code, title), warn: false, undo });
        }
        _ => {}
    }
    if code == "star_moved" || code == "star_removed" {
        let n = ask.moved.filter(|n| digits(n)).and_then(|n| n.parse().ok()).unwrap_or(0);
        let undo = crate::views::stars::undo_set(ask.set, &format!("{PREFIX}{id}"));
        return Some(Toast { code, text: words::fix_item_done(code == "star_moved", n), warn: false, undo });
    }
    Some(Toast { code, text: words::did(code, title), warn: false, undo: None })
}

/// 주소로 받는 까닭 코드(정해 둔 것만 보인다).
pub const SAY_CODES: &[&str] = &[
    "version_conflict",
    "not_found",
    "not_task",
    "not_open",
    "not_closed",
    "not_trashable",
    "in_trash",
    "not_in_trash",
    "not_latest",
    "cannot_revert",
    "repeat_no_undo",
    "link_cycle",
    "invalid_link",
    "link_self",
    "not_linkable",
    "link_gone",
    "not_event",
    "not_repeat",
    "not_occurrence",
    "not_skipped",
    "too_many_skips",
    "empty_text",
    "empty_title",
    "too_long",
    "bad_day",
    "key_reused",
    "bad_form",
    "proposal_closed",
    "proposal_stale",
    "text_moved",
    "nothing_chosen",
    "no_target",
    "nothing_to_fix",
    "same_star",
    "star_not_live",
    "bad_pick",
    "not_owner",
    "set_reverted",
    "set_too_old",
    "own_only",
    "body_seam",
    "file_none",
    "file_big",
    "file_name",
];
/// 여백에 싣는 제안 수.
pub const MARGIN_TOP: usize = 20;

pub async fn load(web: &Web, who: &Caller, id: &str, ask: &Ask<'_>, draft: Option<&Draft>) -> Doc {
    let b = bearer(who, || web.cfg.owner_token());
    let you = You::of(who);
    // 별 고치기 양식은 옮길 별(지도)도 읽는다. 못 읽으면 떼기만 남는다
    let fixing = ask.stars && you.can_write() && you.can(find("star_move"));
    let map = async {
        if fixing {
            web.api.get(b.clone(), format!("/stars?day={}", web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date())).await.ok()
        } else {
            None
        }
    };
    let (got, open, links, map) = tokio::join!(
        web.api.get(b.clone(), format!("/item?id={id}")),
        web.api.get(b.clone(), format!("/proposals?item={id}&limit={MARGIN_TOP}")),
        web.api.get(b.clone(), format!("/links?id={id}")),
        map,
    );
    let item = match got {
        Ok(v) => v,
        Err(ApiFail::Refused(404, _)) => return Doc::fail(404, "not_found", None),
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    // 긴 본문은 뒤 쪽을 더 읽는다(다섯 쪽까지는 이어 붙인 전부를 보이고 고친다)
    let read = match reading(web, b.clone(), id, &item, part_of(ask.part)).await {
        Ok(r) => Some(r),
        Err(ApiFail::Refused(404, _)) => return Doc::fail(404, "not_found", None),
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    // 앞일·뒷일과 본문 링크가 갈 곳도 곁가지라 못 읽으면 그 줄만 빠진다(링크는 누르면 찾는다)
    let occ = match occ_of(&item, ask.on) {
        Some(d) if occurs(web, b.clone(), id, d).await => Some(d),
        _ => None,
    };
    let mut it = view(web, &you, &item, ask, draft, links.as_ref().ok(), read, occ);
    if fixing && it.edit.as_ref().is_none_or(|e| !e.open) {
        it.stars_form = stars_form(&item, ask, map.as_ref()).map(Box::new);
    }
    let uploading = it.upload.as_ref().is_some_and(|u| u.form.is_some());
    // 잇기 양식(?link=before|with). 고를 것을 못 읽으면 양식 없이 항목만 보인다
    if let Some(code) = ask.link.filter(|_| you.can_write() && you.can(find("link_add")))
        && it.edit.as_ref().is_none_or(|e| !e.open)
        && it.stars_form.is_none()
        && !uploading
    {
        it.link_form = link_form(web, b.clone(), &item, links.as_ref().ok(), code, ask.q.unwrap_or("")).await.map(Box::new);
    }
    // 여백은 곁가지라 제안 목록을 못 읽어도 항목은 보인다(고칠 때 여백은 접는다)
    if let Ok(list) = &open
        && it.edit.as_ref().is_none_or(|e| !e.open)
        && it.stars_form.is_none()
        && it.link_form.is_none()
        && !uploading
    {
        let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
        it.margin = crate::views::proposal::rows(web, list, today, Some(&format!("{PREFIX}{id}"))).0;
    }
    // 리베레토 칸도 곁가지라 못 읽으면 빠진다(고칠 때는 접는다)
    if it.edit.as_ref().is_none_or(|e| !e.open) && it.stars_form.is_none() && it.link_form.is_none() && !uploading {
        it.send = crate::views::libretto::side(web, who, &item, ask.fresh).await;
    }
    let wide = !it.margin.is_empty();
    let mut d = Doc::page(format!("{PREFIX}{id}"), format!("{} | {}", it.title, words::ITEM_TITLE), tab_of(&item), you);
    d.wide = wide;
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = toast(ask, id, &it.title, &it.version);
    d.blocks.push(Block::Item(Box::new(it)));
    d
}

/// 반복 일정 `id` 의 회차가 그 날 시작하는가. API 의 그 하루(`/period`)에 그 일정이 그 날을 회차 첫날로 한 줄이 있어야 한다.
/// 제외한 날, 규칙 밖의 날, 끝난 뒤의 날은 줄이 없다. 못 읽으면 아니라고 본다.
pub async fn occurs(web: &Web, b: Option<String>, id: &str, d: Date) -> bool {
    let Ok(v) = web.api.get(b, format!("/period?from={d}&to={d}")).await else { return false };
    list(&v, "events").iter().any(|e| int(e, "id").as_deref() == Some(id) && date_of(e, "day") == Some(d) && get(e, "repeat").is_some())
}

/// 본문의 없는 링크(`a.wnew`)를 누른 곳(`/open?name=`). 옛 화면(`screen::open_name`)과 같은 규칙(DB `core.name_find` exact)으로
/// 찾아 하나면 그 항목(프로젝트는 옛 화면, 옛 화면 주소가 없으면 찾기), 여럿이면 찾기로 보낸다. 없으면 옛 화면처럼 그 이름(폴더
/// 경로면 마지막 조각)을 제목으로 둔 새 노트 양식을 연다(노트를 만들 수 없는 사람과 봇은 그 이름으로 찾는다).
/// 갈 곳 주소를 준다. 이름이 비었거나 길면 `Err(404)`.
pub async fn open(web: &Web, who: &Caller, name: &str) -> Result<String, ApiFail> {
    let name = engram_core::py::strip(name);
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(ApiFail::Refused(404, String::new()));
    }
    let found = web.api.get(bearer(who, || web.cfg.owner_token()), format!("/names?q={}&exact=1&limit=5", quote_plus(name))).await?;
    let rows = match &found {
        Value::List(l) => l.as_slice(),
        _ => return Err(ApiFail::Broken),
    };
    let key = engram_mdhtml::wiki_key(name);
    let look = |q: &str| format!("{}?q={}", crate::views::find::PATH, quote_plus(q));
    Ok(match rows {
        [one] => match (int(one, "id"), s(one, "kind")) {
            (Some(id), Some("project")) => old_base(web).map_or_else(|| look(&key), |o| format!("{o}/project/{id}")),
            (Some(id), _) => format!("{PREFIX}{id}"),
            _ => return Err(ApiFail::Broken),
        },
        [] => {
            let leaf = engram_mdhtml::wiki_leaf(&key).unwrap_or(key);
            let you = You::of(who);
            if you.can_write() && you.can(find("note_new")) { crate::views::notes::new_href(&leaf) } else { look(&leaf) }
        }
        _ => look(&key),
    })
}

/// 지금 선과 찾기의 줄 제목을 이 화면으로 잇는다(항목인 줄만: 할 일, 노트, 작업일지, 일정).
pub fn link_rows(d: &mut Doc) {
    link_blocks(&mut d.blocks);
}

/// 줄에 항목 화면 주소를 단다. 지금 화면과 찾기, 넓은 화면 곁의 지금 선이 쓴다.
pub fn link_blocks(blocks: &mut [Block]) {
    for b in blocks {
        let Block::Section(sec) = b else { continue };
        for g in &mut sec.groups {
            for r in &mut g.rows {
                if r.href.is_none()
                    && matches!(r.kind, Kind::Task | Kind::TaskDone | Kind::Note | Kind::Log | Kind::Event)
                    && let Some(i) = r.id.as_deref().filter(|i| digits(i))
                {
                    r.href = Some(format!("{PREFIX}{i}"));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_come_only_from_digits() {
        assert_eq!(id_of("/items/7"), Some("7"));
        assert_eq!(id_of("/items/7.md"), Some("7"));
        assert_eq!(id_of("/items/7.json"), Some("7"));
        assert_eq!(id_of("/items/7x"), None);
        assert_eq!(id_of("/items/"), None);
        assert_eq!(id_of("/items/../now"), None);
    }

    #[test]
    fn inner_links_stay_here_or_go_to_the_old_screen() {
        let html = "<p><a href=\"/file/3\">보고서</a> <a href=\"https://a.example\" rel=\"noopener noreferrer\">밖</a></p>\
                    <p class=\"cover\"><img src=\"/img/4\" alt=\"\" loading=\"lazy\"></p><p><a href=\"#절\">절</a> \
                    <a href=\"/item/7\">일곱</a> <a href=\"/item/7#절 하나\">절</a> <a href=\"/project/9\">일</a> \
                    <a class=\"wnew\" href=\"/open?name=%EC%97%86%EC%9D%8C\">없음</a> <a href=\"/notes\">노트</a></p>";
        let got = fix_links(html, Some("https://old.example:8769"));
        // 그림과 파일, 없는 링크는 이 화면이 받는다
        assert!(got.contains("<a href=\"/file/3\">보고서</a>"), "{got}");
        assert!(got.contains("<img src=\"/img/4\" alt=\"\" loading=\"lazy\">"), "{got}");
        assert!(got.contains("<a class=\"wnew\" href=\"/open?name=%EC%97%86%EC%9D%8C\">없음</a>"), "{got}");
        // 항목은 이 화면의 항목 화면으로(절 주소는 그대로)
        assert!(got.contains("<a href=\"/items/7\">일곱</a>") && got.contains("<a href=\"/items/7#절 하나\">절</a>"), "{got}");
        // 이 화면에 없는 곳은 옛 화면으로, 바깥 주소와 같은 글 안 주소는 그대로
        assert!(got.contains("<a href=\"https://old.example:8769/project/9\">일</a>"), "{got}");
        assert!(got.contains("<a href=\"https://old.example:8769/notes\">노트</a>"), "{got}");
        assert!(got.contains("<a href=\"https://a.example\" rel=\"noopener noreferrer\">밖</a>"), "{got}");
        assert!(got.contains("<a href=\"#절\">절</a>"), "{got}");
        // 옛 화면 주소가 없으면 그곳으로 가던 링크만 글자가 된다
        let bare = fix_links(html, None);
        assert!(bare.contains("<a>일</a>") && bare.contains("<a>노트</a>"), "{bare}");
        assert!(bare.contains("href=\"/items/7\"") && bare.contains("href=\"/file/3\"") && bare.contains("<img src=\"/img/4\""), "{bare}");
        // 숫자가 아닌 번호와 두 겹 빗금(다른 사이트)은 이 화면 주소가 아니다
        assert_eq!(here_href("item/7x"), None);
        assert_eq!(here_href("img/x"), None);
        assert_eq!(here_href("file/"), None);
        assert!(fix_links("<a href=\"//evil.example/x\">x</a>", None).contains("href=\"//evil.example/x\""));
    }

    fn links(json: &str) -> Value {
        engram_core::json::loads(json).unwrap()
    }

    #[test]
    fn wiki_names_follow_the_old_screen_rules() {
        let l = links(
            r#"{"out": [
                {"kind": "references", "item": {"id": 7, "kind": "note", "title": "아침", "aliases": ["새벽", "폴더/아침"], "status": "open"}},
                {"kind": "references", "item": {"id": 8, "kind": "note", "title": "취소", "status": "cancelled"}},
                {"kind": "references", "item": {"id": 9, "kind": "project", "title": "아침"}},
                {"kind": "references", "item": {"id": 10, "kind": "project", "title": "일"}},
                {"kind": "references", "item": {"id": 11, "kind": "note", "title": "둘"}}
            ], "in": [
                {"kind": "references", "item": {"id": 12, "kind": "note", "title": "둘"}},
                {"kind": "references", "item": {"id": 7, "kind": "note", "title": "아침"}}
            ]}"#,
        );
        let w = wiki_targets(Some(&l));
        // 노트 하나와 프로젝트가 같은 이름이면 노트로, 별칭도 같은 곳으로
        assert_eq!(w.get("아침").map(String::as_str), Some("/item/7"));
        assert_eq!(w.get("새벽").map(String::as_str), Some("/item/7"));
        assert_eq!(w.get("폴더/아침").map(String::as_str), Some("/item/7"));
        assert_eq!(w.get("일").map(String::as_str), Some("/project/10"));
        // 취소한 것과 같은 이름의 노트 둘은 잇지 않는다(누르면 찾는다)
        assert!(!w.contains_key("취소") && !w.contains_key("둘"), "{w:?}");
        assert!(wiki_targets(None).is_empty());
    }

    #[test]
    fn body_links_and_pictures_are_drawn_for_this_screen() {
        let l = links(
            r#"{"out": [{"kind": "references", "item": {"id": 7, "kind": "note", "title": "아침", "aliases": ["새벽"]}}], "in": []}"#,
        );
        let read = Reading {
            body: "# 제목\n\n[[아침]] [[새벽|그때]] [[폴더/아침]] [[없음]]\n\n![](/img/3)\n\n[보고서](/file/4)\n".to_owned(),
            ..Reading::default()
        };
        let html = body_html(&read, "제목", Some(&l), None);
        assert!(!html.contains(">제목</h"), "제목 줄은 한 번만: {html}");
        assert!(html.contains("<a href=\"/items/7\">아침</a>"), "{html}");
        assert!(html.contains("<a href=\"/items/7\">그때</a>"), "{html}");
        assert!(html.contains("<a href=\"/items/7\">아침</a>"), "폴더 경로도 이름으로: {html}");
        assert!(html.contains("class=\"wnew\" href=\"/open?name="), "{html}");
        assert!(html.contains("<img src=\"/img/3\""), "{html}");
        assert!(html.contains("<a href=\"/file/4\">보고서</a>"), "{html}");
        // 쪽 2 는 제목 줄을 빼지 않는다
        let p2 = Reading { body: "# 제목\n글".to_owned(), page: Some((2, 7)), seam_fail: false };
        assert!(body_html(&p2, "제목", None, None).contains(">제목</h"));
        assert_eq!(part_of(Some("3")), 3);
        assert_eq!(part_of(Some("x")), 1);
        assert_eq!(part_of(None), 1);
    }

    #[test]
    fn title_line_is_not_drawn_twice() {
        assert_eq!(without_title_line("# 아침\n\n글", "아침"), "글");
        assert_eq!(without_title_line("# 아침", "아침"), "");
        assert_eq!(without_title_line("# 저녁\n글", "아침"), "# 저녁\n글", "제목과 다르면 그대로");
        assert_eq!(without_title_line("## 아침\n글", "아침"), "## 아침\n글");
        assert_eq!(without_title_line("글", "글"), "글");
    }

    #[test]
    fn long_bodies_are_not_edited_here() {
        let short = engram_core::json::loads(r#"{"body": "짧다", "body_parts": 1}"#).unwrap();
        let paged = engram_core::json::loads(r#"{"body": "앞쪽", "body_parts": 2}"#).unwrap();
        assert!(body_whole(&short));
        assert!(!body_whole(&paged));
    }
}
