//! 원고 고르기(/write)의 진행표. 원고마다 회차 수, 합계 글자(공백 포함), 목표를 채운 회차, 진행 분포, 마지막에 고친 날과 그 글을 보인다.
//! 요약은 `/ms/books` 한 번으로 읽는다. 그 읽기가 없으면(옛 API) 이름만 보인다.
//! 이름 아래에는 오늘 쓴 양(하루 목표가 있으면 「오늘 1,240 / 3,000자」)과 최근 14일 막대가 붙는다(`/ms/daily`, 072). 14일 동안 쓴 것도 목표도 없으면 그리지 않는다.
//! 줄 끝의 「보관」은 원고(프로젝트)의 단계를 보관으로 바꾼다. 글과 자료는 그대로이고, 보관한 원고는 표에서 빠져
//! 아래 접힌 「보관한 원고」에 모이며 「다시 꺼내기」로 돌아온다(edit.js 의 review, 동작 `archive`·`resume`).
//! 이 표에서는 보관한 원고에만 「완전 삭제」가 있다(보관하지 않은 원고는 원고 화면 차례의 「원고 삭제」로 지운다). 지울 수를 먼저 보이고 제목을 똑같이 입력해야 지운다(edit.js 의 wipe, 동작 `ms-purge`).

use super::write::{day_word, grouped};
use super::*;
use crate::edits::{MS_BOOK, MS_SHELF};

/// 진행(`scene_status`)의 차례와 색 자리(page.css 의 `.wstack .s1` …). 그 밖의 값과 상태 없음은 바탕색이다.
const STAGES: [&str; 4] = ["구상", "초고", "수정", "완성"];
/// 프로젝트의 공통 단계 가운데 원고를 표에서 빼는 것.
const SHELVED: &str = "보관";

