//! 글 출력. 스킬이 `id` 와 `v<n>` 을 읽고 MCP 가 그대로 돌려주는 계약이다.

use engram_core::json::Value;
use engram_core::py::{self, indent, plain, slice, splitlines, str_of, strip, truthy};
use engram_core::{INBOX, NO_PROJECT, TRIAGE_TAG, norm_name};

use crate::Stop;
use crate::args::Ns;

type R<T> = Result<T, Stop>;

pub const DAYS: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
const TASK_STATUSES: [&str; 4] = ["todo", "blocked", "done", "cancelled"];
const ITEM_FIELDS: [&str; 5] = ["title", "status", "day", "project", "tags"];
const PURGE_COUNTS: [(&str, &str); 7] = [
    ("items", "항목"),
    ("item_events", "바뀐 기록"),
    ("links", "연결"),
    ("link_events", "연결 기록"),
    ("aliases", "별칭"),
    ("alias_events", "별칭 기록"),
    ("embeddings", "임베딩"),
];
pub const SNAPSHOT_PROPS: [&str; 4] = ["가져온 날짜", "가져온 제목", "가져온 태그", "가져온 프로젝트"];
const USER: &str = "사용자";

fn crash(what: impl std::fmt::Display) -> Stop {
    Stop::Crash(what.to_string())
}

/// `d[k]`.
pub fn at<'a>(d: &'a Value, k: &str) -> R<&'a Value> {
    match d {
        Value::Dict(m) => m.get(k).ok_or_else(|| crash(format!("KeyError: {k}"))),
        _ => Err(crash(format!("TypeError: {k}"))),
    }
}

/// `d.get(k)`.
pub fn get_key<'a>(d: &'a Value, k: &str) -> R<Option<&'a Value>> {
    match d {
        Value::Dict(m) => Ok(m.get(k)),
        _ => Err(crash(format!("AttributeError: {k}"))),
    }
}

pub fn get_or<'a>(d: &'a Value, k: &str) -> R<&'a Value> {
    Ok(get_key(d, k)?.unwrap_or(&Value::Null))
}

pub fn text(d: &Value, k: &str) -> R<String> {
    Ok(str_of(at(d, k)?))
}

pub fn yes(d: &Value, k: &str) -> R<bool> {
    Ok(truthy(at(d, k)?))
}

/// `for x in v`.
pub fn items(v: &Value) -> R<&[Value]> {
    match v {
        Value::List(x) => Ok(x),
        Value::Dict(m) if m.is_empty() => Ok(&[]),
        Value::Str(s) if s.is_empty() => Ok(&[]),
        _ => Err(crash("TypeError: 목록이 아니에요")),
    }
}

pub fn len(v: &Value) -> R<i128> {
    match v {
        Value::List(x) => Ok(x.len() as i128),
        Value::Dict(x) => Ok(x.len() as i128),
        Value::Str(x) => Ok(x.chars().count() as i128),
        _ => Err(crash("TypeError: len")),
    }
}

pub fn num(v: &Value) -> R<i128> {
    match v {
        Value::Int(n) => n.parse().map_err(|_| crash("큰 정수")),
        Value::Bool(b) => Ok(*b as i128),
        _ => Err(crash("TypeError: 정수가 아니에요")),
    }
}

pub fn s_of(v: &Value) -> R<&str> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(crash("TypeError: 글이 아니에요")),
    }
}

pub fn is(v: &Value, s: &str) -> bool {
    matches!(v, Value::Str(x) if x == s)
}

pub fn kind_word(v: &Value) -> R<&'static str> {
    Ok(match s_of(v)? {
        "task" => "할 일",
        "event" => "일정",
        "note" => "메모",
        "log" => "작업일지",
        "project" => "프로젝트",
        k => return Err(crash(format!("KeyError: {k}"))),
    })
}

pub fn subkind_word(v: &Value) -> R<&'static str> {
    Ok(match s_of(v)? {
        "project" => "프로젝트",
        "area" => "영역",
        "client" => "거래처",
        "repo" => "저장소",
        "person" => "사람",
        "place" => "장소",
        "drawer" => "서랍",
        k => return Err(crash(format!("KeyError: {k}"))),
    })
}

pub fn status_word(s: &str) -> Option<&'static str> {
    Some(match s {
        "todo" => "할 일",
        "blocked" => "막힘",
        "done" => "완료",
        "cancelled" => "취소",
        "active" => "유효",
        _ => return None,
    })
}

pub fn said_word(v: &Value) -> R<&'static str> {
    Ok(match s_of(v)? {
        "user" => USER,
        "bot" => "봇",
        k => return Err(crash(format!("KeyError: {k}"))),
    })
}

pub fn field_word(k: &str) -> Option<&'static str> {
    Some(match k {
        "title" => "제목",
        "status" => "상태",
        "day" => "날짜",
        "project" => "프로젝트",
        "tags" => "태그",
        "body" => "본문",
        "starts_at" => "시작",
        "ends_at" => "끝",
        "end_day" => "끝 날짜",
        "repeat" => "반복",
        "tz" => "시간대",
        "assignee" => "담당",
        "area" => "영역 붙임",
        "area_removed" => "영역 뗌",
        _ => return None,
    })
}

/// 막힌 일의 낱말. 작업 칸 kind 가 hold 면 보류, decision 이면 결정 대기, 없거나 모르는 값이면 막힘이다.
pub fn blocked_word(props: &Value) -> R<&'static str> {
    let kind = get_or(props, "kind")?;
    Ok(if is(kind, "hold") {
        "보류"
    } else if is(kind, "decision") {
        "결정 대기"
    } else {
        "막힘"
    })
}

pub fn stage_word(v: &Value) -> R<&'static str> {
    Ok(match s_of(v)? {
        "done" => "완료",
        "cancelled" => "취소",
        "blocked" => "막힘",
        "doing" => "진행",
        "review" => "검토",
        "expired" => "만료",
        "waiting" => "대기",
        "ready" => "할 수 있음",
        k => return Err(crash(format!("KeyError: {k}"))),
    })
}

pub fn md(day: &Value) -> R<String> {
    let parts: Vec<&str> = s_of(day)?.split('-').collect();
    let [_, m, d] = parts[..] else { return Err(crash("ValueError: 날짜")) };
    let n = |x: &str| py::parse_int(x).ok_or_else(|| crash("ValueError: 날짜"));
    Ok(format!("{}/{}", n(m)?, n(d)?))
}

pub fn hm(iso: &Value) -> R<String> {
    Ok(slice(s_of(iso)?, 11, 16))
}

fn reference(it: &Value) -> R<String> {
    Ok(format!("id {} | v{}", text(it, "id")?, text(it, "version")?))
}

/// 여러 날 일정의 줄이면 `(몇째 날, 모두 며칠)`. 하루짜리 줄과 `nth`·`of` 가 없는 줄은 None 이다.
/// 하루 기록(core.day_view)과 기간(core.period_view)이 걸친 날마다 줄을 내고 이 칸을 붙인다.
pub fn multi_day(it: &Value) -> R<Option<(i128, i128)>> {
    match (get_key(it, "nth")?, get_key(it, "of")?) {
        (Some(n), Some(of)) if truthy(n) && truthy(of) => {
            let (n, of) = (num(n)?, num(of)?);
            Ok((of > 1).then_some((n, of)))
        }
        _ => Ok(None),
    }
}

/// 일정 시각. 여러 날 일정은 첫날 `15:00~`, 가운데 날 `종일`, 끝날 `~11:00` 이다(시각이 없으면 `종일`).
pub fn span(it: &Value) -> R<String> {
    if let Some((n, of)) = multi_day(it)? {
        let cut = |k: &str| -> R<String> {
            let t = at(it, k)?;
            Ok(if truthy(t) { slice(s_of(t)?, 0, 5) } else { String::new() })
        };
        let (start, end) = (cut("starts_at")?, cut("ends_at")?);
        return Ok(if n == 1 && !start.is_empty() {
            format!("{start}~")
        } else if n == of && n > 1 && !end.is_empty() {
            format!("~{end}")
        } else {
            "종일".to_owned()
        });
    }
    let mut parts = Vec::new();
    for k in ["starts_at", "ends_at"] {
        let t = at(it, k)?;
        if truthy(t) {
            parts.push(slice(s_of(t)?, 0, 5));
        }
    }
    Ok(parts.join("~"))
}

/// 제목 뒤에 붙는 여러 날 표시. 첫날 ` (~12/13 11:00)`, 가운데 날 ` (2/3일째)`, 끝날 ` (끝)`. 하루짜리는 빈 글이다.
pub fn span_tail(it: &Value) -> R<String> {
    let Some((n, of)) = multi_day(it)? else { return Ok(String::new()) };
    if n == 1 {
        let end = at(it, "ends_at")?;
        let time = if truthy(end) { format!(" {}", slice(s_of(end)?, 0, 5)) } else { String::new() };
        return Ok(format!(" (~{}{time})", md(at(it, "end_day")?)?));
    }
    Ok(if n >= of { " (끝)".to_owned() } else { format!(" ({n}/{of}일째)") })
}

