//! 주간 리뷰(2026-11-27). 한 주를 돌아볼 때 보는 것을 한 장에 모은다: 끝낸 일, 밀린 일, 검토할 프로젝트, 그 주의 회고.
//! 새 자료는 없다. 기간(`/period`), 오늘(`/day`), 프로젝트, 회고 노트를 읽어 다시 늘어놓는다. 고치는 것은 프로젝트 검토 단추뿐이다.

use super::*;

/// `d` 는 `period`(그 주), `today`(오늘의 할 일. 지난 주를 볼 때는 null), `projects`, `retro`(회고 노트 목록)다.
pub fn review_page(d: &Value, lo: Date, hi: Date, today: Date, owner: &Value) -> R<String> {
    let (lo_s, hi_s) = (lo.iso(), hi.iso());
    let this_week = lo <= today && today <= hi;
    let range = format!("{}/{} ~ {}/{}", lo.m, lo.d, hi.m, hi.d);
    let (prev, next) = (plus(lo, -7)?, plus(lo, 7)?);
    // 대시보드 주간 보기와 같은 이전, 다음 단추를 머리에 둔다. 앞날의 주는 없는 화면이라 다음 단추도 없다
    let back = board::arrow_a(&format!("/review?at={prev}"), "< 이전 주");
    let mut fwd = if next <= today { board::arrow_a(&format!("/review?at={next}"), "다음 주 >") } else { String::new() };
    if !this_week {
        fwd += r#"<a class="arr now" href="/review">이번 주</a>"#;
    }
    let head = format!(r#"<div class="head">{back}<h1>주간 리뷰</h1> <span class="c">{}</span>{fwd}</div>"#, e(&range));

    let mut done = Vec::new();
    for it in items(at(at(d, "period")?, "tasks")?)? {
        if is(at(it, "status")?, "done") {
            done.push(it);
        }
    }
    let done = sort_keyed(done, |it: &&Value| Ok((text_or(at(it, "day")?, "9999")?, num(at(it, "id")?)?)))?;
    // 줄 끝에는 끝낸 날을 적는다(옛 답에 없으면 할 일의 날짜)
    let when = |it: &Value| -> R<String> {
        match get(it, "done_at")? {
            Value::Str(t) if t.len() >= 10 => Ok(mark(&md_day(Date::of(&slice(t, 0, 10))?))),
            _ => day_mark(it),
        }
    };
    let done_li = done.iter().map(|it| task_row("done", it, &when(it)?, false, false)).collect::<R<Vec<_>>>()?;
    // 요일별 끝낸 일. 끝낸 날(없으면 할 일의 날짜)이 이 주 안인 것만 센다
    let mut per_day = [0i128; 7];
    for it in &done {
        let day = match get(it, "done_at")? {
            Value::Str(t) if t.len() >= 10 => slice(t, 0, 10),
            _ => text_or(at(it, "day")?, "")?,
        };
        if let Ok(day) = Date::of(&day)
            && lo <= day
            && day <= hi
        {
            per_day[day.since(lo) as usize] += 1;
        }
    }
    let mut late = Vec::new();
    if this_week {
        for it in items(at(at(d, "today")?, "tasks")?)? {
            if !is(at(it, "status")?, "done") && truthy(at(it, "overdue")?) {
                late.push(it);
            }
        }
    }
    // 주간 보기의 노트 수와 같은 기준이다(봇의 하루 기록은 빼고, 회고는 넣는다)
    let mut notes = 0;
    let period_notes = get(at(d, "period")?, "notes")?;
    if truthy(period_notes) {
        for x in items(period_notes)? {
            if board::has_tag(x, RETRO)? || !board::daily_note(x)? {
                notes += 1;
            }
        }
    }
    let mut sums = vec![format!("끝낸 일 <b>{}</b>", done_li.len())];
    if this_week {
        sums.push(format!("밀린 일 <b>{}</b>", late.len()));
    }
    sums.push(format!("노트 <b>{notes}</b>"));
    let summary = format!(
        r#"<div class="rvsum"><p>{}</p>{}<a class="go" href="/?view=week&amp;at={lo_s}">{}</a></div>"#,
        sums.join(r#"<span class="m"> | </span>"#),
        day_bars(&per_day),
        go_label("주간 보기 >")
    );
    // 레벨도 지금의 값이라 이번 주를 볼 때만 둔다. 못 읽었으면 줄이 없다
    let level = get(d, "progress")?;
    let level = if this_week && truthy(level) { level_line(level)? } else { String::new() };
    let mut out = head + &format!(r#"<div class="sheet review">{summary}{level}"#);
    out += &card("rvdone", "끝낸 일", done_li.len(), &log(&done_li, "이 주에 끝낸 일이 없어요"));

    // 밀린 일과 검토할 프로젝트는 지금의 상태라 이번 주를 볼 때만 둔다
    if this_week {
        let late = sort_keyed(late, |it: &&Value| Ok((text_or(at(it, "day")?, "9999")?, num(at(it, "id")?)?)))?;
        let late_li = late.iter().map(|it| task_row("open", it, &day_mark(it)?, false, true)).collect::<R<Vec<_>>>()?;
        let go = if late_li.is_empty() { "" } else { r#"<p class="m"><a href="/tasks">할 일에서 정리하기</a></p>"# };
        out += &card("rvlate", "밀린 일", late_li.len(), &(log(&late_li, "밀린 일이 없어요") + go));
        let stale = review_card(at(at(d, "projects")?, "project")?, today)?;
        out += &if stale.is_empty() {
            card("review", "검토할 프로젝트", 0, r#"<p class="m">검토할 프로젝트가 없어요</p>"#)
        } else {
            stale
        };
    }

    let mut retro = Vec::new();
    for it in items(at(at(d, "retro")?, "items")?)? {
        let day = at(it, "day")?;
        if truthy(day) && (lo_s.as_str()..=hi_s.as_str()).contains(&s_of(day)?) {
            // 줄 전체가 그 회고로 가는 링크다(공용 `.lrows`)
            let id = id_of(it, "id")?;
            let name = who_of(it, "created_by", "said_by", owner)?;
            retro.push(LRow {
                key: format!("retro-{id}"),
                href: Some(format!("/item/{id}")),
                title: no_bidi(s_of(at(it, "title")?)?),
                chip: String::new(),
                meta: vec![cli::md(day)?, s_of(&name)?.to_owned()],
                dim: false,
            });
        }
    }
    let write = r#"<p class="m"><a href="/retro">회고 쓰기</a></p>"#;
    let list = if retro.is_empty() { r#"<p class="m">이 주에 쓴 회고가 없어요</p>"#.to_owned() } else { lrows(&retro) };
    out += &card("note", RETRO, retro.len(), &(list + write));
    Ok(out + "</div>")
}

/// 요약 아래 한 줄: 이번 주에 쌓은 수, 지금 레벨, 다음 레벨까지 찬 만큼.
fn level_line(p: &Value) -> R<String> {
    let (into, per) = (num(at(p, "into")?)?, num(at(p, "per_level")?)?);
    Ok(format!(
        r#"<p class="rvlv">이번 주에 쌓은 것 <b>{}</b><span class="m"> | </span>레벨 <b>{}</b>{}<span class="m">다음까지 {}</span></p>"#,
        num(at(p, "week")?)?,
        num(at(p, "level")?)?,
        bar(into, per),
        per - into
    ))
}

const WEEKDAYS: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

/// 요일별 끝낸 일 막대 7개. 가장 많은 날이 가득 찬 높이이고, 0 인 날은 바닥 선만 남는다. 아래 줄에 요일과 수를 적는다.
fn day_bars(per_day: &[i128; 7]) -> String {
    let top = per_day.iter().copied().max().unwrap_or(0);
    if top <= 0 {
        return String::new();
    }
    let (mut rects, mut cells, mut said) = (String::new(), String::new(), Vec::new());
    for (i, n) in per_day.iter().enumerate() {
        let (h, class) = if *n == 0 { (1, r#" class="z""#) } else { ((n * 32 / top).max(3), "") };
        rects += &format!(r#"<rect{class} x="{}" y="{}" width="6" height="{h}"/>"#, i * 10 + 2, 32 - h);
        cells += &format!(r#"<span>{} <b>{n}</b></span>"#, WEEKDAYS[i]);
        said.push(format!("{} {n}", WEEKDAYS[i]));
    }
    let label = format!("요일별 끝낸 일 {}", said.join(", "));
    format!(
        r#"<div class="rvdays"><svg viewBox="0 0 70 32" preserveAspectRatio="none" role="img" aria-label="{label}"><title>{label}</title>{rects}</svg><p aria-hidden="true">{cells}</p></div>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_bars_scale_to_the_busiest_day() {
        let html = day_bars(&[2, 0, 4, 0, 0, 1, 0]);
        assert!(html.contains(r#"aria-label="요일별 끝낸 일 월 2, 화 0, 수 4, 목 0, 금 0, 토 1, 일 0""#), "{html}");
        assert!(html.contains(r#"<rect x="2" y="16" width="6" height="16"/><rect class="z" x="12" y="31" width="6" height="1"/><rect x="22" y="0" width="6" height="32"/>"#), "{html}");
        assert!(html.contains("<span>수 <b>4</b></span>"), "{html}");
        assert_eq!(day_bars(&[0; 7]), "");
    }
}
