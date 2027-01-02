//! 「봇이 한 일」의 줄. CLI 줄(`cli::change_line`)은 봇이 읽는 글이라 그대로 두고, 이 화면만 칸으로 나눠 그린다.
//! 한 줄은 시각, 한 일, 제목, 딱지, 번호 차례다. 원문은 그 원문에서 나온 줄에 합치고, 담당만 바뀐 줄은 접어 둔다.

use std::collections::{HashMap, HashSet};

use super::*;

/// 한 일. 칸 이름(CSS)과 보이는 글자.
/// 주인이 아직 수락하지 않은 기억에 붙는 태그.
const CHECK_TAG: &str = "확인필요";
const NEW: (&str, &str) = ("f-new", "생성");
const NEW_NOTE: (&str, &str) = ("f-new f-note", "생성");
const DONE: (&str, &str) = ("f-done", "완료");
const LINKED: (&str, &str) = ("f-link", "PR 연결");
const EDIT: (&str, &str) = ("f-edit", "수정");
const START: (&str, &str) = ("f-flow", "시작");
const DROP: (&str, &str) = ("f-flow", "놓음");
const RAW: (&str, &str) = ("f-raw", "원문");
const GONE: (&str, &str) = ("f-del", "삭제");
const RUN: (&str, &str) = ("f-run", "실행");

const SAME_HEAD: usize = 30; // 두 글의 앞 이만큼이 같으면 같은 글로 본다
const PROP_MAX: usize = 60;

