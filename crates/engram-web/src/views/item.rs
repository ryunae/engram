//! 항목 하나(`/items/{id}`). 지금 선과 찾기의 제목을 누르면 온다. API `GET /item` 과 곁가지로 열린 제안(`GET /proposals`),
//! 연결(`GET /links`, 할 일의 앞일·뒷일)을 함께 부른다. 곁가지는 못 읽으면 그 칸만 빠진다.
//!
//! - 할 일·일정은 「자세히」(화면 14) 칸에 날짜, 시각, 반복, 프로젝트, 담당, 사람과 장소, 앞일·뒷일을 보인다. 고치기는
//!   끝 시각, 끝 날, 반복(글), 프로젝트(이름)까지 받는다. 담당은 보기만 한다(API 는 자기 자신에게만 맡기거나 뗀다).
//! - 노트는 본문을 `engram-mdhtml` 로 그린다. 위키 링크(`[[이름]]`)는 이 화면에 이름 찾기가 없어 글자로만 보이고,
//!   그 밖의 안쪽 주소(`/file/…`)는 옛 화면으로, 그림은 옛 화면의 그림을 여는 링크로 바꾼다(이 화면은 다른 곳의 그림을 싣지 않는다).
//! - 고치기는 `?edit=1` 로 글자 칸을 연다(스크립트 없이 된다). 저장은 동작 표의 `edit`(`POST /items/{id}`).
//! - 본문이 한 쪽(8000자)을 넘으면 API 가 앞쪽만 준다. 그런 본문은 앞부분만 보이고 이 화면에서 고치지 않는다(옛 화면).
//! - 봇은 노트와 작업일지의 본문을 고치지 않는다(동작 표 `bot_limit`). 제목, 날짜, 틀 칸은 고친다.

use engram_core::json::Value;
use jiff::civil::Date;

use crate::Web;
use crate::actions::find;
use crate::api::bearer;
use crate::doc::{Act, Block, Doc, Edit, FixForm, ItemView, Kind, Pick, PlanLine, Tab, Toast, Who, You};
use crate::guard::Caller;
use crate::words;

pub const PREFIX: &str = "/items/";
/// 이 화면에서 고칠 수 있는 본문 길이. API 가 한 번에 주는 한 쪽과 같다(넘으면 앞쪽만 온다).
pub const BODY_EDIT_MAX: usize = 8000;
/// 제목 길이 한도.
pub const TITLE_MAX: usize = 300;
/// 틀 칸 값 길이 한도(하루 기록 `POST /daily` 와 같다).
pub const FIELD_MAX: usize = 200;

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

/// 노트와 작업일지. 봇이 본문을 고치지 못하는 종류다.
pub fn note_like(item: &Value) -> bool {
    matches!(s(item, "kind"), Some("note" | "log"))
}

/// 본문을 이 화면에서 고칠 수 있는가(한 쪽 안).
pub fn body_whole(item: &Value) -> bool {
    let parts = int(item, "body_parts").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1);
    parts <= 1 && s(item, "body").unwrap_or("").chars().count() <= BODY_EDIT_MAX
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

/// 그린 본문의 안쪽 주소를 고친다. 이 화면에는 옛 화면의 `/file/…`, `/img/…`, `/item/…` 이 없다.
/// 링크는 옛 화면 주소를 앞에 붙이고, 그림은 그 그림을 여는 링크로 바꾼다(그림은 이 화면의 출처에서만 싣는다).
/// 본문 첫 줄이 제목과 같은 `# 제목` 이면 그린 본문에서 뺀다(머리에 제목이 이미 있다). 고치기 칸에는 그대로 둔다.
pub fn without_title_line<'a>(body: &'a str, title: &str) -> &'a str {
    let (first, rest) = body.split_once('\n').unwrap_or((body, ""));
    match first.trim_end().strip_prefix("# ") {
        Some(t) if t.trim() == title.trim() => rest.trim_start_matches('\n'),
        _ => body,
    }
}

