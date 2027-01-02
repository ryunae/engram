//! 일정 화면.

use super::*;

const CAL_CHIPS: usize = 3;
const CAL_DOTS: usize = 3;
/// 주간 보기의 종일 줄은 두 줄까지다(셋 이상이면 하나와 「+N개」). 주마다 높이가 같아 밀어 넘길 때 뛰지 않는다.
const WK_CHIPS: usize = 2;
/// 주간 보기 시간축이 늘 보이는 시각(7시~22시). 이 밖의 일정이 있는 주만 그만큼 늘어난다.
const WK_HOURS: (i64, i64) = (7, 22);
/// 끝 시각이 없는 일정은 한 시간으로, 아주 짧은 일정은 30분으로 그린다.
const WK_LONG: i64 = 60;
const WK_SHORT: i64 = 30;

/// 달력의 틀: 한 달(월요일에 시작하는 6주) 또는 한 주(월요일부터, 시간축).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Month(Date),
    Week(Date),
    /// 그 날부터 사흘(폰에서 쓰는 시간축).
    Days(Date),
}

impl Span {
    /// 그 날이 든 주.
    pub fn week_of(d: Date) -> R<Span> {
        Ok(Span::Week(plus(d, -(d.weekday() as i64))?))
    }

    /// 칸에 놓이는 첫날과 끝날.
    pub fn bounds(self) -> R<(Date, Date)> {
        match self {
            Span::Month(m) => cal_bounds(m),
            Span::Week(lo) => Ok((lo, plus(lo, 6)?)),
            Span::Days(lo) => Ok((lo, plus(lo, 2)?)),
        }
    }

    /// 고른 날이 없을 때 목록이 시작하는 날.
    pub fn start(self) -> Date {
        match self {
            Span::Month(d) | Span::Week(d) | Span::Days(d) => d,
        }
    }

    /// 시간축에 놓는 날 수.
    fn cols(self) -> i64 {
        if matches!(self, Span::Days(_)) { 3 } else { 7 }
    }

    fn q(self) -> String {
        match self {
            Span::Month(m) => format!("m={:04}-{:02}", m.y, m.m),
            Span::Week(lo) => format!("w={lo}"),
            Span::Days(lo) => format!("t={lo}"),
        }
    }
}

/// 달력을 그릴 때 함께 다니는 값. `picked` 는 고른 일정의 `{item, links}`(판을 알아야 바로 고치고, 메모와 이어진 할 일도 여기서 읽는다)이고, 못 읽었으면 Null 이다.
#[derive(Clone, Copy)]
pub struct Cal<'a> {
    pub at: Span,
    pub today: Date,
    pub sel: Option<Date>,
    pub pick: Option<i64>,
    pub picked: &'a Value,
    /// 외부 달력을 한동안 못 읽었으면 그 한 줄(`outside::late`). 아니면 빈 글이다.
    pub late: &'a str,
}

/// `(\d{4})-(\d{2})` 온전히 맞는 달. `\d` 는 유니코드 숫자다.
pub fn parse_month(s: &str) -> Option<Date> {
    let c: Vec<char> = s.chars().collect();
    let [a, b, x, y, '-', p, q] = c[..] else { return None };
    let n = |digits: &[char]| digits.iter().try_fold(0u32, |n, c| Some(n * 10 + engram_core::decimal(*c)?));
    let (year, month) = (n(&[a, b, x, y])?, n(&[p, q])?);
    if !(1..=12).contains(&month) || year <= 1 || year >= 9999 {
        return None;
    }
    Date::new(year as i32, month, 1)
}

/// 월요일에 시작하는 6주(42칸). /period 가 받는 최대 기간과 같다.
pub fn cal_bounds(month: Date) -> R<(Date, Date)> {
    let lo = plus(month, -(month.weekday() as i64))?;
    Ok((lo, plus(lo, 41)?))
}

pub(super) fn month_shift(month: Date, n: i64) -> R<Date> {
    let k = month.y as i64 * 12 + month.m as i64 - 1 + n;
    Date::new(k.div_euclid(12) as i32, k.rem_euclid(12) as u32 + 1, 1).ok_or_else(|| crash("ValueError: 달"))
}

/// 목록 줄의 id. 여러 날 일정은 걸친 날마다 줄이 있어 둘째 날부터 몇째 날을 붙인다.
/// 반복 일정은 같은 번호가 회차마다 있어 그 회차의 시작 날짜(숫자 여덟 자리)를 번호 뒤에 붙인다.
fn ev_anchor(ev: &Value) -> R<String> {
    let mut id = int_of(at(ev, "id")?)?;
    if cli::repeat_of(ev)?.is_some() {
        id = format!("{id}-{}", s_of(at(ev, "day")?)?.replace('-', ""));
    }
    Ok(match cli::multi_day(ev)? {
        Some((n, _)) if n > 1 => format!("ev-{id}-{n}"),
        _ => format!("ev-{id}"),
    })
}