struct Line {
    day: String,
    time: String,
    act: (&'static str, &'static str),
    what: String,
    meta: Vec<String>,
    refs: String,
    subs: Vec<(&'static str, String)>,
}

fn prop(text: &str) -> String {
    format!(r#"<span class="prop">{}</span>"#, e(text))
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("")
}

/// 본문 한 줄의 미리보기 글. 표기를 떼되 `[[#번호]]` 는 남긴다(`linked` 가 항목 링크로 바꾼다).
fn plain_head(line: &str) -> String {
    let (mut out, mut at, mut from) = (String::new(), 0, 0);
    while let Some(i) = line[from..].find("[[#").map(|i| from + i) {
        let tail = &line[i + 3..];
        let n = tail.bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 && tail[n..].starts_with("]]") {
            out += &mdhtml::wiki_plain(&line[at..i]);
            out += &line[i..i + n + 5];
            at = i + n + 5;
        }
        from = i + 3;
        from = from.max(at);
    }
    mdhtml::plain_line(&(out + &mdhtml::wiki_plain(&line[at..])))
}

/// 잘린 글(`…`)과 온전한 글이 같은 글인지. 봇 노트의 제목은 본문 앞을 자른 것이라 이렇게 견준다.
fn same_text(a: &str, b: &str) -> bool {
    let head = |s: &str| slice(first_line(s).trim().trim_end_matches("...").trim_end_matches('\u{2026}').trim_end(), 0, SAME_HEAD);
    let (a, b) = (head(a), head(b));
    !a.is_empty() && !b.is_empty() && (a.starts_with(&b) || b.starts_with(&a))
}

/// `d[k]` 가 잘렸으면 `…` 을 붙인다. 없거나 글이 아니면 빈 글이다.
fn cut_text(d: &Value, k: &str) -> R<String> {
    let v = get(d, k)?;
    let Value::Str(s) = v else { return Ok(String::new()) };
    Ok(if truthy(get(d, &format!("{k}_cut"))?) { format!("{s}...") } else { s.clone() })
}

/// 주소 하나를 짧은 이름으로. 풀 리퀘스트면 `PR #번호`, 아니면 호스트다.
pub(super) fn url_name(url: &str) -> String {
    if let Some((_, n)) = url.rsplit_once("/pull/") {
        let n: String = n.chars().take_while(char::is_ascii_digit).collect();
        if !n.is_empty() {
            return format!("PR #{n}");
        }
    }
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest).to_owned()
}

fn url_end(s: &str) -> usize {
    let end = s.find(|c: char| !c.is_ascii_graphic() || matches!(c, ',' | ')' | ']' | '}' | '\'' | '"' | '<' | '>')).unwrap_or(s.len());
    end - s[..end].chars().rev().take_while(|c| matches!(c, '.' | ':' | ';')).count()
}

/// 글 안의 주소와 `[[#번호]]` 를 링크로 바꾼다. 나머지는 그대로 이스케이프한다.
fn linked(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    loop {
        let url = ["https://", "http://"].iter().filter_map(|p| rest.find(p)).min();
        let item = rest.find("[[#");
        match (url, item) {
            (Some(u), i) if i.is_none_or(|i| u < i) => {
                let end = u + url_end(&rest[u..]);
                let link = &rest[u..end];
                out += &e(&rest[..u]);
                out += &format!(r#"<a href="{}" rel="noreferrer">{}</a>"#, e(link), e(&url_name(link)));
                rest = &rest[end..];
            }
            (_, Some(i)) => {
                let tail = &rest[i + 3..];
                let n: String = tail.chars().take_while(char::is_ascii_digit).collect();
                if !n.is_empty() && tail[n.len()..].starts_with("]]") {
                    out += &e(&rest[..i]);
                    out += &format!(r##"<a href="/item/{n}">#{n}</a>"##);
                    rest = &tail[n.len() + 2..];
                } else {
                    out += &e(&rest[..i + 3]);
                    rest = tail;
                }
            }
            _ => return out + &e(rest),
        }
    }
}

fn dict(v: &Value) -> Option<&IndexMap<String, Value>> {
    if let Value::Dict(m) = v { Some(m) } else { None }
}

fn is_event(c: &Value) -> R<bool> {
    Ok(is(get(c, "type")?, "event"))
}

fn changes_of(c: &Value) -> R<Option<&IndexMap<String, Value>>> {
    Ok(dict(get(c, "changes")?))
}

fn created(c: &Value) -> R<bool> {
    Ok(str_of(get(c, "version")?) == "1" && changes_of(c)?.is_some_and(|m| m.contains_key("title")))
}

/// props 에서 바로 앞 기록과 달라진 칸만. 앞 기록이 목록에 없으면 전부다.
fn new_props<'a>(c: &'a Value, older: &[Value]) -> R<Vec<(&'a String, &'a Value)>> {
    let Some(now) = changes_of(c)?.and_then(|m| m.get("props")).and_then(dict) else { return Ok(vec![]) };
    let id = get(c, "item_id")?;
    let mut before = None;
    for o in older {
        if is_event(o)?
            && same(get(o, "item_id")?, id)
            && let Some(p) = changes_of(o)?.and_then(|m| m.get("props")).and_then(dict)
        {
            before = Some(p);
            break;
        }
    }
    Ok(now
        .iter()
        .filter(|(k, v)| !cli::SNAPSHOT_PROPS.contains(&k.as_str()) && !before.is_some_and(|b| b.get(*k).is_some_and(|o| same(o, v))))
        .collect())
}

fn prop_html(k: &str, v: &Value, actor: &Value, title: &str) -> Option<String> {
    let text = match v {
        Value::Str(s) => s.clone(),
        v => str_of(v),
    };
    Some(match k {
        "pr" if text.starts_with("https://") || text.starts_with("http://") => {
            format!(r#"<a class="prop" href="{}" rel="noreferrer">{}</a>"#, e(&text), e(&url_name(&text)))
        }
        // 결과 주소(PR 이 아닌 문서, 시안)도 PR 처럼 짧은 이름의 링크다(`result https://...` 글 칩이던 것)
        "result" if text.starts_with("https://") || text.starts_with("http://") => {
            format!(r#"<a class="prop" href="{}" rel="noreferrer">결과 {}</a>"#, e(&text), e(&url_name(&text)))
        }
        "repo" => prop(text.rsplit('/').next().unwrap_or(&text)),
        "branch" => format!(r#"<span class="prop mono">{}</span>"#, e(&text)),
        "for" if is(actor, &text) => return None,
        "ref" if title.contains(&text) => return None,
        "ref" => prop(&text),
        // 막힌 종류는 작업판 칩과 같은 낱말로만 적는다
        "kind" if matches!(text.as_str(), "decision" | "hold") => prop(if text == "hold" { "보류" } else { "결정 대기" }),
        k => {
            let k = prop_name(k);
            let shown = if chars(&text) > PROP_MAX { format!("{}...", slice(&text, 0, PROP_MAX)) } else { text };
            prop(&format!("{k} {shown}"))
        }
    })
}

/// 봇이 영문 이름으로 넣는 작업 칸을 화면에서 부르는 이름. 모르는 칸은 그대로 둔다.
fn prop_name(k: &str) -> &str {
    match k {
        "blocked_on" => "막힌 이유",
        "evidence" => "근거",
        "goal" => "목표",
        "done_when" => "완료 조건",
        _ => k,
    }
}

fn day_chip(v: &Value, label: &str) -> String {
    let day = if truthy(v) { cli::md(v).unwrap_or_else(|_| str_of(v)) } else { "없음".to_owned() };
    prop(&format!("{label} {day}"))
}

fn event_line(c: &Value, older: &[Value], source: Option<&Value>, mut line: Line) -> R<Line> {
    let none = IndexMap::new();
    let changes = changes_of(c)?.unwrap_or(&none);
    let (kind, title, actor) = (get(c, "kind")?, str_of(get(c, "title")?), get(c, "actor")?);
    let made = created(c)?;
    let only_assignee = changes.len() == 1 && changes.contains_key("assignee");
    let props = new_props(c, older)?;
    line.act = if made {
        if is(kind, "note") { NEW_NOTE } else { NEW }
    } else if changes.get("status").is_some_and(|s| is(s, "done")) {
        DONE
    } else if only_assignee {
        if truthy(&changes["assignee"]) { START } else { DROP }
    } else if props.iter().any(|(k, _)| *k == "pr") {
        LINKED
    } else {
        EDIT
    };
    let word =
        |k: &str, v: &Value| format!("{} {}", cli::field_word(k).unwrap_or(k), cli::shown(k, v, Some(kind)).unwrap_or_else(|_| str_of(v)));
    for (k, v) in changes {
        match k.as_str() {
            "body_cut" | "props" => {}
            "title" if made => {}
            "title" => line.meta.push(prop("제목 수정")),
            "body" => {
                // 첫 글 줄을 한 줄 미리보기처럼 표기를 떼고 보인다(`# 제목`, `[[링크]]`)
                let body = cut_text(get(c, "changes")?, "body")?;
                let head = body.lines().map(plain_head).find(|l| !l.is_empty()).unwrap_or_default();
                if !head.is_empty() && !(made && same_text(&head, &title)) {
                    line.subs.push(("본문", linked(&head)));
                }
            }
            "tags" if made => {
                if let Value::List(tags) = v {
                    // 태그는 흐린 글자이고 딱지는 아직 확인하지 않은 기억에만 단다(UI 규칙 6)
                    line.meta.extend(tags.iter().map(|t| {
                        let cls = if is(t, CHECK_TAG) { "tag ask" } else { "tag" };
                        format!(r#"<span class="{cls}">#{}</span>"#, e(&str_of(t)))
                    }));
                }
            }
            "status" if is(v, "done") && !made => {}
            "status" if made && (is(v, "todo") || is(v, "active")) => {}
            "day" if made && (!truthy(v) || is(v, &line.day)) => {}
            "day" => line.meta.push(day_chip(v, "날짜")),
            "project" if made => {
                if truthy(v) {
                    line.meta.push(prop(&str_of(v)));
                }
            }
            "assignee" if only_assignee && (!truthy(v) || same(v, actor)) => {}
            _ if made && !truthy(v) => {}
            k => line.meta.push(prop(&word(k, v))),
        }
    }
    for (k, v) in props {
        if k == "evidence" {
            line.subs.push(("근거", linked(&str_of(v))));
        } else if made {
            // 만든 줄의 속성은 칩으로 늘어놓지 않는다(가져오기가 남긴 옛 앞머리, 영어 키와 경로가 보였다)
        } else if let Some(chip) = prop_html(k, v, actor, &title) {
            line.meta.push(chip);
        }
    }
    let id = str_of(get(c, "item_id")?);
    let place = if is(kind, "project") { "project" } else { "item" };
    let name = cli::kind_word(kind).unwrap_or("항목");
    line.what = format!(r#"<span class="typ">{name}</span><a href="/{place}/{}">{}</a>"#, e(&id), e(&title));
    line.refs = format!("{id} | v{}", str_of(get(c, "version")?));
    if let Some(doc) = source {
        let said = cut_text(doc, "text")?;
        let body = cut_text(get(c, "changes")?, "body")?;
        if !said.trim().is_empty() && !same_text(&said, &title) && !same_text(&said, &body) {
            line.subs.push(("원문", linked(first_line(&said))));
        }
    }
    Ok(line)
}

/// 대시보드 「봇이 한 일」의 한 줄. /bots 작업 줄(`work_row`)과 같은 차례다: 한 일(흐린 글자, 삭제만 칩), 제목, 프로젝트 칩, 오른쪽 흐린 봇과 시각.
/// 번호와 판(id, v)은 적지 않는다. 제목이 그 항목으로 가는 링크다. 프로젝트 칩은 그 항목이 프로젝트에 들어 있으면 늘 붙는다.
/// 한 줄로 자르고 전체 글은 `title` 에 둔다.
pub(super) fn brief(c: &Value, owner: &Value) -> R<String> {
    let (kind, time) = (get(c, "type")?, cli::hm(at(c, "received_at")?)?);
    let plain = |text: &str| {
        let t = e(text);
        format!(r#"<span title="{t}">{t}</span>"#)
    };
    let mut project = String::new();
    let (act, title) = if is(kind, "document") {
        (RAW, plain(first_line(&cut_text(c, "text")?)))
    } else if is(kind, "purge") {
        let text = change_line(c, owner)?;
        (GONE, plain(text.strip_prefix(&format!("{time} ")).unwrap_or(&text)))
    } else if is(kind, "run") {
        (RUN, plain(&format!("{} {} {}", str_of(get(c, "title")?), str_of(get(c, "label")?), str_of(get(c, "n")?))))
    } else {
        let line = event_line(
            c,
            &[],
            None,
            Line {
                day: String::new(),
                time: String::new(),
                act: RAW,
                what: String::new(),
                meta: vec![],
                refs: String::new(),
                subs: vec![],
            },
        )?;
        // 줄마다 그 항목의 프로젝트가 온다(`core.change_row`). 옛 함수가 준 줄에는 없어서 그때는 이 기록이 정한 프로젝트를 쓴다.
        let own = match get(c, "project")? {
            Value::Dict(p) => p.get("title"),
            _ => None,
        };
        if let Some(p) = own.or(changes_of(c)?.and_then(|m| m.get("project"))).filter(|p| truthy(p)) {
            project = e(&str_of(p));
        }
        let (place, t) = (if is(get(c, "kind")?, "project") { "project" } else { "item" }, e(&str_of(get(c, "title")?)));
        (line.act, format!(r#"<a href="/{place}/{}" title="{t}">{t}</a>"#, e(&str_of(get(c, "item_id")?))))
    };
    let who = e(&str_of(get(c, "actor")?));
    // 한 일은 칩이 아니라 흐린 글자다. 칩은 삭제에만 단다(/bots 줄과 같은 규칙, UI 규칙 6). `one` 은 한 줄로 자르는 표시다(page.css `.wrow.one`)
    let act = format!(r#"<span class="act{}">{}</span>"#, if act.0 == GONE.0 { " del" } else { "" }, act.1);
    Ok(work_row(&act, &title, &project, &[&who, &e(&time)], "", "").replacen(r#"class="wrow""#, r#"class="wrow one""#, 1))
}

/// 원문 번호에서 그 원문을 품을 줄의 자리로. 만든 줄이 있으면 그 줄, 없으면 그 원문으로 바꾼 줄이다.
fn homes(rows: &[Value]) -> R<HashMap<String, usize>> {
    let mut home: HashMap<String, (usize, bool)> = HashMap::new();
    for (i, c) in rows.iter().enumerate() {
        let doc = get(c, "document_id")?;
        if is_event(c)? && truthy(doc) {
            let made = created(c)?;
            let slot = home.entry(str_of(doc)).or_insert((i, made));
            if made || !slot.1 {
                *slot = (i, made); // 목록은 새것이 앞이라 뒤에 오는 줄이 먼저 일어난 일이다
            }
        }
    }
    Ok(home.into_iter().map(|(k, (i, _))| (k, i)).collect())
}

/// 봇 하나의 줄들을 그린 것.
pub(super) struct Feed {
    pub html: String,
    /// 원문을 합친 뒤의 줄 수. 접어 둔 줄도 센다.
    pub lines: usize,
    /// 접어 둔 줄(시작·놓음) 수.
    pub folded: usize,
    /// 폰에서 「나머지 N줄」 뒤로 가는 줄 수. 접어 둔 줄은 뺀다.
    pub old: usize,
    /// 한 일마다 몇 줄인지. 접어 둔 줄은 뺀다. 차례는 눈에 띄어야 할 것부터다.
    pub tally: Vec<(&'static str, usize)>,
}

/// 봇 하나의 줄들. `heads` 면 날짜마다 소제목을 단다. 하루만 보는 화면은 달지 않는다.
/// `mixed` 는 여러 봇과 사용자의 줄이 섞이는 목록(프로젝트의 변경 기록)이 그 프로젝트 이름을 넘기는 자리다.
/// 줄마다 한 사람의 이름표를 딱지로 달고, 그 프로젝트 이름 딱지는 뺀다(그 화면이 이미 그 프로젝트다).
/// 봇 화면이 묶음마다 먼저 펴 두는 줄 수(2026-12-17 사용자 결정, 12/18 모든 폭). 그 뒤 줄은 `f-old` 표시를 달고 CSS 가 접는다.
pub(super) const RECENT: usize = 10;

pub(super) fn feed(rows: &[Value], owner: &Value, heads: bool, mixed: Option<&str>) -> R<Feed> {
    let home = homes(rows)?;
    let docs: HashMap<String, &Value> = rows
        .iter()
        .filter(|c| is(get(c, "type").unwrap_or(&Value::Null), "document"))
        .map(|c| Ok((str_of(get(c, "document_id")?), c)))
        .collect::<R<_>>()?;
    let merged: HashSet<&String> = home.keys().filter(|k| docs.contains_key(*k)).collect();
    let mut lines = Vec::new();
    for (i, c) in rows.iter().enumerate() {
        let when = at(c, "received_at")?;
        let kind = get(c, "type")?;
        let mut line = Line {
            day: slice(s_of(when)?, 0, 10),
            time: cli::hm(when)?,
            act: RAW,
            what: String::new(),
            meta: vec![],
            refs: String::new(),
            subs: vec![],
        };
        if is(kind, "document") {
            let id = str_of(get(c, "document_id")?);
            if merged.contains(&id) {
                continue;
            }
            line.what = e(first_line(&cut_text(c, "text")?));
            line.refs = format!("원문 {id}");
        } else if is(kind, "purge") {
            let text = change_line(c, owner)?;
            line.act = GONE;
            line.what = e(text.strip_prefix(&format!("{} ", line.time)).unwrap_or(&text));
        } else if is(kind, "run") {
            line.act = RUN;
            line.what = e(&format!("{} {} {}", str_of(get(c, "title")?), str_of(get(c, "label")?), str_of(get(c, "n")?)));
        } else {
            let doc = get(c, "document_id")?;
            let source = if truthy(doc) && home.get(&str_of(doc)) == Some(&i) { docs.get(&str_of(doc)).copied() } else { None };
            line = event_line(c, &rows[i + 1..], source, line)?;
        }
        // 저장소와 프로젝트 이름이 같을 때처럼 같은 딱지가 두 번 나오지 않게 한다
        let mut seen = HashSet::new();
        line.meta.retain(|m| seen.insert(m.clone()));
        let actor = cli::get_key(c, "actor")?.filter(|a| truthy(a));
        if let Some(here) = mixed {
            let own = prop(here);
            line.meta.retain(|m| *m != own);
        }
        if mixed.is_some()
            && let Some(actor) = actor
        {
            line.meta.insert(0, prop(&str_of(&who(actor, None, owner))));
        }
        // 「내가 시킴」은 줄마다 달지 않는다(UI 규칙 6, 2026-12-30). 봇이 내 말로 한 수는 묶음 머리와 대시보드 카드 머리에 있다
        lines.push(line);
    }
    let folded = lines.iter().filter(|l| l.act.0 == "f-flow").count();
    // 보이는 줄 RECENT 개 다음부터가 옛 줄이다. 그 사이에 낀 접어 둔 줄도 같이 옛 줄이 된다
    let cut = lines.iter().enumerate().filter(|(_, l)| l.act.0 != "f-flow").nth(RECENT).map_or(lines.len(), |(i, _)| i);
    let old = lines[cut..].iter().filter(|l| l.act.0 != "f-flow").count();
    let mut out = String::new();
    let mut from = 0;
    while from < lines.len() {
        let to = from + lines[from..].iter().take_while(|l| l.day == lines[from].day).count();
        let day = &lines[from..to];
        let quiet = match (day.iter().all(|l| l.act.0 == "f-flow"), from >= cut) {
            (true, true) => r#" class="flow old""#,
            (true, false) => r#" class="flow""#,
            (false, true) => r#" class="old""#,
            (false, false) => "",
        };
        if heads {
            out += &format!("<h3{quiet}>{}</h3>", e(&day_label(&day[0].day)?));
        }
        out += r#"<ul class="feed">"#;
        for (i, l) in day.iter().enumerate() {
            let aged = if from + i >= cut { " f-old" } else { "" };
            let subs: String = l.subs.iter().map(|(name, html)| format!(r#"<span class="sub"><b>{name}</b>{html}</span>"#)).collect();
            let refs = if l.refs.is_empty() { String::new() } else { format!(r#"<span class="ref">{}</span>"#, e(&l.refs)) };
            out += &format!(
                r#"<li class="{}{aged}"><span class="tm">{}</span><span class="act">{}</span><span class="what">{}</span><span class="meta">{}{refs}</span>{subs}</li>"#,
                l.act.0,
                e(&l.time),
                l.act.1,
                l.what,
                l.meta.concat()
            );
        }
        out += "</ul>";
        from = to;
    }
    let tally = [DONE, LINKED, EDIT, NEW, GONE, RUN, RAW]
        .iter()
        .map(|a| (a.1, lines.iter().filter(|l| l.act.1 == a.1).count()))
        .filter(|t| t.1 > 0)
        .collect();
    Ok(Feed { html: out, lines: lines.len(), folded, old, tally })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Value> {
        items(&json::loads(text).unwrap()).unwrap().to_vec()
    }

    /// 여러 사람의 줄이 섞이는 목록. 줄마다 이름표가 붙고, 「내가 시킴」은 줄마다 달지 않는다(UI 규칙 6).
    #[test]
    fn names_mark_each_row_without_asked() {
        let row = |id: i64, actor: &str, said: &str| {
            format!(
                r#"{{"type": "event", "received_at": "2026-11-13T17:4{id}:00+09:00", "actor": "{actor}", "item_id": {id}, "kind": "task",
                     "title": "일 {id}", "version": 2, "document_id": null, "said_by": "{said}", "changes": {{"day": "2026-11-14"}}}}"#
            )
        };
        let text = format!("[{}, {}, {}]", row(1, "user", "user"), row(2, "mybot", "user"), row(3, "mybot", "bot"));
        let f = feed(&rows(&text), &Value::str("user"), false, Some("판")).unwrap();
        let metas: Vec<&str> =
            f.html.split(r#"<span class="meta">"#).skip(1).map(|m| m.split(r#"<span class="prop">날짜"#).next().unwrap()).collect();
        assert_eq!(
            metas,
            [r#"<span class="prop">나</span>"#, r#"<span class="prop">mybot</span>"#, r#"<span class="prop">mybot</span>"#],
            "{}",
            f.html
        );
        assert_eq!(f.html.matches("내가 시킴").count(), 0, "{}", f.html);
        let plain = feed(&rows(&text), &Value::str("user"), false, None).unwrap();
        assert!(!plain.html.contains(r#"<span class="prop">mybot</span>"#), "봇 하나의 화면에는 이름표가 없다");
        // 만든 줄의 프로젝트 이름 딱지는 그 프로젝트의 목록에서만 빠진다
        let made = r#"[{"type": "event", "received_at": "2026-11-13T17:40:00+09:00", "actor": "mybot", "item_id": 9, "kind": "task",
                        "title": "새 일", "version": 1, "document_id": null, "said_by": "bot", "changes": {"title": "새 일", "project": "판"}}]"#;
        let chip = r#"<span class="prop">판</span>"#;
        assert!(feed(&rows(made), &Value::str("user"), false, None).unwrap().html.contains(chip));
        assert!(feed(&rows(made), &Value::str("user"), false, Some("다른 판")).unwrap().html.contains(chip));
        assert!(!feed(&rows(made), &Value::str("user"), false, Some("판")).unwrap().html.contains(chip));
    }

    /// 대시보드 「봇이 한 일」 줄의 한 일은 흐린 글자이고, 딱지(칩)는 삭제에만 단다(UI 규칙 6).
    #[test]
    fn brief_act_is_dim_word_and_only_delete_is_a_chip() {
        let made = r#"[{"type": "event", "received_at": "2026-11-13T17:40:00+09:00", "actor": "mybot", "item_id": 9, "kind": "task",
                        "title": "새 일", "version": 1, "document_id": null, "said_by": "user", "changes": {"title": "새 일"}}]"#;
        let got = brief(&rows(made)[0], &Value::str("user")).unwrap();
        assert!(got.starts_with(r#"<li class="wrow one"><span class="act">생성</span>"#), "{got}");
        assert!(!got.contains(r#"class="state"#) && !got.contains("내가 시킴"), "{got}");
        let gone = r#"[{"type": "purge", "received_at": "2026-11-13T08:33:00+09:00", "actor": "mybot", "said_by": "bot", "purged_by": "user",
                        "document_id": 57, "items": 1, "reason": "잘못 넣음", "purge_id": 3}]"#;
        let got = brief(&rows(gone)[0], &Value::str("user")).unwrap();
        assert!(got.contains(r#"<span class="act del">삭제</span>"#), "{got}");
    }

    fn html(text: &str) -> (String, usize) {
        let f = feed(&rows(text), &Value::str("user"), true, None).unwrap();
        (f.html, f.folded)
    }

    const AT: &str = r#""received_at": "2026-11-13T17:43:00+09:00", "actor": "mybot""#;

    #[test]
    fn a_source_joins_the_row_it_made() {
        let (got, folded) = html(&format!(
            r#"[{{"type": "event", {AT}, "item_id": 61, "kind": "note", "title": "산책을 못 갔다...", "version": 1, "document_id": 60,
                 "said_by": "user", "changes": {{"title": "산책을 못 갔다...", "body": "산책을 못 갔다. 쉬었다.", "tags": ["회고", "저널/감정"],
                 "status": "active", "day": "2026-11-13", "project": null}}}},
                {{"type": "document", {AT}, "document_id": 60, "said_by": "user", "text": "산책을 못 갔다. 쉬었다."}}]"#
        ));
        assert_eq!(folded, 0);
        assert_eq!(
            got,
            concat!(
                r#"<h3>11월 13일 금요일</h3><ul class="feed"><li class="f-new f-note"><span class="tm">17:43</span><span class="act">생성</span>"#,
                r#"<span class="what"><span class="typ">메모</span><a href="/item/61">산책을 못 갔다...</a></span>"#,
                r#"<span class="meta"><span class="tag">#회고</span><span class="tag">#저널/감정</span>"#,
                r#"<span class="ref">61 | v1</span></span></li></ul>"#
            ),
            "원문 줄은 사라지고, 같은 글인 본문, 원문과 빈 칸, 기본 상태, 그날 날짜는 찍지 않는다"
        );
    }

    #[test]
    fn what_the_user_said_stays_when_it_is_not_the_title() {
        let (got, _) = html(&format!(
            r#"[{{"type": "event", {AT}, "item_id": 14, "kind": "task", "title": "가계부", "version": 4, "document_id": 5,
                 "said_by": "user", "changes": {{"status": "done"}}}},
                {{"type": "document", {AT}, "document_id": 5, "said_by": "user", "text": "끝냈어"}},
                {{"type": "document", {AT}, "document_id": 9, "said_by": "bot", "text": "혼자 남은 원문"}}]"#
        ));
        assert!(got.contains(r#"<li class="f-done"><span class="tm">17:43</span><span class="act">완료</span>"#), "{got}");
        assert!(got.contains(r#"<span class="ref">14 | v4</span></span><span class="sub"><b>원문</b>끝냈어</span></li>"#), "{got}");
        assert!(got.contains(r#"<li class="f-raw"><span class="tm">17:43</span><span class="act">원문</span><span class="what">혼자 남은 원문</span><span class="meta"><span class="ref">원문 9</span></span></li>"#), "{got}");
        assert_eq!(got.matches("<li").count(), 2);
    }

    /// 결과 주소(PR 이 아닌 주소)는 「결과 호스트」 링크 칩이다. 주소가 아닌 글은 글 칩 그대로다.
    #[test]
    fn result_url_is_a_short_link_chip() {
        let got = prop_html("result", &Value::str("https://docs.example.com/a/b"), &Value::str("mybot"), "일").unwrap();
        assert_eq!(got, r#"<a class="prop" href="https://docs.example.com/a/b" rel="noreferrer">결과 docs.example.com</a>"#);
        let plain = prop_html("result", &Value::str("메모로 남김"), &Value::str("mybot"), "일").unwrap();
        assert!(!plain.contains("<a "), "{plain}");
    }

    #[test]
    fn props_show_only_what_changed_and_assignee_rows_fold() {
        let pr = "https://github.com/acme/app/pull/13";
        let text = format!(
            r#"[{{"type": "event", {AT}, "item_id": 7, "kind": "task", "title": "문서 (D-1)", "version": 5, "document_id": null,
                 "changes": {{"assignee": null}}}},
                {{"type": "event", {AT}, "item_id": 7, "kind": "task", "title": "문서 (D-1)", "version": 4, "document_id": null,
                 "changes": {{"status": "done", "props": {{"pr": "{pr}", "repo": "acme/app", "branch": "claude/docs", "ref": "D-1",
                 "for": "mybot", "evidence": "PR {pr} 머지, 이어지는 일은 [[#3845]]"}}}}}},
                {{"type": "event", {AT}, "item_id": 7, "kind": "task", "title": "문서 (D-1)", "version": 3, "document_id": null,
                 "changes": {{"props": {{"pr": "{pr}", "repo": "acme/app", "branch": "claude/docs", "ref": "D-1", "for": "mybot"}}}}}},
                {{"type": "event", {AT}, "item_id": 7, "kind": "task", "title": "문서 (D-1)", "version": 2, "document_id": null,
                 "changes": {{"assignee": "mybot"}}}}]"#
        );
        let (got, folded) = html(&text);
        assert_eq!(folded, 2, "시작과 놓음");
        let f = feed(&rows(&text), &Value::str("user"), false, None).unwrap();
        assert_eq!((f.lines, &f.tally[..]), (4, &[("완료", 1), ("PR 연결", 1)][..]), "접어 둔 줄은 세지 않는다");
        assert!(f.html.starts_with(r#"<ul class="feed">"#), "하루만 볼 때는 날짜 소제목이 없다: {}", f.html);
        let li: Vec<&str> = got.split("<li ").skip(1).collect();
        assert!(li[0].starts_with(r#"class="f-flow"><span class="tm">17:43</span><span class="act">놓음</span>"#), "{}", li[0]);
        assert!(
            li[1].contains(concat!(
                r#"<span class="meta"><span class="ref">7 | v4</span></span><span class="sub"><b>근거</b>PR "#,
                r#"<a href="https://github.com/acme/app/pull/13" rel="noreferrer">PR #13</a> 머지, 이어지는 일은 <a href="/item/3845">#3845</a></span>"#
            )),
            "앞 기록과 같은 칸은 다시 찍지 않는다: {}",
            li[1]
        );
        assert!(
            li[2].contains(concat!(
                r#"<span class="act">PR 연결</span><span class="what"><span class="typ">할 일</span><a href="/item/7">문서 (D-1)</a></span>"#,
                r#"<span class="meta"><a class="prop" href="https://github.com/acme/app/pull/13" rel="noreferrer">PR #13</a>"#,
                r#"<span class="prop">app</span><span class="prop mono">claude/docs</span><span class="ref">7 | v3</span>"#
            )),
            "제목에 있는 ref 와 자기 이름인 for 는 뺀다: {}",
            li[2]
        );
        assert!(li[3].contains(r#"<span class="act">시작</span>"#) && !li[3].contains("담당"), "{}", li[3]);
        let twice = html(&format!(
            r#"[{{"type": "event", {AT}, "item_id": 8, "kind": "task", "title": "일", "version": 1, "document_id": null,
                 "changes": {{"title": "일", "project": "app", "props": {{"repo": "acme/app"}}}}}}]"#
        ));
        assert_eq!(twice.0.matches(r#"<span class="prop">app</span>"#).count(), 1, "{}", twice.0);
    }

    #[test]
    fn other_changes_are_chips_and_days_split() {
        let (got, _) = html(
            r#"[{"type": "event", "received_at": "2026-11-14T09:00:00+09:00", "actor": "mybot", "item_id": 3, "kind": "task", "title": "새 제목",
                 "version": 3, "document_id": null, "changes": {"title": "새 제목", "day": "2026-11-15", "status": "cancelled", "area": "개발",
                 "props": {"가져온 날짜": "2026-01-01", "memo": "<b>"}}},
                {"type": "event", "received_at": "2026-11-13T09:00:00+09:00", "actor": "mybot", "item_id": 4, "kind": "project", "title": "판",
                 "version": 1, "document_id": null, "changes": {"title": "판", "status": "진행", "day": "2026-11-20", "body": "설명 <i>"}},
                {"type": "purge", "received_at": "2026-11-13T08:33:00+09:00", "actor": "mybot", "said_by": "bot", "purged_by": "user",
                 "document_id": 57, "items": 1, "reason": "잘못 넣음", "purge_id": 3},
                {"type": "run", "received_at": "2026-11-13T08:00:00+09:00", "actor": "mybot", "title": "모듈 칸", "label": "실행", "n": 2}]"#,
        );
        assert!(got.starts_with(r#"<h3>11월 14일 토요일</h3><ul class="feed"><li class="f-edit">"#), "{got}");
        assert!(
            got.contains(concat!(
                r#"<span class="meta"><span class="prop">제목 수정</span><span class="prop">날짜 11/15</span><span class="prop">상태 취소</span>"#,
                r#"<span class="prop">영역 붙임 개발</span><span class="prop">memo &lt;b&gt;</span><span class="ref">3 | v3</span>"#
            )),
            "{got}"
        );
        assert!(got.contains(r#"</ul><h3>11월 13일 금요일</h3><ul class="feed"><li class="f-new">"#), "{got}");
        assert!(got.contains(r#"<a href="/project/4">판</a></span><span class="meta"><span class="prop">상태 진행</span><span class="prop">날짜 11/20</span>"#), "{got}");
        assert!(got.contains(r#"<span class="sub"><b>본문</b>설명 &lt;i&gt;</span>"#), "{got}");
        assert!(got.contains(r#"<li class="f-del"><span class="tm">08:33</span><span class="act">삭제</span><span class="what">원문 #57 지워짐 | 항목 1개 | 지운 사람 나 | 이유 잘못 넣음</span>"#), "{got}");
        assert!(
            got.contains(
                r#"<li class="f-run"><span class="tm">08:00</span><span class="act">실행</span><span class="what">모듈 칸 실행 2</span>"#
            ),
            "{got}"
        );
    }

    #[test]
    fn links_keep_the_text_around_them_safe() {
        assert_eq!(linked("a <b> [[#x]] [[#12]]."), r##"a &lt;b&gt; [[#x]] <a href="/item/12">#12</a>."##);
        assert_eq!(
            linked("(https://example.com/a/b?x=1&y=2, 끝) http://h.test."),
            r#"(<a href="https://example.com/a/b?x=1&amp;y=2" rel="noreferrer">example.com</a>, 끝) <a href="http://h.test" rel="noreferrer">h.test</a>."#
        );
        assert!(same_text("가나다라...", "가나다라마바사") && !same_text("", "가") && !same_text("가나", "다라"));
    }

    #[test]
    fn made_rows_skip_props_and_show_body_as_plain_text() {
        // 11/6 가져오기가 만든 줄: 옛 앞머리 props 는 칩으로 늘어놓지 않고, 본문 첫 줄은 표기를 떼고 보인다(#6241)
        let (got, _) = html(&format!(
            r#"[{{"type": "event", {AT}, "item_id": 3, "kind": "project", "title": "판", "version": 1, "document_id": null,
                 "changes": {{"title": "판", "body": "\n# 판\n\n본문", "props": {{"dev_path": "/x/y", "aliases": "['가']"}}}}}},
                {{"type": "event", {AT}, "item_id": 4, "kind": "project", "title": "둘", "version": 1, "document_id": null,
                 "changes": {{"title": "둘", "body": "[[자료/책|책]] 과 [[노트#절]] 보기", "props": {{"pr": "https://github.com/a/b/pull/1"}}}}}},
                {{"type": "event", {AT}, "item_id": 4, "kind": "project", "title": "둘", "version": 2, "document_id": null,
                 "changes": {{"props": {{"memo": "남김"}}}}}}]"#
        ));
        assert!(!got.contains("dev_path") && !got.contains("aliases") && !got.contains("pull/1"), "{got}");
        assert!(!got.contains("<b>본문</b>판") && !got.contains("# 판"), "제목과 같은 첫 줄은 빼고 '#' 는 보이지 않는다 {got}");
        // 위키링크 보이는 글은 wiki_plain 을 따른다(#6240 뒤로는 「노트 > 절」)
        assert!(got.contains("<b>본문</b>책 과 노트 &gt; 절 보기</span>") || got.contains("<b>본문</b>책 과 노트#절 보기</span>"), "{got}");
        assert!(got.contains(r#"<span class="prop">memo 남김</span>"#), "고친 줄의 칩은 그대로 {got}");
        // 본문 첫 줄의 [[#번호]] 는 항목 링크로 남는다
        let got = plain_head("[[#843]] 이어서 [[#절]] 과 [[폴더/노트]]");
        assert!(got.starts_with("[[#843]] 이어서 ") && got.matches("[[").count() == 1, "{got}");
        assert_eq!(plain_head("[[#12a]] [[#]]").matches("[[").count(), 0, "번호가 아니면 위키링크처럼 벗긴다");
        assert_eq!(linked(&plain_head("- [[#843]] 이어서")), r#"<a href="/item/843">#843</a> 이어서"#);
    }

    /// 보이는 줄 열 개 다음부터 옛 줄이다. 그 뒤에 낀 접어 둔 줄과, 옛 줄뿐인 날의 소제목도 같이 접힌다.
    #[test]
    fn lines_after_the_recent_ten_are_marked_old() {
        let row = |n: usize, day: u8, flow: bool| {
            let what = if flow {
                r#""type":"item","action":"claim","kind":"task","title":"일","id":9,"version":2,"#
            } else {
                r#""type":"document","text":"글","#
            };
            format!(r#"{{{what}"document_id":{n},"actor":"mybot","said_by":"bot","received_at":"2026-10-{day}T07:00:00+09:00"}}"#)
        };
        let mut text: Vec<String> = (1..=11).map(|n| row(n, 29, false)).collect();
        text.push(row(12, 28, false));
        let f = feed(&rows(&format!("[{}]", text.join(","))), &Value::str("user"), true, None).unwrap();
        assert_eq!((f.lines, f.old), (12, 2));
        assert_eq!(f.html.matches(r#"<li class="f-raw">"#).count(), RECENT);
        assert_eq!(f.html.matches(r#"<li class="f-raw f-old">"#).count(), 2);
        assert_eq!(f.html.matches(r#"<h3 class="old">"#).count(), 1, "옛 줄뿐인 날");
        let few: Vec<String> = (1..=10).map(|n| row(n, 29, false)).collect();
        let f = feed(&rows(&format!("[{}]", few.join(","))), &Value::str("user"), true, None).unwrap();
        assert_eq!(f.old, 0);
        assert!(!f.html.contains("old"));
    }
}