/// 반복 규칙(055, `repeat`)을 한 줄로. `매주 월·수 · 2027-01-01까지`, `2주마다`, `매달 · 10번`.
/// 화면의 반복 칸이 이 글을 그대로 다시 읽는다(statuspage `repeat::parse`). 뺀 날(skip)은 적지 않는다.
pub fn repeat_text(rule: &Value) -> R<String> {
    let n = match get_key(rule, "interval")? {
        Some(n) if truthy(n) => num(n)?,
        _ => 1,
    };
    let (word, unit) = match s_of(at(rule, "every")?)? {
        "day" => ("매일", "일"),
        "week" => ("매주", "주"),
        "month" => ("매달", "달"),
        "year" => ("매년", "년"),
        k => return Err(crash(format!("KeyError: {k}"))),
    };
    let mut head = if n > 1 { format!("{n}{unit}마다") } else { word.to_owned() };
    let mut days = Vec::new();
    let listed = get_or(rule, "days")?;
    for d in if truthy(listed) { items(listed)? } else { &[] } {
        let i = usize::try_from(num(d)? - 1).ok().filter(|i| *i < DAYS.len()).ok_or_else(|| crash("IndexError: days"))?;
        days.push(DAYS[i]);
    }
    if !days.is_empty() {
        head = format!("{head} {}", days.concat());
    }
    let (until, count) = (get_or(rule, "until")?, get_or(rule, "count")?);
    Ok(if truthy(until) {
        format!("{head} | {}까지", s_of(until)?)
    } else if truthy(count) {
        format!("{head} | {}번", num(count)?)
    } else {
        head
    })
}

/// 반복 일정·반복 할 일의 줄이면 규칙. 한 번짜리와 칸이 생기기 전 응답은 None 이다.
pub fn repeat_of(it: &Value) -> R<Option<&Value>> {
    Ok(get_key(it, "repeat")?.filter(|r| matches!(r, Value::Dict(m) if !m.is_empty())))
}

pub fn shown(field: &str, v: &Value, kind: Option<&Value>) -> R<String> {
    let empty = matches!(v, Value::Null) || matches!(v, Value::List(x) if x.is_empty()) || is(v, "");
    if empty {
        return Ok("없음".to_owned());
    }
    if field == "repeat" && matches!(v, Value::Dict(_)) {
        return repeat_text(v);
    }
    if field == "status" {
        if kind.is_some_and(|k| is(k, "project")) {
            return Ok(str_of(v));
        }
        return s_of(v).ok().and_then(status_word).map(str::to_owned).ok_or_else(|| crash("KeyError: status"));
    }
    if let Value::List(x) = v {
        return Ok(x.iter().map(s_of).collect::<R<Vec<_>>>()?.join(", "));
    }
    Ok(splitlines(&str_of(v), false).first().copied().unwrap_or("").to_owned())
}

pub fn who(actor: &Value, said_by: Option<&Value>, owner: &Value, me: &str) -> String {
    if actor == owner {
        return me.to_owned();
    }
    if said_by.is_some_and(|s| is(s, "user")) {
        return format!("{me} | {}이 넣음", str_of(actor));
    }
    str_of(actor)
}

fn task_line(it: &Value, owner: &Value) -> R<String> {
    let title = text(it, "title")?;
    if is(at(it, "status")?, "done") {
        let by = who(at(it, "done_by")?, get_key(it, "done_said_by")?, owner, USER);
        return Ok(format!("[x] ~~{title}~~ | 완료 {} {by} | {}", hm(at(it, "done_at")?)?, reference(it)?));
    }
    let mut parts = vec![format!("[ ] {title}")];
    // 반복 할 일: 끝내면 다음 회차가 생긴다
    if let Some(rule) = repeat_of(it)? {
        parts.push(repeat_text(rule)?);
    }
    if yes(it, "blocked")? {
        parts.push("막힘".to_owned());
    }
    if yes(it, "overdue")? {
        parts.push(format!("밀림 ({})", md(at(it, "day")?)?));
    }
    if truthy(get_or(it, "assignee")?) {
        parts.push(format!("담당 {}", text(it, "assignee")?));
    }
    parts.push(reference(it)?);
    Ok(parts.join(" | "))
}

fn event_line(it: &Value) -> R<String> {
    let again = match repeat_of(it)? {
        Some(r) => format!(" ({})", repeat_text(r)?),
        None => String::new(),
    };
    let line = format!("{} {}{}{again}", span(it)?, text(it, "title")?, span_tail(it)?);
    Ok(format!("{} | {}", strip(&line), reference(it)?))
}

/// `d[key] + "…" if d.get(f"{key}_cut") else d[key]`.
pub fn marked(d: &Value, key: &str) -> R<Value> {
    let v = at(d, key)?;
    if truthy(get_or(d, &format!("{key}_cut"))?) {
        return Ok(Value::Str(format!("{}...", s_of(v)?)));
    }
    Ok(v.clone())
}

fn note_line(it: &Value) -> R<String> {
    let head = format!("{} | {}", text(it, "title")?, reference(it)?);
    if !yes(it, "body")? {
        return Ok(head);
    }
    Ok(format!("{head}\n{}", indent(s_of(&marked(it, "body")?)?, "  ")))
}

fn section(title: &str, mut lines: Vec<String>, out: &mut Vec<String>) {
    out.push(String::new());
    out.push(format!("### {title}"));
    if lines.is_empty() {
        lines.push("없음".to_owned());
    }
    out.append(&mut lines);
}

fn bullets(list: &Value, owner: &Value) -> R<Vec<String>> {
    items(list)?
        .iter()
        .map(|it| {
            let k = at(it, "kind")?;
            let line = if is(k, "task") {
                task_line(it, owner)?
            } else if is(k, "event") {
                event_line(it)?
            } else if is(k, "note") || is(k, "log") {
                note_line(it)?
            } else {
                return Err(crash("KeyError: kind"));
            };
            Ok(format!("- {line}"))
        })
        .collect()
}

fn area_text(a: &Value) -> R<String> {
    let name = text(a, "name")?;
    if yes(a, "link_id")? {
        return Ok(format!("{name} (연결 {})", text(a, "link_id")?));
    }
    if yes(a, "via")? {
        return Ok(format!("{name} ({}에서 따라옴)", text(a, "via")?));
    }
    Ok(s_of(at(a, "name")?)?.to_owned())
}

fn area_lines(it: &Value) -> R<Vec<String>> {
    let areas = get_or(it, "areas")?;
    if !truthy(areas) {
        return Ok(vec![]);
    }
    let names: Vec<String> = items(areas)?.iter().map(area_text).collect::<R<_>>()?;
    Ok(vec![format!("- 영역: {}", names.join(", "))])
}

/// 붙은 사람과 장소(with 연결). 없으면 줄이 없다.
fn with_lines(it: &Value) -> R<Vec<String>> {
    let with = get_or(it, "with")?;
    if !truthy(with) {
        return Ok(vec![]);
    }
    let names: Vec<String> = items(with)?
        .iter()
        .map(|w| Ok(format!("{} ({}, 연결 {})", text(w, "name")?, subkind_word(at(w, "subkind")?)?, text(w, "link_id")?)))
        .collect::<R<_>>()?;
    Ok(vec![format!("- 대상: {}", names.join(", "))])
}

fn state_fields(kind: &Value) -> R<Vec<&'static str>> {
    let mut f = ITEM_FIELDS.to_vec();
    match s_of(kind)? {
        "task" => f.push("assignee"),
        "note" | "log" => {}
        "event" => f.extend(["starts_at", "ends_at"]),
        "project" => f = vec!["title", "status", "day", "body"],
        k => return Err(crash(format!("KeyError: {k}"))),
    }
    Ok(f)
}

fn state(it: &Value) -> R<Vec<String>> {
    let kind = at(it, "kind")?;
    let mut out = vec![format!("- {} | {}", reference(it)?, kind_word(kind)?)];
    for f in state_fields(kind)? {
        out.push(format!("- {}: {}", field_word(f).unwrap_or(f), shown(f, at(it, f)?, Some(kind))?));
    }
    // 여러 날 일정만 끝 날짜 줄을 둔다. 칸이 생기기 전 응답에는 없다.
    if is(kind, "event")
        && let Some(end) = get_key(it, "end_day")?
        && truthy(end)
    {
        out.push(format!("- {}: {}", field_word("end_day").unwrap_or("end_day"), shown("end_day", end, Some(kind))?));
    }
    // 집 시간대(값 없음)가 아닌 일정만 시간대 줄을 둔다(056)
    if is(kind, "event")
        && let Some(Value::Str(tz)) = get_key(it, "tz")?
    {
        out.push(format!("- {}: {tz}", field_word("tz").unwrap_or("tz")));
    }
    if (is(kind, "event") || is(kind, "task"))
        && let Some(rule) = repeat_of(it)?
    {
        out.push(format!("- {}: {}", field_word("repeat").unwrap_or("repeat"), repeat_text(rule)?));
        let skip = get_or(rule, "skip")?;
        if truthy(skip) {
            out.push(format!("- 뺀 날: {}", shown("skip", skip, Some(kind))?));
        }
    }
    out.extend(area_lines(it)?);
    out.extend(with_lines(it)?);
    out.extend(via_line(it)?);
    Ok(out)
}