fn cal_href(view: Span, day: Option<Date>, ev: Option<&Value>) -> R<String> {
    let mut q = view.q();
    if let Some(d) = day {
        q += &format!("&d={d}");
    }
    let mut href = format!("/events?{q}");
    // 외부 달력의 일정은 펼칠 것이 없다. 그날 목록으로만 간다
    if let Some(ev) = ev
        && out_of(ev)?.is_none()
    {
        href = format!("{href}&e={}#{}", int_of(at(ev, "id")?)?, ev_anchor(ev)?);
    }
    Ok(e(&href))
}

fn span_or_all(ev: &Value) -> R<String> {
    let span = cli::span(ev)?;
    Ok(if span.is_empty() { "종일".to_owned() } else { span })
}

/// 고른 일정의 줄인가. 반복 일정은 같은 번호가 회차마다 있어, 고른 날이 그 회차에 드는 줄만 고른 줄이다.
fn is_pick(ev: &Value, pick: Option<i64>, sel: Option<Date>) -> R<bool> {
    let id = at(ev, "id")?;
    let same_id = match pick {
        Some(n) => same(id, &Value::int(n.into())),
        None => matches!(id, Value::Null),
    };
    if !same_id || cli::repeat_of(ev)?.is_none() {
        return Ok(same_id);
    }
    let Some(sel) = sel else { return Ok(false) };
    let lo = Date::of(s_of(at(ev, "day")?)?)?;
    let last = get(ev, "end_day")?;
    let hi = if truthy(last) { Date::of(s_of(last)?)? } else { lo };
    Ok(lo <= sel && sel <= hi)
}

/// 달력 칸의 일정 하나. 여러 날 일정은 걸친 칸마다 놓이고, 앞뒤 칸과 이어지는 쪽 모서리를 펴서 막대처럼 보인다(cl·cr).
fn cal_chip(ev: &Value, c: &Cal) -> R<String> {
    // 좁은 칸에는 「종일」을 쓰지 않는다. 이어지는 막대 모양이 그 뜻이다
    let lead = ev_lead(ev)?;
    let lead = if lead == "종일" { String::new() } else { tm(&lead) };
    let mut cls = format!("ev{}", hue_cls(ev)?);
    if is_pick(ev, c.pick, c.sel)? {
        cls += " on";
    }
    if let Some((n, of)) = cli::multi_day(ev)? {
        cls += if n > 1 { " cl" } else { "" };
        cls += if n < of { " cr" } else { "" };
    }
    Ok(format!(
        r#"<a class="{cls}" href="{}" title="{} {}{}{}">{lead}{}</a>"#,
        cal_href(c.at, Some(Date::of(ev_on(ev)?)?), Some(ev))?,
        e(&span_or_all(ev)?),
        es(ev, "title")?,
        e(&cli::span_tail(ev)?),
        out_word(ev)?,
        es(ev, "title")?
    ))
}

