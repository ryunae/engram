//! 항목 동작의 API 요청: 본문·고정·받기·작업일지·노트·일정·반복 회차.

use super::*;

pub(super) fn entry<'a>(c: &'a Changes, k: &str) -> R<&'a Value> {
    c.get(k).ok_or_else(|| crash(format!("KeyError: {k}")))
}

pub(super) fn source(e: &Edit) -> Value {
    Value::Str(format!("dashboard:{}", str_of(&e.request_id)))
}

pub(super) fn merged(start: Vec<(&str, Value)>, c: &Changes) -> Value {
    let mut out: Changes = start.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    out.extend(c.iter().map(|(k, v)| (k.clone(), v.clone())));
    Value::Dict(out)
}

/// 미연결 언급 잇기(`mlink`). 읽은 본문에서 이름(`mention`)을 링크 없이 적은 첫 자리를 `[[name]]` 으로 바꾼 본문만 보낸다.
/// 바꿀 자리가 없거나 화면에서 고칠 수 없는 긴 본문이면 `no_mention`. 화면이 본 판과 다르면 `version_conflict`.
pub fn mention_link(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    let name = s_of(entry(&e.changes, "mention")?)?.to_owned();
    if !crate::pages::whole_body(item)? {
        return Err(Refused::new("no_mention").into());
    }
    let body = match get(item, "body")? {
        Value::Str(b) => b.as_str(),
        _ => "",
    };
    // 그새 판이 바뀌었으면 바꿀 자리를 새 본문에서 다시 고르지 않는다(같은 본문이면 API 가 판을 보지 않고 그대로 두므로 여기서 막는다)
    if !same(get(item, "version")?, &e.version) {
        return Err(Refused::new("version_conflict").into());
    }
    let Some(next) = crate::mdhtml::mention_spot(body, &name) else { return Err(Refused::new("no_mention").into()) };
    e.changes = [("body".to_owned(), Value::Str(next))].into_iter().collect();
    Ok(e)
}

/// 노트 옛 판의 「이 판으로 되돌리기」. 본문만 `to` 판의 것으로 바꾼다. 옛 본문은 API 가 DB 에서 읽어 넣는다.
/// 화면이 본 판과 다르면 version_conflict 로 아무것도 바꾸지 않는다.
pub(super) fn body_back(e: &Edit, owner: &str) -> R<Api> {
    Ok((
        "PUT",
        "/item",
        Value::dict([
            ("actor", Value::str(owner)),
            ("id", e.id.clone()),
            ("expected_version", e.version.clone()),
            ("changes", Value::Dict(Changes::new())),
            ("body_from_version", entry(&e.changes, "to")?.clone()),
        ]),
    ))
}

/// 노트 「고정」과 「고정 해제」. 태그 「고정」만 붙이거나 뗀다. 지금 태그는 API 가 DB 에서 읽으므로 다른 태그는 그대로다.
pub(super) fn pin_to(e: &Edit, owner: &str, on: bool) -> R<Api> {
    Ok((
        "PUT",
        "/item",
        Value::dict([
            ("actor", Value::str(owner)),
            ("id", e.id.clone()),
            ("expected_version", e.version.clone()),
            ("changes", Value::Dict(Changes::new())),
            ("pin", Value::Bool(on)),
        ]),
    ))
}

pub(super) fn pin(e: &Edit, owner: &str) -> R<Api> {
    pin_to(e, owner, true)
}

pub(super) fn unpin(e: &Edit, owner: &str) -> R<Api> {
    pin_to(e, owner, false)
}

pub(super) fn put_item(e: &Edit, owner: &str) -> R<Api> {
    let renamed = |k: &str| match k {
        "tag_list" => "tags".to_owned(),
        "starts" => "starts_at".to_owned(),
        "ends" => "ends_at".to_owned(),
        k => k.to_owned(),
    };
    let changes = e.changes.iter().map(|(k, v)| (renamed(k), v.clone())).collect();
    Ok((
        "PUT",
        "/item",
        Value::dict([
            ("actor", Value::str(owner)),
            ("id", e.id.clone()),
            ("expected_version", e.version.clone()),
            ("changes", Value::Dict(changes)),
        ]),
    ))
}