/// 원문 문서의 호출자. 칸이 없거나 null 이면 줄을 만들지 않는다(칸이 생기기 전).
/// 영역 객체의 `via` 는 상속이라 여기서 보지 않는다.
fn via_line(it: &Value) -> R<Vec<String>> {
    let Some(Value::Str(via)) = get_key(it, "via")? else { return Ok(vec![]) };
    if via.is_empty() {
        return Ok(vec![]);
    }
    let mut line = format!("- 호출: {via}");
    if via != "gateway" {
        return Ok(vec![line]);
    }
    for k in ["via_agent_id", "via_id_source"] {
        if let Some(Value::Str(s)) = get_key(it, k)?
            && !s.is_empty()
        {
            line.push_str(" | ");
            line.push_str(s);
        }
    }
    if let Some(Value::Str(who)) = get_key(it, "on_behalf_of")?
        && !who.is_empty()
    {
        line.push_str(" | 대신 ");
        line.push_str(who);
    }
    Ok(vec![line])
}

pub fn change_line(c: &Value, owner: &Value, me: &str) -> R<String> {
    let head = format!("{} {}", hm(at(c, "received_at")?)?, who(at(c, "actor")?, get_key(c, "said_by")?, owner, me));
    if is(at(c, "type")?, "document") {
        return Ok(format!("{head} | 원문 #{}: {}", text(c, "document_id")?, shown("text", &marked(c, "text")?, None)?));
    }
    let Value::Dict(changes) = at(c, "changes")? else { return Err(crash("AttributeError: changes")) };
    let mut what = Vec::new();
    for (k, v) in changes {
        let snapshot =
            k == "props" && matches!(v, Value::Dict(m) if !m.is_empty() && m.keys().all(|x| SNAPSHOT_PROPS.contains(&x.as_str())));
        if k == "body_cut" || snapshot {
            continue;
        }
        what.push(format!("{} {}", field_word(k).unwrap_or(k), shown(k, &marked(at(c, "changes")?, k)?, Some(at(c, "kind")?))?));
    }
    let line =
        format!("{head} | {} {} (id {} | v{})", kind_word(at(c, "kind")?)?, text(c, "title")?, text(c, "item_id")?, text(c, "version")?);
    Ok(if what.is_empty() { line } else { format!("{line} | {}", what.join(", ")) })
}

pub fn home(it: &Value) -> R<Value> {
    let p = at(it, "project")?;
    Ok(if truthy(p) { p.clone() } else { get_or(it, "area")?.clone() })
}

/// 할 일 한 줄의 뒤쪽: 제목 | 상태 | 프로젝트 | #번호 | 영역.
fn todo_tail(it: &Value) -> R<String> {
    let mut parts = vec![text(it, "title")?, status_word(s_of(at(it, "status")?)?).unwrap_or("?").to_owned()];
    if truthy(at(it, "project")?) {
        parts.push(text(it, "project")?);
    }
    parts.push(format!("#{}", text(it, "id")?));
    Ok(parts.join(" | ") + &area_tail(it)?)
}

/// 줄 끝의 영역 ` | 큰 › 작은`. 영역이 없는 줄은 빈 글이라 줄이 지금과 같다.
fn area_tail(it: &Value) -> R<String> {
    Ok(match get_key(it, "area_path")? {
        Some(p) if truthy(p) => format!(" | {}", text(it, "area_path")?),
        _ => String::new(),
    })
}

/// 영역으로 거른 답이면 머리 줄 앞에 그 영역 이름(`## 영역 | …`).
fn area_head(d: &Value, head: String) -> R<String> {
    Ok(match get_key(d, "area")? {
        Some(a) if truthy(a) => format!("## {} | {}", text(a, "name")?, head.trim_start_matches("## ")),
        _ => head,
    })
}

/// `12/16 (수)`. 요일(`dow`, 1=월)은 API 가 붙인다.
fn day_dow(it: &Value, key: &str) -> R<String> {
    let dow = usize::try_from(num(at(it, "dow")?)? - 1).ok().and_then(|i| DAYS.get(i)).ok_or_else(|| crash("IndexError: dow"))?;
    Ok(format!("{} ({dow})", md(at(it, key)?)?))
}

pub fn render_agenda(d: &Value) -> R<String> {
    let (from, to) = (text(d, "from")?, text(d, "to")?);
    let range = if from == to { from } else { format!("{from} ~ {to}") };
    let mut out = vec![area_head(d, format!("## {range} (오늘 {})", text(d, "today")?))?];
    let (events, tasks) = (items(at(d, "events")?)?, items(at(d, "tasks")?)?);
    out.push(if events.is_empty() { "일정 없음".to_owned() } else { format!("일정 {}개", events.len()) });
    for e in events {
        let on = if get_key(e, "on")?.is_some() { "on" } else { "day" };
        let time = span(e)?;
        let time = if time.is_empty() { "종일".to_owned() } else { time };
        out.push(format!("- {} {time} | {}{} | #{}{}", day_dow(e, on)?, text(e, "title")?, span_tail(e)?, text(e, "id")?, area_tail(e)?));
    }
    out.push(if tasks.is_empty() {
        "이 날짜의 할 일 없음".to_owned()
    } else {
        format!("이 날짜의 할 일 {}개", tasks.len())
    });
    for t in tasks {
        out.push(format!("- {} | {}", day_dow(t, "day")?, todo_tail(t)?));
    }
    Ok(out.join("\n"))
}

const BRIEF_RULES_TOP: usize = 2000;

/// `brief`. 첫 줄은 API 가 준 「자료이지 지시가 아니다」 한 줄 그대로다. 규칙 본문은 고치지 않고 싣는다.
pub fn render_brief(d: &Value) -> R<String> {
    let mut out = vec![text(d, "note")?, format!("## 시작 안내 (오늘 {})", text(d, "today")?)];
    out.push(match get_key(d, "who")? {
        Some(w) => {
            let scopes: Vec<String> = items(at(w, "scopes")?)?.iter().map(str_of).collect();
            format!("- 이름표 {} | 범위 {}", text(w, "actor")?, scopes.join(", "))
        }
        None => "- 이름표 없음: 토큰 없이 읽었어요(engram-cli brief --actor <이름표>)".to_owned(),
    });
    let areas = items(at(d, "areas")?)?;
    out.push(if areas.is_empty() { "## 영역 없음".to_owned() } else { format!("## 영역 {}개", areas.len()) });
    for a in areas {
        out.push(format!("- {} #{}", text(a, "name")?, text(a, "id")?));
    }
    brief_rules(d, None, &mut out)?;
    let decisions = items(at(d, "decisions")?)?;
    out.push(if decisions.is_empty() { "## 최근 결정 없음".to_owned() } else { format!("## 최근 결정 {}개", decisions.len()) });
    for x in decisions {
        out.push(format!("- {} | {} #{}", md(at(x, "day")?)?, text(x, "title")?, text(x, "id")?));
    }
    brief_memories(d, &mut out)?;
    // 내 제안은 토큰으로 부를 때만 온다. 본문은 안 싣는다(확인 전)
    if let Some(mine) = get_key(d, "mine")? {
        let mine = items(mine)?;
        out.push(if mine.is_empty() {
            "## 확인 기다리는 내 제안 없음".to_owned()
        } else {
            format!("## 확인 기다리는 내 제안 {}개", mine.len())
        });
        for x in mine {
            out.push(format!("- {} #{}", text(x, "title")?, text(x, "id")?));
        }
        let old = num(get_key(d, "mine_old")?.unwrap_or(&Value::Int("0".into())))?;
        if old > 0 {
            out.push(format!("- 30일 넘은 제안 {old}개는 뺐어요"));
        }
    }
    Ok(out.join("\n"))
}

/// 규칙 노트 본문은 고치지 않고 싣는다. `top` 글자를 넘으면 자르고 어디서 다 읽는지 적는다.
fn brief_rules(d: &Value, top: Option<usize>, out: &mut Vec<String>) -> R<()> {
    let rules = at(d, "rules")?;
    let Value::Dict(_) = rules else {
        out.push("## 규칙 노트가 없어요".to_owned());
        return Ok(());
    };
    let id = text(rules, "id")?;
    out.push(format!("## 규칙: {} #{id}", text(rules, "title")?));
    let body = text(rules, "body")?;
    let body = body.trim_end();
    match top.and_then(|n| body.char_indices().nth(n)) {
        Some((end, _)) => {
            out.push(body[..end].to_owned());
            out.push(format!("- 글자 상한 {}자로 뒤를 뺐어요(engram-cli get {id})", top.unwrap_or_default()));
        }
        None => out.push(body.to_owned()),
    }
    Ok(())
}

