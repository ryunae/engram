//! 대시보드: 일간, 주간, 월간.

use std::collections::HashSet;

use super::*;
use engram_core::module::REMOTE_HIDE;

const MARKED: [&str; 3] = ["done", "missed", "due"];
const ROW_ORDER: [&str; 4] = ["carried", "open", "future", "done"];
const BULK_MIN: usize = 2;
/// 첫 화면(오늘) 할 일 카드가 펴 두는 밀린 일 수(2026-12-30). 나머지는 「밀린 일 N개 더보기」 스위치로 편다.
const LATE_SHOW: usize = 5;
const BOT_ROWS: usize = 3;
const MONTH_END_DAYS: i64 = 3;
pub const VIEWS: [&str; 3] = ["day", "week", "month"];

pub fn view_ok(view: &str) -> bool {
    VIEWS.contains(&view)
}

struct View {
    now: &'static str,
    other: &'static str,
    undated: bool,
    grid: &'static str,
}

fn view_of(name: &str) -> R<View> {
    Ok(match name {
        "day" => View { now: "오늘", other: "그날", undated: true, grid: "daily" },
        "week" => View { now: "이번 주", other: "그 주", undated: false, grid: "week" },
        "month" => View { now: "이번 달", other: "그 달", undated: true, grid: "month" },
        k => return Err(crash(format!("KeyError: {k}"))),
    })
}

fn month_end(d: Date) -> R<Date> {
    let next = plus(Date { d: 28, ..d }, 4)?;
    plus(Date { d: 1, ..next }, -1)
}

fn bounds(view: &str, d: Date) -> R<(Date, Date)> {
    let wd = d.weekday() as i64;
    Ok(match view {
        "day" => (d, d),
        "week" => (plus(d, -wd)?, plus(d, 6 - wd)?),
        "month" => (Date { d: 1, ..d }, month_end(d)?),
        k => return Err(crash(format!("KeyError: {k}"))),
    })
}

pub fn period_bounds(view: &str, day: Option<Date>, today: Date) -> R<(Date, Date)> {
    bounds(view, day.unwrap_or(today))
}

pub fn clock() -> String {
    date::now_here().hm()
}

fn md_w(d: Date) -> String {
    format!("{}/{} {}", d.m, d.d, weekday_of(d))
}

fn moved_on(left: &[&Value], done: Date, hi: Date) -> R<String> {
    let mut to = done;
    for m in left {
        let t = day_at(m, "to")?;
        if t > hi {
            to = t;
            break;
        }
    }
    Ok(format!("-> {:02}-{:02}", to.m, to.d))
}

fn carry_mark(it: &Value, tail: &str) -> R<String> {
    let n = int_get(it, "moves", 0)?;
    let mut bits = Vec::new();
    if counted(it)? {
        bits.push(format!("미룸 {}번", cli::get_key(it, "moves")?.map_or("0".to_owned(), str_of)));
    }
    if !tail.is_empty() {
        bits.push(tail.to_owned());
    }
    task_badge(it, &bits.join(" | "), if n >= CARRY_WARN && !bits.is_empty() { "hot" } else { "" })
}

type Row<'a> = (&'static str, &'a Value, String);

fn bujo_rows(p: &Value, lo: Date, hi: Date, today: Date, undated: bool) -> R<Vec<Row<'_>>> {
    let mut rows = Vec::new();
    for it in items(at(p, "tasks")?)? {
        let day_v = at(it, "day")?;
        let day = if truthy(day_v) { Some(Date::of(s_of(day_v)?)?) } else { None };
        let done_at = at(it, "done_at")?;
        let done = if truthy(done_at) { Some(Date::of(&slice(s_of(done_at)?, 0, 10))?) } else { None };
        let mut left = Vec::new();
        for m in items(at(it, "left")?)? {
            let from = day_at(m, "from")?;
            if lo <= from && from <= hi {
                left.push(m);
            }
        }
        let gone = match done {
            Some(d) if d > hi => moved_on(&left, d, hi)?,
            _ => String::new(),
        };
        let open = done.is_none_or(|d| d > hi);
        match (
            done.filter(|d| lo <= *d && *d <= hi),
            day.filter(|d| open && ((lo <= *d && *d <= hi) || (lo <= today && today <= hi && *d < lo))),
        ) {
            (Some(d), _) => rows.push(("done", it, mark(&if lo == hi { cli::hm(done_at)? } else { md_day(d) }))),
            (None, Some(d)) if d < today => {
                let since = if d < lo { format!("{}부터", cli::md(day_v)?) } else { String::new() };
                rows.push(("carried", it, carry_mark(it, if gone.is_empty() { &since } else { &gone })?));
            }
            (None, Some(d)) => {
                let badge = if counted(it)? {
                    carry_mark(it, "")?
                } else {
                    task_badge(it, &if d == today { "오늘까지".to_owned() } else { cli::md(day_v)? }, "")?
                };
                rows.push(("open", it, badge));
            }
            (None, None) => {
                if let Some(m) = left.last() {
                    let (was, to) = (day_at(m, "from")?, day_at(m, "to")?);
                    let later = (to.y, to.m) > (was.y, was.m);
                    rows.push(("future", it, mark_as(&if later { format!("{}월로", to.m) } else { format!("{}/{}로", to.m, to.d) }, "to")));
                }
            }
        }
    }
    if undated {
        for it in items(at(p, "undated")?)? {
            rows.push(("open", it, task_badge(it, "", "")?));
        }
    }
    sort_keyed(rows, |r: &Row<'_>| {
        let order = ROW_ORDER.iter().position(|k| *k == r.0);
        Ok((order, -int_get(r.1, "moves", 0)?, text_or(get(r.1, "day")?, "9999")?, num(at(r.1, "id")?)?))
    })
}

fn left_count(rows: &[Row<'_>]) -> usize {
    rows.iter().filter(|r| matches!(r.0, "carried" | "open")).count()
}

fn today_of(d: &Value) -> R<Date> {
    day_at(at(d, "period")?, "today")
}

fn now_word(d: &Value) -> R<&'static str> {
    let v = view_of(s_of(at(d, "view")?)?)?;
    let today = today_of(d)?;
    Ok(if day_at(d, "lo")? <= today && today <= day_at(d, "hi")? { v.now } else { v.other })
}