/// 노트·일정 고치기: 시각과 끝 날짜는 일정만, 날짜는 일정에서 지울 수 없고, 끝 날짜는 날짜보다 앞설 수 없다.
/// 하루 일정이면 끝 시각이 시작보다 늦어야 한다(바꾸지 않은 쪽은 지금 값). 여러 날 일정은 시각끼리 비교하지 않는다.
/// 반복(일정만)은 글을 규칙으로 바꿔 보낸다. 「이 날만」 뺀 날은 규칙을 고쳐도 남긴다. 반복의 끝 날짜는 날짜보다 앞설 수 없다.
pub fn item_fits(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    let event = is(at(item, "kind")?, "event");
    let start = |c: &Changes| -> R<Option<Date>> {
        Ok(match c.get("day").unwrap_or(get(item, "day")?) {
            Value::Str(d) => Date::parse(d),
            _ => None,
        })
    };
    if let Some(text) = e.changes.get("repeat").cloned() {
        let kept = if event { get(item, "repeat")? } else { &Value::Null };
        let rule = match (&text, start(&e.changes)?) {
            _ if !event => return Err(Refused::bad("repeat").into()),
            (Value::Str(t), Some(day)) => repeat::parse(t, day).map_err(|()| Refused::bad("repeat"))?,
            (Value::Null, _) => None,
            _ => return Err(Refused::bad("repeat").into()),
        };
        let rule = match rule {
            Some(r) => repeat::with_skip(&r.value(), repeat::skipped(kept)).ok_or_else(|| Refused::bad("repeat"))?,
            None => Value::Null,
        };
        e.changes.insert("repeat".to_owned(), rule);
    } else if event
        && e.changes.contains_key("day")
        && let Value::Dict(rule) = get(item, "repeat")?
        && let (Some(Value::Str(until)), Some(day)) = (rule.get("until"), start(&e.changes)?)
        && Date::parse(until).is_some_and(|u| u < day)
    {
        // 반복이 끝난 뒤로 날짜를 옮기면 회차가 하나도 없다
        return Err(Refused::bad("day").into());
    }
    let c = &e.changes;
    if event && c.get("body").is_some_and(|b| matches!(b, Value::Str(t) if chars(t) > LOG_MAX)) {
        return Err(Refused::bad("body").into());
    }
    if !event && (c.contains_key("starts") || c.contains_key("ends") || c.contains_key("end_day") || c.contains_key("tz")) {
        let field = ["starts", "ends", "end_day", "tz"].into_iter().find(|k| c.contains_key(*k)).unwrap_or("ends");
        return Err(Refused::bad(field).into());
    }
    if event && matches!(c.get("day"), Some(Value::Null)) {
        return Err(Refused::bad("day").into());
    }
    // (item.get("starts_at") or "")[:5] or None
    let now = |k: &str| -> R<Value> {
        let v = get(item, k)?;
        let cut = if truthy(v) { py::slice(s_of(v)?, 0, 5) } else { String::new() };
        Ok(if cut.is_empty() { Value::Null } else { Value::Str(cut) })
    };
    let (kept_start, kept_end) = (now("starts_at")?, now("ends_at")?);
    let start = c.get("starts").unwrap_or(&kept_start);
    let end = c.get("ends").unwrap_or(&kept_end);
    // 여러 날 일정은 끝 날짜가 시작 날짜보다 뒤라 시각끼리 비교하지 않는다
    let day = c.get("day").unwrap_or(get(item, "day")?);
    let last = c.get("end_day").unwrap_or(get(item, "end_day")?);
    if event && let (Value::Str(last), Value::Str(day)) = (last, day) {
        if last < day {
            return Err(Refused::bad("end_day").into());
        }
        if last > day {
            return Ok(e);
        }
    }
    if event
        && let Value::Str(end) = end
        && !matches!(start, Value::Str(start) if end > start)
    {
        return Err(Refused::bad("ends").into());
    }
    Ok(e)
}

pub(super) fn capture_body(e: &Edit, owner: &str, text: Value, item: Value) -> R<Api> {
    Ok((
        "POST",
        "/capture",
        Value::dict([
            ("actor", Value::str(owner)),
            ("source_key", source(e)),
            ("said_by", Value::str("user")),
            ("text", text),
            ("items", Value::List(vec![item])),
        ]),
    ))
}

/// `item.pop("text", None) or item["title"]` 뒤의 `{"kind": kind, **item}`.
pub(super) fn capture_item(e: &Edit, owner: &str, kind: &str) -> R<Api> {
    let mut c = e.changes.clone();
    let text = c.shift_remove("text").filter(truthy);
    let text = match text {
        Some(t) => t,
        None => entry(&c, "title")?.clone(),
    };
    capture_body(e, owner, text, merged(vec![("kind", Value::str(kind))], &c))
}