fn brief_memories(d: &Value, out: &mut Vec<String>) -> R<()> {
    // 옛 서버(기억 칸 이전)는 memories·cut·mine·mine_old 를 안 준다. 없음이 아니라 모름이니 단락을 통째로 뺀다
    if let Some(memories) = get_key(d, "memories")? {
        out.push(if !truthy(memories) { "## 확인된 기억 없음".to_owned() } else { "## 확인된 기억".to_owned() });
        let today = text(d, "today")?;
        // 프로젝트 전용 기억을 어느 프로젝트 것으로 실었는지와 고른 길. 옛 서버와 프로젝트 없이 읽은 답에는 없다
        if let Some(p) = get_key(d, "project")? {
            let how = match text(p, "by")?.as_str() {
                "field" => "프로젝트의 「저장소」 칸으로 골랐어요",
                "task" => "이 저장소의 최근 일로 짐작했어요. 아니면 --project 로 고르고, 주인이 프로젝트 「저장소」 칸에 적으면 고정돼요",
                _ => "--project 로 골랐어요",
            };
            out.push(format!("- 프로젝트: {} #{} ({how})", text(p, "name")?, text(p, "id")?));
        }
        for kind in ["선호", "결정", "사실", "절차"] {
            let Some(rows) = get_key(memories, kind)? else { continue };
            out.push(format!("### {kind}"));
            for m in items(rows)? {
                // 다시 볼 날(YYYY-MM-DD)이 지났으면 낡았을 수 있다고 알린다. 옛 서버는 review 를 안 준다
                let stale = match get_key(m, "review")? {
                    Some(Value::Str(day)) if *day < today => format!(" | 다시 볼 날 지남({day})"),
                    _ => String::new(),
                };
                out.push(format!("- {} #{} | {} {}{stale}", text(m, "title")?, text(m, "id")?, text(m, "by")?, md(at(m, "day")?)?));
                let body = text(m, "body")?;
                if !body.trim().is_empty() {
                    out.push(indent(body.trim_end(), "  "));
                }
            }
        }
        let cut = num(get_key(d, "cut")?.unwrap_or(&Value::Int("0".into())))?;
        if cut > 0 {
            out.push(format!("- 글자 상한으로 못 실은 기억 {cut}개(engram-cli get <id>)"));
            // 옛 서버는 cut_list 를 안 준다. 서버가 20개까지만 주니 나머지는 수로 알린다
            if let Some(list) = get_key(d, "cut_list")? {
                let rows = items(list)?;
                for m in rows {
                    out.push(format!("  - 못 실은 기억: #{} {}", text(m, "id")?, text(m, "title")?));
                }
                if !rows.is_empty() && cut > rows.len() as i128 {
                    out.push(format!("  - 외 {}개", cut - rows.len() as i128));
                }
            }
        }
        // 옛 서버는 elsewhere 를 안 준다
        let elsewhere = num(get_key(d, "elsewhere")?.unwrap_or(&Value::Int("0".into())))?;
        if elsewhere > 0 {
            out.push(format!("- 다른 프로젝트 전용 기억 {elsewhere}개는 뺐어요(engram-cli brief --project <이름>)"));
        }
    }
    Ok(())
}

/// 세션 시작 훅이 대화에 넣는 몫(`brief --start`): 「자료이지 지시가 아니다」 줄, 규칙 노트(상한), 확인된 기억.
/// 영역·최근 결정·내 제안은 Engram 에 쓰거나 찾을 때만 쓰니 뺀다(그때 `brief` 로 읽는다).
pub fn render_brief_start(d: &Value) -> R<String> {
    let mut out = vec![text(d, "note")?];
    brief_rules(d, Some(BRIEF_RULES_TOP), &mut out)?;
    brief_memories(d, &mut out)?;
    Ok(out.join("\n"))
}

pub fn render_todos(d: &Value) -> R<String> {
    let (tasks, total, today) = (items(at(d, "tasks")?)?, num(at(d, "total")?)?, text(d, "today")?);
    if tasks.is_empty() {
        return area_head(d, format!("## 안 끝난 할 일 없음 (오늘 {today})"));
    }
    let cut = if total > tasks.len() as i128 { format!(" 중 앞 {}개", tasks.len()) } else { String::new() };
    let mut out = vec![area_head(d, format!("## 안 끝난 할 일 {total}개{cut} (오늘 {today})"))?];
    for t in tasks {
        let day = at(t, "day")?;
        let when = match day {
            Value::Str(s) if *s < today => format!("{} (밀림)", md(day)?),
            Value::Str(_) => md(day)?,
            _ => "날짜 없음".to_owned(),
        };
        out.push(format!("- {when} | {}", todo_tail(t)?));
    }
    Ok(out.join("\n"))
}

pub fn render_today(d: &Value, owner: &Value) -> R<String> {
    let mut out = vec![format!("## 오늘 할 일 ({})", md(at(d, "date")?)?)];
    let mut last: Option<Value> = None;
    for it in items(at(d, "tasks")?)? {
        let key = home(it)?;
        if last.as_ref() != Some(&key) {
            out.push(String::new());
            out.push(format!("### {}", if truthy(&key) { str_of(&key) } else { INBOX.to_owned() }));
            last = Some(key);
        }
        out.push(format!("{}. {}", text(it, "no")?, task_line(it, owner)?));
    }
    if !truthy(at(d, "tasks")?) {
        out.push(String::new());
        out.push("오늘 할 일 없음".to_owned());
    }
    out.push(String::new());
    out.push("## 오늘 일정".to_owned());
    let events = bullets(at(d, "events")?, owner)?;
    if events.is_empty() {
        out.push("오늘 일정 없음".to_owned());
    }
    out.extend(events);
    out.push(String::new());
    out.push(if yes(d, "undated")? {
        format!("날짜 없는 할 일 {}개", text(d, "undated")?)
    } else {
        "날짜 없는 할 일 없음".to_owned()
    });
    Ok(out.join("\n"))
}

fn changes_lines(d: &Value, owner: &Value) -> R<Vec<String>> {
    let changes = at(d, "changes")?;
    let mut out = Vec::new();
    if num(at(d, "changes_total")?)? > len(changes)? {
        out.push(format!("{}개 중 최근 {}개", text(d, "changes_total")?, len(changes)?));
    }
    for c in items(changes)?.iter().rev() {
        out.push(format!("- {}", change_line(c, owner, USER)?));
    }
    Ok(out)
}

pub fn render_day(d: &Value, owner: &Value) -> R<String> {
    let mut out = vec![format!("## 하루 기록 ({})", text(d, "date")?)];
    section("끝낸 일", bullets(at(d, "done")?, owner)?, &mut out);
    section("안 끝난 일", bullets(at(d, "open")?, owner)?, &mut out);
    section("일정", bullets(at(d, "events")?, owner)?, &mut out);
    section("메모", bullets(at(d, "notes")?, owner)?, &mut out);
    section("바뀐 기록", changes_lines(d, owner)?, &mut out);
    Ok(out.join("\n"))
}

pub fn render_journal(d: &Value, owner: &Value) -> R<String> {
    let j = at(d, "journal")?;
    let mut out = vec![format!("## 저널 ({})", text(d, "date")?)];
    section("한 일", bullets(at(j, "done")?, owner)?, &mut out);
    section("남긴 말", bullets(at(j, "said")?, owner)?, &mut out);
    section("안 끝난 일", bullets(at(j, "open")?, owner)?, &mut out);
    Ok(out.join("\n"))
}

fn head_lines(p: &Value) -> R<Vec<String>> {
    let parent = at(p, "parent")?;
    let mut first = format!("- {} | {}", reference(p)?, subkind_word(at(p, "subkind")?)?);
    if yes(p, "type")? {
        first += &format!(" | 틀 {}", text(p, "type")?);
    }
    let due = at(p, "due")?;
    let mut out = vec![
        first,
        format!("- 상태: {} ({})", text(p, "status")?, text(p, "stage")?),
        format!("- 마감: {}", if truthy(due) { str_of(due) } else { "없음".to_owned() }),
        format!("- 요약: {}", shown("body", at(p, "summary")?, None)?),
        format!("- 별칭: {}", shown("aliases", at(p, "aliases")?, None)?),
        if truthy(parent) {
            format!("- 부모: {} | id {}", text(parent, "name")?, text(parent, "id")?)
        } else {
            "- 부모: 없음".to_owned()
        },
    ];
    out.extend(area_lines(p)?);
    Ok(out)
}

fn link_lines(links: &Value) -> R<Vec<String>> {
    let mut out = Vec::new();
    for (side, arrow) in [("out", "->"), ("in", "<-")] {
        for x in items(at(links, side)?)? {
            let target = at(x, "item")?;
            out.push(format!(
                "- {} {arrow} {} | id {} | 연결 {}",
                text(x, "label")?,
                text(target, "title")?,
                text(target, "id")?,
                text(x, "id")?
            ));
        }
    }
    Ok(out)
}

pub fn render_links(links: &Value) -> R<String> {
    let lines = link_lines(links)?;
    let mut out = vec![format!("## 연결 ({})", lines.len())];
    if lines.is_empty() {
        out.push("없음".to_owned());
    }
    out.extend(lines);
    Ok(out.join("\n"))
}