/// 숫자 칸 하나: `(big, line, cls)`.
pub type Tile = (Value, String, &'static str);

pub fn task_tile(d: &Value) -> R<Tile> {
    let undated = view_of(s_of(at(d, "view")?)?)?.undated;
    let rows = bujo_rows(at(d, "period")?, day_at(d, "lo")?, day_at(d, "hi")?, today_of(d)?, undated)?;
    let count = |key: &str| rows.iter().filter(|r| r.0 == key).count();
    let (n, late, done) = (left_count(&rows), count("carried"), count("done"));
    if n == 0 && done == 0 {
        return Ok((Value::int(0), format!("{} 없음", now_word(d)?), "empty"));
    }
    Ok((Value::int(n as i128), format!("밀림 {late} | {} 완료 {done}", now_word(d)?), if late > 0 { "hot" } else { "" }))
}

pub fn event_tile(d: &Value) -> R<Tile> {
    let ev = items(at(at(d, "period")?, "events")?)?;
    let Some(first) = ev.first() else { return Ok((Value::int(0), format!("{} 없음", now_word(d)?), "empty")) };
    let rest = if ev.len() > 1 { format!(" 외 {}", ev.len() - 1) } else { String::new() };
    if is(at(d, "view")?, "day") {
        let lead = ev_lead(first)?;
        let big = if lead.is_empty() { "종일".to_owned() } else { lead };
        return Ok((Value::Str(big), format!("{}{rest}", s_of(at(first, "title")?)?), ""));
    }
    Ok((
        Value::Str(format!("{}개", ev.len())),
        format!("{} {}{rest}", cli::md(&Value::str(ev_on(first)?))?, str_of(at(first, "title")?)),
        "",
    ))
}

pub fn project_tile(d: &Value) -> R<Tile> {
    let p = at(d, "projects")?;
    let mut n = 0;
    for r in items(at(p, "project")?)? {
        n += i128::from(!matches!(at(r, "id")?, Value::Null));
    }
    let (client, repo) = (at(p, "client")?, at(p, "repo")?);
    if n == 0 && !truthy(client) && !truthy(repo) {
        return Ok((Value::int(0), "아직 없어요".to_owned(), "empty"));
    }
    Ok((Value::int(n), format!("거래처 {} | 저장소 {}", cli::len(client)?, cli::len(repo)?), ""))
}

fn ago(day: &Value, today: &Value) -> R<String> {
    if !truthy(day) {
        return Ok("날짜 없음".to_owned());
    }
    let (from, md) = (Date::of(s_of(today)?)?.since(Date::of(s_of(day)?)?), cli::md(day)?);
    Ok(match from {
        0 => "오늘".to_owned(),
        1 => "어제".to_owned(),
        _ => md,
    })
}

pub fn retro_tile(d: &Value) -> R<Tile> {
    let mut found = None;
    for t in items(at(at(d, "notes")?, "tags")?)? {
        if is(at(t, "tag")?, RETRO) {
            found = Some(t);
            break;
        }
    }
    let Some(r) = found else { return Ok((Value::int(0), "아직 없어요".to_owned(), "empty")) };
    let line = format!("{} | 전체 {}", ago(at(r, "last_day")?, at(at(d, "period")?, "today")?)?, str_of(at(r, "n")?));
    Ok((at(r, "last_day_n")?.clone(), line, ""))
}

pub fn note_tile(d: &Value) -> R<Tile> {
    let notes = at(d, "notes")?;
    let mut counts: IndexMap<&str, &Value> = IndexMap::new();
    for t in items(at(notes, "tags")?)? {
        counts.insert(s_of(at(t, "tag")?)?, at(t, "n")?);
    }
    let rest = at(notes, "total")?;
    if num(rest)? <= 0 {
        return Ok((Value::int(0), "아직 없어요".to_owned(), "empty"));
    }
    let line = NOTE_CHIPS.iter().filter_map(|t| counts.get(t).map(|n| format!("{t} {}", str_of(n)))).collect::<Vec<_>>().join(" | ");
    Ok((rest.clone(), if line.is_empty() { format!("종류 없음 {}", str_of(rest)) } else { line }, ""))
}

/// 오늘 DB 에 남은 기록 수. 「봇이 한 일」의 「N건」은 원문을 합치고 모듈 실행을 더한 줄 수라서 이 수와 다르다.
/// 같은 이름으로 다른 수를 보이지 않게 여기서는 「기록」이라고 적는다.
fn today_sum(groups: &Value) -> R<i128> {
    let mut n = 0;
    for g in items(groups)? {
        n += num(at(g, "today")?)?;
    }
    Ok(n)
}

pub fn bot_tile(d: &Value) -> R<Tile> {
    let groups = at(d, "activity")?;
    let Some(first) = items(groups)?.first() else { return Ok((Value::str("기록 0"), "아직 없어요".to_owned(), "empty")) };
    let (last, stamp) = (at(first, "actor")?, at(first, "last_at")?);
    let shown_today = slice(s_of(stamp)?, 0, 10) == s_of(at(at(d, "period")?, "today")?)?;
    let when = if shown_today { cli::hm(stamp)? } else { format!("마지막 {} {}", md10(stamp)?, cli::hm(stamp)?) };
    Ok((Value::Str(format!("기록 {}", today_sum(groups)?)), format!("{when} {}{}", str_of(last), asked_today(groups)?), ""))
}

fn module_tile(m: &Value) -> R<Tile> {
    if matches!(m, Value::Null) {
        return Ok((Value::str("-"), "연결 안 됨".to_owned(), "empty"));
    }
    let counts = at(m, "counts")?;
    if !truthy(counts) {
        return Ok((Value::int(0), "아직 없어요".to_owned(), "empty"));
    }
    let list = items(counts)?;
    let first = list.first().ok_or_else(|| crash("ValueError: counts"))?;
    let mut bits = vec![s_of(at(first, "label")?)?.to_owned()];
    for c in list.iter().skip(1) {
        bits.push(format!("{} {}", str_of(at(c, "label")?), str_of(at(c, "n")?)));
    }
    Ok((at(first, "n")?.clone(), bits.join(" | "), ""))
}

fn fixed_tile(href: &str, name: &str, value: &str) -> Value {
    Value::dict([("href", Value::str(href)), ("name", Value::str(name)), ("value", Value::str(value))])
}

pub fn bot_tile_row() -> Value {
    fixed_tile("/bots", "봇이 한 일", "bot")
}

/// 칸 목록. 값은 함수가 아니라 이름으로 둔다(`task`, `event`, `note`, `retro`, `project`, `bot`, 모듈은 `module` 과 `slug`).
pub fn board_tiles(mods: &Value) -> R<Value> {
    let mut out = vec![
        fixed_tile("/tasks", "할 일", "task"),
        fixed_tile("/events", "일정", "event"),
        fixed_tile("/notes", "노트", "note"),
        fixed_tile("/retro", RETRO, "retro"),
        fixed_tile("/projects", KINDS_PAGE, "project"),
    ];
    for t in items(mods)? {
        let slug = at(t, "slug")?;
        out.push(Value::dict([
            ("href", Value::Str(format!("/m/{}", str_of(slug)))),
            ("name", at(t, "title")?.clone()),
            ("value", Value::str("module")),
            ("slug", slug.clone()),
        ]));
    }
    out.push(bot_tile_row());
    Ok(Value::List(out))
}

fn tile_value(t: &Value, d: &Value) -> R<Tile> {
    match s_of(at(t, "value")?)? {
        "task" => task_tile(d),
        "event" => event_tile(d),
        "note" => note_tile(d),
        "retro" => retro_tile(d),
        "project" => project_tile(d),
        "bot" => bot_tile(d),
        _ => module_tile(at(at(d, "modules")?, s_of(at(t, "slug")?)?)?),
    }
}

/// 추이 선 없는 칸. 화면은 `tile_with` 를 쓰고, 이 이름은 시험이 부른다.
#[cfg(any(test, feature = "testing"))]
pub fn tile(t: &Value, big: &Value, line: &str, cls: &str) -> R<String> {
    tile_with(t, big, line, cls, "")
}

/// 칸 끝에 추이 선을 붙인다. 선이 없으면 `tile` 과 같은 글자다.
fn tile_with(t: &Value, big: &Value, line: &str, cls: &str, spark: &str) -> R<String> {
    Ok(format!(
        r#"<a class="{}" href="{}"><span class="sub">{}</span><b class="big">{}</b><span class="sub">{}</span>{spark}</a>"#,
        some_of(&["tile", cls], " "),
        es(t, "href")?,
        es(t, "name")?,
        e(&str_of(big)),
        e(line)
    ))
}

/// 레벨 칸. 추이 선 자리에 다음 레벨까지 찬 만큼을 막대로 둔다. 누르면 주간 리뷰로 간다.
fn level_tile(p: &Value) -> R<String> {
    let (into, per) = (num(at(p, "into")?)?, num(at(p, "per_level")?)?);
    tile_with(&fixed_tile("/review", "레벨", "level"), at(p, "level")?, &format!("다음까지 {}", per - into), "", &bar(into, per))
}

/// 칸의 최근 7일 추이 선. 할 일은 끝낸 수, 노트는 남긴 수, 봇은 소유자를 뺀 이름표의 합이다. 추이를 못 읽었으면 빈 글이다.
fn tile_spark(kind: &str, trend: &Value, owner: &Value) -> R<String> {
    if !truthy(trend) {
        return Ok(String::new());
    }
    Ok(match kind {
        "task" => spark_said(&last7(at(trend, "done")?)?, "완료"),
        "note" => spark_said(&last7(at(trend, "notes")?)?, "노트"),
        "bot" => {
            let mut sum: Vec<i128> = Vec::new();
            for g in items(at(trend, "by_actor")?)? {
                if same(at(g, "actor")?, owner) {
                    continue;
                }
                let n = last7(at(g, "n")?)?;
                if sum.is_empty() {
                    sum = n;
                } else {
                    sum.iter_mut().zip(n).for_each(|(a, b)| *a += b);
                }
            }
            spark_said(&sum, "기록")
        }
        _ => String::new(),
    })
}

/// `task_row(*row, project=True)`.
pub fn task_bujo(key: &str, it: &Value, badge: &str) -> R<String> {
    task_row(key, it, badge, false, true)
}

fn event_bujo(ev: &Value, badge: &str, extra: &str) -> R<String> {
    bujo_li(Some("event"), &item_a(ev)?, badge, &tm(&ev_lead(ev)?), &ev_tail(ev)?, &Value::Null, extra)
}

pub(super) fn has_tag(n: &Value, tag: &str) -> R<bool> {
    Ok(items(at(n, "tags")?)?.iter().any(|t| is(t, tag)))
}

/// 그날 틀 노트의 제목은 「끼니 2026-11-02」처럼 틀 이름과 날짜뿐이다. 주간 줄로는 말해 주는 것이 없다.
pub(super) fn daily_note(n: &Value) -> R<bool> {
    let title = at(n, "title")?;
    let tail = str_of(at(n, "day")?);
    Ok(items(at(n, "tags")?)?.iter().any(|t| is(title, &format!("{} {tail}", str_of(t)))))
}

/// `[status] hide_retro_titles`. 켜면 대시보드가 회고 제목 대신 「회고」만 보인다. `/retro` 와 글 페이지는 그대로다.
fn hides_retro(d: &Value) -> R<bool> {
    Ok(truthy(get(d, "hide_retro")?))
}

/// 제목을 가린 회고의 이음. 글로 가는 길은 남는다.
fn retro_a(n: &Value) -> String {
    format!(r#"<a href="/item/{}">{RETRO}</a>"#, str_of(n))
}

fn note_bujo(n: &Value, hide_retro: bool) -> R<String> {
    // 가져온 회고의 제목은 「회고 날짜」뿐이다
    if has_tag(n, RETRO)? && (hide_retro || daily_note(n)?) {
        return bujo_li(Some("note"), &retro_a(at(n, "id")?), "", "", "", &Value::Null, "");
    }
    bujo_li(Some("note"), &item_a(n)?, "", &typ(&note_kind(at(n, "tags")?)?), "", &Value::Null, "")
}

fn field_text(v: &Value) -> String {
    if matches!(v, Value::Null) {
        return String::new();
    }
    let text = no_bidi(&str_of(v));
    if crate::v::visible(&text) { text } else { String::new() }
}

fn field_form(name: &Value, fields: &[&Value], props: &Value, day: Date) -> R<String> {
    let shown = field_text(name);
    if shown.is_empty() {
        return Ok(String::new());
    }
    let mut inputs = String::new();
    for f in fields {
        let raw = get(f, "name")?;
        let label = get(f, "label")?;
        let (label, fname) = (field_text(if truthy(label) { label } else { raw }), field_text(raw));
        if label.is_empty() || fname.is_empty() {
            continue;
        }
        let now = if let Value::Str(k) = raw { get(props, k)? } else { &Value::Null };
        inputs += &format!(
            r#"<label><span>{0}</span><input name="{1}" value="{2}" maxlength="200" enterkeyhint="done" aria-label="{0}"></label>"#,
            e(&label),
            e(&fname),
            e(&field_text(now))
        );
    }
    if inputs.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        r#"<section class="card field"><h2>{0}</h2><form class="fill fields" data-type="{0}" data-day="{day}">{inputs}{SAID}</form></section>"#,
        e(&shown)
    ))
}

