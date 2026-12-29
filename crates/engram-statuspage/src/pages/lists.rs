//! 할 일, 인박스, 루틴, 검색 페이지.

use super::*;

fn task_li(it: &Value, owner: &Value) -> R<String> {
    if is(at(it, "status")?, "done") {
        let by = str_of(&who_of(it, "done_by", "done_said_by", owner)?);
        return task_row("done", it, &mark(&format!("완료 {} | {by}", cli::hm(at(it, "done_at")?)?)), true, false);
    }
    let overdue = truthy(at(it, "overdue")?);
    let mut bits = Vec::new();
    if overdue {
        bits.push(format!("{}부터", cli::md(at(it, "day")?)?));
    }
    let chip = if truthy(at(it, "blocked")?) { state_chip("막힘") } else { String::new() };
    let badge = if bits.is_empty() && chip.is_empty() {
        String::new()
    } else {
        format!(r#"<span class="badge">{}</span>"#, some_of(&[&chip, &e(&bits.join(" | "))], " "))
    };
    task_row(if overdue { "carried" } else { "open" }, it, &badge, true, true)
}

/// 이번 주에 올 일의 줄. 날짜와 요일을 곁에 적는다.
fn ahead_li(it: &Value) -> R<String> {
    let day = s_of(at(it, "day")?)?;
    task_row("open", it, &mark(&format!("{} {}", cli::md(at(it, "day")?)?, weekday_of(Date::of(day)?))), true, true)
}

/// 할 일을 때로 묶는다: 밀린 일 → 오늘 → 이번 주(`ahead`, 내일부터 일요일까지의 기간. 못 읽었으면 Null 이고 그 묶음이 없다) → 완료 → 날짜 없는 할 일.
/// 프로젝트는 줄마다 이름표로 적는다.
pub fn task_groups(d: &Value, owner: &Value, is_bare: bool, add: &str, ahead: &Value) -> R<String> {
    let tasks = items(at(d, "tasks")?)?;
    let (mut late, mut now, mut done) = (Vec::new(), Vec::new(), Vec::new());
    for it in tasks {
        let li = task_li(it, owner)?;
        if is(at(it, "status")?, "done") {
            done.push(li);
        } else if truthy(at(it, "overdue")?) {
            late.push(li);
        } else {
            now.push(li);
        }
    }
    let mut soon = Vec::new();
    if truthy(ahead) {
        let today = s_of(at(d, "date")?)?;
        for it in items(at(ahead, "tasks")?)? {
            let day = at(it, "day")?;
            if truthy(day) && s_of(day)? > today && !is(at(it, "status")?, "done") {
                soon.push(ahead_li(it)?);
            }
        }
    }
    let mut left = String::new();
    for (word, rows) in [("밀린 일", &late), ("오늘", &now), ("이번 주", &soon)] {
        if !rows.is_empty() {
            left += &format!(r#"<h3>{word} <span class="c">{}</span></h3>{}"#, rows.len(), log(rows, ""));
        }
    }
    let shut = if done.is_empty() {
        String::new()
    } else {
        format!(r#"<details id="done"><summary>완료 {}</summary>{}</details>"#, done.len(), log(&done, ""))
    };
    let rows = if left.is_empty() && done.is_empty() { r#"<p class="m">할 일이 없어요</p>"#.to_owned() } else { left + &shut };
    let loose = undated_rows(d, ahead)?;
    let (inside, below) = if loose.starts_with("<details") { (loose, String::new()) } else { (String::new(), loose) };
    let n = open_count(tasks)?;
    let inner = format!("{add}{rows}{inside}{SAID}");
    Ok(card_opt("task", "할 일", format!("남음 {n}"), &inner, Opt { bare: is_bare, ..Opt::default() }) + &below)
}

/// 날짜 없는 할 일. 목록(`ahead` 의 `undated`)을 읽었으면 「완료 N」처럼 접힌 줄로 두고, 펼친 줄을 누르면 수정 칸에서 날짜를 정한다.
/// 목록을 못 읽었으면(`ahead` 가 Null) 오늘 답의 수만 글자로 적는다.
fn undated_rows(d: &Value, ahead: &Value) -> R<String> {
    if !truthy(ahead) {
        let n = at(d, "undated")?;
        return Ok(if truthy(n) {
            format!(r#"<p class="m">날짜 없는 할 일 {}개</p>"#, str_of(n))
        } else {
            r#"<p class="m">날짜 없는 할 일이 없어요</p>"#.to_owned()
        });
    }
    let list = items(at(ahead, "undated")?)?;
    if list.is_empty() {
        return Ok(r#"<p class="m">날짜 없는 할 일이 없어요</p>"#.to_owned());
    }
    let total = num(at(ahead, "undated_total")?)?;
    let li = list.iter().map(|it| task_row("open", it, "", true, true)).collect::<R<Vec<_>>>()?;
    let more = total - li.len() as i128;
    let tail = if more > 0 { format!(r#"<p class="m">외 {more}개</p>"#) } else { String::new() };
    Ok(format!(
        r#"<details id="undated"><summary>날짜 없는 할 일 {total}</summary><p class="m">줄을 누르면 날짜를 정할 수 있어요</p>{}{tail}</details>"#,
        log(&li, "")
    ))
}

fn open_count(tasks: &[Value]) -> R<usize> {
    let mut n = 0;
    for it in tasks {
        n += usize::from(!is(at(it, "status")?, "done"));
    }
    Ok(n)
}

/// 할 일 화면. 넓은 화면(1200px~)에서는 줄을 누르면 고치는 칸이 오른쪽 패널로 뜬다(page.css 의 `.sheet.tasks`). 인박스 화면도 같은 이름을 써서 같이 뜬다.
/// `ai` 는 이미 그린 「AI가 끝낸 일」 카드(`rondo_lines_card`, 론도를 켠 설정에서만)이고 맨 아래에 둔다.
pub fn tasks_page(today: &Value, owner: &Value, projects: &Value, ahead: &Value, ai: &str) -> R<String> {
    let n = open_count(items(at(today, "tasks")?)?)?;
    let day = at(today, "date")?;
    let add = add_form(Some(s_of(day)?), Date::of(s_of(day)?)?, projects, None)?;
    Ok(page_head("할 일", format!("남음 {n}"))
        + &format!(r#"<div class="sheet tasks">{}{ai}</div>"#, task_groups(today, owner, true, &add, ahead)?))
}

pub(super) fn day_mark(it: &Value) -> R<String> {
    let day = at(it, "day")?;
    Ok(mark(&if truthy(day) { cli::md(day)? } else { "날짜 없음".to_owned() }))
}

pub fn inbox_rows(page: &Value, today: Date) -> R<Vec<String>> {
    let rows = items(at(page, "todo")?)?.iter().chain(items(at(page, "blocked")?)?).collect();
    let tasks = sort_keyed(rows, |it: &&Value| Ok((text_or(at(it, "day")?, "9999")?, num(at(it, "id")?)?)))?;
    let iso = today.iso();
    tasks
        .iter()
        .map(|it| {
            let badge = if is(at(it, "day")?, &iso) { mark("오늘까지") } else { day_mark(it)? };
            task_row("open", it, &badge, true, true)
        })
        .collect()
}

fn closed_rows(rows: &Value, total: &Value, key: &str) -> R<String> {
    if !truthy(rows) {
        return Ok(String::new());
    }
    let newest = sort_keyed(items(rows)?.iter().collect(), |it: &&Value| Ok(Reverse(num(at(it, "id")?)?)))?;
    let more = num(total)? - newest.len() as i128;
    let li = newest.iter().map(|it| task_row(key, it, &day_mark(it)?, true, false)).collect::<R<Vec<_>>>()?;
    let tail = if more > 0 { format!(r#"<p class="m">외 {more}개</p>"#) } else { String::new() };
    Ok(log(&li, "") + &tail)
}

fn inbox_card(page: &Value, today: Date, is_bare: bool, projects: &Value) -> R<String> {
    let rows = inbox_rows(page, today)?;
    let (done, dropped) = (at(page, "done_total")?, at(page, "cancelled_total")?);
    let shut = format!(
        r#"<details id="inbox-closed"><summary>완료 {} | 취소 {}</summary>{}{}</details>"#,
        str_of(done),
        str_of(dropped),
        closed_rows(at(page, "done")?, done, "done")?,
        closed_rows(at(page, "cancelled")?, dropped, "dropped")?
    );
    let inner = format!("{}{}{shut}{SAID}", add_form(None, today, projects, None)?, log(&rows, "인박스가 비었어요"));
    Ok(card_opt("inbox", INBOX, format!("남음 {}", rows.len()), &inner, Opt { bare: is_bare, ..Opt::default() }))
}

pub fn inbox_page(page: &Value, today: Date, projects: &Value) -> R<String> {
    let left = cli::len(at(page, "todo")?)? + cli::len(at(page, "blocked")?)?;
    Ok(page_head(INBOX, format!("남음 {left}"))
        + &format!(r#"<div class="sheet tasks">{}</div>"#, inbox_card(page, today, true, projects)?))
}

fn day_buttons(days: &[Value]) -> String {
    let mut out = r#"<span class="days" role="group" aria-label="요일">"#.to_owned();
    for (i, w) in cli::DAYS.iter().enumerate() {
        let n = i + 1;
        let on = days.iter().any(|d| same(d, &Value::int(n as i128)));
        out += &format!(r#"<button type="button" data-d="{n}" aria-pressed="{}">{w}</button>"#, if on { "true" } else { "false" });
    }
    out + r#"<button type="button" class="every">매일</button></span>"#
}

fn routine_form(r: &Value, version: &str) -> R<String> {
    let paused = is(at(r, "state")?, "paused");
    let (act, word) = if paused { ("resume", "다시 하기") } else { ("pause", "쉬기") };
    let days = at(r, "days")?;
    // 요일은 눌린 요일 단추가 말하므로 다시 적지 않는다. 쉬는 루틴만 「쉼」을 앞에 둔다
    let since = format!("{}{}부터", if paused { "쉼, " } else { "" }, cli::md(at(r, "since")?)?);
    let list = items(days)?;
    Ok(format!(
        r#"<form class="routine" data-key="{}" data-version="{version}" data-days="{}"><input type="text" name="label" maxlength="40" value="{}" aria-label="이름" required>{}<p class="m">{}</p><span class="acts"><button class="save">저장</button><button type="button" data-act="{act}">{word}</button><button type="button" data-act="remove">삭제</button></span>{SAID}</form>"#,
        es(r, "key")?,
        list.iter().map(str_of).collect::<Vec<_>>().join(","),
        es(r, "label")?,
        day_buttons(list),
        e(&since)
    ))
}

pub fn routines_page(d: &Value) -> R<String> {
    let v = str_or(at(d, "version")?);
    let mut live = Vec::new();
    for r in items(at(d, "routines")?)? {
        if !is(at(r, "state")?, "ended") {
            live.push(r);
        }
    }
    let mut rows = live.iter().map(|r| routine_form(r, &v)).collect::<R<Vec<_>>>()?.concat();
    if rows.is_empty() {
        rows = r#"<p class="m">루틴이 없어요</p>"#.to_owned();
    }
    let new = format!(
        r#"<form class="routine new" data-version="{v}" data-days=""><input type="text" name="label" maxlength="40" placeholder="루틴 추가 | 물 마시기" aria-label="새 루틴 이름" required>{}<span class="acts"><button class="save">추가</button></span>{SAID}</form>"#,
        day_buttons(&[])
    );
    Ok(page_head(ROUTINE, live.len())
        + &format!(r#"<div class="sheet">{}{}</div>"#, bare("routine", &rows), card("routine", "새 루틴", "", &new)))
}

pub fn year_md(day: &str, today: Date) -> R<String> {
    let md = cli::md(&Value::str(day))?;
    let year = slice(day, 0, 4);
    Ok(if year == today.y.to_string() { md } else { format!("{year}/{md}") })
}

fn search_li(r: &Value, today: Date) -> R<String> {
    let sub = ex_span(r)?;
    let day = at(r, "day")?;
    let day = if truthy(day) { year_md(s_of(day)?, today)? } else { String::new() };
    let kind = at(r, "kind")?;
    let link = item_a(r)?;
    if is(kind, "event") {
        let lead = tm(&some_of(&[&day, &head5(at(r, "starts_at")?)?], " "));
        return bujo_li(Some("event"), &link, "", &lead, &sub, &Value::Null, "");
    }
    if is(kind, "note") {
        let badge = if day.is_empty() { String::new() } else { mark(&day) };
        return bujo_li(Some("note"), &link, &badge, &typ(&note_kind(at(r, "tags")?)?), &sub, &Value::Null, "");
    }
    let status = at(r, "status")?;
    let key = if is(status, "done") {
        "done"
    } else if is(status, "cancelled") {
        "dropped"
    } else {
        "open"
    };
    bujo_li(Some(key), &link, &mark(if day.is_empty() { "날짜 없음" } else { &day }), "", &sub, &Value::Null, "")
}

fn count_word(word: &str, n: usize) -> String {
    if n == 0 { String::new() } else { format!("{word} {n}") }
}

/// 글자로 찾은 것이 보인 것보다 더 있으면 `more` 에 지금 편 수(`n`)를 준다. 목록 끝에 「더 보기」가 붙고,
/// `SEARCH_MAX` 까지 편 뒤에는 링크 대신 낱말을 더해 좁혀 보라는 말을 낸다.
pub fn search_page(rows: &Value, q: &str, kind: Option<&str>, today: Date, more: Option<usize>) -> R<String> {
    // 검색어 안 거르기(API 의 query.rs)를 쓰는 법 한 줄
    let head = r#"<div class="head"><h1>검색</h1></div>"#.to_owned()
        + &search_bar(q, None)
        + r#"<p class="m">거르기: tag:태그 area:영역 kind:task|note|event after:2026-12-01(그날부터) before:2027-01-01(그날 전까지) -뺄말</p>"#;
    let href = |k: Option<&str>, n: Option<&str>| {
        let mut pairs = vec![("q", q)];
        pairs.extend(k.map(|k| ("k", k)));
        pairs.extend(n.map(|n| ("n", n)));
        e(&format!("/search?{}", engram_core::py::urlencode(&pairs)))
    };
    let body = if q.is_empty() {
        String::new()
    } else {
        let list = items(rows)?;
        // 끝난 할 일과 취소한 할 일은 인박스처럼 목록 아래 접힌 칸에 둔다. 찾은 수에는 그대로 든다
        let (mut li, mut shut, mut done, mut dropped) = (Vec::new(), Vec::new(), 0, 0);
        for r in list {
            let row = search_li(r, today)?;
            // 상태는 할 일에서만 읽는다(노트·일정 줄에는 없을 수 있다)
            let status = if is(at(r, "kind")?, "task") { at(r, "status")? } else { &Value::Null };
            if is(status, "done") {
                done += 1;
            } else if is(status, "cancelled") {
                dropped += 1;
            } else {
                li.push(row);
                continue;
            }
            shut.push(row);
        }
        let fold = if shut.is_empty() {
            String::new()
        } else {
            let word = some_of(&[&count_word("완료", done), &count_word("취소", dropped)], " | ");
            format!(r#"<details id="done"><summary>{word}</summary>{}</details>"#, log(&shut, ""))
        };
        let open = if li.is_empty() && !shut.is_empty() { String::new() } else { log(&li, "검색 결과가 없어요") };
        let count = format!("{}개{}", list.len(), if more.is_some() { " 이상" } else { "" });
        let cap = match more {
            None => String::new(),
            Some(n) if n >= SEARCH_MAX => format!(r#"<p class="m">최대 {SEARCH_MAX}개까지 표시 | 검색어를 추가해 좁혀 보세요</p>"#),
            Some(n) => {
                let next = (n + PAGE_ROWS).min(SEARCH_MAX).to_string();
                format!(r#"<p class="more"><a class="chip" href="{}">{PAGE_ROWS}개 더 보기</a></p>"#, href(kind, Some(&next)))
            }
        };
        // 종류 필터. 고르면 그 종류만 다시 찾는다(편 수는 처음으로)
        let chip = |k: Option<&str>, word: &str| {
            format!(r#"<a class="chip{}" href="{}">{word}</a>"#, if k == kind { " on" } else { "" }, href(k, None))
        };
        let chips: String = std::iter::once(chip(None, "전체")).chain(SEARCH_KINDS.iter().map(|(k, word)| chip(Some(k), word))).collect();
        format!(r#"<div class="chips">{chips}</div>"#) + &card("search", &format!("'{q}'"), count, &(open + &fold + &cap))
    };
    Ok(head + &format!(r#"<div class="sheet">{body}</div>"#))
}