/// 옛 화면 주소가 없으면 링크를 글자로 둔다.
pub fn fix_links(html: &str, old: Option<&str>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let end = tail.find('>').map_or(tail.len(), |e| e + 1);
        let tag = &tail[..end];
        if let Some(src) = tag.strip_prefix("<img src=\"/").and_then(|t| t.split('"').next()) {
            match old {
                Some(o) => out.push_str(&format!("<a href=\"{o}/{src}\">{}</a>", words::ITEM_PICTURE)),
                None => out.push_str(words::ITEM_PICTURE),
            }
        } else if let Some(href) = tag.strip_prefix("<a href=\"/").and_then(|t| t.split('"').next()) {
            match old {
                Some(o) => out.push_str(&tag.replacen(&format!("href=\"/{href}\""), &format!("href=\"{o}/{href}\""), 1)),
                None => out.push_str("<a>"),
            }
        } else {
            out.push_str(tag);
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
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

/// 할 일·일정 자세히(화면 14). 노트와 작업일지에는 없다. `links` 는 `GET /links` 의 답(앞일·뒷일)이다.
pub fn plan(item: &Value, links: Option<&Value>, today: Date) -> Vec<PlanLine> {
    let kind = s(item, "kind").unwrap_or("");
    if !matches!(kind, "task" | "event") {
        return Vec::new();
    }
    let line = |key, label, value: String| PlanLine { key, label, value, links: Vec::new() };
    let mut out = Vec::new();
    if kind == "task" {
        let st = match s(item, "status") {
            Some("blocked") => words::BLOCKED,
            Some("done") => words::STATUS_DONE,
            Some("cancelled") => words::ITEM_DROPPED,
            _ => words::STATUS_TODO,
        };
        out.push(line("status", words::PLAN_STATUS, st.to_owned()));
    }
    if let Some(d) = date_of(item, "day") {
        let mut v = words::day_label(d, today);
        if let Some(e) = date_of(item, "end_day").filter(|e| *e > d) {
            v = format!("{v} - {}", words::day_label(e, today));
        }
        out.push(line("day", words::PLAN_DAY, v));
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
    if let Some(p) = s(item, "project").filter(|p| !p.is_empty()) {
        out.push(line("project", words::PLAN_PROJECT, p.to_owned()));
    }
    if let Some(a) = s(item, "assignee").filter(|a| !a.is_empty()) {
        out.push(line("assignee", words::PLAN_ASSIGNEE, a.to_owned()));
    }
    let with: Vec<&str> = list(item, "with").iter().filter_map(|w| s(w, "name")).collect();
    if !with.is_empty() {
        out.push(line("with", words::PLAN_WITH, with.join(", ")));
    }
    // 앞일: 이 일이 기다리는 일(depends_on 나가는 연결), 뒷일: 이 일을 기다리는 일(들어오는 연결)
    for (dir, key, label) in [("out", "before", words::PLAN_BEFORE), ("in", "after", words::PLAN_AFTER)] {
        let rows: Vec<(String, String, bool)> = links
            .map(|l| list(l, dir))
            .unwrap_or(&[])
            .iter()
            .filter(|x| s(x, "kind") == Some("depends_on"))
            .filter_map(|x| {
                let it = get(x, "item")?;
                let id = int(it, "id")?;
                Some((
                    s(it, "title").unwrap_or("").to_owned(),
                    format!("{PREFIX}{id}"),
                    matches!(s(it, "status"), Some("done" | "cancelled")),
                ))
            })
            .collect();
        if !rows.is_empty() {
            out.push(PlanLine { key, label, value: String::new(), links: rows });
        }
    }
    out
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
}

fn old_base(web: &Web) -> Option<String> {
    web.cfg.old_url.as_ref().map(|u| u.trim_end_matches('/').to_owned())
}

/// 항목 화면. `draft` 가 있으면 고치는 양식을 그 글로 연다. `links` 는 할 일·일정의 앞일·뒷일을 읽은 것이다.
pub fn view(web: &Web, you: &You, item: &Value, ask: &Ask, draft: Option<&Draft>, links: Option<&Value>) -> ItemView {
    let id = int(item, "id").unwrap_or_default();
    let version = int(item, "version").unwrap_or_default();
    let kind = kind_of(item);
    let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
    let plan = plan(item, links, today);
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
    let body = s(item, "body").unwrap_or("").to_owned();
    let whole = body_whole(item);
    let old = old_base(web);
    let shown = without_title_line(&body, s(item, "title").unwrap_or(""));
    let body_html = if shown.trim().is_empty() {
        String::new()
    } else {
        fix_links(&engram_mdhtml::render(shown, None, false, false, ""), old.as_deref())
    };
    let fields = text_fields(item);
    let bot = you.code == "bot";
    let edit = you.can_write().then(|| {
        let event = kind == Kind::Event;
        let dated = matches!(kind, Kind::Task | Kind::TaskDone | Kind::Event);
        let body_off = if !whole {
            Some("body_long")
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
            body: body_off.is_none().then(|| d.body.unwrap_or_else(|| body.clone())),
            day: dated.then(|| d.day.unwrap_or_else(|| now("day"))),
            start: event.then(|| d.start.unwrap_or_else(|| s(item, "starts_at").map(hm).unwrap_or("").to_owned())),
            end: event.then(|| d.end.unwrap_or_else(|| s(item, "ends_at").map(hm).unwrap_or("").to_owned())),
            end_day: event.then(|| d.end_day.unwrap_or_else(|| now("end_day"))),
            repeat: dated.then(|| d.repeat.unwrap_or_else(|| repeat_text(item))),
            project: dated.then(|| d.project.unwrap_or_else(|| now("project"))),
            fields: field_vals,
            body_off,
        }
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
        body,
        body_html,
        fields,
        plan,
        long: !whole,
        old_href: old.map(|o| format!("{o}/item/{id}")),
        stars_fix: (you.can_write()
            && you.can(find("star_move"))
            && !ask.stars
            && !edit.as_ref().is_some_and(|e| e.open)
            && !direct_stars(item).is_empty())
        .then(|| format!("{PREFIX}{id}?stars=1")),
        stars_form: None,
        edit,
        margin: Vec::new(),
        stars: stars_of(item),
        send: None,
    }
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
        picks_note: Some(words::FIX_STARS_NOTE),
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
fn toast(ask: &Ask, id: &str, title: &str) -> Option<Toast> {
    if let Some(code) = ask.say.and_then(|c| SAY_CODES.iter().find(|x| **x == c)) {
        return Some(Toast { code, text: words::reason(code).to_owned(), warn: true, undo: None });
    }
    let code = ["saved", "unchanged", "accepted", "rejected", "star_moved", "star_removed", "set_reverted", "set_partly", "lib_sent"]
        .into_iter()
        .find(|c| Some(*c) == ask.did)?;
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
        Err(crate::api::ApiFail::Refused(404, _)) => return Doc::fail(404, "not_found", None),
        Err(e) => {
            let (code, why) = e.status();
            return Doc::fail(code, why, None);
        }
    };
    // 앞일·뒷일도 곁가지라 못 읽으면 그 줄만 빠진다
    let mut it = view(web, &you, &item, ask, draft, links.as_ref().ok());
    if fixing && it.edit.as_ref().is_none_or(|e| !e.open) {
        it.stars_form = stars_form(&item, ask, map.as_ref()).map(Box::new);
    }
    // 여백은 곁가지라 제안 목록을 못 읽어도 항목은 보인다(고칠 때 여백은 접는다)
    if let Ok(list) = &open
        && it.edit.as_ref().is_none_or(|e| !e.open)
        && it.stars_form.is_none()
    {
        let today = web.clock.now().to_zoned_datetime(web.cfg.tz.clone()).date();
        it.margin = crate::views::proposal::rows(web, list, today, Some(&format!("{PREFIX}{id}"))).0;
    }
    // 리베레토 칸도 곁가지라 못 읽으면 빠진다(고칠 때는 접는다)
    if it.edit.as_ref().is_none_or(|e| !e.open) && it.stars_form.is_none() {
        it.send = crate::views::libretto::side(web, who, &item).await;
    }
    let wide = !it.margin.is_empty();
    let mut d = Doc::page(format!("{PREFIX}{id}"), format!("{} | {}", it.title, words::ITEM_TITLE), Tab::Now, you);
    d.wide = wide;
    d.capture_key = Some(engram_cli::ids::uuid4().replace('-', ""));
    d.toast = toast(ask, id, &it.title);
    d.blocks.push(Block::Item(Box::new(it)));
    d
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
    fn inner_links_go_to_the_old_screen() {
        let html = "<p><a href=\"/file/3\">보고서</a> <a href=\"https://a.example\" rel=\"noopener noreferrer\">밖</a></p>\
                    <p class=\"cover\"><img src=\"/img/4\"></p><p><a href=\"#절\">절</a></p>";
        let got = fix_links(html, Some("https://old.example:8769"));
        assert!(got.contains("<a href=\"https://old.example:8769/file/3\">보고서</a>"), "{got}");
        assert!(got.contains("<a href=\"https://a.example\" rel=\"noopener noreferrer\">밖</a>"), "{got}");
        assert!(got.contains(&format!("<a href=\"https://old.example:8769/img/4\">{}</a>", words::ITEM_PICTURE)), "{got}");
        assert!(got.contains("<a href=\"#절\">절</a>"), "{got}");
        assert!(!got.contains("<img"), "{got}");
        let bare = fix_links(html, None);
        assert!(!bare.contains("href=\"/") && !bare.contains("<img"), "{bare}");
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