fn schema_fields(props: &Value) -> Vec<&Value> {
    let Value::List(list) = props else { return Vec::new() };
    list.iter().filter(|p| matches!(p, Value::Dict(_)) && get(p, "name").is_ok_and(truthy) && !get(p, "hidden").is_ok_and(truthy)).collect()
}

fn field_block(daily: &Value, types: &Value, day: Date, note_ids: &[&Value]) -> R<Vec<(String, String)>> {
    let mut shown = Vec::new();
    if truthy(daily) {
        for n in items(daily)? {
            if !is(get(n, "type")?, ROUTINE) && note_ids.iter().any(|i| get(n, "id").is_ok_and(|x| same(x, i))) {
                shown.push(n);
            }
        }
    }
    let mut by_type: Vec<(&Value, &Value)> = Vec::new();
    for n in &shown {
        let k = at(n, "type")?;
        if !by_type.iter().any(|x| same(x.0, k)) {
            by_type.push((k, n));
        }
    }
    let mut schemas: Vec<(&Value, Vec<&Value>)> = Vec::new();
    if truthy(types) {
        for t in items(types)? {
            if !matches!(t, Value::Dict(_)) || !is(get(t, "kind")?, "note") {
                continue;
            }
            let name = get(t, "name")?;
            // 「기억」은 기억 화면에서만 쓴다. 대시보드에 빈 칸을 펴 두지 않는다
            if matches!(name, Value::Null) || [ROUTINE, IMPORT_NOTE_TYPE, crate::edits::MS_TYPE, MEMORY_TYPE].iter().any(|x| is(name, x)) {
                continue;
            }
            // 민감이 늘 붙는 틀(일기)은 대시보드에 칸을 펴 두지 않는다. 그 칸은 그날 틀 노트를 만들어 본문을 칸 값으로 다시 쓰니, 손으로 쓰는 글과 맞지 않는다
            if get(t, "tags").is_ok_and(|v| items(v).is_ok_and(|v| v.iter().any(|x| is(x, REMOTE_HIDE)))) {
                continue;
            }
            let fields = schema_fields(get(t, "props")?);
            if fields.is_empty() || schemas.iter().any(|x| same(x.0, name)) {
                continue;
            }
            schemas.push((name, fields));
        }
    }
    for n in &shown {
        let k = at(n, "type")?;
        let fields = get(n, "fields")?;
        if !schemas.iter().any(|x| same(x.0, k)) && truthy(fields) {
            schemas.push((k, items(fields)?.iter().collect()));
        }
    }
    let mut out = Vec::new();
    for (name, fields) in &schemas {
        let note = by_type.iter().find(|x| same(x.0, name)).map(|x| x.1);
        let own = match note {
            Some(n) => get(n, "fields")?,
            None => &Value::Null,
        };
        let props = match note {
            Some(n) => get(n, "props")?,
            None => &Value::Null,
        };
        let cells: Vec<&Value> = if truthy(own) { items(own)?.iter().collect() } else { fields.clone() };
        let no_props = Value::Dict(IndexMap::new());
        out.push((format!("field:{}", field_text(name)), field_form(name, &cells, if truthy(props) { props } else { &no_props }, day)?));
    }
    Ok(out)
}