pub fn render_project(d: &Value) -> R<String> {
    let p = at(d, "project")?;
    let none = matches!(p, Value::Null);
    let mut out;
    if none {
        out = vec![format!("## 프로젝트 {INBOX}")];
    } else {
        let links = link_lines(at(d, "links")?)?;
        out = vec![format!("## 프로젝트 {}", text(p, "name")?)];
        out.extend(head_lines(p)?);
        section(&format!("연결 ({})", links.len()), links, &mut out);
    }
    let area = !none && is(at(p, "subkind")?, "area");
    for s in TASK_STATUSES {
        let rows = at(d, s)?;
        let total_v = get_key(d, &format!("{s}_total"))?.cloned().unwrap_or(Value::int(len(rows)?));
        let mut lines = Vec::new();
        for it in items(rows)? {
            let day = at(it, "day")?;
            let when = if truthy(day) { md(day)? } else { "날짜 없음".to_owned() };
            let tail = if area && yes(it, "project")? { format!(" | {}", text(it, "project")?) } else { String::new() };
            lines.push(format!("- {} | {when} | {}{tail}", text(it, "title")?, reference(it)?));
        }
        let total = num(&total_v)?;
        if total > len(rows)? {
            lines.push(format!("외 {}개", total - len(rows)?));
        }
        section(&format!("{} ({})", status_word(s).unwrap_or(s), str_of(&total_v)), lines, &mut out);
    }
    if area {
        for (title, key) in [("일정", "events"), ("메모", "notes"), ("작업일지", "journal")] {
            let rows = get_or(d, key)?;
            if truthy(rows) {
                section(&format!("{title} ({})", len(rows)?), bullets(rows, &Value::Null)?, &mut out);
            }
        }
    }
    Ok(out.join("\n"))
}

pub fn render_projects(rows: &Value) -> R<String> {
    let mut out = vec!["## 프로젝트".to_owned(), String::new()];
    let mut lines = Vec::new();
    for r in items(rows)? {
        let name = at(r, "name")?;
        let shown_name = if is(name, NO_PROJECT) { INBOX.to_owned() } else { str_of(name) };
        // 서랍은 할 일이 못 사는 노트 묶음이라 개수 대신 종류만 적는다
        if matches!(get_key(r, "subkind")?, Some(k) if is(k, "drawer")) {
            lines.push(format!("- {shown_name} | 서랍"));
            continue;
        }
        let counts: Vec<String> =
            TASK_STATUSES.iter().map(|s| Ok(format!("{} {}", status_word(s).unwrap_or(s), text(r, s)?))).collect::<R<_>>()?;
        lines.push(format!("- {shown_name} | {}", counts.join(" | ")));
    }
    if lines.is_empty() {
        lines.push("프로젝트 없음".to_owned());
    }
    out.extend(lines);
    Ok(out.join("\n"))
}

pub fn render_set(d: &Value) -> R<String> {
    let it = at(d, "item")?;
    let head = if yes(d, "replayed")? {
        "이미 반영된 요청이에요"
    } else if truthy(get_or(d, "area_added")?) {
        "영역을 붙였어요"
    } else if yes(d, "noop")? {
        "바뀐 것 없음"
    } else {
        "바꿨어요"
    };
    let mut out = vec![format!("## {head}")];
    out.extend(state(it)?);
    // 반복 할 일을 끝내 생긴 다음 회차(답에 있을 때만)
    if let Some(next) = get_key(d, "next")?.filter(|n| truthy(n)) {
        out.push(format!("- 다음 회차: id {} | {}", text(next, "id")?, text(next, "day")?));
    }
    let superseded = at(d, "superseded")?;
    if truthy(superseded) {
        out.push(String::new());
        out.push("요청한 값보다 나중 기록이 있어 지금 값은 요청과 달라요.".to_owned());
        for f in items(superseded)? {
            let f = s_of(f)?;
            let word = field_word(f).ok_or_else(|| crash(format!("KeyError: {f}")))?;
            out.push(format!("- 지금 {word}: {}", shown(f, at(it, f)?, Some(at(it, "kind")?))?));
        }
    }
    Ok(out.join("\n"))
}

pub fn render_conflict(it: &Value) -> R<String> {
    let mut out = vec![format!("## 바꾸지 않음: 버전이 달라요 (지금 v{})", text(it, "version")?)];
    out.extend(state(it)?);
    Ok(out.join("\n"))
}

pub fn render_capture(d: &Value) -> R<String> {
    let head = if yes(d, "replayed")? { "이미 남긴 기록이에요" } else { "남겼어요" };
    let mut out = vec![format!("## {head} (원문 #{})", text(d, "document_id")?)];
    for it in items(at(d, "items")?)? {
        let day = at(it, "day")?;
        out.push(format!(
            "- {} | {} | {} | {}",
            kind_word(at(it, "kind")?)?,
            text(it, "title")?,
            reference(it)?,
            if truthy(day) { md(day)? } else { "날짜 없음".to_owned() }
        ));
    }
    Ok(out.join("\n"))
}

/// `remember`. 비슷한 기억이 있으면 고치기(set)나 대체(remember --supersedes)를 고른다. 저절로 합치지 않는다.
pub fn render_remember(d: &Value) -> R<String> {
    let mut out = Vec::new();
    for it in items(at(d, "items")?)? {
        let tags = at(it, "tags")?;
        let wait = matches!(tags, Value::List(t) if t.iter().any(|x| matches!(x, Value::Str(s) if s == "확인필요")));
        let head = if yes(d, "replayed")? { "이미 남긴 기억이에요" } else { "기억을 남겼어요" };
        out.push(format!("## {head}: id {} | {}", text(it, "id")?, if wait { "제안(사용자 확인 전)" } else { "확인됨" }));
    }
    // 옛 서버는 supersedes 를 안 준다
    if let Some(old) = get_key(d, "supersedes")?.filter(|v| truthy(v)) {
        out.push(format!("대체할 기억: id {}. 새 기억이 확인되면 그 기억이 시작 안내에서 빠져요", str_of(old)));
    }
    let similar = items(at(d, "similar")?)?;
    if !similar.is_empty() {
        out.push("비슷한 기억(같은 뜻이면 고치거나, 낡았으면 remember 에 --supersedes <옛 id> 를 붙여 다시 남겨요):".to_owned());
        for s in similar {
            let state = if yes(s, "confirmed")? { "확인됨" } else { "제안" };
            out.push(format!("- id {} | {} | {} | {state}", text(s, "id")?, text(s, "title")?, text(s, "kind")?));
        }
    }
    Ok(out.join("\n"))
}

fn entangled_lines(rows: &Value) -> R<Vec<String>> {
    items(rows)?
        .iter()
        .map(|r| {
            let why = at(r, "why")?;
            let said = match why {
                Value::Str(w) if w == "event_on_other_item" => "이 원문의 기록이 바꾼 항목".to_owned(),
                Value::Str(w) if w == "project_of" => "이 원문의 프로젝트에 속한 항목".to_owned(),
                Value::Str(w) if w == "parent_of" => "이 원문의 프로젝트를 부모로 둔 하위 프로젝트".to_owned(),
                Value::Str(w) if w == "area_of" => "이 원문의 영역에 붙은 항목".to_owned(),
                w => str_of(w),
            };
            Ok(format!("- 얽힘: id {} | {said}", text(r, "item_id")?))
        })
        .collect()
}

fn id_list(v: &Value) -> R<String> {
    Ok(items(v)?.iter().map(|i| format!("id {}", str_of(i))).collect::<Vec<_>>().join(", "))
}

fn count_line(d: &Value, labels: &[(&str, &str)]) -> R<String> {
    let counts = at(d, "counts")?;
    let parts: Vec<String> = labels.iter().map(|(k, label)| Ok(format!("{label} {}", text(counts, k)?))).collect::<R<_>>()?;
    Ok(format!("- 행 수: {}", parts.join(" | ")))
}

pub fn render_purge(d: &Value) -> R<String> {
    let doc = text(d, "document_id")?;
    let head = if yes(d, "applied")? {
        format!("## 지웠어요 (원문 #{doc} | 지운 기록 {})", text(d, "purge_id")?)
    } else {
        format!("## 지우기 미리 보기 (원문 #{doc}): 아무것도 지우지 않았어요")
    };
    let ids = id_list(at(d, "items")?)?;
    let mut out = vec![head, format!("- 항목: {}", if ids.is_empty() { "없음" } else { &ids }), count_line(d, &PURGE_COUNTS)?];
    let mut lines = entangled_lines(at(d, "entangled")?)?;
    if lines.is_empty() {
        lines.push("- 얽힘: 없음".to_owned());
    }
    out.append(&mut lines);
    Ok(out.join("\n"))
}

pub fn render_purge_item(d: &Value) -> R<String> {
    let it = at(d, "item")?;
    let (title, id) = (text(it, "title")?, text(it, "id")?);
    let head = if yes(d, "applied")? {
        format!("## 지웠어요 ({title} #{id} | 지운 기록 {})", text(d, "purge_id")?)
    } else {
        format!("## 완전 삭제 미리 보기 ({title} #{id}): 아무것도 지우지 않았어요")
    };
    let mut out = vec![head, format!("- 항목: {}", id_list(at(d, "items")?)?)];
    if yes(d, "inside")? {
        out.push(format!("- 안의 항목: {}개", text(d, "inside")?));
    }
    if yes(d, "moved")? {
        out.push(format!("- 인박스로 옮길 항목: {}개", len(at(d, "moved")?)?));
    }
    let mut labels = PURGE_COUNTS.to_vec();
    labels.push(("documents", "원문"));
    out.push(count_line(d, &labels)?);
    Ok(out.join("\n"))
}

pub fn render_clear_history(d: &Value) -> R<String> {
    let n = at(d, "counts")?;
    let pid = get_or(d, "purge_id")?;
    let head = if truthy(pid) {
        format!("## 기록을 지웠어요 (지운 기록 {})", str_of(pid))
    } else {
        "## 기록 지우기 미리 보기: 아무것도 지우지 않았어요".to_owned()
    };
    Ok(format!(
        "{head}\n- 항목 {} | 지울 줄 {} | 줄인 줄 {} | 남는 줄 {} | 원문 {}",
        text(n, "items")?,
        text(n, "item_events")?,
        text(n, "trimmed")?,
        text(n, "kept")?,
        text(n, "documents")?
    ))
}

