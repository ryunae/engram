//! 프로젝트, 틀 칸, 루틴 동작의 API 요청과 맞는지 보기.

use super::*;

/// 프로젝트 페이지의 「고치기」: 바뀐 칸만 PUT /item 으로(이름→title, 마감→day, 요약→body).
pub(super) fn project_set(e: &Edit, owner: &str) -> R<Api> {
    let mut changes = Changes::new();
    for (k, v) in &e.changes {
        let to = match k.as_str() {
            "pname" => "title",
            "status" => "status",
            "due" => "day",
            "summary" => "body",
            "props" => "props",
            k => return Err(crash(format!("KeyError: {k}"))),
        };
        changes.insert(to.to_owned(), v.clone());
    }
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

/// 사람, 장소 페이지의 「소속」(행 번호)과 「메모」, 프로젝트 페이지의 「저장소」: 그 칸만 바꿔 props 를 통째로 보낸다(PUT /item 의 props 는 갈아 끼운다).
/// 빈 값은 칸을 뺀다. 읽은 판과 보낸 판이 다르면 서버가 version_conflict 로 막으므로 그새 바뀐 다른 칸을 덮지 않는다.
pub fn for_org(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    let asked: Vec<(&str, Value)> = [("org", crate::pages::ORG), ("memo", crate::pages::MEMO), ("repos", crate::pages::REPOS)]
        .into_iter()
        .filter_map(|(k, name)| e.changes.shift_remove(k).map(|v| (name, v)))
        .collect();
    if asked.is_empty() {
        return Ok(e);
    }
    let mut props = match get(item, "props")? {
        Value::Dict(m) => m.clone(),
        _ => IndexMap::new(),
    };
    for (name, v) in asked {
        if matches!(&v, Value::Null) || is(&v, "") {
            props.shift_remove(name);
        } else {
            props.insert(name.to_owned(), v);
        }
    }
    e.changes.insert("props".to_owned(), Value::Dict(props));
    Ok(e)
}

/// /projects 의 「새 프로젝트」. 상태는 API 가 그 종류의 첫 상태(계획중)로 채운다.
/// 틀(`type`)은 줄 때만 보낸다(/write 의 「원고」).
pub(super) fn project_new(e: &Edit, owner: &str) -> R<Api> {
    let mut body = Value::dict([
        ("actor", Value::str(owner)),
        ("source_key", source(e)),
        ("name", entry(&e.changes, "pname")?.clone()),
        ("subkind", e.changes.get("subkind").cloned().unwrap_or(Value::str("project"))),
    ]);
    if let Value::Dict(d) = &mut body {
        for k in ["type", "parent"] {
            if let Some(v) = e.changes.get(k) {
                d.insert(k.to_owned(), v.clone());
            }
        }
    }
    Ok(("POST", "/project", body))
}

/// 일정 더하기: 끝 날짜는 시작 날짜와 같거나 뒤다. 여러 날 일정은 시각끼리 비교하지 않는다. 반복 글은 읽혀야 한다.
pub(super) fn event_fits(c: &Changes) -> Result<(), Refused> {
    if let Some(text) = c.get("repeat")
        && new_rule(text, c.get("day")).is_err()
    {
        return Err(Refused::bad("repeat"));
    }
    if let (Some(Value::Str(last)), Some(Value::Str(day))) = (c.get("end_day"), c.get("day")) {
        if last < day {
            return Err(Refused::bad("end_day"));
        }
        if last > day {
            return Ok(());
        }
    }
    if let Some(ends) = c.get("ends_at") {
        let later = matches!((ends, c.get("starts_at")), (Value::Str(a), Some(Value::Str(b))) if a > b);
        if !later {
            return Err(Refused::bad("ends_at"));
        }
    }
    Ok(())
}

/// 항목 페이지의 「막힘 종류」: wkind 를 작업 칸 kind 로 바꿔 props 를 통째로 보낸다(PUT /item 의 props 는 갈아 끼운다).
/// 읽은 판과 보낸 판이 다르면 서버가 version_conflict 로 막으므로 남의 칸을 덮지 않는다. 막힌 일에만 쓴다.
pub fn for_work_kind(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    let Some(kind) = e.changes.shift_remove("wkind") else { return Ok(e) };
    // 그새 판이 바뀌었으면 그대로 보내 서버의 version_conflict 를 받는다(화면이 새 값을 보여 준다)
    if !is(get(item, "status")?, "blocked") && same(get(item, "version")?, &e.version) {
        return Err(Refused::bad("wkind").into());
    }
    let mut props = match get(item, "props")? {
        Value::Dict(m) => m.clone(),
        _ => IndexMap::new(),
    };
    if is(&kind, "") {
        props.shift_remove("kind");
    } else {
        props.insert("kind".to_owned(), kind);
    }
    e.changes.insert("props".to_owned(), Value::Dict(props));
    Ok(e)
}

/// 틀 항목 표의 칸 하나: 읽은 props 에 그 칸만 바꿔 통째로 보낸다(PUT /item 의 props 는 갈아 끼운다). 빈 글과 빈 목록은 칸을 뺀다.
/// 읽은 판과 보낸 판이 다르면 서버가 version_conflict 로 막으므로 그새 바뀐 다른 칸을 덮지 않는다.
pub fn for_cell(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    let name = s_of(entry(&e.changes, "name")?)?.to_owned();
    let value = entry(&e.changes, "value")?.clone();
    let mut props = match get(item, "props")? {
        Value::Dict(m) => m.clone(),
        _ => IndexMap::new(),
    };
    if is(&value, "") || matches!(&value, Value::List(l) if l.is_empty()) {
        props.shift_remove(&name);
    } else {
        props.insert(name, value);
    }
    e.changes = [("props".to_owned(), Value::Dict(props))].into_iter().collect();
    Ok(e)
}

/// 할 일에서 쓰면 그 할 일의 프로젝트에 넣고 본문 끝 [[#id]] 로 할 일과 잇는다. 프로젝트에서 쓰면 그 프로젝트에 넣는다.
/// 제목은 첫 줄(LOG_TITLE 자에서 자름)이고, 첫 줄이 잘리지 않았으면 본문은 나머지 줄, 잘렸으면 글 전체다.
pub fn for_log(mut e: Edit, item: &Value, _types: &Value) -> E<Edit> {
    let (title, mut body) = split_text(s_of(entry(&e.changes, "log")?)?);
    let mut areas = Vec::new();
    let project_id;
    if is(at(item, "kind")?, "task") {
        body = py::strip(&format!("{body}\n\n[[#{}]]", str_of(at(item, "id")?))).to_owned();
        project_id = get(item, "project_id")?.clone();
        let listed = get(item, "areas")?;
        if truthy(listed) {
            for a in items(listed)? {
                if truthy(at(a, "link_id")?) {
                    areas.push(at(a, "name")?.clone()); // 프로젝트 없는 일의 작업일지도 그 영역에 든다
                }
            }
        }
    } else {
        project_id = at(item, "id")?.clone();
    }
    for (k, v) in [("title", Value::Str(title)), ("body", Value::Str(body)), ("project_id", project_id), ("areas", Value::List(areas))] {
        e.changes.insert(k.to_owned(), v);
    }
    Ok(e)
}

/// 프로젝트 쪽 op 에 지금 버전을 채우고, 단계(진행중·보류·완료)를 그 프로젝트 틀의 상태 이름으로 바꾼다.
/// 틀이 없거나 틀에 상태 목록이 없으면 공통 단계 이름이 곧 상태다. 틀에 그 단계로 가는 상태가 없으면 no_stage.
pub fn for_project(mut e: Edit, item: &Value, types: &Value) -> E<Edit> {
    if let Some(want) = e.changes.shift_remove("stage") {
        let mut listed = &Value::Null;
        for t in items(types)? {
            if same(get(t, "name")?, get(item, "type")?) {
                listed = get(t, "statuses")?;
                break;
            }
        }
        let mut status = None;
        if truthy(listed) {
            for s in items(listed)? {
                if same(get(s, "stage")?, &want) {
                    status = Some(at(s, "value")?.clone());
                    break;
                }
            }
        } else {
            status = Some(want);
        }
        match status {
            None | Some(Value::Null) => return Err(Refused::new("no_stage").into()),
            Some(s) => {
                e.changes.insert("status".to_owned(), s);
            }
        }
    }
    e.version = at(item, "version")?.clone();
    Ok(e)
}

pub(super) fn add_fits(c: &Changes) -> Result<(), Refused> {
    if c.contains_key("project") && c.contains_key("project_id") {
        return Err(Refused::bad("project"));
    }
    if let Some(text) = c.get("repeat")
        && new_rule(text, c.get("day")).is_err()
    {
        return Err(Refused::bad("repeat"));
    }
    Ok(())
}

pub(super) fn check(e: &Edit, owner: &str) -> R<Api> {
    let c = &e.changes;
    let done = truthy(entry(c, "done")?);
    let set: Changes = [(s_of(entry(c, "key")?)?.to_owned(), Value::str(if done { CHECKED } else { "" }))].into_iter().collect();
    let text = format!("{} {}", str_of(entry(c, "label")?), if done { CHECKED } else { "체크 풀기" });
    Ok((
        "POST",
        "/daily",
        Value::dict([
            ("actor", Value::str(owner)),
            ("type", Value::str(ROUTINE)),
            ("day", entry(c, "day")?.clone()),
            ("set", Value::Dict(set)),
            ("source_key", source(e)),
            ("text", Value::Str(text)),
        ]),
    ))
}

pub(super) fn fill(e: &Edit, owner: &str) -> R<Api> {
    let c = &e.changes;
    let name = entry(c, "name")?;
    let kind = entry(c, "type")?;
    let set: Changes = [(s_of(name)?.to_owned(), entry(c, "value")?.clone())].into_iter().collect();
    Ok((
        "POST",
        "/daily",
        Value::dict([
            ("actor", Value::str(owner)),
            ("type", kind.clone()),
            ("day", entry(c, "day")?.clone()),
            ("set", Value::Dict(set)),
            ("source_key", source(e)),
            ("text", Value::Str(format!("{} {}", str_of(kind), str_of(name)))),
        ]),
    ))
}

pub(super) fn routine(e: &Edit, owner: &str) -> R<Api> {
    let mut c = e.changes.clone();
    let act = c.shift_remove("act").ok_or_else(|| crash("KeyError: act"))?;
    c.insert("expected_version".to_owned(), e.version.clone());
    Ok(("POST", "/routine", merged(vec![("actor", Value::str(owner)), ("op", act)], &c)))
}

pub(super) fn routine_fits(c: &Changes) -> Result<(), Refused> {
    let (needs, may): (&[&str], &[&str]) = match c.get("act") {
        Some(a) if is(a, "add") => (&["name", "days"], &[]),
        Some(a) if is(a, "set") => (&["key"], &["days", "new_name"]),
        _ => (&["key"], &[]),
    };
    let given = || c.keys().map(String::as_str).filter(|k| *k != "act");
    let mut wrong: Vec<&str> = given().filter(|k| !needs.contains(k) && !may.contains(k)).collect();
    wrong.sort();
    if wrong.is_empty() {
        wrong = needs.iter().copied().filter(|k| !given().any(|g| g == *k)).collect();
    }
    if wrong.is_empty() && !may.is_empty() && !given().any(|g| may.contains(&g)) {
        wrong.push("changes");
    }
    wrong.first().map_or(Ok(()), |k| Err(Refused::bad(k)))
}