/// 일간 맨 위의 확인할 것 한 줄: 받은 줄·의견(`got_chips`)과 모듈 칩(`module_chips`, 화면이 미리 그린다), 결정 대기(봇이 사용자에게 물은 것만), 검토할 프로젝트, 확인 필요(노트), 인박스. 하나도 없으면 줄이 없다.
pub fn attention(d: &Value, inbox_n: usize, review: usize, work_check: usize, got: &str) -> R<String> {
    let mut bits = Vec::new();
    if !got.is_empty() {
        bits.push(got.to_owned());
    }
    if work_check != 0 {
        bits.push(format!(r#"<a class="pill warn" href="/bots">결정 대기 {work_check}</a>"#));
    }
    if review != 0 {
        bits.push(format!(r#"<a class="pill warn" href="/projects#review">검토할 프로젝트 {review}</a>"#));
    }
    let triage = at(d, "triage")?;
    if truthy(triage) {
        bits.push(format!(r#"<a class="pill warn" href="{}">확인 필요 {}</a>"#, e(&triage_href()), str_of(triage)));
    }
    if inbox_n != 0 {
        bits.push(format!(r#"<a class="chip" href="/inbox">인박스 {inbox_n}</a>"#));
    }
    Ok(if bits.is_empty() { String::new() } else { format!(r#"<p class="fold attn" aria-label="확인할 것">{}</p>"#, bits.concat()) })
}

/// 오늘 화면 맨 위의 받은 줄 알림. 공유 목록(`GET /shares`)에서 아직 표에 안 넣은 줄(`pending`)이 있는 노트마다
/// 「받은 줄 N | 노트 이름」 칩 하나. 의견 칸(읽는 링크)으로 온 것은 「의견 N」으로 센다. 없으면 아무것도 그리지 않는다.
/// 확인할 것 줄(`attention`)의 맨 앞에 선다(2026-12-16, 그전에는 밑줄 글 한 줄이라 눈에 안 띄었다). 긴 이름은 말줄임이다.
/// 누르면 그 노트의 받은 줄 함(`#inbox`)으로 간다.
// ponytail: 목록은 최근 링크 200개까지고 이름은 링크를 만든 때의 노트 제목이다. 모자라면 노트별로 세는 주인 쪽 함수를 따로 둔다
pub fn got_chips(shares: &Value) -> R<String> {
    if !truthy(shares) {
        return Ok(String::new());
    }
    let mut notes = IndexMap::<String, (i128, i128, String)>::new();
    for l in items(shares)? {
        let n = get(l, "pending")?;
        if !truthy(n) {
            continue;
        }
        let slot = notes.entry(id_of(l, "item_id")?).or_insert((0, 0, es(l, "title")?));
        if is(get(l, "kind")?, "read") {
            slot.1 += num(n)?;
        } else {
            slot.0 += num(n)?;
        }
    }
    let mut out = String::new();
    for (id, (rows, said, title)) in notes {
        let count = match (rows, said) {
            (r, 0) => format!("받은 줄 {r}"),
            (0, s) => format!("의견 {s}"),
            (r, s) => format!("받은 줄 {r}, 의견 {s}"),
        };
        out += &format!(r##"<a class="pill warn got" href="/item/{id}#inbox">{count} | <span>{title}</span></a>"##);
    }
    Ok(out)
}

/// 일간 아래의 둘러보기 줄(노트, 날짜 없는 일, 프로젝트, 봇 기록, 모듈). 확인할 것은 맨 위 줄(`attention`)에 있다.
pub fn fold_line(d: &Value, tiles: &Value, word: &str, busy: usize, bots: bool) -> R<String> {
    let p = at(d, "period")?;
    let chip = |href: &str, text: &str| format!(r#"<a class="chip" href="{href}">{text}</a>"#);
    let mut bits = vec![chip("/notes", &format!("노트 {} {}", e(word), str_of(at(p, "notes_total")?)))];
    // 일간 목록에서 뺀 날짜 없는 일. 잊히지 않게 수를 두고 할 일 화면으로 잇는다
    if let Some(n) = cli::get_key(p, "undated_total")?.filter(|n| truthy(n)) {
        bits.push(chip("/tasks", &format!("날짜 없는 일 {}", str_of(n))));
    }
    bits.push(chip("/projects", &format!("할 일 남은 프로젝트 {busy}")));
    if bots {
        let groups = at(d, "activity")?;
        bits.push(chip("/bots", &format!("봇 기록 {}{}", today_sum(groups)?, e(&asked_today(groups)?))));
    }
    if truthy(tiles) {
        for t in items(tiles)? {
            let href = cli::get_key(t, "href")?.map_or(String::new(), str_of);
            if href.starts_with("/m/") {
                bits.push(chip(&es(t, "href")?, &es(t, "name")?));
            }
        }
    }
    Ok(format!(r#"<p class="fold">{}</p>"#, bits.concat()))
}

fn check_button(r: &Value, cell: &str, day: Date, off: bool) -> R<String> {
    let free = cell == "free";
    let label = es(r, "label")?;
    Ok(format!(
        r#"<button type="button" class="chk{}" data-key="{}" data-label="{label}" data-day="{day}" aria-pressed="{}"{}><span class="g">{}</span> {label}{}</button>"#,
        if free { " free" } else { "" },
        es(r, "key")?,
        cell == "done",
        if off { " disabled" } else { "" },
        if cell == "done" { e(mark_of(cell)?) } else { String::new() }, // 「해야 함」과 놓침은 표시 없이 이름만(쉬는 날, 놓침은 꼬리말로 갈린다)
        match cell {
            "free" => format!(" {}", mark("쉬는 날")),
            "missed" => format!(" {}", mark("놓침")),
            _ => String::new(),
        }
    ))
}

fn routine_unread() -> String {
    card("routine", ROUTINE, "-", &super::unread("루틴을 불러오지 못했어요."))
}

fn cell_at(r: &Value, n: usize) -> R<&str> {
    s_of(items(at(r, "cells")?)?.get(n).ok_or_else(|| crash("IndexError: cells"))?)
}

fn routine_card(routines: &Value, day: Date, today: Date) -> R<String> {
    if matches!(routines, Value::Null) {
        return Ok(routine_unread());
    }
    let mut rows = Vec::new();
    for r in items(routines)? {
        let cell = cell_at(r, 0)?;
        if cell != "none" {
            rows.push(check_button(r, cell, day, day > today)?);
        }
    }
    if rows.is_empty() {
        return Ok(String::new());
    }
    let inner = format!(r#"<div class="chks">{}</div>{SAID}"#, rows.concat());
    Ok(card_opt("routine", ROUTINE, rows.len(), &inner, SETTINGS))
}

fn week_marks(routines: &Value, n: usize) -> R<String> {
    let mut marked = Vec::new();
    if truthy(routines) {
        for r in items(routines)? {
            let cell = cell_at(r, n)?;
            // 「해야 함」은 표시 없이 이름만. 했음은 앞에 x, 놓침은 뒤에 글자로 붙는다
            let label = str_of(at(r, "label")?);
            if cell == "due" {
                marked.push(label);
            } else if cell == "missed" {
                marked.push(format!("{label} {}", mark_of(cell)?));
            } else if MARKED.contains(&cell) {
                marked.push(format!("{} {label}", mark_of(cell)?));
            }
        }
    }
    if marked.is_empty() {
        return Ok(String::new());
    }
    // 루틴마다 칸 하나. 글자 구분점 「·」으로 이으면 「해야 함」 표시 `·` 와 붙어 「· 피아노 · · 산책」이 됐다
    let chips: String = marked.iter().map(|m| format!("<span>{}</span>", e(m))).collect();
    Ok(format!(r#"<p class="wm" title="{}">{chips}</p>"#, e(&marked.join(", "))))
}

fn habit_col(d: Date, today: Date) -> String {
    let cls = some_of(&[if d.weekday() >= 5 { "we" } else { "" }, if d == today { "today" } else { "" }], " ");
    if cls.is_empty() { String::new() } else { format!(r#" class="{cls}""#) }
}

fn habit_table(rows: &[&Value], days: &[Date], lo: usize, hi: usize, today: Date, cls: &str) -> R<String> {
    let cut = |n: usize| n.min(days.len());
    let days = days.get(cut(lo)..cut(hi).max(cut(lo))).unwrap_or(&[]);
    let cols: Vec<String> = days.iter().map(|d| habit_col(*d, today)).collect();
    let tr = |first: &str, cells: &[String], tag: &str| {
        let row: String = cols.iter().zip(cells).map(|(c, x)| format!("<{tag}{c}>{x}</{tag}>")).collect();
        format!("<tr>{first}{row}</tr>")
    };
    let numbers: Vec<String> = days.iter().map(|d| d.d.to_string()).collect();
    let words: Vec<String> = days.iter().map(|d| weekday_of(*d).to_owned()).collect();
    let mut body = String::new();
    for r in rows {
        let cells = items(at(r, "cells")?)?;
        let (a, b) = (lo.min(cells.len()), hi.min(cells.len()).max(lo.min(cells.len())));
        let marks = cells.get(a..b).unwrap_or(&[]).iter().map(|c| mark_html(s_of(c)?)).collect::<R<Vec<_>>>()?;
        let label = es(r, "label")?;
        body += &tr(&format!(r#"<th title="{label}">{label}</th>"#), &marks, "td");
    }
    Ok(format!(r#"<table class="{cls}">{}{}{body}</table>"#, tr("<th></th>", &numbers, "th"), tr("<th></th>", &words, "th")))
}

/// 루틴마다 이번 기간에 한 날 / 했어야 한 날(한 날 + 놓친 날). 아직 지난 날이 없으면 줄이 없다.
fn habit_rates(rows: &[&Value]) -> R<String> {
    let mut lines = String::new();
    for r in rows {
        let cells = items(at(r, "cells")?)?;
        let count = |k: &str| cells.iter().filter(|c| is(c, k)).count() as i128;
        let (done, due) = (count("done"), count("done") + count("missed"));
        if due > 0 {
            lines += &format!(r#"<li><span>{}</span><span class="m">{done}/{due}</span>{}</li>"#, es(r, "label")?, bar(done, due));
        }
    }
    Ok(if lines.is_empty() { String::new() } else { format!(r#"<ul class="rates">{lines}</ul>"#) })
}

/// 주간 화면의 달성률 줄. 날 칸들 위에 둔다. 루틴을 못 읽었거나 지난 날이 없으면 빈 글이다.
fn week_rates(routines: &Value) -> R<String> {
    if !truthy(routines) {
        return Ok(String::new());
    }
    let rates = habit_rates(&items(routines)?.iter().collect::<Vec<_>>())?;
    Ok(if rates.is_empty() { rates } else { format!(r#"<div class="wrates">{rates}</div>"#) })
}

fn habit_grid(routines: &Value, days: &[Date], today: Date) -> R<String> {
    if matches!(routines, Value::Null) {
        return Ok(routine_unread());
    }
    let mut rows = Vec::new();
    for r in items(routines)? {
        if items(at(r, "cells")?)?.iter().any(|c| MARKED.iter().any(|m| is(c, m))) {
            rows.push(r);
        }
    }
    if rows.is_empty() {
        return Ok(String::new());
    }
    let n = days.len();
    let inner = habit_rates(&rows)?
        + &habit_table(&rows, days, 0, n, today, "habits whole")?
        + &habit_table(&rows, days, 0, 15, today, "habits")?
        + &habit_table(&rows, days, 15, n, today, "habits")?;
    Ok(card_opt("routine", ROUTINE, rows.len(), &inner, SETTINGS))
}

fn bot_rows(d: &Value) -> R<Vec<String>> {
    let today = s_of(at(at(d, "period")?, "today")?)?;
    let mut rows = Vec::new();
    for g in items(at(d, "activity")?)? {
        rows.extend(items(at(g, "rows")?)?);
    }
    rows.extend(items(at(d, "runs")?)?);
    let mut today_rows = Vec::new();
    for c in rows {
        if slice(s_of(at(c, "received_at")?)?, 0, 10) == today {
            today_rows.push(c);
        }
    }
    let latest = sort_keyed(today_rows, |c| Ok(Reverse(s_of(at(c, "received_at")?)?.to_owned())))?;
    latest.iter().take(BOT_ROWS).map(|c| feed::brief(c, at(d, "owner")?)).collect()
}

fn bot_card(d: &Value) -> R<String> {
    let groups = at(d, "activity")?;
    let count = format!("오늘 기록 {}{}", today_sum(groups)?, asked_today(groups)?);
    // 줄은 /bots 의 작업 줄(`.wrow`)이라 기호 칸이 있는 `ul.log` 가 아니다. 이름 없는 목록이라 카드의 줄 금을 그대로 받는다
    Ok(card_opt("bot", "봇이 한 일", count, &listed(&bot_rows(d)?, |li| Ok(li.clone()), "오늘은 아직 없어요")?, to("/bots")))
}

fn bulk_bar(rows: &[Row<'_>], today: Date) -> R<String> {
    let n = rows.iter().filter(|r| r.0 == "carried").count();
    if n < BULK_MIN {
        return Ok(String::new());
    }
    let (nxt, mon) = (plus(today, 1)?, plus(today, 7 - today.weekday() as i64)?);
    let dest = [
        ("오늘로", today.iso(), "오늘로 옮겼어요".to_owned()),
        ("내일로", nxt.iso(), format!("내일({}/{})로 옮겼어요", nxt.m, nxt.d)),
        ("다음 주 월요일로", mon.iso(), format!("다음 주 월요일({}/{})로 옮겼어요", mon.m, mon.d)),
        ("날짜 없음", String::new(), "날짜 없음으로 바꿨어요".to_owned()),
        ("할 일 취소", "drop".to_owned(), "취소했어요".to_owned()),
    ];
    let buttons: String = dest
        .iter()
        .map(|(label, v, said)| format!(r#"<button type="button" data-to="{v}" data-said="{}">{}</button>"#, e(said), e(label)))
        .collect();
    Ok(format!(
        r#"<div class="bulk"><button type="button" class="pick" aria-pressed="false">밀린 일 {n}개 선택해서 옮기기</button><span class="dest">{buttons}</span></div>"#
    ))
}

/// 일간의 그날 회고. 회고는 날짜에 묶인 글이라 칩이 아니라 카드로 본다. 없으면 그리지 않는다.
fn retro_card(record: &Value, hide: bool) -> R<String> {
    let notes = if truthy(record) { cli::get_key(record, "notes")? } else { None };
    let mut rows = String::new();
    let mut n = 0;
    if let Some(notes) = notes {
        for x in items(notes)? {
            if has_tag(x, RETRO)? {
                // 대시보드는 남이 볼 수도 있다. 제목만 보이고 본문은 눌러야 펼쳐진다.
                // id 는 1분 새로 고침이 읽던 본문을 닫지 않게 하려는 것이고, 페이지를 다시 열면 닫혀 있다
                let body = if truthy(at(x, "body")?) {
                    format!(
                        r#"<details id="retro-{}"><summary>본문</summary><div class="md">{}</div></details>"#,
                        str_of(at(x, "id")?),
                        render_cut(x)?
                    )
                } else {
                    String::new()
                };
                let link = if hide { retro_a(at(x, "id")?) } else { item_a(x)? };
                rows += &format!(r#"<li class="rt">{link}{body}</li>"#);
                n += 1;
            }
        }
    }
    Ok(if n == 0 { String::new() } else { card_opt("note", RETRO, n, &format!("<ul>{rows}</ul>"), to("/retro")) })
}

/// 일간 오른쪽 열 끝의 접힌 「바뀐 기록」(/day). 못 읽었거나 바뀐 것이 없으면 그리지 않는다.
pub fn day_record(d: &Value, owner: &Value) -> R<String> {
    if !truthy(d) || !truthy(at(d, "changes_total")?) {
        return Ok(String::new());
    }
    let total = at(d, "changes_total")?;
    let rows = at(d, "changes")?;
    let mut changes = format!(r#"<details id="changes"><summary>변경 기록 <span class="m">{}개</span></summary>"#, str_of(total));
    // cli.capped
    if num(total)? > cli::len(rows)? {
        changes += &format!(r#"<p class="m">{}개 중 최근 {}개</p>"#, str_of(total), cli::len(rows)?);
    }
    // 프로젝트의 변경 기록과 같은 칸 모양이다. 여러 사람의 줄이 섞이므로 줄마다 이름표를 단다. 뺄 프로젝트 이름은 없다
    let drawn = feed::feed(items(rows)?, owner, false, Some(""))?;
    changes += &if drawn.lines == 0 {
        r#"<p class="m">변경 기록이 없어요</p>"#.to_owned()
    } else {
        format!(r#"<div class="bot">{}{}</div>"#, flow_switch(&Value::str("changes"), drawn.folded)?, drawn.html)
    };
    Ok(format!(r#"<section class="card changes">{changes}</details></section>"#))
}

struct Agenda<'a> {
    events: Vec<&'a Value>,
    gone: Vec<&'a Value>,
    soon: Option<&'a Value>,
}

fn agenda(d: &Value) -> R<Agenda<'_>> {
    let (lo, today) = (day_at(d, "lo")?, today_of(d)?);
    let events = sort_keyed(items(at(at(d, "period")?, "events")?)?.iter().collect(), |ev: &&Value| ev_key(ev))?;
    let now = if lo == today { clock() } else { String::new() };
    let mut gone = Vec::new();
    for ev in &events {
        let starts = at(ev, "starts_at")?;
        let mut past = lo < today;
        // 여러 날 일정은 끝날에만 끝 시각이 지나면 지난 일정이다. 첫날과 가운데 날은 이어진다
        if let Some((n, of)) = cli::multi_day(ev)? {
            let end = text_or(at(ev, "ends_at")?, "")?;
            past = past || (n == of && !now.is_empty() && !end.is_empty() && slice(&end, 0, 5) < now);
        } else if !past && !now.is_empty() && truthy(starts) {
            let end = text_or(at(ev, "ends_at")?, "")?;
            past = slice(std::cmp::max(s_of(starts)?, end.as_str()), 0, 5) < now;
        }
        if past {
            gone.push(at(ev, "id")?);
        }
    }
    let mut left = Vec::new();
    for ev in &events {
        let id = at(ev, "id")?;
        if !gone.iter().any(|g| same(g, id)) {
            left.push(*ev);
        }
    }
    let mut soon = left.first().copied();
    for ev in &left {
        if truthy(at(ev, "starts_at")?) && !ev_cont(ev)? {
            soon = Some(*ev);
            break;
        }
    }
    Ok(Agenda { events, gone, soon })
}

#[allow(clippy::too_many_arguments)]
fn day_grid(d: &Value, tiles: &Value, plan: &Agenda<'_>, lo: Date, hi: Date, today: Date, word: &str) -> R<(String, String)> {
    let p = at(d, "period")?;
    // 일간 목록은 그날의 일만 보인다. 날짜 없는 일은 「언젠가 할 일」이라 프로젝트와 월간에 두고, 일간에는 수만 접힌 줄에 둔다.
    // 날마다 다 깔리면 일간이 밀린 숙제 목록이 되고, 날짜를 지워도 사라지지 않아 「오늘은 안 본다」가 안 된다
    let rows = bujo_rows(p, lo, hi, today, false)?;
    let projects = at(d, "projects")?;
    let mut busy = 0;
    for k in HOMES {
        for r in items(at(projects, k)?)? {
            busy += usize::from(num(at(r, "todo")?)? + num(at(r, "blocked")?)? != 0);
        }
    }
    let daily = get(d, "daily")?;
    let mut routine_ids = Vec::new();
    if truthy(daily) {
        for n in items(daily)? {
            if is(get(n, "type")?, ROUTINE) {
                routine_ids.push(at(n, "id")?);
            }
        }
    }
    let inbox_n = inbox_rows(at(d, "inbox")?, today)?.len();
    let hidden = |r: &Row<'_>| r.0 == "future" && lo == today;
    // 오늘 화면에서는 밀린 일을 앞에서 LATE_SHOW 개만 편다. 차례는 bujo_rows 의 것(많이 미룬 것, 오래된 것 먼저)이고,
    // 접은 줄도 제자리(프로젝트 묶음 안)에 두고 CSS 가 숨긴다. 옮기기로 고르는 동안에는 다 보인다(page.css `li.tuck`)
    let tucked: HashSet<usize> = if lo == today {
        rows.iter().enumerate().filter(|(_, r)| r.0 == "carried").skip(LATE_SHOW).map(|(i, _)| i).collect()
    } else {
        HashSet::new()
    };
    let tuck = |i: usize, li: String| if tucked.contains(&i) { li.replacen(r#"<li class=""#, r#"<li class="tuck "#, 1) } else { li };
    // 남은 일은 프로젝트(없으면 영역)끼리 모아 두고, 이름은 할 일 화면처럼 제목 뒤 칩으로 적는다. 칩이 그 상세 화면으로 간다.
    // 어디에도 안 속한 일은 맨 위에 둔다
    let (mut left, mut groups, mut done) = (Vec::new(), IndexMap::<&str, Vec<String>>::new(), Vec::new());
    for (i, r) in rows.iter().enumerate().filter(|(_, r)| !hidden(r)) {
        let place = place_of(r.1)?;
        if r.0 == "done" {
            done.push(task_row(r.0, r.1, &r.2, true, true)?);
        } else if !truthy(place) {
            left.push(tuck(i, task_row(r.0, r.1, &r.2, true, false)?));
        } else {
            let name = s_of(place)?;
            // 할 일 자료에는 프로젝트 번호가 없어 함께 받은 목록에서 이름으로 번호를 찾는다. 이름만으로 이으면 숫자뿐인 이름이 번호로 읽힌다.
            // 목록에 없을 때만 이름으로 잇고, 상세 화면이 이름을 번호로 바꿔 준다
            let kinds: &[&str] = if truthy(get(r.1, "project")?) { &HOMES } else { &["area"] };
            let mut key = crate::v::quote(name, "");
            for k in kinds {
                let list = get(projects, k)?;
                if truthy(list) {
                    for row in items(list)? {
                        if same(at(row, "name")?, place) && truthy(get(row, "id")?) {
                            key = str_of(at(row, "id")?);
                        }
                    }
                }
            }
            let tag = format!("{GAP}<a class=\"pj\" href=\"/project/{key}\">{}</a>", e(name));
            groups.entry(name).or_default().push(tuck(i, task_row_tagged(r.0, r.1, &r.2, true, &tag)?));
        }
    }
    left.extend(groups.into_values().flatten());
    let shut = fold("done", "완료", &done);
    let bulk = if lo == today { bulk_bar(&rows, today)? } else { String::new() };
    // 더하는 칸은 맨 위 한 줄(`quick_add`)에 있다. 옮기기 단추의 답은 이 카드의 `.said` 에 적힌다
    // 빈 details 라 1분 새로 고침에도 펴 둔 채로 남는다(refresh.js 가 id 로 지킨다)
    let more = if tucked.is_empty() {
        String::new()
    } else {
        format!(r#"<details id="late-more" class="moresw"><summary>밀린 일 {}개 더보기</summary></details>"#, tucked.len())
    };
    let inner = format!(
        r#"{bulk}<p class="said" role="status"></p>{}{more}{shut}"#,
        if !left.is_empty() || done.is_empty() { log(&left, "할 일이 없어요") } else { String::new() }
    );
    let tasks = card_opt("task", "할 일", format!("남음 {}", left_count(&rows)), &inner, to("/tasks"));
    let mut ev_rows = Vec::new();
    for ev in &plan.events {
        let is_soon = plan.soon.is_some_and(|s| std::ptr::eq(s, *ev));
        let id = at(ev, "id")?;
        let extra = if plan.gone.iter().any(|g| same(g, id)) { "past" } else { "" };
        ev_rows.push(event_bujo(ev, &if is_soon { mark_as("다음", "next") } else { String::new() }, extra)?);
    }
    let bots = if lo == today { bot_card(d)? } else { String::new() };
    let mut note_ids = Vec::new();
    for n in items(at(p, "notes")?)? {
        let id = at(n, "id")?;
        if !routine_ids.iter().any(|r| same(r, id)) {
            note_ids.push(id);
        }
    }
    // 모듈 카드(`module_cards`, 오늘 화면에만 있다)는 화면이 미리 그려 둔다. 처음 순서는 맨 위다(끌어 옮길 수 있다)
    let mut cards = Vec::new();
    if let Value::List(drawn) = get(d, "module_cards")? {
        for c in drawn {
            if let Value::List(pair) = c
                && let [k, html] = pair.as_slice()
            {
                cards.push((s_of(k)?.to_owned(), s_of(html)?.to_owned()));
            }
        }
    }
    cards.push(("event".to_owned(), card_opt("event", "일정", plan.events.len(), &log(&ev_rows, "일정이 없어요"), to("/events"))));
    cards.push(("routine".to_owned(), routine_card(get(d, "routines")?, lo, today)?));
    cards.extend(field_block(daily, get(d, "types")?, lo, &note_ids)?);
    cards.push(("retro".to_owned(), retro_card(get(d, "record")?, hides_retro(d)?)?));
    let no_bots = bots.is_empty();
    cards.push(("bot".to_owned(), bots));
    let mut side = String::new();
    for (k, c) in in_order(cards, get(d, "order")?, |x| x.0.as_str())? {
        if !c.is_empty() {
            side += &format!(r#"<div data-order="{}">{c}</div>"#, e(&k));
        }
    }
    let review = review_rows(at(projects, "project")?, today)?.len();
    side += &fold_line(d, tiles, word, busy, no_bots)?;
    side += &again_card(get(d, "highlights")?)?;
    // 받은 줄 알림은 오늘 화면에만 온다(화면이 오늘일 때만 읽는다)
    let attn = attention(
        d,
        inbox_n,
        review,
        super::bots::decisions(get(d, "work")?)?,
        &format!("{}{}", got_chips(get(d, "shares")?)?, str_or(get(d, "module_chips")?)),
    )?;
    // 변경 기록은 넓은 왼쪽 칸, 할 일 아래다. 휴대폰에서는 맨 끝에 온다
    Ok((attn, format!(r#"{tasks}<div class="stack side">{side}</div>{}"#, day_record(get(d, "record")?, get(d, "owner")?)?)))
}

/// 다시 보기: 노트에 ==강조== 해 둔 글 몇 줄과 그 노트. 숫자는 없고, 강조한 글이 없거나 못 읽었으면 카드가 없다.
fn again_card(rows: &Value) -> R<String> {
    let Value::List(rows) = rows else { return Ok(String::new()) };
    let mut out = String::new();
    for r in rows {
        let text = crate::mdhtml::plain_line(s_of(at(r, "text")?)?);
        if !text.is_empty() {
            let title = es(r, "title")?;
            out += &format!(
                r#"<li class="agi"><span class="what">{}</span><a class="ags" href="/item/{}">{}</a></li>"#,
                e(&text),
                str_of(at(r, "id")?),
                if title.is_empty() { "제목 없음" } else { title.as_str() }
            );
        }
    }
    Ok(if out.is_empty() {
        out
    } else {
        format!(r#"<section class="card again"><h2>다시 보기</h2><ul class="agl">{out}</ul></section>"#)
    })
}

/// 접는 줄 묶음. 비었으면 아무것도 그리지 않는다.
fn fold(id: &str, word: &str, rows: &[String]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    format!(r#"<details id="{id}"><summary>{word} {}</summary>{}</details>"#, rows.len(), log(rows, ""))
}

fn week_grid(d: &Value, lo: Date, today: Date) -> R<String> {
    let p = at(d, "period")?;
    let hide_retro = hides_retro(d)?;
    let mut out = String::new();
    for n in 0..7 {
        let day = plus(lo, n as i64)?;
        let iso = day.iso();
        let tasks = bujo_rows(p, day, day, today, false)?;
        let mut events = Vec::new();
        for ev in sort_keyed(items(at(p, "events")?)?.iter().collect(), |ev: &&Value| ev_key(ev))? {
            if ev_on(ev)? == iso {
                events.push(event_bujo(ev, "", "")?);
            }
        }
        let task_li = tasks.iter().map(|r| task_bujo(r.0, r.1, &r.2)).collect::<R<Vec<_>>>()?;
        let mut notes = Vec::new();
        for x in items(at(p, "notes")?)? {
            if is(at(x, "day")?, &iso) && (has_tag(x, RETRO)? || !daily_note(x)?) {
                notes.push(note_bujo(x, hide_retro)?);
            }
        }
        let parts = [("일정", &events), ("할 일", &task_li), ("노트", &notes)];
        let done: Vec<String> = tasks.iter().filter(|r| r.0 == "done").map(|r| task_bujo(r.0, r.1, &r.2)).collect::<R<_>>()?;
        // 노트는 봇 작업일지로 하루 수십 개가 되어 칸을 수천 px 로 늘렸다. 완료처럼 접는다.
        // 오늘 칸에 밀린 일이 줄줄이 깔리면 그 칸만 길어진다. 주간에서는 한 줄로 접는다(원래 날 칸에도 같은 일이 보인다)
        let late: Vec<String> = if day == today {
            tasks.iter().filter(|r| r.0 == "carried").map(|r| task_bujo(r.0, r.1, &r.2)).collect::<R<_>>()?
        } else {
            Vec::new()
        };
        let rows: Vec<String> =
            parts[..2].iter().flat_map(|x| x.1.iter()).filter(|row| !done.contains(row) && !late.contains(row)).cloned().collect();
        let late = fold(&format!("late-{iso}"), "밀림", &late).replacen("<details ", r#"<details class="carry" "#, 1);
        let shut = fold(&format!("done-{iso}"), "완료", &done) + &fold(&format!("notes-{iso}"), "노트", &notes);
        let marks = week_marks(at(d, "routines")?, n)?;
        let state = format!(
            "{}{}",
            if day == today {
                " today"
            } else if day < today {
                " past"
            } else {
                ""
            },
            if !rows.is_empty() || !late.is_empty() || !shut.is_empty() || !marks.is_empty() { "" } else { " empty" }
        );
        let tally = parts.iter().filter(|x| !x.1.is_empty()).map(|x| format!("{} {}", x.0, x.1.len())).collect::<Vec<_>>().join(" | ");
        let list = if !rows.is_empty() || (shut.is_empty() && late.is_empty()) { log(&rows, "없어요") } else { String::new() };
        let head = format!("/?view=day&at={iso}");
        out += &card_opt(
            &format!("day{state}"),
            weekday_of(day),
            format!("{}{}", md_day(day), if day == today { " 오늘" } else { "" }),
            &format!("{marks}{late}{list}{shut}"),
            Opt { head_href: Some(&head), tally: &tally, ..Opt::default() },
        );
    }
    Ok(out)
}

/// 날짜 줄 끝에 그날 남은 할 일 수를 적는다. 이 수 이상이면 몰린 날로 보고 굵게 한다.
const BUSY_DAY: usize = 5;

fn date_li(day: Date, events: &[&Value], todo: usize, today: Date) -> R<String> {
    let cls = some_of(
        &[
            if day.weekday() >= 5 { "we" } else { "" },
            if day == today { "today" } else { "" },
            if events.is_empty() && todo == 0 { "blank" } else { "" },
        ],
        " ",
    );
    let circle = e(glyph("event")?.0);
    // 일정마다 한 줄. 「| 오늘」은 마지막 줄 끝에 붙인다
    let mark = if day == today { " | 오늘" } else { "" };
    let n_ev = events.len();
    let mut text = String::new();
    for (i, ev) in events.iter().enumerate() {
        text += &format!(
            r#"<span class="dln">{circle} {}{}{}{}</span>"#,
            tm(&ev_lead(ev)?),
            es(ev, "title")?,
            e(&cli::span_tail(ev)?),
            if i + 1 == n_ev { mark } else { "" }
        );
    }
    if events.is_empty() {
        text += mark;
    }
    let attr = if cls.is_empty() { String::new() } else { format!(r#" class="{cls}""#) };
    let n = match todo {
        0 => String::new(),
        n => format!(r#"<span class="{}">할 일 {n}</span>"#, if n >= BUSY_DAY { "n many" } else { "n" }),
    };
    Ok(format!(
        r#"<li{attr}><a href="{}"><span class="d">{}</span><span class="w">{}</span><span>{text}</span>{n}</a></li>"#,
        e(&format!("/?view=day&at={day}")),
        day.d,
        weekday_of(day)
    ))
}

fn month_grid(d: &Value, lo: Date, hi: Date, today: Date) -> R<String> {
    let p = at(d, "period")?;
    let events = at(p, "events")?;
    let mut by_day: IndexMap<&str, Vec<&Value>> = IndexMap::new();
    for ev in items(events)? {
        by_day.entry(ev_on(ev)?).or_default().push(ev);
    }
    let days = (0..=hi.since(lo)).map(|n| plus(lo, n)).collect::<R<Vec<_>>>()?;
    let rows = bujo_rows(p, lo, hi, today, true)?;
    // 날짜 줄의 할 일 수는 그날에 잡힌 열린 일만 센다. 밀린 일은 지난 날 것이라 어느 날에도 세지 않는다
    let mut todo: IndexMap<String, usize> = IndexMap::new();
    for r in rows.iter().filter(|r| r.0 == "open") {
        if let Ok(Value::Str(on)) = get(r.1, "day") {
            *todo.entry(on.clone()).or_default() += 1;
        }
    }
    let mut dates = String::new();
    for day in &days {
        let evs = by_day.get(day.iso().as_str()).map_or(&[][..], Vec::as_slice);
        dates += &date_li(*day, evs, todo.get(&day.iso()).copied().unwrap_or(0), today)?;
    }
    let dates = format!(r#"<ul class="dates">{dates}</ul><details id="blank-days"><summary>빈 날도 보기</summary></details>"#);
    let n = left_count(&rows);
    let near_end = lo <= today && today <= hi && hi.since(today) < MONTH_END_DAYS && n != 0;
    let callout =
        if near_end { format!(r#"<div class="callout">이번 달 할 일이 {n}건 남았어요.</div>"#) } else { String::new() };
    let mut counts: IndexMap<&str, &Value> = IndexMap::new();
    for t in items(at(p, "note_tags")?)? {
        counts.insert(s_of(at(t, "tag")?)?, at(t, "n")?);
    }
    let mut notes = Vec::new();
    for t in NOTE_TYPES {
        if let Some(c) = counts.get(t).filter(|c| truthy(c)) {
            let href = e(&format!("/notes?{}", engram_core::py::urlencode(&[("tag", t)])));
            notes.push(bujo_li(Some("note"), &format!(r#"<a href="{href}">{t}</a>"#), &mark(&str_of(c)), "", "", &Value::Null, "")?);
        }
    }
    let (mut left, mut done) = (Vec::new(), Vec::new());
    for r in &rows {
        let got = task_bujo(r.0, r.1, &r.2)?;
        if r.0 == "done" { done.push(got) } else { left.push(got) }
    }
    let list = if !left.is_empty() || done.is_empty() { log(&left, "할 일이 없어요") } else { String::new() };
    Ok(format!(
        r#"{}<div class="stack">{}{}{}</div>"#,
        card("event", "날짜", format!("일정 {}", cli::len(events)?), &dates),
        habit_grid(at(d, "routines")?, &days, today)?,
        card_opt("task", "이달 할 일", format!("남음 {n}"), &(callout + &list + &fold("done", "완료", &done)), to("/tasks")),
        card_opt("note", "이달 노트", str_of(at(p, "notes_total")?), &log(&notes, "노트가 없어요"), to("/notes"))
    ))
}

pub(super) fn day_move_label(target: Date, today: Date, forward: bool) -> R<String> {
    let word = if target == plus(today, -1)? {
        "어제"
    } else if target == today {
        "오늘"
    } else if target == plus(today, 1)? {
        "내일"
    } else if forward {
        "다음 날"
    } else {
        "전날"
    };
    Ok(if forward { format!("{word} >") } else { format!("< {word}") })
}

/// 머리의 이전·다음 단추. 「‹ 어제」·「다음 주 ›」의 이름은 폰에서 숨고 기호만 남는다(달력과 같게).
pub fn arrow_a(href: &str, text: &str) -> String {
    let (glyph, name, lead) = match (text.strip_prefix("< "), text.strip_suffix(" >")) {
        (Some(name), _) => (icon("chevron-left"), name, true),
        (None, Some(name)) => (icon("chevron-right"), name, false),
        (None, None) => (String::new(), text, false),
    };
    let label = format!(r#"<span class="lbl">{}</span>"#, e(name));
    let inner = if lead { glyph + &label } else { label + &glyph };
    format!(r#"<a class="arr" href="{}" aria-label="{}">{inner}</a>"#, e(href), e(name))
}

fn day_head(lo: Date, soon: Option<&Value>, back: &str, fwd: &str) -> R<String> {
    let line = match soon {
        Some(s) => {
            let at_time = ev_lead(s)?;
            format!(r#"<p class="soon">{}{}</p>"#, tm(if at_time.is_empty() { "종일" } else { &at_time }), item_a(s)?)
        }
        None => String::new(),
    };
    Ok(format!(r#"<div class="head">{back}<h1>{}</h1>{fwd}</div>{line}"#, e(&day_label(&lo.iso())?)))
}

/// 일간 찾기 띠 아래의 한 줄. Enter 로 노트 페이지와 같은 note 쓰기를 하고, 태그는 그 칸의 기본인 메모다.
fn quick_note() -> String {
    r#"<form class="note quick fields" data-tag="메모"><input type="text" name="log" maxlength="10000" placeholder="메모 추가 | 떠오른 생각" aria-label="노트"><p class="parse" role="status"></p><p class="said" role="status"></p></form>"#.to_owned()
}

/// 여러 줄 붙여넣기. 줄마다 할 일·일정·메모 칸과 같은 한 줄 풀이로 풀어 미리보기 표를 보이고 한 번에 넣는다(edit.js 의 mlook·msend).
/// +프로젝트·@영역·@사람 후보는 옆의 할 일 칸(form.add)에 실린 것을 같이 쓴다.
fn quick_many(lo: Date, today: Date) -> String {
    format!(
        r#"<form class="many fields" data-day="{lo}" data-today="{today}"><textarea name="lines" rows="4" maxlength="20000" placeholder="여러 줄 붙여넣기 | [할 일] 내일 전화&#10;[일정] 금 15:00 미팅&#10;[메모] 떠오른 생각" aria-label="여러 줄 붙여넣기"></textarea><p class="parse" role="status"></p><table class="mprev" hidden><thead><tr><th scope="col">종류</th><th scope="col">내용</th><th scope="col">풀이</th></tr></thead><tbody></tbody></table><p class="mgo"><button type="submit" disabled>추가</button></p><p class="said" role="status"></p></form>"#
    )
}

/// 일간 맨 위의 더하는 한 줄. 메모·할 일·일정·여러 줄 가운데 고른 칸 하나만 보인다(page.css 가 `data-q` 로 가리고, edit.js 가 고른 것을 기기에 남긴다).
/// 앞의 칸 셋은 전과 같은 form 이라 저장하는 길도 그대로다.
fn quick_add(lo: Date, today: Date, projects: &Value) -> R<String> {
    let kinds: String = [("note", "메모"), ("task", "할 일"), ("event", "일정"), ("many", "여러 줄")]
        .iter()
        .map(|(k, word)| format!(r#"<button type="button" data-q="{k}" aria-pressed="{}">{word}</button>"#, *k == "note"))
        .collect();
    Ok(format!(
        r#"<div class="qadd" data-q="note"><div class="qseg" role="group" aria-label="추가할 항목">{kinds}</div>{}{}{}{}</div>"#,
        quick_note(),
        add_form(Some(&lo.iso()), today, projects, None)?,
        ev_form(lo, today),
        quick_many(lo, today)
    ))
}

pub fn board(d: &Value, tiles: &Value) -> R<String> {
    let (p, s, view) = (at(d, "period")?, at(d, "status")?, s_of(at(d, "view")?)?);
    let (lo, hi) = (day_at(d, "lo")?, day_at(d, "hi")?);
    let (v, cls, triage) = (view_of(view)?, overall(s)?, at(d, "triage")?);
    let (back, fwd) = (bounds(view, plus(lo, -1)?)?.0, plus(hi, 1)?);
    let arrow = |day: Date, text: &str| arrow_a(&format!("/?view={view}&at={day}"), text);
    let key: String = GLYPHS.iter().map(|(g, name, k)| format!(r#"<b class="{k}">{}</b>{}"#, e(g), e(name))).collect();
    let day = view == "day";
    let plan = if day { Some(agenda(d)?) } else { None };
    let legend = format!(r#"<p class="key">기호{key}</p>"#);
    let numbers = if day {
        String::new()
    } else {
        // 추이는 오늘이 든 기간을 볼 때만 붙인다. 지난 기간에 「최근 7일」이 붙으면 헷갈린다
        let now = Date::of(s_of(at(p, "today")?)?)?;
        let trend = if lo <= now && now <= hi { get(d, "trend")? } else { &Value::Null };
        let mut list = String::new();
        for x in items(tiles)? {
            let (big, line, kind) = tile_value(x, d)?;
            list += &tile_with(x, &big, &line, kind, &tile_spark(s_of(at(x, "value")?)?, trend, get(d, "owner")?)?)?;
        }
        // 레벨은 지금의 값이라 화면이 오늘이 든 기간에만 읽어 온다. 못 읽었으면 칸이 없다
        let level = get(d, "progress")?;
        if truthy(level) {
            list += &level_tile(level)?;
        }
        format!(r#"<div class="tiles">{list}</div>"#)
    };
    let shown = Date::of(s_of(at(p, "today")?)?)?;
    let now = if lo <= shown && shown <= hi {
        String::new()
    } else {
        format!(r#"<a class="arr now" href="{}">오늘</a>"#, if day { "/".to_owned() } else { format!("/?view={view}") })
    };
    let head = if let Some(plan) = &plan {
        let forth = arrow(fwd, &day_move_label(fwd, shown, true)?) + &now;
        day_head(lo, plan.soon, &arrow(back, &day_move_label(back, shown, false)?), &forth)?
    } else {
        let pill = if truthy(triage) {
            format!(r#"<a class="pill warn" href="{}">확인 필요 {}</a>"#, e(&triage_href()), str_of(triage))
        } else {
            String::new()
        };
        let (word_back, word_fwd, label) = if view == "week" {
            ("< 지난 주".to_owned(), "다음 주 >".to_owned(), format!("{} ~ {}", md_w(lo), md_w(hi)))
        } else {
            (format!("< {}월", back.m), format!("{}월 >", fwd.m), format!("{}년 {}월", lo.y, lo.m))
        };
        format!(r#"<div class="head">{}<h1>{}</h1>{}{now}{pill}</div>"#, arrow(back, &word_back), e(&label), arrow(fwd, &word_fwd))
    };
    let (today, word) = (today_of(d)?, now_word(d)?);
    let quick = if day { quick_add(lo, today, at(d, "projects")?)? } else { String::new() };
    let (attn, body) = match &plan {
        Some(plan) => day_grid(d, tiles, plan, lo, hi, today, word)?,
        None if view == "week" => (String::new(), week_grid(d, lo, today)?),
        None => (String::new(), month_grid(d, lo, hi, today)?),
    };
    // 주간 보기에서 그 주의 리뷰로 간다(앞날의 주에는 리뷰가 없다)
    let review = if view == "week" && lo <= shown {
        format!(r#"<p class="more"><a class="chip" href="/review?at={lo}">주간 리뷰</a></p>"#)
    } else {
        String::new()
    };
    let rates = if plan.is_none() && view == "week" { week_rates(at(d, "routines")?)? + &review } else { String::new() };
    Ok(format!(
        r#"{head}{}{numbers}{attn}{quick}{rates}<div class="grid {}">{body}</div>{legend}<p class="f">백업 {} | 복원 점검 {} | <a href="/status">상태 <span class="{cls}">{}</span></a></p>"#,
        search_bar("", Some((view, lo, hi, shown))),
        v.grid,
        e(&short_time(at(s, "backup_at")?)?),
        e(&restore_text(s)?),
        es(s, "overall")?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_draw_the_last_seven_days_of_their_own_count() {
        let trend = json::loads(
            r#"{"days": [], "done": [9, 9, 1, 2, 3, 4, 5, 6, 7], "notes": [0, 0, 0, 0, 0, 0, 0, 0, 0],
                "by_actor": [{"actor": "me", "n": [9, 9, 9, 9, 9, 9, 9, 9, 9]}, {"actor": "a", "n": [0, 0, 1, 0, 0, 0, 0, 0, 2]},
                             {"actor": "b", "n": [0, 0, 1, 0, 0, 0, 0, 0, 0]}]}"#,
        )
        .unwrap();
        let me = Value::str("me");
        assert_eq!(tile_spark("task", &trend, &me).unwrap(), spark_said(&[1, 2, 3, 4, 5, 6, 7], "완료"), "끝 일곱 날만");
        assert_eq!(tile_spark("note", &trend, &me).unwrap(), "", "전부 0 이면 선이 없다");
        assert_eq!(tile_spark("bot", &trend, &me).unwrap(), spark_said(&[2, 0, 0, 0, 0, 0, 2], "기록"), "봇은 소유자를 빼고 더한다");
        assert_eq!(tile_spark("event", &trend, &me).unwrap(), "", "추이가 없는 칸");
        assert_eq!(tile_spark("task", &Value::Null, &me).unwrap(), "", "추이를 못 읽었으면 숫자만");
        let t = fixed_tile("/tasks", "할 일", "task");
        let plain = tile(&t, &Value::int(3), "밀림 0", "").unwrap();
        assert_eq!(tile_with(&t, &Value::int(3), "밀림 0", "", "").unwrap(), plain, "선이 없으면 전과 같은 글자다");
        assert!(tile_with(&t, &Value::int(3), "밀림 0", "", "<svg/>").unwrap().ends_with("<svg/></a>"));
    }

    #[test]
    fn week_shows_routine_rates_above_the_days() {
        let routines = json::loads(r#"[{"label": "산책", "cells": ["done", "missed", "due", "free", "none", "none", "none"]}]"#).unwrap();
        let want = format!(
            r#"<div class="wrates"><ul class="rates"><li><span>산책</span><span class="m">1/2</span>{}</li></ul></div>"#,
            bar(1, 2)
        );
        assert_eq!(week_rates(&routines).unwrap(), want);
        assert_eq!(week_rates(&Value::Null).unwrap(), "", "루틴을 못 읽었으면 줄이 없다");
        let idle = json::loads(r#"[{"label": "피아노", "cells": ["free", "due", "none"]}]"#).unwrap();
        assert_eq!(week_rates(&idle).unwrap(), "", "지난 날이 없으면 줄이 없다");
    }

    #[test]
    fn routine_rates_count_done_over_done_and_missed() {
        let routines = json::loads(
            r#"[{"label": "산책", "cells": ["done", "missed", "done", "free", "due", "none", "done"]},
                {"label": "피아노", "cells": ["free", "due", "none"]}]"#,
        )
        .unwrap();
        let rows: Vec<&Value> = items(&routines).unwrap().iter().collect();
        let want = format!(r#"<ul class="rates"><li><span>산책</span><span class="m">3/4</span>{}</li></ul>"#, bar(3, 4));
        assert_eq!(habit_rates(&rows).unwrap(), want, "지난 날이 없는 루틴은 줄이 없다");
    }
}