pub fn render_entangled(rows: &Value) -> R<String> {
    let mut out = vec!["## 지우지 않음: 얽힌 것이 있어요".to_owned()];
    out.extend(entangled_lines(rows)?);
    Ok(out.join("\n"))
}

fn part_line(it: &Value) -> R<Vec<String>> {
    let one = Value::int(1);
    let (part, parts) = (get_key(it, "body_part")?.unwrap_or(&one), get_key(it, "body_parts")?.unwrap_or(&one));
    if num(parts)? <= 1 {
        return Ok(vec![]);
    }
    let more = if num(part)? < num(parts)? {
        format!(" | 다음: engram-cli get {} --part {}", text(it, "id")?, num(part)? + 1)
    } else {
        String::new()
    };
    Ok(vec![String::new(), format!("({}/{}쪽{more})", str_of(part), str_of(parts))])
}

pub fn render_item(it: &Value, owner: &Value) -> R<String> {
    let mut lines = state(it)?.into_iter();
    let head = lines.next().unwrap_or_default();
    let mut out = vec![
        format!("## {} {}", kind_word(at(it, "kind")?)?, text(it, "title")?),
        format!("{head} | {}", who(at(it, "created_by")?, get_key(it, "said_by")?, owner, USER)),
    ];
    out.extend(lines);
    if yes(it, "body")? {
        out.push(String::new());
        out.push(s_of(at(it, "body")?)?.to_owned());
    }
    out.extend(part_line(it)?);
    Ok(out.join("\n"))
}

pub fn render_status(h: &Value) -> R<String> {
    let has = |k: &str| contains(h, &Value::str(k));
    let mut lines = Vec::new();
    if has("db")? {
        let db = at(h, "db")?;
        let word = if is(db, "up") {
            "켜짐".to_owned()
        } else if is(db, "down") {
            "내려감".to_owned()
        } else {
            str_of(db)
        };
        lines.push(format!("DB {word}"));
    }
    if has("functions")? && !yes(h, "functions")? {
        lines.push("DB 함수 실패".to_owned());
    }
    if has("writable")? {
        lines.push(if yes(h, "writable")? {
            "쓰기 됨".to_owned()
        } else {
            let why = get_or(h, "write_block_reason")?;
            if truthy(why) { format!("쓰기 안 됨 ({})", str_of(why)) } else { "쓰기 안 됨".to_owned() }
        });
    }
    if has("embed")? {
        lines.push(format!("의미 검색 {}", if yes(h, "embed")? { "켜짐" } else { "꺼짐" }));
    }
    if has("rerank")? {
        lines.push(format!("리랭커 {}", if yes(h, "rerank")? { "켜짐" } else { "꺼짐" }));
    }
    Ok(lines.join("\n"))
}

/// 찾기 품질 한 줄과 놓친 질의.
pub fn render_find_eval(d: &Value) -> R<String> {
    let mut out = vec![format!(
        "## 찾기 품질: 질의 {}개 | Recall@5 {} | 평균 {}ms | p95 {}ms",
        text(d, "n")?,
        text(d, "recall_at_5")?,
        text(d, "mean_ms")?,
        text(d, "p95_ms")?
    )];
    let ids = |v: &Value| -> R<String> { Ok(items(v)?.iter().map(|n| format!("#{}", str_of(n))).collect::<Vec<_>>().join(" ")) };
    for m in items(at(d, "misses")?)? {
        out.push(format!("- 놓침: {} | 기대 {} | 나옴 {}", text(m, "q")?, ids(at(m, "want")?)?, ids(at(m, "got")?)?));
    }
    Ok(out.join("\n"))
}

pub fn render_find(found: &Value) -> R<String> {
    let mut lines = Vec::new();
    // 영역으로 거른 답이면 맨 위에 그 영역 이름. 안 거르면 지금과 같다
    if let Some(a) = get_key(found, "area")?.filter(|a| truthy(a)) {
        lines.push(format!("## {} 안에서 찾음", text(a, "name")?));
    }
    if yes(found, "partial")? {
        lines.push("모델이 멈춰 키워드로 찾은 결과예요. 없다고 단정하지 마세요.".to_owned());
    }
    let rows = at(found, "rows")?;
    if !truthy(rows) {
        lines.push("없음".to_owned());
        return Ok(lines.join("\n"));
    }
    for r in items(rows)? {
        let dropped = if get_key(r, "status")?.is_some_and(|s| is(s, "cancelled")) { " | 취소" } else { "" };
        lines.push(format!("id {} | {}{dropped}{}", text(r, "item_id")?, text(r, "title")?, area_tail(r)?));
        lines.push(format!(
            "원문 #{} ({} | {}): {}",
            text(r, "document_id")?,
            said_word(at(r, "said_by")?)?,
            text(r, "actor")?,
            text(r, "excerpt")?
        ));
    }
    Ok(lines.join("\n"))
}

pub fn render_triage(rows: &Value) -> R<String> {
    if !truthy(rows) {
        return Ok("## 확인할 것 없음".to_owned());
    }
    let mut out = vec![format!("## 확인할 것 ({})", len(rows)?), String::new()];
    for (no, it) in items(rows)?.iter().enumerate() {
        let mut parts = vec![format!("{}. {}", no + 1, text(it, "title")?)];
        // 기억 제안이면 종류와 남긴 봇, 영역을 같이 보인다(옛 API 는 칸이 없다)
        if let Some(Value::Str(kind)) = get_key(it, "props")?.and_then(|p| get_key(p, "종류").ok().flatten()) {
            parts.push(format!("기억 {kind}"));
        }
        if let Some(Value::Str(by)) = get_key(it, "by")? {
            parts.push(format!("남김 {by}"));
        }
        if let Some(areas) = get_key(it, "areas")? {
            for a in items(areas)? {
                parts.push(format!("@{}", text(a, "name")?));
            }
        }
        for t in items(at(it, "tags")?)? {
            if !is(t, TRIAGE_TAG) {
                parts.push(s_of(t)?.to_owned());
            }
        }
        parts.push(reference(it)?);
        out.push(parts.join(" | "));
        if yes(it, "body")? {
            out.push(indent(s_of(&marked(it, "body")?)?, "   "));
        }
    }
    Ok(out.join("\n"))
}

/// `/items`: 노트·작업일지 한 줄씩. 날짜, 제목, 태그, 남긴 이름표, id.
pub fn render_items(d: &Value) -> R<String> {
    let (rows, total) = (items(at(d, "items")?)?, num(at(d, "total")?)?);
    if rows.is_empty() {
        return Ok("## 맞는 항목 없음".to_owned());
    }
    let cut = if total > rows.len() as i128 { format!(" 중 앞 {}개", rows.len()) } else { String::new() };
    let mut out = vec![format!("## 항목 {total}개{cut}")];
    for it in rows {
        let day = if truthy(at(it, "day")?) { text(it, "day")? } else { "날짜 없음".to_owned() };
        let mut parts = vec![format!("- {day}"), text(it, "title")?];
        let tags: Vec<String> = items(at(it, "tags")?)?.iter().map(str_of).collect();
        if !tags.is_empty() {
            parts.push(tags.join(", "));
        }
        parts.push(format!("{} | id {}", text(it, "created_by")?, text(it, "id")?));
        out.push(parts.join(" | "));
    }
    Ok(out.join("\n"))
}

pub fn render_made(d: &Value) -> R<String> {
    let head = if yes(d, "replayed")? { "이미 만든 프로젝트예요" } else { "만들었어요" };
    let mut out = vec![format!("## {head} (원문 #{})", text(d, "document_id")?)];
    out.extend(head_lines(at(d, "project")?)?);
    Ok(out.join("\n"))
}

pub fn render_head(p: &Value) -> R<String> {
    let mut out = vec![format!("## 프로젝트 {}", text(p, "name")?)];
    out.extend(head_lines(p)?);
    Ok(out.join("\n"))
}

pub fn render_unknown(body: &Value) -> R<String> {
    // 이름이 겹쳐 못 만든 것(alias_taken): 후보는 그 이름을 이미 쓰는 행이다. 프로젝트 행이 아니면(노트의 별칭) 항목 종류로 적는다
    if get_key(body, "error")?.is_some_and(|e| is(e, "alias_taken")) {
        let mut out = vec![format!("## 이미 있는 이름이에요: {}", plain(s_of(at(body, "name")?)?))];
        for c in items(at(body, "candidates")?)? {
            let word = match get_key(c, "subkind")? {
                Some(s @ Value::Str(_)) => subkind_word(s)?,
                _ => kind_word(at(c, "kind")?)?,
            };
            out.push(format!("- 쓰는 곳: {} | id {} | {word}", text(c, "name")?, text(c, "id")?));
        }
        return Ok(out.join("\n"));
    }
    let mut lines = Vec::new();
    for c in items(at(body, "candidates")?)? {
        lines.push(format!("- 후보: {} | id {} | {}", text(c, "name")?, text(c, "id")?, subkind_word(at(c, "subkind")?)?));
    }
    let (area, with) = (get_key(body, "area")?, get_key(body, "with")?);
    let (what, name) = match (area, with) {
        (Some(a), _) => ("영역이", a.clone()),
        (None, Some(w)) => ("사람이나 장소가", w.clone()),
        (None, None) => {
            let p = get_or(body, "project")?;
            ("프로젝트가", if truthy(p) { p.clone() } else { Value::str("--project 로 알려 주세요") })
        }
    };
    let mut out = vec![format!("## 그런 {what} 없어요: {}", plain(s_of(&name)?))];
    if lines.is_empty() {
        lines.push("후보 없음".to_owned());
    }
    out.extend(lines);
    Ok(out.join("\n"))
}