/// 달력 칸 하나. `lines` 는 칸에 놓는 줄 수(넘치면 마지막 줄이 「+N개」), `total` 은 그날 일정 수(읽어 주는 말)다.
fn cal_cell(d: Date, evs: &[&Value], lines: usize, total: usize, c: &Cal) -> R<String> {
    let (today, sel) = (c.today, c.sel);
    let mut cls = vec!["cell"];
    if matches!(c.at, Span::Month(m) if d.m != m.m) {
        cls.push("out");
    }
    if d.weekday() >= 5 {
        cls.push("we");
    }
    if d == today {
        cls.push("today");
    }
    if Some(d) == sel {
        cls.push("sel");
    }
    let mut label = format!("{}월 {}일 {}요일", d.m, d.d, weekday_of(d));
    if total > 0 {
        label += &format!(", 일정 {total}개");
    }
    let now = if d == today { r#" aria-current="date""# } else { "" };
    // 칸에는 많아야 lines 줄만 놓는다. 넘치면 마지막 줄을 「+N개」로 바꿔 칸 높이가 일정 수와 상관없이 같다(밀어 넘길 때 달마다 높이가 달라 뛰지 않게)
    let shown = if evs.len() > lines { lines - 1 } else { evs.len() };
    let chips = evs.iter().take(shown).map(|ev| cal_chip(ev, c)).collect::<R<Vec<_>>>()?.concat();
    let href = cal_href(c.at, Some(d), None)?;
    let more = if evs.len() > shown { format!(r#"<a class="cmore" href="{href}">+{}개</a>"#, evs.len() - shown) } else { String::new() };
    let extra = if evs.len() > CAL_DOTS { format!("<b>+{}</b>", evs.len() - CAL_DOTS) } else { String::new() };
    let dots = if evs.is_empty() {
        String::new()
    } else {
        let dot = |ev: &&Value| -> R<String> {
            let hue = hue_cls(ev)?;
            Ok(if hue.is_empty() { "<i></i>".to_owned() } else { format!(r#"<i class="{}"></i>"#, hue.trim_start()) })
        };
        format!(r#"<span class="dots" aria-hidden="true">{}{extra}</span>"#, evs.iter().take(CAL_DOTS).map(dot).collect::<R<String>>()?)
    };
    Ok(format!(
        r#"<div class="{}" data-day="{d}"><a class="dn" href="{href}" aria-label="{label}"{now}><span>{}</span></a>{chips}{more}{dots}</div>"#,
        cls.join(" "),
        d.d
    ))
}

/// 펼친 일정의 메모. 일정 본문이 곧 메모다(불렛저널에서 일정 밑에 들여 쓰는 줄). 읽기 모양 아래에 접어 둔 칸에서 바로 고친다(edit.js 의 memo).
/// 쪽으로 나뉘거나 긴 본문, 판을 모르는 일정은 여기서 고치지 않는다. 반복 일정은 본문이 하나라 모든 회차가 같은 메모를 본다.
fn ev_memo(it: &Value, links: &Value, repeats: bool) -> R<String> {
    let raw = at(it, "body")?;
    let text = text_or(raw, "")?;
    let read = if text.trim().is_empty() {
        String::new()
    } else {
        format!(r#"<div class="md">{}</div>"#, mdhtml::render(&text, Some(&wiki_targets(links)?), false, false, ""))
    };
    if matches!(get(it, "version")?, Value::Null) || !whole_body(it)? {
        return Ok(format!(r#"<div class="card evk evm">{read}</div>"#));
    }
    let shared = if repeats { r#"<p class="m">반복 일정은 모든 회차가 이 메모를 함께 써요</p>"# } else { "" };
    Ok(format!(
        r#"<div class="card evk evm">{read}<details><summary>{}</summary><form class="evmemo" data-id="{}" data-version="{}"><textarea name="body" rows="4" maxlength="{}" placeholder="메모 | 장소, 준비물, 연락처" aria-label="일정 메모">{}</textarea>{shared}<button type="submit">메모 저장</button>{SAID}</form></details></div>"#,
        if read.is_empty() { "메모 쓰기" } else { "메모 수정" },
        id_of(it, "id")?,
        int_of(at(it, "version")?)?,
        crate::edits::LOG_MAX,
        // 글 칸의 첫 줄바꿈은 브라우저가 버린다. 하나 더 넣어 메모 맨 앞 빈 줄을 지킨다
        format_args!("\n{}", e(&text))
    ))
}

/// 펼친 일정에 이어진 할 일과 「할 일 더하기」. 할 일은 일정 안에 넣지 않고 따로 만들어 잇는다(불렛저널의 • 줄).
/// 날짜는 그 회차의 날짜로 채워 두고 고칠 수 있다. 일정을 옮기거나 지워도 할 일은 그대로다.
fn ev_tasks(ev: &Value, links: &Value) -> R<String> {
    let mut rows = String::new();
    for (x, _) in shown_links(links, &[])? {
        let it = at(x, "item")?;
        if !is(at(it, "kind")?, "task") {
            continue;
        }
        let key = if is(at(it, "status")?, "done") { "done" } else { "open" };
        rows += &task_row(key, it, "", true, false)?;
    }
    let list = if rows.is_empty() { String::new() } else { format!(r#"<ul class="log">{rows}</ul>"#) };
    let iplus = icon("plus");
    Ok(format!(
        r#"<div class="card evk">{list}<details><summary>할 일 추가</summary><form class="evtask" data-ev="{}"><input type="text" name="title" maxlength="200" placeholder="할 일 추가 | 자료 인쇄" aria-label="할 일 제목"><input type="date" name="day" value="{}" aria-label="할 일 날짜"><button type="submit" aria-label="추가">{iplus}</button></form></details>{SAID}</div>"#,
        id_of(ev, "id")?,
        es(ev, "day")?
    ))
}

/// 하루 목록의 그날 할 일. 남은 일을 위에 두고 끝난 일은 할 일 화면처럼 「완료 N」으로 접는다.
/// 접힌 칸에 날짜가 든 id 를 줘서, 체크 뒤 화면을 다시 그려도 펼쳐 둔 것이 그대로다.
fn day_tasks(iso: &str, tasks: &[&Value]) -> R<String> {
    if tasks.is_empty() {
        return Ok(String::new());
    }
    let (mut left, mut done) = (Vec::new(), Vec::new());
    for t in tasks {
        if is(at(t, "status")?, "done") {
            done.push(task_row("done", t, "", true, false)?);
        } else {
            left.push(task_row("open", t, "", true, false)?);
        }
    }
    let left = if left.is_empty() { String::new() } else { log(&left, "") };
    let shut = if done.is_empty() {
        String::new()
    } else {
        format!(r#"<details id="done-{}"><summary>완료 {}</summary>{}</details>"#, e(iso), done.len(), log(&done, ""))
    };
    Ok(format!(r#"<div class="card evk">{left}{shut}{SAID}</div>"#))
}

/// 달력에서 펼친 일정을 그 자리에서 고치는 칸(제목·날짜·끝 날짜·시작·끝). 항목 화면과 같은 칸(form.iedit)이라 값을 누르면 그 칸만 열리고,
/// 벗어나면 그 칸만 `iset` 으로 저장하며, 읽은 판(`data-version`)이 달라졌으면 서버가 거절한다. 판을 모르거나 버린 일정이면 그리지 않는다.
/// 반복 일정의 회차에서는 제목과 시각만 고친다. 모든 회차에 적용되고, 이 날만 바꾸는 길은 곁의 「이 날만 수정」다
/// (날짜를 여기서 고치면 규칙의 첫 날짜가 옮겨져 모든 회차가 밀린다).
fn quick_form(ev: &Value, c: &Cal) -> R<Option<String>> {
    if !truthy(c.picked) {
        return Ok(None);
    }
    let it = at(c.picked, "item")?;
    if !matches!(it, Value::Dict(_)) {
        return Ok(None);
    }
    let gone = is(get(it, "status")?, "cancelled") || matches!(get(it, "version")?, Value::Null);
    if gone || !is(get(it, "kind")?, "event") || !same(get(it, "id")?, at(ev, "id")?) {
        return Ok(None);
    }
    let again = cli::repeat_of(it)?.is_some();
    let title = s_of(at(it, "title")?)?;
    let mut rows =
        format!(r#"<label>제목 {}<input type="text" name="title" maxlength="200" value="{}" hidden></label>"#, val(title), e(title));
    if !again {
        let (day, last) = (at(it, "day")?, get(it, "end_day")?);
        rows += &format!(r#"<label>날짜 {}<input type="date" name="day" value="{}" hidden></label>"#, val(&day_val(day)?), es_or(day)?);
        rows += &format!("<label>끝 날짜 {}{}</label>", val(&day_val(last)?), clearable("end_day", last)?);
    }
    for (label, name, key) in [("시작", "starts", "starts_at"), ("끝", "ends", "ends_at")] {
        let cut = head5(get(it, key)?)?;
        rows += &format!(r#"<label>{label} {}<input type="time" name="{name}" value="{}" hidden></label>"#, val(&cut), e(&cut));
    }
    let note = if again { r#"<p class="m">제목과 시각은 모든 회차에 적용돼요</p>"# } else { "" };
    Ok(Some(format!(
        r#"<form class="iedit evq fields" data-id="{}" data-version="{}" aria-label="일정 수정">{rows}{note}{SAID}</form>"#,
        id_of(it, "id")?,
        id_of(it, "version")?
    )))
}

/// 외부 달력의 줄. 여기서 고치거나 펼칠 것이 없어 누르는 줄이 아니다.
fn out_row(ev: &Value) -> R<String> {
    Ok(format!(r#"<li><div class="evt ro">{}<span>{}{}</span></div></li>"#, tm(&span_or_all(ev)?), es(ev, "title")?, ev_tail(ev)?))
}

fn cal_row(ev: &Value, c: &Cal) -> R<String> {
    if out_of(ev)?.is_some() {
        return out_row(ev);
    }
    let (month, sel, pick) = (c.at, c.sel, c.pick);
    let multi = cli::multi_day(ev)?;
    // 여러 날 일정과 반복 일정은 그 줄의 날을 고른 날로 삼는다. 자세히는 고른 날의 줄(고른 날이 없으면 첫날) 하나에만 펼친다
    let rule = cli::repeat_of(ev)?;
    let here = if multi.is_some() || rule.is_some() { Some(Date::of(ev_on(ev)?)?) } else { sel };
    let on = is_pick(ev, pick, sel)?;
    let open = on && multi.is_none_or(|(n, _)| sel.map_or(n == 1, |d| Some(d) == here));
    let head = format!(
        r#"<a class="evt" href="{}">{}<span>{}{}</span></a>"#,
        cal_href(month, here, Some(ev))?,
        tm(&span_or_all(ev)?),
        es(ev, "title")?,
        ev_tail(ev)?
    );
    let mut detail = String::new();
    if open {
        let (start, end) = (head5(at(ev, "starts_at")?)?, head5(at(ev, "ends_at")?)?);
        let mut days = day_label(s_of(at(ev, "day")?)?)?;
        if cli::multi_day(ev)?.is_some() {
            days = format!("{days} ~ {}", day_label(s_of(at(ev, "end_day")?)?)?);
        }
        // 반복 일정은 규칙을 적고, 이 회차만 빼거나 따로 떼어 고치는 단추를 둔다(edit.js 의 occ). 규칙을 고치는 곳은 「자세히」다
        let (mut again, mut acts) = (String::new(), String::new());
        if let Some(rule) = rule {
            again = format!("<dt>반복</dt><dd>{}</dd>", e(&cli::repeat_text(rule)?));
            let keys = format!(r#"data-id="{}" data-day="{}""#, id_of(ev, "id")?, es(ev, "day")?);
            acts = format!(
                r#"<div class="occ"><button type="button" data-occ="skip" {keys}>이 날만 제외</button> <button type="button" data-occ="detach" {keys}>이 날만 수정</button><p class="occsaid" role="status"></p></div>"#
            );
        }
        // 고른 일정의 본문과 연결을 읽었으면 메모와 이어진 할 일을 그 자리에 둔다. 못 읽었으면 예전처럼 날짜·시각만 보인다
        let mut notes = String::new();
        if truthy(c.picked) {
            let (it, links) = (at(c.picked, "item")?, at(c.picked, "links")?);
            if is(at(it, "kind")?, "event") && same(at(it, "id")?, at(ev, "id")?) {
                notes = ev_memo(it, links, rule.is_some())? + &ev_tasks(ev, links)?;
            }
        }
        let more = format!(r#"{notes}<a class="go" href="/item/{}">{}</a>{acts}"#, id_of(ev, "id")?, go_label("자세히 >"));
        detail = match quick_form(ev, c)? {
            // 바로 고치는 칸이 날짜·시각을 보여 주므로 읽기 전용 줄은 반복 규칙만 남긴다
            Some(form) if again.is_empty() => form + &more,
            Some(form) => format!(r#"{form}<dl class="evd">{again}</dl>{more}"#),
            None => format!(
                r#"<dl class="evd"><dt>날짜</dt><dd>{}</dd><dt>시작</dt><dd>{}</dd><dt>끝</dt><dd>{}</dd>{again}</dl>{more}"#,
                e(&days),
                e(if start.is_empty() { "종일" } else { &start }),
                e(if end.is_empty() { "없음" } else { &end })
            ),
        };
    }
    Ok(format!(r#"<li id="{}"{}>{head}{detail}</li>"#, ev_anchor(ev)?, if on { r#" class="on""# } else { "" }))
}

fn cal_days(events: &Value) -> R<IndexMap<String, Vec<&Value>>> {
    let rows = sort_keyed(items(events)?.iter().collect(), |ev: &&Value| ev_key(ev))?;
    let mut by: IndexMap<String, Vec<&Value>> = IndexMap::new();
    for ev in rows {
        by.entry(ev_on(ev)?.to_owned()).or_default().push(ev);
    }
    Ok(by)
}

/// 목록에 보일 그날 할 일. 날짜가 목록 구간(`from` 부터)에 드는 열린 일과 끝낸 일만 날짜별로 묶는다. 밀린 일과 날짜 없는 일은 달력에 두지 않는다.
fn cal_tasks(ahead: &Value) -> R<IndexMap<String, Vec<&Value>>> {
    let mut by: IndexMap<String, Vec<&Value>> = IndexMap::new();
    let (tasks, from) = (get(ahead, "tasks")?, get(ahead, "from")?);
    if !truthy(tasks) || !truthy(from) {
        return Ok(by);
    }
    let (from, to) = (s_of(from)?, text_or(get(ahead, "to")?, "9999-12-31")?);
    for t in items(tasks)? {
        let day = get(t, "day")?;
        let st = at(t, "status")?;
        if !truthy(day) || !(is(st, "todo") || is(st, "blocked") || is(st, "done")) {
            continue;
        }
        let day = s_of(day)?;
        if from <= day && day <= to.as_str() {
            by.entry(day.to_owned()).or_default().push(t);
        }
    }
    Ok(by)
}

/// 목록의 하루. 일정이나 할 일이 있는 날만 잇되, 고른 날은 비어도 남긴다.
fn cal_day(iso: &str, evs: &[&Value], tasks: &[&Value], c: &Cal) -> R<String> {
    let near = match Date::of(iso)?.since(c.today) {
        0 => "오늘 | ",
        1 => "내일 | ",
        _ => "",
    };
    let rows = evs.iter().map(|ev| cal_row(ev, c)).collect::<R<Vec<_>>>()?.concat();
    let list = if evs.is_empty() {
        if tasks.is_empty() { r#"<p class="m">이날 일정이 없어요</p>"#.to_owned() } else { String::new() }
    } else {
        format!(r#"<ul class="evl">{rows}</ul>"#)
    };
    let todo = if tasks.is_empty() { String::new() } else { format!(" | 할 일 {}", tasks.len()) };
    Ok(format!(
        r#"<section class="dayl"><h2>{} <span class="c">{near}{}개{todo}</span></h2>{list}{}</section>"#,
        e(&day_label(iso)?),
        evs.len(),
        day_tasks(iso, tasks)?
    ))
}

/// 달력 위의 일정 더하기 칸. 할 일이나 노트의 더하기 칸과 같은 자리, 같은 크기다. 고른 날에 넣고, 고른 날이 없으면 오늘(보이는 틀에 없으면
/// 그 틀의 첫날)에 넣는다. 늘 있어야 달을 넘겨도 달력 자리가 그대로다. 오늘이 아니면 어느 날인지 이름에 적는다.
fn add_form(c: &Cal) -> R<String> {
    let (lo, hi) = c.at.bounds()?;
    let day = c.sel.unwrap_or(if lo <= c.today && c.today <= hi { c.today } else { c.at.start() });
    let word = if day == c.today { "일정 추가".to_owned() } else { format!("{}월 {}일 일정 추가", day.m, day.d) };
    Ok(ev_form_as(day, c.today, &word))
}

/// 「월」「주」 틀 고르기. 고른 날이 있으면 그 날을 든 달·주로, 없으면 지금 틀의 첫날이 든 달·주로 간다.
fn view_tabs(c: &Cal) -> R<String> {
    let on = c.sel.unwrap_or(c.at.start());
    let (month, week) = (Span::Month(Date { d: 1, ..on }), Span::week_of(on)?);
    let tab = |to: Span, word: &str, cls: &str| -> R<String> {
        let now = std::mem::discriminant(&to) == std::mem::discriminant(&c.at);
        let href = cal_href(to, c.sel, None)?;
        Ok(format!(r#"<a class="calt{cls}{}" href="{href}">{word}</a>"#, if now { " on" } else { "" }))
    };
    // 「3일」은 좁은 화면에서만 보인다(page.css)
    Ok(format!(
        r#"<span class="calts" role="group" aria-label="보기">{}{}{}</span>"#,
        tab(month, "월", "")?,
        tab(week, "주", "")?,
        tab(if matches!(c.at, Span::Days(_)) { c.at } else { Span::Days(on) }, "3일", " d3")?
    ))
}

/// 요일 줄. 시간축 보기는 시각 칸만큼 앞을 비운다. 사흘 보기는 그 사흘의 요일만 적는다.
fn week_head(at: Span) -> String {
    let day = |i: usize| format!("<span{}>{}</span>", if i >= 5 { r#" class="we""# } else { "" }, cli::DAYS[i]);
    match at {
        Span::Month(_) => format!(r#"<div class="calw" aria-hidden="true">{}</div>"#, (0..7).map(day).collect::<String>()),
        Span::Week(_) => format!(r#"<div class="calw wk" aria-hidden="true"><span></span>{}</div>"#, (0..7).map(day).collect::<String>()),
        Span::Days(lo) => {
            let first = lo.weekday() as usize;
            format!(
                r#"<div class="calw wk d3" aria-hidden="true"><span></span>{}</div>"#,
                (0..3).map(|i| day((first + i) % 7)).collect::<String>()
            )
        }
    }
}

/// 일정 목록. 고른 날은 비어도 남기고, 일정 아래에 그날 할 일도 보인다.
fn cal_panel(ahead: &Value, c: &Cal) -> R<String> {
    let mut days: IndexMap<String, Vec<&Value>> = IndexMap::new();
    if let Some(d) = c.sel {
        days.insert(d.iso(), Vec::new());
    }
    days.extend(cal_days(at(ahead, "events")?)?);
    let tasks = cal_tasks(ahead)?;
    for iso in tasks.keys() {
        days.entry(iso.clone()).or_default();
    }
    days.sort_keys();
    let list =
        days.iter().map(|(iso, evs)| cal_day(iso, evs, tasks.get(iso).map_or(&[][..], Vec::as_slice), c)).collect::<R<Vec<_>>>()?.concat();
    Ok(if list.is_empty() {
        r#"<p class="m hint">날짜를 선택하세요</p>"#.to_owned()
    } else {
        format!(r#"<div class="evdays">{list}</div>"#)
    })
}

/// 자정부터 센 분. `HH:MM` 로 시작하지 않으면 없다. 하루의 끝인 `24:00` 도 받는다.
fn minutes(v: &Value) -> Option<i64> {
    let Value::Str(t) = v else { return None };
    let b = t.as_bytes();
    if b.len() < 5 || b[2] != b':' || ![0, 1, 3, 4].iter().all(|i| b[*i].is_ascii_digit()) {
        return None;
    }
    let n = |i: usize| i64::from(b[i] - b'0') * 10 + i64::from(b[i + 1] - b'0');
    let all = n(0) * 60 + n(3);
    (n(3) < 60 && all <= 24 * 60).then_some(all)
}

/// 시간축에 놓는 일정의 (시작 분, 끝 분). 시작 시각이 있는 하루 일정만이다. 종일·여러 날 일정은 위의 종일 줄에 놓는다.
fn timed(ev: &Value) -> R<Option<(i64, i64)>> {
    if cli::multi_day(ev)?.is_some() {
        return Ok(None);
    }
    let Some(s) = minutes(at(ev, "starts_at")?).filter(|s| *s < 24 * 60) else { return Ok(None) };
    let e = minutes(at(ev, "ends_at")?).filter(|e| *e > s).unwrap_or(s + WK_LONG);
    Ok(Some((s, e.max(s + WK_SHORT).min(24 * 60))))
}

/// 겹치는 일정을 나란히 놓는다. 시작 순으로 온 (시작, 끝)마다 (몇째 줄, 그 묶음의 줄 수)를 돌려준다.
/// 서로 이어 겹치는 일정이 한 묶음이고, 묶음 안에서는 왼쪽부터 비어 있는 줄에 넣는다. 묶음의 줄 수만큼 너비를 나눈다.
pub fn lanes(spans: &[(i64, i64)]) -> Vec<(usize, usize)> {
    let mut out = vec![(0, 1); spans.len()];
    let (mut ends, mut first, mut until): (Vec<i64>, usize, i64) = (Vec::new(), 0, i64::MIN);
    for (i, (s, e)) in spans.iter().enumerate() {
        if *s >= until {
            out[first..i].iter_mut().for_each(|o| o.1 = ends.len().max(1));
            (first, until) = (i, i64::MIN);
            ends.clear();
        }
        let lane = ends.iter().position(|free| free <= s).unwrap_or(ends.len());
        if lane == ends.len() {
            ends.push(*e);
        } else {
            ends[lane] = *e;
        }
        out[i].0 = lane;
        until = until.max(*e);
    }
    out[first..].iter_mut().for_each(|o| o.1 = ends.len().max(1));
    out
}

/// 시간축의 일정 하나. 자리는 분(`data-s`·`data-e`)과 줄(`data-c`/`data-n`)로 적고 edit.js 의 lay 가 놓는다
/// (CSP 가 style 속성을 막아 서버가 자리를 못 쓴다). 스크립트가 없으면 그날 칸에 위에서부터 쌓인다.
fn week_block(ev: &Value, at_min: (i64, i64), lane: (usize, usize), c: &Cal) -> R<String> {
    let on = if is_pick(ev, c.pick, c.sel)? { " on" } else { "" };
    Ok(format!(
        r#"<a class="ev tv{}{on}" href="{}" title="{} {}{}" data-s="{}" data-e="{}" data-c="{}" data-n="{}">{}{}</a>"#,
        hue_cls(ev)?,
        cal_href(c.at, Some(Date::of(ev_on(ev)?)?), Some(ev))?,
        e(&span_or_all(ev)?),
        es(ev, "title")?,
        out_word(ev)?,
        at_min.0,
        at_min.1,
        lane.0,
        lane.1,
        tm(&head5(at(ev, "starts_at")?)?),
        es(ev, "title")?
    ))
}

/// 주간 보기의 칸: 위는 날짜와 종일·여러 날 일정 줄, 아래는 시간축이다. 겹치는 일정은 나란히 놓는다.
fn week_cells(by: &IndexMap<String, Vec<&Value>>, lo: Date, c: &Cal) -> R<String> {
    let mut days = Vec::new();
    let (mut from, mut to) = WK_HOURS;
    for i in 0..c.at.cols() {
        let d = plus(lo, i)?;
        let evs = by.get(&d.iso()).map_or(&[][..], Vec::as_slice);
        let (mut whole, mut clock) = (Vec::new(), Vec::new());
        for ev in evs {
            match timed(ev)? {
                Some(span) => clock.push((span, *ev)),
                None => whole.push(*ev),
            }
        }
        clock.sort_by_key(|(span, _)| *span);
        for ((s, e), _) in &clock {
            (from, to) = (from.min(s / 60), to.max((e + 59) / 60));
        }
        days.push((d, whole, clock, evs.len()));
    }
    let mut top = r#"<span class="wkg">종일</span>"#.to_owned();
    let hours: String = (from..to).map(|h| format!("<span>{h}시</span>")).collect();
    let mut grid = format!(r#"<div class="wkg hrs" aria-hidden="true">{hours}</div>"#);
    for (d, whole, clock, total) in &days {
        top += &cal_cell(*d, whole, WK_CHIPS, *total, c)?;
        let spans: Vec<(i64, i64)> = clock.iter().map(|(span, _)| *span).collect();
        let mut blocks = String::new();
        for ((span, ev), lane) in clock.iter().zip(lanes(&spans)) {
            blocks += &week_block(ev, *span, lane, c)?;
        }
        let mut cls = String::from("wkc");
        for (hit, word) in [(d.weekday() >= 5, " we"), (*d == c.today, " today"), (Some(*d) == c.sel, " sel")] {
            if hit {
                cls += word;
            }
        }
        grid += &format!(r#"<div class="{cls}" data-day="{d}">{blocks}</div>"#);
    }
    let d3 = if c.at.cols() == 3 { " d3" } else { "" };
    Ok(format!(r#"<div class="cal wk{d3}" data-today="{}" data-lo="{from}" data-hi="{to}"{}>{top}{grid}</div>"#, c.today, away_attrs()))
}

fn week_bar(lo: Date, c: &Cal) -> R<String> {
    let n = c.at.cols();
    let (hi, prev, nxt) = (plus(lo, n - 1)?, plus(lo, -n)?, plus(lo, n)?);
    let (unit, to, now): (&str, fn(Date) -> Span, String) =
        if n == 3 { ("3일", Span::Days, format!("t={}", c.today)) } else { ("주", Span::Week, format!("w={}", c.today)) };
    let till = if hi.m == lo.m { format!("{}일", hi.d) } else { format!("{}월 {}일", hi.m, hi.d) };
    Ok(format!(
        r#"<div class="calbar"><a class="cb" href="{}" aria-label="이전 {unit}">{}<span class="cal-lg">이전 {unit}</span></a><h2 class="cm"><span class="cal-lg">{}년 </span>{}월 {}일 ~ {till}</h2><a class="cb" href="{}" aria-label="다음 {unit}"><span class="cal-lg">다음 {unit}</span>{}</a>{}<a class="cb now" href="/events?{now}">오늘</a></div>"#,
        cal_href(to(prev), None, None)?,
        icon("chevron-left"),
        lo.y,
        lo.m,
        lo.d,
        cal_href(to(nxt), None, None)?,
        icon("chevron-right"),
        view_tabs(c)?
    ))
}

/// 일정 화면: 월요일에 시작하는 월 달력(또는 시간축이 있는 주간 보기)과 고른 날부터 이어지는 목록(ahead). 일정은 달력 위의 칸에서 더한다.
/// 목록에서 일정을 펼치면 그 자리에서 제목·날짜·시각을 고친다(quick_form). 옮기기는 날짜 칸을 고치는 것이다.
/// 펼친 줄에는 메모(일정 본문)와 이어진 할 일, 「할 일 더하기」도 있고, 하루 목록은 일정 아래에 그날 할 일을 보인다. 달력 칸은 일정만 그려 칸 높이가 그대로다.
/// 반복 일정(055)은 회차마다 한 줄이고, 펼친 줄에서 그 회차만 빼거나 따로 떼어 낸다.
/// 손가락으로는 날짜 칸을 누르면 그날 더하기 칸이 뜨고, 달력을 옆으로 밀면 달(주)이 넘어간다(edit.js, `data-today` 는 더하기 칸이 날짜를 읽는 기준).
pub fn calendar_page(p: &Value, ahead: &Value, c: &Cal) -> R<String> {
    let (lo, _) = c.at.bounds()?;
    let by = cal_days(at(p, "events")?)?;
    let (form, panel) = (add_form(c)?, cal_panel(ahead, c)?);
    let late = if c.late.is_empty() {
        String::new()
    } else {
        format!(r#"<p class="unread" role="status">{} <a href="/schedule">예약 작업</a></p>"#, e(c.late))
    };
    let month = match c.at {
        Span::Month(m) => m,
        Span::Week(lo) | Span::Days(lo) => {
            return Ok(format!(
                r#"<h1>일정</h1>{late}<div class="calv">{form}{}{}{}{panel}</div>"#,
                week_bar(lo, c)?,
                week_head(c.at),
                week_cells(&by, lo, c)?
            ));
        }
    };
    let (prev, nxt) = (month_shift(month, -1)?, month_shift(month, 1)?);
    let bar = format!(
        r#"<div class="calbar"><a class="cb" href="{}" aria-label="{}월">{}<span class="cal-lg">{}월</span></a><h2 class="cm"><span class="cal-lg">{}년 </span>{}월</h2><a class="cb" href="{}" aria-label="{}월"><span class="cal-lg">{}월</span>{}</a>{}<a class="cb now" href="/events">오늘</a></div>"#,
        cal_href(Span::Month(prev), None, None)?,
        prev.m,
        icon("chevron-left"),
        prev.m,
        month.y,
        month.m,
        cal_href(Span::Month(nxt), None, None)?,
        nxt.m,
        nxt.m,
        icon("chevron-right"),
        view_tabs(c)?
    );
    let head = week_head(c.at);
    let mut cells = String::new();
    for i in 0..42 {
        let d = plus(lo, i)?;
        let evs = by.get(&d.iso()).map_or(&[][..], Vec::as_slice);
        cells += &cal_cell(d, evs, CAL_CHIPS, evs.len(), c)?;
    }
    Ok(format!(
        r#"<h1>일정</h1>{late}<div class="calv">{form}{bar}{head}<div class="cal" data-today="{}"{}>{cells}</div>{panel}</div>"#,
        c.today,
        away_attrs()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lanes_split_only_what_overlaps() {
        // 겹치지 않으면 한 줄, 맞닿은 것(끝=시작)도 겹치지 않는다
        assert_eq!(lanes(&[(540, 600), (600, 660)]), [(0, 1), (0, 1)]);
        // 둘이 겹치면 반씩
        assert_eq!(lanes(&[(540, 630), (600, 660)]), [(0, 2), (1, 2)]);
        // 이어 겹치는 묶음은 줄 수가 같고, 먼저 끝난 줄을 다시 쓴다. 묶음 밖은 다시 온 너비다
        assert_eq!(lanes(&[(540, 600), (540, 720), (600, 660), (780, 840)]), [(0, 2), (1, 2), (0, 2), (0, 1)]);
        assert_eq!(lanes(&[]), []);
    }

    #[test]
    fn clock_reads_only_whole_times() {
        assert_eq!(minutes(&Value::str("09:30:00")), Some(570));
        assert_eq!(minutes(&Value::str("24:00:00")), Some(1440));
        assert_eq!(minutes(&Value::str("24:01")), None);
        assert_eq!(minutes(&Value::str("9:30")), None);
        assert_eq!(minutes(&Value::Null), None);
    }
}