pub(super) fn capture(e: &Edit, owner: &str) -> R<Api> {
    capture_item(e, owner, "task")
}

/// 틀 항목 표의 「+ 새 항목」 줄: 그 틀의 항목 하나(`{kind, type, title, day?, props?}`). 원문은 제목이다.
pub(super) fn type_item(e: &Edit, owner: &str) -> R<Api> {
    let mut e = e.clone();
    let kind = str_of(entry(&e.changes, "kind")?);
    e.changes.shift_remove("kind");
    capture_item(&e, owner, &kind)
}

/// 루틴과 원고 글은 제 화면이 따로 만든다. 표에 줄을 안 내는 것과 별개로 여기서도 막는다(프로젝트 틀은 `kind` 검사와 API 가 막는다).
pub(super) fn type_item_fits(c: &Changes) -> Result<(), Refused> {
    if c.get("type").is_some_and(|t| is(t, ROUTINE) || is(t, MS_TYPE)) {
        return Err(Refused::bad("type"));
    }
    Ok(())
}

/// 「계속」: 그 프로젝트에 작업일지 한 줄을 남겨 마지막 기록을 오늘로 만든다.
pub(super) fn keep(e: &Edit, owner: &str) -> R<Api> {
    let note = entry(&e.changes, "journal")?;
    let item = Value::dict([
        ("kind", Value::str("log")),
        ("title", note.clone()),
        ("project_id", e.id.clone()),
        ("tags", Value::List(vec![Value::str(JOURNAL)])),
    ]);
    capture_body(e, owner, note.clone(), item)
}

/// 「작업일지 남기기」: 글 그대로를 원문으로, 첫 줄을 제목으로 하는 작업일지(log) 하나.
pub(super) fn log_note(e: &Edit, owner: &str) -> R<Api> {
    let c = &e.changes;
    let mut item = vec![
        ("kind", Value::str("log")),
        ("title", entry(c, "title")?.clone()),
        ("body", entry(c, "body")?.clone()),
        ("tags", Value::List(vec![Value::str(JOURNAL)])),
        ("project_id", entry(c, "project_id")?.clone()),
    ];
    if let Some(a) = c.get("areas").filter(|a| truthy(a)) {
        item.push(("areas", a.clone()));
    }
    capture_body(e, owner, entry(c, "log")?.clone(), merged(item, &Changes::new()))
}

/// 글을 제목과 본문으로. 제목은 첫 줄(LOG_TITLE 자에서 자름), 본문은 첫 줄이 잘리지 않았으면 나머지 줄, 잘렸으면 글 전체.
pub(super) fn split_text(text: &str) -> (String, String) {
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let first = py::strip(first);
    if chars(first) > LOG_TITLE {
        let cut = py::slice(first, 0, LOG_TITLE - 3);
        return (format!("{}...", py::strip_end(&cut)), py::strip(text).to_owned());
    }
    (first.to_owned(), py::strip(rest).to_owned())
}

/// 노트 페이지의 「노트 남기기」. 날짜는 API 가 오늘로 채운다.
pub(super) fn note(e: &Edit, owner: &str) -> R<Api> {
    let log = entry(&e.changes, "log")?;
    let (title, body) = split_text(s_of(log)?);
    let mut item = vec![
        ("kind", Value::str("note")),
        ("title", Value::Str(title)),
        ("body", Value::Str(body)),
        ("tags", e.changes.get("tags").cloned().unwrap_or(Value::List(Vec::new()))),
    ];
    // 편집기(/notes/new)의 옆 칸이 고른 프로젝트와 날짜. 없으면 인박스, 오늘이다
    for k in ["project_id", "day"] {
        if let Some(v) = e.changes.get(k) {
            item.push((k, v.clone()));
        }
    }
    capture_body(e, owner, log.clone(), merged(item, &Changes::new()))
}

/// 일정 더하기 칸. 시각이 없으면 종일 일정이다. 반복 글(「매주 월」)은 규칙으로 바꿔 보낸다(event_fits 가 먼저 읽어 본다).
pub(super) fn event(e: &Edit, owner: &str) -> R<Api> {
    let mut e = e.clone();
    if let Some(text) = e.changes.shift_remove("repeat")
        && let Some(rule) = new_rule(&text, e.changes.get("day")).map_err(|()| crash("ValueError: repeat"))?
    {
        e.changes.insert("repeat".to_owned(), rule);
    }
    capture_item(&e, owner, "event")
}