pub fn render_types(rows: &Value) -> R<String> {
    let mut out = Vec::new();
    for t in items(rows)? {
        let mut parts = vec![text(t, "name")?, kind_word(at(t, "kind")?)?.to_owned()];
        let subkinds = at(t, "subkinds")?;
        if truthy(subkinds) {
            parts.push(items(subkinds)?.iter().map(s_of).collect::<R<Vec<_>>>()?.join(", "));
        }
        parts.push(format!("v{}", text(t, "version")?));
        out.push(format!("- {}", parts.join(" | ")));
        let statuses = at(t, "statuses")?;
        if truthy(statuses) {
            let list: Vec<String> =
                items(statuses)?.iter().map(|s| Ok(format!("{}({})", text(s, "value")?, text(s, "stage")?))).collect::<R<_>>()?;
            out.push(format!("  상태: {}", list.join(", ")));
        }
        let props = at(t, "props")?;
        if truthy(props) {
            let list: Vec<String> = items(props)?
                .iter()
                .map(|p| {
                    let name = at(p, "name")?;
                    let label = get_key(p, "label")?.unwrap_or(name);
                    let head = if label != name {
                        format!("{}({}) [{}]", text(p, "label")?, text(p, "format")?, str_of(name))
                    } else {
                        format!("{}({})", str_of(name), text(p, "format")?)
                    };
                    Ok(head + if truthy(get_or(p, "hidden")?) { " 숨김" } else { "" })
                })
                .collect::<R<_>>()?;
            out.push(format!("  속성: {}", list.join(", ")));
        }
        if let Value::Str(body) = get_or(t, "body")?
            && !body.is_empty()
        {
            out.push(format!("  본문 틀: {}자", body.chars().count()));
        }
    }
    let mut all = vec!["## 틀".to_owned(), String::new()];
    if out.is_empty() {
        out.push("틀 없음".to_owned());
    }
    all.extend(out);
    Ok(all.join("\n"))
}

/// `needle in hay`.
pub fn contains(hay: &Value, needle: &Value) -> R<bool> {
    Ok(match (hay, needle) {
        (Value::Dict(m), Value::Str(k)) => m.contains_key(k),
        (Value::List(x), n) => x.contains(n),
        (Value::Str(h), Value::Str(n)) => h.contains(n.as_str()),
        _ => return Err(crash("TypeError: in")),
    })
}

fn daily_line(it: &Value, fields: &Value) -> R<String> {
    let props = at(it, "props")?;
    let mut parts = vec![format!("## {}", text(it, "title")?)];
    for f in items(fields)? {
        let name = at(f, "name")?;
        if contains(props, name)? {
            parts.push(format!("{} {}", text(f, "label")?, text(props, s_of(name)?)?));
        }
    }
    Ok(parts.join(" | "))
}

pub fn render_daily(d: &Value) -> R<String> {
    if let Value::List(rows) = d {
        if rows.is_empty() {
            return Ok("## 그날 기록 없음".to_owned());
        }
        let lines: Vec<String> = rows.iter().map(|r| daily_line(r, at(r, "fields")?)).collect::<R<_>>()?;
        let joined = lines.join("\n");
        return Ok(if joined.is_empty() { "## 그날 기록 없음".to_owned() } else { joined });
    }
    let fields = at(d, "fields")?;
    let mut out = vec![if yes(d, "noop")? { "## 이미 그대로예요".to_owned() } else { daily_line(at(d, "item")?, fields)? }];
    let was = at(d, "was")?;
    for f in items(fields)? {
        let name = at(f, "name")?;
        if contains(was, name)? {
            out.push(format!("- {} 바꿈, 전 값 {}", text(f, "label")?, text(was, s_of(name)?)?));
        }
    }
    let kept = at(d, "kept")?;
    for f in items(fields)? {
        if contains(kept, at(f, "name")?)? {
            out.push(format!("- {} 그대로 둠", text(f, "label")?));
        }
    }
    Ok(out.join("\n"))
}

fn day_at(n: i128) -> R<&'static str> {
    let i = if n <= 0 { n + 6 } else { n - 1 };
    usize::try_from(i).ok().and_then(|i| DAYS.get(i).copied()).ok_or_else(|| crash("IndexError: 요일"))
}

pub fn days_text(days: &Value) -> R<String> {
    if len(days)? == 7 {
        return Ok("매일".to_owned());
    }
    Ok(items(days)?.iter().map(|n| day_at(num(n)?)).collect::<R<Vec<_>>>()?.concat())
}

/// `date.fromisoformat(day).weekday()` 를 찾아 쓴 `f"{md(day)} {요일}"`.
fn when(day: &Value) -> R<String> {
    let shown = md(day)?;
    let s = s_of(day)?;
    let bad = || crash("ValueError: 날짜");
    let b = s.as_bytes();
    if !(b.len() == 10 && b[4] == b'-' && b[7] == b'-') || !s.bytes().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return Err(bad());
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<i64>().map_err(|_| bad());
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let last = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return Err(bad()),
    };
    if y < 1 || d < 1 || d > last {
        return Err(bad());
    }
    // 1970-01-01 은 목요일이다. 시민력 날짜를 날 수로 바꾼다
    let (yy, mm) = if m <= 2 { (y - 1, m + 12) } else { (y, m) };
    let days = 365 * yy + yy / 4 - yy / 100 + yy / 400 + (153 * (mm - 3) + 2) / 5 + d - 719_469;
    Ok(format!("{shown} {}", DAYS[(days + 3).rem_euclid(7) as usize]))
}

pub fn josa(word: &str, after_final: &str, after_vowel: &str) -> R<String> {
    let c = word.chars().last().ok_or_else(|| crash("IndexError: 빈 이름"))?;
    if !('가'..='힣').contains(&c) {
        let first: String = after_final.chars().take(1).collect();
        return Ok(if after_final == "으로" {
            format!("{word}({first}){after_vowel}")
        } else {
            format!("{word}{after_final}({after_vowel})")
        });
    }
    let last = (c as u32 - '가' as u32) % 28;
    let rieul = '갈' as u32 - '가' as u32;
    Ok(format!("{word}{}", if last != 0 && !(after_final == "으로" && last == rieul) { after_final } else { after_vowel }))
}

pub fn routine_key(routines: &Value, name: &str) -> R<Option<Value>> {
    let want = norm_name(name);
    for r in items(routines)? {
        if !is(at(r, "state")?, "ended") && norm_name(s_of(at(r, "label")?)?) == want {
            return Ok(Some(at(r, "key")?.clone()));
        }
    }
    Ok(None)
}

pub fn render_routine(d: &Value, a: &Ns) -> R<String> {
    let r = at(d, "routine")?;
    let label = text(r, "label")?;
    let days = days_text(at(r, "days")?)?;
    let name = a.str("name").unwrap_or_default();
    let leaf = a.str("leaf").unwrap_or_default();
    let lines = if yes(d, "noop")? {
        vec![format!("{label} 이미 그대로예요")]
    } else if leaf == "set" {
        let mut l = Vec::new();
        if a.on("new_name") {
            l.push(format!("{} {} 바꿈", josa(name, "을", "를")?, josa(&label, "으로", "로")?));
        }
        if a.on("days") {
            l.push(format!("{label} {} 바꿈, {}부터", josa(&days, "으로", "로")?, md(at(r, "since")?)?));
        }
        l
    } else {
        vec![match leaf {
            "add" => format!("{label} 더함 {days}"),
            "pause" => format!("{label} 쉼"),
            "resume" => format!("{label} 다시 {days}"),
            "remove" => format!("{label} 뺌, 지난 체크는 남음"),
            _ => return Err(crash("KeyError: leaf")),
        }]
    };
    let mut out = vec![format!("## 루틴 v{}", text(d, "version")?)];
    out.extend(lines.iter().map(|x| format!("- {x}")));
    Ok(out.join("\n"))
}

pub fn render_routine_check(d: &Value, a: &Ns) -> R<String> {
    let name = str_of(a.get("name"));
    let day = when(a.get("date"))?;
    let noop = yes(d, "noop")?;
    Ok(match (a.str("leaf") == Some("check"), noop) {
        (true, true) => format!("이미 체크돼 있어요 | {name} × {day}"),
        (true, false) => format!("{name} × {day}"),
        (false, true) => format!("이미 풀려 있어요 | {name} {day}"),
        (false, false) => format!("{name} 체크 풀림 {day}"),
    })
}

fn mark(cell: &Value) -> Option<&'static str> {
    match cell {
        Value::Str(s) => match s.as_str() {
            "done" => Some("×"),
            "due" => Some("•"),
            "missed" => Some("놓침"),
            "free" => Some("쉬는 날"),
            _ => None,
        },
        _ => None,
    }
}