/// 줄 끝 단추. `name` 은 이미 HTML 로 바꾼 이름이다.
fn shelf_button(op: &str, word: &str, name: &str) -> String {
    format!(r#"<span class="wrv"><button type="button" data-rv="{op}" aria-label="{name} {word}">{word}</button></span>"#)
}

/// 접힌 「보관한 원고」. 없으면 그리지 않는다.
fn shelf(gone: &IndexMap<String, String>) -> String {
    if gone.is_empty() {
        return String::new();
    }
    let li: String = gone
        .iter()
        .map(|(id, name)| {
            format!(
                r#"<li data-pid="{id}"><a href="/write/{id}">{name}</a>{}<div class="wipe" data-id="{id}" data-kind="project" data-title="{name}"><button type="button" class="bad" data-wipe="ms-purge" aria-label="{name} 완전 삭제">완전 삭제</button><div class="ask" hidden></div>{SAID}</div></li>"#,
                shelf_button("resume", "보관 해제", name)
            )
        })
        .collect();
    format!(
        r#"<details class="wshelf"><summary>보관한 원고 <span class="c">{}</span></summary><ul>{li}</ul><p class="m">보관한 원고의 글과 자료는 그대로 있어요. '완전 삭제'는 원고와 그 안의 글을 지우고 되돌릴 수 없어요. 자료집의 시트는 남아요.</p></details>"#,
        gone.len()
    )
}

/// 진행 분포 막대. 인라인 style 이 막혀 있어(CSP) 길이는 SVG 속성으로 넣는다. 수는 읽어 주는 이름과 `title` 에 있다.
fn stack(by: &Value) -> R<String> {
    let Value::Dict(by) = by else { return Ok(String::new()) };
    let mut total = 0;
    let mut counts = Vec::new();
    for (name, n) in by {
        let n = num(n)?.max(0);
        total += n;
        if n > 0 {
            counts.push((name.as_str(), n));
        }
    }
    if total == 0 {
        return Ok(String::new());
    }
    // 틀에 둔 차례대로, 그 밖의 값은 뒤에
    counts.sort_by_key(|(name, _)| STAGES.iter().position(|s| s == name).unwrap_or(STAGES.len()));
    let (mut rects, mut words, mut x) = (String::new(), Vec::new(), 0);
    for (name, n) in counts {
        words.push(format!("{} {n}", if name.is_empty() { "상태 없음" } else { name }));
        if let Some(i) = STAGES.iter().position(|s| *s == name) {
            // 만분율. 적어도 한 칸(1%)은 보이게 하고 끝을 넘지 않는다
            let w = (n * 10000 / total).max(100).min(10000 - x);
            rects += &format!(r#"<rect class="s{}" x="{}" width="{}" height="4"/>"#, i + 1, hundredth(x), hundredth(w));
            x += w;
        }
    }
    let label = e(&words.join(" | "));
    Ok(format!(
        r#"<svg class="wstack" viewBox="0 0 100 4" preserveAspectRatio="none" role="img" aria-label="{label}"><title>{label}</title><rect class="t" width="100" height="4"/>{rects}</svg>"#
    ))
}

/// 오늘 쓴 양과 최근 날들의 막대. `d` 는 `/ms/daily` 의 원고 한 줄이다. 막대 높이는 그 기간에 가장 많이 쓴 날(목표가 더 크면 목표)에 맞춘다.
/// 목표를 채운 날은 `full`, 쓰지 않은 날은 바닥 선(`z`)이다. 인라인 style 이 막혀 있어(CSP) 높이는 SVG 속성으로 넣는다.
fn today(d: &Value) -> R<String> {
    let days = items(at(d, "days")?)?;
    let target = match get(d, "target")? {
        Value::Null => 0,
        t => num(t)?,
    };
    let mut top = target.max(1);
    let mut sum = 0;
    for day in days {
        let n = num(at(day, "chars")?)?;
        top = top.max(n);
        sum += n;
    }
    if sum == 0 && target == 0 {
        return Ok(String::new());
    }
    let mut rects = String::new();
    for (i, day) in days.iter().enumerate() {
        let n = num(at(day, "chars")?)?;
        // 높이 16 가운데 적어도 2. 쓰지 않은 날은 바닥 선 1
        let (h, class) = match n {
            0 => (1, "z"),
            n if target > 0 && n >= target => ((n * 16 / top).max(2), "full"),
            n => ((n * 16 / top).max(2), ""),
        };
        rects += &format!(r#"<rect class="{class}" x="{}" y="{}" width="4" height="{h}"/>"#, i * 6, 16 - h);
    }
    let label = e(&format!("최근 {}일 {}자", days.len(), grouped(&Value::int(sum))?));
    let full = if target > 0 && num(at(d, "today")?)? >= target { " full" } else { "" };
    Ok(format!(
        r#"<span class="wtoday{full}">{}<svg class="wspark" viewBox="0 0 {} 16" role="img" aria-label="{label}"><title>{label}</title>{rects}</svg></span>"#,
        day_word(d)?,
        (days.len() * 6).max(6) - 2
    ))
}

/// 만분율을 `12.34` 로.
fn hundredth(n: i128) -> String {
    format!("{}.{:02}", n / 100, n % 100)
}

/// 원고 한 줄. `b` 는 `/ms/books` 의 줄이고, 없으면 이름만 보인다.
fn book_li(id: &str, name: &str, b: Option<&Value>, wrote: &str, today: Date) -> R<String> {
    let link = format!(r#"<a href="/write/{id}">{name}</a>"#);
    let put = shelf_button("archive", SHELVED, name);
    let Some(b) = b else { return Ok(format!(r#"<li data-pid="{id}"><span class="n">{link}{wrote}</span>{put}</li>"#)) };
    let edited = get(b, "edited")?;
    let go = if truthy(edited) {
        format!(r#"<a class="go m" href="/write/{id}?at={}">이어 쓰기 > {}</a>"#, id_of(edited, "id")?, es(edited, "title")?)
    } else {
        String::new()
    };
    let episodes = num(get(b, "episodes")?)?;
    // 회차로 쓰지 않는 원고는 글 수(진행 분포에 든 회차·장면)를 보이고 목표 칸은 비운다.
    // 요약의 `notes` 는 글 수가 아니라 원고의 메모 칸이다
    let (count, full) = if episodes > 0 {
        (format!("{episodes}화"), format!(r#"<span class="k">목표 달성 </span>{} / {episodes}"#, num(get(b, "episodes_full")?)?))
    } else {
        let mut written = 0;
        if let Value::Dict(by) = get(b, "by_status")? {
            for n in by.values() {
                written += num(n)?.max(0);
            }
        }
        (format!("글 {written}"), String::new())
    };
    let day = match get(b, "edited_at")? {
        Value::Null => String::new(),
        at => year_md(&stamp_day(at)?.iso(), today)?,
    };
    Ok(format!(
        r#"<li data-pid="{id}"><span class="n">{link}{go}{wrote}</span><span class="st"><span class="num">{count}</span><span class="num">{}자</span><span class="num full">{full}</span></span>{}<span class="num day">{day}</span>{put}</li>"#,
        grouped(get(b, "total_chars_sp")?)?,
        match stack(get(b, "by_status")?)? {
            s if s.is_empty() => r#"<span class="wstack"></span>"#.to_owned(),
            s => s,
        }
    ))
}

/// 원고 고르기(/write). 메뉴 「원고」가 여는 곳이다. `rows` 는 `/projects?all=1` 이고 틀이 「원고」인 프로젝트만 원고 화면으로 잇는다.
/// `books` 는 `/ms/books`(최근에 고친 순)이고 그 차례로 줄을 세운다. 요약에 없는 원고는 이름만 뒤에 둔다. `books` 가 없으면(null) 전부 이름만이다.
/// `daily` 는 `/ms/daily?days=14`(원고마다 오늘 쓴 양과 날마다의 양)이고 없으면(null, 072 전의 API) 그 줄이 없다.
pub fn write_picker(rows: &Value, books: &Value, daily: &Value, today: Date) -> R<String> {
    let mut wrote = IndexMap::new();
    if truthy(daily) {
        for d in items(at(daily, "items")?)? {
            wrote.insert(id_of(d, "id")?, self::today(d)?);
        }
    }
    let wrote = |id: &str| wrote.get(id).map_or("", String::as_str);
    let (mut names, mut gone) = (IndexMap::new(), IndexMap::new());
    for p in items(rows)? {
        if is(get(p, "type")?, MS_BOOK) {
            let to = if is(get(p, "stage")?, SHELVED) { &mut gone } else { &mut names };
            to.insert(str_of(at(p, "id")?), es(p, "name")?);
        }
    }
    // 자료집(틀 「자료집」)은 진행표에 세지 않고 표 아래에 이름만 둔다. 누르면 원고 화면처럼 열려 시트를 고친다
    let shelves: Vec<String> = items(rows)?
        .iter()
        .filter(|p| get(p, "type").is_ok_and(|t| is(t, MS_SHELF)))
        .map(|p| bujo_li(None, &format!(r#"<a href="/write/{}">{}</a>"#, id_of(p, "id")?, es(p, "name")?), "", "", "", &Value::Null, ""))
        .collect::<R<_>>()?;
    let shelves = if shelves.is_empty() { String::new() } else { format!("<h2>{MS_SHELF}</h2>{}", log(&shelves, "")) };
    let total = names.len();
    let gone = shelf(&gone);
    let form = pnew_form("project", MS_BOOK, MS_BOOK);
    if !truthy(books) {
        let li: Vec<String> = names
            .iter()
            .map(|(id, name)| bujo_li(None, &format!(r#"<a href="/write/{id}">{name}</a>"#), "", "", "", &Value::Null, ""))
            .collect::<R<_>>()?;
        return Ok(page_head(MS_BOOK, total)
            + &format!(r#"<div class="sheet">{}</div>"#, bare("project", &(form + &log(&li, "원고가 아직 없어요") + &gone + &shelves))));
    }
    let mut li = Vec::new();
    for b in items(at(books, "items")?)? {
        let id = id_of(b, "id")?;
        if let Some(name) = names.shift_remove(&id) {
            li.push(book_li(&id, &name, Some(b), wrote(&id), today)?);
        }
    }
    for (id, name) in &names {
        li.push(book_li(id, name, None, wrote(id), today)?);
    }
    let table = if li.is_empty() {
        r#"<p class="m">원고가 아직 없어요</p>"#.to_owned()
    } else {
        let head = r#"<li class="h" aria-hidden="true"><span>원고</span><span class="st"><span>회차</span><span>합계 글자</span><span>목표 달성 회차</span></span><span>진행 분포</span><span>수정일</span><span></span></li>"#;
        let legend: String = STAGES.iter().enumerate().map(|(i, s)| format!(r#"<span class="s{}">{s}</span>"#, i + 1)).collect();
        format!(r#"<ul class="wbooks">{head}{}</ul><p class="wlegend m">{legend}<span class="s0">상태 없음</span></p>"#, li.concat())
    };
    Ok(page_head(MS_BOOK, total) + &format!(r#"<div class="sheet">{}</div>"#, bare("project", &(form + &table + &gone + &shelves))))
}
