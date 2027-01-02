//! 봇이 한 일과 모듈 화면, 상태 화면의 거절 장부 줄. 개발 화면(/dev)은 모듈 work 의 `work/` 에 있다.

use super::*;

/// `round(분)`. 은행가 반올림이다.
pub fn time_left(until: &Value) -> R<String> {
    if !truthy(until) {
        return Ok(String::new());
    }
    let (end, aware) = date::parse_stamp(s_of(until)?).ok_or_else(|| crash("ValueError: 시각"))?;
    if !aware {
        return Err(crash("TypeError: 시간대 없는 시각"));
    }
    let seconds = (end.micros - date::now().micros) as f64 / 1e6;
    let minutes = (seconds / 60.0).round_ties_even() as i64;
    if minutes < 1 {
        return Ok("곧 만료".to_owned());
    }
    let (hours, rest) = (minutes / 60, minutes % 60);
    let (h, m) =
        (if hours != 0 { format!("{hours}시간") } else { String::new() }, if rest != 0 { format!("{rest}분") } else { String::new() });
    Ok(some_of(&[&h, &m, "남음"], " "))
}

fn work_title(r: &Value) -> R<String> {
    Ok(format!(r#"<a href="/item/{}">{}</a>"#, id_of(r, "id")?, es(r, "title")?))
}

/// 확인 필요 줄의 상태 칩과 그 아래 흐린 한 줄(막힌 사유, 검토할 PR 주소). 사유가 없으면 빈 글이다.
fn work_why(r: &Value) -> R<(String, String)> {
    let props = at(r, "props")?;
    let stage = at(r, "stage")?;
    if is(stage, "blocked") {
        return Ok((state_chip(cli::blocked_word(props)?), e(&str_or(get(props, "blocked_on")?))));
    }
    if is(stage, "review") {
        let pr = str_or(get(props, "pr")?);
        let link = if pr.starts_with("http://") || pr.starts_with("https://") {
            format!(r#"<a href="{0}" rel="noopener">{0}</a>"#, e(&pr))
        } else {
            String::new()
        };
        return Ok((state_chip("검토"), link));
    }
    Ok((state_chip(if is(stage, "done") { "증거 없음" } else { cli::stage_word(stage)? }), String::new()))
}

/// 작업 줄 하나. 개발 보드 줄과 같은 순서다: 상태 칩, 제목, 제목 뒤 프로젝트 칩, 오른쪽 흐린 글(봇, 남은 시간), 그 아래 흐린 사유 한 줄.
/// 세로줄로 잇지 않고 칸마다 따로 둔다. `tail` 은 줄 끝 단추(잠금 풀기)다. 인자는 모두 이스케이프를 마친 글이다.
/// 사유는 한 줄로 잘리므로 글뿐이면 `title` 에 전체를 둔다(링크면 주소가 이미 보인다).
pub(super) fn work_row(chip: &str, title: &str, project: &str, meta: &[&str], why: &str, tail: &str) -> String {
    let pj = if project.is_empty() { String::new() } else { format!("{GAP}<span class=\"pj\">{project}</span>") };
    let meta: String = meta.iter().filter(|m| !m.is_empty()).map(|m| format!("<span>{m}</span>")).collect();
    let meta = if meta.is_empty() { meta } else { format!(r#"<span class="wmeta">{meta}</span>"#) };
    let why = match why {
        "" => String::new(),
        w if w.contains('<') => format!(r#"<span class="wwhy">{w}</span>"#),
        w => format!(r#"<span class="wwhy" title="{w}">{w}</span>"#),
    };
    format!(r#"<li class="wrow">{chip}<span class="wt">{title}{pj}</span>{meta}{tail}{why}</li>"#)
}

/// 사용자가 정해야 풀리는 일(막힌 일 가운데 종류가 결정 대기)의 수. 오늘 화면 맨 위 칩이 이것만 센다.
/// 보류, 막힘, 검토, 만료는 아래 「확인 필요」 카드에서만 본다(2026-12-16).
pub(super) fn decisions(work: &Value) -> R<usize> {
    if !truthy(work) {
        return Ok(0);
    }
    let mut n = 0;
    for r in items(at(work, "check")?)? {
        if decision(r)? {
            n += 1;
        }
    }
    Ok(n)
}

fn decision(r: &Value) -> R<bool> {
    Ok(is(at(r, "stage")?, "blocked") && cli::blocked_word(at(r, "props")?)? == "결정 대기")
}

/// /bots 맨 위의 「지금 하는 일」과 「확인 필요」. 작업판을 못 읽으면 아무것도 안 낸다.
pub fn work_cards(work: &Value) -> R<String> {
    if matches!(work, Value::Null) {
        return Ok(String::new());
    }
    let live = |r: &Value| -> R<String> {
        let (who, project, left) = (es_or(at(r, "assignee")?)?, es_or(at(r, "project")?)?, e(&time_left(at(r, "until")?)?));
        // 이 카드의 줄은 모두 진행 중이라 「진행」 칩을 달지 않는다(UI 규칙 6). 다른 단계가 섞여 오면 그 칩만 단다
        let stage = at(r, "stage")?;
        let chip = if is(stage, "doing") { String::new() } else { state_chip(cli::stage_word(stage)?) };
        Ok(work_row(&chip, &work_title(r)?, &project, &[&who, &left], "", ""))
    };
    let wait = |r: &Value| -> R<String> {
        let ((chip, why), who, project) = (work_why(r)?, es_or(at(r, "assignee")?)?, es_or(at(r, "project")?)?);
        let unlock = if is(at(r, "stage")?, "expired") { unlock_button(at(r, "id")?)? } else { String::new() };
        Ok(work_row(&chip, &work_title(r)?, &project, &[&who], &why, &unlock))
    };
    let (now, check) = (at(work, "now")?, at(work, "check")?);
    // 사용자가 정할 것(결정 대기)이 맨 위다. 그것만 펴 두고 나머지는 「그 밖 N」 스위치(CSS)로 편다(2026-12-17 폰, 12/18 모든 폭)
    let (mut first, mut rest) = (Vec::new(), Vec::new());
    for r in items(check)? {
        if decision(r)? { first.push(r) } else { rest.push(r) }
    }
    let others = if rest.is_empty() {
        String::new()
    } else {
        format!(r#"<details id="m-check" class="moresw"><summary>{}개 더보기</summary></details>"#, rest.len())
    };
    first.append(&mut rest);
    Ok(format!(
        r#"<div class="workcards">{}{}</div>"#,
        card("bot", "지금 하는 일", cli::len(now)?, &listed(items(now)?, |r| live(r), "지금 잡힌 일이 없어요")?),
        card("bot", "확인 필요", cli::len(check)?, &(listed(&first, |r| wait(r), "확인할 일이 없어요")? + &others))
    ))
}

/// 노션 「봇 규칙」 보고 양식의 첫 줄(굵은 결론). 사용자 할 일에 보고만 넣은 기록(`work_report`)을 이것으로 알아본다.
const REPORT_HEAD: &str = "**결론";
/// 「끝낸 일」 표에서 펴 두는 줄 수. 나머지는 「그 밖 N」으로 편다.
pub const DONE_SHOW: usize = 10;

/// 「끝낸 일」 표의 줄 하나. 봇이 할 일을 끝낸 기록이거나(`report` 거짓), 사용자 할 일 본문 맨 위에 보고만 넣은 기록이다.
struct Done {
    id: String,
    title: String,
    who: String,
    project: String,
    links: Vec<(String, String)>,
    at: String,
    report: bool,
}

/// 봇 기록(`/activity` 묶음들)에서 「끝낸 일」 줄을 고른다. 한 할 일은 한 줄이다(끝낸 기록이 보고보다, 같으면 나중 것이 앞선다).
/// 보고만 받은 할 일은 끝내기가 사용자 몫이라 맨 위에, 그 밖은 끝낸 시각이 늦은 것부터다.
fn done_list(groups: &[Value]) -> R<Vec<Done>> {
    let mut picked: IndexMap<String, Done> = IndexMap::new();
    for g in groups {
        let who = str_of(at(g, "actor")?);
        for r in items(at(g, "rows")?)? {
            if !is(get(r, "type")?, "event") || !is(get(r, "kind")?, "task") {
                continue;
            }
            let Value::Dict(ch) = get(r, "changes")? else { continue };
            let done = ch.get("status").is_some_and(|s| is(s, "done"));
            let report = !done
                && ch.keys().all(|k| k == "body" || k == "body_cut")
                && ch.get("body").is_some_and(|b| str_of(b).trim_start().starts_with(REPORT_HEAD));
            if !done && !report {
                continue;
            }
            // 줄마다 그 항목의 프로젝트가 온다(`core.change_row`). 옛 줄에는 없어 그 기록이 정한 프로젝트를 쓴다
            let project = match get(r, "project")? {
                Value::Dict(p) => p.get("title").map(str_of).unwrap_or_default(),
                _ => ch.get("project").filter(|p| truthy(p)).map(str_of).unwrap_or_default(),
            };
            let mut links = Vec::new();
            if let Some(Value::Dict(props)) = ch.get("props") {
                for k in ["pr", "result"] {
                    let url = props.get(k).map(str_of).unwrap_or_default();
                    if url.starts_with("https://") || url.starts_with("http://") {
                        let name = feed::url_name(&url);
                        links.push((url, name));
                    }
                }
            }
            let row = Done {
                id: str_of(at(r, "item_id")?),
                title: str_of(get(r, "title")?),
                who: who.clone(),
                project,
                links,
                at: str_of(at(r, "received_at")?),
                report,
            };
            let keep = picked.get(&row.id).is_none_or(|old| (old.report && !row.report) || (old.report == row.report && row.at > old.at));
            if keep {
                picked.insert(row.id.clone(), row);
            }
        }
    }
    let mut rows: Vec<Done> = picked.into_values().collect();
    rows.sort_by(|a, b| b.report.cmp(&a.report).then_with(|| b.at.cmp(&a.at)));
    Ok(rows)
}

/// 「끝낸 일」 카드. 노션 할 일 표처럼 이름, 담당, 프로젝트, 결과, 끝낸 때 칸이다(`trows`). 줄이 없으면 카드도 없다.
/// `who` 가 거짓이면(한 봇 화면) 담당 칸을 빼고, `days` 면(여러 날) 때 칸에 날짜를 붙인다.
pub(super) fn done_card(groups: &[Value], who: bool, days: bool) -> R<String> {
    let list = done_list(groups)?;
    if list.is_empty() {
        return Ok(String::new());
    }
    let mut rows = Vec::new();
    for (i, d) in list.iter().enumerate() {
        let links: Vec<String> =
            d.links.iter().map(|(url, name)| format!(r#"<a href="{}" rel="noreferrer">{}</a>"#, e(url), e(name))).collect();
        let when = Value::Str(d.at.clone());
        let time = if days { format!("{} {}", md10(&when)?, cli::hm(&when)?) } else { cli::hm(&when)? };
        let mut cells = if who { vec![e(&d.who)] } else { Vec::new() };
        cells.extend([e(&d.project), links.join(" "), e(&time)]);
        rows.push(TRow {
            key: format!("done:{}", d.id),
            href: format!("/item/{}", d.id),
            chip: if d.report { state_chip("보고") } else { String::new() },
            title: d.title.clone(),
            cells,
            tuck: i >= DONE_SHOW,
        });
    }
    let (class, head): (&str, &[&str]) =
        if who { ("fin", &["담당", "프로젝트", "결과", "시각"]) } else { ("fin solo", &["프로젝트", "결과", "때"]) };
    Ok(card("bot", "끝낸 일", list.len(), &trows(class, head, &rows, "done-more")))
}

/// 담당만 바뀐 줄을 펴는 스위치. 빈 details 라서 새로 고쳐도 열린 채로 남는다(refresh.js 가 id 로 지킨다).
pub(super) fn flow_switch(actor: &Value, folded: usize) -> R<String> {
    Ok(if folded == 0 {
        String::new()
    } else {
        format!(r#"<details id="w-{}" class="flowsw"><summary>작업 흐름 {folded}</summary></details>"#, e(s_of(actor)?))
    })
}

/// 봇 화면에서 묶음마다 최근 줄만 펴 두고 나머지를 펴는 스위치. `flow_switch` 와 같은 빈 details 다. 모든 폭에서 보인다(12/18).
pub(super) fn more_switch(actor: &Value, old: usize) -> R<String> {
    Ok(if old == 0 {
        String::new()
    } else {
        format!(r#"<details id="m-{}" class="moresw"><summary>나머지 {old}줄</summary></details>"#, e(s_of(actor)?))
    })
}

/// 하루치 「봇이 한 일」. 날짜를 고르고 그날 봇마다 한 일을 본다. `groups` 는 봇별 줄이고, 묶음의 `more` 는 가져오지 않은 줄 수다.
/// `door` 는 이미 그린 「오케스트레이터 연결」과 「PM 연결」 카드(오늘만, 그 모듈을 켠 설정에서만)이고 지금 하는 일 카드 아래에 둔다.
/// `sets` 는 `GET /sets?days=…`(묶음을 되돌릴 수 있는 7일 안의 날만, 못 읽었으면 null)이고 봇마다 맨 끝에 그날 묶음을 접어 둔다.
pub fn bots_day_page(groups: &Value, owner: &Value, day: Date, today: Date, work: &Value, door: &str, sets: &Value) -> R<String> {
    let list = items(groups)?;
    let link = |to: Date| if to == today { "/bots".to_owned() } else { format!("/bots?day={to}") };
    let back = arrow_a(&link(plus(day, -1)?), &day_move_label(plus(day, -1)?, today, false)?);
    let fwd = if day < today { arrow_a(&link(plus(day, 1)?), &day_move_label(plus(day, 1)?, today, true)?) } else { String::new() };
    // 다음 날이 오늘이면 그 단추가 이미 오늘로 간다
    let now = if plus(day, 1)? >= today { String::new() } else { r#"<a class="chip" href="/bots">오늘</a>"#.to_owned() };
    let head = format!(r#"<div class="head">{back}<h1>{}</h1>{fwd}{now}</div>"#, e(&day_label(&day.iso())?));
    let mut drawn = Vec::new();
    for g in list {
        drawn.push(feed::feed(items(at(g, "rows")?)?, owner, false, None)?);
    }
    let most = drawn.iter().map(|f| f.lines as i128).max().unwrap_or(0);
    let (mut blocks, mut shares) = (String::new(), String::new());
    for (g, f) in list.iter().zip(&drawn) {
        let actor = at(g, "actor")?;
        let name = e(&str_of(actor));
        shares += &format!(r#"<li><span>{name}</span><span class="m">{}건</span>{}</li>"#, f.lines, bar(f.lines as i128, most));
        let tally: String = f.tally.iter().map(|(word, n)| format!(" | {word} {n}")).collect();
        let head =
            format!("{} | {}건{tally}{} | 마지막 {}", str_of(actor), f.lines, asked(int_get(g, "asked", 0)?), cli::hm(at(g, "last_at")?)?);
        let more = int_get(g, "more", 0)?;
        let cut = if more > 0 { format!(r#"<p class="m">더 있는 {more}건은 가져오지 않았어요</p>"#) } else { String::new() };
        blocks += &format!(
            r#"<details id="a-{name}" class="bot" open><summary>{}</summary>{}{}{}{cut}{}<p class="m"><a href="/bots/{}">{name} 최근 7일 보기</a></p></details>"#,
            e(&head),
            flow_switch(actor, f.folded)?,
            f.html,
            more_switch(actor, f.old)?,
            set_fold(sets, actor, day)?,
            e(&crate::v::quote(s_of(actor)?, ""))
        );
    }
    let inner = if list.is_empty() {
        r#"<p class="m">이 날 봇이 남긴 것이 없어요</p>"#.to_owned()
    } else {
        // 봇이 둘 이상일 때만 견준다
        let shares = if list.len() > 1 { format!(r#"<ul class="rates bots">{shares}</ul>"#) } else { String::new() };
        // 막대가 무엇을 견주는지는 막대 위에 적는다(아래에 있으면 막대를 다 본 뒤에야 읽힌다)
        format!(
            r#"<h2>{} 봇별 기록 <span class="c">봇 {}</span></h2>{shares}{blocks}"#,
            if day == today { "오늘" } else { "이 날" },
            list.len()
        )
    };
    let cards = if day == today { work_cards(work)? } else { String::new() }; // 지금 하는 일은 오늘만 뜻이 있다
    // 끝낸 일은 지난날에도 그날 한 일이다. 확인 필요 카드 다음, 론도 연결과 봇별 기록 앞에 둔다
    let done = done_card(list, true, false)?;
    Ok(head + &format!(r#"<div class="sheet">{cards}{done}{door}{}</div>"#, bare("bot", &inner)))
}

pub fn bots_page(groups: &Value, owner: &Value, one: bool, work: &Value) -> R<String> {
    let list = items(groups)?;
    let most = list.iter().map(|g| int_get(g, "total", 0)).collect::<R<Vec<_>>>()?.into_iter().max().unwrap_or(0);
    let (mut blocks, mut shares) = (String::new(), String::new());
    for g in list {
        let (actor, last, total) = (at(g, "actor")?, at(g, "last_at")?, at(g, "total")?);
        shares += &format!(
            r#"<li><span>{}</span><span class="m">{}건</span>{}</li>"#,
            e(&str_of(actor)),
            str_of(total),
            bar(int_get(g, "total", 0)?, most)
        );
        let rows = items(at(g, "rows")?)?;
        let more = num(total)? - rows.len() as i128;
        let rest = if more <= 0 {
            String::new()
        } else if one {
            // 잘린 줄은 보이는 가장 옛 줄보다 앞이다. 그날의 하루 화면으로 가면 전날 화살표로 이어서 본다
            let quoted = e(&crate::v::quote(s_of(actor)?, ""));
            let day = rows.last().and_then(|r| get(r, "received_at").ok()).map(str_of).and_then(|t| t.get(..10).map(str::to_owned));
            match day.filter(|d| crate::screen::parse_day(d).is_some()) {
                Some(day) => format!(r#"<p class="m"><a href="/bots?day={day}#a-{quoted}">외 {more}건 | 날짜별로 보기</a></p>"#),
                None => format!(r#"<p class="m">외 {more}건</p>"#),
            }
        } else {
            format!(r#"<p class="m"><a href="/bots/{}">외 {more}건</a></p>"#, e(&crate::v::quote(s_of(actor)?, "")))
        };
        let head = format!(
            "{} | {}건{} | 마지막 {} {}",
            str_of(actor),
            str_of(total),
            asked(int_get(g, "asked", 0)?),
            md10(last)?,
            cli::hm(last)?
        );
        let drawn = feed::feed(rows, owner, true, None)?;
        let (flow, lines) = (flow_switch(actor, drawn.folded)?, drawn.html + &more_switch(actor, drawn.old)?);
        blocks += &format!(
            r#"<details id="a-{}" class="bot"{}><summary>{}</summary>{flow}{lines}{rest}</details>"#,
            e(s_of(actor)?),
            if one { " open" } else { "" },
            e(&head)
        );
    }
    let inner = if list.is_empty() {
        r#"<p class="m">최근 7일 동안 남긴 것이 없어요</p>"#.to_owned()
    } else {
        // 봇이 둘 이상일 때만 견준다. 한 봇만 보는 화면에서는 막대가 늘 꽉 차서 뜻이 없다
        let shares = if list.len() > 1 { format!(r#"<ul class="rates bots">{shares}</ul>"#) } else { String::new() };
        let title = if list.len() > 1 {
            format!(r#"<h2>최근 7일 봇별 기록 <span class="c">봇 {}</span></h2>"#, list.len())
        } else {
            r#"<p class="m">최근 7일</p>"#.to_owned()
        };
        format!("{title}{shares}{blocks}")
    };
    // 한 봇만 보는 화면이면 담당 칸은 늘 같은 이름이라 뺀다
    let done = done_card(list, !one, true)?;
    Ok(page_head("봇이 한 일", list.len()) + &format!(r#"<div class="sheet">{}{done}{}</div>"#, work_cards(work)?, bare("bot", &inner)))
}

pub fn run_rows(title: &str, m: &Value) -> R<Vec<Value>> {
    if !truthy(m) {
        return Ok(Vec::new());
    }
    items(at(m, "runs")?)?
        .iter()
        .map(|r| {
            Ok(Value::dict([
                ("type", Value::str("run")),
                ("received_at", at(r, "at")?.clone()),
                ("actor", at(r, "actor")?.clone()),
                ("title", Value::str(title)),
                ("label", at(r, "label")?.clone()),
                ("n", at(r, "n")?.clone()),
            ]))
        })
        .collect()
}

pub fn module_page(t: &Value, m: &Value) -> R<String> {
    let title = s_of(at(t, "title")?)?;
    let head = format!("<h1>{}</h1>", e(title));
    if matches!(m, Value::Null) {
        return Ok(
            head + &format!(r#"<div class="sheet">{}</div>"#, card("bot", "요약", "", r#"<p class="m">모듈에 연결할 수 없어요</p>"#))
        );
    }
    let mut counts = Vec::new();
    for c in items(at(m, "counts")?)? {
        counts.push(format!("{} {}", str_of(at(c, "label")?), str_of(at(c, "n")?)));
    }
    let counts = if counts.is_empty() { "아직 없어요".to_owned() } else { counts.join(" | ") };
    let as_of = at(m, "as_of")?;
    let when = if truthy(as_of) { format!(r#"<p class="m">{} 기준</p>"#, cli::md(as_of)?) } else { String::new() };
    let runs = run_rows(title, m)?;
    let rows = listed(&runs, |c| change_li(c, &Value::Null, ""), "최근 7일 동안 실행 기록이 없어요")?;
    Ok(format!(
        r#"{head}<div class="sheet">{}{}</div>"#,
        card("bot", "요약", "", &format!("<p>{}</p>{when}", e(&counts))),
        card("bot", "실행 기록", runs.len(), &rows)
    ))
}

/// 거절 코드(engram-api fail.rs)를 쉬운 말로. 표에 없는 코드는 화면에 그대로 내지 않고 「기타 거절」로 적는다.
const REJECT_WORDS: [(&str, &str); 28] = [
    ("version_conflict", "그사이 변경됨"),
    ("not_claimed", "맡지 않은 일"),
    ("claimed", "다른 봇이 맡은 일"),
    ("done", "이미 끝난 일"),
    ("blocked", "먼저 할 일이 남음"),
    ("waiting", "대기 중인 일"),
    ("reserved", "예약된 이름"),
    ("unknown_project", "없는 프로젝트"),
    ("unknown_area", "없는 영역"),
    ("unknown_with", "없는 사람이나 장소"),
    ("unknown_actor", "모르는 이름표"),
    ("future_occurred_at", "미래 시각"),
    ("invalid_change", "잘못된 변경"),
    ("invalid_event_range", "일정 기간이 맞지 않음"),
    ("invalid_type", "잘못된 종류"),
    ("invalid_props", "잘못된 칸"),
    ("invalid_status", "잘못된 상태"),
    ("not_found", "없는 항목"),
    ("not_owner", "소유자 전용"),
    ("read_only", "읽기 전용"),
    ("already_exists", "이미 있음"),
    ("bad_request", "잘못된 요청"),
    ("actor_mismatch", "이름표가 토큰과 다름"),
    ("token_scope", "토큰 범위 밖"),
    ("bad_token", "잘못된 토큰"),
    ("token_required", "토큰 없음"),
    ("source_key_reused", "이미 보낸 요청"),
    ("secret", "비밀 값으로 보임"),
];
const REJECT_OTHER: &str = "기타 거절";

/// 거절 장부 한 줄. 장부를 못 읽었거나 거절이 없으면 빈 글이다. 위의 셋만 이유·이름표·수로 적는다.
pub fn rejects_line(d: &Value) -> R<String> {
    let r = match d {
        Value::Dict(m) => m.get("rejects").cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };
    if !truthy(&r) || !truthy(at(&r, "total")?) {
        return Ok(String::new());
    }
    let mut top = Vec::new();
    for b in items(at(&r, "by")?)?.iter().take(3) {
        let who = if matches!(at(b, "actor")?, Value::Null) { "이름표 없음".to_owned() } else { str_of(at(b, "actor")?) };
        let code = str_of(at(b, "reason")?);
        let why = REJECT_WORDS.iter().find(|(k, _)| *k == code).map_or(REJECT_OTHER, |(_, w)| w);
        top.push(format!("{}({}) {}건", e(why), e(&who), str_of(at(b, "n")?)));
    }
    Ok(format!(
        r#"<p class="m devrejects" title="engram-cli rejects">지난 {}일 쓰기 거절 {}건 | {}</p>"#,
        str_of(at(&r, "days")?),
        str_of(at(&r, "total")?),
        top.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bots_show_seven_day_counts_as_bars_against_the_busiest_bot() {
        let groups = json::loads(
            r#"[{"actor": "cursor", "total": 200, "asked": 0, "last_at": "2026-11-12T09:09:00+09:00", "rows": []},
                {"actor": "mybot", "total": 50, "asked": 0, "last_at": "2026-11-11T18:00:00+09:00", "rows": []}]"#,
        )
        .unwrap();
        let html = bots_page(&groups, &Value::str("me"), false, &Value::Null).unwrap();
        let want = format!(
            r#"<ul class="rates bots"><li><span>cursor</span><span class="m">200건</span>{}</li><li><span>mybot</span><span class="m">50건</span>{}</li></ul>"#,
            bar(200, 200),
            bar(50, 200)
        );
        assert!(html.contains(&want), "{html}");
        let one =
            json::loads(r#"[{"actor": "cursor", "total": 200, "asked": 0, "last_at": "2026-11-12T09:09:00+09:00", "rows": []}]"#).unwrap();
        assert!(!bots_page(&one, &Value::str("me"), true, &Value::Null).unwrap().contains("<svg"), "한 봇만 있으면 견줄 것이 없다");
    }

    #[test]
    fn alias_name_is_shown_and_the_more_link_is_encoded() {
        let alias = "grokbot(개발봇)";
        let groups = json::loads(&format!(
            r#"[{{"actor":"{alias}","total":3,"today":1,"asked":0,"last_at":"2026-10-29T08:33:00+09:00","rows":[]}}]"#
        ))
        .unwrap();
        let html = bots_page(&groups, &Value::str("user"), false, &Value::Null).unwrap();
        assert!(html.contains("grokbot(개발봇)"), "{html}");
        assert!(html.contains("/bots/grokbot%28%EA%B0%9C%EB%B0%9C%EB%B4%87%29"), "{html}");
    }

    /// 봇 기록 한 줄(`core.change_row` 모양). `changes` 는 JSON 글이다.
    fn ev(id: i64, at: &str, title: &str, project: &str, changes: &str) -> String {
        format!(
            r#"{{"type": "event", "received_at": "2027-01-01T{at}:00+09:00", "actor": "x", "item_id": {id}, "kind": "task", "title": "{title}", "version": 2, "said_by": "bot", "project": {project}, "changes": {changes}}}"#
        )
    }

    fn groups_of(rows: &[(&str, Vec<String>)]) -> Value {
        let list: Vec<String> = rows
            .iter()
            .map(|(actor, rows)| {
                format!(
                    r#"{{"actor": "{actor}", "total": {}, "asked": 0, "last_at": "2027-01-01T15:00:00+09:00", "rows": [{}]}}"#,
                    rows.len(),
                    rows.join(",")
                )
            })
            .collect();
        json::loads(&format!("[{}]", list.join(","))).unwrap()
    }

    /// 끝낸 일 표: 끝낸 기록과 보고만 넣은 기록만 고르고, 보고가 맨 위, 그 밖은 늦게 끝낸 것부터다. 한 할 일은 한 줄이다.
    /// 칸은 담당, 프로젝트, 결과(PR 과 결과 주소를 짧은 이름 링크로), 시각이다.
    #[test]
    fn done_table_picks_done_and_report_rows() {
        let pj = r#"{"id": 3, "title": "엔그램"}"#;
        let done = r#"{"status": "done", "day": "2027-01-01", "props": {"repo": "o/n", "pr": "https://github.com/o/n/pull/41", "result": "https://docs.example.com/a"}}"#;
        let groups = groups_of(&[
            (
                "claude-code",
                vec![
                    ev(1, "15:10", "검색 빠르게", pj, done),
                    ev(2, "15:20", "제목만 바꿈", pj, r#"{"title": "제목만 바꿈"}"#),
                    ev(3, "14:00", "본문 고침", "null", r#"{"body": "그냥 글"}"#),
                    ev(1, "14:30", "검색 빠르게", pj, r#"{"status": "doing"}"#),
                ],
            ),
            (
                "agy",
                vec![
                    ev(4, "09:00", "치과 예약", "null", r#"{"body": "**결론: 전화는 직접 해야 해요.**\n### 된 일"}"#),
                    ev(5, "11:00", "옛 줄", "null", r#"{"status": "done", "project": "옛 판"}"#),
                ],
            ),
        ]);
        let html = done_card(items(&groups).unwrap(), true, false).unwrap();
        assert!(html.contains(r#"<h2>끝낸 일 <span class="c">3</span></h2>"#), "{html}");
        assert!(html.contains(r#"<ul class="trows fin"><li class="th" aria-hidden="true"><span>이름</span><span class="trc"><span>담당</span><span>프로젝트</span><span>결과</span><span>시각</span></span></li>"#), "{html}");
        // 보고는 칩을 달고 맨 위
        assert!(html.contains(r#"<li data-move="done:4"><span class="trn"><span class="state">보고</span> <a href="/item/4">치과 예약</a></span><span class="trc"><span>agy</span><span></span><span></span><span>09:00</span></span>"#), "{html}");
        assert!(html.contains(r#"<li data-move="done:1"><span class="trn"><a href="/item/1">검색 빠르게</a></span><span class="trc"><span>claude-code</span><span>엔그램</span><span><a href="https://github.com/o/n/pull/41" rel="noreferrer">PR #41</a> <a href="https://docs.example.com/a" rel="noreferrer">docs.example.com</a></span><span>15:10</span></span>"#), "{html}");
        // 줄에 프로젝트가 없는 옛 기록은 그 기록이 정한 프로젝트를 쓴다
        assert!(html.contains(r#"<span>agy</span><span>옛 판</span>"#), "{html}");
        let at = |word: &str| html.find(word).unwrap_or_else(|| panic!("{word}"));
        assert!(at("치과 예약") < at("검색 빠르게") && at("검색 빠르게") < at("옛 줄"), "보고 먼저, 그 밖은 늦은 것부터");
        assert!(!html.contains("제목만 바꿈") && !html.contains("본문 고침"), "끝내지도 보고하지도 않은 줄은 없다");
        assert_eq!(html.matches("/item/1\"").count(), 1, "한 할 일은 한 줄");
        assert!(!html.contains("moresw"), "열 줄 아래면 접지 않는다");
        // 한 봇 화면은 담당 칸이 없고 때 칸에 날짜가 붙는다
        let one = done_card(items(&groups).unwrap(), false, true).unwrap();
        assert!(one.contains(r#"<ul class="trows fin solo">"#) && one.contains("<span>1/1 15:10</span>"), "{one}");
        assert!(!one.contains("<span>claude-code</span>"), "{one}");
        // 끝낸 일이 없으면 카드도 없다
        let none = groups_of(&[("claude-code", vec![ev(2, "15:20", "제목만 바꿈", pj, r#"{"title": "제목만 바꿈"}"#)])]);
        assert_eq!(done_card(items(&none).unwrap(), true, false).unwrap(), "");
    }

    /// 열 줄이 넘으면 나머지는 접히고(`li.tuck`) 「그 밖 N」 스위치가 붙는다.
    #[test]
    fn done_table_folds_after_ten_rows() {
        let rows: Vec<String> =
            (1..=13).map(|i| ev(i, &format!("1{}:00", i % 10), &format!("일 {i}"), "null", r#"{"status": "done"}"#)).collect();
        let html = done_card(items(&groups_of(&[("grok-build", rows)])).unwrap(), true, false).unwrap();
        assert_eq!(html.matches(r#" class="tuck""#).count(), 3, "{html}");
        assert!(
            html.ends_with(r#"</ul><details id="done-more" class="moresw"><summary>3개 더보기</summary></details></section>"#),
            "{html}"
        );
    }
}