pub fn render_routine_list(d: &Value, a: &Ns) -> R<String> {
    let routines = at(d, "routines")?;
    let mut lines = Vec::new();
    let mut out;
    if a.on("all") {
        for r in items(routines)? {
            if is(at(r, "state")?, "ended") {
                continue;
            }
            let plan = if is(at(r, "state")?, "paused") { "쉼".to_owned() } else { days_text(at(r, "days")?)? };
            lines.push(format!("- {} {plan}, {}부터 [{}]", text(r, "label")?, md(at(r, "since")?)?, text(r, "key")?));
        }
        out = vec![if yes(d, "version")? { format!("## 루틴 v{}", text(d, "version")?) } else { "## 루틴".to_owned() }];
    } else {
        for r in items(routines)? {
            let cell = items(at(r, "cells")?)?.first().ok_or_else(|| crash("IndexError: cells"))?;
            if let Some(m) = mark(cell) {
                lines.push(format!("- {m} {}", text(r, "label")?));
            }
        }
        out = vec![format!("## 루틴 {}", when(at(d, "from")?)?)];
    }
    if lines.is_empty() {
        lines.push("없음".to_owned());
    }
    out.append(&mut lines);
    Ok(out.join("\n"))
}

pub fn render_tags(d: &Value) -> R<String> {
    let tags = at(d, "tags")?;
    let mut out = vec![format!("## 태그 {}개", len(tags)?)];
    for t in items(tags)? {
        out.push(format!("- {} | {}{}", text(t, "tag")?, text(t, "n")?, if yes(t, "protected")? { " | 보호" } else { "" }));
    }
    let aliases = at(d, "aliases")?;
    if truthy(aliases) {
        out.push("\n### 합친 이름".to_owned());
        for x in items(aliases)? {
            out.push(format!("- {} -> {}", text(x, "alias")?, text(x, "tag")?));
        }
    }
    Ok(out.join("\n"))
}

/// 거절 장부. 이름표가 없는 줄은 설정에 없는 이름표이거나 이름표 없이 온 쓰기다.
/// 조용한 변경. 낡은 지식 노트 수 한 줄, 그 아래 칸 채우기가 본문을 바꾼 횟수를 하루 한 줄(최근 날이 위).
pub fn render_drift(d: &Value) -> R<String> {
    let mut out = vec![
        format!("## 지난 {}일 조용한 변경", text(d, "days")?),
        format!("30일 넘게 안 고친 지식 노트: {}개", text(d, "old_knowledge")?),
    ];
    for r in items(at(d, "rows")?)? {
        out.push(format!("- {} | 칸 채우기가 본문 바꿈 {}번", text(r, "day")?, text(r, "fills")?));
    }
    Ok(out.join("\n"))
}

pub fn render_rejects(d: &Value) -> R<String> {
    let who = |r: &Value| -> R<String> {
        Ok(if matches!(at(r, "actor")?, Value::Null) { "이름표 없음".to_owned() } else { text(r, "actor")? })
    };
    let mut out = vec![format!("## 지난 {}일 거절 {}건", text(d, "days")?, text(d, "total")?)];
    let by = at(d, "by")?;
    if !truthy(by) {
        out.push("없음".to_owned());
        return Ok(out.join("\n"));
    }
    for b in items(by)? {
        out.push(format!("- {} | {} | {}", text(b, "reason")?, who(b)?, text(b, "n")?));
    }
    out.push("\n### 최근".to_owned());
    for r in items(at(d, "recent")?)? {
        let rule = if matches!(at(r, "rule")?, Value::Null) { String::new() } else { format!("({})", text(r, "rule")?) };
        out.push(format!(
            "- {} | {} {} | {} {}{} | {}",
            text(r, "at")?,
            text(r, "method")?,
            text(r, "path")?,
            text(r, "status")?,
            text(r, "reason")?,
            rule,
            who(r)?
        ));
    }
    Ok(out.join("\n"))
}

/// 찾기 걸린 시간. 하루 한 줄, 최근 날이 위.
pub fn render_find_times(d: &Value) -> R<String> {
    let mut out = vec![format!("## 지난 {}일 찾기 시간", text(d, "days")?)];
    let rows = at(d, "rows")?;
    if !truthy(rows) {
        out.push("없음".to_owned());
    }
    for r in items(rows)? {
        out.push(format!(
            "- {} | {}건 | p50 {}ms | p95 {}ms | 순위 p50 {}ms",
            text(r, "day")?,
            text(r, "n")?,
            text(r, "p50")?,
            text(r, "p95")?,
            text(r, "rank_p50")?
        ));
    }
    Ok(out.join("\n"))
}

pub fn render_tag_op(d: &Value) -> R<String> {
    if yes(d, "applied")? {
        return Ok(format!(
            "## 바꿨어요 (작업 {} | 항목 {}개)\n되돌리려면 engram-cli tag undo {} --actor <주인>",
            text(d, "op_id")?,
            text(d, "count")?,
            text(d, "op_id")?
        ));
    }
    let mut out = vec![format!("## 미리 보기: 항목 {}개가 바뀌어요. 아무것도 바꾸지 않았어요", text(d, "count")?)];
    for t in items(at(d, "samples")?)? {
        out.push(format!("- {}", str_of(t)));
    }
    Ok(out.join("\n"))
}

/// 한 줄로 줄이고 숨은 글자를 드러낸다. 다른 봇이 쓴 글이 지시처럼 읽히지 않게 한다.
pub fn one_line(s: &Value, top: usize) -> String {
    let raw = if truthy(s) { str_of(s) } else { String::new() };
    let flat = plain(&py::split(&raw).join(" "));
    if flat.chars().count() <= top {
        return flat;
    }
    let mut cut: String = flat.chars().take(top.saturating_sub(3)).collect();
    cut.push_str("...");
    cut
}

/// `reason(e)`.
pub fn reason(body: &Value) -> R<String> {
    let mut parts = Vec::new();
    for k in ["error", "rule", "detail"] {
        if contains(body, &Value::str(k))? {
            parts.push(text(body, k)?);
        }
    }
    Ok(parts.join(" | "))
}

/// 표의 마지막 칸. 명령마다 답을 글로 바꾼다.
pub fn render(name: &str, d: &Value, a: &Ns, owner: &Value) -> R<String> {
    Ok(match name {
        "today" => render_today(d, owner)?,
        "set" | "project set" => render_set(d)?,
        "capture" => render_capture(d)?,
        "remember" => render_remember(d)?,
        "day" => render_day(d, owner)?,
        "journal" => render_journal(d, owner)?,
        "project show" => render_project(d)?,
        "project new" => render_made(d)?,
        "projects" => render_projects(d)?,
        "resolve" => render_head(d)?,
        "alias add" => format!("## 별칭을 붙였어요: {} -> id {}", text(d, "alias")?, text(d, "id")?),
        "alias rm" => format!("## 별칭을 뗐어요: {} -> id {}", text(d, "alias")?, text(d, "id")?),
        "link add" => format!("## 이었어요 (연결 {})", text(d, "id")?),
        "link rm" => format!("## 끊었어요 (연결 {})", text(d, "id")?),
        "links" => render_links(d)?,
        "types" => render_types(d)?,
        "type put" => format!("## 틀 {} v{}", text(d, "name")?, text(d, "version")?),
        "type body" => {
            format!("## 틀 {} 본문 틀을 {}", a.str("name").unwrap_or_default(), if a.on("clear") { "뗐어요" } else { "정했어요" })
        }
        "daily" => render_daily(d)?,
        "routine add" | "routine set" | "routine pause" | "routine resume" | "routine remove" => render_routine(d, a)?,
        "routine check" | "routine uncheck" => render_routine_check(d, a)?,
        "routine list" => render_routine_list(d, a)?,
        "triage" => render_triage(d)?,
        "find" | "search" => render_find(d)?,
        "items" => render_items(d)?,
        "find-eval" => render_find_eval(d)?,
        "get" => render_item(d, owner)?,
        "status" => render_status(d)?,
        "agenda" => render_agenda(d)?,
        "todos" => render_todos(d)?,
        "brief" if a.on("start") => render_brief_start(d)?,
        "brief" => render_brief(d)?,
        "purge" => render_purge(d)?,
        "purge-item" => render_purge_item(d)?,
        "clear-history" => render_clear_history(d)?,
        "drift" => render_drift(d)?,
        "tags" => render_tags(d)?,
        "rejects" => render_rejects(d)?,
        "find-times" => render_find_times(d)?,
        "tag rename" | "tag merge" | "tag delete" | "tag add" => render_tag_op(d)?,
        "tag undo" => format!("## 되돌렸어요 (항목 {}개)", text(d, "count")?),
        "purge-switch" => format!("## 지우기 스위치를 {}", if yes(d, "purge_open")? { "켰어요" } else { "껐어요" }),
        #[cfg(feature = "work")]
        _ if name.starts_with("work ") => crate::work::render(name, d)?,
        #[cfg(feature = "manuscript")]
        _ if name.starts_with("ms ") => crate::ms::render(name, d)?,
        _ => return Err(crash(format!("모르는 명령: {name}"))),
    })
}