/// 새 일정의 반복 글을 규칙으로. 글이 없거나 「없음」이면 `Ok(None)`.
pub(super) fn new_rule(text: &Value, day: Option<&Value>) -> Result<Option<Value>, ()> {
    let (Value::Str(text), Some(Value::Str(day))) = (text, day) else {
        return if matches!(text, Value::Null) { Ok(None) } else { Err(()) };
    };
    Ok(repeat::parse(text, Date::parse(day).ok_or(())?)?.map(|r| r.value()))
}

pub(super) fn occ_day(e: &mut Edit) -> Result<String, Refused> {
    match e.changes.shift_remove("day") {
        Some(Value::Str(d)) => Ok(d),
        _ => Err(Refused::bad("day")),
    }
}

/// 반복 일정의 「이 날만 제외」(skip)와 뺀 날 「되살리기」(unskip). 그 날을 규칙의 skip 에 넣거나 뺀 규칙을 통째로 보낸다.
/// 버전은 달력이 모르니 손잡이가 읽은 항목의 값으로 채운다. 반복이 아닌 일정과 첫 날짜보다 앞선 날은 거절한다.
pub fn for_skip(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    let day = occ_day(&mut e)?;
    let rule = get(item, "repeat")?;
    let mut days = repeat::skipped(rule);
    if e.op == "unskip" {
        days.retain(|d| *d != day);
    } else {
        if !matches!(get(item, "day")?, Value::Str(first) if first.as_str() <= day.as_str()) {
            return Err(Refused::bad("day").into());
        }
        days.push(day);
    }
    let rule = repeat::with_skip(rule, days).ok_or_else(|| Refused::bad("day"))?;
    e.changes.insert("repeat".to_owned(), rule);
    e.version = at(item, "version")?.clone();
    Ok(e)
}

/// 반복 일정의 「이 날만 수정」 앞 절반: 그 회차와 같은 한 번짜리 일정을 새로 만든다(제목·시각·길이·본문·태그·프로젝트).
/// 뒤 절반은 화면이 이어서 보내는 skip 이다. 만들기가 먼저라 중간에 끊겨도 일정이 사라지지 않는다(그날 둘로 보일 뿐이다).
pub fn for_detach(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    let day = occ_day(&mut e)?;
    let (Value::Dict(_), Value::Str(first), Some(on)) = (get(item, "repeat")?, get(item, "day")?, Date::parse(&day)) else {
        return Err(Refused::bad("day").into());
    };
    let Some(first) = Date::parse(first).filter(|f| *f <= on) else { return Err(Refused::bad("day").into()) };
    let mut c = Changes::new();
    c.insert("title".to_owned(), at(item, "title")?.clone());
    c.insert("day".to_owned(), Value::Str(day));
    for k in ["starts_at", "ends_at"] {
        if let Value::Str(t) = get(item, k)? {
            c.insert(k.to_owned(), Value::Str(py::slice(t, 0, 5)));
        }
    }
    if let Value::Str(last) = get(item, "end_day")?
        && let Some(last) = Date::parse(last).filter(|l| *l > first)
    {
        c.insert("end_day".to_owned(), Value::Str(on.plus(last.since(first)).iso()));
    }
    // 쪽으로 나뉜 긴 본문은 첫 쪽만 와 있어 옮기지 않는다
    let whole = matches!(get(item, "body_parts")?, Value::Null) || same(get(item, "body_parts")?, &Value::int(1));
    if whole
        && let Value::Str(body) = get(item, "body")?
        && !body.is_empty()
    {
        c.insert("body".to_owned(), Value::Str(body.clone()));
    }
    if truthy(get(item, "tags")?) {
        c.insert("tags".to_owned(), get(item, "tags")?.clone());
    }
    if truthy(get(item, "tz")?) {
        c.insert("tz".to_owned(), get(item, "tz")?.clone());
    }
    if truthy(get(item, "project_id")?) {
        c.insert("project_id".to_owned(), get(item, "project_id")?.clone());
    }
    e.changes = c;
    Ok(e)
}

/// 떼어 낸 회차를 한 번짜리 일정으로 넣는다. 칸은 for_detach 가 채웠다.
pub(super) fn detach(e: &Edit, owner: &str) -> R<Api> {
    capture_item(e, owner, "event")
}
